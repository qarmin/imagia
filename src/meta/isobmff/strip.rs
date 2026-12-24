//! Removing items: the tables without them, the data cut out of `mdat` and every offset behind it moved.

use core::ops::Range;

use super::{
    BoxAt, CODEC, FULL_BOX_HEADER, ItemInfo, Items, Parsed, be, boxes, chunks, classify, corrupt, find, iloc::ItemLoc,
    parse, props, put, tracks, typed_kind, wrap,
};
use crate::{Error, Result, meta::MetadataKinds, prelude::*};

/// Boxes no item data can lie in.
const STRUCTURAL_BOXES: [&[u8; 4]; 3] = [b"ftyp", b"meta", b"moov"];

pub(super) fn rebuild_iinf(bytes: &[u8], p: &Items, removed: &[u32]) -> Vec<u8> {
    let b = &p.iinf;
    let version = bytes[b.body().start];
    let count_size = if version == 0 { 2 } else { 4 };
    let kept: Vec<&ItemInfo> = p.infos.iter().filter(|i| !removed.contains(&i.id)).collect();
    let mut out = bytes[b.body().start..b.body().start + FULL_BOX_HEADER].to_vec();
    put(&mut out, kept.len() as u64, count_size);
    for info in kept {
        out.extend_from_slice(&bytes[info.boxed.start..info.boxed.end]);
    }
    out
}

pub(super) fn rebuild_iref(bytes: &[u8], b: &BoxAt, removed: &[u32]) -> Result<Vec<u8>> {
    let truncated = || corrupt("truncated iref").with_kind(crate::ErrorKind::Truncated);
    let mut out = bytes[b.body()].get(..FULL_BOX_HEADER).ok_or_else(truncated)?.to_vec();
    let id_size = if out[0] == 0 { 2 } else { 4 };
    for reference in boxes(bytes, b.body().start + FULL_BOX_HEADER..b.end)? {
        let from = be(bytes, reference.body().start, id_size).ok_or_else(truncated)? as u32;
        if !removed.contains(&from) {
            out.extend_from_slice(&bytes[reference.start..reference.end]);
        }
    }
    Ok(out)
}

