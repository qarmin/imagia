//! `BigTIFF` (8-byte offsets, 20-byte directory entries): the edited directories are copied to the end of the file with
//! some tags replaced or removed; the image data stays where it is.

use super::corrupt;
pub(super) use crate::metadata::big_tiff::is_big;
use crate::{
    Metadata, Result,
    meta::Ifd,
    metadata::big_tiff::{
        COUNT_SIZE, ENTRY_SIZE, HEADER_OFFSET_AT, INLINE_SIZE, POINTER_KIND, TAG_EXIF_IFD, TAG_GPS_IFD, TAG_ICC,
        TAG_INTEROP_IFD, TAG_XMP, TYPE_BYTE, TYPE_UNDEFINED, first_directory, pointer, uint,
    },
    prelude::*,
};

const POINTER_SIZE: usize = 8;

/// A tag of a directory to set (`Some`) or remove (`None`); `count` is the number of elements of type `kind` in
/// `value`.
pub(crate) struct Change {
    pub tag: u16,
    pub kind: u16,
    pub count: u64,
    pub value: Option<Vec<u8>>,
}

impl Change {
    pub(crate) fn bytes(tag: u16, kind: u16, value: Option<Vec<u8>>) -> Self {
        Self {
            tag,
            kind,
            count: value.as_ref().map_or(0, |v| v.len() as u64),
            value,
        }
    }
}

#[cfg(feature = "metadata")]
fn exif_changes(bytes: &[u8], meta: &Metadata) -> Result<Vec<(Ifd, Change)>> {
    Ok(match &meta.exif {
        Some(block) => crate::meta::Exif::parse(block)?.big_tiff_changes_all(bytes[0] == b'I'),
        None => Vec::new(),
    })
}

#[cfg(not(feature = "metadata"))]
fn exif_changes(_: &[u8], meta: &Metadata) -> Result<Vec<(Ifd, Change)>> {
    if meta.exif.is_some() {
        return Err(crate::Error::unsupported(
            super::CODEC,
            "EXIF in BigTIFF files without the metadata feature",
        ));
    }
    Ok(Vec::new())
}

pub(super) fn embed(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    let blocks = [(TAG_ICC, TYPE_UNDEFINED, &meta.icc), (TAG_XMP, TYPE_BYTE, &meta.xmp)];
    let mut tree = exif_changes(bytes, meta)?;
    tree.retain(|(ifd, change)| {
        let given_apart = blocks.iter().any(|(tag, _, data)| *tag == change.tag && data.is_some());
        *ifd != Ifd::Primary || !given_apart && !crate::meta::describes_image(change.tag)
    });
    tree.extend(blocks.into_iter().filter_map(|(tag, kind, data)| {
        let change = Change::bytes(tag, kind, Some(data.clone()?));
        Some((Ifd::Primary, change))
    }));
    edit_tree(bytes, &tree)
}

fn put(little: bool, v: u64, size: usize) -> Vec<u8> {
    if little {
        v.to_le_bytes()[..size].to_vec()
    } else {
        v.to_be_bytes()[8 - size..].to_vec()
    }
}

#[cfg(feature = "metadata")]
pub(crate) fn edit(bytes: &[u8], changes: Vec<Change>) -> Result<Vec<u8>> {
    edit_tree(
        bytes,
        &changes.into_iter().map(|c| (Ifd::Primary, c)).collect::<Vec<_>>(),
    )
}

