//! EXIF and XMP written into finished HEIF and AVIF files: the payloads go into a new `mdat` at the end, `iloc` is
//! rebuilt (offsets behind `meta` shift by its growth), new items get an `infe` and a `cdsc` reference to the primary
//! item, and existing `Exif` or XMP items are removed first (or pointed at the new data when they cannot be). An ICC profile or CICP code points become `colr` properties (`prof`, `nclx`) that
//! replace the matching association of the primary item. Chunk offsets of a `moov` box shift with the data behind `meta`; `mini` files are refused.

use alloc::borrow::Cow;
use core::ops::Range;

use crate::{
    Cicp, Error, Metadata, Result,
    meta::{Kind, MetadataKinds},
    prelude::*,
};

const CODEC: &str = "metadata";
const XMP_TYPE: &[u8] = b"application/rdf+xml";

fn bad(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn unsupported(m: &str) -> Error {
    Error::unsupported(CODEC, m)
}

struct RawBox<'a> {
    kind: [u8; 4],
    body: &'a [u8],
    start: usize,
    end: usize,
    open_ended: bool,
}

fn read_boxes(data: &[u8]) -> Result<Vec<RawBox<'_>>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let head = data
            .get(at..at + 8)
            .ok_or_else(|| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?;
        let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let kind = [head[4], head[5], head[6], head[7]];
        let (header, total) = match size32 {
            0 => (8, data.len() - at),
            1 => {
                let ext = data
                    .get(at + 8..at + 16)
                    .ok_or_else(|| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?;
                let big = u64::from_be_bytes(
                    ext.try_into()
                        .map_err(|_| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?,
                );
                (16, usize::try_from(big).map_err(|_| bad("box too large"))?)
            }
            n => (8, n as usize),
        };
        if total < header {
            return Err(bad("bad box size"));
        }
        let end = at
            .checked_add(total)
            .filter(|&e| e <= data.len())
            .ok_or_else(|| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?;
        out.push(RawBox {
            kind,
            body: &data[at + header..end],
            start: at,
            end,
            open_ended: size32 == 0,
        });
        at = end;
    }
    Ok(out)
}

/// The boxes inside of another one. One without a size would swallow a box added behind it; only the last box of a file
/// may have none.
fn inner_boxes(data: &[u8]) -> Result<Vec<RawBox<'_>>> {
    let boxes = read_boxes(data)?;
    if boxes.iter().any(|b| b.open_ended) {
        return Err(bad("inner box without a size"));
    }
    Ok(boxes)
}

struct Rd<'a> {
    d: &'a [u8],
    at: usize,
}