fn without_ranges(data: &[u8], cut: &[Range<usize>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut at = 0;
    for r in cut {
        out.extend_from_slice(&data[at.min(data.len())..r.start.min(data.len())]);
        at = r.end;
    }
    out.extend_from_slice(&data[at.min(data.len())..]);
    out
}

/// The header of `b` for a body of `len` bytes, as long as before: item offsets are measured behind it.
fn resized_header(bytes: &[u8], b: &BoxAt, len: usize) -> Vec<u8> {
    const WIDE_HEADER: usize = 16;
    let mut header = bytes[b.start..b.start + b.header].to_vec();
    if b.header == WIDE_HEADER {
        header[8..].copy_from_slice(&((len + b.header) as u64).to_be_bytes());
    } else if header[..4] != [0; 4] {
        header[..4].copy_from_slice(&((len + b.header) as u32).to_be_bytes());
    }
    header
}

/// The file without the EXIF and XMP items and the ICC profile of `kinds`; `None` when there was nothing to remove.
pub(crate) fn strip(bytes: &[u8], kinds: MetadataKinds) -> Result<Option<Vec<u8>>> {
    strip_items(bytes, kinds, false)
}

/// Like [`strip`] before new items of `kinds` are added: the tracks keep theirs without data, for [`shifted_moov`] to
/// point at the new one.
pub(crate) fn strip_before_replacing(bytes: &[u8], kinds: MetadataKinds) -> Result<Option<Vec<u8>>> {
    strip_items(bytes, kinds, true)
}

fn byte_ranges(loc: &ItemLoc) -> impl Iterator<Item = Range<usize>> {
    loc.extents.iter().filter_map(|e| {
        let start = usize::try_from(loc.base + e.offset).ok()?;
        Some(start..start.checked_add(usize::try_from(e.length).ok()?)?)
    })
}

fn is_idat(loc: &ItemLoc) -> bool {
    loc.method == 1 && loc.data_ref == 0
}

fn overlaps(kept: &[Range<usize>], r: &Range<usize>) -> bool {
    kept.iter().any(|k| k.start < r.end && r.start < k.end)
}

fn sorted_cuts(mut cut: Vec<Range<usize>>) -> Result<Vec<Range<usize>>> {
    cut.sort_by_key(|r| (r.start, r.end));
    cut.dedup();
    if cut.windows(2).any(|w| w[0].end > w[1].start) {
        return Err(Error::unsupported(CODEC, "overlapping item data"));
    }
    Ok(cut)
}

/// What removing items takes out of the file.
#[derive(Default)]
struct Removal {
    /// Ranges of `mdat` that are cut out.
    cut: Vec<Range<usize>>,
    /// Ranges of the `idat` box of the file's `meta` box, counted from its start.
    idat_cut: Vec<Range<usize>>,
    /// Ranges that are overwritten with zeros where they are.
    zeroed: Vec<Range<usize>>,
}

/// `removed` has the item ids of [`Parsed::all_items`], in the same order.
fn plan_removal(bytes: &[u8], p: &Parsed, removed: &[Vec<u32>]) -> Result<Removal> {
    let mdats: Vec<&BoxAt> = p.top.iter().filter(|b| b.kind == *b"mdat").collect();
    let erasable = |r: &Range<usize>| {
        p.top
            .iter()
            .any(|b| !STRUCTURAL_BOXES.contains(&&b.kind) && b.body().start <= r.start && r.end <= b.end)
    };
    let kept_ranges: Vec<Range<usize>> = p
        .all_items()
        .zip(removed)
        .flat_map(|(items, removed)| items.iloc_data.items.iter().filter(|l| !removed.contains(&l.id)))
        .filter(|l| !is_idat(l))
        .flat_map(byte_ranges)
        .collect();
    let mut plan = Removal::default();
    for (index, (items, removed)) in p.all_items().zip(removed).enumerate() {
        let of_file = index == 0 && p.file.is_some();
        let (gone, kept): (Vec<&ItemLoc>, Vec<_>) = items.iloc_data.items.iter().partition(|l| removed.contains(&l.id));
        let kept_idat: Vec<Range<usize>> = kept.into_iter().filter(|l| is_idat(l)).flat_map(byte_ranges).collect();
        for loc in gone {
            if is_idat(loc) {
                let ranges = byte_ranges(loc).filter(|r| !r.is_empty() && !overlaps(&kept_idat, r));
                if of_file {
                    plan.idat_cut.extend(ranges);
                } else if let Some(idat) = find(&items.children, *b"idat") {
                    let start = idat.body().start;
                    plan.zeroed.extend(
                        ranges
                            .filter(|r| r.end <= idat.body().len())
                            .map(|r| start + r.start..start + r.end),
                    );
                }
                continue;
            }
            if loc.method != 0 || loc.data_ref != 0 {
                continue;
            }
            for range in byte_ranges(loc).filter(|r| !r.is_empty() && !overlaps(&kept_ranges, r)) {
                let inside = mdats
                    .iter()
                    .any(|m| m.body().start <= range.start && range.end <= m.end);
                if inside {
                    plan.cut.push(range);
                } else if erasable(&range) && range.end <= bytes.len() {
                    plan.zeroed.push(range);
                }
            }
        }
    }
    plan.idat_cut = sorted_cuts(plan.idat_cut)?;
    plan.cut = sorted_cuts(plan.cut)?;
    Ok(plan)
}

fn strip_items(bytes: &[u8], kinds: MetadataKinds, tracks_keep_items: bool) -> Result<Option<Vec<u8>>> {
    let mut p = parse(bytes)?;
    let new_iprp = match &p.file {
        Some(file) if kinds.contains(MetadataKinds::ICC) => props::iprp_without_icc(bytes, file)?,
        _ => None,
    };
    let mut removed: Vec<Vec<u32>> = p
        .all_items()
        .map(|items| {
            let selected =
                |i: &&ItemInfo| classify(bytes, items, i).is_some_and(|(kind, _)| kinds.contains(kind.flag()));
            items.infos.iter().filter(selected).map(|i| i.id).collect()
        })
        .collect();
    if removed.iter().all(Vec::is_empty) && new_iprp.is_none() {
        return Ok(None);
    }
    let Removal { cut, idat_cut, zeroed } = plan_removal(bytes, &p, &removed)?;
    if tracks_keep_items {
        for (items, removed) in p.all_items().zip(&mut removed).skip(usize::from(p.file.is_some())) {
            let movable = |id: u32| {
                let mut locs = items.iloc_data.items.iter().filter(|l| l.id == id);
                locs.all(|l| l.method == 0 && l.data_ref == 0 && l.extents.len() == 1)
                    && items.infos.iter().any(|i| i.id == id && typed_kind(i).is_some())
            };
            removed.retain(|&id| !movable(id));
        }
    }
    for (items, removed) in p.file.iter_mut().chain(&mut p.tracks).zip(&removed) {
        items.iloc_data.items.retain(|l| !removed.contains(&l.id));
    }
    let removed_of_file: &[u32] = p.file.as_ref().map_or(&[], |_| &removed[0]);
    let removed_of_tracks = &removed[usize::from(p.file.is_some())..];

    let build_meta = |file: &Items, shift: &dyn Fn(u64) -> Result<u64>| -> Result<Vec<u8>> {
        let idat_shift = |a: u64| -> Result<u64> {
            let a = usize::try_from(a).map_err(|_| corrupt("offset out of range"))?;
            let before: usize = idat_cut.iter().filter(|r| r.end <= a).map(ExactSizeIterator::len).sum();
            Ok((a - before) as u64)
        };
        let mut body = bytes[file.meta.body().start..file.meta.body().start + FULL_BOX_HEADER].to_vec();
        for child in &file.children {
            let new = if child.start == file.iinf.start {
                Some(wrap(*b"iinf", &rebuild_iinf(bytes, file, removed_of_file)))
            } else if child.start == file.iloc.start {
                Some(wrap(*b"iloc", &file.iloc_data.write(shift, &idat_shift)?))
            } else if &child.kind == b"iprp" && new_iprp.is_some() {
                new_iprp.clone()
            } else if &child.kind == b"idat" && !idat_cut.is_empty() {
                Some(wrap(*b"idat", &without_ranges(&bytes[child.body()], &idat_cut)))
            } else if &child.kind == b"iref" {
                Some(wrap(*b"iref", &rebuild_iref(bytes, child, removed_of_file)?))
            } else {
                None
            };
            match new {
                Some(n) => body.extend_from_slice(&n),
                None => body.extend_from_slice(&bytes[child.start..child.end]),
            }
        }
        Ok(wrap(*b"meta", &body))
    };
    let (meta, meta_delta) = match &p.file {
        Some(file) => {
            let probe = build_meta(file, &|a| Ok(a))?;
            (
                file.meta.start..file.meta.end,
                (file.meta.end - file.meta.start).saturating_sub(probe.len()),
            )
        }
        None => (0..0, 0),
    };
    let shift = |a: u64| -> Result<u64> {
        let a_usize = usize::try_from(a).map_err(|_| corrupt("offset out of range"))?;
        if meta_delta != 0 && meta.contains(&a_usize) {
            return Err(Error::unsupported(CODEC, "item data inside of the meta box"));
        }
        let removed_before: usize = cut
            .iter()
            .filter(|r| r.end <= a_usize)
            .map(ExactSizeIterator::len)
            .sum::<usize>()
            + if meta.end <= a_usize { meta_delta } else { 0 };
        Ok(a - removed_before as u64)
    };
    let mut out = Vec::with_capacity(bytes.len());
    for b in &p.top {
        if let Some(file) = p.file.as_ref().filter(|file| file.meta.start == b.start) {
            out.extend_from_slice(&build_meta(file, &shift)?);
        } else if b.kind == *b"mdat" && cut.iter().any(|r| b.body().start <= r.start && r.end <= b.end) {
            let mut body = Vec::new();
            let mut at = b.body().start;
            for r in cut.iter().filter(|r| b.body().start <= r.start && r.end <= b.end) {
                body.extend_from_slice(&bytes[at..r.start]);
                at = r.end;
            }
            body.extend_from_slice(&bytes[at..b.end]);
            out.extend_from_slice(&resized_header(bytes, b, body.len()));
            out.extend_from_slice(&body);
        } else if b.kind == *b"moov" {
            let mut moov = bytes[b.start..b.end].to_vec();
            chunks::shift_chunk_offsets(bytes, b, &mut moov, b.start, &shift)?;
            for (items, removed) in p.tracks.iter_mut().zip(removed_of_tracks) {
                if b.start < items.meta.start && items.meta.end <= b.end {
                    items.iloc_data.apply(&shift)?;
                    tracks::write_into(bytes, items, removed, &mut moov, b.start)?;
                }
            }
            out.extend_from_slice(&moov);
        } else {
            out.extend_from_slice(&bytes[b.start..b.end]);
        }
    }
    if !zeroed.is_empty() {
        // zeroed ranges are in original coordinates; map them through the same shift
        for r in zeroed {
            let start = shift(r.start as u64)? as usize;
            if let Some(slice) = out.get_mut(start..start + r.len()) {
                slice.fill(0);
            }
        }
    }
    Ok(Some(out))
}
