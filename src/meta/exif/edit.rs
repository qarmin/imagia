use super::tags::{self, TagInfo};
use super::{EXIF_IFD, Exif, GPS_IFD, INTEROP_IFD, Ifd, IntoTag, RawEntry, Table, Tag, Value, corrupt};
use crate::{Error, Result};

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
        !tags::is_structural(self.id, self.ifd) || pointer_tag_id(self.id).is_some() && self.ifd != Ifd::Thumbnail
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
    fn zero(&mut self, range: std::ops::Range<usize>) {
        if let Some(bytes) = self.data.get_mut(range) {
            bytes.fill(0);
        }
    }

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
        if tags::is_structural(tag.id, tag.ifd) {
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
        if tags::is_structural(tag.id, tag.ifd) && pointer_tag_id(tag.id).is_none() {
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
                        .position(|r| !tags::is_structural(r.tag, Ifd::Primary) || pointer_tag_id(r.tag).is_some())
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
        let picture = self.thumbnail_range();
        let mut removed = Vec::new();
        removed.push(table.offset..table.offset + table.byte_len());
        removed.extend(
            table
                .entries
                .iter()
                .filter_map(|r| self.span(r))
                .filter(|s| s.len() > 4),
        );
        removed.extend(picture);
        for range in &removed {
            self.zero(range.clone());
        }
        self.put_u32(table.pointer_field, 0);
        while let Some(range) = removed.iter().find(|r| r.end == self.data.len()) {
            self.data.truncate(range.start);
        }
        true
    }

    fn zero_table(&mut self, table: &Table) {
        for raw in &table.entries {
            if let Some(span) = self.span(raw)
                && span.len() > 4
            {
                self.zero(span);
            }
        }
        self.zero(table.offset..table.offset + table.byte_len());
    }

    fn zero_children(&mut self, raw: &RawEntry) {
        let ifd = match raw.tag {
            EXIF_IFD => Ifd::Exif,
            GPS_IFD => Ifd::Gps,
            _ => Ifd::Interop,
        };
        if let Some(offset) = self.e().u32(&self.data, raw.at + 8)
            && let Ok(table) = self.read_table(ifd, offset as usize, raw.at + 8)
        {
            for child in table
                .entries
                .iter()
                .filter(|r| ifd == Ifd::Exif && r.tag == INTEROP_IFD)
            {
                self.zero_children(child);
            }
            self.zero_table(&table);
        }
    }

    fn remove_at(&mut self, table: &Table, index: usize) {
        let raw = table.entries[index];
        if pointer_tag_id(raw.tag).is_some() {
            self.zero_children(&raw);
        } else if let Some(span) = self.span(&raw)
            && span.len() > 4
        {
            self.zero(span);
        }
        let start = raw.at;
        let end = table.next_field() + 4;
        self.data.copy_within(start + 12..end, start);
        let count = (table.entries.len() - 1) as u16;
        let bytes = self.e().put_u16(count);
        self.data[table.offset..table.offset + 2].copy_from_slice(&bytes);
        self.zero(end - 12..end);
    }

    fn rewrite_entry(&mut self, raw: &RawEntry, type_id: u16, count: usize, bytes: &[u8]) -> Result<()> {
        let old = self.span(raw);
        let field = raw.at + 8;
        if bytes.len() <= 4 {
            if let Some(old) = old
                && old.len() > 4
            {
                self.zero(old);
            }
            self.zero(field..field + 4);
            self.data[field..field + bytes.len()].copy_from_slice(bytes);
        } else {
            let fits = old.as_ref().filter(|o| o.len() > 4 && o.len() >= bytes.len()).cloned();
            let offset = if let Some(old) = fits {
                self.zero(old.clone());
                self.data[old.start..old.start + bytes.len()].copy_from_slice(bytes);
                old.start as u32
            } else {
                if let Some(old) = old
                    && old.len() > 4
                {
                    self.zero(old);
                }
                self.append(bytes)?
            };
            self.put_u32(field, offset);
        }
        let type_bytes = self.e().put_u16(type_id);
        self.data[raw.at + 2..raw.at + 4].copy_from_slice(&type_bytes);
        self.put_u32(raw.at + 4, count as u32);
        Ok(())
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
        let mut block = Vec::with_capacity(table.byte_len() + 12);
        block.extend_from_slice(&e.put_u16((table.entries.len() + 1) as u16));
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
        self.zero(table.offset..table.offset + table.byte_len());
        self.put_u32(table.pointer_field, offset);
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

    /// Rewrites the block without the MakerNote, the thumbnail and the holes left by earlier edits.
    pub fn compact(&mut self) -> Result<()> {
        if self.whole_file {
            return Err(Error::InvalidArgument("a TIFF file cannot be compacted".into()));
        }
        let e = self.e();
        let tables = self.tables()?;
        let mut kept: Vec<(Ifd, Vec<(u16, u16, usize, Vec<u8>)>)> = Vec::new();
        for ifd in [Ifd::Primary, Ifd::Exif, Ifd::Gps, Ifd::Interop] {
            let Some(table) = tables.iter().find(|t| t.ifd == ifd) else {
                continue;
            };
            let entries = table
                .entries
                .iter()
                .filter(|r| {
                    pointer_tag_id(r.tag).is_none() && !(ifd == Ifd::Exif && r.tag == MAKER_NOTE) && r.tag != 0x014A
                })
                .filter_map(|r| {
                    let span = self.span(r)?;
                    Some((r.tag, r.type_id, r.count as usize, self.data[span].to_vec()))
                })
                .collect::<Vec<_>>();
            kept.push((ifd, entries));
        }
        let has = |ifd| kept.iter().any(|(i, v)| *i == ifd && !v.is_empty());
        let children = [Ifd::Exif, Ifd::Gps, Ifd::Interop].map(has);
        let mut sizes = Vec::new();
        for (ifd, entries) in &kept {
            let pointers = match ifd {
                Ifd::Primary => usize::from(children[0]) + usize::from(children[1]),
                Ifd::Exif => usize::from(children[2]),
                _ => 0,
            };
            sizes.push((*ifd, 2 + 12 * (entries.len() + pointers) + 4));
        }
        let mut offsets = std::collections::HashMap::new();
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
        for (ifd, entries) in &kept {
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
        self.data = out;
        Ok(())
    }
}

fn pointer_tag_id(id: u16) -> Option<Ifd> {
    match id {
        EXIF_IFD => Some(Ifd::Exif),
        GPS_IFD => Some(Ifd::Gps),
        INTEROP_IFD => Some(Ifd::Interop),
        _ => None,
    }
}
