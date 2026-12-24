use super::{
    Kind, Segment,
    util::{be32, corrupt},
};
use crate::{Result, prelude::*};

const CODEC: &str = "png metadata";

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    let mut at = 8;
    while at < bytes.len() {
        let len = be32(bytes, at)
            .ok_or_else(|| corrupt(CODEC, "truncated chunk header").with_kind(crate::ErrorKind::Truncated))?;
        let kind: [u8; 4] = bytes
            .get(at + 4..at + 8)
            .and_then(|k| k.try_into().ok())
            .ok_or_else(|| corrupt(CODEC, "truncated chunk header").with_kind(crate::ErrorKind::Truncated))?;
        let end = at
            .checked_add(12)
            .and_then(|e| e.checked_add(len))
            .filter(|&e| e <= bytes.len())
            .ok_or_else(|| corrupt(CODEC, "chunk length out of range"))?;
        let data = at + 8..at + 8 + len;
        let classified = match &kind {
            b"IEND" => return Ok(()),
            b"eXIf" => Some((Kind::Exif, "eXIf")),
            b"iCCP" => Some((Kind::Icc, "iCCP")),
            b"tIME" => Some((Kind::Other, "tIME")),
            b"caBX" => Some((Kind::Other, "caBX")),
            b"tEXt" => Some((text_kind(&bytes[data.clone()]), "tEXt")),
            b"zTXt" => Some((text_kind(&bytes[data.clone()]), "zTXt")),
            b"iTXt" => Some((text_kind(&bytes[data.clone()]), "iTXt")),
            _ => None,
        };
        if let Some((kind, label)) = classified {
            let payload = match label {
                "eXIf" => data,
                "iTXt" if kind == Kind::Xmp => itxt_text(bytes, data).unwrap_or(0..0),
                _ if kind == Kind::Iptc => data,
                _ => 0..0,
            };
            out.push(Segment {
                kind,
                label,
                range: at..end,
                payload,
            });
        }
        at = end;
    }
    Ok(())
}

/// The text of an uncompressed iTXt chunk: behind the keyword, the flags, the language and the translated keyword.
fn itxt_text(bytes: &[u8], data: core::ops::Range<usize>) -> Option<core::ops::Range<usize>> {
    let chunk = bytes.get(data.clone())?;
    let keyword = chunk.iter().position(|&b| b == 0)?;
    if *chunk.get(keyword + 1)? != 0 {
        return None;
    }
    let language = keyword + 3;
    let translated = language + chunk.get(language..)?.iter().position(|&b| b == 0)? + 1;
    let text = translated + chunk.get(translated..)?.iter().position(|&b| b == 0)? + 1;
    Some(data.start + text..data.end)
}

fn text_kind(data: &[u8]) -> Kind {
    let keyword = data.split(|&b| b == 0).next().unwrap_or_default();
    match keyword {
        XMP_KEYWORD | RAW_XMP_KEYWORD => Kind::Xmp,
        b"Raw profile type exif" | b"Raw profile type APP1" => Kind::Exif,
        b"Raw profile type iptc" => Kind::Iptc,
        _ => Kind::Comment,
    }
}

/// The TIFF block of an `ImageMagick` `Raw profile type exif`/`APP1` text chunk (tEXt or zTXt): the text holds the
/// profile name, its length and the bytes as hex digits; an `Exif\0\0` prefix is dropped.
pub(crate) fn raw_profile_exif(chunk: &[u8]) -> Option<Vec<u8>> {
    raw_profile(chunk, EXIF_KEYWORDS)
}

const EXIF_KEYWORDS: &[&[u8]] = &[b"Raw profile type exif", b"Raw profile type APP1"];
const XMP_KEYWORD: &[u8] = b"XML:com.adobe.xmp";
const RAW_XMP_KEYWORD: &[u8] = b"Raw profile type xmp";
const IPTC_KEYWORD: &[u8] = b"Raw profile type iptc";

fn raw_profile(chunk: &[u8], keywords: &[&[u8]]) -> Option<Vec<u8>> {
    let keyword_end = chunk.iter().position(|&b| b == 0)?;
    if !keywords.contains(&&chunk[..keyword_end]) {
        return None;
    }
    let rest = &chunk[keyword_end + 1..];
    let text = match rest.first() {
        Some(b'0'..=b'9' | b'a'..=b'f' | b'\n' | b' ') | None => rest.to_vec(),
        Some(_) => return raw_profile_compressed(rest),
    };
    parse_raw_profile(&text)
}

/// The same for an iTXt chunk: keyword, compression flag and method, language and translated keyword, then the text.
pub(crate) fn raw_profile_exif_itxt(chunk: &[u8]) -> Option<Vec<u8>> {
    raw_profile_itxt(chunk, EXIF_KEYWORDS)
}

fn raw_profile_itxt(chunk: &[u8], keywords: &[&[u8]]) -> Option<Vec<u8>> {
    let keyword = chunk.iter().position(|&b| b == 0)?;
    if !keywords.contains(&&chunk[..keyword]) {
        return None;
    }
    parse_raw_profile(&itxt_unpacked(chunk, keyword)?)
}

