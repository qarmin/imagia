use super::{
    Kind, Segment,
    util::{be32, corrupt},
};
use crate::Result;

const CODEC: &str = "jxl metadata";

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    if bytes.starts_with(&[0xFF, 0x0A]) {
        return Ok(());
    }
    let mut at = 0;
    while at < bytes.len() {
        let size =
            be32(bytes, at).ok_or_else(|| corrupt(CODEC, "truncated box").with_kind(crate::ErrorKind::Truncated))?;
        let tag: [u8; 4] = bytes
            .get(at + 4..at + 8)
            .and_then(|t| t.try_into().ok())
            .ok_or_else(|| corrupt(CODEC, "truncated box").with_kind(crate::ErrorKind::Truncated))?;
        let (header, total) = match size {
            0 => (8, bytes.len() - at),
            1 => {
                let wide = bytes
                    .get(at + 8..at + 16)
                    .and_then(|w| w.try_into().ok())
                    .map(u64::from_be_bytes)
                    .and_then(|w| usize::try_from(w).ok())
                    .ok_or_else(|| corrupt(CODEC, "truncated box").with_kind(crate::ErrorKind::Truncated))?;
                (16, wide)
            }
            n => (8, n),
        };
        let end = at.checked_add(total).filter(|&e| total >= header && e <= bytes.len());
        let end = end.ok_or_else(|| corrupt(CODEC, "box size out of range"))?;
        let data = at + header..end;
        let (kind, label, payload) = match &tag {
            b"Exif" => {
                let offset = be32(bytes, data.start).unwrap_or(usize::MAX);
                let start = data.start.saturating_add(4).saturating_add(offset).min(end);
                (Kind::Exif, "Exif", start..end)
            }
            b"xml " => (Kind::Xmp, "xml ", data),
            b"jumb" => (Kind::Other, "jumb", data),
            b"brob" => match bytes.get(data).and_then(|d| d.get(..4)) {
                Some(b"Exif") => (Kind::Exif, "brob", 0..0),
                Some(b"xml ") => (Kind::Xmp, "brob", 0..0),
                Some(b"jumb") => (Kind::Other, "brob", 0..0),
                _ => {
                    at = end;
                    continue;
                }
            },
            _ => {
                at = end;
                continue;
            }
        };
        out.push(Segment {
            kind,
            label,
            range: at..end,
            payload,
        });
        at = end;
    }
    Ok(())
}

/// `None` for a codestream without container: it has nowhere to put EXIF.
pub(super) fn frame_exif(tiff: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(tiff.len() + 12).ok()?;
    let mut out = size.to_be_bytes().to_vec();
    out.extend_from_slice(b"Exif\0\0\0\0");
    out.extend_from_slice(tiff);
    Some(out)
}

/// The end of the file, or before the last box when that one runs to the end of the file; a bare codestream has no boxes.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    if bytes.starts_with(&[0xFF, 0x0A]) {
        return None;
    }
    let mut at = 0;
    while let Some(size) = be32(bytes, at) {
        let total = match size {
            0 => return Some(at),
            1 => be32(bytes, at + 12).filter(|_| be32(bytes, at + 8) == Some(0))?,
            n => n,
        };
        at = at.checked_add(total.max(8))?;
    }
    Some(bytes.len())
}

pub(super) fn frame_xmp(xml: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(xml.len() + 8).ok()?;
    let mut out = size.to_be_bytes().to_vec();
    out.extend_from_slice(b"xml ");
    out.extend_from_slice(xml);
    Some(out)
}

/// The TIFF part of a `brob` box (body without the box header) that wraps an `Exif` box; `None` for other contents.
pub(super) fn brob_exif(body: &[u8]) -> Option<Vec<u8>> {
    let data = unpack_brob(body, *b"Exif")?;
    let offset = be32(&data, 0)?;
    data.get(4usize.checked_add(offset)?..).map(<[u8]>::to_vec)
}

/// The packet of a `brob` box that wraps an `xml ` box.
pub(super) fn brob_xmp(body: &[u8]) -> Option<Vec<u8>> {
    unpack_brob(body, *b"xml ")
}

fn unpack_brob(body: &[u8], kind: [u8; 4]) -> Option<Vec<u8>> {
    use std::io::Read;

    const LIMIT: u64 = 64 << 20;
    let (inner, compressed) = body.split_at_checked(4)?;
    if inner != kind.as_slice() {
        return None;
    }
    let mut data = Vec::new();
    brotli_decompressor::Decompressor::new(compressed, 4096)
        .take(LIMIT)
        .read_to_end(&mut data)
        .ok()?;
    Some(data)
}
