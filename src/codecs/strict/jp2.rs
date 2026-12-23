//! JPEG 2000 JP2 files: the image header box (`ihdr`) agrees with the SIZ marker of the codestream in `jp2c`.

use super::broken;
use crate::Result;

const BOX_HEADER: usize = 8;
const IHDR_LEN: usize = 14;
const SIGNATURE: [u8; 2] = [0xFF, 0x4F];
const SIZ_MARKER: [u8; 2] = [0xFF, 0x51];
const SIZ_FIELDS: usize = 38;
const CSIZ_AT: usize = 36;

fn find_box(bytes: &[u8], wanted: [u8; 4]) -> Option<&[u8]> {
    let mut at = 0usize;
    while let Some(head) = bytes.get(at..at + BOX_HEADER) {
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let len = if size == 0 { bytes.len() - at } else { size };
        if len < BOX_HEADER {
            return None;
        }
        let end = at.checked_add(len)?.min(bytes.len());
        if head[4..8] == wanted {
            return bytes.get(at + BOX_HEADER..end);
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
    let codestream = find_box(file, *b"jp2c");
    let (Some(ihdr), Some(stream)) = (ihdr, codestream) else {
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
