//! In-place edits of the `Exif\0\0` APP1 body that a lossless transformation needs: orientation tag, picture size and
//! the IFD1 JPEG thumbnail.

use crate::prelude::*;

const TAG_THUMBNAIL_OFFSET: u16 = 0x0201;
const TAG_THUMBNAIL_LENGTH: u16 = 0x0202;
const EXIF_HEADER: &[u8] = b"Exif\0\0";
/// Largest body of an `APPn` segment (the length field counts itself).
const MAX_SEGMENT_BODY: usize = 65533;
const TYPE_LONG: u16 = 4;
const IFD_ENTRY_SIZE: usize = 12;

/// Sets the Orientation tag of an `Exif\0\0` `APPn` body to 1 (top left).
pub(super) fn reset_orientation(body: &mut [u8]) {
    if !body.starts_with(b"Exif\0\0") {
        return;
    }
    let tiff = &mut body[6..];
    let little = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return,
    };
    let u16_at = |t: &[u8], at: usize| -> Option<u16> {
        let b = t.get(at..at + 2)?;
        Some(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let Some(ifd) = tiff
        .get(4..8)
        .map(|b| if little { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } as usize)
    else {
        return;
    };
    let Some(count) = u16_at(tiff, ifd) else { return };
    for i in 0..usize::from(count) {
        let entry = ifd + 2 + 12 * i;
        if u16_at(tiff, entry) == Some(0x0112)
            && let Some(slot) = tiff.get_mut(entry + 8..entry + 10)
        {
            slot.copy_from_slice(&if little { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() });
        }
    }
}

/// Writes the new picture size into the `PixelXDimension` and `PixelYDimension` tags of the Exif sub-IFD, where present.
pub(super) fn update_dimensions(body: &mut [u8], width: usize, height: usize) {
    if !body.starts_with(b"Exif\0\0") {
        return;
    }
    let tiff = &mut body[6..];
    let little = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return,
    };
    let u16_at = |t: &[u8], at: usize| -> Option<u16> {
        let b = t.get(at..at + 2)?;
        Some(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let u32_at = |t: &[u8], at: usize| -> Option<usize> {
        let b = t.get(at..at + 4)?;
        let v = if little {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        };
        Some(v as usize)
    };
    let Some(ifd0) = u32_at(tiff, 4) else { return };
    let Some(count) = u16_at(tiff, ifd0) else { return };
    let Some(sub) = (0..usize::from(count))
        .map(|i| ifd0 + 2 + 12 * i)
        .find(|&e| u16_at(tiff, e) == Some(0x8769))
        .and_then(|e| u32_at(tiff, e + 8))
    else {
        return;
    };
    let Some(count) = u16_at(tiff, sub) else { return };
    for i in 0..usize::from(count) {
        let entry = sub + 2 + 12 * i;
        let value = match u16_at(tiff, entry) {
            Some(0xA002) => width,
            Some(0xA003) => height,
            _ => continue,
        };
        let (Some(kind), Some(n)) = (u16_at(tiff, entry + 2), u32_at(tiff, entry + 4)) else {
            continue;
        };
        if n != 1 {
            continue;
        }
        match (kind, tiff.get_mut(entry + 8..entry + 12)) {
            (3, Some(slot)) => {
                let v = u16::try_from(value).unwrap_or(u16::MAX);
                slot[..2].copy_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
            }
            (4, Some(slot)) => {
                let v = u32::try_from(value).unwrap_or(u32::MAX);
                slot.copy_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
            }
            _ => {}
        }
    }
}

/// Replaces the IFD1 JPEG thumbnail of an `Exif\0\0` body with what `replace` makes of it. A smaller result is written
/// in place, a larger one only when the thumbnail ends the TIFF block (then the body grows); otherwise, and when
/// `replace` gives `None`, the thumbnail stays as it is.
pub(super) fn replace_thumbnail(body: &mut Vec<u8>, replace: impl FnOnce(&[u8]) -> Option<Vec<u8>>) {
    if !body.starts_with(EXIF_HEADER) {
        return;
    }
    let Some(slots) = thumbnail_slots(&body[EXIF_HEADER.len()..]) else {
        return;
    };
    let tiff = &body[EXIF_HEADER.len()..];
    let Some(old) = tiff.get(slots.start..slots.start + slots.length) else {
        return;
    };
    let Some(new) = replace(old).filter(|n| !n.is_empty()) else {
        return;
    };
    let grows = new.len() > slots.length;
    if grows && (slots.start + slots.length != tiff.len() || body.len() + new.len() - slots.length > MAX_SEGMENT_BODY) {
        return;
    }
    let tiff = &mut body[EXIF_HEADER.len()..];
    let Some(length_slot) = tiff.get_mut(slots.length_at..slots.length_at + 4) else {
        return;
    };
    length_slot.copy_from_slice(&if slots.little {
        (new.len() as u32).to_le_bytes()
    } else {
        (new.len() as u32).to_be_bytes()
    });
    if grows {
        body.truncate(EXIF_HEADER.len() + slots.start);
        body.extend_from_slice(&new);
    } else {
        let end = slots.start + slots.length;
        let tiff = &mut body[EXIF_HEADER.len()..];
        tiff[slots.start..slots.start + new.len()].copy_from_slice(&new);
        tiff[slots.start + new.len()..end].fill(0);
    }
}

struct ThumbnailSlots {
    little: bool,
    start: usize,
    length: usize,
    /// Where the length value of the thumbnail sits in the TIFF block.
    length_at: usize,
}

fn thumbnail_slots(tiff: &[u8]) -> Option<ThumbnailSlots> {
    let little = match tiff.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let u32_at = |at: usize| -> Option<usize> {
        let b: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        Some(
            (if little {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            }) as usize,
        )
    };
    let ifd0 = u32_at(4)?;
    let ifd1 = u32_at(ifd0 + 2 + IFD_ENTRY_SIZE * usize::from(u16_at(ifd0)?))?;
    if ifd1 == 0 {
        return None;
    }
    let mut start = None;
    let mut length = None;
    for i in 0..usize::from(u16_at(ifd1)?) {
        let entry = ifd1 + 2 + IFD_ENTRY_SIZE * i;
        if u16_at(entry + 2)? != TYPE_LONG || u32_at(entry + 4)? != 1 {
            continue;
        }
        match u16_at(entry)? {
            TAG_THUMBNAIL_OFFSET => start = u32_at(entry + 8),
            TAG_THUMBNAIL_LENGTH => length = Some((u32_at(entry + 8)?, entry + 8)),
            _ => {}
        }
    }
    let (length, length_at) = length?;
    Some(ThumbnailSlots {
        little,
        start: start?,
        length,
        length_at,
    })
}
