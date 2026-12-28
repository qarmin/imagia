//! EXIF blocks: classic TIFF structure (header, directories, values). Reading is always available; changing needs the
//! `metadata` feature. Edits never move existing data (`MakerNotes` contain offsets of their own): changed values are
//! appended, directories that grow are copied to the end, and what was replaced is overwritten with zeros.
#![cfg_attr(not(feature = "metadata"), allow(dead_code, reason = "used by the editing code"))]

use crate::prelude::*;

#[cfg(feature = "metadata")]
mod big_tiff;
#[cfg(feature = "metadata")]
mod edit;
#[cfg(feature = "metadata")]
pub(crate) mod tags;
mod value;

#[cfg(feature = "metadata")]
pub use tags::TagInfo;
pub use value::Value;
use value::{Endian, type_size};

use crate::{Error, Result};

const CODEC: &str = "exif";
const EXIF_IFD: u16 = 0x8769;
const GPS_IFD: u16 = 0x8825;
const INTEROP_IFD: u16 = 0xA005;
const TIFF_HEADER_LEN: usize = 8;
#[cfg(feature = "metadata")]
const MAX_PAGES: usize = 4096;

/// The directories of an EXIF block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ifd {
    Primary,
    Exif,
    Gps,
    Interop,
    /// The directory of the embedded thumbnail picture.
    Thumbnail,
}

/// A tag of a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tag {
    pub ifd: Ifd,
    pub id: u16,
}

impl Tag {
    pub const ORIENTATION: Self = Self::primary(0x0112);
    pub const MAKE: Self = Self::primary(0x010F);
    pub const MODEL: Self = Self::primary(0x0110);
    pub const SOFTWARE: Self = Self::primary(0x0131);
    pub const DATE_TIME: Self = Self::primary(0x0132);
    pub const ARTIST: Self = Self::primary(0x013B);
    pub const COPYRIGHT: Self = Self::primary(0x8298);
    pub const IMAGE_DESCRIPTION: Self = Self::primary(0x010E);
    pub const DATE_TIME_ORIGINAL: Self = Self {
        ifd: Ifd::Exif,
        id: 0x9003,
    };
    pub const USER_COMMENT: Self = Self {
        ifd: Ifd::Exif,
        id: 0x9286,
    };
    pub const MAKER_NOTE: Self = Self {
        ifd: Ifd::Exif,
        id: 0x927C,
    };
    pub const LENS_MODEL: Self = Self {
        ifd: Ifd::Exif,
        id: 0xA434,
    };
    pub const GPS_LATITUDE: Self = Self {
        ifd: Ifd::Gps,
        id: 0x0002,
    };
    pub const GPS_LONGITUDE: Self = Self {
        ifd: Ifd::Gps,
        id: 0x0004,
    };

    const fn primary(id: u16) -> Self {
        Self { ifd: Ifd::Primary, id }
    }
}

/// Anything that names a tag: a [`Tag`], or with the `metadata` feature a name such as `"Make"` or `"GPS:GPSLatitude"`.
pub trait IntoTag {
    fn into_tag(self) -> Result<Tag>;
}

impl IntoTag for Tag {
    fn into_tag(self) -> Result<Tag> {
        Ok(self)
    }
}

/// One tag of an EXIF block.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub tag: Tag,
    pub value: Value,
}

impl Entry {
    /// Whether `Exif::remove` accepts this tag (false for the tags describing the image data).
    #[cfg(feature = "metadata")]
    pub fn removable(&self) -> bool {
        self.tag.is_editable()
    }

    /// The name from the specifications; `None` for tags not in the table.
    #[cfg(feature = "metadata")]
    pub fn name(&self) -> Option<&'static str> {
        tags::info(self.tag.ifd, self.tag.id).map(|t| t.name)
    }
}

#[derive(Clone, Copy)]
struct RawEntry {
    tag: u16,
    type_id: u16,
    count: u32,
    /// Offset of the 12-byte entry.
    at: usize,
}

struct Table {
    ifd: Ifd,
    offset: usize,
    entries: Vec<RawEntry>,
    /// Where the offset of this directory is stored (header, parent entry value or previous directory's link).
    pointer_field: usize,
}

