use core::ops::Range;

use super::{
    EXIF_IFD, Exif, GPS_IFD, INTEROP_IFD, Ifd, IntoTag, RawEntry, TIFF_HEADER_LEN, Table, Tag, Value, corrupt,
    is_structural, pointer_tag_id,
    tags::{self, TagInfo},
};
use crate::{Error, Result, meta::util::Used, prelude::*};

const MAKER_NOTE: u16 = 0x927C;

impl Tag {
    /// Resolves `"Make"`, `"IFD0:Make"`, `"ExifIFD:ISOSpeedRatings"`, `"GPS:GPSLatitude"`, `"IFD1:Compression"`; a name
    /// without group is searched in the directories in the order primary, Exif, GPS, interoperability.
    pub fn by_name(name: &str) -> Option<Self> {
        let (group, short) = name.split_once(':').map_or((None, name), |(g, n)| (Some(g), n));
        let ifds = [Ifd::Primary, Ifd::Exif, Ifd::Gps, Ifd::Interop, Ifd::Thumbnail];
        ifds.into_iter()
            .filter(|&ifd| group.is_none_or(|g| g.eq_ignore_ascii_case(tags::group_name(ifd))))
            .find_map(|ifd| {
                let base = if ifd == Ifd::Thumbnail { Ifd::Primary } else { ifd };
                tags::TAGS
                    .iter()
                    .find(|t| t.ifd == base && t.name.eq_ignore_ascii_case(short))
                    .map(|t| Self { ifd, id: t.id })
            })
    }

    /// The table entry (name, allowed types) of this tag.
    pub fn info(self) -> Option<&'static TagInfo> {
        tags::info(self.ifd, self.id)
    }

    /// Whether `set` and `remove` accept this tag: false for the tags that describe the image data (strip layout, size,
    /// compression) and link the directories, except that the Exif, GPS and interoperability pointers can be removed.
    pub fn is_editable(self) -> bool {
        !is_structural(self.id, self.ifd) || pointer_tag_id(self.id).is_some() && self.ifd != Ifd::Thumbnail
    }

    /// `"Group:Name"` for tags of the table, `"Group:0x1234"` otherwise.
    pub fn display_name(self) -> String {
        let group = tags::group_name(self.ifd);
        self.info().map_or_else(
            || format!("{group}:{:#06x}", self.id),
            |i| format!("{group}:{}", i.name),
        )
    }
}

impl IntoTag for &str {
    fn into_tag(self) -> Result<Tag> {
        Tag::by_name(self).ok_or_else(|| Error::InvalidArgument(format!("unknown EXIF tag `{self}`")))
    }
}

fn pointer_tag(ifd: Ifd) -> Option<u16> {
    match ifd {
        Ifd::Exif => Some(EXIF_IFD),
        Ifd::Gps => Some(GPS_IFD),
        Ifd::Interop => Some(INTEROP_IFD),
        Ifd::Primary | Ifd::Thumbnail => None,
    }
}

impl Exif {
    fn append(&mut self, bytes: &[u8]) -> Result<u32> {
        if self.data.len() % 2 == 1 {
            self.data.push(0);
        }
        let offset = u32::try_from(self.data.len()).map_err(|_| corrupt("block larger than 4 GiB"))?;
        self.data.extend_from_slice(bytes);
        Ok(offset)
    }

    fn put_u32(&mut self, at: usize, v: u32) {
        let bytes = self.e().put_u32(v);
        self.data[at..at + 4].copy_from_slice(&bytes);
    }

    fn table(&self, ifd: Ifd) -> Option<Table> {
        self.tables().ok()?.into_iter().find(|t| t.ifd == ifd)
    }

    /// Sets a tag. The value type must be one the specification allows for the tag (integers are converted to the
    /// first allowed integer type that holds them); tags that describe the image data cannot be set.
    pub fn set(&mut self, key: impl IntoTag, value: impl Into<Value>) -> Result<()> {
        let tag = key.into_tag()?;
        let mut value = value.into();
        if is_structural(tag.id, tag.ifd) {
            return Err(Error::InvalidArgument(format!(
                "{} describes the image data and cannot be changed",
                tag.display_name()
            )));
        }
        if tag.ifd == Ifd::Thumbnail && self.table(Ifd::Thumbnail).is_none() {
            return Err(Error::InvalidArgument("the block has no thumbnail directory".into()));
        }
        if let Some(info) = tag.info() {
            let original = value.clone();
            value = value.coerce(info.types).ok_or_else(|| {
                Error::InvalidArgument(format!(
                    "{} does not take a value of type {} (like {original})",
                    tag.display_name(),
                    original.type_id()
                ))
            })?;
        }
        let (type_id, count, bytes) = value.encode(self.e());
        self.ensure_table(tag.ifd)?;
        let table = self.table(tag.ifd).ok_or_else(|| corrupt("directory vanished"))?;
        match table.entries.iter().find(|r| r.tag == tag.id).copied() {
            Some(raw) => self.rewrite_entry(&raw, type_id, count, &bytes),
            None => self.add_entry(&table, tag.id, type_id, count, &bytes),
        }
    }

