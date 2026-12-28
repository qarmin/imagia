//! The headers and chunks of all parts of a multi-part file; the picture comes from one of them only.

use super::{Header, Reader, corrupt, parse_header};
use crate::{Result, prelude::*};

const MAX_PARTS: usize = 4096;

/// Reads the part headers and the empty one that ends them.
pub(super) fn headers(r: &mut Reader) -> Result<Vec<Header>> {
    let mut parts = Vec::new();
    loop {
        if r.b.get(r.at) == Some(&0) {
            r.at += 1;
            return Ok(parts);
        }
        parts.push(parse_header(r, false, true)?);
        if parts.len() > MAX_PARTS {
            return Err(corrupt("too many parts"));
        }
    }
}

/// `Decode::strict`: every chunk of every part is in the file and names its part, and nothing follows the last one.
pub(super) fn check(bytes: &[u8]) -> Result<()> {
    let mut r = Reader { b: bytes, at: 8 };
    let parts = headers(&mut r)?;
    let mut tables = Vec::new();
    for part in &parts {
        let count = part
            .chunk_count
            .and_then(|count| count.checked_mul(8))
            .ok_or_else(|| corrupt("multi-part header without chunkCount").with_kind(crate::ErrorKind::BadHeader))?;
        tables.push(r.take(count)?);
    }
    let mut data_end = r.at;
    for (number, (part, table)) in parts.iter().zip(tables).enumerate() {
        for entry in table.as_chunks::<8>().0 {
            let at = usize::try_from(u64::from_le_bytes(*entry)).map_err(|_| corrupt("offset table"))?;
            if at < r.at {
                return Err(corrupt("offset table"));
            }
            data_end = data_end.max(chunk_end(bytes, at, number, part)?);
        }
    }
    if data_end < bytes.len() {
        return Err(corrupt("data after the last chunk"));
    }
    Ok(())
}

fn chunk_end(bytes: &[u8], at: usize, number: usize, part: &Header) -> Result<usize> {
    let mut c = Reader { b: bytes, at };
    if usize::try_from(c.i32()?) != Ok(number) {
        return Err(corrupt("chunk of another part"));
    }
    // the line, or the column, row and level numbers of a tile
    c.take(if part.tiles.is_some() { 16 } else { 4 })?;
    if part.deep {
        let sizes = c.take(24)?.as_chunks::<8>().0;
        // the third one is the unpacked size
        for size in &sizes[..2] {
            c.take(usize::try_from(u64::from_le_bytes(*size)).map_err(|_| corrupt("bad chunk size"))?)?;
        }
    } else {
        let size = usize::try_from(c.i32()?).map_err(|_| corrupt("bad chunk size"))?;
        c.take(size)?;
    }
    Ok(c.at)
}