impl Table {
    fn next_field(&self) -> usize {
        self.offset + 2 + 12 * self.entries.len()
    }

    fn byte_len(&self) -> usize {
        2 + 12 * self.entries.len() + 4
    }
}

/// An EXIF block (the TIFF structure without any container framing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exif {
    data: Vec<u8>,
    endian: Endian,
    /// The block is a whole TIFF file: its second directory is the next page, not a thumbnail.
    whole_file: bool,
}

fn corrupt(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

impl Exif {
    /// Reads an EXIF block that starts at the TIFF header (`II*\0` or `MM\0*`); an `Exif\0\0` prefix is skipped.
    pub fn parse(tiff: &[u8]) -> Result<Self> {
        let tiff = tiff.strip_prefix(b"Exif\0\0").unwrap_or(tiff);
        let little = match tiff.get(..4) {
            Some(b"II*\0") => true,
            Some(b"MM\0*") => false,
            _ => return Err(corrupt("not a TIFF header").with_kind(crate::ErrorKind::BadHeader)),
        };
        let exif = Self {
            data: tiff.to_vec(),
            endian: Endian { little },
            whole_file: false,
        };
        exif.tables().map(|_| exif)
    }

    /// Reads a classic TIFF file as an EXIF block (the tags of its first directory).
    pub(crate) fn parse_file(file: &[u8]) -> Result<Self> {
        let mut exif = Self::parse(file)?;
        exif.whole_file = true;
        Ok(exif)
    }

    /// The primary, Exif and GPS directories of a TIFF based file (camera raw) as a standalone EXIF block, without the
    /// image data pointers, sub-directories and `MakerNote`, whose offsets point into the file. Olympus ORF (`IIRO`, `IIRS`, `MMOR`) is read as the TIFF it is.
    pub(crate) fn standalone_from_file(file: &[u8]) -> Result<Vec<u8>> {
        const FILE_OFFSETS: [u16; 10] = [
            273,
            279,
            324,
            325,
            330,
            513,
            514,
            KODAK_IFD,
            KODAK_KDC_IFD,
            SONY_SR2_SUB_IFD,
        ];
        const KODAK_IFD: u16 = 0x8290;
        const KODAK_KDC_IFD: u16 = 0xFE00;
        const SONY_SR2_SUB_IFD: u16 = 0x7200;
        let mut data = file.to_vec();
        match data.get(..4) {
            Some(b"IIRO" | b"IIRS") => data[..4].copy_from_slice(b"II*\0"),
            Some(b"MMOR") => data[..4].copy_from_slice(b"MM\0*"),
            _ => {}
        }
        Self::parse(&data)?.rebuilt(|ifd, tag| !(FILE_OFFSETS.contains(&tag) || ifd == Ifd::Exif && tag == 0x927C))
    }

    /// A standalone block of the primary, Exif, GPS and interoperability directories with the entries `keep` accepts
    /// (directory pointers are rebuilt, the thumbnail directory is left out).
    fn rebuilt(&self, keep: impl Fn(Ifd, u16) -> bool) -> Result<Vec<u8>> {
        let kept = self.kept_entries(keep)?;
        Ok(self.assemble(&kept))
    }

    /// The entries of the primary, Exif, GPS and interoperability directories that `keep` accepts, directory pointers
    /// left out.
    fn kept_entries(&self, keep: impl Fn(Ifd, u16) -> bool) -> Result<Vec<(Ifd, Vec<KeptEntry>)>> {
        let tables = self.tables()?;
        let mut kept = Vec::new();
        for ifd in [Ifd::Primary, Ifd::Exif, Ifd::Gps, Ifd::Interop] {
            let Some(table) = tables.iter().find(|t| t.ifd == ifd) else {
                continue;
            };
            let entries = table
                .entries
                .iter()
                .filter(|r| pointer_tag_id(r.tag).is_none() && keep(ifd, r.tag))
                .filter_map(|r| {
                    let span = self.span(r)?;
                    Some((r.tag, r.type_id, r.count as usize, self.data[span].to_vec()))
                })
                .collect::<Vec<_>>();
            kept.push((ifd, entries));
        }
        Ok(kept)
    }

    /// A block in this block's byte order holding `kept`, with the directory pointers rebuilt.
    fn assemble(&self, kept: &[(Ifd, Vec<KeptEntry>)]) -> Vec<u8> {
        let e = self.e();
        let has = |ifd| kept.iter().any(|(i, v)| *i == ifd && !v.is_empty());
        let children = [Ifd::Exif, Ifd::Gps, Ifd::Interop].map(has);
        let mut sizes = Vec::new();
        for (ifd, entries) in kept {
            let pointers = match ifd {
                Ifd::Primary => usize::from(children[0]) + usize::from(children[1]),
                Ifd::Exif => usize::from(children[2]),
                _ => 0,
            };
            sizes.push((*ifd, 2 + 12 * (entries.len() + pointers) + 4));
        }
        let mut offsets = crate::collections::HashMap::new();
        let mut at = 8;
        for &(ifd, size) in &sizes {
            if ifd == Ifd::Primary || has(ifd) {
                offsets.insert(ifd, at);
                at += size;
            }
        }
        let mut out = self.data[..4].to_vec();
        out.extend_from_slice(&e.put_u32(8));
        let mut values = Vec::new();
        let mut tables_out = Vec::new();
        for (ifd, entries) in kept {
            let Some(&table_at) = offsets.get(ifd) else { continue };
            let mut rows: Vec<(u16, [u8; 12])> = Vec::new();
            let mut push = |tag: u16, type_id: u16, count: usize, bytes: &[u8], values: &mut Vec<u8>| {
                let mut row = [0_u8; 12];
                row[..2].copy_from_slice(&e.put_u16(tag));
                row[2..4].copy_from_slice(&e.put_u16(type_id));
                row[4..8].copy_from_slice(&e.put_u32(count as u32));
                if bytes.len() <= 4 {
                    row[8..8 + bytes.len()].copy_from_slice(bytes);
                } else {
                    let offset = (at + values.len()) as u32;
                    row[8..].copy_from_slice(&e.put_u32(offset));
                    values.extend_from_slice(bytes);
                    if values.len() % 2 == 1 {
                        values.push(0);
                    }
                }
                rows.push((tag, row));
            };
            for (tag, type_id, count, bytes) in entries {
                push(*tag, *type_id, *count, bytes, &mut values);
            }
            let child = |ifd: Ifd, tag: u16, rows_push: &mut dyn FnMut(u16, u16, usize, &[u8])| {
                if let Some(&child_at) = offsets.get(&ifd) {
                    rows_push(tag, 4, 1, &e.put_u32(child_at as u32));
                }
            };
            let mut extra: Vec<(u16, u16, usize, Vec<u8>)> = Vec::new();
            let mut collect = |tag, type_id, count, bytes: &[u8]| extra.push((tag, type_id, count, bytes.to_vec()));
            match ifd {
                Ifd::Primary => {
                    child(Ifd::Exif, EXIF_IFD, &mut collect);
                    child(Ifd::Gps, GPS_IFD, &mut collect);
                }
                Ifd::Exif => child(Ifd::Interop, INTEROP_IFD, &mut collect),
                _ => {}
            }
            for (tag, type_id, count, bytes) in extra {
                push(tag, type_id, count, &bytes, &mut values);
            }
            rows.sort_by_key(|r| r.0);
            let mut table = e.put_u16(rows.len() as u16).to_vec();
            for (_, row) in &rows {
                table.extend_from_slice(row);
            }
            table.extend_from_slice(&[0; 4]);
            tables_out.push((table_at, table));
        }
        tables_out.sort_by_key(|t| t.0);
        for (_, table) in tables_out {
            out.extend_from_slice(&table);
        }
        out.extend_from_slice(&values);
        out
    }

    /// Canon CR3 keeps IFD0 (`CMT1`), the Exif directory (`CMT2`) and the GPS directory (`CMT4`) in separate TIFF
    /// blocks; this joins them into one block (the second and third only when they share the first one's byte order).
    pub(crate) fn joined(ifd0: &[u8], exif: Option<&[u8]>, gps: Option<&[u8]>) -> Result<Vec<u8>> {
        let base = Self::parse(ifd0)?;
        let mut kept = base.kept_entries(|_, _| true)?;
        for (block, ifd) in [(exif, Ifd::Exif), (gps, Ifd::Gps)] {
            let Some(other) = block.and_then(|b| Self::parse(b).ok()) else {
                continue;
            };
            if other.endian.little != base.endian.little {
                continue;
            }
            let entries = other
                .kept_entries(|_, _| true)?
                .into_iter()
                .find(|(i, _)| *i == Ifd::Primary)
                .map(|(_, v)| v)
                .unwrap_or_default();
            kept.retain(|(i, _)| *i != ifd);
            kept.push((ifd, entries));
        }
        kept.sort_by_key(|(i, _)| {
            [Ifd::Primary, Ifd::Exif, Ifd::Gps, Ifd::Interop]
                .iter()
                .position(|x| x == i)
        });
        Ok(base.assemble(&kept))
    }

    /// The bytes of a value whatever its type.
    pub(crate) fn raw_value(&self, tag: Tag) -> Option<Vec<u8>> {
        let tables = self.tables().ok()?;
        let table = tables.iter().find(|t| t.ifd == tag.ifd)?;
        let raw = table.entries.iter().find(|r| r.tag == tag.id)?;
        Some(self.data[self.span(raw)?].to_vec())
    }

    /// A block without any tags.
    pub fn empty() -> Self {
        Self {
            data: b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec(),
            endian: Endian { little: true },
            whole_file: false,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    fn e(&self) -> Endian {
        self.endian
    }

    fn read_table(&self, ifd: Ifd, offset: usize, pointer_field: usize) -> Result<Table> {
        let e = self.e();
        let count = usize::from(
            e.u16(&self.data, offset)
                .ok_or_else(|| corrupt("directory out of range"))?,
        );
        let end = offset + 2 + count * 12 + 4;
        if end > self.data.len() {
            return Err(corrupt("directory out of range"));
        }
        let entries = (0..count)
            .map(|i| {
                let at = offset + 2 + i * 12;
                RawEntry {
                    tag: e.u16(&self.data, at).unwrap_or(0),
                    type_id: e.u16(&self.data, at + 2).unwrap_or(0),
                    count: e.u32(&self.data, at + 4).unwrap_or(0),
                    at,
                }
            })
            .collect();
        Ok(Table {
            ifd,
            offset,
            entries,
            pointer_field,
        })
    }

    /// The directories in the order primary, thumbnail, Exif, GPS, interoperability; broken sub-directories are skipped.
    fn tables(&self) -> Result<Vec<Table>> {
        let e = self.e();
        let offset = e
            .u32(&self.data, 4)
            .ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))?
            as usize;
        let primary = self.read_table(Ifd::Primary, offset, 4)?;
        let mut tables = Vec::new();
        let next_field = primary.next_field();
        let next = e.u32(&self.data, next_field).unwrap_or(0) as usize;
        let mut children = Vec::new();
        for (tag, ifd) in [(EXIF_IFD, Ifd::Exif), (GPS_IFD, Ifd::Gps)] {
            if let Some(entry) = primary.entries.iter().find(|r| r.tag == tag)
                && let Some(table) = self.pointed_table(ifd, entry)
            {
                children.push(table);
            }
        }
        if let Some(exif) = children.iter().find(|t| t.ifd == Ifd::Exif)
            && let Some(entry) = exif.entries.iter().find(|r| r.tag == INTEROP_IFD)
            && let Some(table) = self.pointed_table(Ifd::Interop, entry)
        {
            children.push(table);
        }
        tables.push(primary);
        if !self.whole_file
            && next != 0
            && next != offset
            && let Ok(thumb) = self.read_table(Ifd::Thumbnail, next, next_field)
        {
            tables.push(thumb);
        }
        tables.extend(children);
        Ok(tables)
    }

    /// The directories of the pages behind the first one of a TIFF file.
    #[cfg(feature = "metadata")]
    fn further_pages(&self, primary: &Table) -> Vec<Table> {
        let mut pages: Vec<Table> = Vec::new();
        let mut field = primary.next_field();
        while pages.len() < MAX_PAGES
            && let Some(next) = self.e().u32(&self.data, field).filter(|&n| n != 0)
            && let Ok(page) = self.read_table(Ifd::Primary, next as usize, field)
            && page.offset != primary.offset
            && pages.iter().all(|p| p.offset != page.offset)
        {
            field = page.next_field();
            pages.push(page);
        }
        pages
    }

    fn pointed_table(&self, ifd: Ifd, entry: &RawEntry) -> Option<Table> {
        let offset = self.e().u32(&self.data, entry.at + 8)? as usize;
        if offset < TIFF_HEADER_LEN {
            return None;
        }
        self.read_table(ifd, offset, entry.at + 8).ok()
    }

    fn span(&self, entry: &RawEntry) -> Option<core::ops::Range<usize>> {
        let size = type_size(entry.type_id)
            .unwrap_or(1)
            .checked_mul(entry.count as usize)?;
        let start = if size <= 4 {
            entry.at + 8
        } else {
            self.e().u32(&self.data, entry.at + 8)? as usize
        };
        let end = start.checked_add(size)?;
        (end <= self.data.len()).then_some(start..end)
    }

    fn value_of(&self, entry: &RawEntry) -> Option<Value> {
        let span = self.span(entry)?;
        Value::decode(entry.type_id, entry.count as usize, &self.data[span], self.e())
    }

    /// Every tag of every directory (the thumbnail's included).
    pub fn entries(&self) -> Vec<Entry> {
        let Ok(tables) = self.tables() else { return Vec::new() };
        tables
            .iter()
            .flat_map(|table| {
                table.entries.iter().filter_map(|raw| {
                    Some(Entry {
                        tag: Tag {
                            ifd: table.ifd,
                            id: raw.tag,
                        },
                        value: self.value_of(raw)?,
                    })
                })
            })
            .collect()
    }

    /// The value of a tag; `None` when absent or when a name does not exist.
    pub fn get(&self, key: impl IntoTag) -> Option<Value> {
        let tag = key.into_tag().ok()?;
        let tables = self.tables().ok()?;
        let table = tables.iter().find(|t| t.ifd == tag.ifd)?;
        let raw = table.entries.iter().find(|r| r.tag == tag.id)?;
        self.value_of(raw)
    }

    fn text(&self, tag: Tag) -> Option<String> {
        match self.get(tag)? {
            Value::Ascii(s) => Some(s),
            _ => None,
        }
    }

    pub fn make(&self) -> Option<String> {
        self.text(Tag::MAKE)
    }

    pub fn model(&self) -> Option<String> {
        self.text(Tag::MODEL)
    }

    pub fn lens_model(&self) -> Option<String> {
        self.text(Tag::LENS_MODEL)
    }

    pub fn software(&self) -> Option<String> {
        self.text(Tag::SOFTWARE)
    }

    pub fn date_time_original(&self) -> Option<String> {
        self.text(Tag::DATE_TIME_ORIGINAL)
    }

    /// Exposure time in seconds.
    pub fn exposure_time(&self) -> Option<f64> {
        self.get(Tag {
            ifd: Ifd::Exif,
            id: 0x829A,
        })?
        .as_f64()
    }

    pub fn f_number(&self) -> Option<f64> {
        self.get(Tag {
            ifd: Ifd::Exif,
            id: 0x829D,
        })?
        .as_f64()
    }

    /// The ISO speed (`ISOSpeedRatings`).
    pub fn iso(&self) -> Option<u32> {
        self.get(Tag {
            ifd: Ifd::Exif,
            id: 0x8827,
        })?
        .as_u32()
    }

    /// Focal length in millimetres.
    pub fn focal_length(&self) -> Option<f64> {
        self.get(Tag {
            ifd: Ifd::Exif,
            id: 0x920A,
        })?
        .as_f64()
    }

    /// The orientation (1..=8).
    pub fn orientation(&self) -> Option<u16> {
        u16::try_from(self.get(Tag::ORIENTATION)?.as_u32()?)
            .ok()
            .filter(|v| (1..=8).contains(v))
    }

    fn thumbnail_range(&self) -> Option<core::ops::Range<usize>> {
        let tables = self.tables().ok()?;
        let table = tables.iter().find(|t| t.ifd == Ifd::Thumbnail)?;
        let find = |id| {
            let raw = table.entries.iter().find(|r| r.tag == id)?;
            self.value_of(raw)?.as_u32()
        };
        let start = find(0x0201)? as usize;
        let end = start.checked_add(find(0x0202)? as usize)?;
        (end <= self.data.len()).then_some(start..end)
    }

    /// The embedded JPEG thumbnail.
    pub fn thumbnail(&self) -> Option<&[u8]> {
        self.data.get(self.thumbnail_range()?)
    }

    /// The raw bytes of the `MakerNote`, whose layout depends on the camera maker.
    pub fn maker_note(&self) -> Option<Vec<u8>> {
        match self.get(Tag::MAKER_NOTE)? {
            Value::Undefined(v) | Value::Byte(v) => Some(v),
            _ => None,
        }
    }

    /// The GPS position in degrees (south and west are negative).
    pub fn gps_position(&self) -> Option<(f64, f64)> {
        let degrees = |tag: Tag, reference: u16, negative: &str| {
            let Value::Rational(parts) = self.get(tag)? else {
                return None;
            };
            let part = |i: usize| {
                parts
                    .get(i)
                    .and_then(|&(n, d)| (d != 0).then(|| f64::from(n) / f64::from(d)))
            };
            let value = part(0)? + part(1).unwrap_or(0.0) / 60.0 + part(2).unwrap_or(0.0) / 3600.0;
            let reference = self.get(Tag {
                ifd: Ifd::Gps,
                id: reference,
            })?;
            Some(if reference.as_str()?.starts_with(negative) {
                -value
            } else {
                value
            })
        };
        Some((
            degrees(Tag::GPS_LATITUDE, 1, "S")?,
            degrees(Tag::GPS_LONGITUDE, 3, "W")?,
        ))
    }
}

/// Tags that describe the image data or link the directories; they cannot be changed or removed one by one.
pub(crate) fn is_structural(id: u16, ifd: Ifd) -> bool {
    match ifd {
        Ifd::Primary | Ifd::Thumbnail => matches!(
            id,
            0x00FE..=0x010A
                | 0x0111
                | 0x0115..=0x0119
                | 0x011C
                | 0x0122..=0x0125
                | 0x013D
                | 0x0140..=0x0145
                | 0x014A
                | 0x014C
                | 0x014E
                | 0x0150
                | 0x0152
                | 0x0153
                | 0x015B
                | 0x0200..=0x0209
                | 0x0211
                | 0x0212
                | 0x8769
                | 0x8825
        ),
        Ifd::Exif => id == 0xA005,
        Ifd::Gps | Ifd::Interop => false,
    }
}

/// Whether a tag of a first directory belongs to the picture of its own file and must not be copied into another one.
pub(crate) fn describes_image(id: u16) -> bool {
    const REFERENCE_BLACK_WHITE: u16 = 0x0214;
    id == REFERENCE_BLACK_WHITE || is_structural(id, Ifd::Primary) && pointer_tag_id(id).is_none()
}

/// Tag, type, count and value bytes of an entry copied into a rebuilt block.
type KeptEntry = (u16, u16, usize, Vec<u8>);

pub(crate) fn pointer_tag_id(id: u16) -> Option<Ifd> {
    match id {
        EXIF_IFD => Some(Ifd::Exif),
        GPS_IFD => Some(Ifd::Gps),
        INTEROP_IFD => Some(Ifd::Interop),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(entry: [u8; 12]) -> Vec<u8> {
        let mut t = b"II*\0\x08\0\0\0\x01\0".to_vec();
        t.extend_from_slice(&entry);
        t.extend_from_slice(&[0; 4]);
        t
    }

    #[test]
    fn separate_ifd0_and_exif_blocks_are_joined() {
        let ifd0 = block([0x0F, 0x01, 2, 0, 3, 0, 0, 0, b'A', b'B', 0, 0]);
        let exif = block([0x27, 0x88, 3, 0, 1, 0, 0, 0, 100, 0, 0, 0]);
        let joined = Exif::parse(&Exif::joined(&ifd0, Some(&exif), None).unwrap()).unwrap();
        assert_eq!(joined.make().as_deref(), Some("AB"));
        assert_eq!(joined.iso(), Some(100));
        let only = Exif::parse(&Exif::joined(&ifd0, None, None).unwrap()).unwrap();
        assert_eq!(only.iso(), None);
    }
}