/// Applies the changes of each directory; the Exif, GPS and interoperability directories are copied too and their
/// pointers updated.
pub(crate) fn edit_tree(bytes: &[u8], tree: &[(Ifd, Change)]) -> Result<Vec<u8>> {
    let little = bytes[0] == b'I';
    let primary = first_directory(bytes)
        .ok_or_else(|| corrupt("truncated BigTIFF header").with_kind(crate::ErrorKind::Truncated))?;
    let exif = pointer(bytes, primary, TAG_EXIF_IFD);
    let take = |ifd: Ifd| {
        tree.iter()
            .filter(|(i, _)| *i == ifd)
            .map(|(_, c)| Change {
                tag: c.tag,
                kind: c.kind,
                count: c.count,
                value: c.value.clone(),
            })
            .collect::<Vec<_>>()
    };
    let mut out = bytes.to_vec();
    let pointer_change = |tag: u16, offset: u64| Change {
        tag,
        kind: POINTER_KIND,
        count: 1,
        value: Some(put(little, offset, POINTER_SIZE)),
    };
    let mut exif_changes = take(Ifd::Exif);
    let interop_changes = take(Ifd::Interop);
    if !interop_changes.is_empty() {
        let at = exif.and_then(|e| pointer(bytes, e, TAG_INTEROP_IFD));
        let new = rewrite(bytes, &mut out, at, &interop_changes)?;
        exif_changes.push(pointer_change(TAG_INTEROP_IFD, new));
    }
    let mut primary_changes = take(Ifd::Primary);
    let gps_changes = take(Ifd::Gps);
    if !gps_changes.is_empty() {
        let at = pointer(bytes, primary, TAG_GPS_IFD);
        let new = rewrite(bytes, &mut out, at, &gps_changes)?;
        primary_changes.push(pointer_change(TAG_GPS_IFD, new));
    }
    if !exif_changes.is_empty() {
        let new = rewrite(bytes, &mut out, exif, &exif_changes)?;
        primary_changes.push(pointer_change(TAG_EXIF_IFD, new));
    }
    let new = rewrite(bytes, &mut out, Some(primary), &primary_changes)?;
    out[HEADER_OFFSET_AT..HEADER_OFFSET_AT + 8].copy_from_slice(&put(little, new, 8));
    Ok(out)
}

/// Appends the directory at `ifd` (an empty one when `None`) with `changes` applied to `out` and returns its offset.
fn rewrite(bytes: &[u8], out: &mut Vec<u8>, ifd: Option<usize>, changes: &[Change]) -> Result<u64> {
    let little = bytes[0] == b'I';
    let put = |v: u64, size: usize| put(little, v, size);
    let read = |at: usize, size: usize| {
        uint(bytes, at, size)
            .ok_or_else(|| corrupt("truncated BigTIFF directory").with_kind(crate::ErrorKind::Truncated))
    };
    let to_usize = |v: u64| usize::try_from(v).map_err(|_| corrupt("BigTIFF offset out of range"));
    let (ifd, count, next) = match ifd {
        Some(ifd) => {
            let count = to_usize(read(ifd, COUNT_SIZE)?)?;
            let entries_end = count
                .checked_mul(ENTRY_SIZE)
                .and_then(|n| n.checked_add(ifd + COUNT_SIZE))
                .ok_or_else(|| corrupt("BigTIFF directory out of range"))?;
            (ifd, count, read(entries_end, 8)?)
        }
        None => (0, 0, 0),
    };
    let mut entries: Vec<(u16, &[u8])> = Vec::with_capacity(count + changes.len());
    for i in 0..count {
        let at = ifd + COUNT_SIZE + i * ENTRY_SIZE;
        let tag = read(at, 2)? as u16;
        if !changes.iter().any(|c| c.tag == tag) {
            let rest = bytes
                .get(at + 2..at + ENTRY_SIZE)
                .ok_or_else(|| corrupt("truncated BigTIFF directory").with_kind(crate::ErrorKind::Truncated))?;
            entries.push((tag, rest));
        }
    }
    let mut added: Vec<(u16, Vec<u8>)> = Vec::new();
    for change in changes {
        let Some(data) = change.value.as_deref() else { continue };
        let mut rest = Vec::with_capacity(ENTRY_SIZE - 2);
        rest.extend(put(u64::from(change.kind), 2));
        rest.extend(put(change.count, 8));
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
    Ok(new_ifd)
}
