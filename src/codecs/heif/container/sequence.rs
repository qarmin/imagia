//! Image sequences (`moov`/`trak`): the samples of the first video track whose codec the caller can decode, with their
//! durations, and the samples of an auxiliary alpha track when there is one.

use super::{
    Extent, FourCc,
    boxes::{full_box, next_box},
};
use crate::codecs::heif::{
    error::{Error, Result},
    reader::Reader,
};

const MAX_SAMPLES: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceSample {
    pub extent: Extent,
    /// In units of `Sequence::timescale`.
    pub duration: u32,
}

/// The auxiliary track (`auxv` handler) that holds the alpha plane of a colour track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlphaTrack {
    /// Body of the `av1C` box of the sample entry.
    pub config: Vec<u8>,
    pub samples: Vec<Extent>,
}

/// The first video track whose codec the caller can decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    /// Sample entry type: `av01`, `hvc1` or `hev1`.
    pub codec: FourCc,
    /// Body of the `av1C`/`hvcC` box of the sample entry.
    pub config: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Location of the first sample in the file.
    pub sample: Extent,
    pub timescale: u32,
    pub samples: Vec<SequenceSample>,
    pub alpha: Option<AlphaTrack>,
}

struct Track {
    handler: FourCc,
    codec: FourCc,
    config: Vec<u8>,
    width: u32,
    height: u32,
    timescale: u32,
    samples: Vec<SequenceSample>,
}

pub(super) fn parse_moov(body: &[u8]) -> Result<Option<Sequence>> {
    let mut r = Reader::new(body);
    let (mut colour, mut alpha) = (None, None);
    while !r.is_empty() {
        let b = next_box(&mut r)?;
        if &b.kind != b"trak" {
            continue;
        }
        let Ok(Some(track)) = parse_trak(b.body) else { continue };
        match &track.handler {
            b"vide" | b"pict" if colour.is_none() => colour = Some(track),
            b"auxv" if alpha.is_none() && &track.codec == b"av01" => alpha = Some(track),
            _ => {}
        }
    }
    let Some(track) = colour else { return Ok(None) };
    let first = track
        .samples
        .first()
        .ok_or(Error::Invalid("empty sample table"))?
        .extent;
    let alpha = alpha
        .filter(|a| a.samples.len() >= track.samples.len())
        .map(|a| AlphaTrack {
            config: a.config,
            samples: a.samples.iter().map(|s| s.extent).collect(),
        });
    Ok(Some(Sequence {
        codec: track.codec,
        config: track.config,
        width: track.width,
        height: track.height,
        sample: first,
        timescale: track.timescale,
        samples: track.samples,
        alpha,
    }))
}

fn find_child(body: &[u8], kind: [u8; 4]) -> Result<Option<&[u8]>> {
    let mut r = Reader::new(body);
    while !r.is_empty() {
        let b = next_box(&mut r)?;
        if b.kind == kind {
            return Ok(Some(b.body));
        }
    }
    Ok(None)
}

fn parse_trak(body: &[u8]) -> Result<Option<Track>> {
    let Some(mdia) = find_child(body, *b"mdia")? else {
        return Ok(None);
    };
    let Some(hdlr) = find_child(mdia, *b"hdlr")? else {
        return Ok(None);
    };
    let (_, _, mut h) = full_box(hdlr)?;
    h.skip(4)?;
    let handler = h.fourcc()?;
    if !matches!(&handler, b"vide" | b"pict" | b"auxv") {
        return Ok(None);
    }
    let timescale = match find_child(mdia, *b"mdhd")? {
        Some(mdhd) => {
            let (version, _, mut r) = full_box(mdhd)?;
            r.skip(if version == 1 { 16 } else { 8 })?;
            r.u32()?
        }
        None => 1000,
    };
    let Some(stbl) = find_child(mdia, *b"minf")?
        .map(|m| find_child(m, *b"stbl"))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let Some(stsd) = find_child(stbl, *b"stsd")? else {
        return Ok(None);
    };
    let (_, _, mut r) = full_box(stsd)?;
    if r.u32()? == 0 {
        return Ok(None);
    }
    let entry = next_box(&mut r)?;
    if !matches!(&entry.kind, b"av01" | b"hvc1" | b"hev1") {
        return Ok(None);
    }
    let mut e = Reader::new(entry.body);
    e.skip(6 + 2 + 16)?;
    let (width, height) = (u32::from(e.u16()?), u32::from(e.u16()?));
    e.skip(4 + 4 + 4 + 2 + 32 + 2 + 2)?;
    let config_kind = if &entry.kind == b"av01" { *b"av1C" } else { *b"hvcC" };
    let Some(config) = find_child(e.rest(), config_kind)? else {
        return Ok(None);
    };

    let sizes = sample_sizes(stbl)?;
    let offsets = sample_offsets(stbl, &sizes)?;
    let durations = sample_durations(stbl, sizes.len())?;
    let samples: Vec<SequenceSample> = offsets
        .into_iter()
        .zip(sizes)
        .zip(durations)
        .map(|((offset, length), duration)| SequenceSample {
            extent: Extent {
                offset,
                length: u64::from(length),
            },
            duration,
        })
        .collect();
    if samples.is_empty() {
        return Err(Error::Invalid("sample table covers no sample"));
    }
    Ok(Some(Track {
        handler,
        codec: entry.kind,
        config: config.to_vec(),
        width,
        height,
        timescale,
        samples,
    }))
}

