//! Image sequences (`moov`/`trak`): the samples of the first video track whose codec the caller can decode, with their
//! durations, and the samples of an auxiliary alpha track when there is one.

use super::{
    Extent, FourCc,
    boxes::{full_box, next_box},
    properties::{Colr, Property, parse_property},
};
use crate::{
    codecs::heif::{
        error::{Error, Result},
        image::ColorInfo,
        reader::Reader,
    },
    prelude::*,
};

/// Of all tracks of a file: a sample table of a few bytes may stand for any number of samples.
pub(super) const MAX_SAMPLES: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceSample {
    pub extent: Extent,
    /// How long the picture is shown, in units of `Sequence::timescale`.
    pub duration: u32,
}

/// The auxiliary track (`auxv` handler) that holds the alpha plane of a colour track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlphaTrack {
    /// Body of the `av1C`/`hvcC` box of the sample entry.
    pub config: Vec<u8>,
    pub samples: Vec<Extent>,
    /// Position of each sample in the order of presentation.
    pub shown: Vec<u32>,
    /// The colour samples are multiplied by this alpha (`prem` reference of the colour track).
    pub premultiplied: bool,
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
    /// In decoding order.
    pub samples: Vec<SequenceSample>,
    /// Position of each sample in the order of presentation.
    pub shown: Vec<u32>,
    pub alpha: Option<AlphaTrack>,
    /// The `nclx` colour description of the sample entry, which overrides the one of the bitstream.
    pub color: Option<ColorInfo>,
    /// How often the edit list plays the track: 0 for ever, `None` without an edit list.
    pub plays: Option<u32>,
}

struct Track {
    id: u32,
    premultiplied_by: Option<u32>,
    color: Option<ColorInfo>,
    plays: Option<u32>,
    shown: Vec<u32>,
    handler: FourCc,
    codec: FourCc,
    config: Vec<u8>,
    width: u32,
    height: u32,
    timescale: u32,
    samples: Vec<SequenceSample>,
}

