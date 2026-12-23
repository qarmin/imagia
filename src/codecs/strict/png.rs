use super::broken;
use crate::{Error, Result, prelude::*, slices::part};

const CRC_LEN: usize = 4;

/// Every chunk (ancillary ones too) has a valid CRC, the file ends with IEND and nothing follows it.
pub(super) fn check(bytes: &[u8]) -> Result<()> {
    anomalies(bytes).into_iter().next().map_or(Ok(()), Err)
}

/// Every bad CRC (with its chunk offset), then a cut chunk, a missing IEND or data after it; stops at a chunk that does not fit in the file.
pub(super) fn anomalies(bytes: &[u8]) -> Vec<Error> {
    let bad = |m: &str| broken("png", m);
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return vec![bad("bad signature").with_kind(crate::ErrorKind::BadHeader)];
    }
    let mut found = Vec::new();
    let mut at = 8;
    loop {
        let Some(head) = bytes.get(at..at + 8) else {
            found.push(bad("missing IEND chunk").with_kind(crate::ErrorKind::Truncated));
            return found;
        };
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        let Some((body, crc)) =
            part(bytes, at + 8, len).zip(bytes.get(at + 8..).and_then(|rest| part(rest, len, CRC_LEN)))
        else {
            found.push(bad("truncated chunk").with_kind(crate::ErrorKind::Truncated));
            return found;
        };
        if u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) != crate::codecs::png::crc32(&[kind, body]) {
            found.push(
                bad(&format!("bad CRC in {} at offset {at}", String::from_utf8_lossy(kind)))
                    .with_kind(crate::ErrorKind::BadChecksum),
            );
        }
        at += 12 + len;
        if kind == b"IEND" {
            if at != bytes.len() {
                found.push(bad("data after IEND"));
            }
            return found;
        }
    }
}
