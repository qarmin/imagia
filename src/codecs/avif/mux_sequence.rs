//! AVIF image sequence writer: a colour track and an optional alpha track (ISO/IEC 23008-12, 7), and the first frame as a still picture in `meta`.

use super::mux::{ALPHA_URN, AV1, Animation, Av1Track, BOX_HEADER, colr, first_frame_meta};
use crate::codecs::heif::write::{boxed, full_box};

const COLOR_TRACK: u32 = 1;
const ALPHA_TRACK: u32 = 2;
const TICKS_PER_SECOND: u32 = 1000;
/// The duration of a track that repeats for ever.
const ENDLESS: u64 = u64::MAX;
const FIXED_ONE: u32 = 0x0001_0000;
const MATRIX: [u32; 9] = [FIXED_ONE, 0, 0, 0, FIXED_ONE, 0, 0, 0, 0x4000_0000];
const LANGUAGE_UNDETERMINED: u16 = 0x55C4;
const DPI_72: u32 = 72 << 16;
const DEPTH_24: u16 = 24;
const COMPRESSOR_NAME_LEN: usize = 32;
/// `CodingConstraintsBox`: pictures refer to others, intra prediction is used, any number of references.
const CODING_CONSTRAINTS: [u8; 4] = [0b0111_1100, 0, 0, 0];
const TRACK_ENABLED: u32 = 1;
const REPEAT_EDITS: u32 = 1;
const DATA_IN_THIS_FILE: u32 = 1;

fn versioned_box(kind: [u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let head = (u32::from(version) << 24) | flags;
    boxed(kind, &[&head.to_be_bytes(), body].concat())
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// Creation and modification time of a version 1 header, both unknown.
const NO_TIMES: [u8; 16] = [0; 16];

struct Track<'a> {
    id: u32,
    handler: [u8; 4],
    /// `auxl` or `prem` and the track it names.
    reference: Option<([u8; 4], u32)>,
    coded: &'a Av1Track,
    /// Boxes of the sample entry after `av1C`.
    entry_boxes: Vec<u8>,
}

struct Timing<'a> {
    durations: &'a [u32],
    /// One pass through the frames.
    once: u64,
    /// All repetitions.
    whole: u64,
    repeats: bool,
}

fn movie_header(timing: &Timing, next_track: u32) -> Vec<u8> {
    let mut body = NO_TIMES.to_vec();
    body.extend(TICKS_PER_SECOND.to_be_bytes());
    body.extend(timing.whole.to_be_bytes());
    // rate 1.0, volume 1.0, reserved
    body.extend(words(&[FIXED_ONE, 0x0100_0000, 0, 0]));
    body.extend(words(&MATRIX));
    body.extend([0; 24]);
    body.extend(next_track.to_be_bytes());
    versioned_box(*b"mvhd", 1, 0, &body)
}

fn track_header(id: u32, timing: &Timing, (width, height): (u16, u16)) -> Vec<u8> {
    let mut body = NO_TIMES.to_vec();
    body.extend(words(&[id, 0]));
    body.extend(timing.whole.to_be_bytes());
    // reserved, layer, alternate group, volume, reserved
    body.extend([0; 16]);
    body.extend(words(&MATRIX));
    body.extend(words(&[u32::from(width) << 16, u32::from(height) << 16]));
    versioned_box(*b"tkhd", 1, TRACK_ENABLED, &body)
}

fn edit_list(timing: &Timing) -> Vec<u8> {
    let mut body = 1u32.to_be_bytes().to_vec();
    body.extend(timing.once.to_be_bytes());
    // from the start of the media, at rate 1.0
    body.extend(0u64.to_be_bytes());
    body.extend(FIXED_ONE.to_be_bytes());
    let flags = if timing.repeats { REPEAT_EDITS } else { 0 };
    boxed(*b"edts", &versioned_box(*b"elst", 1, flags, &body))
}

fn sample_description(track: &Track, (width, height): (u16, u16)) -> Vec<u8> {
    let mut entry = vec![0, 0, 0, 0, 0, 0, 0, 1];
    entry.extend([0; 16]);
    entry.extend(width.to_be_bytes());
    entry.extend(height.to_be_bytes());
    entry.extend(words(&[DPI_72, DPI_72, 0]));
    entry.extend(1u16.to_be_bytes());
    entry.extend([0; COMPRESSOR_NAME_LEN]);
    entry.extend(DEPTH_24.to_be_bytes());
    entry.extend((-1i16).to_be_bytes());
    entry.extend(boxed(*b"av1C", &track.coded.config));
    entry.extend(&track.entry_boxes);
    let mut body = 1u32.to_be_bytes().to_vec();
    body.extend(boxed(AV1, &entry));
    full_box(*b"stsd", &body)
}

/// Runs of equal durations.
fn time_to_sample(durations: &[u32]) -> Vec<u8> {
    let runs: Vec<[u32; 2]> = durations
        .chunk_by(|a, b| a == b)
        .map(|run| [run.len() as u32, run[0]])
        .collect();
    let mut body = (runs.len() as u32).to_be_bytes().to_vec();
    body.extend(words(runs.as_flattened()));
    full_box(*b"stts", &body)
}

