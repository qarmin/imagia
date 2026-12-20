use super::{
    Kind, Segment,
    util::{be16, corrupt},
};
use crate::{Result, prelude::*};

const CODEC: &str = "jpeg metadata";
const EXIF: &[u8] = b"Exif\0\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_EXTENSION: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
const ICC: &[u8] = b"ICC_PROFILE\0";
const PHOTOSHOP: &[u8] = b"Photoshop 3.0\0";

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    let mut at = 2;
    loop {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if bytes.get(at) != Some(&0xFF) {
            return Err(corrupt(CODEC, "marker expected"));
        }
        let marker = *bytes
            .get(at + 1)
            .ok_or_else(|| corrupt(CODEC, "truncated marker").with_kind(crate::ErrorKind::Truncated))?;
        match marker {
            0xDA | 0xD9 => return Ok(()),
            0x01 | 0xD0..=0xD8 => {
                at += 2;
                continue;
            }
            _ => {}
        }
        let len = be16(bytes, at + 2)
            .ok_or_else(|| corrupt(CODEC, "truncated segment").with_kind(crate::ErrorKind::Truncated))?;
        if len < 2 || at + 2 + len > bytes.len() {
            return Err(corrupt(CODEC, "segment length out of range"));
        }
        let body = at + 4..at + 2 + len;
        let data = &bytes[body.clone()];
        let classified = match marker {
            0xFE => Some((Kind::Comment, "COM", 0)),
            0xE1 => Some(classify_app1(data)),
            0xE2 if data.starts_with(ICC) => Some((Kind::Icc, "APP2", ICC.len())),
            0xE2 if data.starts_with(b"MPF\0") => None,
            0xE2 => Some((Kind::Other, "APP2", 0)),
            0xED if data.starts_with(PHOTOSHOP) => Some((Kind::Iptc, "APP13", PHOTOSHOP.len())),
            0xE3..=0xEF if marker == 0xEE && data.starts_with(b"Adobe") => None,
            0xE3..=0xEF => Some((Kind::Other, app_label(marker), 0)),
            _ => None,
        };
        if let Some((kind, label, prefix)) = classified {
            out.push(Segment {
                kind,
                label,
                range: at..at + 2 + len,
                payload: body.start + prefix..body.end,
            });
        }
        at += 2 + len;
    }
}

fn classify_app1(data: &[u8]) -> (Kind, &'static str, usize) {
    if data.starts_with(EXIF) {
        (Kind::Exif, "APP1", EXIF.len())
    } else if data.starts_with(XMP) {
        (Kind::Xmp, "APP1", XMP.len())
    } else if data.starts_with(XMP_EXTENSION) {
        (Kind::Xmp, "APP1", XMP_EXTENSION.len())
    } else {
        (Kind::Other, "APP1", 0)
    }
}

fn app_label(marker: u8) -> &'static str {
    const LABELS: [&str; 13] = [
        "APP3", "APP4", "APP5", "APP6", "APP7", "APP8", "APP9", "APP10", "APP11", "APP12", "APP13", "APP14", "APP15",
    ];
    LABELS[usize::from(marker - 0xE3)]
}

pub(super) fn frame_exif(tiff: &[u8]) -> Option<Vec<u8>> {
    let len = u16::try_from(2 + EXIF.len() + tiff.len()).ok()?;
    let mut out = vec![0xFF, 0xE1];
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(EXIF);
    out.extend_from_slice(tiff);
    Some(out)
}

/// After the JFIF segment when the file starts with one, else right behind SOI.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    if bytes.get(2..4) == Some(&[0xFF, 0xE0]) {
        let end = 4 + be16(bytes, 4)?;
        return (end <= bytes.len()).then_some(end);
    }
    Some(2)
}

pub(super) fn frame_xmp(xml: &[u8]) -> Option<Vec<u8>> {
    let len = u16::try_from(2 + XMP.len() + xml.len()).ok()?;
    let mut out = vec![0xFF, 0xE1];
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(XMP);
    out.extend_from_slice(xml);
    Some(out)
}

pub(super) fn frame_iptc(resources: &[u8]) -> Option<Vec<u8>> {
    let len = u16::try_from(2 + PHOTOSHOP.len() + resources.len()).ok()?;
    let mut out = vec![0xFF, 0xED];
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(PHOTOSHOP);
    out.extend_from_slice(resources);
    Some(out)
}
