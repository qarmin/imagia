//! JPEG 2000 (JP2) boxes: EXIF, XMP and IPTC travel in top-level `uuid` boxes (the convention of `ExifTool` and
//! OpenJPEG-based tools); the ICC profile lives in the `colr` box the file cannot do without, so it is not listed.

use super::{
    Kind, Segment,
    util::{be32, corrupt},
};
use crate::{Result, prelude::*};

const CODEC: &str = "jpeg 2000 metadata";
const UUID_LEN: usize = 16;
const BOX_HEADER: usize = 8;
const BOX_HEADER_LARGE: usize = 16;
const LARGE_SIZE: usize = 1;
const SIGNATURE_BOX: &[u8; 12] = b"\0\0\0\x0cjP  \r\n\x87\n";

pub(crate) mod uuids {
    pub const EXIF: [u8; 16] = *b"JpgTiffExif->JP2";
    pub const XMP: [u8; 16] = [
        0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
    ];
    pub const IPTC: [u8; 16] = [
        0x33, 0xC7, 0xA4, 0xD2, 0xB8, 0x1D, 0x47, 0x23, 0xA0, 0xBA, 0xF1, 0xA3, 0xE0, 0x97, 0xAD, 0x38,
    ];
}

struct Boxes<'a> {
    bytes: &'a [u8],
    at: usize,
}

struct Item {
    tag: [u8; 4],
    start: usize,
    data: core::ops::Range<usize>,
}

impl Iterator for Boxes<'_> {
    type Item = Result<Item>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.at >= self.bytes.len() {
            return None;
        }
        let item = self.read();
        self.at = item.as_ref().map_or(self.bytes.len(), |i| i.data.end);
        Some(item)
    }
}

impl Boxes<'_> {
    fn read(&self) -> Result<Item> {
        let at = self.at;
        let truncated = || corrupt(CODEC, "truncated box").with_kind(crate::ErrorKind::Truncated);
        let size = be32(self.bytes, at).ok_or_else(truncated)?;
        let tag: [u8; 4] = self
            .bytes
            .get(at + 4..at + BOX_HEADER)
            .and_then(|t| t.try_into().ok())
            .ok_or_else(truncated)?;
        let (header, total) = match size {
            0 => (BOX_HEADER, self.bytes.len() - at),
            LARGE_SIZE => {
                let wide = self
                    .bytes
                    .get(at + BOX_HEADER..at + BOX_HEADER_LARGE)
                    .and_then(|w| w.try_into().ok())
                    .map(u64::from_be_bytes)
                    .and_then(|w| usize::try_from(w).ok())
                    .ok_or_else(truncated)?;
                (BOX_HEADER_LARGE, wide)
            }
            n => (BOX_HEADER, n),
        };
        let end = at
            .checked_add(total)
            .filter(|&e| total >= header && e <= self.bytes.len());
        let end = end.ok_or_else(|| corrupt(CODEC, "box size out of range"))?;
        Ok(Item {
            tag,
            start: at,
            data: at + header..end,
        })
    }
}

fn boxes(bytes: &[u8]) -> Boxes<'_> {
    Boxes { bytes, at: 0 }
}

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    if !bytes.starts_with(SIGNATURE_BOX) {
        return Ok(());
    }
    for item in boxes(bytes) {
        let item = item?;
        if &item.tag != b"uuid" {
            continue;
        }
        let Some(body) = bytes.get(item.data.clone()) else {
            continue;
        };
        let Some((uuid, _)) = body.split_first_chunk::<UUID_LEN>() else {
            continue;
        };
        let kind = match *uuid {
            uuids::EXIF => Kind::Exif,
            uuids::XMP => Kind::Xmp,
            uuids::IPTC => Kind::Iptc,
            _ => continue,
        };
        out.push(Segment {
            kind,
            label: "uuid",
            range: item.start..item.data.end,
            payload: item.data.start + UUID_LEN..item.data.end,
        });
    }
    Ok(())
}

/// The end of the file, or before the codestream box when that one runs to the end of the file; `None` for a bare
/// codestream, which has no boxes, and when another box has no end.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    if !bytes.starts_with(SIGNATURE_BOX) {
        return None;
    }
    let open = boxes(bytes)
        .map_while(Result::ok)
        .find(|i| i.data.end == bytes.len() && be32(bytes, i.start) == Some(0));
    match open {
        Some(i) => (&i.tag == b"jp2c").then_some(i.start),
        None => Some(bytes.len()),
    }
}

fn frame(uuid: &[u8; UUID_LEN], payload: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(payload.len() + UUID_LEN + BOX_HEADER).ok()?;
    let mut out = size.to_be_bytes().to_vec();
    out.extend_from_slice(b"uuid");
    out.extend_from_slice(uuid);
    out.extend_from_slice(payload);
    Some(out)
}

pub(super) fn frame_exif(tiff: &[u8]) -> Option<Vec<u8>> {
    frame(&uuids::EXIF, tiff)
}

pub(super) fn frame_xmp(xml: &[u8]) -> Option<Vec<u8>> {
    frame(&uuids::XMP, xml)
}

pub(super) fn frame_iptc(datasets: &[u8]) -> Option<Vec<u8>> {
    frame(&uuids::IPTC, datasets)
}

const COLR_METHOD_ICC: u8 = 2;

/// `bytes` with the first `colr` box of the `jp2h` header box replaced by one that holds `profile`.
pub(crate) fn set_icc(bytes: &[u8], profile: &[u8]) -> Result<Vec<u8>> {
    let header = boxes(bytes)
        .find(|i| i.as_ref().is_ok_and(|i| &i.tag == b"jp2h"))
        .ok_or_else(|| corrupt(CODEC, "no jp2h box"))??;
    let body = &bytes[header.data.clone()];
    let colr = boxes(body)
        .find(|i| i.as_ref().is_ok_and(|i| &i.tag == b"colr"))
        .ok_or_else(|| corrupt(CODEC, "no colr box"))??;
    let mut new_colr = Vec::with_capacity(profile.len() + BOX_HEADER + 3);
    let size = u32::try_from(profile.len() + BOX_HEADER + 3).map_err(|_| corrupt(CODEC, "ICC profile too large"))?;
    new_colr.extend_from_slice(&size.to_be_bytes());
    new_colr.extend_from_slice(b"colr");
    new_colr.extend_from_slice(&[COLR_METHOD_ICC, 0, 0]);
    new_colr.extend_from_slice(profile);
    let mut new_body = body[..colr.start].to_vec();
    new_body.extend_from_slice(&new_colr);
    new_body.extend_from_slice(&body[colr.data.end..]);
    let size = u32::try_from(new_body.len() + BOX_HEADER)
        .map_err(|_| corrupt(CODEC, "header box too large").with_kind(crate::ErrorKind::BadHeader))?;
    let mut out = bytes[..header.start].to_vec();
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(b"jp2h");
    out.extend_from_slice(&new_body);
    out.extend_from_slice(&bytes[header.data.end..]);
    Ok(out)
}
