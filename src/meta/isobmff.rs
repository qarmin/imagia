//! HEIF and AVIF files: EXIF and XMP are items of the `meta` box. Removing one deletes its `infe`, `iloc` and `iref`
//! entries and its bytes in `mdat`; the offsets of the other items are recomputed. An ICC profile is a `colr` property
//! (`prof` or `rICC`) that items refer to by index: removing it drops the box from `ipco` and renumbers the associations
//! of `ipma`, and the offsets in `iloc` move with the smaller `meta` box.

use core::ops::Range;

use crate::prelude::*;

mod chunks;
mod iloc;
mod props;
mod strip;
mod tracks;

use iloc::{Iloc, parse_iloc};
pub(crate) use strip::{strip, strip_before_replacing};

use super::{Kind, Segment};
use crate::{Error, Result};

const CODEC: &str = "heif metadata";
const FULL_BOX_HEADER: usize = 4;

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

/// The `moov` box at `start..end` of `bytes` with every chunk offset and the items of its tracks passed through `shift`;
/// an item whose kind has an offset and a length in `replaced` is moved there.
pub(crate) fn shifted_moov(
    bytes: &[u8],
    start: usize,
    end: usize,
    shift: &dyn Fn(u64) -> Result<u64>,
    replaced: &dyn Fn(Kind) -> Option<(u64, u64)>,
) -> Result<Vec<u8>> {
    let moov = boxes(bytes, start..end)?
        .into_iter()
        .next()
        .ok_or_else(|| corrupt("empty moov box"))?;
    let mut out = bytes[start..end].to_vec();
    chunks::shift_chunk_offsets(bytes, &moov, &mut out, start, shift)?;
    for mut items in tracks::items(bytes, &moov)? {
        items.iloc_data.apply(shift)?;
        for info in &items.infos {
            if let Some((offset, len)) = typed_kind(info).and_then(|(kind, _)| replaced(kind)) {
                items.iloc_data.repoint(info.id, offset, len)?;
            }
        }
        tracks::write_into(bytes, &items, &[], &mut out, start)?;
    }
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

/// The items of one `meta` box.
struct Items {
    meta: BoxAt,
    children: Vec<BoxAt>,
    iinf: BoxAt,
    iloc: BoxAt,
    infos: Vec<ItemInfo>,
    iloc_data: Iloc,
}

struct Parsed {
    /// `None` for an image sequence without a still picture.
    file: Option<Items>,
    tracks: Vec<Items>,
    top: Vec<BoxAt>,
}

impl Parsed {
    fn all_items(&self) -> impl Iterator<Item = &Items> {
        self.file.iter().chain(&self.tracks)
    }
}

fn parse(bytes: &[u8]) -> Result<Parsed> {
    let top = boxes(bytes, 0..bytes.len())?;
    let moov = find(&top, *b"moov");
    let file = match find(&top, *b"meta") {
        Some(meta) => Some(parse_items(bytes, meta)?),
        None if moov.is_some() => None,
        None => return Err(corrupt("no meta box")),
    };
    let tracks = moov.map_or_else(|| Ok(Vec::new()), |moov| tracks::items(bytes, moov))?;
    Ok(Parsed { file, tracks, top })
}

fn parse_items(bytes: &[u8], meta: &BoxAt) -> Result<Items> {
    let body = meta.body();
    let children = boxes(bytes, body.start + FULL_BOX_HEADER..body.end)?;
    let iinf = find(&children, *b"iinf").ok_or_else(|| corrupt("no iinf box"))?.clone();
    let iloc = find(&children, *b"iloc").ok_or_else(|| corrupt("no iloc box"))?.clone();
    let version = *bytes
        .get(iinf.body().start)
        .ok_or_else(|| corrupt("truncated iinf").with_kind(crate::ErrorKind::Truncated))?;
    let count_size = if version == 0 { 2 } else { 4 };
    let infos = boxes(bytes, iinf.body().start + FULL_BOX_HEADER + count_size..iinf.end)?
        .iter()
        .filter(|b| b.kind == *b"infe")
        .filter_map(|b| parse_infe(bytes, b))
        .collect();
    let iloc_data = parse_iloc(bytes, &iloc).ok_or_else(|| corrupt("malformed iloc box"))?;
    Ok(Items {
        meta: meta.clone(),
        children,
        iinf,
        iloc,
        infos,
        iloc_data,
    })
}

fn item_range(p: &Items, id: u32) -> Option<Range<usize>> {
    let loc = p.iloc_data.items.iter().find(|l| l.id == id)?;
    if loc.method != 0 || loc.data_ref != 0 {
        return None;
    }
    let extent = loc.extents.first()?;
    let start = usize::try_from(loc.base.checked_add(extent.offset)?).ok()?;
    Some(start..start.checked_add(usize::try_from(extent.length).ok()?)?)
}

/// The kind of an item from its type alone.
fn typed_kind(info: &ItemInfo) -> Option<(Kind, &'static str)> {
    match &info.kind {
        b"Exif" => Some((Kind::Exif, "Exif")),
        b"mime" if info.content_type == "application/rdf+xml" => Some((Kind::Xmp, "mime")),
        _ => None,
    }
}

fn classify(bytes: &[u8], p: &Items, info: &ItemInfo) -> Option<(Kind, &'static str)> {
    typed_kind(info).or_else(|| {
        let data = (&info.kind == b"mime")
            .then(|| bytes.get(item_range(p, info.id)?))
            .flatten()?;
        data.windows(11)
            .take(64)
            .any(|w| w == b"<x:xmpmeta " || w.starts_with(b"<?xpacket"))
            .then_some((Kind::Xmp, "mime"))
    })
}

const ICC_TYPES: [&[u8; 4]; 2] = [b"prof", b"rICC"];

fn is_icc(bytes: &[u8], b: &BoxAt) -> bool {
    b.kind == *b"colr"
        && bytes
            .get(b.body().start..b.body().start + 4)
            .is_some_and(|t| ICC_TYPES.iter().any(|icc| t == icc.as_slice()))
}

/// The property boxes of `ipco` and the `ipma` boxes of the `iprp` box of the file.
fn properties(bytes: &[u8], p: &Items) -> Result<(Vec<BoxAt>, Vec<BoxAt>)> {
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
    if let Some(file) = &p.file {
        for b in properties(bytes, file)?.0.iter().filter(|b| is_icc(bytes, b)) {
            out.push(Segment {
                kind: Kind::Icc,
                label: "colr",
                range: b.start..b.end,
                payload: b.body().start + 4..b.end,
            });
        }
    }
    for items in p.all_items() {
        for info in &items.infos {
            let Some((kind, label)) = classify(bytes, items, info) else {
                continue;
            };
            let range = item_range(items, info.id)
                .filter(|r| r.end <= bytes.len())
                .unwrap_or(0..0);
            // a track usually refers to the data of the file's item
            if out.iter().any(|s| s.range == range && !range.is_empty()) {
                continue;
            }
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
    }
    Ok(())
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
