//! `OpenEXR` files: header attributes. EXIF and XMP travel the way darktable stores them (an `exif` blob that starts with
//! `Exif\0\0` and an `xmp` string); what the standard attributes and the ones of `OpenImageIO` say about the author, the
//! camera or the place is listed attribute by attribute. The other attributes may matter to the programs that read the
//! picture (views, colours, camera matrices), so they are not listed.

use super::{Kind, Segment, util::le32};
use crate::{Result, codecs::exr_attributes::Layout, prelude::*};

const EXIF_NAME: &str = "exif";
const XMP_NAME: &str = "xmp";
const BLOB: &str = "blob";
const STRING: &str = "string";
const BLOB_SIZE: usize = 4;
const EXIF_HEADER: &[u8] = b"Exif\0\0";

/// Attributes that hold one value each: the standard ones of `OpenEXR` 3 and the names `OpenImageIO` gives to EXIF tags.
const SINGLE_VALUES: &[(Kind, &[&str])] = &[
    (
        Kind::Exif,
        &[
            "owner",
            "capDate",
            "utcOffset",
            "longitude",
            "latitude",
            "altitude",
            "focus",
            "expTime",
            "aperture",
            "isoSpeed",
            "reelName",
            "imageCounter",
            "cameraMake",
            "cameraModel",
            "cameraSerialNumber",
            "cameraFirmwareVersion",
            "cameraUuid",
            "cameraLabel",
            "lensMake",
            "lensModel",
            "lensSerialNumber",
            "lensFirmwareVersion",
            "nominalFocalLength",
            "effectiveFocalLength",
            "pinholeFocalLength",
            "tStop",
            "shutterAngle",
            "Make",
            "Model",
            "Artist",
            "Copyright",
            "DateTime",
            "HostComputer",
            "Software",
            "software",
            "writer",
        ],
    ),
    (
        Kind::Comment,
        &["comments", "ImageDescription", "DocumentName", "PageName"],
    ),
    (Kind::Iptc, &["Keywords"]),
];

/// The prefixes `OpenImageIO` gives to the tags of a metadata block.
const PREFIXES: &[(Kind, &str)] = &[
    (Kind::Exif, "Exif:"),
    (Kind::Exif, "GPS:"),
    (Kind::Iptc, "IPTC:"),
    (Kind::Xmp, "XMP:"),
];

fn classify(name: &str) -> Option<(Kind, &'static str)> {
    let single = SINGLE_VALUES
        .iter()
        .find_map(|(kind, names)| Some((*kind, *names.iter().find(|n| **n == name)?)));
    single.or_else(|| PREFIXES.iter().copied().find(|(_, prefix)| name.starts_with(prefix)))
}

/// Whether the segment is a whole EXIF block or XMP packet and not a single value.
pub(super) fn is_block(segment: &Segment) -> bool {
    segment.label == EXIF_NAME || segment.label == XMP_NAME
}

pub(super) fn scan(bytes: &[u8], out: &mut Vec<Segment>) -> Result<()> {
    for attribute in Layout::read(bytes)?.attributes {
        let text = |range| core::str::from_utf8(&bytes[range]).unwrap_or_default();
        let range = attribute.name.start..attribute.value.end;
        let value = attribute.value;
        let (kind, label, payload) = match (text(attribute.name), text(attribute.kind)) {
            (EXIF_NAME, BLOB) => {
                let start = (value.start + BLOB_SIZE).min(value.end);
                let end = le32(bytes, value.start).map_or(start, |size| start.saturating_add(size).min(value.end));
                let header = if bytes[start..end].starts_with(EXIF_HEADER) {
                    EXIF_HEADER.len()
                } else {
                    0
                };
                (Kind::Exif, EXIF_NAME, start + header..end)
            }
            (XMP_NAME, STRING) => (Kind::Xmp, XMP_NAME, value),
            (name, _) => match classify(name) {
                Some((kind, label)) => (kind, label, value),
                None => continue,
            },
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

/// The end of the header of the first part.
pub(super) fn insert_position(bytes: &[u8]) -> Option<usize> {
    Layout::read(bytes).ok().map(|layout| layout.first_end)
}

fn frame(name: &str, kind: &str, parts: &[&[u8]]) -> Option<Vec<u8>> {
    let size: usize = parts.iter().map(|p| p.len()).sum();
    let mut out = Vec::with_capacity(name.len() + kind.len() + size + 6);
    for text in [name, kind] {
        out.extend_from_slice(text.as_bytes());
        out.push(0);
    }
    out.extend_from_slice(&i32::try_from(size).ok()?.to_le_bytes());
    for part in parts {
        out.extend_from_slice(part);
    }
    Some(out)
}

pub(super) fn frame_exif(tiff: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(EXIF_HEADER.len() + tiff.len()).ok()?;
    frame(EXIF_NAME, BLOB, &[&size.to_le_bytes(), EXIF_HEADER, tiff])
}

pub(super) fn frame_xmp(xml: &[u8]) -> Option<Vec<u8>> {
    frame(XMP_NAME, STRING, &[xml])
}
