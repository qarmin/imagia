//! HEIF and AVIF files: EXIF and XMP are items of the `meta` box. Removing one deletes its `infe`, `iloc` and `iref`
//! entries and its bytes in `mdat`; the offsets of the other items are recomputed. An ICC profile is a `colr` property
//! (`prof` or `rICC`) that items refer to by index: removing it drops the box from `ipco` and renumbers the associations
//! of `ipma`, and the offsets in `iloc` move with the smaller `meta` box.

use core::ops::Range;

mod chunks;
mod props;

use super::{Kind, MetadataKinds, Segment};
use crate::{Error, Result};

const CODEC: &str = "heif metadata";

fn corrupt(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

#[derive(Clone, Debug)]
struct BoxAt {
    start: usize,
    header: usize,
    end: usize,
    kind: [u8; 4],
}

impl BoxAt {
    fn body(&self) -> Range<usize> {
        self.start + self.header..self.end
    }
}

fn be(bytes: &[u8], at: usize, size: usize) -> Option<u64> {
    let raw = bytes.get(at..at.checked_add(size)?)?;
    Some(raw.iter().fold(0_u64, |acc, &b| acc << 8 | u64::from(b)))
}

fn put(out: &mut Vec<u8>, value: u64, size: usize) {
    out.extend_from_slice(&value.to_be_bytes()[8 - size..]);
}

fn boxes(bytes: &[u8], range: Range<usize>) -> Result<Vec<BoxAt>> {
    let mut out = Vec::new();
    let mut at = range.start;
    while at + 8 <= range.end {
        let size = be(bytes, at, 4).ok_or_else(|| corrupt("truncated box").with_kind(crate::ErrorKind::Truncated))?;
        let kind: [u8; 4] = bytes
            .get(at + 4..at + 8)
            .and_then(|k| k.try_into().ok())
            .ok_or_else(|| corrupt("truncated box").with_kind(crate::ErrorKind::Truncated))?;
        let (header, total) = match size {
            0 => (8, range.end - at),
            1 => (
                16,
                usize::try_from(
                    be(bytes, at + 8, 8)
                        .ok_or_else(|| corrupt("truncated box").with_kind(crate::ErrorKind::Truncated))?,
                )
                .map_err(|_| corrupt("box too large"))?,
            ),
            n => (8, n as usize),
        };
        let end = at.checked_add(total).filter(|&e| total >= header && e <= range.end);
        let end = end.ok_or_else(|| corrupt("box size out of range"))?;
        out.push(BoxAt {
            start: at,
            header,
            end,
            kind,
        });
        at = end;
    }
    Ok(out)
}

/// The `moov` box at `start..end` of `bytes` with every chunk offset passed through `shift`.
pub(crate) fn shifted_moov(
    bytes: &[u8],
    start: usize,
    end: usize,
    shift: &dyn Fn(u64) -> Result<u64>,
) -> Result<Vec<u8>> {
    let moov = boxes(bytes, start..end)?
        .into_iter()
        .next()
        .ok_or_else(|| corrupt("empty moov box"))?;
    let mut out = bytes[start..end].to_vec();
    chunks::shift_chunk_offsets(bytes, &moov, &mut out, start, shift)?;
    Ok(out)
}

fn find(list: &[BoxAt], kind: [u8; 4]) -> Option<&BoxAt> {
    list.iter().find(|b| b.kind == kind)
}

struct ItemInfo {
    id: u32,
    kind: [u8; 4],
    content_type: String,
    boxed: BoxAt,
}

struct Extent {
    index: u64,
    offset: u64,
    length: u64,
}

struct ItemLoc {
    id: u32,
    method: u16,
    data_ref: u16,
    base: u64,
    extents: Vec<Extent>,
}

struct Iloc {
    version: u8,
    offset_size: usize,
    length_size: usize,
    base_size: usize,
    index_size: usize,
    items: Vec<ItemLoc>,
}

fn cstring(bytes: &[u8], at: usize, end: usize) -> (String, usize) {
    let slice = &bytes[at.min(end)..end];
    let len = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    (String::from_utf8_lossy(&slice[..len]).into_owned(), at + len + 1)
}

fn parse_infe(bytes: &[u8], b: &BoxAt) -> Option<ItemInfo> {
    let body = b.body();
    let version = *bytes.get(body.start)?;
    let mut at = body.start + 4;
    let (id, kind, content_type);
    if version >= 2 {
        let id_size = if version == 2 { 2 } else { 4 };
        id = be(bytes, at, id_size)? as u32;
        at += id_size + 2;
        kind = bytes.get(at..at + 4)?.try_into().ok()?;
        at += 4;
        let (_, next) = cstring(bytes, at, body.end);
        content_type = if &kind == b"mime" {
            cstring(bytes, next, body.end).0
        } else {
            String::new()
        };
    } else {
        id = be(bytes, at, 2)? as u32;
        kind = *b"mime";
        content_type = String::new();
    }
    Some(ItemInfo {
        id,
        kind,
        content_type,
        boxed: b.clone(),
    })
}

fn parse_iloc(bytes: &[u8], b: &BoxAt) -> Option<Iloc> {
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
    fn write(&self, shift: &dyn Fn(u64) -> Result<u64>, idat_shift: &dyn Fn(u64) -> Result<u64>) -> Result<Vec<u8>> {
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
            let mut base = item.base;
            let mut extents: Vec<(u64, u64, u64)> =
                item.extents.iter().map(|e| (e.index, e.offset, e.length)).collect();
            if matches!(item.method, 0 | 1) && item.data_ref == 0 {
                let shift = if item.method == 0 { shift } else { idat_shift };
                let moved: Vec<(u64, u64)> = extents
                    .iter()
                    .map(|&(_, off, _)| {
                        let absolute = item.base + off;
                        Ok((absolute, shift(absolute)?))
                    })
                    .collect::<Result<_>>()?;
                let per_extent = moved
                    .iter()
                    .zip(&extents)
                    .all(|(&(old, new), &(_, off, _))| off >= old - new);
                if per_extent {
                    for (e, &(old, new)) in extents.iter_mut().zip(&moved) {
                        e.1 -= old - new;
                    }
                } else if let Some(&(old, new)) = moved.first()
                    && moved.iter().all(|&(o, n)| o - n == old - new)
                    && item.base >= old - new
                {
                    base -= old - new;
                } else {
                    return Err(Error::unsupported(CODEC, "item offsets that cannot be moved"));
                }
            }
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
}

struct Parsed {
    meta: BoxAt,
    children: Vec<BoxAt>,
    iinf: BoxAt,
    iloc: BoxAt,
    infos: Vec<ItemInfo>,
    iloc_data: Iloc,
    top: Vec<BoxAt>,
}

fn parse(bytes: &[u8]) -> Result<Parsed> {
    let top = boxes(bytes, 0..bytes.len())?;
    let meta = find(&top, *b"meta").ok_or_else(|| corrupt("no meta box"))?.clone();
    let body = meta.body();
    let children = boxes(bytes, body.start + 4..body.end)?;
    let iinf = find(&children, *b"iinf").ok_or_else(|| corrupt("no iinf box"))?.clone();
    let iloc = find(&children, *b"iloc").ok_or_else(|| corrupt("no iloc box"))?.clone();
    let version = *bytes
        .get(iinf.body().start)
        .ok_or_else(|| corrupt("truncated iinf").with_kind(crate::ErrorKind::Truncated))?;
    let count_size = if version == 0 { 2 } else { 4 };
    let infos = boxes(bytes, iinf.body().start + 4 + count_size..iinf.end)?
        .iter()
        .filter(|b| b.kind == *b"infe")
        .filter_map(|b| parse_infe(bytes, b))
        .collect();
    let iloc_data = parse_iloc(bytes, &iloc).ok_or_else(|| corrupt("malformed iloc box"))?;
    Ok(Parsed {
        meta,
        children,
        iinf,
        iloc,
        infos,
        iloc_data,
        top,
    })
}

fn item_range(p: &Parsed, id: u32) -> Option<Range<usize>> {
    let loc = p.iloc_data.items.iter().find(|l| l.id == id)?;
    if loc.method != 0 || loc.data_ref != 0 {
        return None;
    }
    let extent = loc.extents.first()?;
    let start = usize::try_from(loc.base.checked_add(extent.offset)?).ok()?;
    Some(start..start.checked_add(usize::try_from(extent.length).ok()?)?)
}

fn classify(bytes: &[u8], p: &Parsed, info: &ItemInfo) -> Option<(Kind, &'static str)> {
    match &info.kind {
        b"Exif" => Some((Kind::Exif, "Exif")),
        b"mime" if info.content_type == "application/rdf+xml" => Some((Kind::Xmp, "mime")),
        b"mime" => {
            let data = bytes.get(item_range(p, info.id)?)?;
            data.windows(11)
                .take(64)
                .any(|w| w == b"<x:xmpmeta " || w.starts_with(b"<?xpacket"))
                .then_some((Kind::Xmp, "mime"))
        }
        _ => None,
    }
}

/// Boxes no item data can lie in.
const STRUCTURAL_BOXES: [&[u8; 4]; 3] = [b"ftyp", b"meta", b"moov"];
const ICC_TYPES: [&[u8; 4]; 2] = [b"prof", b"rICC"];

fn is_icc(bytes: &[u8], b: &BoxAt) -> bool {
    b.kind == *b"colr"
        && bytes
            .get(b.body().start..b.body().start + 4)
            .is_some_and(|t| ICC_TYPES.iter().any(|icc| t == icc.as_slice()))
}

/// The property boxes of `ipco` and the `ipma` boxes of the `iprp` box of the file.
fn properties(bytes: &[u8], p: &Parsed) -> Result<(Vec<BoxAt>, Vec<BoxAt>)> {
    let Some(iprp) = find(&p.children, *b"iprp") else {
        return Ok((Vec::new(), Vec::new()));
    };
    let inner = boxes(bytes, iprp.body())?;
    let props = match find(&inner, *b"ipco") {
        Some(ipco) => boxes(bytes, ipco.body())?,
        None => Vec::new(),
    };
    Ok((props, inner.into_iter().filter(|b| b.kind == *b"ipma").collect()))
}

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    let p = parse(bytes)?;
    for b in properties(bytes, &p)?.0.iter().filter(|b| is_icc(bytes, b)) {
        out.push(Segment {
            kind: Kind::Icc,
            label: "colr",
            range: b.start..b.end,
            payload: b.body().start + 4..b.end,
        });
    }
    for info in &p.infos {
        let Some((kind, label)) = classify(bytes, &p, info) else {
            continue;
        };
        let range = item_range(&p, info.id).filter(|r| r.end <= bytes.len()).unwrap_or(0..0);
        let payload = match kind {
            Kind::Exif => {
                let offset = be(bytes, range.start, 4).unwrap_or(u64::MAX) as usize;
                range.start.saturating_add(4).saturating_add(offset).min(range.end)..range.end
            }
            _ => range.clone(),
        };
        out.push(Segment {
            kind,
            label,
            range,
            payload,
        });
    }
    Ok(())
}

fn rebuild_iinf(bytes: &[u8], p: &Parsed, removed: &[u32]) -> Vec<u8> {
    let b = &p.iinf;
    let version = bytes[b.body().start];
    let count_size = if version == 0 { 2 } else { 4 };
    let kept: Vec<&ItemInfo> = p.infos.iter().filter(|i| !removed.contains(&i.id)).collect();
    let mut out = bytes[b.body().start..b.body().start + 4].to_vec();
    put(&mut out, kept.len() as u64, count_size);
    for info in kept {
        out.extend_from_slice(&bytes[info.boxed.start..info.boxed.end]);
    }
    out
}

fn rebuild_iref(bytes: &[u8], b: &BoxAt, removed: &[u32]) -> Result<Vec<u8>> {
    let version = bytes[b.body().start];
    let id_size = if version == 0 { 2 } else { 4 };
    let mut out = bytes[b.body().start..b.body().start + 4].to_vec();
    for reference in boxes(bytes, b.body().start + 4..b.end)? {
        let from = be(bytes, reference.body().start, id_size)
            .ok_or_else(|| corrupt("truncated iref").with_kind(crate::ErrorKind::Truncated))? as u32;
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

fn wrap(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 16);
    if let Ok(size) = u32::try_from(body.len() + 8) {
        out.extend_from_slice(&size.to_be_bytes());
    } else {
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&kind);
        out.extend_from_slice(&(body.len() as u64 + 16).to_be_bytes());
        out.extend_from_slice(body);
        return out;
    }
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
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
    let mut p = parse(bytes)?;
    let new_iprp = if kinds.contains(MetadataKinds::ICC) {
        props::iprp_without_icc(bytes, &p)?
    } else {
        None
    };
    let removed: Vec<u32> = p
        .infos
        .iter()
        .filter(|i| classify(bytes, &p, i).is_some_and(|(kind, _)| kinds.contains(kind.flag())))
        .map(|i| i.id)
        .collect();
    if removed.is_empty() && new_iprp.is_none() {
        return Ok(None);
    }
    let mdats: Vec<&BoxAt> = p.top.iter().filter(|b| b.kind == *b"mdat").collect();
    let ranges_of = |loc: &ItemLoc| -> Vec<Range<usize>> {
        loc.extents
            .iter()
            .filter_map(|e| {
                let start = usize::try_from(loc.base + e.offset).ok()?;
                Some(start..start + usize::try_from(e.length).ok()?)
            })
            .collect()
    };
    let erasable = |r: &Range<usize>| {
        p.top
            .iter()
            .any(|b| !STRUCTURAL_BOXES.contains(&&b.kind) && b.body().start <= r.start && r.end <= b.end)
    };
    let is_idat = |l: &ItemLoc| l.method == 1 && l.data_ref == 0;
    let kept = || p.iloc_data.items.iter().filter(|l| !removed.contains(&l.id));
    let kept_ranges: Vec<Range<usize>> = kept().filter(|l| !is_idat(l)).flat_map(ranges_of).collect();
    let kept_idat_ranges: Vec<Range<usize>> = kept().filter(|l| is_idat(l)).flat_map(ranges_of).collect();
    let overlaps = |kept: &[Range<usize>], r: &Range<usize>| kept.iter().any(|k| k.start < r.end && r.start < k.end);
    let mut cut: Vec<Range<usize>> = Vec::new();
    let mut idat_cut: Vec<Range<usize>> = Vec::new();
    let mut zeroed: Vec<Range<usize>> = Vec::new();
    for loc in p.iloc_data.items.iter().filter(|l| removed.contains(&l.id)) {
        if is_idat(loc) {
            idat_cut.extend(
                ranges_of(loc)
                    .into_iter()
                    .filter(|r| !r.is_empty() && !overlaps(&kept_idat_ranges, r)),
            );
            continue;
        }
        if loc.method != 0 || loc.data_ref != 0 {
            continue;
        }
        for e in &loc.extents {
            let (Ok(start), Ok(len)) = (usize::try_from(loc.base + e.offset), usize::try_from(e.length)) else {
                continue;
            };
            let range = start..start + len;
            let inside = mdats
                .iter()
                .any(|m| m.body().start <= range.start && range.end <= m.end);
            let shared = overlaps(&kept_ranges, &range);
            if inside && !shared && !range.is_empty() {
                cut.push(range);
            } else if !shared && erasable(&range) {
                zeroed.push(range);
            }
        }
    }
    idat_cut.sort_by_key(|r| r.start);
    idat_cut.dedup();
    if idat_cut.windows(2).any(|w| w[0].end > w[1].start) {
        return Err(Error::unsupported(CODEC, "overlapping item data"));
    }
    cut.sort_by_key(|r| r.start);
    if cut.windows(2).any(|w| w[0].end > w[1].start) {
        return Err(Error::unsupported(CODEC, "overlapping item data"));
    }
    p.iloc_data.items.retain(|l| !removed.contains(&l.id));

    let build_meta = |shift: &dyn Fn(u64) -> Result<u64>| -> Result<Vec<u8>> {
        let idat_shift = |a: u64| -> Result<u64> {
            let a = usize::try_from(a).map_err(|_| corrupt("offset out of range"))?;
            let before: usize = idat_cut.iter().filter(|r| r.end <= a).map(ExactSizeIterator::len).sum();
            Ok((a - before) as u64)
        };
        let mut body = bytes[p.meta.body().start..p.meta.body().start + 4].to_vec();
        for child in &p.children {
            let new = if child.start == p.iinf.start {
                Some(wrap(*b"iinf", &rebuild_iinf(bytes, &p, &removed)))
            } else if child.start == p.iloc.start {
                Some(wrap(*b"iloc", &p.iloc_data.write(shift, &idat_shift)?))
            } else if &child.kind == b"iprp" && new_iprp.is_some() {
                new_iprp.clone()
            } else if &child.kind == b"idat" && !idat_cut.is_empty() {
                Some(wrap(*b"idat", &without_ranges(&bytes[child.body()], &idat_cut)))
            } else if &child.kind == b"iref" {
                Some(wrap(*b"iref", &rebuild_iref(bytes, child, &removed)?))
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
    let probe = build_meta(&|a| Ok(a))?;
    let meta_delta = (p.meta.end - p.meta.start).saturating_sub(probe.len());
    let meta_end = p.meta.end;
    let shift = |a: u64| -> Result<u64> {
        let a_usize = usize::try_from(a).map_err(|_| corrupt("offset out of range"))?;
        let removed_before: usize = cut
            .iter()
            .filter(|r| r.end <= a_usize)
            .map(ExactSizeIterator::len)
            .sum::<usize>()
            + if meta_end <= a_usize { meta_delta } else { 0 };
        Ok(a - removed_before as u64)
    };
    let new_meta = build_meta(&shift)?;

    let mut out = Vec::with_capacity(bytes.len());
    for b in &p.top {
        if b.start == p.meta.start {
            out.extend_from_slice(&new_meta);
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