fn sample_sizes(stbl: &[u8]) -> Result<Vec<u32>> {
    let stsz = find_child(stbl, *b"stsz")?.ok_or(Error::Invalid("missing stsz"))?;
    let (_, _, mut r) = full_box(stsz)?;
    let constant = r.u32()?;
    let count = r.u32()? as usize;
    if count == 0 {
        return Err(Error::Invalid("empty stsz"));
    }
    if count > MAX_SAMPLES || (constant == 0 && count > r.remaining() / 4) {
        return Err(Error::LimitExceeded("sequence samples"));
    }
    (0..count)
        .map(|_| if constant != 0 { Ok(constant) } else { r.u32() })
        .collect()
}

fn chunk_offsets(stbl: &[u8]) -> Result<Vec<u64>> {
    if let Some(stco) = find_child(stbl, *b"stco")? {
        let (_, _, mut r) = full_box(stco)?;
        let count = r.u32()? as usize;
        if count == 0 || count > r.remaining() / 4 {
            return Err(Error::Invalid("stco"));
        }
        return (0..count).map(|_| r.u32().map(u64::from)).collect();
    }
    let co64 = find_child(stbl, *b"co64")?.ok_or(Error::Invalid("missing chunk offsets"))?;
    let (_, _, mut r) = full_box(co64)?;
    let count = r.u32()? as usize;
    if count == 0 || count > r.remaining() / 8 {
        return Err(Error::Invalid("co64"));
    }
    (0..count).map(|_| r.u64()).collect()
}

/// File offset of every sample: chunk offsets plus the sizes of the samples before it in the chunk.
fn sample_offsets(stbl: &[u8], sizes: &[u32]) -> Result<Vec<u64>> {
    let chunks = chunk_offsets(stbl)?;
    // Without `stsc` (not valid, but harmless) every chunk holds the samples that follow until the table ends.
    let table: Vec<(u32, u32)> = match find_child(stbl, *b"stsc")? {
        Some(stsc) => {
            let (_, _, mut r) = full_box(stsc)?;
            let entries = r.u32()? as usize;
            if entries == 0 || entries > r.remaining() / 12 {
                return Err(Error::Invalid("stsc"));
            }
            (0..entries)
                .map(|_| {
                    let first = r.u32()?;
                    let per_chunk = r.u32()?;
                    r.skip(4)?;
                    Ok((first, per_chunk))
                })
                .collect::<Result<_>>()?
        }
        None => vec![(1, u32::MAX)],
    };
    let mut offsets = Vec::with_capacity(sizes.len());
    let mut sample = 0usize;
    let mut runs = table.iter().peekable();
    let mut per_chunk = 0;
    for (index, &chunk_offset) in chunks.iter().enumerate() {
        let number = u32::try_from(index + 1).map_err(|_| Error::Invalid("chunk count"))?;
        while let Some(&(_, samples)) = runs.next_if(|(first, _)| *first <= number) {
            per_chunk = samples;
        }
        let mut offset = chunk_offset;
        for _ in 0..per_chunk {
            let Some(&size) = sizes.get(sample) else {
                return Ok(offsets);
            };
            offsets.push(offset);
            offset = offset
                .checked_add(u64::from(size))
                .ok_or(Error::Invalid("sample offset"))?;
            sample += 1;
        }
    }
    Ok(offsets)
}

fn sample_durations(stbl: &[u8], count: usize) -> Result<Vec<u32>> {
    let mut out = Vec::with_capacity(count);
    if let Some(stts) = find_child(stbl, *b"stts")? {
        let (_, _, mut r) = full_box(stts)?;
        let entries = r.u32()? as usize;
        for _ in 0..entries.min(r.remaining() / 8) {
            let (n, delta) = (r.u32()? as usize, r.u32()?);
            let n = n.min(count - out.len());
            out.extend(core::iter::repeat_n(delta, n));
        }
    }
    out.resize(count, 0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_box(kind: [u8; 4], entries: impl ExactSizeIterator<Item = Vec<u32>>) -> Vec<u8> {
        let mut body = vec![0; 4];
        body.extend((entries.len() as u32).to_be_bytes());
        body.extend(entries.flatten().flat_map(u32::to_be_bytes));
        let mut out = (body.len() as u32 + 8).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    }

    #[test]
    fn samples_follow_the_runs_of_the_chunk_table() {
        let chunks = table_box(*b"stco", [100, 200, 300, 400, 500].map(|at| vec![at]).into_iter());
        let runs = table_box(*b"stsc", [vec![1, 2, 1], vec![3, 1, 1], vec![5, 3, 1]].into_iter());
        let offsets = sample_offsets(&[chunks, runs].concat(), &[10, 20, 30, 40, 50, 60, 70, 80]).unwrap();
        assert_eq!(offsets, [100, 110, 200, 230, 300, 400, 500, 570]);
    }

    #[test]
    fn long_chunk_tables_are_read_once() {
        const ENTRIES: u32 = 300_000;
        let chunks = table_box(*b"stco", (0..ENTRIES as usize).map(|_| vec![0]));
        let runs = table_box(*b"stsc", (0..ENTRIES as usize).map(|_| vec![ENTRIES + 1, 1, 1]));
        assert!(sample_offsets(&[chunks, runs].concat(), &[1]).unwrap().is_empty());
    }
}
