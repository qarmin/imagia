//! Writing EXIF, ICC and XMP into finished JPEG, PNG and WebP files (TIFF and `BigTIFF` too, the latter without EXIF, and JPEG XL, where the ICC profile is written into the codestream header, and `OpenEXR` without ICC), without
//! touching the pixel data. Existing segments of the kinds being written are replaced.

use crate::{
    Error, Format, Metadata, Result,
    metadata::big_tiff::{TAG_ICC, TAG_XMP},
    prelude::*,
};

pub(crate) mod big_tiff;

const CODEC: &str = "metadata";
const XMP_JPEG: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_EXTENSION_JPEG: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
const ICC_JPEG: &[u8] = b"ICC_PROFILE\0";
const MAX_SEGMENT: usize = 65533;

/// Returns `bytes` with the EXIF, ICC profile, XMP packet and (JPEG, TIFF, WebP and PNG) IPTC datasets of `meta` embedded (`None` fields are left as they are
/// in the file). `exif` starts at the TIFF header, as `metadata` returns it.
pub fn embed_metadata(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    match crate::meta::container_format(bytes).ok_or(Error::UnknownFormat)? {
        Format::Jpeg => with_iptc(jpeg(bytes, meta)?, meta),
        #[cfg(feature = "png")]
        Format::Png => crate::codecs::png_embed_metadata(bytes, meta),
        Format::Webp => with_iptc(webp(bytes, meta)?, meta),
        Format::Tiff => with_iptc(tiff(bytes, meta)?, meta),
        Format::Jxl => jxl(bytes, meta),
        Format::Jpeg2000 | Format::Htj2k => jp2(bytes, meta),
        Format::Exr => exr(bytes, meta),
        #[cfg(any(feature = "heif", feature = "avif"))]
        Format::Heif | Format::Avif => crate::codecs::heif::embed::embed(bytes, meta),
        other => Err(Error::unsupported(CODEC, format!("writing into {other:?} files"))),
    }
}

/// ICC in the `colr` box, EXIF, XMP and IPTC in `uuid` boxes.
fn jp2(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    let out = match &meta.icc {
        Some(profile) => crate::meta::set_jp2_icc(bytes, profile)?,
        None => bytes.to_vec(),
    };
    with_iptc(with_exif_and_xmp(out, meta)?, meta)
}

/// EXIF and XMP in header attributes.
fn exr(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    if meta.icc.is_some() {
        return Err(Error::unsupported(CODEC, "ICC profiles in OpenEXR files"));
    }
    with_exif_and_xmp(bytes.to_vec(), meta)
}

fn with_exif_and_xmp(mut out: Vec<u8>, meta: &Metadata) -> Result<Vec<u8>> {
    if let Some(raw) = &meta.exif {
        let exif = crate::meta::Exif::parse(raw)?;
        out = crate::meta::edit_exif(&out, |block| {
            *block = exif;
            Ok(())
        })?
        .into_owned();
    }
    if let Some(raw) = &meta.xmp {
        let xmp = crate::meta::Xmp::parse(raw)?;
        out = crate::meta::edit_xmp(&out, |block| {
            *block = xmp;
            Ok(())
        })?
        .into_owned();
    }
    Ok(out)
}

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn app_segment(out: &mut Vec<u8>, marker: u8, prefix: &[u8], payload: &[u8]) -> Result<()> {
    let len = prefix.len() + payload.len() + 2;
    if len > MAX_SEGMENT + 2 {
        return Err(Error::unsupported(CODEC, "payload larger than one JPEG segment"));
    }
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(prefix);
    out.extend_from_slice(payload);
    Ok(())
}

fn with_iptc(out: Vec<u8>, meta: &Metadata) -> Result<Vec<u8>> {
    let Some(raw) = &meta.iptc else {
        return Ok(out);
    };
    let iptc = crate::meta::Iptc::parse(raw)?;
    Ok(crate::meta::edit_iptc(&out, |block| {
        *block = iptc;
        Ok(())
    })?
    .into_owned())
}

