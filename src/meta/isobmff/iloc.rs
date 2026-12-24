//! The `iloc` box: where the data of the items lies.

use super::{BoxAt, CODEC, be, put};
use crate::{Error, Result, prelude::*};

pub(super) struct Extent {
    pub(super) index: u64,
    pub(super) offset: u64,
    pub(super) length: u64,
}

pub(super) struct ItemLoc {
    pub(super) id: u32,
    pub(super) method: u16,
    pub(super) data_ref: u16,
    pub(super) base: u64,
    pub(super) extents: Vec<Extent>,
}

pub(super) struct Iloc {
    pub(super) version: u8,
    pub(super) offset_size: usize,
    pub(super) length_size: usize,
    pub(super) base_size: usize,
    pub(super) index_size: usize,
    pub(super) items: Vec<ItemLoc>,
}

/// Whether `value` can be stored in `size` bytes.
fn fits(value: u64, size: usize) -> bool {
    size >= 8 || value >> (8 * size) == 0
}

pub(super) fn parse_iloc(bytes: &[u8], b: &BoxAt) -> Option<Iloc> {
    let body = b.body();
    let version = *bytes.get(body.start)?;
    let sizes = be(bytes, body.start + 4, 2)? as u16;
    let (offset_size, length_size) = (usize::from(sizes >> 12), usize::from((sizes >> 8) & 0xF));
    let base_size = usize::from((sizes >> 4) & 0xF);
    let index_size = if version >= 1 { usize::from(sizes & 0xF) } else { 0 };
    if [offset_size, length_size, base_size, index_size]
        .iter()
        .any(|&n| !matches!(n, 0 | 4 | 8))
    {
        return None;
    }
    let mut at = body.start + 6;
    let count = if version < 2 {
        let c = be(bytes, at, 2)?;
        at += 2;
        c
    } else {
        let c = be(bytes, at, 4)?;
        at += 4;
        c
    };
    let mut items = Vec::new();
    for _ in 0..count {
        let id_size = if version < 2 { 2 } else { 4 };
        let id = be(bytes, at, id_size)? as u32;
        at += id_size;
        let method = if version >= 1 {
            let m = be(bytes, at, 2)? as u16 & 0xF;
            at += 2;
            m
        } else {
            0
        };
        let data_ref = be(bytes, at, 2)? as u16;
        at += 2;
        let base = be(bytes, at, base_size)?;
        at += base_size;
        let n = be(bytes, at, 2)?;
        at += 2;
        let mut extents = Vec::new();
        for _ in 0..n {
            let index = be(bytes, at, index_size)?;
            at += index_size;
            let offset = be(bytes, at, offset_size)?;
            at += offset_size;
            let length = be(bytes, at, length_size)?;
            at += length_size;
            base.checked_add(offset)?.checked_add(length)?;
            extents.push(Extent { index, offset, length });
        }
        items.push(ItemLoc {
            id,
            method,
            data_ref,
            base,
            extents,
        });
    }
    Some(Iloc {
        version,
        offset_size,
        length_size,
        base_size,
        index_size,
        items,
    })
}

impl Iloc {
    pub(super) fn write(
        &self,
        shift: &dyn Fn(u64) -> Result<u64>,
        idat_shift: &dyn Fn(u64) -> Result<u64>,
    ) -> Result<Vec<u8>> {
        let mut out = vec![self.version, 0, 0, 0];
        out.push((self.offset_size as u8) << 4 | self.length_size as u8);
        out.push((self.base_size as u8) << 4 | if self.version >= 1 { self.index_size as u8 } else { 0 });
        put(&mut out, self.items.len() as u64, if self.version < 2 { 2 } else { 4 });
        for item in &self.items {
            put(&mut out, u64::from(item.id), if self.version < 2 { 2 } else { 4 });
            if self.version >= 1 {
                put(&mut out, u64::from(item.method), 2);
            }
            put(&mut out, u64::from(item.data_ref), 2);
            let (base, extents) = self.moved(item, shift, idat_shift)?;
            put(&mut out, base, self.base_size);
            put(&mut out, extents.len() as u64, 2);
            for (index, offset, length) in extents {
                put(&mut out, index, self.index_size);
                put(&mut out, offset, self.offset_size);
                put(&mut out, length, self.length_size);
            }
        }
        Ok(out)
    }

    /// The base and the extents (index, offset, length) of `item` after its data moved.
    fn moved(
        &self,
        item: &ItemLoc,
        shift: &dyn Fn(u64) -> Result<u64>,
        idat_shift: &dyn Fn(u64) -> Result<u64>,
    ) -> Result<(u64, Vec<(u64, u64, u64)>)> {
        let mut extents: Vec<_> = item.extents.iter().map(|e| (e.index, e.offset, e.length)).collect();
        if !matches!(item.method, 0 | 1) || item.data_ref != 0 {
            return Ok((item.base, extents));
        }
        let shift = if item.method == 0 { shift } else { idat_shift };
        let deltas: Vec<i64> = extents
            .iter()
            .map(|&(_, offset, _)| {
                let absolute = item.base + offset;
                Ok(shift(absolute)?.wrapping_sub(absolute).cast_signed())
            })
            .collect::<Result<_>>()?;
        let offsets: Option<Vec<u64>> = extents
            .iter()
            .zip(&deltas)
            .map(|(e, &delta)| e.1.checked_add_signed(delta).filter(|&o| fits(o, self.offset_size)))
            .collect();
        if let Some(offsets) = offsets {
            for (e, offset) in extents.iter_mut().zip(offsets) {
                e.1 = offset;
            }
            return Ok((item.base, extents));
        }
        deltas
            .first()
            .filter(|&&first| deltas.iter().all(|&d| d == first))
            .and_then(|&delta| item.base.checked_add_signed(delta))
            .filter(|&base| fits(base, self.base_size))
            .map(|base| (base, extents))
            .ok_or_else(|| Error::unsupported(CODEC, "item offsets that cannot be moved"))
    }

    /// Moves every item whose data is outside of the `meta` box.
    pub(super) fn apply(&mut self, shift: &dyn Fn(u64) -> Result<u64>) -> Result<()> {
        for i in 0..self.items.len() {
            let (base, extents) = self.moved(&self.items[i], shift, &|a| Ok(a))?;
            self.items[i].base = base;
            for (extent, (_, offset, _)) in self.items[i].extents.iter_mut().zip(extents) {
                extent.offset = offset;
            }
        }
        Ok(())
    }

    /// Points the item `id` at `len` bytes at `offset` of the file; the box keeps its size.
    pub(super) fn repoint(&mut self, id: u32, offset: u64, len: u64) -> Result<()> {
        let (base, relative) = if fits(offset, self.offset_size) {
            (0, offset)
        } else {
            (offset, 0)
        };
        if !fits(base, self.base_size) || !fits(len, self.length_size) {
            return Err(Error::unsupported(CODEC, "item offsets of this size"));
        }
        for item in self.items.iter_mut().filter(|l| l.id == id) {
            let [extent] = &mut item.extents[..] else {
                return Err(Error::unsupported(CODEC, "an item in several pieces"));
            };
            (extent.offset, extent.length) = (relative, len);
            item.base = base;
        }
        Ok(())
    }
}
