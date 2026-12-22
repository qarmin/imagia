use super::{
    Kind, Segment,
    util::{corrupt, le32},
};
use crate::{Result, prelude::*};

const CODEC: &str = "webp metadata";
const FLAG_ICC: u8 = 0x20;
const FLAG_EXIF: u8 = 0x08;
const FLAG_XMP: u8 = 0x04;

fn chunks(bytes: &[u8], mut each: impl FnMut(&[u8], usize, usize)) -> Result<()> {
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let len = le32(bytes, at + 4)
            .ok_or_else(|| corrupt(CODEC, "truncated chunk").with_kind(crate::ErrorKind::Truncated))?;
        let end = at
            .checked_add(8)
            .and_then(|e| e.checked_add(len))
            .and_then(|e| e.checked_add(len & 1))
            .filter(|&e| e <= bytes.len() + (len & 1))
            .ok_or_else(|| corrupt(CODEC, "chunk length out of range"))?;
        if at + 8 + len > bytes.len() {
            return Err(corrupt(CODEC, "chunk length out of range"));
        }
        each(&bytes[at..at + 4], at, end.min(bytes.len()));
        at = end;
    }
    Ok(())
}

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    chunks(bytes, |tag, start, end| {
        let (kind, label, skip) = match tag {
            b"EXIF" if bytes[start + 8..].starts_with(b"Exif\0\0") => (Kind::Exif, "EXIF", 6),
            b"EXIF" => (Kind::Exif, "EXIF", 0),
            b"XMP " => (Kind::Xmp, "XMP ", 0),
            b"ICCP" => (Kind::Icc, "ICCP", 0),
            b"IPTC" => (Kind::Iptc, "IPTC", 0),
            _ => return,
        };
        let data_end = start + 8 + le32(bytes, start + 4).unwrap_or(0);
        out.push(Segment {
            kind,
            label,
            range: start..end,
            payload: start + 8 + skip..data_end,
        });
    })
}

pub(super) fn frame_xmp(xml: &[u8]) -> Vec<u8> {
    frame_chunk(*b"XMP ", xml)
}

pub(super) fn frame_exif(tiff: &[u8]) -> Vec<u8> {
    frame_chunk(*b"EXIF", tiff)
}

pub(super) fn frame_iptc(datasets: &[u8]) -> Vec<u8> {
    frame_chunk(*b"IPTC", datasets)
}

fn frame_chunk(tag: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// The RIFF size and the metadata flags of the VP8X chunk after chunks were cut out or replaced.
pub(super) fn finish(out: &mut [u8]) -> Result<()> {
    let mut flags = 0;
    let mut vp8x = None;
    chunks(out, |tag, start, _| match tag {
        b"VP8X" => vp8x = Some(start + 8),
        b"ICCP" => flags |= FLAG_ICC,
        b"EXIF" => flags |= FLAG_EXIF,
        b"XMP " => flags |= FLAG_XMP,
        _ => {}
    })?;
    if let Some(at) = vp8x
        && let Some(byte) = out.get_mut(at)
    {
        *byte = (*byte & !(FLAG_ICC | FLAG_EXIF | FLAG_XMP)) | flags;
    }
    let size = u32::try_from(out.len() - 8).map_err(|_| corrupt(CODEC, "file too large"))?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(())
}

/// The end of the file; only extended files (VP8X) can carry EXIF.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    (bytes.get(12..16) == Some(b"VP8X")).then_some(bytes.len())
}
