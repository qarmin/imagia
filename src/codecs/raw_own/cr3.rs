//! Canon CR3 container (ISO base media file format with Canon boxes, after Laurent Clévy's description in
//! `canon_cr3.md`): the embedded JPEG renderings are found, the CRX coded sensor data is not decoded. Tracks are walked
//! through `moov/trak/mdia/minf/stbl`, each track's first sample is located by `co64` (or `stco`) and `stsz`; the
//! `PRVW` box of the preview `uuid` holds a smaller JPEG; `CMT1` in the Canon `uuid` of `moov` is a TIFF with the first
//! EXIF directory (orientation).

use super::tiff::{Tiff, first_uint};

const CANON_UUID: [u8; 16] = [
    0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x6A, 0x48,
];
const PREVIEW_UUID: [u8; 16] = [
    0xEA, 0xF4, 0x2B, 0x5E, 0x1C, 0x98, 0x4B, 0x88, 0xB9, 0xFB, 0xB7, 0xDC, 0x40, 0x6E, 0x4D, 0x16,
];
const MAX_DEPTH: usize = 8;

/// The boxes directly inside `data` as (type, body) pairs; stops at the first malformed header.
fn boxes(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0_usize;
    while let Some(head) = data.get(at..at + 8) {
        let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = [head[4], head[5], head[6], head[7]];
        let (size, header) = match size32 {
            0 => (data.len() - at, 8),
            1 => match data.get(at + 8..at + 16) {
                Some(b) => (
                    usize::try_from(u64::from_be_bytes(b.try_into().unwrap_or([0; 8]))).unwrap_or(0),
                    16,
                ),
                None => break,
            },
            s => (s, 8),
        };
        if size < header {
            break;
        }
        let Some(body) = at.checked_add(size).and_then(|end| data.get(at + header..end)) else {
            break;
        };
        out.push((kind, body));
        at += size;
    }
    out
}

fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data).into_iter().find(|(k, _)| k == kind).map(|(_, b)| b)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Offset and size of the first sample of a track.
fn first_sample(trak: &[u8]) -> Option<(usize, usize)> {
    let stbl = [b"mdia", b"minf", b"stbl"]
        .iter()
        .try_fold(trak, |data, kind| child(data, kind))?;
    let stsz = child(stbl, b"stsz")?;
    let size = match be32(stsz, 4)? {
        0 => be32(stsz, 12)?,
        s => s,
    } as usize;
    let offset = if let Some(co64) = child(stbl, b"co64") {
        usize::try_from(u64::from_be_bytes(co64.get(8..16)?.try_into().ok()?)).ok()?
    } else {
        be32(child(stbl, b"stco")?, 8)? as usize
    };
    Some((offset, size))
}

fn jpeg_area(jpeg: &[u8]) -> Option<usize> {
    let (marker, w, h, _) = super::samples::frame_header(jpeg)?;
    (jpeg.starts_with(&[0xFF, 0xD8]) && marker != 0xC3).then_some(w * h)
}

/// The largest embedded JPEG and the EXIF orientation of a CR3 file.
pub(super) fn preview(bytes: &[u8]) -> Option<(&[u8], u16)> {
    let top = boxes(bytes);
    let moov = top.iter().find(|(k, _)| k == b"moov").map(|(_, b)| *b)?;
    let mut candidates: Vec<&[u8]> = boxes(moov)
        .into_iter()
        .filter(|(k, _)| k == b"trak")
        .filter_map(|(_, trak)| {
            let (offset, size) = first_sample(trak)?;
            bytes.get(offset..offset.checked_add(size)?)
        })
        .collect();
    for (kind, body) in &top {
        if kind == b"uuid" && body.get(..16) == Some(&PREVIEW_UUID[..]) {
            let inner = body.get(16..).unwrap_or(&[]);
            if let Some(at) = inner.windows(4).take(64).position(|w| w == b"PRVW") {
                let prvw = &inner[at + 4..];
                let len = be32(prvw, 12).unwrap_or(0) as usize;
                if let Some(jpeg) = prvw.get(16..16 + len) {
                    candidates.push(jpeg);
                }
            }
        }
    }
    let jpeg = candidates
        .into_iter()
        .filter_map(|j| jpeg_area(j).map(|a| (a, j)))
        .max_by_key(|&(a, _)| a)
        .map(|(_, j)| j)?;
    Some((jpeg, orientation(moov).unwrap_or(1)))
}

fn orientation(moov: &[u8]) -> Option<u16> {
    let canon = boxes(moov)
        .into_iter()
        .find(|(k, b)| k == b"uuid" && b.get(..16) == Some(&CANON_UUID[..]))
        .map(|(_, b)| &b[16..])?;
    let cmt1 = child(canon, b"CMT1")?;
    let tiff = Tiff::parse(cmt1).ok()?;
    let ifd0 = tiff.first_ifd().ok()?;
    first_uint(&tiff, &ifd0, 274)
        .and_then(|o| u16::try_from(o).ok())
        .filter(|o| (1..=8).contains(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    }

    #[test]
    fn nested_boxes_are_walked_and_bad_sizes_stop_the_walk() {
        let inner = boxed(b"stsz", &[0; 12]);
        let outer = boxed(b"stbl", &inner);
        let list = boxes(&outer);
        assert_eq!(list.len(), 1);
        assert_eq!(child(list[0].1, b"stsz").map(<[u8]>::len), Some(12));
        assert!(boxes(&[0, 0, 0, 4, b'b', b'a', b'd', b'!']).is_empty());
        assert!(boxes(&[0, 0, 0, 200, b'b', b'i', b'g', b'!']).is_empty());
    }
}
