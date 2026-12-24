//! `BigTIFF` files as EXIF blocks: the tags of the primary, Exif, GPS and interoperability directories are copied into a
//! classic block, and the difference after an edit is turned into changes of the file's directories.

use super::{Endian, Exif, Ifd, KeptEntry, Value, is_structural, pointer_tag_id, type_size};
use crate::{
    Result,
    collections::HashMap,
    metadata::big_tiff::{
        TAG_EXIF_IFD, TAG_GPS_IFD, TAG_INTEROP_IFD, entries_at, first_directory, pointer, value_bytes,
    },
    metadata_write::big_tiff::Change,
    prelude::*,
};

const BIG_TIFF_LITTLE: &[u8] = b"II*\0\x08\0\0\0\0\0\0\0\0\0";
const BIG_TIFF_BIG: &[u8] = b"MM\0*\0\0\0\x08\0\0\0\0\0\0";

impl Exif {
    pub(crate) fn from_big_tiff(bytes: &[u8]) -> Result<Self> {
        let little = bytes[0] == b'I';
        let primary = first_directory(bytes)
            .ok_or_else(|| super::corrupt("truncated BigTIFF header").with_kind(crate::ErrorKind::Truncated))?;
        let exif = pointer(bytes, primary, TAG_EXIF_IFD);
        let directories = [
            (Ifd::Primary, Some(primary)),
            (Ifd::Exif, exif),
            (Ifd::Gps, pointer(bytes, primary, TAG_GPS_IFD)),
            (Ifd::Interop, exif.and_then(|e| pointer(bytes, e, TAG_INTEROP_IFD))),
        ];
        let kept: Vec<(Ifd, Vec<KeptEntry>)> = directories
            .into_iter()
            .filter_map(|(ifd, at)| Some((ifd, kept_entries(bytes, ifd, at?))))
            .collect();
        let base = Self {
            data: if little { BIG_TIFF_LITTLE } else { BIG_TIFF_BIG }.to_vec(),
            endian: Endian { little },
            whole_file: true,
        };
        let mut exif = Self::parse(&base.assemble(&kept))?;
        exif.whole_file = true;
        Ok(exif)
    }

    /// The changes that turn the tags of `before` into those of `self`, per directory, in the byte order of a file.
    pub(crate) fn big_tiff_changes(&self, before: &Self, little: bool) -> Vec<(Ifd, Change)> {
        let old: HashMap<_, _> = before.entries().into_iter().map(|e| (e.tag, e.value)).collect();
        let new = self.entries();
        let mut changes = Vec::new();
        for entry in &new {
            if old.get(&entry.tag) != Some(&entry.value) && is_copied(entry.tag.ifd, entry.tag.id) {
                changes.push((entry.tag.ifd, set(entry.tag.id, &entry.value, little)));
            }
        }
        for tag in old.keys() {
            if !new.iter().any(|e| e.tag == *tag) && is_copied(tag.ifd, tag.id) {
                changes.push((tag.ifd, remove(tag.id)));
            }
        }
        changes
    }

    /// Every tag of the block as a change, for embedding it into a file.
    pub(crate) fn big_tiff_changes_all(&self, little: bool) -> Vec<(Ifd, Change)> {
        self.entries()
            .iter()
            .filter(|e| is_copied(e.tag.ifd, e.tag.id))
            .map(|e| (e.tag.ifd, set(e.tag.id, &e.value, little)))
            .collect()
    }
}

fn set(tag: u16, value: &Value, little: bool) -> Change {
    let (kind, count, value) = value.encode(Endian { little });
    Change {
        tag,
        kind,
        count: count as u64,
        value: Some(value),
    }
}

fn remove(tag: u16) -> Change {
    Change {
        tag,
        kind: 0,
        count: 0,
        value: None,
    }
}

fn is_copied(ifd: Ifd, id: u16) -> bool {
    ifd != Ifd::Thumbnail && pointer_tag_id(id).is_none() && !is_structural(id, ifd)
}

fn kept_entries(bytes: &[u8], ifd: Ifd, at: usize) -> Vec<KeptEntry> {
    entries_at(bytes, at)
        .into_iter()
        .filter(|e| is_copied(ifd, e.tag))
        .filter_map(|e| {
            let size = type_size(e.kind)?.checked_mul(usize::try_from(e.count).ok()?)?;
            let raw = value_bytes(bytes, &e, size)?;
            Some((e.tag, e.kind, usize::try_from(e.count).ok()?, raw.to_vec()))
        })
        .collect()
}
