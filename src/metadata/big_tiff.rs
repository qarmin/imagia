//! ICC profile, XMP packet and orientation of the first directory of a `BigTIFF` file (20-byte entries, 8-byte offsets).

use super::Metadata;
use crate::ops::Orientation;

const HEADER_OFFSET_AT: usize = 8;
const COUNT_SIZE: usize = 8;
const ENTRY_SIZE: usize = 20;
const INLINE_SIZE: usize = 8;
const TAG_ICC: u16 = 34675;
const TAG_XMP: u16 = 700;
const TAG_ORIENTATION: u16 = 0x0112;
const TYPE_BYTE: u16 = 1;
const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
const TYPE_UNDEFINED: u16 = 7;

pub(super) fn is_big(bytes: &[u8]) -> bool {
    matches!(bytes.get(..4), Some(b"II+\0" | b"MM\0+"))
}

pub(super) fn read(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata::default();
    let little = bytes[0] == b'I';
    let uint = |at: usize, size: usize| -> Option<u64> {
        let raw = bytes.get(at..at.checked_add(size)?)?;
        let mut buf = [0u8; 8];
        if little {
            buf[..size].copy_from_slice(raw);
            Some(u64::from_le_bytes(buf))
        } else {
            buf[8 - size..].copy_from_slice(raw);
            Some(u64::from_be_bytes(buf))
        }
    };
    let Some(ifd) = uint(HEADER_OFFSET_AT, 8).and_then(|o| usize::try_from(o).ok()) else {
        return meta;
    };
    let count = uint(ifd, COUNT_SIZE).unwrap_or(0);
    for i in 0..count as usize {
        let at = ifd + COUNT_SIZE + i * ENTRY_SIZE;
        let (Some(tag), Some(kind), Some(n)) = (uint(at, 2), uint(at + 2, 2), uint(at + 4, 8)) else {
            break;
        };
        let (tag, kind) = (tag as u16, kind as u16);
        let field = at + 12;
        if tag == TAG_ORIENTATION && kind == TYPE_SHORT && n == 1 {
            meta.orientation = uint(field, 2).and_then(|v| Orientation::from_exif(v as u16));
            continue;
        }
        if !matches!(kind, TYPE_BYTE | TYPE_ASCII | TYPE_UNDEFINED) || !matches!(tag, TAG_ICC | TAG_XMP) {
            continue;
        }
        let Ok(size) = usize::try_from(n) else { continue };
        let data = if size <= INLINE_SIZE {
            bytes.get(field..field + size)
        } else {
            uint(field, 8)
                .and_then(|o| usize::try_from(o).ok())
                .and_then(|o| bytes.get(o..o.checked_add(size)?))
        };
        match (tag, data) {
            (TAG_ICC, Some(d)) => meta.icc = Some(d.to_vec()),
            (TAG_XMP, Some(d)) => meta.xmp = Some(d.to_vec()),
            _ => {}
        }
    }
    meta
}
