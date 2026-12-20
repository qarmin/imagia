//! ICNS and ICO/CUR containers: the lengths they declare agree with the file.

use super::broken;
use crate::{ErrorKind, Result};

#[cfg(feature = "icns")]
const ICNS_HEADER: usize = 8;
#[cfg(feature = "ico")]
const ICO_DIRECTORY: usize = 6;
#[cfg(feature = "ico")]
const ICO_ENTRY: usize = 16;

#[cfg(feature = "icns")]
fn be32(bytes: &[u8], at: usize) -> usize {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize
}

#[cfg(feature = "ico")]
fn le32(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize
}

/// The total length in the header equals the file size and the chunks end exactly at the end of the file.
#[cfg(feature = "icns")]
pub(super) fn icns(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("icns", m);
    if bytes.len() < ICNS_HEADER || !bytes.starts_with(b"icns") {
        return Err(bad("missing header").with_kind(ErrorKind::BadHeader));
    }
    let total = be32(bytes, 4);
    if total > bytes.len() {
        return Err(bad("file is shorter than the length in the header").with_kind(ErrorKind::Truncated));
    }
    if total < bytes.len() {
        return Err(bad("data after the length in the header"));
    }
    let mut at = ICNS_HEADER;
    while at < bytes.len() {
        if at + ICNS_HEADER > bytes.len() {
            return Err(bad("truncated chunk header").with_kind(ErrorKind::Truncated));
        }
        let size = be32(bytes, at + 4);
        if size < ICNS_HEADER {
            return Err(bad("chunk smaller than its header").with_kind(ErrorKind::BadHeader));
        }
        if size > bytes.len() - at {
            return Err(bad("chunk outside the file").with_kind(ErrorKind::Truncated));
        }
        at += size;
    }
    Ok(())
}

/// Every directory entry is complete and its image lies inside the file.
#[cfg(feature = "ico")]
pub(super) fn ico(bytes: &[u8]) -> Result<()> {
    let bad = |m: &str| broken("ico", m);
    if bytes.len() < ICO_DIRECTORY {
        return Err(bad("truncated header").with_kind(ErrorKind::Truncated));
    }
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    for k in 0..count {
        let at = ICO_DIRECTORY + ICO_ENTRY * k;
        if at + ICO_ENTRY > bytes.len() {
            return Err(bad("truncated directory").with_kind(ErrorKind::Truncated));
        }
        let (size, offset) = (le32(bytes, at + 8), le32(bytes, at + 12));
        if offset.saturating_add(size) > bytes.len() {
            return Err(bad("image outside the file").with_kind(ErrorKind::Truncated));
        }
    }
    Ok(())
}