impl<'a> Rd<'a> {
    fn new(d: &'a [u8]) -> Self {
        Self { d, at: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?;
        let s = self
            .d
            .get(self.at..end)
            .ok_or_else(|| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?;
        self.at = end;
        Ok(s)
    }

    fn u16(&mut self) -> Result<u16> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn uint(&mut self, size: usize) -> Result<u64> {
        match size {
            0 => Ok(0),
            4 => Ok(u64::from(self.u32()?)),
            8 => {
                let s = self.take(8)?;
                Ok(u64::from_be_bytes(s.try_into().map_err(|_| {
                    bad("truncated box").with_kind(crate::ErrorKind::Truncated)
                })?))
            }
            _ => Err(unsupported("iloc field size")),
        }
    }

    fn cstring(&mut self) -> Result<&'a [u8]> {
        let rest = self
            .d
            .get(self.at..)
            .ok_or_else(|| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?;
        let n = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| bad("unterminated string").with_kind(crate::ErrorKind::Truncated))?;
        self.at += n + 1;
        Ok(&rest[..n])
    }
}

struct Loc {
    id: u32,
    method: u16,
    extents: Vec<(u64, u64)>,
}

fn parse_iloc(body: &[u8]) -> Result<Vec<Loc>> {
    let mut r = Rd::new(body);
    let version = r.u32()? >> 24;
    let sizes = r.u16()?;
    let (offset_size, length_size, base_size) = (
        usize::from(sizes >> 12),
        usize::from((sizes >> 8) & 0xF),
        usize::from((sizes >> 4) & 0xF),
    );
    let index_size = if version == 0 { 0 } else { usize::from(sizes & 0xF) };
    let count = if version < 2 { u32::from(r.u16()?) } else { r.u32()? };
    if count as usize > body.len() {
        return Err(bad("iloc item count"));
    }
    let mut out = Vec::new();
    for _ in 0..count {
        let id = if version < 2 { u32::from(r.u16()?) } else { r.u32()? };
        let method = if version == 0 { 0 } else { r.u16()? & 0xF };
        if method == 2 {
            return Err(unsupported("item construction method"));
        }
        if r.u16()? != 0 {
            return Err(unsupported("external data reference"));
        }
        let base = r.uint(base_size)?;
        let n = r.u16()?;
        let mut extents = Vec::new();
        for _ in 0..n {
            r.uint(index_size)?;
            let offset = r
                .uint(offset_size)?
                .checked_add(base)
                .ok_or_else(|| bad("extent offset overflow"))?;
            extents.push((offset, r.uint(length_size)?));
        }
        out.push(Loc { id, method, extents });
    }
    Ok(out)
}

fn write_iloc(locs: &[Loc]) -> Result<Vec<u8>> {
    let wide = locs.len() > 0xFFFF || locs.iter().any(|l| l.id > 0xFFFF);
    let version = if wide { 2u8 } else { 1 };
    let mut out = vec![version, 0, 0, 0];
    out.extend_from_slice(&0x4400u16.to_be_bytes());
    if wide {
        out.extend_from_slice(&(locs.len() as u32).to_be_bytes());
    } else {
        out.extend_from_slice(&(locs.len() as u16).to_be_bytes());
    }
    let fit = |v: u64| u32::try_from(v).map_err(|_| unsupported("offsets above 4 GB"));
    for l in locs {
        if wide {
            out.extend_from_slice(&l.id.to_be_bytes());
        } else {
            out.extend_from_slice(&(l.id as u16).to_be_bytes());
        }
        out.extend_from_slice(&l.method.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(
            &u16::try_from(l.extents.len())
                .map_err(|_| bad("too many extents"))?
                .to_be_bytes(),
        );
        for &(offset, length) in &l.extents {
            out.extend_from_slice(&fit(offset)?.to_be_bytes());
            out.extend_from_slice(&fit(length)?.to_be_bytes());
        }
    }
    Ok(out)
}

struct Infe<'a> {
    raw: &'a [u8],
    id: u32,
    kind: [u8; 4],
    content_type: &'a [u8],
}

fn parse_infe<'a>(raw: &'a [u8], body: &'a [u8]) -> Result<Infe<'a>> {
    let mut r = Rd::new(body);
    let version = r.u32()? >> 24;
    let (id, kind, content_type) = match version {
        0 | 1 => (u32::from(r.u16()?), [0; 4], &[][..]),
        2 | 3 => {
            let id = if version == 2 { u32::from(r.u16()?) } else { r.u32()? };
            r.u16()?;
            let kind: [u8; 4] = r
                .take(4)?
                .try_into()
                .map_err(|_| bad("truncated box").with_kind(crate::ErrorKind::Truncated))?;
            r.cstring()?;
            let content_type = if &kind == b"mime" { r.cstring()? } else { &[][..] };
            (id, kind, content_type)
        }
        _ => return Err(unsupported("infe version")),
    };
    Ok(Infe {
        raw,
        id,
        kind,
        content_type,
    })
}

fn push_box(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) -> Result<()> {
    let size = u32::try_from(body.len() + 8).map_err(|_| unsupported("box above 4 GB"))?;
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    Ok(())
}

fn new_infe(id: u32, kind: [u8; 4], content_type: Option<&[u8]>) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    if id > 0xFFFF {
        body.extend_from_slice(&[3, 0, 0, 0]);
        body.extend_from_slice(&id.to_be_bytes());
    } else {
        body.extend_from_slice(&[2, 0, 0, 0]);
        body.extend_from_slice(&(id as u16).to_be_bytes());
    }
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(&kind);
    body.push(0);
    if let Some(t) = content_type {
        body.extend_from_slice(t);
        body.push(0);
    }
    let mut out = Vec::new();
    push_box(&mut out, *b"infe", &body)?;
    Ok(out)
}

