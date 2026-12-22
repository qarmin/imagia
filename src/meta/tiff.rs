//! TIFF and `BigTIFF` files: the metadata tags live in the image file directories. Removing one deletes its entry from the
//! table and overwrites its value with zeros, so no offset of the image data changes.

use core::ops::Range;

use super::{Kind, MetadataKinds, Segment};
use crate::{Error, Result, collections::HashSet, prelude::*};

const CODEC: &str = "tiff metadata";
const MAX_DIRECTORIES: usize = 4096;
const ORIENTATION: u16 = 0x0112;
const EXIF_IFD: u16 = 0x8769;
const GPS_IFD: u16 = 0x8825;
const INTEROP_IFD: u16 = 0xA005;

fn corrupt(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

#[derive(Clone, Copy)]
struct Layout {
    little: bool,
    big: bool,
}

impl Layout {
    fn entry_size(self) -> usize {
        if self.big { 20 } else { 12 }
    }

    fn count_size(self) -> usize {
        if self.big { 8 } else { 2 }
    }

    fn offset_size(self) -> usize {
        if self.big { 8 } else { 4 }
    }

    fn value_at(self) -> usize {
        if self.big { 12 } else { 8 }
    }

    fn uint(self, bytes: &[u8], at: usize, size: usize) -> Option<u64> {
        let raw = bytes.get(at..at.checked_add(size)?)?;
        let mut buf = [0_u8; 8];
        if self.little {
            buf[..size].copy_from_slice(raw);
            Some(u64::from_le_bytes(buf))
        } else {
            buf[8 - size..].copy_from_slice(raw);
            Some(u64::from_be_bytes(buf))
        }
    }

    fn put(self, bytes: &mut [u8], at: usize, size: usize, value: u64) {
        let le = value.to_le_bytes();
        let be = value.to_be_bytes();
        let src = if self.little { &le[..size] } else { &be[8 - size..] };
        bytes[at..at + size].copy_from_slice(src);
    }

    fn parse(bytes: &[u8]) -> Result<(Self, usize)> {
        let little = match bytes.get(..2) {
            Some(b"II") => true,
            Some(b"MM") => false,
            _ => return Err(corrupt("not a TIFF header").with_kind(crate::ErrorKind::BadHeader)),
        };
        let mut layout = Self { little, big: false };
        match layout.uint(bytes, 2, 2) {
            Some(42) => {}
            Some(43) => {
                if layout.uint(bytes, 4, 2) != Some(8) {
                    return Err(Error::unsupported(CODEC, "BigTIFF with offsets other than 8 bytes"));
                }
                layout.big = true;
            }
            _ => return Err(corrupt("not a TIFF header").with_kind(crate::ErrorKind::BadHeader)),
        }
        let first = if layout.big {
            layout.uint(bytes, 8, 8)
        } else {
            layout.uint(bytes, 4, 4)
        };
        let first = first
            .and_then(|f| usize::try_from(f).ok())
            .ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))?;
        Ok((layout, first))
    }
}

fn type_size(type_id: u16) -> usize {
    match type_id {
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 | 16..=18 => 8,
        _ => 1,
    }
}

#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    at: usize,
    /// The bytes of the value, inline or elsewhere in the file.
    span: Option<(usize, usize)>,
}

struct Table {
    offset: usize,
    entries: Vec<Entry>,
    next_at: usize,
    next: usize,
}

fn read_table(bytes: &[u8], layout: Layout, offset: usize) -> Result<Table> {
    let bad = || corrupt("directory out of range");
    let count = layout.uint(bytes, offset, layout.count_size()).ok_or_else(bad)?;
    let count = usize::try_from(count).map_err(|_| bad())?;
    let entries_at = offset + layout.count_size();
    let next_at = count
        .checked_mul(layout.entry_size())
        .and_then(|n| n.checked_add(entries_at))
        .ok_or_else(bad)?;
    let end = next_at
        .checked_add(layout.offset_size())
        .filter(|&e| e <= bytes.len())
        .ok_or_else(bad)?;
    let _ = end;
    let entries = (0..count)
        .map(|i| {
            let at = entries_at + i * layout.entry_size();
            let tag = layout.uint(bytes, at, 2).unwrap_or(0) as u16;
            let type_id = layout.uint(bytes, at + 2, 2).unwrap_or(0) as u16;
            let n = layout.uint(bytes, at + 4, if layout.big { 8 } else { 4 }).unwrap_or(0);
            let size = usize::try_from(n).ok().and_then(|n| n.checked_mul(type_size(type_id)));
            let span = size.and_then(|size| {
                let start = if size <= layout.offset_size() {
                    at + layout.value_at()
                } else {
                    usize::try_from(layout.uint(bytes, at + layout.value_at(), layout.offset_size())?).ok()?
                };
                let end = start.checked_add(size)?;
                (end <= bytes.len()).then_some((start, end))
            });
            Entry { tag, at, span }
        })
        .collect();
    let next = layout.uint(bytes, next_at, layout.offset_size()).unwrap_or(0);
    Ok(Table {
        offset,
        entries,
        next_at,
        next: usize::try_from(next).unwrap_or(0),
    })
}

/// The directories of the main chain (the pages).
fn chain(bytes: &[u8], layout: Layout, first: usize) -> Result<Vec<Table>> {
    let mut tables = Vec::new();
    let mut seen = HashSet::new();
    let mut offset = first;
    while offset != 0 && tables.len() < MAX_DIRECTORIES && seen.insert(offset) {
        let table = read_table(bytes, layout, offset)?;
        offset = table.next;
        tables.push(table);
    }
    if tables.is_empty() {
        return Err(corrupt("no directory"));
    }
    Ok(tables)
}

