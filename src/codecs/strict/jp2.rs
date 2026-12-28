//! JPEG 2000: the image header box (`ihdr`) of a JP2 file agrees with the SIZ marker of the codestream in `jp2c`, and a
//! codestream (bare or in `jp2c`) has every tile-part of every tile up to the EOC marker that ends it.

use super::broken;
use crate::{Result, prelude::*};

const BOX_HEADER: usize = 8;
const LONG_BOX_HEADER: usize = 16;
const IHDR_LEN: usize = 14;
const SIGNATURE: [u8; 2] = [0xFF, 0x4F];
const SIZ_MARKER: [u8; 2] = [0xFF, 0x51];
const SIZ_FIELDS: usize = 38;
const CSIZ_AT: usize = 36;

fn find_box(bytes: &[u8], wanted: [u8; 4]) -> Option<&[u8]> {
    let mut at = 0usize;
    while let Some(head) = bytes.get(at..at + BOX_HEADER) {
        let (header, len) = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => (BOX_HEADER, bytes.len() - at),
            1 => {
                let long = bytes.get(at + BOX_HEADER..at + LONG_BOX_HEADER)?.try_into().ok()?;
                (LONG_BOX_HEADER, usize::try_from(u64::from_be_bytes(long)).ok()?)
            }
            len => (BOX_HEADER, len as usize),
        };
        let end = at.checked_add(len)?.min(bytes.len());
        let body = bytes.get(at + header..end)?;
        if head[4..8] == wanted {
            return Some(body);
        }
        at = end;
    }
    None
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(crate::slices::part(bytes, at, 4)?.try_into().ok()?))
}

pub(super) fn check(codec: &'static str, file: &[u8]) -> Result<()> {
    let ihdr = find_box(file, *b"jp2h").and_then(|jp2h| find_box(jp2h, *b"ihdr"));
    let stream = find_box(file, *b"jp2c");
    if let Some(stream) = stream {
        codestream(codec, stream)?;
    }
    let (Some(ihdr), Some(stream)) = (ihdr, stream) else {
        return Ok(());
    };
    if ihdr.len() < IHDR_LEN || !stream.starts_with(&SIGNATURE) || stream.get(2..4) != Some(&SIZ_MARKER) {
        return Ok(());
    }
    let siz = &stream[4..];
    if siz.len() < SIZ_FIELDS {
        return Ok(());
    }
    // SIZ after its marker: Lsiz, Rsiz, Xsiz, Ysiz, XOsiz, YOsiz, ..., Csiz
    let (Some(x), Some(y), Some(x0), Some(y0)) = (be32(siz, 4), be32(siz, 8), be32(siz, 12), be32(siz, 16)) else {
        return Ok(());
    };
    let components = u16::from_be_bytes([siz[CSIZ_AT], siz[CSIZ_AT + 1]]);
    let bad = |m: &str| broken(codec, m);
    if be32(ihdr, 0) != Some(y.saturating_sub(y0)) || be32(ihdr, 4) != Some(x.saturating_sub(x0)) {
        return Err(bad("image header size differs from the codestream").with_kind(crate::ErrorKind::BadHeader));
    }
    if u16::from_be_bytes([ihdr[8], ihdr[9]]) != components {
        return Err(
            bad("image header component count differs from the codestream").with_kind(crate::ErrorKind::BadHeader)
        );
    }
    Ok(())
}

const EOC: [u8; 2] = [0xFF, 0xD9];
const SOT: [u8; 2] = [0xFF, 0x90];
/// SOT with its segment: marker, Lsot, Isot, Psot, `TPsot`, `TNsot`.
const SOT_LEN: usize = 12;
/// The numbers have one byte; `OpenJPEG` writes more tile-parts than fit and starts again at 0.
const TILE_PART_NUMBERS: usize = 256;
const MARKERS_WITHOUT_SEGMENT: core::ops::RangeInclusive<u8> = 0x30..=0x3F;

/// Number of tiles from the fields of SIZ after its marker.
fn tile_count(siz: &[u8]) -> Option<usize> {
    let along = |size_at: usize, tile_at: usize, origin_at: usize| {
        let size = be32(siz, size_at)?.checked_sub(be32(siz, origin_at)?)?;
        let tile = be32(siz, tile_at).filter(|&t| t != 0)?;
        usize::try_from(size.div_ceil(tile)).ok()
    };
    along(4, 20, 28)?.checked_mul(along(8, 24, 32)?).filter(|&n| n <= 65535)
}

