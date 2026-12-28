//! HEIF and AVIF item location box: every extent stored in the file (construction method 0, no external data reference) lies inside it, the primary item (`pitm`) has a location and the located items are described by `iinf` and the item references name described items.

use super::broken;
use crate::{Result, prelude::*};

const FULL_BOX_HEADER: usize = 4;
const BOX_HEADER: usize = 8;

fn child(bytes: &[u8], wanted: [u8; 4], skip: usize) -> Option<&[u8]> {
    let mut at = 0usize;
    while let Some(head) = bytes.get(at..at + BOX_HEADER) {
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let len = if size == 0 { bytes.len() - at } else { size };
        if len < BOX_HEADER {
            return None;
        }
        let end = at.checked_add(len)?.min(bytes.len());
        if head[4..8] == wanted {
            return bytes.get(at + BOX_HEADER + skip..end);
        }
        at = end;
    }
    None
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn uint(&mut self, size: usize) -> Option<u64> {
        let part = self.bytes.get(self.at..self.at + size)?;
        self.at += size;
        Some(part.iter().fold(0, |sum, &b| (sum << 8) | u64::from(b)))
    }
}

pub(super) fn check(codec: &'static str, file: &[u8]) -> Result<()> {
    let bad = |m: &str| broken(codec, m);
    let Some(meta) = child(file, *b"meta", FULL_BOX_HEADER) else {
        return Ok(());
    };
    let Some(iloc) = child(meta, *b"iloc", 0) else {
        return Ok(());
    };
    let truncated = || bad("item location box is truncated").with_kind(crate::ErrorKind::Truncated);
    let version = *iloc.first().ok_or_else(truncated)?;
    if version > 2 {
        return Ok(());
    }
    let mut r = Reader {
        bytes: iloc,
        at: FULL_BOX_HEADER,
    };
    let sizes = r.uint(2).ok_or_else(truncated)?;
    let offset_size = usize::from(((sizes >> 12) & 0xF) as u8);
    let length_size = usize::from(((sizes >> 8) & 0xF) as u8);
    let base_size = usize::from(((sizes >> 4) & 0xF) as u8);
    let index_size = if version == 0 {
        0
    } else {
        usize::from((sizes & 0xF) as u8)
    };
    let count = r.uint(if version < 2 { 2 } else { 4 }).ok_or_else(truncated)?;
    let file_len = file.len() as u64;
    let mut ids = Vec::new();
    for _ in 0..count {
        ids.push(r.uint(if version < 2 { 2 } else { 4 }).ok_or_else(truncated)?);
        let method = if version == 0 {
            0
        } else {
            r.uint(2).ok_or_else(truncated)? & 0xF
        };
        let reference = r.uint(2).ok_or_else(truncated)?;
        let base = r.uint(base_size).ok_or_else(truncated)?;
        let extents = r.uint(2).ok_or_else(truncated)?;
        for _ in 0..extents {
            if index_size > 0 {
                r.uint(index_size).ok_or_else(truncated)?;
            }
            let offset = r.uint(offset_size).ok_or_else(truncated)?;
            let length = r.uint(length_size).ok_or_else(truncated)?;
            if method != 0 || reference != 0 {
                continue;
            }
            let end = base.saturating_add(offset).saturating_add(length);
            if end > file_len {
                return Err(bad("item extent lies outside the file").with_kind(crate::ErrorKind::Truncated));
            }
        }
    }
    if let Some(primary) = primary_item(meta)
        && !ids.contains(&primary)
    {
        return Err(bad("primary item has no location"));
    }
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    if sorted.windows(2).any(|w| w[0] == w[1]) {
        return Err(bad("item id is located twice"));
    }
    if let Some(infos) = item_infos(meta) {
        let mut listed = infos.clone();
        listed.sort_unstable();
        if listed.windows(2).any(|w| w[0] == w[1]) {
            return Err(bad("item id is described twice"));
        }
        if ids.iter().any(|id| !infos.contains(id)) {
            return Err(bad("located item is not described by iinf"));
        }
        if let Some(refs) = item_references(meta)
            && refs.iter().any(|id| !infos.contains(id))
        {
            return Err(bad("item reference names an item missing from iinf"));
        }
    }
    Ok(())
}

fn item_infos(meta: &[u8]) -> Option<Vec<u64>> {
    let iinf = child(meta, *b"iinf", 0)?;
    let version = *iinf.first()?;
    let skip = FULL_BOX_HEADER + if version == 0 { 2 } else { 4 };
    let mut at = skip;
    let mut ids = Vec::new();
    while let Some(head) = iinf.get(at..at + BOX_HEADER) {
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if size < BOX_HEADER + FULL_BOX_HEADER || head[4..8] != *b"infe" {
            return None;
        }
        let body = crate::slices::part(iinf, at + BOX_HEADER, size - BOX_HEADER)?;
        let mut r = Reader {
            bytes: body,
            at: FULL_BOX_HEADER,
        };
        ids.push(r.uint(if *body.first()? >= 3 { 4 } else { 2 })?);
        at += size;
    }
    Some(ids)
}

fn primary_item(meta: &[u8]) -> Option<u64> {
    let pitm = child(meta, *b"pitm", 0)?;
    let mut r = Reader {
        bytes: pitm,
        at: FULL_BOX_HEADER,
    };
    r.uint(if *pitm.first()? == 0 { 2 } else { 4 })
}

fn item_references(meta: &[u8]) -> Option<Vec<u64>> {
    let iref = child(meta, *b"iref", 0)?;
    let id_size = if *iref.first()? == 0 { 2 } else { 4 };
    let mut at = FULL_BOX_HEADER;
    let mut ids = Vec::new();
    while let Some(head) = iref.get(at..at + BOX_HEADER) {
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if size < BOX_HEADER {
            return None;
        }
        let mut r = Reader {
            bytes: iref.get(at..at.checked_add(size)?)?,
            at: BOX_HEADER,
        };
        ids.push(r.uint(id_size)?);
        let count = r.uint(2)?;
        for _ in 0..count {
            ids.push(r.uint(id_size)?);
        }
        at += size;
    }
    Some(ids)
}
