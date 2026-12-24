//! The items in the `meta` boxes of the tracks of an image sequence. libavif stores EXIF and XMP of an animation there
//! too, usually as a second reference to the data of the file's own items. The boxes keep their sizes, so that nothing
//! inside of `moov` moves: what an item leaves behind becomes a `free` box.

use super::{
    BoxAt, CODEC, FULL_BOX_HEADER, Items, boxes, corrupt, find, parse_items,
    strip::{rebuild_iinf, rebuild_iref},
    wrap,
};
use crate::{Error, Result, prelude::*};

const BOX_HEADER: usize = 8;

/// The items of every track of `moov`.
pub(super) fn items(bytes: &[u8], moov: &BoxAt) -> Result<Vec<Items>> {
    let mut out = Vec::new();
    for track in boxes(bytes, moov.body())?.iter().filter(|b| b.kind == *b"trak") {
        let children = boxes(bytes, track.body())?;
        let Some(meta) = find(&children, *b"meta") else {
            continue;
        };
        let has_items = boxes(bytes, meta.body().start + FULL_BOX_HEADER..meta.end)
            .is_ok_and(|inner| find(&inner, *b"iinf").is_some() && find(&inner, *b"iloc").is_some());
        if has_items {
            out.push(parse_items(bytes, meta)?);
        }
    }
    Ok(out)
}

/// Writes the `meta` box of a track without the items `removed` over its place in `out`, which is laid out like `bytes`
/// at `delta`.
pub(super) fn write_into(bytes: &[u8], items: &Items, removed: &[u32], out: &mut [u8], delta: usize) -> Result<()> {
    let start = items.meta.body().start;
    let mut body = bytes[start..start + FULL_BOX_HEADER].to_vec();
    for child in &items.children {
        if child.start == items.iinf.start {
            body.extend(wrap(*b"iinf", &rebuild_iinf(bytes, items, removed)));
        } else if child.start == items.iloc.start {
            body.extend(wrap(*b"iloc", &items.iloc_data.write(&|a| Ok(a), &|a| Ok(a))?));
        } else if child.kind == *b"iref" {
            body.extend(wrap(*b"iref", &rebuild_iref(bytes, child, removed)?));
        } else {
            body.extend_from_slice(&bytes[child.start..child.end]);
        }
    }
    let free = items.meta.body().len().checked_sub(body.len());
    match free {
        Some(0) => {}
        Some(free) if free >= BOX_HEADER => body.extend(wrap(*b"free", &vec![0; free - BOX_HEADER])),
        _ => return Err(Error::unsupported(CODEC, "the items of this track cannot be changed")),
    }
    out.get_mut(start - delta..items.meta.end - delta)
        .filter(|target| target.len() == body.len())
        .ok_or_else(|| corrupt("track out of range"))?
        .copy_from_slice(&body);
    Ok(())
}