/// The text of an iTXt chunk whose keyword is `keyword` bytes long, decompressed when needed.
fn itxt_unpacked(chunk: &[u8], keyword: usize) -> Option<Vec<u8>> {
    let compressed = *chunk.get(keyword + 1)? != 0;
    let language = keyword + 3;
    let translated = language + chunk.get(language..)?.iter().position(|&b| b == 0)? + 1;
    let text = translated + chunk.get(translated..)?.iter().position(|&b| b == 0)? + 1;
    let text = chunk.get(text..)?;
    if compressed { inflate(text) } else { Some(text.to_vec()) }
}

fn inflate(packed: &[u8]) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, 1 << 26).ok()
}

/// The XMP packet of a text chunk: the `XML:com.adobe.xmp` iTXt chunk, compressed or not, or an `ImageMagick` raw
/// profile.
pub(crate) fn xmp_packet(kind: &[u8], chunk: &[u8]) -> Option<Vec<u8>> {
    if kind != b"iTXt" {
        return raw_profile(chunk, &[RAW_XMP_KEYWORD]);
    }
    let keyword = chunk.iter().position(|&b| b == 0)?;
    if &chunk[..keyword] == XMP_KEYWORD {
        return itxt_unpacked(chunk, keyword);
    }
    raw_profile_itxt(chunk, &[RAW_XMP_KEYWORD])
}

fn raw_profile_compressed(rest: &[u8]) -> Option<Vec<u8>> {
    let (&method, packed) = rest.split_first()?;
    if method != 0 {
        return None;
    }
    parse_raw_profile(&inflate(packed)?)
}

fn parse_raw_profile(text: &[u8]) -> Option<Vec<u8>> {
    let mut tokens = text.split(u8::is_ascii_whitespace).filter(|t| !t.is_empty());
    tokens.next()?;
    let len: usize = core::str::from_utf8(tokens.next()?).ok()?.parse().ok()?;
    let nibbles = tokens
        .flatten()
        .map(|&b| char::from(b).to_digit(16).map(|d| d as u8))
        .collect::<Option<Vec<u8>>>()?;
    let mut data: Vec<u8> = nibbles.as_chunks::<2>().0.iter().map(|p| p[0] << 4 | p[1]).collect();
    data.truncate(len);
    if data.starts_with(b"Exif\0\0") {
        data.drain(..6);
    }
    Some(data)
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in parts.iter().copied().flatten() {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn frame_chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 12);
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[&kind, data]).to_be_bytes());
    out
}

pub(super) fn frame_xmp(xml: &[u8]) -> Vec<u8> {
    let mut data = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    data.extend_from_slice(xml);
    frame_chunk(*b"iTXt", &data)
}

pub(super) fn frame_exif(tiff: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(tiff.len() + 12);
    out.extend_from_slice(&u32::try_from(tiff.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(b"eXIf");
    out.extend_from_slice(tiff);
    out.extend_from_slice(&crc32(&[b"eXIf", tiff]).to_be_bytes());
    out
}

/// Right behind IHDR.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    (bytes.get(12..16) == Some(b"IHDR") && bytes.len() >= 33).then_some(33)
}

/// The IPTC datasets of an `ImageMagick` `Raw profile type iptc` text chunk (tEXt, zTXt or iTXt), raw or inside Photoshop
/// resources, as the plain dataset bytes.
pub(crate) fn raw_profile_iptc(kind: &[u8], chunk: &[u8]) -> Option<Vec<u8>> {
    let data = if kind == b"iTXt" {
        raw_profile_itxt(chunk, &[IPTC_KEYWORD])
    } else {
        raw_profile(chunk, &[IPTC_KEYWORD])
    }?;
    let iptc = if data.first() == Some(&super::iptc::MARKER) {
        super::Iptc::parse(&data).ok()?
    } else {
        super::iptc::Photoshop::parse(&data).ok()?.iptc
    };
    (!iptc.is_empty()).then(|| iptc.to_bytes())
}

/// The body of a tEXt chunk holding `iptc` the way `ImageMagick` writes it.
pub(crate) fn raw_profile_iptc_text(iptc: &[u8]) -> Vec<u8> {
    const HEX_PER_LINE: usize = 72;
    let mut out = IPTC_KEYWORD.to_vec();
    out.extend_from_slice(format!("\0\nIPTC\n{:>8}", iptc.len()).as_bytes());
    for (i, byte) in iptc.iter().enumerate() {
        if i % (HEX_PER_LINE / 2) == 0 {
            out.push(b'\n');
        }
        out.extend_from_slice(format!("{byte:02x}").as_bytes());
    }
    out.push(b'\n');
    out
}

/// The datasets of a text chunk body (keyword included) as [`raw_profile_iptc`] reads it, whichever text chunk type it was.
pub(super) fn parse_iptc_chunk(chunk: &[u8]) -> Result<super::Iptc> {
    [&b"tEXt"[..], b"iTXt"]
        .iter()
        .find_map(|kind| raw_profile_iptc(kind, chunk))
        .map_or_else(|| Ok(super::Iptc::default()), |datasets| super::Iptc::parse(&datasets))
}

pub(super) fn frame_iptc(datasets: &[u8]) -> Vec<u8> {
    frame_chunk(*b"tEXt", &raw_profile_iptc_text(datasets))
}

pub(crate) fn is_iptc_text(chunk: &[u8]) -> bool {
    chunk.starts_with(IPTC_KEYWORD) && chunk.get(IPTC_KEYWORD.len()) == Some(&0)
}
