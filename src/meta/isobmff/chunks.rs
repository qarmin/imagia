//! Sample offsets of the tracks of an image sequence: `stco` and `co64` hold absolute file offsets, so they follow the
//! data when metadata items before or inside `mdat` are removed.

use super::{BoxAt, Result, be, boxes, corrupt};

const CONTAINERS: [[u8; 4]; 5] = [*b"trak", *b"mdia", *b"minf", *b"stbl", *b"moov"];
const STCO: [u8; 4] = *b"stco";
const CO64: [u8; 4] = *b"co64";
const FULL_BOX_HEADER: usize = 4;
const COUNT_SIZE: usize = 4;

/// Rewrites every chunk offset of `moov` (a box of `bytes`) in `out`, which is laid out like `bytes` at `delta`.
pub(super) fn shift_chunk_offsets(
    bytes: &[u8],
    moov: &BoxAt,
    out: &mut [u8],
    delta: usize,
    shift: &dyn Fn(u64) -> Result<u64>,
) -> Result<()> {
    for child in boxes(bytes, moov.body())? {
        if CONTAINERS.contains(&child.kind) {
            shift_chunk_offsets(bytes, &child, out, delta, shift)?;
        } else if child.kind == STCO || child.kind == CO64 {
            let entry = if child.kind == STCO { 4 } else { 8 };
            let count_at = child.body().start + FULL_BOX_HEADER;
            let count = be(bytes, count_at, COUNT_SIZE).ok_or_else(|| corrupt("truncated chunk offset table"))?;
            let first = count_at + COUNT_SIZE;
            let count = usize::try_from(count)
                .ok()
                .filter(|&count| count <= child.end.saturating_sub(first) / entry)
                .ok_or_else(|| corrupt("chunk offset table too large"))?;
            for i in 0..count {
                let at = first + i * entry;
                let old = be(bytes, at, entry).ok_or_else(|| corrupt("truncated chunk offset table"))?;
                let new = shift(old)?;
                let target = out
                    .get_mut(at - delta..at - delta + entry)
                    .ok_or_else(|| corrupt("chunk offset out of range"))?;
                target.copy_from_slice(&new.to_be_bytes()[8 - entry..]);
            }
        }
    }
    Ok(())
}
