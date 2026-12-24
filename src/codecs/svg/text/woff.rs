//! Unpacks WOFF (<https://www.w3.org/TR/WOFF/>) and WOFF2 (<https://www.w3.org/TR/WOFF2/>) fonts into sfnt files.

mod woff2;

use crate::prelude::*;

const WOFF_SIGNATURE: &[u8] = b"wOFF";
const WOFF2_SIGNATURE: &[u8] = b"wOF2";
const SFNT_SIGNATURES: [&[u8]; 4] = [b"\0\x01\0\0", b"OTTO", b"true", b"ttcf"];
const WOFF_HEADER: usize = 44;
const WOFF_ENTRY: usize = 20;
const SFNT_HEADER: usize = 12;
const SFNT_ENTRY: usize = 16;
const TABLE_ALIGN: usize = 4;
/// More tables do not fit the 16-bit search fields of the sfnt header.
const MAX_TABLES: usize = u16::MAX as usize / SFNT_ENTRY;

type Tag = [u8; 4];

struct Table {
    tag: Tag,
    checksum: u32,
    body: Vec<u8>,
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(crate::slices::part(bytes, at, 4)?.try_into().ok()?))
}

fn be32_len(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(be32(bytes, at)?).ok()
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(crate::slices::part(bytes, at, 2)?.try_into().ok()?))
}

fn align(len: usize) -> usize {
    len.div_ceil(TABLE_ALIGN) * TABLE_ALIGN
}

/// The bytes of an sfnt font, unpacked from WOFF or WOFF2 when needed, at most `limit` of them; `None` for anything else.
pub(super) fn sfnt_of(bytes: Vec<u8>, limit: usize) -> Option<Vec<u8>> {
    let head = bytes.get(..4)?;
    if SFNT_SIGNATURES.contains(&head) {
        return Some(bytes);
    }
    match head {
        WOFF_SIGNATURE => unpack_woff(&bytes, limit),
        WOFF2_SIGNATURE => woff2::unpack(&bytes, limit),
        _ => None,
    }
}

fn unpack_woff(woff: &[u8], limit: usize) -> Option<Vec<u8>> {
    let count = usize::from(be16(woff, 12)?);
    if count > MAX_TABLES {
        return None;
    }
    let mut tables = Vec::with_capacity(count);
    let mut total = SFNT_HEADER + count * SFNT_ENTRY;
    for entry in (0..count).map(|i| WOFF_HEADER + i * WOFF_ENTRY) {
        let (start, packed, original) = (
            be32_len(woff, entry + 4)?,
            be32_len(woff, entry + 8)?,
            be32_len(woff, entry + 12)?,
        );
        if original > limit {
            return None;
        }
        total = total.checked_add(align(original)).filter(|&total| total <= limit)?;
        let data = crate::slices::part(woff, start, packed)?;
        let body = if packed < original {
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, original).ok()?
        } else {
            data.to_vec()
        };
        if body.len() != original {
            return None;
        }
        tables.push(Table {
            tag: woff.get(entry..entry + 4)?.try_into().ok()?,
            checksum: be32(woff, entry + 16)?,
            body,
        });
    }
    Some(sfnt(woff.get(4..8)?, &tables))
}

/// An sfnt file of at most [`MAX_TABLES`] tables, which have to be sorted by tag.
fn sfnt(flavor: &[u8], tables: &[Table]) -> Vec<u8> {
    let count = tables.len();
    let mut offset = SFNT_HEADER + count * SFNT_ENTRY;
    let mut out = Vec::with_capacity(offset + tables.iter().map(|t| align(t.body.len())).sum::<usize>());
    let power = count.max(1).ilog2();
    let search_range = (1u16 << power) * SFNT_ENTRY as u16;
    out.extend_from_slice(flavor);
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&(power as u16).to_be_bytes());
    out.extend_from_slice(&((count * SFNT_ENTRY) as u16).wrapping_sub(search_range).to_be_bytes());
    for table in tables {
        out.extend_from_slice(&table.tag);
        out.extend_from_slice(&table.checksum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(table.body.len() as u32).to_be_bytes());
        offset += align(table.body.len());
    }
    for table in tables {
        out.extend_from_slice(&table.body);
        out.resize(align(out.len()), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_almost_four_gigabytes_is_refused() {
        let mut font = vec![0; WOFF_HEADER + WOFF_ENTRY + 4];
        font[..4].copy_from_slice(WOFF_SIGNATURE);
        font[13] = 1;
        font[WOFF_HEADER + 7] = WOFF_HEADER as u8;
        font[WOFF_HEADER + 11] = 4;
        font[WOFF_HEADER + 15] = 4;
        assert!(sfnt_of(font.clone(), 1 << 20).is_some());
        // its size aligned to four bytes is no 32-bit number
        font[WOFF_HEADER + 12..WOFF_HEADER + 16].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(sfnt_of(font, 1 << 20).is_none());
    }
}