#[derive(Clone, Default)]
struct TileParts {
    seen: usize,
    /// `TNsot` where a tile-part states it.
    declared: Option<usize>,
}

/// Every tile has all of its tile-parts, they lie inside `stream`, and the EOC marker follows the last one and ends the
/// stream. What the main header lacks is left to the decoder.
pub(super) fn codestream(codec: &'static str, stream: &[u8]) -> Result<()> {
    let cut = |m: &str| broken(codec, m).with_kind(crate::ErrorKind::Truncated);
    let bad = |m: &str| broken(codec, m);
    let mut at = SIGNATURE.len();
    let Some(count) = stream.get(at + 2..).and_then(tile_count) else {
        return Ok(());
    };
    let mut tiles = vec![TileParts::default(); count];
    while let Some(&[_, marker]) = stream.get(at..at + 2).filter(|&m| m != SOT && m != EOC) {
        if MARKERS_WITHOUT_SEGMENT.contains(&marker) {
            at += 2;
            continue;
        }
        let size = crate::slices::part(stream, at + 2, 2).ok_or_else(|| cut("truncated marker"))?;
        at += 2 + usize::from(u16::from_be_bytes([size[0], size[1]]));
    }
    while stream.get(at..at + 2) == Some(&SOT) {
        let sot = crate::slices::part(stream, at, SOT_LEN).ok_or_else(|| cut("truncated tile-part header"))?;
        let tile = tiles
            .get_mut(usize::from(u16::from_be_bytes([sot[4], sot[5]])))
            .ok_or_else(|| bad("tile index outside the grid"))?;
        if usize::from(sot[10]) != tile.seen % TILE_PART_NUMBERS {
            return Err(bad("tile-parts out of order"));
        }
        tile.seen += 1;
        if sot[11] != 0 {
            tile.declared = Some(usize::from(sot[11]));
        }
        let rest = stream.len() - at;
        let len = match be32(sot, 6).and_then(|len| usize::try_from(len).ok()) {
            // the last one, which runs up to the EOC marker at the end
            Some(0) if stream.ends_with(&EOC) => rest - EOC.len(),
            Some(len) if (SOT_LEN..=rest).contains(&len) => len,
            Some(len) if (1..SOT_LEN).contains(&len) => return Err(bad("tile-part length")),
            _ => return Err(cut("cut tile-part")),
        };
        at += len;
    }
    if stream.get(at..at + 2) != Some(&EOC) {
        return Err(cut("codestream does not end with EOC"));
    }
    if at + EOC.len() < stream.len() {
        return Err(bad("data after the end of the codestream"));
    }
    if tiles.iter().any(|t| t.seen == 0) {
        return Err(bad("missing tile"));
    }
    if tiles
        .iter()
        .any(|t| t.declared.is_some_and(|n| n != t.seen % TILE_PART_NUMBERS))
    {
        return Err(bad("missing tile-part"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One tile in empty tile-parts with these numbers (`TPsot`, `TNsot`).
    fn stream(parts: impl IntoIterator<Item = (u8, u8)>) -> Vec<u8> {
        let mut out = [SIGNATURE, SIZ_MARKER].concat();
        out.extend_from_slice(&[0, 41, 0, 0]);
        for value in [16_u32, 16, 0, 0, 16, 16, 0, 0] {
            out.extend_from_slice(&value.to_be_bytes());
        }
        out.extend_from_slice(&[0, 1, 7, 1, 1]);
        for (number, count) in parts {
            out.extend_from_slice(&SOT);
            out.extend_from_slice(&[0, 10, 0, 0, 0, 0, 0, 14, number, count, 0xFF, 0x93]);
        }
        out.extend_from_slice(&EOC);
        out
    }

    #[test]
    fn tile_parts_are_counted() {
        let ok = |parts: &[(u8, u8)]| codestream("jpeg2000", &stream(parts.iter().copied())).is_ok();
        assert!(ok(&[(0, 1)]) && ok(&[(0, 0), (1, 0), (2, 3)]));
        assert!(!ok(&[]), "no tile");
        assert!(!ok(&[(0, 3), (1, 0)]), "one missing at the end");
        assert!(!ok(&[(0, 0), (2, 3)]), "one missing in between");
        let wrapped = stream((0..360_u16).map(|i| (i as u8, 104)));
        assert!(codestream("jpeg2000", &wrapped).is_ok(), "360 tile-parts of OpenJPEG");
    }
}
