//! `BigTIFF` (8-byte offsets, 20-byte directory entries): the first directory is copied to the end of the file with
//! some tags replaced or removed; the image data stays where it is.

use super::{CODEC, corrupt};
pub(super) use crate::metadata::big_tiff::is_big;
use crate::{
    Error, Metadata, Result,
    metadata::big_tiff::{
        COUNT_SIZE, ENTRY_SIZE, HEADER_OFFSET_AT, INLINE_SIZE, TAG_ICC, TAG_XMP, TYPE_BYTE, TYPE_UNDEFINED,
        first_directory, uint,
    },
};

/// A tag of the first directory to set (`Some`) or remove (`None`).
pub(crate) struct Change<'a> {
    pub tag: u16,
    pub kind: u16,
    pub value: Option<&'a [u8]>,
}

pub(super) fn embed(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    if meta.exif.is_some() {
        return Err(Error::unsupported(CODEC, "EXIF in BigTIFF files"));
    }
    let changes: Vec<Change> = [(TAG_ICC, TYPE_UNDEFINED, &meta.icc), (TAG_XMP, TYPE_BYTE, &meta.xmp)]
        .into_iter()
        .filter_map(|(tag, kind, data)| {
            data.as_deref().map(|value| Change {
                tag,
                kind,
                value: Some(value),
            })
        })
        .collect();
    edit(bytes, &changes)
}

pub(crate) fn edit(bytes: &[u8], changes: &[Change]) -> Result<Vec<u8>> {
    let little = bytes[0] == b'I';
    let put = |v: u64, size: usize| -> Vec<u8> {
        if little {
            v.to_le_bytes()[..size].to_vec()
        } else {
            v.to_be_bytes()[8 - size..].to_vec()
        }
    };
    let read = |at: usize, size: usize| uint(bytes, at, size).ok_or_else(|| corrupt("truncated BigTIFF directory"));
    let to_usize = |v: u64| usize::try_from(v).map_err(|_| corrupt("BigTIFF offset out of range"));
    let ifd = first_directory(bytes).ok_or_else(|| corrupt("truncated BigTIFF header"))?;
    let count = to_usize(read(ifd, COUNT_SIZE)?)?;
    let entries_end = count
        .checked_mul(ENTRY_SIZE)
        .and_then(|n| n.checked_add(ifd + COUNT_SIZE))
        .ok_or_else(|| corrupt("BigTIFF directory out of range"))?;
    let next = read(entries_end, 8)?;
    let mut entries: Vec<(u16, &[u8])> = Vec::with_capacity(count + changes.len());
    for i in 0..count {
        let at = ifd + COUNT_SIZE + i * ENTRY_SIZE;
        let tag = read(at, 2)? as u16;
        if !changes.iter().any(|c| c.tag == tag) {
            let rest = bytes
                .get(at + 2..at + ENTRY_SIZE)
                .ok_or_else(|| corrupt("truncated BigTIFF directory"))?;
            entries.push((tag, rest));
        }
    }
    let mut out = bytes.to_vec();
    let mut added: Vec<(u16, Vec<u8>)> = Vec::new();
    for change in changes {
        let Some(data) = change.value else { continue };
        let mut rest = Vec::with_capacity(ENTRY_SIZE - 2);
        rest.extend(put(u64::from(change.kind), 2));
        rest.extend(put(data.len() as u64, 8));
        if data.len() <= INLINE_SIZE {
            rest.extend_from_slice(data);
            rest.resize(ENTRY_SIZE - 2, 0);
        } else {
            out.resize(out.len().next_multiple_of(2), 0);
            rest.extend(put(out.len() as u64, 8));
            out.extend_from_slice(data);
        }
        added.push((change.tag, rest));
    }
    entries.extend(added.iter().map(|(tag, rest)| (*tag, rest.as_slice())));
    entries.sort_by_key(|e| e.0);
    out.resize(out.len().next_multiple_of(2), 0);
    let new_ifd = out.len() as u64;
    out.extend(put(entries.len() as u64, COUNT_SIZE));
    for (tag, rest) in &entries {
        out.extend(put(u64::from(*tag), 2));
        out.extend_from_slice(rest);
    }
    out.extend(put(next, 8));
    out[HEADER_OFFSET_AT..HEADER_OFFSET_AT + 8].copy_from_slice(&put(new_ifd, 8));
    Ok(out)
}
