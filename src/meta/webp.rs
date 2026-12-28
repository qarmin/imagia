use super::{
    Kind, Segment,
    util::{corrupt, le32},
};
use crate::{Result, prelude::*};

const CODEC: &str = "webp metadata";
const FLAG_ICC: u8 = 0x20;
const FLAG_EXIF: u8 = 0x08;
const FLAG_XMP: u8 = 0x04;

/// The end of the RIFF data as the header states it, the end of the file when that makes no sense.
pub(crate) fn riff_end(bytes: &[u8]) -> usize {
    le32(bytes, 4)
        .and_then(|len| len.checked_add(8))
        .filter(|&end| end >= 12 && end <= bytes.len())
        .unwrap_or(bytes.len())
}

/// Calls `each` for every chunk and returns where the chunks end; bytes behind the RIFF data that are not a chunk are
/// left alone.
fn chunks(bytes: &[u8], mut each: impl FnMut(&[u8], usize, usize)) -> Result<usize> {
    let riff_end = riff_end(bytes);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let foreign = at >= riff_end && !bytes[at..at + 4].iter().all(|b| (b' '..=b'~').contains(b));
        if foreign {
            return Ok(at);
        }
        let len = le32(bytes, at + 4)
            .ok_or_else(|| corrupt(CODEC, "truncated chunk").with_kind(crate::ErrorKind::Truncated))?;
        let end = at
            .checked_add(8)
            .and_then(|e| e.checked_add(len))
            .and_then(|e| e.checked_add(len & 1))
            .filter(|&e| e <= bytes.len() + (len & 1));
        let Some(end) = end else {
            if at >= riff_end {
                return Ok(at);
            }
            return Err(corrupt(CODEC, "chunk length out of range"));
        };
        each(&bytes[at..at + 4], at, end.min(bytes.len()));
        at = end;
    }
    Ok(at.min(bytes.len()))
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
    .map(drop)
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

/// The RIFF size and the metadata flags of the VP8X chunk after chunks of a file of `old_len` bytes were cut out or
/// replaced.
pub(super) fn finish(out: &mut [u8], old_len: usize) -> Result<()> {
    let old_size = le32(out, 4).unwrap_or(0);
    let size = (old_size + 8 <= old_len).then(|| (old_size + out.len()).checked_sub(old_len));
    put_size(out, size.flatten().unwrap_or(out.len() - 8))?;
    let mut flags = 0;
    let mut vp8x = None;
    let end = chunks(out, |tag, start, _| match tag {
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
    put_size(out, end - 8)
}

fn put_size(out: &mut [u8], size: usize) -> Result<()> {
    let size = u32::try_from(size).map_err(|_| corrupt(CODEC, "file too large"))?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(())
}

/// The end of the RIFF data; only extended files (VP8X) can carry EXIF.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    if bytes.get(12..16) != Some(b"VP8X") {
        return None;
    }
    chunks(bytes, |_, _, _| {}).ok()
}
