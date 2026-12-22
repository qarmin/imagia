//! Reading the first directory of a `BigTIFF` file (20-byte entries, 8-byte offsets).

use super::Metadata;
use crate::{ops::Orientation, prelude::*};

pub(crate) const HEADER_OFFSET_AT: usize = 8;
pub(crate) const COUNT_SIZE: usize = 8;
pub(crate) const ENTRY_SIZE: usize = 20;
pub(crate) const INLINE_SIZE: usize = 8;
pub(crate) const TAG_ICC: u16 = 34675;
pub(crate) const TAG_XMP: u16 = 700;
pub(crate) const TAG_EXIF_IFD: u16 = 0x8769;
pub(crate) const TAG_GPS_IFD: u16 = 0x8825;
pub(crate) const TAG_INTEROP_IFD: u16 = 0xA005;
const TYPE_LONG8: u16 = 16;
const TYPE_SLONG8: u16 = 17;
const TYPE_IFD8: u16 = 18;
const LONG_SIZE: usize = 4;
const TAG_ORIENTATION: u16 = 0x0112;
pub(crate) const TYPE_BYTE: u16 = 1;
const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
pub(crate) const TYPE_UNDEFINED: u16 = 7;

pub(crate) fn is_big(bytes: &[u8]) -> bool {
    matches!(bytes.get(..4), Some(b"II+\0" | b"MM\0+"))
}

pub(crate) fn uint(bytes: &[u8], at: usize, size: usize) -> Option<u64> {
    let raw = bytes.get(at..at.checked_add(size)?)?;
    let mut buf = [0u8; 8];
    if bytes[0] == b'I' {
        buf[..size].copy_from_slice(raw);
        Some(u64::from_le_bytes(buf))
    } else {
        buf[8 - size..].copy_from_slice(raw);
        Some(u64::from_be_bytes(buf))
    }
}

pub(crate) struct Entry {
    pub tag: u16,
    pub kind: u16,
    pub count: u64,
    /// Position of the 8-byte value or offset field.
    pub field: usize,
}

pub(crate) fn first_directory(bytes: &[u8]) -> Option<usize> {
    uint(bytes, HEADER_OFFSET_AT, 8).and_then(|o| usize::try_from(o).ok())
}

pub(crate) fn entries(bytes: &[u8]) -> Vec<Entry> {
    first_directory(bytes)
        .map(|ifd| entries_at(bytes, ifd))
        .unwrap_or_default()
}

pub(crate) fn entries_at(bytes: &[u8], ifd: usize) -> Vec<Entry> {
    let mut out = Vec::new();
    let count = uint(bytes, ifd, COUNT_SIZE).unwrap_or(0);
    for i in 0..usize::try_from(count).unwrap_or(0) {
        let at = ifd + COUNT_SIZE + i * ENTRY_SIZE;
        let (Some(tag), Some(kind), Some(n)) = (uint(bytes, at, 2), uint(bytes, at + 2, 2), uint(bytes, at + 4, 8))
        else {
            break;
        };
        out.push(Entry {
            tag: tag as u16,
            kind: kind as u16,
            count: n,
            field: at + 12,
        });
    }
    out
}

/// The offset stored in a directory pointer tag (LONG, IFD or the 8-byte variants) of the directory at `ifd`.
pub(crate) fn pointer(bytes: &[u8], ifd: usize, tag: u16) -> Option<usize> {
    let entry = entries_at(bytes, ifd).into_iter().find(|e| e.tag == tag)?;
    let size = if matches!(entry.kind, TYPE_LONG8 | TYPE_SLONG8 | TYPE_IFD8) {
        INLINE_SIZE
    } else {
        LONG_SIZE
    };
    usize::try_from(uint(bytes, entry.field, size)?).ok()
}

pub(crate) const POINTER_KIND: u16 = TYPE_IFD8;

/// The bytes of a value of `size` bytes, inline or at the offset in its field.
pub(crate) fn value_bytes<'a>(bytes: &'a [u8], entry: &Entry, size: usize) -> Option<&'a [u8]> {
    if size <= INLINE_SIZE {
        bytes.get(entry.field..entry.field + size)
    } else {
        let offset = usize::try_from(uint(bytes, entry.field, 8)?).ok()?;
        bytes.get(offset..offset.checked_add(size)?)
    }
}

/// The bytes of a byte, ASCII or undefined typed value of the first directory.
pub(crate) fn raw_value(bytes: &[u8], tag: u16) -> Option<&[u8]> {
    let entry = entries(bytes).into_iter().find(|e| e.tag == tag)?;
    if !matches!(entry.kind, TYPE_BYTE | TYPE_ASCII | TYPE_UNDEFINED) {
        return None;
    }
    let size = usize::try_from(entry.count).ok()?;
    value_bytes(bytes, &entry, size)
}

pub(super) fn read(bytes: &[u8]) -> Metadata {
    let mut meta = Metadata {
        icc: raw_value(bytes, TAG_ICC).map(<[u8]>::to_vec),
        xmp: raw_value(bytes, TAG_XMP).map(<[u8]>::to_vec),
        ..Metadata::default()
    };
    meta.orientation = entries(bytes)
        .into_iter()
        .find(|e| e.tag == TAG_ORIENTATION && e.kind == TYPE_SHORT && e.count == 1)
        .and_then(|e| uint(bytes, e.field, 2))
        .and_then(|v| Orientation::from_exif(v as u16));
    meta
}