fn rebuild_iprp(body: &[u8], primary: u32, icc: Option<&[u8]>, cicp: Option<&Cicp>) -> Result<Vec<u8>> {
    let kids = inner_boxes(body)?;
    let ipco = kids
        .iter()
        .find(|k| &k.kind == b"ipco")
        .ok_or_else(|| bad("missing ipco"))?;
    let ipma = kids
        .iter()
        .find(|k| &k.kind == b"ipma")
        .ok_or_else(|| bad("missing ipma"))?;
    let props = inner_boxes(ipco.body)?;
    let replaces = |index: u16| {
        usize::from(index)
            .checked_sub(1)
            .and_then(|i| props.get(i))
            .is_some_and(|p| {
                &p.kind == b"colr"
                    && match p.body.get(..4) {
                        Some(b"prof" | b"rICC") => icc.is_some(),
                        Some(b"nclx") => cicp.is_some(),
                        _ => false,
                    }
            })
    };
    let mut new_colrs: Vec<Vec<u8>> = Vec::new();
    if let Some(icc) = icc {
        let mut colr = b"prof".to_vec();
        colr.extend_from_slice(icc);
        new_colrs.push(colr);
    }
    if let Some(c) = cicp {
        let mut colr = b"nclx".to_vec();
        colr.extend_from_slice(&c.primaries.to_be_bytes());
        colr.extend_from_slice(&c.transfer.to_be_bytes());
        colr.extend_from_slice(&c.matrix.to_be_bytes());
        colr.push(if c.full_range { 0x80 } else { 0 });
        new_colrs.push(colr);
    }
    let first_new = u16::try_from(props.len() + 1)
        .ok()
        .filter(|&i| usize::from(i) + new_colrs.len() <= 0x8000)
        .ok_or_else(|| unsupported("more than 32767 properties"))?;
    let last_new = first_new + new_colrs.len() as u16 - 1;

    let mut r = Rd::new(ipma.body);
    let head = r.u32()?;
    let (mut version, flags) = ((head >> 24) as u8, head & 0x00FF_FFFF);
    let count = r.u32()?;
    if count as usize > ipma.body.len() {
        return Err(bad("ipma entry count"));
    }
    let mut entries: Vec<(u32, Vec<(bool, u16)>)> = Vec::new();
    for _ in 0..count {
        let id = if version < 1 { u32::from(r.u16()?) } else { r.u32()? };
        let n = r.take(1)?[0];
        let mut list = Vec::new();
        for _ in 0..n {
            if flags & 1 != 0 {
                let x = r.u16()?;
                list.push((x & 0x8000 != 0, x & 0x7FFF));
            } else {
                let x = r.take(1)?[0];
                list.push((x & 0x80 != 0, u16::from(x & 0x7F)));
            }
        }
        entries.push((id, list));
    }
    let at = if let Some(i) = entries.iter().position(|e| e.0 == primary) {
        i
    } else {
        entries.push((primary, Vec::new()));
        entries.len() - 1
    };
    entries[at].1.retain(|&(_, index)| !replaces(index));
    entries[at].1.extend((first_new..=last_new).map(|index| (false, index)));
    if primary > 0xFFFF {
        version = version.max(1);
    }
    let wide = flags & 1 != 0 || last_new > 0x7F;

    let mut new_ipma = Vec::new();
    new_ipma.extend_from_slice(&(u32::from(version) << 24 | (flags & !1) | u32::from(wide)).to_be_bytes());
    new_ipma.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    for (id, list) in &entries {
        if version < 1 {
            new_ipma.extend_from_slice(&u16::try_from(*id).map_err(|_| bad("item id"))?.to_be_bytes());
        } else {
            new_ipma.extend_from_slice(&id.to_be_bytes());
        }
        new_ipma.push(u8::try_from(list.len()).map_err(|_| unsupported("more than 255 associations"))?);
        for &(essential, index) in list {
            if wide {
                new_ipma.extend_from_slice(&(index | if essential { 0x8000 } else { 0 }).to_be_bytes());
            } else {
                new_ipma.push(index as u8 | if essential { 0x80 } else { 0 });
            }
        }
    }

    let mut new_ipco = ipco.body.to_vec();
    for colr in &new_colrs {
        push_box(&mut new_ipco, *b"colr", colr)?;
    }

    let mut out = Vec::new();
    for k in &kids {
        match &k.kind {
            b"ipco" => push_box(&mut out, *b"ipco", &new_ipco)?,
            b"ipma" if core::ptr::eq(k.body, ipma.body) => push_box(&mut out, *b"ipma", &new_ipma)?,
            _ => out.extend_from_slice(&body[k.start..k.end]),
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Exif,
    Xmp,
}

struct Rebuilt {
    meta_box: Vec<u8>,
}

struct Plan<'a> {
    iprp: Option<&'a [u8]>,
    meta_start: usize,
    meta_end: usize,
    moov: Vec<Range<usize>>,
    prefix: &'a [u8],
    children: Vec<RawBox<'a>>,
    children_body: &'a [u8],
    infes: Vec<Infe<'a>>,
    iinf_version: u8,
    locs: Vec<Loc>,
    iref_version: Option<u8>,
    iref_children: Vec<&'a [u8]>,
    primary: u32,
}

fn plan(bytes: &[u8]) -> Result<Plan<'_>> {
    let top = read_boxes(bytes)?;
    if top.iter().any(|b| &b.kind == b"mini") {
        return Err(unsupported("mini files"));
    }
    let meta = top.iter().find(|b| &b.kind == b"meta").ok_or_else(|| {
        if top.iter().any(|b| &b.kind == b"moov") {
            unsupported("sequences without a still picture")
        } else {
            bad("missing meta box")
        }
    })?;
    let (prefix, children_body) = meta.body.split_at_checked(4).ok_or_else(|| bad("short meta box"))?;
    let children = inner_boxes(children_body)?;
    let mut p = Plan {
        iprp: None,
        meta_start: meta.start,
        meta_end: meta.end,
        moov: top
            .iter()
            .filter(|b| &b.kind == b"moov")
            .map(|b| b.start..b.end)
            .collect(),
        prefix,
        children_body,
        infes: Vec::new(),
        iinf_version: 0,
        locs: Vec::new(),
        iref_version: None,
        iref_children: Vec::new(),
        primary: 0,
        children: Vec::new(),
    };
    let (mut saw_iinf, mut saw_iloc, mut saw_pitm) = (false, false, false);
    for c in &children {
        match &c.kind {
            b"pitm" => {
                let mut r = Rd::new(c.body);
                let v = r.u32()? >> 24;
                p.primary = if v == 0 { u32::from(r.u16()?) } else { r.u32()? };
                saw_pitm = true;
            }
            b"iinf" => {
                let mut r = Rd::new(c.body);
                p.iinf_version = (r.u32()? >> 24) as u8;
                if p.iinf_version == 0 {
                    r.u16()?;
                } else {
                    r.u32()?;
                }
                let rest = c.body.get(r.at..).ok_or_else(|| bad("short iinf"))?;
                for e in inner_boxes(rest)? {
                    if &e.kind == b"infe" {
                        p.infes.push(parse_infe(&rest[e.start..e.end], e.body)?);
                    }
                }
                saw_iinf = true;
            }
            b"iprp" => p.iprp = Some(c.body),
            b"iloc" => {
                p.locs = parse_iloc(c.body)?;
                saw_iloc = true;
            }
            b"iref" => {
                let version = c.body.first().copied().ok_or_else(|| bad("short iref"))?;
                p.iref_version = Some(version);
                let rest = c.body.get(4..).ok_or_else(|| bad("short iref"))?;
                for e in inner_boxes(rest)? {
                    p.iref_children.push(&rest[e.start..e.end]);
                }
            }
            _ => {}
        }
    }
    if !(saw_iinf && saw_iloc && saw_pitm) {
        return Err(bad("meta box without pitm, iinf or iloc"));
    }
    p.children = children;
    Ok(p)
}

