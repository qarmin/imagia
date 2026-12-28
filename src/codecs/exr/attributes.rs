//! Where the header attributes and the chunk offset tables of a file are, for reading and editing its metadata.

use core::ops::Range;

use super::{CODEC, MULTIPART_FLAG, Reader, TILED_FLAG, all_level_blocks, corrupt, is_exr, lines_per_block};
use crate::{Error, Result, prelude::*};

const MAX_ATTRIBUTES: usize = 1 << 16;
const OFFSET_SIZE: usize = 8;

pub(crate) struct Attribute {
    pub name: Range<usize>,
    pub kind: Range<usize>,
    pub value: Range<usize>,
}

pub(crate) struct Layout {
    /// The attributes of every part, in file order.
    pub attributes: Vec<Attribute>,
    /// The end of the attributes of the first part, where a new one goes.
    pub first_end: usize,
    /// The offset tables of every part start here.
    tables_at: usize,
}

/// The attributes that give the number of chunks of a part.
#[derive(Default)]
struct ChunkFields {
    count: Option<usize>,
    window: Option<[i32; 4]>,
    compression: Option<u8>,
    tiles: Option<(usize, usize, u8)>,
    kind: Vec<u8>,
}

fn i32s<const N: usize>(value: &[u8]) -> Option<[i32; N]> {
    let words = value.as_chunks::<4>().0;
    (words.len() == N).then(|| core::array::from_fn(|i| i32::from_le_bytes(words[i])))
}

impl ChunkFields {
    fn read(&mut self, name: &[u8], value: &[u8]) {
        match name {
            b"chunkCount" => self.count = i32s::<1>(value).and_then(|[n]| usize::try_from(n).ok()),
            b"dataWindow" => self.window = i32s(value),
            b"compression" => self.compression = value.first().copied(),
            b"type" => self.kind = value.to_vec(),
            b"tiles" => {
                self.tiles = value.split_at_checked(OFFSET_SIZE).and_then(|(size, mode)| {
                    let [w, h] = i32s(size)?;
                    Some((usize::try_from(w).ok()?, usize::try_from(h).ok()?, *mode.first()?))
                });
            }
            _ => {}
        }
    }

    fn chunks(&self, tiled: bool) -> Result<usize> {
        if let Some(count) = self.count {
            return Ok(count);
        }
        let bad = || corrupt("no chunk count").with_kind(crate::ErrorKind::BadHeader);
        let [x0, y0, x1, y1] = self.window.ok_or_else(bad)?;
        let size = |from: i32, to: i32| {
            usize::try_from(i64::from(to) - i64::from(from) + 1)
                .ok()
                .filter(|&n| n > 0)
        };
        let (width, height) = size(x0, x1).zip(size(y0, y1)).ok_or_else(bad)?;
        if tiled || matches!(self.kind.as_slice(), b"deeptile" | b"tiledimage") {
            let (w, h, mode) = self.tiles.filter(|t| t.0 > 0 && t.1 > 0).ok_or_else(bad)?;
            return all_level_blocks(width, height, w, h, mode).ok_or_else(bad);
        }
        let lines = self
            .compression
            .and_then(lines_per_block)
            .ok_or_else(|| Error::unsupported(CODEC, "unknown compression method"))?;
        Ok(height.div_ceil(lines))
    }
}

impl Layout {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let (layout, _) = Self::walk(bytes)?;
        Ok(layout)
    }

    /// The layout and the fields of every part.
    fn walk(bytes: &[u8]) -> Result<(Self, Vec<ChunkFields>)> {
        if !is_exr(bytes) {
            return Err(corrupt("bad magic").with_kind(crate::ErrorKind::BadHeader));
        }
        let mut r = Reader { b: bytes, at: 4 };
        let multipart = r.i32()? & MULTIPART_FLAG != 0;
        let mut attributes = Vec::new();
        let mut parts = Vec::new();
        let mut first_end = None;
        loop {
            let mut fields = ChunkFields::default();
            let header_at = r.at;
            loop {
                let name = r.at..r.at + r.cstring()?.len();
                if name.is_empty() {
                    break;
                }
                let kind = r.at..r.at + r.cstring()?.len();
                let size = usize::try_from(r.i32()?).map_err(|_| corrupt("bad attribute size"))?;
                let value = r.at..r.at + r.take(size)?.len();
                fields.read(&bytes[name.clone()], &bytes[value.clone()]);
                attributes.push(Attribute { name, kind, value });
                if attributes.len() > MAX_ATTRIBUTES {
                    return Err(corrupt("too many attributes"));
                }
            }
            first_end.get_or_insert(r.at - 1);
            let ends_the_list = r.at - 1 == header_at;
            if !ends_the_list {
                parts.push(fields);
            }
            if !multipart || ends_the_list {
                break;
            }
        }
        let layout = Self {
            attributes,
            first_end: first_end.unwrap_or(r.at),
            tables_at: r.at,
        };
        Ok((layout, parts))
    }
}

/// Adds the bytes that the headers of `out` grew or shrank by to its chunk offsets, which count from the start of the
/// file; `old_len` is the size before the edit.
pub(crate) fn follow_header_size(out: &mut [u8], old_len: usize) -> Result<()> {
    let (layout, parts) = Layout::walk(out)?;
    let tiled = i32s::<1>(&out[4..8]).is_some_and(|[flags]| flags & TILED_FLAG != 0) && parts.len() == 1;
    let mut chunks = 0usize;
    for part in &parts {
        chunks = chunks
            .checked_add(part.chunks(tiled)?)
            .ok_or_else(|| corrupt("bad chunk count"))?;
    }
    let truncated = || corrupt("truncated offset table").with_kind(crate::ErrorKind::Truncated);
    let len = chunks.checked_mul(OFFSET_SIZE).ok_or_else(truncated)?;
    let new_len = out.len();
    let table = out[layout.tables_at..].get_mut(..len).ok_or_else(truncated)?;
    let delta = new_len as i64 - old_len as i64;
    let tables_end = (layout.tables_at + len) as u64;
    for entry in table.as_chunks_mut::<OFFSET_SIZE>().0 {
        let offset = u64::from_le_bytes(*entry);
        // a writer that was interrupted leaves zeros
        if offset != 0 {
            let moved = offset
                .checked_add_signed(delta)
                .filter(|&moved| moved >= tables_end)
                .ok_or_else(|| corrupt("offset table"))?;
            *entry = moved.to_le_bytes();
        }
    }
    Ok(())
}