/// All samples of the track are one chunk at `offset`.
fn sample_table(track: &Track, timing: &Timing, size: (u16, u16), offset: u32) -> Vec<u8> {
    let samples = &track.coded.samples;
    let count = samples.len() as u32;
    let mut sizes = vec![0, count];
    sizes.extend(samples.iter().map(|sample| sample.payload.len() as u32));
    let keys: Vec<u32> = (1..)
        .zip(samples)
        .filter(|(_, sample)| sample.key)
        .map(|(number, _)| number)
        .collect();

    let mut body = sample_description(track, size);
    body.extend(time_to_sample(timing.durations));
    if keys.len() < samples.len() {
        let mut listed = vec![keys.len() as u32];
        listed.extend(keys);
        body.extend(full_box(*b"stss", &words(&listed)));
    }
    body.extend(full_box(*b"stsc", &words(&[1, 1, count, 1])));
    body.extend(full_box(*b"stsz", &words(&sizes)));
    body.extend(full_box(*b"stco", &words(&[1, offset])));
    boxed(*b"stbl", &body)
}

fn track_box(track: &Track, timing: &Timing, size: (u16, u16), offset: u32) -> Vec<u8> {
    let mut media_header = NO_TIMES.to_vec();
    media_header.extend(TICKS_PER_SECOND.to_be_bytes());
    media_header.extend(timing.once.to_be_bytes());
    media_header.extend(LANGUAGE_UNDETERMINED.to_be_bytes());
    media_header.extend([0; 2]);
    let mut handler = vec![0; 4];
    handler.extend(track.handler);
    // reserved and an empty name
    handler.extend([0; 13]);
    let data_reference = [words(&[1]), versioned_box(*b"url ", 0, DATA_IN_THIS_FILE, &[])].concat();
    let media_information = [
        versioned_box(*b"vmhd", 0, 1, &[0; 8]),
        boxed(*b"dinf", &full_box(*b"dref", &data_reference)),
        sample_table(track, timing, size, offset),
    ]
    .concat();
    let media = [
        versioned_box(*b"mdhd", 1, 0, &media_header),
        full_box(*b"hdlr", &handler),
        boxed(*b"minf", &media_information),
    ]
    .concat();

    let mut body = track_header(track.id, timing, size);
    if let Some((kind, target)) = track.reference {
        body.extend(boxed(*b"tref", &boxed(kind, &target.to_be_bytes())));
    }
    body.extend(edit_list(timing));
    body.extend(boxed(*b"mdia", &media));
    boxed(*b"trak", &body)
}

/// `None` when a side or the file does not fit its field.
pub(super) fn write(animation: &Animation) -> Option<Vec<u8>> {
    let size = (
        u16::try_from(animation.size.0).ok()?,
        u16::try_from(animation.size.1).ok()?,
    );
    let once: u64 = animation.durations_ms.iter().map(|&d| u64::from(d)).sum();
    let timing = Timing {
        durations: animation.durations_ms,
        once,
        whole: match animation.plays {
            0 => ENDLESS,
            plays => once * u64::from(plays),
        },
        repeats: animation.plays != 1,
    };
    let constraints = full_box(*b"ccst", &CODING_CONSTRAINTS);
    let mut tracks = vec![Track {
        id: COLOR_TRACK,
        handler: *b"pict",
        reference: animation
            .alpha
            .filter(|_| animation.premultiplied)
            .map(|_| (*b"prem", ALPHA_TRACK)),
        coded: animation.color,
        entry_boxes: [colr(), constraints.clone()].concat(),
    }];
    tracks.extend(animation.alpha.map(|alpha| Track {
        id: ALPHA_TRACK,
        handler: *b"auxv",
        reference: Some((*b"auxl", COLOR_TRACK)),
        coded: alpha,
        entry_boxes: [constraints, full_box(*b"auxi", ALPHA_URN)].concat(),
    }));

    let payload_len = |track: &Av1Track| track.samples.iter().map(|sample| sample.payload.len()).sum::<usize>();
    let color_len = payload_len(animation.color);
    let data_len = color_len + animation.alpha.map_or(0, payload_len);
    let ftyp = boxed(*b"ftyp", b"avis\0\0\0\0avisavifmsf1iso8mif1miaf");
    let headers = |offsets: [u32; 2]| {
        let mut movie = movie_header(&timing, tracks.len() as u32 + 1);
        for (track, offset) in tracks.iter().zip(offsets) {
            movie.extend(track_box(track, &timing, size, offset));
        }
        [first_frame_meta(animation, offsets), boxed(*b"moov", &movie)].concat()
    };
    let data_start = ftyp.len() + headers([0; 2]).len() + BOX_HEADER;
    u32::try_from(data_start as u64 + data_len as u64).ok()?;

    let mut out = ftyp;
    out.extend(headers([data_start as u32, (data_start + color_len) as u32]));
    out.reserve(BOX_HEADER + data_len);
    out.extend(((BOX_HEADER + data_len) as u32).to_be_bytes());
    out.extend(b"mdat");
    for sample in tracks.iter().flat_map(|track| &track.coded.samples) {
        out.extend(&sample.payload);
    }
    Some(out)
}
