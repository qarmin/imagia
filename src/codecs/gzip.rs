//! gzip container around a raw deflate stream (RFC 1952), shared by the codecs that carry gzip data.

const MAGIC: [u8; 3] = [0x1F, 0x8B, 8];
const MIN_LEN: usize = 18;
const FLAG_HEADER_CRC: u8 = 2;
const FLAG_EXTRA: u8 = 4;
const FLAG_NAME: u8 = 8;
const FLAG_COMMENT: u8 = 16;
const FIXED_HEADER: usize = 10;

pub(super) fn has_magic(bytes: &[u8]) -> bool {
    bytes.len() >= MIN_LEN && bytes[..3] == MAGIC
}

/// Inflates a gzip member into at most `limit` bytes; the error is a short reason.
pub(super) fn gunzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>, &'static str> {
    inflate(bytes, limit).map_err(|(why, _)| why)
}

/// The first `limit` bytes of the data, or all of it when shorter; `None` for a bad header or stream.
#[cfg(feature = "svg")]
pub(super) fn gunzip_prefix(bytes: &[u8], limit: usize) -> Option<Vec<u8>> {
    match inflate(bytes, limit) {
        Ok(data) => Some(data),
        Err((_, partial)) => partial.filter(|p| p.len() >= limit),
    }
}

type Failure = (&'static str, Option<Vec<u8>>);

fn inflate(bytes: &[u8], limit: usize) -> Result<Vec<u8>, Failure> {
    const TRUNCATED: Failure = ("truncated gzip header", None);
    if !has_magic(bytes) {
        return Err(("bad gzip header", None));
    }
    let flags = bytes[3];
    let mut at = FIXED_HEADER;
    if flags & FLAG_EXTRA != 0 {
        let len = bytes.get(at..at + 2).ok_or(TRUNCATED)?;
        at += 2 + usize::from(u16::from_le_bytes([len[0], len[1]]));
    }
    for flag in [FLAG_NAME, FLAG_COMMENT] {
        if flags & flag != 0 {
            let rest = bytes.get(at..).ok_or(TRUNCATED)?;
            at += rest.iter().position(|&b| b == 0).ok_or(TRUNCATED)? + 1;
        }
    }
    if flags & FLAG_HEADER_CRC != 0 {
        at += 2;
    }
    let stream = bytes.get(at..).ok_or(TRUNCATED)?;
    miniz_oxide::inflate::decompress_to_vec_with_limit(stream, limit).map_err(|e| ("bad gzip data", Some(e.output)))
}
