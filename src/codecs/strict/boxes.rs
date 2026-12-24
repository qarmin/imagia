//! ISO BMFF style box walk shared by HEIF, AVIF, JPEG XL and JPEG 2000.

use super::broken;
use crate::{Format, Result};

/// ISO BMFF style boxes (HEIF, AVIF, JPEG XL container, JPEG 2000 JP2): every box has a sane size inside its parent (nested ones of HEIF/AVIF `meta`, `moov` and friends and JP2 `jp2h` too) and the last top-level one ends at the end of the file; bare codestreams are not checked.
pub(super) fn boxes(format: Format, bytes: &[u8]) -> Result<()> {
    let codec = format.feature();
    let bad = |m: &str| broken(codec, m);
    let is_codestream = bytes.starts_with(&[0xFF, 0x0A]) || bytes.starts_with(&[0xFF, 0x4F]);
    if is_codestream {
        return if format == Format::Jpeg2000 && bytes.starts_with(&[0xFF, 0x4F]) && !bytes.ends_with(&[0xFF, 0xD9]) {
            Err(bad("codestream does not end with EOC").with_kind(crate::ErrorKind::Truncated))
        } else {
            Ok(())
        };
    }
    walk(format, bytes, true, 0)?;
    #[cfg(any(feature = "avif", feature = "heif"))]
    if matches!(format, Format::Avif | Format::Heif) {
        super::iloc::check(codec, bytes)?;
    }
    #[cfg(feature = "jpeg2000")]
    if format == Format::Jpeg2000 {
        super::jp2::check(codec, bytes)?;
    }
    #[cfg(feature = "jxl")]
    if format == Format::Jxl {
        jxl_container(bytes)?;
    }
    Ok(())
}

/// JPEG XL container: signature box, `ftyp` with the `jxl ` brand, then either one `jxlc` or numbered `jxlp` boxes (indices in order, the last one flagged) that together start with the codestream signature.
#[cfg(feature = "jxl")]
fn jxl_container(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("jxl", m);
    if !bytes.starts_with(&[0, 0, 0, 12, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A]) {
        return Err(bad("bad signature box").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut at = 12;
    let (mut seen_ftyp, mut whole, mut partial, mut next_index, mut finished) = (false, false, false, 0u32, false);
    let mut stream_start: Option<&[u8]> = None;
    while at < bytes.len() {
        let size = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        let kind = &bytes[at + 4..at + 8];
        let (header, len) = match size {
            0 => (8, bytes.len() - at),
            1 => {
                let large = bytes
                    .get(at + 8..at + 16)
                    .ok_or_else(|| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
                let len = u64::from_be_bytes(
                    large
                        .try_into()
                        .map_err(|_| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?,
                );
                (16, usize::try_from(len).map_err(|_| bad("box too large"))?)
            }
            n => (8, n),
        };
        let payload = &bytes[at + header..at + len];
        if !seen_ftyp {
            if kind != b"ftyp" || !payload.starts_with(b"jxl ") {
                return Err(bad("second box is not ftyp with the jxl brand"));
            }
            seen_ftyp = true;
        } else if kind == b"jxlc" {
            if partial || whole {
                return Err(bad("jxlc after other codestream boxes"));
            }
            whole = true;
            stream_start = Some(payload);
        } else if kind == b"jxlp" {
            if whole || finished {
                return Err(bad("jxlp after the last codestream box"));
            }
            let index = payload
                .get(..4)
                .ok_or_else(|| bad("jxlp box too short").with_kind(crate::ErrorKind::Truncated))?;
            let index = u32::from_be_bytes([index[0], index[1], index[2], index[3]]);
            if index & 0x7FFF_FFFF != next_index {
                return Err(bad("jxlp boxes out of order"));
            }
            next_index += 1;
            finished = index & 0x8000_0000 != 0;
            partial = true;
            if stream_start.is_none() && payload.len() > 4 {
                stream_start = Some(&payload[4..]);
            }
        }
        at += len;
    }
    if !seen_ftyp || !(whole || partial) {
        return Err(bad("no codestream box"));
    }
    if partial && !finished {
        return Err(bad("last jxlp box is not flagged as last"));
    }
    if !stream_start.is_some_and(|s| s.starts_with(&[0xFF, 0x0A])) {
        return Err(bad("codestream signature missing").with_kind(crate::ErrorKind::BadHeader));
    }
    Ok(())
}

/// Boxes whose payload is a list of boxes (`meta` has a 4 byte version and flags first).
fn child_offset(format: Format, kind: &[u8]) -> Option<usize> {
    match format {
        Format::Avif | Format::Heif => match kind {
            b"meta" => Some(4),
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"dinf" | b"iprp" | b"ipco" | b"edts" | b"grpl" => {
                Some(0)
            }
            _ => None,
        },
        Format::Jpeg2000 => (kind == b"jp2h").then_some(0),
        _ => None,
    }
}

fn walk(format: Format, bytes: &[u8], top: bool, depth: usize) -> Result<()> {
    let bad = |m: &str| broken(format.feature(), m);
    let mut at = 0usize;
    let mut first = top;
    while at < bytes.len() {
        let head = bytes
            .get(at..at + 8)
            .ok_or_else(|| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64;
        let kind = &head[4..8];
        if first && matches!(format, Format::Avif | Format::Heif) && kind != b"ftyp" {
            return Err(bad("first box is not ftyp"));
        }
        first = false;
        let (len, header) = match size {
            0 => ((bytes.len() - at) as u64, 8),
            1 => {
                let large = bytes
                    .get(at + 8..at + 16)
                    .ok_or_else(|| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?;
                (
                    u64::from_be_bytes(
                        large
                            .try_into()
                            .map_err(|_| bad("truncated box header").with_kind(crate::ErrorKind::Truncated))?,
                    ),
                    16,
                )
            }
            n => (n, 8),
        };
        if len < header {
            return Err(bad("box smaller than its header").with_kind(crate::ErrorKind::BadHeader));
        }
        if len > (bytes.len() - at) as u64 {
            return Err(bad("box extends past the end of the file").with_kind(crate::ErrorKind::Truncated));
        }
        let end = at + len as usize;
        if let Some(skip) = child_offset(format, kind)
            && depth < 8
        {
            let inner = bytes
                .get(at + header as usize + skip..end)
                .ok_or_else(|| bad("box too short for its children").with_kind(crate::ErrorKind::Truncated))?;
            walk(format, inner, false, depth + 1)?;
        }
        at = end;
    }
    Ok(())
}
