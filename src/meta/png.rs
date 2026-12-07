use super::util::{be32, corrupt};
use super::{Kind, Segment};
use crate::Result;

const CODEC: &str = "png metadata";

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    let mut at = 8;
    while at < bytes.len() {
        let len = be32(bytes, at).ok_or_else(|| corrupt(CODEC, "truncated chunk header"))?;
        let kind: [u8; 4] = bytes
            .get(at + 4..at + 8)
            .and_then(|k| k.try_into().ok())
            .ok_or_else(|| corrupt(CODEC, "truncated chunk header"))?;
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
fn itxt_text(bytes: &[u8], data: std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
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
        b"XML:com.adobe.xmp" | b"Raw profile type xmp" => Kind::Xmp,
        b"Raw profile type exif" | b"Raw profile type APP1" => Kind::Exif,
        b"Raw profile type iptc" => Kind::Iptc,
        _ => Kind::Comment,
    }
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