    /// Removes a tag and zeroes its value; `false` when it was not there. Removing the Exif, GPS or interoperability
    /// pointer removes the whole directory.
    pub fn remove(&mut self, key: impl IntoTag) -> Result<bool> {
        let tag = key.into_tag()?;
        if is_structural(tag.id, tag.ifd) && pointer_tag_id(tag.id).is_none() {
            return Err(Error::InvalidArgument(format!(
                "{} describes the image data and cannot be removed",
                tag.display_name()
            )));
        }
        let Some(table) = self.table(tag.ifd) else {
            return Ok(false);
        };
        let Some(index) = table.entries.iter().position(|r| r.tag == tag.id) else {
            return Ok(false);
        };
        self.remove_at(&table, index);
        Ok(true)
    }

    /// Removes every tag of a directory (the directory itself with it).
    pub fn remove_ifd(&mut self, ifd: Ifd) -> Result<bool> {
        match ifd {
            Ifd::Thumbnail => Ok(self.remove_thumbnail()),
            Ifd::Primary => {
                let mut changed = false;
                while let Some(table) = self.table(Ifd::Primary) {
                    let Some(index) = table
                        .entries
                        .iter()
                        .position(|r| !is_structural(r.tag, Ifd::Primary) || pointer_tag_id(r.tag).is_some())
                    else {
                        break;
                    };
                    self.remove_at(&table, index);
                    changed = true;
                }
                Ok(changed)
            }
            _ => self.remove(Tag {
                ifd: if ifd == Ifd::Interop { Ifd::Exif } else { Ifd::Primary },
                id: pointer_tag(ifd).unwrap_or(0),
            }),
        }
    }

    /// Removes the thumbnail directory and the picture; `false` when there was none.
    pub fn remove_thumbnail(&mut self) -> bool {
        let Some(table) = self.table(Ifd::Thumbnail) else {
            return false;
        };
        let mut removed = self.table_ranges(&table);
        removed.extend(self.thumbnail_range());
        self.put_u32(table.pointer_field, 0);
        self.erase(removed, true);
        true
    }

    /// The ranges of the header, the directories and the values stored outside them, without the entry at `except`.
    fn used(&self, except: Option<usize>) -> Option<Used> {
        let mut tables = self.tables().ok()?;
        if self.whole_file {
            tables.extend(tables.first().map(|t| self.further_pages(t)).unwrap_or_default());
        }
        let mut ranges: Vec<Range<usize>> = Some(0..TIFF_HEADER_LEN).into_iter().collect();
        ranges.extend(self.thumbnail_range());
        for table in &tables {
            ranges.push(table.offset..table.offset + table.byte_len());
            ranges.extend(
                table
                    .entries
                    .iter()
                    .filter(|r| Some(r.at) != except)
                    .filter_map(|r| self.outer_span(r)),
            );
        }
        Some(Used::new(ranges))
    }

    /// Zeroes what the block does not reference any more; called after the entries were unlinked.
    fn erase(&mut self, removed: impl IntoIterator<Item = Range<usize>>, truncate: bool) {
        if let Some(used) = self.used(None) {
            used.erase(&mut self.data, removed, truncate);
        }
    }

    /// The span of a value that does not fit into its entry.
    fn outer_span(&self, raw: &RawEntry) -> Option<Range<usize>> {
        self.span(raw).filter(|s| s.len() > 4)
    }

    fn table_ranges(&self, table: &Table) -> Vec<Range<usize>> {
        let mut ranges: Vec<_> = table.entries.iter().filter_map(|r| self.outer_span(r)).collect();
        ranges.push(table.offset..table.offset + table.byte_len());
        ranges
    }

    fn children_ranges(&self, raw: &RawEntry) -> Vec<Range<usize>> {
        let ifd = pointer_tag_id(raw.tag).unwrap_or(Ifd::Interop);
        let Some(table) = self.pointed_table(ifd, raw) else {
            return Vec::new();
        };
        let mut ranges = self.table_ranges(&table);
        if ifd == Ifd::Exif {
            for child in table.entries.iter().filter(|r| r.tag == INTEROP_IFD) {
                ranges.extend(self.children_ranges(child));
            }
        }
        ranges
    }

    fn remove_at(&mut self, table: &Table, index: usize) {
        let raw = table.entries[index];
        let removed = if pointer_tag_id(raw.tag).is_some() {
            self.children_ranges(&raw)
        } else {
            self.outer_span(&raw).into_iter().collect()
        };
        let start = raw.at;
        let end = table.next_field() + 4;
        self.data.copy_within(start + 12..end, start);
        self.data[end - 12..end].fill(0);
        let count = (table.entries.len() - 1) as u16;
        let bytes = self.e().put_u16(count);
        self.data[table.offset..table.offset + 2].copy_from_slice(&bytes);
        self.erase(removed, false);
    }

