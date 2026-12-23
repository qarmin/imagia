//! TIFF and `BigTIFF` files: the metadata tags live in the image file directories. Removing one deletes its entry from the
//! table and overwrites its value with zeros, so no offset of the image data changes.

use core::ops::Range;

use super::{Kind, MetadataKinds, Segment, util::Used};
use crate::{Error, Result, collections::HashSet, prelude::*};

const CODEC: &str = "tiff metadata";
const MAX_DIRECTORIES: usize = 4096;
const ORIENTATION: u16 = 0x0112;
const EXIF_IFD: u16 = 0x8769;
const GPS_IFD: u16 = 0x8825;
const INTEROP_IFD: u16 = 0xA005;
const STRIP_OFFSETS: u16 = 273;
const STRIP_SIZES: u16 = 279;
const TILE_OFFSETS: u16 = 324;
const TILE_SIZES: u16 = 325;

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

    fn header_size(self) -> usize {
        if self.big { 16 } else { 8 }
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

/// Collects the ranges of a directory, of its values and of the directories it points to (Exif, GPS, interoperability).
fn directory_ranges(bytes: &[u8], layout: Layout, offset: usize, ranges: &mut Vec<Range<usize>>, depth: usize) {
    if offset < layout.header_size() {
        return;
    }
    let Ok(table) = read_table(bytes, layout, offset) else {
        return;
    };
    for entry in &table.entries {
        entry_ranges(bytes, layout, entry, ranges, depth);
    }
    ranges.push(offset..table.next_at + layout.offset_size());
}

/// The ranges outside the directory that belong to `entry`.
fn entry_ranges(bytes: &[u8], layout: Layout, entry: &Entry, ranges: &mut Vec<Range<usize>>, depth: usize) {
    const MAX_DEPTH: usize = 3;
    if depth < MAX_DEPTH
        && matches!(entry.tag, EXIF_IFD | GPS_IFD | INTEROP_IFD)
        && let Some(sub) = layout.uint(bytes, entry.at + layout.value_at(), layout.offset_size())
        && let Ok(sub) = usize::try_from(sub)
    {
        directory_ranges(bytes, layout, sub, ranges, depth + 1);
    }
    if let Some((start, end)) = entry.span
        && end - start > layout.offset_size()
    {
        ranges.push(start..end);
    }
}

/// The strips or tiles of a page.
fn image_ranges(bytes: &[u8], layout: Layout, table: &Table, ranges: &mut Vec<Range<usize>>) {
    for (offsets, sizes) in [(STRIP_OFFSETS, STRIP_SIZES), (TILE_OFFSETS, TILE_SIZES)] {
        let numbers = |tag| {
            let entry = table.entries.iter().find(|e| e.tag == tag);
            let size = entry.map_or(1, |e| type_size(layout.uint(bytes, e.at + 2, 2).unwrap_or(0) as u16));
            let (start, end) = entry.and_then(|e| e.span).unwrap_or((0, 0));
            (start..end)
                .step_by(size)
                .map(move |at| layout.uint(bytes, at, size).and_then(|v| usize::try_from(v).ok()))
        };
        ranges.extend(numbers(offsets).zip(numbers(sizes)).filter_map(|(start, size)| {
            let start = start?;
            Some(start..start.checked_add(size?)?)
        }));
    }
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
            if selected(entry.tag) {
                entry_ranges(bytes, layout, entry, &mut removed, 0);
            } else {
                kept.extend_from_slice(&bytes[entry.at..entry.at + layout.entry_size()]);
            }
        }
        let count = kept.len() / layout.entry_size();
        layout.put(&mut data, table.offset, layout.count_size(), count as u64);
        data[entries_at..entries_at + kept.len()].copy_from_slice(&kept);
        let next_at = entries_at + kept.len();
        layout.put(&mut data, next_at, layout.offset_size(), table.next as u64);
        data[next_at + layout.offset_size()..table.next_at + layout.offset_size()].fill(0);
    }
    if !changed {
        return Ok(None);
    }
    let mut used: Vec<Range<usize>> = Some(0..layout.header_size()).into_iter().collect();
    for table in chain(&data, layout, first)? {
        used.push(table.offset..table.next_at + layout.offset_size());
        image_ranges(&data, layout, &table, &mut used);
        for entry in &table.entries {
            entry_ranges(&data, layout, entry, &mut used, 0);
        }
    }
    Used::new(used).erase(&mut data, removed, true);
    Ok(Some(data))
}
