//! Writing EXIF, ICC and XMP into finished JPEG, PNG and WebP files (ICC and XMP only for classic TIFF), without
//! touching the pixel data. Existing segments of the kinds being written are replaced.

use crate::{Error, Format, Metadata, Result};

const CODEC: &str = "metadata";
const XMP_JPEG: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ICC_JPEG: &[u8] = b"ICC_PROFILE\0";
const MAX_SEGMENT: usize = 65533;

/// Returns `bytes` with the EXIF, ICC profile and XMP packet of `meta` embedded (`None` fields are left as they are
/// in the file). `exif` starts at the TIFF header, as `metadata` returns it.
pub fn embed_metadata(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    match Format::detect(bytes).ok_or(Error::UnknownFormat)? {
        Format::Jpeg => jpeg(bytes, meta),
        #[cfg(feature = "png")]
        Format::Png => crate::codecs::png_embed_metadata(bytes, meta),
        Format::Webp => webp(bytes, meta),
        Format::Tiff => tiff(bytes, meta),
        other => Err(Error::unsupported(CODEC, format!("writing into {other:?} files"))),
    }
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
        let segment = bytes
            .get(at..at + 2 + len)
            .ok_or_else(|| corrupt("truncated segment"))?;
        let body = &segment[4..];
        let replaced = (marker == 0xE1 && meta.exif.is_some() && body.starts_with(b"Exif\0\0"))
            || (marker == 0xE1 && meta.xmp.is_some() && body.starts_with(XMP_JPEG))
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
        return Err(corrupt("not a WebP file"));
    }
    let mut chunks: Vec<([u8; 4], &[u8])> = Vec::new();
    let mut at = 12;
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let body = bytes
            .get(at + 8..at + 8 + len)
            .ok_or_else(|| corrupt("truncated chunk"))?;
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
        if kind != b"ICCP" {
            push_chunk(&mut body, kind, data);
        }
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
    Ok(out)
}

/// Classic TIFF: the first directory is copied to the end of the file with the ICC profile (tag 34675) and XMP packet
/// (tag 700) added; the image data stays where it is. EXIF would need its own directory, so it is refused.
fn tiff(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    if meta.exif.is_some() {
        return Err(Error::unsupported(CODEC, "EXIF in TIFF files"));
    }
    let little = match bytes.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return Err(Error::unsupported(CODEC, "only classic TIFF")),
    };
    let u16_at = |at: usize| -> Result<u16> {
        let b: [u8; 2] = bytes
            .get(at..at + 2)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| corrupt("truncated IFD"))?;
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
            .ok_or_else(|| corrupt("truncated IFD"))?;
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
        let replaced = (tag == 34675 && meta.icc.is_some()) || (tag == 700 && meta.xmp.is_some());
        if !replaced {
            let mut rest = [0u8; 10];
            rest.copy_from_slice(bytes.get(at + 2..at + 12).ok_or_else(|| corrupt("truncated IFD"))?);
            entries.push((tag, rest));
        }
    }
    let mut out = bytes.to_vec();
    for (tag, kind, data) in [(34675u16, 7u16, &meta.icc), (700, 1, &meta.xmp)] {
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