    fn rewrite_entry(&mut self, raw: &RawEntry, type_id: u16, count: usize, bytes: &[u8]) -> Result<()> {
        let old = self.outer_span(raw);
        let field = raw.at + 8;
        if bytes.len() <= 4 {
            self.data[field..field + 4].fill(0);
            self.data[field..field + bytes.len()].copy_from_slice(bytes);
        } else {
            let fits = old
                .clone()
                .filter(|o| o.len() >= bytes.len() && self.used(Some(raw.at)).is_some_and(|used| !used.overlaps(o)));
            let offset = if let Some(old) = fits {
                old.start as u32
            } else {
                self.append(bytes)?
            };
            self.data[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
            self.put_u32(field, offset);
        }
        let type_bytes = self.e().put_u16(type_id);
        self.data[raw.at + 2..raw.at + 4].copy_from_slice(&type_bytes);
        self.put_u32(raw.at + 4, count as u32);
        if let Some(old) = old {
            self.erase_unused_part(old);
        }
        Ok(())
    }

    /// Zeroes a value that was replaced, or the tail of it when the new value took its place.
    fn erase_unused_part(&mut self, old: Range<usize>) {
        let Some(used) = self.used(None) else { return };
        let tail = old.clone().find(|&at| !used.overlaps(&(at..at + 1)));
        if let Some(tail) = tail {
            used.erase(&mut self.data, Some(tail..old.end), false);
        }
    }

    /// Copies the directory to the end with one more entry (kept sorted by tag) and points its parent there.
    fn add_entry(&mut self, table: &Table, tag: u16, type_id: u16, count: usize, bytes: &[u8]) -> Result<()> {
        let e = self.e();
        let mut entry = [0_u8; 12];
        entry[..2].copy_from_slice(&e.put_u16(tag));
        entry[2..4].copy_from_slice(&e.put_u16(type_id));
        entry[4..8].copy_from_slice(&e.put_u32(count as u32));
        if bytes.len() <= 4 {
            entry[8..8 + bytes.len()].copy_from_slice(bytes);
        } else {
            let offset = self.append(bytes)?;
            entry[8..].copy_from_slice(&e.put_u32(offset));
        }
        let insert_at = table
            .entries
            .iter()
            .position(|r| r.tag > tag)
            .unwrap_or(table.entries.len());
        let entry_count = u16::try_from(table.entries.len() + 1).map_err(|_| corrupt("directory is full"))?;
        let mut block = Vec::with_capacity(table.byte_len() + 12);
        block.extend_from_slice(&e.put_u16(entry_count));
        for (i, raw) in table.entries.iter().enumerate() {
            if i == insert_at {
                block.extend_from_slice(&entry);
            }
            block.extend_from_slice(&self.data[raw.at..raw.at + 12]);
        }
        if insert_at == table.entries.len() {
            block.extend_from_slice(&entry);
        }
        block.extend_from_slice(&self.data[table.next_field()..table.next_field() + 4]);
        let offset = self.append(&block)?;
        self.put_u32(table.pointer_field, offset);
        self.erase(Some(table.offset..table.offset + table.byte_len()), false);
        Ok(())
    }

    /// Creates the Exif, GPS or interoperability directory when missing.
    fn ensure_table(&mut self, ifd: Ifd) -> Result<()> {
        if self.table(ifd).is_some() {
            return Ok(());
        }
        let (parent, id) = match ifd {
            Ifd::Exif => (Ifd::Primary, EXIF_IFD),
            Ifd::Gps => (Ifd::Primary, GPS_IFD),
            Ifd::Interop => {
                self.ensure_table(Ifd::Exif)?;
                (Ifd::Exif, INTEROP_IFD)
            }
            Ifd::Primary | Ifd::Thumbnail => return Err(corrupt("directory missing")),
        };
        let empty = self.append(&[0; 6])?;
        let parent_table = self.table(parent).ok_or_else(|| corrupt("directory missing"))?;
        let bytes = self.e().put_u32(empty);
        self.add_entry(&parent_table, id, 4, 1, &bytes)
    }

    /// Rewrites the block without the `MakerNote`, the thumbnail and the holes left by earlier edits.
    pub fn compact(&mut self) -> Result<()> {
        if self.whole_file {
            return Err(Error::InvalidArgument("a TIFF file cannot be compacted".into()));
        }
        self.data = self.rebuilt(|ifd, tag| !(ifd == Ifd::Exif && tag == MAKER_NOTE) && tag != 0x014A)?;
        Ok(())
    }
}
