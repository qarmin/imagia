//! Listing, stripping and editing the EXIF, XMP and IPTC image resources of PSD and PSB files; every other byte is copied as it is.

use alloc::borrow::Cow;
use core::ops::Range;

use super::{CODEC, Kind, MetadataKinds, Segment};
use crate::{Error, Result, prelude::*};

const IPTC_RESOURCE_ID: u16 = 0x0404;
const ICC_RESOURCE_ID: u16 = 0x040F;
const EXIF_RESOURCE_ID: u16 = 0x0422;
const XMP_RESOURCE_ID: u16 = 0x0424;
const EXIF_PREFIX: &[u8] = b"Exif\0\0";
const SIGNATURE_LEN: usize = 26;
const RESOURCE_SIGNATURE: &[u8; 4] = b"8BIM";
const RESOURCE_HEADER_LEN: usize = 4 + 2;
const LEN_FIELD: usize = 4;

struct Located {
    section_len_at: usize,
    section: Range<usize>,
    resources: Vec<Resource>,
}

struct Resource {
    id: u16,
    whole: Range<usize>,
    data: Range<usize>,
}

fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    let b = bytes.get(at..at.checked_add(LEN_FIELD)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn malformed() -> Error {
    Error::corrupt(CODEC, "malformed PSD image resources")
}

fn locate(bytes: &[u8]) -> Result<Located> {
    let mode_len = be32(bytes, SIGNATURE_LEN).ok_or_else(malformed)?;
    let section_len_at = (SIGNATURE_LEN + LEN_FIELD)
        .checked_add(mode_len)
        .ok_or_else(malformed)?;
    let len = be32(bytes, section_len_at).ok_or_else(malformed)?;
    let start = section_len_at + LEN_FIELD;
    let end = start
        .checked_add(len)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(malformed)?;
    let mut located = Located {
        section_len_at,
        section: start..end,
        resources: Vec::new(),
    };
    let mut at = start;
    while at < end {
        if !super::RESOURCE_SIGNATURES.iter().any(|s| bytes[at..].starts_with(*s)) {
            return Err(malformed());
        }
        let id = bytes
            .get(at + 4..at + RESOURCE_HEADER_LEN)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .ok_or_else(malformed)?;
        let name_len = usize::from(*bytes.get(at + RESOURCE_HEADER_LEN).ok_or_else(malformed)?);
        let size_at = at + RESOURCE_HEADER_LEN + (1 + name_len).next_multiple_of(2);
        let size = be32(bytes, size_at).ok_or_else(malformed)?;
        let data_start = size_at + LEN_FIELD;
        let next = data_start
            .checked_add(size)
            .filter(|&n| n <= end)
            .map(|n| (n + size % 2).min(end))
            .ok_or_else(malformed)?;
        located.resources.push(Resource {
            id,
            whole: at..next,
            data: data_start..data_start + size,
        });
        at = next;
    }
    Ok(located)
}

fn resource(id: u16, data: &[u8]) -> Vec<u8> {
    let mut r = RESOURCE_SIGNATURE.to_vec();
    r.extend_from_slice(&id.to_be_bytes());
    r.extend_from_slice(&[0, 0]);
    r.extend_from_slice(&(data.len() as u32).to_be_bytes());
    r.extend_from_slice(data);
    if data.len() % 2 == 1 {
        r.push(0);
    }
    r
}

pub(super) struct Block<T> {
    pub id: u16,
    pub skip_prefix: &'static [u8],
    pub parse: fn(&[u8]) -> Result<T>,
    pub empty: fn() -> T,
    pub is_empty: fn(&T) -> bool,
    pub serialize: fn(&T) -> Vec<u8>,
}

pub(super) const EXIF_ID: u16 = EXIF_RESOURCE_ID;
pub(super) const XMP_ID: u16 = XMP_RESOURCE_ID;
pub(super) const IPTC_ID: u16 = IPTC_RESOURCE_ID;
pub(super) const NO_PREFIX: &[u8] = &[];
pub(super) const EXIF_HEADER: &[u8] = EXIF_PREFIX;

pub(super) fn edit_block<'a, T: Clone + PartialEq>(
    bytes: &'a [u8],
    block: &Block<T>,
    change: impl FnOnce(&mut T) -> Result<()>,
) -> Result<Cow<'a, [u8]>> {
    let located = locate(bytes)?;
    let found = located.resources.iter().find(|r| r.id == block.id);
    let old = found.map(|r| {
        let data = &bytes[r.data.clone()];
        data.strip_prefix(block.skip_prefix).unwrap_or(data)
    });
    let mut value = old.map_or_else(|| Ok((block.empty)()), block.parse)?;
    let before = value.clone();
    change(&mut value)?;
    if value == before {
        return Ok(Cow::Borrowed(bytes));
    }
    let replacement = if (block.is_empty)(&value) {
        Vec::new()
    } else {
        resource(block.id, &(block.serialize)(&value))
    };
    let (cut, insert_at) = match found {
        Some(r) => (r.whole.clone(), r.whole.start),
        None => (located.section.end..located.section.end, located.section.end),
    };
    let new_len = located.section.len() - cut.len() + replacement.len();
    let mut out = Vec::with_capacity(bytes.len() + replacement.len());
    out.extend_from_slice(&bytes[..located.section_len_at]);
    out.extend_from_slice(&(new_len as u32).to_be_bytes());
    out.extend_from_slice(&bytes[located.section.start..insert_at]);
    out.extend_from_slice(&replacement);
    out.extend_from_slice(&bytes[cut.end..]);
    Ok(Cow::Owned(out))
}

fn kind_of(id: u16) -> Option<(Kind, &'static str)> {
    match id {
        EXIF_RESOURCE_ID => Some((Kind::Exif, "8BIM-1034")),
        XMP_RESOURCE_ID => Some((Kind::Xmp, "8BIM-1060")),
        IPTC_RESOURCE_ID => Some((Kind::Iptc, "8BIM-1028")),
        ICC_RESOURCE_ID => Some((Kind::Icc, "8BIM-1039")),
        _ => None,
    }
}

pub(super) fn scan(bytes: &[u8], segments: &mut Vec<Segment>) -> Result<()> {
    for resource in locate(bytes)?.resources {
        let Some((kind, label)) = kind_of(resource.id) else {
            continue;
        };
        let mut payload = resource.data;
        if kind == Kind::Exif && bytes[payload.clone()].starts_with(EXIF_PREFIX) {
            payload.start += EXIF_PREFIX.len();
        }
        segments.push(Segment {
            kind,
            label,
            range: resource.whole,
            payload,
        });
    }
    Ok(())
}

pub(super) fn strip(bytes: &[u8], kinds: MetadataKinds) -> Result<Option<Vec<u8>>> {
    let located = locate(bytes)?;
    let removed: Vec<&Range<usize>> = located
        .resources
        .iter()
        .filter(|r| kind_of(r.id).is_some_and(|(kind, _)| kinds.contains(kind.flag())))
        .map(|r| &r.whole)
        .collect();
    if removed.is_empty() {
        return Ok(None);
    }
    let removed_len: usize = removed.iter().map(|r| r.len()).sum();
    let mut out = Vec::with_capacity(bytes.len() - removed_len);
    out.extend_from_slice(&bytes[..located.section_len_at]);
    out.extend_from_slice(&((located.section.len() - removed_len) as u32).to_be_bytes());
    let mut at = located.section.start;
    for range in removed {
        out.extend_from_slice(&bytes[at..range.start]);
        at = range.end;
    }
    out.extend_from_slice(&bytes[at..]);
    Ok(Some(out))
}