fn classify(tag: u16) -> Option<(Kind, &'static str)> {
    Some(match tag {
        EXIF_IFD => (Kind::Exif, "ExifIFD"),
        GPS_IFD => (Kind::Exif, "GPSInfo"),
        0x010F => (Kind::Exif, "Make"),
        0x0110 => (Kind::Exif, "Model"),
        0x0131 => (Kind::Exif, "Software"),
        0x0132 => (Kind::Exif, "DateTime"),
        0x013B => (Kind::Exif, "Artist"),
        0x013C => (Kind::Exif, "HostComputer"),
        0x8298 => (Kind::Exif, "Copyright"),
        0x9C9B..=0x9C9F => (Kind::Exif, "XPTag"),
        0x010D => (Kind::Comment, "DocumentName"),
        0x010E => (Kind::Comment, "ImageDescription"),
        0x011D => (Kind::Comment, "PageName"),
        0x02BC => (Kind::Xmp, "XMP"),
        0x83BB => (Kind::Iptc, "IPTC-NAA"),
        0x8649 => (Kind::Iptc, "PhotoshopImageResources"),
        0x8773 => (Kind::Icc, "ICCProfile"),
        _ => return None,
    })
}

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    let (layout, first) = Layout::parse(bytes)?;
    for table in chain(bytes, layout, first)? {
        for entry in &table.entries {
            let Some((kind, label)) = classify(entry.tag) else {
                continue;
            };
            out.push(Segment {
                kind,
                label,
                range: entry.at..entry.at + layout.entry_size(),
                payload: entry.span.map_or(0..0, |(s, e)| s..e),
            });
        }
    }
    Ok(())
}

const DNG_VERSION: u16 = 0xC612;

pub(super) fn is_dng(bytes: &[u8]) -> bool {
    Layout::parse(bytes)
        .and_then(|(layout, first)| read_table(bytes, layout, first))
        .is_ok_and(|table| table.entries.iter().any(|e| e.tag == DNG_VERSION))
}

fn zero(data: &mut [u8], range: Range<usize>) {
    if let Some(bytes) = data.get_mut(range) {
        bytes.fill(0);
    }
}

/// Overwrites a directory, its values and the directories it points to (Exif, GPS, interoperability).
fn zero_directory(data: &mut [u8], layout: Layout, offset: usize, removed: &mut Vec<Range<usize>>, depth: usize) {
    let Ok(table) = read_table(data, layout, offset) else {
        return;
    };
    for entry in &table.entries {
        if depth < 3
            && matches!(entry.tag, EXIF_IFD | GPS_IFD | INTEROP_IFD)
            && let Some(sub) = layout.uint(data, entry.at + layout.value_at(), layout.offset_size())
        {
            zero_directory(data, layout, sub as usize, removed, depth + 1);
        }
        if let Some((start, end)) = entry.span
            && end - start > layout.offset_size()
        {
            zero(data, start..end);
            removed.push(start..end);
        }
    }
    let end = table.next_at + layout.offset_size();
    zero(data, offset..end);
    removed.push(offset..end);
}

/// The file without the entries of `kinds`; `None` when there was nothing to remove.
pub(super) fn strip(bytes: &[u8], kinds: MetadataKinds) -> Result<Option<Vec<u8>>> {
    let (layout, first) = Layout::parse(bytes)?;
    let tables = chain(bytes, layout, first)?;
    let drop_orientation = kinds.contains(MetadataKinds::EXIF | MetadataKinds::ORIENTATION);
    let selected = |tag: u16| {
        classify(tag).is_some_and(|(kind, _)| kinds.contains(kind.flag())) || (drop_orientation && tag == ORIENTATION)
    };
    let mut data = bytes.to_vec();
    let mut removed = Vec::new();
    let mut changed = false;
    for table in &tables {
        if !table.entries.iter().any(|e| selected(e.tag)) {
            continue;
        }
        changed = true;
        let entries_at = table.offset + layout.count_size();
        let mut kept = Vec::new();
        for entry in &table.entries {
            if !selected(entry.tag) {
                kept.extend_from_slice(&bytes[entry.at..entry.at + layout.entry_size()]);
                continue;
            }
            if matches!(entry.tag, EXIF_IFD | GPS_IFD)
                && let Some(sub) = layout.uint(&data, entry.at + layout.value_at(), layout.offset_size())
            {
                zero_directory(&mut data, layout, sub as usize, &mut removed, 0);
            } else if let Some((start, end)) = entry.span
                && end - start > layout.offset_size()
            {
                zero(&mut data, start..end);
                removed.push(start..end);
            }
        }
        let count = kept.len() / layout.entry_size();
        layout.put(&mut data, table.offset, layout.count_size(), count as u64);
        data[entries_at..entries_at + kept.len()].copy_from_slice(&kept);
        let next_at = entries_at + kept.len();
        layout.put(&mut data, next_at, layout.offset_size(), table.next as u64);
        zero(
            &mut data,
            next_at + layout.offset_size()..table.next_at + layout.offset_size(),
        );
    }
    if !changed {
        return Ok(None);
    }
    while let Some(range) = removed.iter().find(|r| r.end == data.len() && r.start >= 8) {
        data.truncate(range.start);
    }
    Ok(Some(data))
}