/// `samples_left` is what remains of [`MAX_SAMPLES`] for the tracks of this and later boxes.
pub(super) fn parse_moov(body: &[u8], samples_left: &mut usize) -> Result<Option<Sequence>> {
    let mut r = Reader::new(body);
    let (mut colour, mut alpha) = (None, None);
    while !r.is_empty() {
        let b = next_box(&mut r)?;
        if &b.kind != b"trak" {
            continue;
        }
        let Ok(Some(track)) = parse_trak(b.body, samples_left) else {
            continue;
        };
        match &track.handler {
            b"vide" | b"pict" if colour.is_none() => colour = Some(track),
            b"auxv" if alpha.is_none() => alpha = Some(track),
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
        .filter(|a| a.samples.len() >= track.samples.len() && (&a.codec == b"av01") == (&track.codec == b"av01"))
        .map(|a| AlphaTrack {
            premultiplied: track.premultiplied_by == Some(a.id),
            config: a.config,
            shown: a.shown,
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
        color: track.color,
        plays: track.plays,
        shown: track.shown,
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

/// The `tkhd` fields that matter here: track id and duration (`None` when it is not known, as for endless repetition).
fn track_header(trak: &[u8]) -> Result<(u32, Option<u64>)> {
    let tkhd = find_child(trak, *b"tkhd")?.ok_or(Error::Invalid("missing tkhd"))?;
    let (version, _, mut r) = full_box(tkhd)?;
    r.skip(if version == 1 { 16 } else { 8 })?;
    let id = r.u32()?;
    r.skip(4)?;
    let duration = if version == 1 {
        Some(r.u64()?).filter(|&d| d != u64::MAX)
    } else {
        Some(r.u32()?).filter(|&d| d != u32::MAX).map(u64::from)
    };
    Ok((id, duration))
}

/// Plays of a track by its edit list (ISO/IEC 23008-12, 7.6): with the repeat flag the one edit fills the duration of the track.
fn track_plays(trak: &[u8], track_duration: Option<u64>) -> Result<Option<u32>> {
    const REPEAT_EDITS: u32 = 1;
    let Some(elst) = find_child(trak, *b"edts")?
        .map(|edts| find_child(edts, *b"elst"))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let (version, flags, mut r) = full_box(elst)?;
    if flags & REPEAT_EDITS == 0 {
        return Ok(Some(1));
    }
    if r.u32()? != 1 {
        return Err(Error::Unsupported("repeated edit list with several edits"));
    }
    let segment = if version == 1 { r.u64()? } else { u64::from(r.u32()?) };
    let Some(duration) = track_duration else {
        return Ok(Some(0));
    };
    if segment == 0 {
        return Err(Error::Invalid("empty edit"));
    }
    Ok(Some(
        u32::try_from(duration.div_ceil(segment)).unwrap_or(u32::MAX).max(1),
    ))
}

fn premultiplied_by(trak: &[u8]) -> Result<Option<u32>> {
    let reference = find_child(trak, *b"tref")?
        .map(|tref| find_child(tref, *b"prem"))
        .transpose()?
        .flatten();
    reference.map(|ids| Reader::new(ids).u32()).transpose()
}

fn entry_color(boxes: &[u8]) -> Option<ColorInfo> {
    let mut r = Reader::new(boxes);
    while !r.is_empty() {
        let b = next_box(&mut r).ok()?;
        if &b.kind == b"colr"
            && let Property::Colr(Colr::Nclx {
                primaries,
                transfer,
                matrix,
                full_range,
            }) = parse_property(b.kind, b.body)
        {
            return Some(ColorInfo {
                primaries,
                transfer,
                matrix,
                full_range,
            });
        }
    }
    None
}

/// Composition offsets of the samples (`ctts`), `None` when they are shown in decoding order.
fn composition_offsets(stbl: &[u8], count: usize) -> Result<Option<Vec<i32>>> {
    let Some(ctts) = find_child(stbl, *b"ctts")? else {
        return Ok(None);
    };
    let (_, _, mut r) = full_box(ctts)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..r.u32()? {
        if out.len() == count {
            break;
        }
        let (n, offset) = (r.u32()? as usize, r.i32()?);
        let n = n.min(count - out.len());
        out.extend(core::iter::repeat_n(offset, n));
    }
    out.resize(count, 0);
    Ok(Some(out))
}

/// The position of every sample in the order of presentation; their durations become the time until the next one is shown.
fn presentation_order(samples: &mut [SequenceSample], offsets: Option<&[i32]>) -> Vec<u32> {
    let mut shown: Vec<u32> = (0..samples.len() as u32).collect();
    let Some(offsets) = offsets else { return shown };
    let mut decoded_at = 0i64;
    let mut times = Vec::with_capacity(samples.len());
    for (index, (sample, &offset)) in samples.iter().zip(offsets).enumerate() {
        times.push((decoded_at + i64::from(offset), index));
        decoded_at += i64::from(sample.duration);
    }
    times.sort_unstable();
    for (position, &(time, index)) in times.iter().enumerate() {
        shown[index] = position as u32;
        if let Some(&(next, _)) = times.get(position + 1) {
            samples[index].duration = u32::try_from(next - time).unwrap_or(u32::MAX);
        }
    }
    shown
}

fn parse_trak(body: &[u8], samples_left: &mut usize) -> Result<Option<Track>> {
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
    let entry_boxes = e.rest();
    let Some(config) = find_child(entry_boxes, config_kind)? else {
        return Ok(None);
    };
    let (id, duration) = track_header(body).unwrap_or((0, None));

    let sizes = sample_sizes(stbl, samples_left)?;
    let offsets = sample_offsets(stbl, &sizes)?;
    let durations = sample_durations(stbl, sizes.len())?;
    let mut samples: Vec<SequenceSample> = offsets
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
    let composition = composition_offsets(stbl, samples.len())?;
    let shown = presentation_order(&mut samples, composition.as_deref());
    Ok(Some(Track {
        id,
        premultiplied_by: premultiplied_by(body).ok().flatten(),
        color: entry_color(entry_boxes),
        plays: track_plays(body, duration).ok().flatten(),
        shown,
        handler,
        codec: entry.kind,
        config: config.to_vec(),
        width,
        height,
        timescale,
        samples,
    }))
}

fn sample_sizes(stbl: &[u8], samples_left: &mut usize) -> Result<Vec<u32>> {
    let stsz = find_child(stbl, *b"stsz")?.ok_or(Error::Invalid("missing stsz"))?;
    let (_, _, mut r) = full_box(stsz)?;
    let constant = r.u32()?;
    let count = r.u32()? as usize;
    if count == 0 {
        return Err(Error::Invalid("empty stsz"));
    }
    if constant == 0 && count > r.remaining() / 4 {
        return Err(Error::Invalid("stsz"));
    }
    *samples_left = samples_left
        .checked_sub(count)
        .ok_or(Error::LimitExceeded("sequence samples"))?;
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
    fn composition_offsets_give_the_order_and_the_time_of_presentation() {
        // Decoded as I P B, shown as I B P, the B picture for 20 and the others for 10 units.
        let offsets = table_box(*b"ctts", [vec![1, 10], vec![1, 30], vec![1, 0]].into_iter());
        let extent = Extent { offset: 0, length: 1 };
        let mut samples = vec![SequenceSample { extent, duration: 10 }; 3];
        let offsets = composition_offsets(&offsets, 3).unwrap();
        assert_eq!(presentation_order(&mut samples, offsets.as_deref()), [0, 2, 1]);
        assert_eq!(samples.iter().map(|s| s.duration).collect::<Vec<_>>(), [10, 10, 20]);
    }

    #[test]
    fn the_samples_of_all_tracks_count_together() {
        // version and flags, a size of 1 for every sample, their number
        let constant = |count: u8| [&[0, 0, 0, 20], b"stsz", &[0; 7][..], &[1, 0, 0, 0, count]].concat();
        let mut left = 10;
        assert_eq!(sample_sizes(&constant(6), &mut left).unwrap(), [1; 6]);
        sample_sizes(&constant(5), &mut left).unwrap_err();
        assert_eq!(sample_sizes(&constant(4), &mut left).unwrap(), [1; 4]);
    }

    #[test]
    fn long_chunk_tables_are_read_once() {
        const ENTRIES: u32 = 300_000;
        let chunks = table_box(*b"stco", (0..ENTRIES as usize).map(|_| vec![0]));
        let runs = table_box(*b"stsc", (0..ENTRIES as usize).map(|_| vec![ENTRIES + 1, 1, 1]));
        assert!(sample_offsets(&[chunks, runs].concat(), &[1]).unwrap().is_empty());
    }
}
