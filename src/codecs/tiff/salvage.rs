//! Strips and tiles under `Decode::partial`: what a damaged or cut one still gives, the missing rest as zeros.

use super::{
    ChunkJob, Codec, DEFLATE, DEFLATE_OLD, Geometry, JPEG, LZMA, LZW, UNCOMPRESSED, ZSTD, ccitt, decompress,
    finish_chunk, ifd::Ifd, lzw, packbits_partial,
};
use crate::{Result, prelude::*};

const PACKBITS: u64 = 32773;

pub(super) struct Chunk {
    pub raw: Vec<u8>,
    /// Rows of the picture before the damage, counted from the top of the chunk.
    pub damaged_after: Option<usize>,
}

pub(super) fn chunk(codec: &Codec, ifd: &Ifd, g: &Geometry, job: &ChunkJob) -> Result<Chunk> {
    let decompress = || decompress(codec, ifd, g, job.data, job.chunk_w, job.chunk_rows);
    if !codec.options.partial {
        return decompress().map(|raw| Chunk {
            raw,
            damaged_after: None,
        });
    }
    // An embedded picture reports the rows of the chunk, not those of the file.
    let (decoded, extent) = crate::report::separately(decompress);
    match decoded {
        Ok(raw) if !job.cut || extent.is_some() => Ok(Chunk {
            raw,
            damaged_after: extent
                .filter(|e| e.valid_rows < e.total_rows)
                .map(|e| e.valid_rows * job.sub.1),
        }),
        other => match readable_part(codec, g, job) {
            Some(chunk) => Ok(chunk),
            None => other.map(|raw| Chunk {
                raw,
                damaged_after: Some(0),
            }),
        },
    }
}

/// `None` when nothing of the chunk can be read or its compression has no partial mode of its own.
fn readable_part(codec: &Codec, g: &Geometry, job: &ChunkJob) -> Option<Chunk> {
    let (width, rows) = (job.chunk_w, job.chunk_rows);
    let layout = codec.layout(g, width, rows);
    let reversed;
    let data = if codec.reverse_bits && codec.compression != JPEG {
        reversed = job.data.iter().map(|b| b.reverse_bits()).collect::<Vec<_>>();
        &reversed[..]
    } else {
        job.data
    };
    let mut valid_rows = None;
    let mut raw = match codec.compression {
        UNCOMPRESSED => data.to_vec(),
        LZW => lzw::decode_partial(data, layout.bytes).0,
        DEFLATE | DEFLATE_OLD => {
            crate::codecs::inflate_zlib_with_limit(data, layout.bytes).unwrap_or_else(|damage| damage.output)
        }
        PACKBITS => packbits_partial(data, layout.bytes).0,
        LZMA => crate::codecs::lzma::decompress_partial(data, layout.bytes),
        ZSTD => crate::codecs::zstd::decompress_partial(data, layout.bytes),
        2..=4 if g.bits == 1 && g.per_chunk == 1 => {
            let (out, valid, _) = ccitt::decode_partial(data, width, rows, codec.ccitt_mode());
            valid_rows = Some(valid);
            out
        }
        _ => return None,
    };
    if raw.is_empty() || valid_rows == Some(0) {
        return None;
    }
    let valid = valid_rows.unwrap_or_else(|| raw.len() / layout.unit_bytes.max(1) * layout.unit_rows);
    raw.resize(raw.len().max(layout.bytes), 0);
    let raw = finish_chunk(codec, g, raw, width, rows).ok()?;
    Some(Chunk {
        raw,
        damaged_after: Some(valid.min(rows) * job.sub.1),
    })
}