fn jpeg(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    let mut kept: Vec<&[u8]> = Vec::new();
    let mut at = 2;
    let mut scan_start = None;
    while at + 4 <= bytes.len() && bytes[at] == 0xFF {
        let marker = bytes[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if marker == 0xDA {
            scan_start = Some(at);
            break;
        }
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            kept.push(&bytes[at..at + 2]);
            at += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if len < 2 {
            return Err(corrupt("segment length below 2"));
        }
        let segment = bytes
            .get(at..at + 2 + len)
            .ok_or_else(|| corrupt("truncated segment").with_kind(crate::ErrorKind::Truncated))?;
        let body = &segment[4..];
        let replaced = (marker == 0xE1 && meta.exif.is_some() && body.starts_with(b"Exif\0\0"))
            || (marker == 0xE1
                && meta.xmp.is_some()
                && (body.starts_with(XMP_JPEG) || body.starts_with(XMP_EXTENSION_JPEG)))
            || (marker == 0xE2 && meta.icc.is_some() && body.starts_with(ICC_JPEG));
        if !replaced {
            kept.push(segment);
        }
        at += 2 + len;
    }
    let scan_start = scan_start.ok_or_else(|| corrupt("no scan"))?;
    let mut out = vec![0xFF, 0xD8];
    let jfif = kept.first().is_some_and(|s| s.starts_with(&[0xFF, 0xE0]));
    if jfif {
        out.extend_from_slice(kept[0]);
    }
    if let Some(exif) = &meta.exif {
        app_segment(&mut out, 0xE1, b"Exif\0\0", exif)?;
    }
    if let Some(xmp) = &meta.xmp {
        app_segment(&mut out, 0xE1, XMP_JPEG, xmp)?;
    }
    if let Some(icc) = &meta.icc {
        let chunk = MAX_SEGMENT - ICC_JPEG.len() - 2;
        let count = icc.len().div_ceil(chunk).max(1);
        if count > 255 {
            return Err(Error::unsupported(CODEC, "ICC profile above 16 MB"));
        }
        for (i, part) in icc.chunks(chunk).enumerate() {
            let mut payload = vec![i as u8 + 1, count as u8];
            payload.extend_from_slice(part);
            app_segment(&mut out, 0xE2, ICC_JPEG, &payload)?;
        }
    }
    for segment in kept.iter().skip(usize::from(jfif)) {
        out.extend_from_slice(segment);
    }
    out.extend_from_slice(&bytes[scan_start..]);
    crate::meta::mpf::follow_moved_pictures(bytes, &mut out);
    Ok(out)
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8], body: &[u8]) {
    out.extend_from_slice(kind);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

fn webp(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    if bytes.len() < 20 || &bytes[8..12] != b"WEBP" {
        return Err(corrupt("not a WebP file").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut chunks: Vec<([u8; 4], &[u8])> = Vec::new();
    let mut at = 12;
    let riff_end = (u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize).saturating_add(8);
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let body = crate::slices::part(bytes, at + 8, len);
        let is_tag = head[..4].iter().all(|b| (b' '..=b'~').contains(b));
        if at >= riff_end && (body.is_none() || !is_tag) {
            break;
        }
        let body = body.ok_or_else(|| corrupt("truncated chunk").with_kind(crate::ErrorKind::Truncated))?;
        chunks.push(([head[0], head[1], head[2], head[3]], body));
        at += 8 + len + (len & 1);
    }
    let mut vp8x = match chunks.first() {
        Some((kind, body)) if kind == b"VP8X" && body.len() >= 10 => {
            let v = body.to_vec();
            chunks.remove(0);
            v
        }
        Some((kind, body)) if kind == b"VP8L" || kind == b"VP8 " => {
            let info = crate::info(bytes)?;
            if info.width == 0 || info.height == 0 {
                return Err(corrupt("empty image"));
            }
            let alpha = kind == b"VP8L" && body.get(4).is_some_and(|b| b & 0x10 != 0);
            let mut v = vec![if alpha { 0x10 } else { 0 }, 0, 0, 0];
            v.extend_from_slice(&(info.width - 1).to_le_bytes()[..3]);
            v.extend_from_slice(&(info.height - 1).to_le_bytes()[..3]);
            v
        }
        _ => return Err(Error::unsupported(CODEC, "WebP layout")),
    };
    chunks.retain(|(kind, _)| {
        !((meta.icc.is_some() && kind == b"ICCP")
            || (meta.exif.is_some() && kind == b"EXIF")
            || (meta.xmp.is_some() && kind == b"XMP "))
    });
    if meta.icc.is_some() {
        vp8x[0] |= 0x20;
    }
    if meta.exif.is_some() {
        vp8x[0] |= 0x08;
    }
    if meta.xmp.is_some() {
        vp8x[0] |= 0x04;
    }
    let mut body = b"WEBP".to_vec();
    push_chunk(&mut body, b"VP8X", &vp8x);
    if let Some(icc) = &meta.icc {
        push_chunk(&mut body, b"ICCP", icc);
    }
    for (kind, data) in &chunks {
        push_chunk(&mut body, kind, data);
    }
    if let Some(exif) = &meta.exif {
        push_chunk(&mut body, b"EXIF", exif);
    }
    if let Some(xmp) = &meta.xmp {
        push_chunk(&mut body, b"XMP ", xmp);
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(bytes.get(at..).unwrap_or_default());
    Ok(out)
}

/// Classic TIFF: the first directory is copied to the end of the file with the ICC profile (tag 34675) and XMP packet
/// (tag 700) added; the image data stays where it is. An EXIF block is appended with its offsets rebased and its
/// first directory merged into the first directory of the file (same byte order as the file only).
fn tiff(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    if big_tiff::is_big(bytes) {
        return big_tiff::embed(bytes, meta);
    }
    let little = match bytes.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return Err(Error::unsupported(CODEC, "unknown TIFF header")),
    };
    let u16_at = |at: usize| -> Result<u16> {
        let b: [u8; 2] = bytes
            .get(at..at + 2)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| corrupt("truncated IFD").with_kind(crate::ErrorKind::Truncated))?;
        Ok(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let u32_at = |at: usize| -> Result<u32> {
        let b: [u8; 4] = bytes
            .get(at..at + 4)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| corrupt("truncated IFD").with_kind(crate::ErrorKind::Truncated))?;
        Ok(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    };
    let put16 = |v: u16| if little { v.to_le_bytes() } else { v.to_be_bytes() };
    let put32 = |v: u32| if little { v.to_le_bytes() } else { v.to_be_bytes() };
    let ifd = u32_at(4)? as usize;
    let count = usize::from(u16_at(ifd)?);
    let entries_end = ifd + 2 + count * 12;
    let next = u32_at(entries_end)?;
    let mut entries: Vec<(u16, [u8; 10])> = Vec::with_capacity(count + 2);
    for i in 0..count {
        let at = ifd + 2 + i * 12;
        let tag = u16_at(at)?;
        let replaced = (tag == TAG_ICC && meta.icc.is_some()) || (tag == TAG_XMP && meta.xmp.is_some());
        if !replaced {
            let mut rest = [0u8; 10];
            rest.copy_from_slice(
                bytes
                    .get(at + 2..at + 12)
                    .ok_or_else(|| corrupt("truncated IFD").with_kind(crate::ErrorKind::Truncated))?,
            );
            entries.push((tag, rest));
        }
    }
    let mut out = bytes.to_vec();
    if let Some(exif) = &meta.exif {
        let mut exif_entries = append_exif(&mut out, exif, little)?;
        exif_entries.retain(|&(tag, _)| {
            !(crate::meta::describes_image(tag)
                || tag == TAG_ICC && meta.icc.is_some()
                || tag == TAG_XMP && meta.xmp.is_some())
        });
        entries.retain(|e| !exif_entries.iter().any(|x| x.0 == e.0));
        entries.extend(exif_entries);
    }
    for (tag, kind, data) in [(TAG_ICC, 7u16, &meta.icc), (TAG_XMP, 1, &meta.xmp)] {
        let Some(data) = data else { continue };
        let mut rest = [0u8; 10];
        rest[..2].copy_from_slice(&put16(kind));
        rest[2..6].copy_from_slice(&put32(data.len() as u32));
        if data.len() <= 4 {
            rest[6..6 + data.len()].copy_from_slice(data);
        } else {
            out.resize(out.len().next_multiple_of(2), 0);
            let offset = u32::try_from(out.len()).map_err(|_| Error::unsupported(CODEC, "file above 4 GiB"))?;
            out.extend_from_slice(data);
            rest[6..].copy_from_slice(&put32(offset));
        }
        entries.push((tag, rest));
    }
    entries.sort_by_key(|e| e.0);
    out.resize(out.len().next_multiple_of(2), 0);
    let new_ifd = u32::try_from(out.len()).map_err(|_| Error::unsupported(CODEC, "file above 4 GiB"))?;
    out.extend_from_slice(&put16(entries.len() as u16));
    for (tag, rest) in &entries {
        out.extend_from_slice(&put16(*tag));
        out.extend_from_slice(rest);
    }
    out.extend_from_slice(&put32(next));
    out[4..8].copy_from_slice(&put32(new_ifd));
    Ok(out)
}

fn tiff_type_size(kind: u16) -> usize {
    match kind {
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

fn exif_u16(block: &[u8], little: bool, at: usize) -> Result<u16> {
    let b: [u8; 2] = block
        .get(at..at + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| corrupt("truncated EXIF").with_kind(crate::ErrorKind::Truncated))?;
    Ok(if little {
        u16::from_le_bytes(b)
    } else {
        u16::from_be_bytes(b)
    })
}

fn exif_u32(block: &[u8], little: bool, at: usize) -> Result<u32> {
    let b: [u8; 4] = block
        .get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| corrupt("truncated EXIF").with_kind(crate::ErrorKind::Truncated))?;
    Ok(if little {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    })
}

fn exif_put_u32(block: &mut [u8], little: bool, at: usize, value: u32) -> Result<()> {
    let slot = block
        .get_mut(at..at + 4)
        .ok_or_else(|| corrupt("truncated EXIF").with_kind(crate::ErrorKind::Truncated))?;
    slot.copy_from_slice(&if little {
        value.to_le_bytes()
    } else {
        value.to_be_bytes()
    });
    Ok(())
}

/// Adds `base` to every out-of-line value offset and sub-directory pointer of the directory at `ifd`, and ends the chain.
fn rebase_exif_ifd(block: &mut [u8], little: bool, ifd: usize, base: u32, depth: u8) -> Result<()> {
    if depth > 3 {
        return Err(corrupt("EXIF directories nest too deep"));
    }
    let count = usize::from(exif_u16(block, little, ifd)?);
    for i in 0..count {
        let at = ifd + 2 + i * 12;
        let tag = exif_u16(block, little, at)?;
        let kind = exif_u16(block, little, at + 2)?;
        let n = exif_u32(block, little, at + 4)? as usize;
        let value = at + 8;
        if matches!(tag, 34665 | 34853 | 40965) && matches!(kind, 4 | 13) {
            let sub = exif_u32(block, little, value)?;
            rebase_exif_ifd(block, little, sub as usize, base, depth + 1)?;
            exif_put_u32(
                block,
                little,
                value,
                sub.checked_add(base).ok_or_else(|| corrupt("EXIF offset overflow"))?,
            )?;
        } else if tiff_type_size(kind).saturating_mul(n) > 4 {
            let offset = exif_u32(block, little, value)?;
            exif_put_u32(
                block,
                little,
                value,
                offset
                    .checked_add(base)
                    .ok_or_else(|| corrupt("EXIF offset overflow"))?,
            )?;
        }
    }
    exif_put_u32(block, little, ifd + 2 + count * 12, 0)
}

/// Turns a whole EXIF block (TIFF header, IFD0 and its EXIF, GPS and interoperability directories) into the other byte
/// order; `little` is its current one. Undefined data such as the `MakerNote` is kept byte for byte.
fn swap_exif_byte_order(block: &mut [u8], little: bool) -> Result<()> {
    let ifd = exif_u32(block, little, 4)? as usize;
    swap_exif_ifd(block, little, ifd, &mut Vec::new(), 0)?;
    block[..4].copy_from_slice(if little { b"MM\0*" } else { b"II*\0" });
    block[4..8].reverse();
    Ok(())
}

/// `swapped` holds the offsets of the values already done: entries may share one.
fn swap_exif_ifd(block: &mut [u8], little: bool, ifd: usize, swapped: &mut Vec<usize>, depth: u8) -> Result<()> {
    if depth > 3 {
        return Err(corrupt("EXIF directories nest too deep"));
    }
    let count = usize::from(exif_u16(block, little, ifd)?);
    for i in 0..count {
        let at = ifd + 2 + i * 12;
        if block.len() < at + 12 {
            return Err(corrupt("truncated EXIF").with_kind(crate::ErrorKind::Truncated));
        }
        let tag = exif_u16(block, little, at)?;
        let kind = exif_u16(block, little, at + 2)?;
        let n = exif_u32(block, little, at + 4)? as usize;
        let unit = match kind {
            3 | 8 => 2,
            4 | 5 | 9 | 10 | 11 | 13 => 4,
            12 => 8,
            _ => 1,
        };
        let len = tiff_type_size(kind).max(unit).saturating_mul(n);
        let data = if len > 4 {
            let offset = exif_u32(block, little, at + 8)? as usize;
            block[at + 8..at + 12].reverse();
            offset
        } else {
            at + 8
        };
        if matches!(tag, 34665 | 34853 | 40965) && matches!(kind, 4 | 13) && n == 1 {
            let sub = exif_u32(block, little, at + 8)? as usize;
            swap_exif_ifd(block, little, sub, swapped, depth + 1)?;
        }
        let values = block
            .get_mut(data..data.saturating_add(len))
            .ok_or_else(|| corrupt("EXIF value outside the block"))?;
        if len <= 4 || !swapped.contains(&data) {
            for element in values.chunks_exact_mut(unit) {
                element.reverse();
            }
            swapped.push(data);
        }
        block[at..at + 2].reverse();
        block[at + 2..at + 4].reverse();
        block[at + 4..at + 8].reverse();
    }
    block[ifd..ifd + 2].reverse();
    if let Some(next) = block.get_mut(ifd + 2 + count * 12..ifd + 6 + count * 12) {
        next.reverse();
    }
    Ok(())
}

/// Appends the EXIF block to `out` and returns the entries of its first directory, offsets pointing into `out`.
fn append_exif(out: &mut Vec<u8>, exif: &[u8], little: bool) -> Result<Vec<(u16, [u8; 10])>> {
    let exif_little = match exif.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return Err(corrupt("EXIF block without a TIFF header").with_kind(crate::ErrorKind::BadHeader)),
    };
    let mut block = exif.to_vec();
    if exif_little != little {
        swap_exif_byte_order(&mut block, exif_little)?;
    }
    out.resize(out.len().next_multiple_of(2), 0);
    let base = u32::try_from(out.len()).map_err(|_| Error::unsupported(CODEC, "file above 4 GiB"))?;
    let ifd = exif_u32(&block, little, 4)? as usize;
    rebase_exif_ifd(&mut block, little, ifd, base, 0)?;
    let count = usize::from(exif_u16(&block, little, ifd)?);
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let at = ifd + 2 + i * 12;
        let tag = exif_u16(&block, little, at)?;
        let mut rest = [0u8; 10];
        rest.copy_from_slice(&block[at + 2..at + 12]);
        entries.push((tag, rest));
    }
    out.extend_from_slice(&block);
    Ok(entries)
}

const JXL_SIGNATURE: [u8; 12] = [0, 0, 0, 12, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A];

fn push_box(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) -> Result<()> {
    let size = u32::try_from(body.len() + 8).map_err(|_| Error::unsupported(CODEC, "JPEG XL box above 4 GB"))?;
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    Ok(())
}

/// EXIF (`Exif` box, with the 4-byte TIFF header offset) and XMP (`xml ` box) go behind `ftyp` of the container; a
/// bare codestream is wrapped into a container first. The ICC profile of a JPEG XL file is part of its codestream
/// header, so the codestream is rewritten.
#[cfg(feature = "jxl")]
fn jxl_with_icc(bytes: &[u8], profile: &[u8]) -> Result<Vec<u8>> {
    crate::codecs::jxl_dec::embed_icc(bytes, profile)
}

#[cfg(not(feature = "jxl"))]
fn jxl_with_icc(_: &[u8], _: &[u8]) -> Result<Vec<u8>> {
    Err(Error::unsupported(CODEC, "ICC in JPEG XL without the jxl feature"))
}

fn jxl(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    let with_icc = match &meta.icc {
        Some(profile) => Some(jxl_with_icc(bytes, profile)?),
        None => None,
    };
    let bytes = with_icc.as_deref().unwrap_or(bytes);
    let mut boxes: Vec<([u8; 4], &[u8])> = Vec::new();
    if bytes.starts_with(&JXL_SIGNATURE) {
        let mut at = JXL_SIGNATURE.len();
        while let Some(head) = bytes.get(at..at + 8) {
            let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
            let kind = [head[4], head[5], head[6], head[7]];
            let (header, total) = match size {
                0 => (8, bytes.len() - at),
                1 => {
                    let ext = bytes
                        .get(at + 8..at + 16)
                        .ok_or_else(|| corrupt("truncated box").with_kind(crate::ErrorKind::Truncated))?;
                    let big = u64::from_be_bytes(
                        ext.try_into()
                            .map_err(|_| corrupt("truncated box").with_kind(crate::ErrorKind::Truncated))?,
                    );
                    (16, usize::try_from(big).map_err(|_| corrupt("box too large"))?)
                }
                n => (8, n),
            };
            if total < header {
                return Err(corrupt("bad box size"));
            }
            let body = bytes
                .get(at + header..at.saturating_add(total))
                .ok_or_else(|| corrupt("truncated box").with_kind(crate::ErrorKind::Truncated))?;
            boxes.push((kind, body));
            at += total;
        }
    } else if bytes.starts_with(&[0xFF, 0x0A]) {
        boxes.push((*b"ftyp", b"jxl \0\0\0\0jxl "));
        boxes.push((*b"jxlc", bytes));
    } else {
        return Err(corrupt("not a JPEG XL file").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut out = JXL_SIGNATURE.to_vec();
    let mut inserted = false;
    let insert = |out: &mut Vec<u8>| -> Result<()> {
        if let Some(exif) = &meta.exif {
            let mut body = vec![0, 0, 0, 0];
            body.extend_from_slice(exif);
            push_box(out, *b"Exif", &body)?;
        }
        if let Some(xmp) = &meta.xmp {
            push_box(out, *b"xml ", xmp)?;
        }
        Ok(())
    };
    for (kind, body) in &boxes {
        let content = if kind == b"brob" {
            body.get(..4)
        } else {
            Some(&kind[..])
        };
        let replaced =
            (content == Some(b"Exif") && meta.exif.is_some()) || (content == Some(b"xml ") && meta.xmp.is_some());
        if !replaced {
            if !inserted && matches!(kind, b"jxlc" | b"jxlp") {
                insert(&mut out)?;
                inserted = true;
            }
            push_box(&mut out, *kind, body)?;
        }
    }
    if !inserted {
        insert(&mut out)?;
    }
    Ok(out)
}