fn build_meta(
    p: &Plan<'_>,
    new_infes: &[Vec<u8>],
    locs: &[Loc],
    new_refs: &[u32],
    iprp: Option<&[u8]>,
) -> Result<Rebuilt> {
    let wide_ids = new_refs.iter().chain([&p.primary]).any(|&id| id > 0xFFFF);
    let iref_version = match p.iref_version {
        Some(0) if wide_ids => return Err(unsupported("item ids above 65535 in a version 0 iref")),
        Some(v) => v,
        None => u8::from(wide_ids),
    };
    let make_iref = || -> Result<Vec<u8>> {
        let mut body = vec![iref_version, 0, 0, 0];
        for c in &p.iref_children {
            body.extend_from_slice(c);
        }
        for &from in new_refs {
            let mut e = Vec::new();
            if iref_version == 0 {
                e.extend_from_slice(&(from as u16).to_be_bytes());
                e.extend_from_slice(&1u16.to_be_bytes());
                e.extend_from_slice(&(p.primary as u16).to_be_bytes());
            } else {
                e.extend_from_slice(&from.to_be_bytes());
                e.extend_from_slice(&1u16.to_be_bytes());
                e.extend_from_slice(&p.primary.to_be_bytes());
            }
            push_box(&mut body, *b"cdsc", &e)?;
        }
        let mut out = Vec::new();
        push_box(&mut out, *b"iref", &body)?;
        Ok(out)
    };

    let entries = p.infes.len() + new_infes.len();
    let iinf_version = if entries > 0xFFFF { 1 } else { p.iinf_version };
    let mut iinf = vec![iinf_version, 0, 0, 0];
    if iinf_version == 0 {
        iinf.extend_from_slice(&(entries as u16).to_be_bytes());
    } else {
        iinf.extend_from_slice(&(entries as u32).to_be_bytes());
    }
    for i in &p.infes {
        iinf.extend_from_slice(i.raw);
    }
    for i in new_infes {
        iinf.extend_from_slice(i);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(b"meta");
    out.extend_from_slice(p.prefix);
    for c in &p.children {
        match &c.kind {
            b"iinf" => push_box(&mut out, *b"iinf", &iinf)?,
            b"iloc" => push_box(&mut out, *b"iloc", &write_iloc(locs)?)?,
            b"iref" => out.extend_from_slice(&make_iref()?),
            b"iprp" if iprp.is_some() => push_box(&mut out, *b"iprp", iprp.unwrap_or_default())?,
            _ => out.extend_from_slice(&p.children_body[c.start..c.end]),
        }
    }
    if p.iref_version.is_none() && !new_refs.is_empty() {
        out.extend_from_slice(&make_iref()?);
    }
    let size = u32::try_from(out.len()).map_err(|_| unsupported("meta box above 4 GB"))?;
    out[..4].copy_from_slice(&size.to_be_bytes());
    Ok(Rebuilt { meta_box: out })
}

/// The file with a size in the header of a last box that ran to the end of the file, so that a box can follow it.
fn with_closed_last_box(bytes: &[u8]) -> Result<Cow<'_, [u8]>> {
    let top = read_boxes(bytes)?;
    let Some(last) = top.last().filter(|b| b.open_ended) else {
        return Ok(Cow::Borrowed(bytes));
    };
    let size = u32::try_from(last.end - last.start).map_err(|_| unsupported("an open last box above 4 GB"))?;
    let mut out = bytes.to_vec();
    out[last.start..last.start + 4].copy_from_slice(&size.to_be_bytes());
    Ok(Cow::Owned(out))
}

