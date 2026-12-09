//! `Decode::strict`: container checks run before the decoder, for the formats where the decoders tolerate damage that a tool looking for broken files wants reported.

use crate::{Error, Format, Result};

#[allow(dead_code, reason = "only the enabled formats use it")]
fn broken(codec: &'static str, message: &str) -> Error {
    Error::corrupt(codec, message)
}

#[allow(unused_variables, reason = "only the enabled formats read the bytes")]
#[allow(clippy::unnecessary_wraps, reason = "only the enabled formats can fail")]
pub(crate) fn check(format: Format, bytes: &[u8]) -> Result<()> {
    match format {
        #[cfg(feature = "png")]
        Format::Png => png(bytes),
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg(bytes),
        #[cfg(feature = "gif")]
        Format::Gif => gif(bytes),
        #[cfg(feature = "webp")]
        Format::Webp => webp(bytes),
        _ => Ok(()),
    }
}

/// Every chunk (ancillary ones too) has a valid CRC, the file ends with IEND and nothing follows it.
#[cfg(feature = "png")]
fn png(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("png", m);
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(bad("bad signature"));
    }
    let mut at = 8;
    loop {
        let head = bytes.get(at..at + 8).ok_or_else(|| bad("missing IEND chunk"))?;
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        let body = bytes.get(at + 8..at + 8 + len).ok_or_else(|| bad("truncated chunk"))?;
        let crc = bytes
            .get(at + 8 + len..at + 12 + len)
            .ok_or_else(|| bad("truncated chunk"))?;
        if u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) != super::png::crc32(&[kind, body]) {
            return Err(bad(&format!("bad CRC in {}", String::from_utf8_lossy(kind))));
        }
        at += 12 + len;
        if kind == b"IEND" {
            return if at == bytes.len() {
                Ok(())
            } else {
                Err(bad("data after IEND"))
            };
        }
    }
}

/// Walks the markers: the entropy-coded data of every scan ends at a marker and the last marker is EOI; bytes after EOI are reported.
#[cfg(feature = "jpeg")]
fn jpeg(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("jpeg", m);
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(bad("no SOI marker"));
    }
    let mut at = 2;
    loop {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if bytes.get(at) != Some(&0xFF) {
            return Err(bad(if at >= bytes.len() {
                "missing EOI marker"
            } else {
                "garbage between markers"
            }));
        }
        let marker = *bytes.get(at + 1).ok_or_else(|| bad("missing EOI marker"))?;
        at += 2;
        match marker {
            0xD9 => {
                return if bytes[at..].iter().all(|&b| b == 0) {
                    Ok(())
                } else {
                    Err(bad("data after EOI"))
                };
            }
            0x01 | 0xD0..=0xD8 => {}
            _ => {
                let len = bytes.get(at..at + 2).ok_or_else(|| bad("truncated segment"))?;
                let len = usize::from(u16::from_be_bytes([len[0], len[1]]));
                if len < 2 || at + len > bytes.len() {
                    return Err(bad("truncated segment"));
                }
                at += len;
                if marker == 0xDA {
                    at = scan_end(bytes, at);
                }
            }
        }
    }
}

#[cfg(feature = "jpeg")]
fn scan_end(bytes: &[u8], mut at: usize) -> usize {
    while let Some(&b) = bytes.get(at) {
        if b == 0xFF {
            match bytes.get(at + 1) {
                Some(0x00 | 0xD0..=0xD7) => at += 2,
                _ => return at,
            }
        } else {
            at += 1;
        }
    }
    at
}

/// Every block is complete, the stream ends with the trailer byte and nothing follows it.
#[cfg(feature = "gif")]
fn gif(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("gif", m);
    let sub_blocks = |mut at: usize| -> Result<usize> {
        loop {
            let size = usize::from(*bytes.get(at).ok_or_else(|| bad("truncated data block"))?);
            at += 1 + size;
            if size == 0 {
                return Ok(at);
            }
        }
    };
    let flags = *bytes.get(10).ok_or_else(|| bad("truncated header"))?;
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut at = 13 + table(flags);
    loop {
        match *bytes.get(at).ok_or_else(|| bad("missing trailer"))? {
            0x3B => {
                return if at + 1 == bytes.len() {
                    Ok(())
                } else {
                    Err(bad("data after the trailer"))
                };
            }
            0x21 => at = sub_blocks(at + 2)?,
            0x2C => {
                let flags = *bytes.get(at + 9).ok_or_else(|| bad("truncated image descriptor"))?;
                at = sub_blocks(at + 11 + table(flags))?;
            }
            _ => return Err(bad("unknown block")),
        }
        if at > bytes.len() {
            return Err(bad("truncated data block"));
        }
    }
}

/// The RIFF size matches the file (one pad byte allowed).
#[cfg(feature = "webp")]
fn webp(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("webp", m);
    let size = bytes.get(4..8).ok_or_else(|| bad("truncated header"))?;
    let end = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize + 8;
    if bytes.len() < end {
        return Err(bad("file is shorter than the RIFF size"));
    }
    if bytes.len() > end + (end & 1) {
        return Err(bad("data after the RIFF chunk"));
    }
    Ok(())
}
