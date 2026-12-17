//! `BigTIFF` (8-byte offsets, 20-byte directory entries): the first directory is copied to the end of the file with the
//! ICC profile and XMP packet replaced; the image data stays where it is.

use super::{CODEC, corrupt};
use crate::{Error, Metadata, Result};

const HEADER_OFFSET_AT: usize = 8;
const COUNT_SIZE: usize = 8;
const ENTRY_SIZE: usize = 20;
const INLINE_SIZE: usize = 8;
const TAG_ICC: u16 = 34675;
const TAG_XMP: u16 = 700;
const TYPE_BYTE: u16 = 1;
const TYPE_UNDEFINED: u16 = 7;

pub(super) fn is_big(bytes: &[u8]) -> bool {
    matches!(bytes.get(..4), Some(b"II+\0" | b"MM\0+"))
}

pub(super) fn embed(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    if meta.exif.is_some() {
        return Err(Error::unsupported(CODEC, "EXIF in BigTIFF files"));
    }
    let little = bytes[0] == b'I';
    let read = |at: usize, size: usize| -> Result<u64> {
        let raw = bytes
            .get(at..at + size)
            .ok_or_else(|| corrupt("truncated BigTIFF directory"))?;
        let mut buf = [0u8; 8];
        if little {
            buf[..size].copy_from_slice(raw);
            Ok(u64::from_le_bytes(buf))
        } else {
            buf[8 - size..].copy_from_slice(raw);
            Ok(u64::from_be_bytes(buf))
        }
    };
    let put = |v: u64, size: usize| -> Vec<u8> {
        if little {
            v.to_le_bytes()[..size].to_vec()
        } else {
            v.to_be_bytes()[8 - size..].to_vec()
        }
    };
    let to_usize = |v: u64| usize::try_from(v).map_err(|_| corrupt("BigTIFF offset out of range"));
    let ifd = to_usize(read(HEADER_OFFSET_AT, 8)?)?;
    let count = to_usize(read(ifd, COUNT_SIZE)?)?;
    let entries_end = count
        .checked_mul(ENTRY_SIZE)
        .and_then(|n| n.checked_add(ifd + COUNT_SIZE))
        .ok_or_else(|| corrupt("BigTIFF directory out of range"))?;
    let next = read(entries_end, 8)?;
    let mut entries: Vec<(u16, &[u8])> = Vec::with_capacity(count + 2);
    for i in 0..count {
        let at = ifd + COUNT_SIZE + i * ENTRY_SIZE;
        let tag = read(at, 2)? as u16;
        let replaced = (tag == TAG_ICC && meta.icc.is_some()) || (tag == TAG_XMP && meta.xmp.is_some());
        if !replaced {
            let rest = bytes
                .get(at + 2..at + ENTRY_SIZE)
                .ok_or_else(|| corrupt("truncated BigTIFF directory"))?;
            entries.push((tag, rest));
        }
    }
    let mut out = bytes.to_vec();
    let mut added: Vec<(u16, Vec<u8>)> = Vec::new();
    for (tag, kind, data) in [(TAG_ICC, TYPE_UNDEFINED, &meta.icc), (TAG_XMP, TYPE_BYTE, &meta.xmp)] {
        let Some(data) = data else { continue };
        let mut rest = Vec::with_capacity(ENTRY_SIZE - 2);
        rest.extend(put(u64::from(kind), 2));
        rest.extend(put(data.len() as u64, 8));
        if data.len() <= INLINE_SIZE {
            rest.extend_from_slice(data);
            rest.resize(ENTRY_SIZE - 2, 0);
        } else {
            out.resize(out.len().next_multiple_of(2), 0);
            rest.extend(put(out.len() as u64, 8));
            out.extend_from_slice(data);
        }
        added.push((tag, rest));
    }
    let mut all: Vec<(u16, &[u8])> = entries;
    all.extend(added.iter().map(|(tag, rest)| (*tag, rest.as_slice())));
    all.sort_by_key(|e| e.0);
    out.resize(out.len().next_multiple_of(2), 0);
    let new_ifd = out.len() as u64;
    out.extend(put(all.len() as u64, COUNT_SIZE));
    for (tag, rest) in &all {
        out.extend(put(u64::from(*tag), 2));
        out.extend_from_slice(rest);
    }
    out.extend(put(next, 8));
    out[HEADER_OFFSET_AT..HEADER_OFFSET_AT + 8].copy_from_slice(&put(new_ifd, 8));
    Ok(out)
}