/// The file without the items that are about to be replaced, so that nothing of them stays behind in the file.
fn without_replaced<'a>(bytes: &'a [u8], meta: &Metadata) -> Cow<'a, [u8]> {
    let mut kinds = MetadataKinds::NONE;
    if meta.exif.is_some() {
        kinds |= MetadataKinds::EXIF;
    }
    if meta.xmp.is_some() {
        kinds |= MetadataKinds::XMP;
    }
    match crate::meta::strip_isobmff_before_replacing(bytes, kinds) {
        Ok(Some(out)) => Cow::Owned(out),
        _ => Cow::Borrowed(bytes),
    }
}

pub(crate) fn embed(bytes: &[u8], meta: &Metadata) -> Result<Vec<u8>> {
    let mut jobs: Vec<(Job, Vec<u8>)> = Vec::new();
    if let Some(exif) = &meta.exif {
        let mut payload = vec![0; 4];
        payload.extend_from_slice(exif);
        jobs.push((Job::Exif, payload));
    }
    if let Some(xmp) = &meta.xmp {
        jobs.push((Job::Xmp, xmp.clone()));
    }
    let colour = meta.icc.is_some() || meta.cicp.is_some();
    if jobs.is_empty() && !colour {
        return Ok(bytes.to_vec());
    }

    let closed = with_closed_last_box(bytes)?;
    let stripped = without_replaced(&closed, meta);
    let bytes = &stripped[..];
    let mut p = plan(bytes)?;
    let new_iprp = match (colour, p.iprp) {
        (true, Some(body)) => Some(rebuild_iprp(body, p.primary, meta.icc.as_deref(), meta.cicp.as_ref())?),
        (true, None) => return Err(bad("meta box without iprp")),
        _ => None,
    };
    let mut next_id = p
        .infes
        .iter()
        .map(|i| i.id)
        .chain(p.locs.iter().map(|l| l.id))
        .max()
        .unwrap_or(0);
    let mut new_infes = Vec::new();
    let mut new_refs = Vec::new();
    let mut pending: Vec<(u32, usize)> = Vec::new();
    for (n, (job, _)) in jobs.iter().enumerate() {
        let existing: Vec<u32> = p
            .infes
            .iter()
            .filter(|i| match job {
                Job::Exif => &i.kind == b"Exif",
                Job::Xmp => &i.kind == b"mime" && i.content_type == XMP_TYPE,
            })
            .map(|i| i.id)
            .collect();
        if existing.is_empty() {
            next_id = next_id.checked_add(1).ok_or_else(|| bad("item ids exhausted"))?;
            new_infes.push(match job {
                Job::Exif => new_infe(next_id, *b"Exif", None)?,
                Job::Xmp => new_infe(next_id, *b"mime", Some(XMP_TYPE))?,
            });
            new_refs.push(next_id);
            pending.push((next_id, n));
        } else {
            pending.extend(existing.into_iter().map(|id| (id, n)));
        }
    }
    p.locs.retain(|l| !pending.iter().any(|&(id, _)| id == l.id));

    let placeholder = |p: &Plan<'_>, offset_of: &dyn Fn(usize) -> u64| -> Vec<Loc> {
        let mut locs: Vec<Loc> = p
            .locs
            .iter()
            .map(|l| Loc {
                id: l.id,
                method: l.method,
                extents: l.extents.clone(),
            })
            .collect();
        for &(id, n) in &pending {
            locs.push(Loc {
                id,
                method: 0,
                extents: vec![(offset_of(n), jobs[n].1.len() as u64)],
            });
        }
        locs
    };

    let measured = build_meta(&p, &new_infes, &placeholder(&p, &|_| 0), &new_refs, new_iprp.as_deref())?;
    let delta = measured.meta_box.len() as i64 - (p.meta_end - p.meta_start) as i64;
    let shift = |offset: u64| -> Result<u64> {
        if offset >= p.meta_end as u64 {
            u64::try_from(offset as i64 + delta).map_err(|_| bad("offset underflow"))
        } else if offset >= p.meta_start as u64 && delta != 0 {
            Err(unsupported("item data inside of the meta box"))
        } else {
            Ok(offset)
        }
    };
    for l in &mut p.locs {
        if l.method == 0 {
            for e in &mut l.extents {
                e.0 = shift(e.0)?;
            }
        }
    }
    let data_start = u64::try_from(bytes.len() as i64 + delta).map_err(|_| bad("offset underflow"))? + 8;
    let mut offsets = Vec::with_capacity(jobs.len());
    let mut at = data_start;
    for (_, payload) in &jobs {
        offsets.push(at);
        at += payload.len() as u64;
    }
    let rebuilt = build_meta(
        &p,
        &new_infes,
        &placeholder(&p, &|n| offsets[n]),
        &new_refs,
        new_iprp.as_deref(),
    )?;

    let new_place = |kind: Kind| {
        let n = jobs.iter().position(|(job, _)| match job {
            Job::Exif => kind == Kind::Exif,
            Job::Xmp => kind == Kind::Xmp,
        })?;
        Some((offsets[n], jobs[n].1.len() as u64))
    };
    let mut out = Vec::with_capacity(bytes.len() + (at - data_start) as usize + 64);
    out.extend_from_slice(&bytes[..p.meta_start]);
    out.extend_from_slice(&rebuilt.meta_box);
    out.extend_from_slice(&bytes[p.meta_end..]);
    for moov in &p.moov {
        let patched = crate::meta::shifted_moov(bytes, moov.start, moov.end, &shift, &new_place)?;
        let start = if moov.start < p.meta_start {
            moov.start
        } else {
            usize::try_from(moov.start as i64 + delta).map_err(|_| bad("offset underflow"))?
        };
        out[start..start + patched.len()].copy_from_slice(&patched);
    }
    let payload: Vec<u8> = jobs.iter().flat_map(|(_, d)| d.iter().copied()).collect();
    if !payload.is_empty() {
        push_box(&mut out, *b"mdat", &payload)?;
    }
    Ok(out)
}
