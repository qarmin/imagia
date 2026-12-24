//! The clean-room raw decoder on DNG files built here (one per sample coding) and on the files our own DNG encoder writes.
//! Real-camera files are checked against `LibRaw` and rawler by `scripts/verify_raw_libraw.py`.
#![cfg(feature = "raw")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{
    ColorType, Decode, Encode, Format, Image,
    raw::{self, Tone},
};

pub(crate) struct Tag {
    tag: u16,
    kind: u16,
    count: u32,
    pub(crate) data: Vec<u8>,
}

pub(crate) fn shorts(tag: u16, v: &[u16]) -> Tag {
    Tag {
        tag,
        kind: 3,
        count: v.len() as u32,
        data: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

pub(crate) fn longs(tag: u16, v: &[u32]) -> Tag {
    Tag {
        tag,
        kind: 4,
        count: v.len() as u32,
        data: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

fn bytes(tag: u16, v: &[u8]) -> Tag {
    Tag {
        tag,
        kind: 1,
        count: v.len() as u32,
        data: v.to_vec(),
    }
}

fn srationals(tag: u16, v: &[f64]) -> Tag {
    Tag {
        tag,
        kind: 10,
        count: v.len() as u32,
        data: v
            .iter()
            .flat_map(|x| [((x * 10000.0).round() as i32).to_le_bytes(), 10000_i32.to_le_bytes()])
            .flatten()
            .collect(),
    }
}

/// How the chunks of the test image are laid out and coded.
struct Layout {
    width: u32,
    height: u32,
    bits: u16,
    compression: u16,
    predictor: u16,
    /// Rows per strip, or the tile size when `tiled`.
    chunk: (u32, u32),
    tiled: bool,
}

/// A little-endian single-IFD DNG with an RGGB mosaic; `chunks` are the already coded strips or tiles.
fn build_dng(layout: &Layout, chunks: &[Vec<u8>], extra: Vec<Tag>) -> Vec<u8> {
    let mut tags = vec![
        longs(254, &[0]),
        longs(256, &[layout.width]),
        longs(257, &[layout.height]),
        shorts(258, &[layout.bits]),
        shorts(259, &[layout.compression]),
        shorts(262, &[32803]),
        shorts(274, &[1]),
        shorts(277, &[1]),
        shorts(284, &[1]),
        shorts(317, &[layout.predictor]),
        shorts(33421, &[2, 2]),
        bytes(33422, &[0, 1, 1, 2]),
        bytes(50706, &[1, 4, 0, 0]),
        longs(50717, &[u32::MAX >> (32 - u32::from(layout.bits).min(32))]),
        srationals(50721, &[0.6, -0.1, -0.1, -0.3, 1.1, 0.2, -0.1, 0.2, 0.6]),
        shorts(50778, &[21]),
        srationals(50728, &[0.5, 1.0, 0.6]),
    ];
    if layout.tiled {
        tags.push(longs(322, &[layout.chunk.0]));
        tags.push(longs(323, &[layout.chunk.1]));
        tags.push(longs(324, &vec![0; chunks.len()]));
        tags.push(longs(325, &chunks.iter().map(|c| c.len() as u32).collect::<Vec<_>>()));
    } else {
        tags.push(longs(278, &[layout.chunk.1]));
        tags.push(longs(273, &vec![0; chunks.len()]));
        tags.push(longs(279, &chunks.iter().map(|c| c.len() as u32).collect::<Vec<_>>()));
    }
    tags.retain(|t| !extra.iter().any(|e| e.tag == t.tag));
    tags.extend(extra);
    tags.sort_by_key(|t| t.tag);
    let ifd_len = 2 + 12 * tags.len() + 4;
    let mut data_at = 8 + ifd_len;
    let mut values_at = Vec::new();
    for t in &tags {
        values_at.push(data_at);
        if t.data.len() > 4 {
            data_at += t.data.len() + t.data.len() % 2;
        }
    }
    let mut chunk_at = Vec::new();
    for c in chunks {
        chunk_at.push(data_at as u32);
        data_at += c.len();
    }
    let offsets: Vec<u8> = chunk_at.iter().flat_map(|o| o.to_le_bytes()).collect();
    for t in &mut tags {
        if t.tag == 273 || t.tag == 324 {
            t.data.clone_from(&offsets);
        }
    }
    let mut out = b"II*\0".to_vec();
    out.extend(8_u32.to_le_bytes());
    out.extend((tags.len() as u16).to_le_bytes());
    for (t, &at) in tags.iter().zip(&values_at) {
        out.extend(t.tag.to_le_bytes());
        out.extend(t.kind.to_le_bytes());
        out.extend(t.count.to_le_bytes());
        if t.data.len() <= 4 {
            let mut field = t.data.clone();
            field.resize(4, 0);
            out.extend(field);
        } else {
            out.extend((at as u32).to_le_bytes());
        }
    }
    out.extend(0_u32.to_le_bytes());
    for t in &tags {
        if t.data.len() > 4 {
            out.extend(&t.data);
            if t.data.len() % 2 == 1 {
                out.push(0);
            }
        }
    }
    for c in chunks {
        out.extend(c);
    }
    save_seed(&out);
    out
}

/// With `IMAGIA_SAVE_SEEDS` set, the built files go to `tmp/test_out/raw_own_seeds/` as fuzzer seeds (`just fuzz-seeds`).
pub(crate) fn save_seed(file: &[u8]) {
    if std::env::var_os("IMAGIA_SAVE_SEEDS").is_none() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/raw_own_seeds");
    std::fs::create_dir_all(&dir).unwrap();
    let hash = file.iter().fold(0_u64, |h, &b| {
        h.wrapping_mul(1_099_511_628_211).wrapping_add(u64::from(b))
    });
    std::fs::write(dir.join(format!("{hash:016x}.dng")), file).unwrap();
}

fn test_samples(width: u32, height: u32, bits: u16) -> Vec<u16> {
    let max = (1_u32 << bits) - 1;
    (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            ((x * 37 + y * 101 + (x * y) % 17 * 13) % (max + 1)) as u16
        })
        .collect()
}

pub(crate) fn pack_bits(samples: &[u16], bits: u32, row_len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for row in samples.chunks(row_len) {
        let (mut acc, mut have) = (0_u32, 0);
        for &s in row {
            acc = (acc << bits) | u32::from(s);
            have += bits;
            while have >= 8 {
                have -= 8;
                out.push((acc >> have) as u8);
            }
            acc &= (1 << have) - 1;
        }
        if have > 0 {
            out.push((acc << (8 - have)) as u8);
        }
    }
    out
}

#[test]
fn packed_twelve_bit_strips_decode_exactly() {
    let (w, h) = (30, 22);
    let samples = test_samples(w, h, 12);
    let layout = Layout {
        width: w,
        height: h,
        bits: 12,
        compression: 1,
        predictor: 1,
        chunk: (w, 8),
        tiled: false,
    };
    let chunks: Vec<Vec<u8>> = samples
        .chunks((w * 8) as usize)
        .map(|rows| pack_bits(rows, 12, w as usize))
        .collect();
    let extra = vec![
        longs(50714, &[64]),
        longs(50829, &[2, 2, h - 2, w - 2]),
        longs(50719, &[1, 1]),
        longs(50720, &[w - 6, h - 6]),
    ];
    let file = build_dng(&layout, &chunks, extra);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.samples, samples);
    assert_eq!((mosaic.width, mosaic.height, mosaic.planes, mosaic.bits), (w, h, 1, 12));
    assert_eq!(mosaic.black, [64.0]);
    assert_eq!(mosaic.white, [4095.0]);
    assert_eq!(mosaic.active_area, [2, 2, h - 2, w - 2]);
    assert_eq!(mosaic.crop, [1, 1, w - 6, h - 6]);
    let cfa = mosaic.cfa.clone().unwrap();
    assert_eq!((cfa.rows, cfa.cols, cfa.pattern), (2, 2, vec![0, 1, 1, 2]));
    let image = mosaic.develop(Tone::Srgb).unwrap();
    assert_eq!((image.width(), image.height(), image.bits()), (w - 6, h - 6, 16));
}

#[test]
fn sixteen_bit_samples_use_the_byte_order_of_the_file() {
    let (w, h) = (9, 5);
    let samples = test_samples(w, h, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = build_dng(&layout, &[data], Vec::new());
    assert_eq!(raw::decode_mosaic(&file).unwrap().samples, samples);
}

#[test]
fn tiles_with_lossless_jpeg_and_padding_decode_exactly() {
    let (w, h, t) = (50, 38, 32);
    let samples = test_samples(w, h, 14);
    let mut tiles = Vec::new();
    for ty in 0..h.div_ceil(t) {
        for tx in 0..w.div_ceil(t) {
            let mut tile = vec![0_u16; (t * t) as usize];
            for y in 0..t.min(h - ty * t) {
                for x in 0..t.min(w - tx * t) {
                    tile[(y * t + x) as usize] = samples[((ty * t + y) * w + tx * t + x) as usize];
                }
            }
            let image = Image::from_u16(t, t, 14, ColorType::Gray, tile).unwrap();
            tiles.push(image.encode(Encode::JPEG_LOSSLESS_SV1).unwrap());
        }
    }
    let layout = Layout {
        width: w,
        height: h,
        bits: 14,
        compression: 7,
        predictor: 1,
        chunk: (t, t),
        tiled: true,
    };
    let file = build_dng(&layout, &tiles, Vec::new());
    assert_eq!(raw::decode_mosaic(&file).unwrap().samples, samples);
}

#[test]
fn lossless_jpeg_with_a_different_shape_than_the_tile_is_accepted() {
    // a 12x8 tile stored as a 4x8 JPEG with three components: only the sample count has to match (DNG 1.7.1, chapter 3)
    let samples = test_samples(12, 8, 12);
    let jpeg = Image::from_u16(4, 8, 12, ColorType::Rgb, samples.clone())
        .unwrap()
        .encode(Encode::JPEG_LOSSLESS_SV1)
        .unwrap();
    let layout = Layout {
        width: 12,
        height: 8,
        bits: 12,
        compression: 7,
        predictor: 1,
        chunk: (12, 8),
        tiled: false,
    };
    let file = build_dng(&layout, &[jpeg], Vec::new());
    assert_eq!(raw::decode_mosaic(&file).unwrap().samples, samples);
}

#[test]
fn deflate_with_the_horizontal_predictor_decodes_exactly() {
    let (w, h) = (24, 10);
    let samples = test_samples(w, h, 16);
    let mut deltas = samples.clone();
    for row in deltas.chunks_mut(w as usize) {
        for i in (1..row.len()).rev() {
            row[i] = row[i].wrapping_sub(row[i - 1]);
        }
    }
    let raw_bytes: Vec<u8> = deltas.iter().flat_map(|s| s.to_le_bytes()).collect();
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 8,
        predictor: 2,
        chunk: (w, h),
        tiled: false,
    };
    let file = build_dng(
        &layout,
        &[miniz_oxide::deflate::compress_to_vec_zlib(&raw_bytes, 6)],
        Vec::new(),
    );
    assert_eq!(raw::decode_mosaic(&file).unwrap().samples, samples);
}

fn wide_layout(w: u32, h: u32, bits: u16, compression: u16, predictor: u16) -> Layout {
    Layout {
        width: w,
        height: h,
        bits,
        compression,
        predictor,
        chunk: (w, h),
        tiled: false,
    }
}

/// Forward floating point predictor of DNG: byte planes (most significant first) and byte differences with `step`.
fn float_predict(samples: &[u32], bytes: usize, step: usize) -> Vec<u8> {
    let mut planes: Vec<u8> = (0..bytes)
        .flat_map(|k| samples.iter().map(move |s| (s >> (8 * (bytes - 1 - k))) as u8))
        .collect();
    for i in (step..planes.len()).rev() {
        planes[i] = planes[i].wrapping_sub(planes[i - step]);
    }
    planes
}

fn f32_ramp(w: u32, h: u32) -> Vec<f32> {
    (0..w * h)
        .map(|i| (i % w) as f32 / w as f32 * 0.5 + (i / w) as f32 / h as f32 * 0.5)
        .collect()
}

#[test]
fn float_samples_with_the_floating_point_predictor_are_scaled_to_sixteen_bits() {
    let (w, h) = (16, 8);
    let values = f32_ramp(w, h);
    for (predictor, factor) in [(3, 1), (34894, 2), (34895, 4)] {
        let mut bytes = Vec::new();
        for row in values.chunks(w as usize) {
            let bits: Vec<u32> = row.iter().map(|v| v.to_bits()).collect();
            bytes.extend(float_predict(&bits, 4, factor));
        }
        let file = build_dng(
            &wide_layout(w, h, 32, 8, predictor),
            &[miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 6)],
            vec![shorts(339, &[3]), srationals(50717, &[1.0])],
        );
        let mosaic = raw::decode_mosaic(&file).unwrap();
        assert_eq!(mosaic.bits, 16);
        assert_eq!(mosaic.white, [65535.0]);
        let expected: Vec<u16> = values.iter().map(|v| (v * 65535.0).round() as u16).collect();
        assert_eq!(mosaic.samples, expected, "predictor {predictor}");
    }
}

#[test]
fn uncompressed_half_floats_follow_the_white_level() {
    let (w, h) = (8, 4);
    let halves: Vec<u16> = (0..w * h).map(|i| (0x3800 + i * 8) as u16).collect();
    let data: Vec<u8> = halves.iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = build_dng(
        &wide_layout(w, h, 16, 1, 1),
        &[data],
        vec![shorts(339, &[3]), srationals(50717, &[2.0])],
    );
    let mosaic = raw::decode_mosaic(&file).unwrap();
    for (&h, &got) in halves.iter().zip(&mosaic.samples) {
        let (exp, mant) = (i32::from((h >> 10) & 31), f64::from(h & 0x3FF));
        let value = (1.0 + mant / 1024.0) * 2f64.powi(exp - 15);
        assert_eq!(got, (value / 2.0 * 65535.0).round() as u16);
    }
}

#[test]
fn thirty_two_bit_integers_are_scaled_by_the_default_white_level() {
    let (w, h) = (8, 4);
    let values: Vec<u32> = (0..w * h).map(|i: u32| i.wrapping_mul(0x0800_0001)).collect();
    let mut deltas = values.clone();
    for row in deltas.chunks_mut(w as usize) {
        for i in (1..row.len()).rev() {
            row[i] = row[i].wrapping_sub(row[i - 1]);
        }
    }
    let data: Vec<u8> = deltas.iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = build_dng(
        &wide_layout(w, h, 32, 8, 2),
        &[miniz_oxide::deflate::compress_to_vec_zlib(&data, 6)],
        vec![longs(50717, &[])],
    );
    let mosaic = raw::decode_mosaic(&file).unwrap();
    let expected: Vec<u16> = values
        .iter()
        .map(|&v| (f64::from(v) * 65535.0 / f64::from(u32::MAX)).round() as u16)
        .collect();
    assert_eq!(mosaic.samples, expected);
    assert_eq!(mosaic.white, [65535.0]);
}

#[test]
fn linearization_table_is_applied_to_the_samples() {
    let (w, h) = (6, 4);
    let layout = Layout {
        width: w,
        height: h,
        bits: 8,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let table: Vec<u16> = (0..256).map(|v| v * 4).collect();
    let data: Vec<u8> = (0..w * h).map(|i| (i * 9) as u8).collect();
    let file = build_dng(&layout, std::slice::from_ref(&data), vec![shorts(50712, &table)]);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(
        mosaic.samples,
        data.iter().map(|&v| u16::from(v) * 4).collect::<Vec<_>>()
    );
}

#[test]
fn developed_picture_follows_the_white_balance_and_levels() {
    let (w, h) = (16, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 12,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    // a neutral scene: every site holds the as-shot neutral (0.5, 1.0, 0.6) of its colour at 75% of the range
    let level = |colour: u8| -> u16 { (64.0 + 0.75 * 4031.0 * [0.5, 1.0, 0.6][usize::from(colour)]) as u16 };
    let pattern = [0, 1, 1, 2];
    let samples: Vec<u16> = (0..w * h)
        .map(|i| level(pattern[(((i / w) % 2) * 2 + (i % w) % 2) as usize]))
        .collect();
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let layout = Layout { bits: 16, ..layout };
    let file = build_dng(&layout, &[data], vec![longs(50714, &[64]), longs(50717, &[4095])]);
    let image = raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap();
    let px = image.samples_u16();
    let centre = ((h / 2 * w + w / 2) * 3) as usize;
    let (r, g, b) = (
        f64::from(px[centre]),
        f64::from(px[centre + 1]),
        f64::from(px[centre + 2]),
    );
    assert!(
        (r - g).abs() / g < 0.03 && (b - g).abs() / g < 0.03,
        "not neutral: {r} {g} {b}"
    );
    assert!(g > 0.5 * 65535.0, "too dark: {g}");
}

#[test]
fn adjusted_development_applies_exposure_and_tone_map() {
    use imagia::ops::ToneMap;
    let image = Image::from_u8(32, 24, ColorType::Rgb, vec![60; 32 * 24 * 3]).unwrap();
    let mosaic = raw::decode_mosaic(&image.encode(Encode::Dng).unwrap()).unwrap();
    let plain = mosaic.develop(Tone::Srgb).unwrap();
    let same = mosaic.develop_adjusted(raw::Adjust::default()).unwrap();
    let centre = (12 * 32 + 16) * 3;
    let (a, b) = (
        i32::from(plain.samples_u16()[centre]),
        i32::from(same.samples_u16()[centre]),
    );
    assert!((a - b).abs() <= 2, "{a} {b}");
    let brighter = mosaic
        .develop_adjusted(raw::Adjust {
            exposure_stops: 1.0,
            tone_map: Some(ToneMap::Aces),
        })
        .unwrap();
    assert!(brighter.samples_u16()[centre] > plain.samples_u16()[centre]);
    mosaic
        .develop_adjusted(raw::Adjust {
            exposure_stops: f32::NAN,
            tone_map: None,
        })
        .unwrap_err();
}

#[test]
fn dng_written_by_our_encoder_reads_back_through_both_entry_points() {
    let (w, h) = (32u32, 24u32);
    let image = Image::from_u8(w, h, ColorType::Rgb, vec![140; (w * h * 3) as usize]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    assert_eq!(raw::detect(&bytes), Some(raw::Maker::Dng));
    let mosaic = raw::decode_mosaic(&bytes).unwrap();
    assert_eq!((mosaic.width, mosaic.height), (w, h));
    let through_decode = Decode::new(&bytes).format(Format::Raw).run().unwrap();
    assert_eq!(through_decode, mosaic.develop(Tone::Srgb).unwrap());
    let auto = Decode::new(&bytes).format(Format::Raw).run().unwrap();
    assert_eq!(auto, through_decode, "Auto takes the own decoder for DNG");
    let mean = through_decode.samples_u16().iter().map(|&v| u64::from(v)).sum::<u64>() / u64::from(w * h * 3);
    assert!(mean > 8000 && mean < 60000, "mean {mean}");
}

#[test]
fn other_makers_are_named_and_reported_as_unsupported() {
    let err = raw::decode_mosaic(b"\0\0\0\x18ftypcrx \0\0\0\0").unwrap_err();
    assert!(err.to_string().contains("Canon CR3"), "{err}");
    raw::decode_mosaic(b"FUJIFILMCCD-RAW 0201FF383501").unwrap_err();
    raw::decode_mosaic(b"hello").unwrap_err();
}

#[test]
fn damaged_dng_files_never_panic() {
    let image = Image::from_u8(24, 16, ColorType::Rgb, vec![90; 24 * 16 * 3]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    for cut in (0..bytes.len()).step_by(7) {
        let _ = raw::decode_mosaic(&bytes[..cut]);
    }
    for at in (0..400.min(bytes.len())).step_by(3) {
        for value in [0_u8, 0xFF, 0x80] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            if let Ok(m) = raw::decode_mosaic(&damaged) {
                let _ = m.develop(Tone::Linear);
            }
        }
    }
}

#[test]
fn lossless_jpeg_claiming_a_huge_frame_is_rejected_before_allocating() {
    let mut jpeg = Image::from_u16(4, 8, 12, ColorType::Gray, test_samples(4, 8, 12))
        .unwrap()
        .encode(Encode::JPEG_LOSSLESS_SV1)
        .unwrap();
    let sof = jpeg.windows(2).position(|w| w == [0xFF, 0xC3]).unwrap();
    jpeg[sof + 7..sof + 9].copy_from_slice(&[0xFF, 0xFF]);
    jpeg[sof + 5..sof + 7].copy_from_slice(&[0xFF, 0xFF]);
    let layout = Layout {
        width: 4,
        height: 8,
        bits: 12,
        compression: 7,
        predictor: 1,
        chunk: (4, 8),
        tiled: false,
    };
    let started = std::time::Instant::now();
    raw::decode_mosaic(&build_dng(&layout, &[jpeg], Vec::new())).unwrap_err();
    assert!(started.elapsed().as_secs() < 60);
}

/// A little-endian TIFF with one directory; `prefix` replaces the start of the 8-byte header area (CR2 adds 8 more
/// bytes), `StripOffsets` (273) or `TileOffsets` (324) is pointed at `payload`, and `MakerNote` (37500) bytes are placed as given.
pub(crate) fn build_tiff(header: &[u8], mut tags: Vec<Tag>, payload: &[u8]) -> Vec<u8> {
    tags.sort_by_key(|t| t.tag);
    let ifd_at = header.len();
    let ifd_len = 2 + 12 * tags.len() + 4;
    let mut data_at = ifd_at + ifd_len;
    let mut values_at = Vec::new();
    for t in &tags {
        values_at.push(data_at);
        if t.data.len() > 4 {
            data_at += t.data.len() + t.data.len() % 2;
        }
    }
    let payload_at = data_at as u32;
    for t in &mut tags {
        if t.tag == 273 || t.tag == 324 {
            t.data = payload_at.to_le_bytes().to_vec();
        }
    }
    let mut out = header.to_vec();
    out[4..8].copy_from_slice(&(ifd_at as u32).to_le_bytes());
    out.extend((tags.len() as u16).to_le_bytes());
    for (t, &at) in tags.iter().zip(&values_at) {
        out.extend(t.tag.to_le_bytes());
        out.extend(t.kind.to_le_bytes());
        out.extend(t.count.to_le_bytes());
        if t.data.len() <= 4 {
            let mut field = t.data.clone();
            field.resize(4, 0);
            out.extend(field);
        } else {
            out.extend((at as u32).to_le_bytes());
        }
    }
    out.extend(0_u32.to_le_bytes());
    for t in &tags {
        if t.data.len() > 4 {
            out.extend(&t.data);
            if t.data.len() % 2 == 1 {
                out.push(0);
            }
        }
    }
    assert_eq!(out.len(), payload_at as usize);
    out.extend(payload);
    save_seed(&out);
    out
}

pub(crate) fn ascii(tag: u16, text: &str) -> Tag {
    let mut data = text.as_bytes().to_vec();
    data.push(0);
    Tag {
        tag,
        kind: 2,
        count: data.len() as u32,
        data,
    }
}

pub(crate) fn undefined(tag: u16, data: Vec<u8>) -> Tag {
    Tag {
        tag,
        kind: 7,
        count: data.len() as u32,
        data,
    }
}

#[test]
fn canon_cr2_slices_are_put_back_side_by_side() {
    let (w, h) = (24_u32, 10_u32);
    let mosaic = test_samples(w, h, 14);
    let half = (w / 2) as usize;
    let mut stream = Vec::new();
    for slice in 0..2 {
        for y in 0..h as usize {
            stream.extend_from_slice(&mosaic[y * w as usize + slice * half..y * w as usize + (slice + 1) * half]);
        }
    }
    let jpeg = Image::from_u16(w, h, 14, ColorType::Gray, stream)
        .unwrap()
        .encode(Encode::JPEG_LOSSLESS_SV1)
        .unwrap();
    let header = b"II*\0\x10\0\0\0CR\x02\0\0\0\0\0";
    let tags = vec![
        ascii(271, "Canon"),
        ascii(272, "Canon EOS Test"),
        shorts(259, &[6]),
        longs(273, &[0]),
        longs(279, &[jpeg.len() as u32]),
        shorts(0xC640, &[1, half as u16, half as u16]),
    ];
    let file = build_tiff(header, tags, &jpeg);
    assert_eq!(raw::detect(&file), Some(raw::Maker::CanonCr2));
    let decoded = raw::decode_mosaic(&file).unwrap();
    assert_eq!((decoded.width, decoded.height, decoded.bits), (w, h, 14));
    assert_eq!(decoded.samples, mosaic);
    assert_eq!(decoded.make, "Canon");
}

fn sony_file(w: u32, h: u32, bits: u16, payload: &[u8], extra: Vec<Tag>) -> Vec<u8> {
    let mut tags = vec![
        ascii(271, "SONY"),
        ascii(272, "ILCE-TEST"),
        longs(256, &[w]),
        longs(257, &[h]),
        shorts(258, &[bits]),
        shorts(259, &[32767]),
        shorts(262, &[32803]),
        longs(273, &[0]),
        longs(279, &[payload.len() as u32]),
        shorts(33421, &[2, 2]),
        bytes(33422, &[0, 1, 1, 2]),
        shorts(0x7310, &[512, 512, 512, 512]),
        shorts(0x7313, &[2048, 1024, 1024, 1536]),
        shorts(50717, &[16000]),
    ];
    tags.extend(extra);
    build_tiff(b"II*\0\0\0\0\0", tags, payload)
}

#[test]
fn sony_arw_sixteen_bit_and_levels() {
    let (w, h) = (16, 6);
    let samples = test_samples(w, h, 14);
    let payload: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = sony_file(w, h, 14, &payload, Vec::new());
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.samples, samples);
    assert_eq!(mosaic.black, [512.0; 4]);
    assert_eq!(mosaic.white, [16000.0]);
    assert_eq!(mosaic.as_shot_neutral, [0.5, 1.0, 1024.0 / 1536.0]);
    mosaic.develop(Tone::Srgb).unwrap();
}

#[test]
fn sony_compressed_blocks_follow_the_curve() {
    let (w, h) = (32_u32, 2_u32);
    let mut block: u128 = 0x3E8 | (0x384 << 11) | (3 << 22) | (5 << 26);
    for k in 0..14_u128 {
        block |= k << (30 + 7 * k);
    }
    let mut payload = Vec::new();
    for _ in 0..2 * h {
        payload.extend(block.to_le_bytes());
    }
    let knots = shorts(0x7010, &[8000, 10400, 12900, 14100]);
    let file = sony_file(w, h, 12, &payload, vec![knots]);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    // 11-bit 900 is 1800 on the 12-bit axis, below the first knot (2000) where the curve is the identity
    assert_eq!(&mosaic.samples[..4], &[1800, 1800, 1802, 1802]);
    // the maximum 1000 doubles to 2000, the first knot
    assert_eq!(mosaic.samples[6], 2000);
}

/// Codes a mosaic the way NEF and PEF compressed streams do: per sample the category (bit length of the difference)
/// as a prefix code, then the difference bits; prediction from two columns to the left or the same-parity column above.
fn huffman_stream(samples: &[u16], width: usize, codes: &[(u32, u32)], start: [[i32; 2]; 2]) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut put = |value: u32, len: u32| {
        for i in (0..len).rev() {
            bits.push((value >> i) & 1 == 1);
        }
    };
    let mut vertical = start;
    for (y, row) in samples.chunks(width).enumerate() {
        for x in 0..width {
            let value = i32::from(row[x]);
            let predicted = if x < 2 {
                vertical[y & 1][x]
            } else {
                i32::from(row[x - 2])
            };
            if x < 2 {
                vertical[y & 1][x] = value;
            }
            let diff = value - predicted;
            let category = 32 - diff.unsigned_abs().leading_zeros();
            let (code, len) = codes[category as usize];
            put(code, len);
            if category > 0 {
                let extra = if diff < 0 { diff + (1 << category) - 1 } else { diff };
                put(extra as u32, category);
            }
        }
    }
    bits.chunks(8)
        .map(|c| {
            c.iter()
                .enumerate()
                .fold(0_u8, |b, (i, &v)| b | (u8::from(v) << (7 - i)))
        })
        .chain([0; 8])
        .collect()
}

#[test]
fn nikon_compressed_nef_round_trips() {
    let (w, h) = (20_u32, 8_u32);
    let samples: Vec<u16> = test_samples(w, h, 12).iter().map(|v| 300 + v % 400).collect();
    // categories 0 to 9 with the codes recovered from sample files (docs/FORMATS.md)
    let codes = [
        (0b11110, 5),
        (0b1110, 4),
        (0b101, 3),
        (0b011, 3),
        (0b010, 3),
        (0b00, 2),
        (0b100, 3),
        (0b110, 3),
        (0b111110, 6),
        (0b1111110, 7),
    ];
    let start = [[328, 328], [328, 328]];
    let stream = huffman_stream(&samples, w as usize, &codes, start);
    let mut table = vec![0x44, 0x20];
    for _ in 0..4 {
        table.extend(328_u16.to_le_bytes());
    }
    table.extend(257_u16.to_le_bytes());
    for i in 0..257_u32 {
        table.extend(((i * 16).min(4095) as u16).to_le_bytes());
    }
    let mut note = b"Nikon\0\x02\x10\0\0".to_vec();
    let entries: [(u16, u16, u32, u32); 2] = [(0x0C, 5, 4, 38), (0x96, 7, table.len() as u32, 38 + 32)];
    note.extend(b"II*\0\x08\0\0\0");
    note.extend(2_u16.to_le_bytes());
    for (tag, kind, count, at) in entries {
        note.extend(tag.to_le_bytes());
        note.extend(kind.to_le_bytes());
        note.extend(count.to_le_bytes());
        note.extend(at.to_le_bytes());
    }
    note.extend(0_u32.to_le_bytes());
    for (n, d) in [(512_u32, 256_u32), (384, 256), (256, 256), (256, 256)] {
        note.extend(n.to_le_bytes());
        note.extend(d.to_le_bytes());
    }
    note.extend(&table);
    let tags = vec![
        ascii(271, "NIKON CORPORATION"),
        ascii(272, "NIKON TEST"),
        longs(256, &[w]),
        longs(257, &[h]),
        shorts(258, &[12]),
        shorts(259, &[34713]),
        shorts(262, &[32803]),
        longs(273, &[0]),
        longs(279, &[stream.len() as u32]),
        shorts(33421, &[2, 2]),
        bytes(33422, &[0, 1, 1, 2]),
        undefined(37500, note),
    ];
    let file = build_tiff(b"II*\0\0\0\0\0", tags, &stream);
    assert_eq!(raw::detect(&file), Some(raw::Maker::NikonNef));
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.samples, samples);
    assert_eq!(mosaic.as_shot_neutral, [0.5, 1.0, 1.0 / 1.5]);
}

#[test]
fn pentax_compressed_pef_round_trips_with_its_own_table() {
    let (w, h) = (18_u32, 6_u32);
    let samples = test_samples(w, h, 12);
    let lengths = [5_u32, 3, 3, 2, 2, 3, 4, 6, 7, 8, 9, 10, 10];
    let codes12 = [
        0xF00_u32, 0xC00, 0x800, 0x000, 0x400, 0xA00, 0xE00, 0xF80, 0xFC0, 0xFE0, 0xFF0, 0xFF8, 0xFFC,
    ];
    let codes: Vec<(u32, u32)> = codes12.iter().zip(lengths).map(|(&c, l)| (c >> (12 - l), l)).collect();
    let stream = huffman_stream(&samples, w as usize, &codes, [[0, 0], [0, 0]]);
    let mut table = vec![0_u8; 14];
    for c in codes12 {
        table.extend((c as u16).to_le_bytes());
    }
    table.extend(lengths.map(|l| l as u8));
    let mut note = b"PENTAX \0II".to_vec();
    note.extend(1_u16.to_le_bytes());
    note.extend(0x0220_u16.to_le_bytes());
    note.extend(7_u16.to_le_bytes());
    note.extend((table.len() as u32).to_le_bytes());
    note.extend(28_u32.to_le_bytes());
    note.extend(0_u32.to_le_bytes());
    note.extend(&table);
    let tags = vec![
        ascii(271, "PENTAX"),
        ascii(272, "PENTAX TEST"),
        longs(256, &[w]),
        longs(257, &[h]),
        shorts(258, &[12]),
        shorts(259, &[65535]),
        longs(273, &[0]),
        longs(279, &[stream.len() as u32]),
        undefined(37500, note),
        undefined(0xA302, vec![0, 2, 0, 2, 2, 1, 1, 0]),
    ];
    let file = build_tiff(b"II*\0\0\0\0\0", tags, &stream);
    assert_eq!(raw::detect(&file), Some(raw::Maker::PentaxPef));
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.samples, samples);
    assert_eq!(mosaic.cfa.unwrap().pattern, [2, 1, 1, 0]);
}

#[test]
fn minolta_mrw_packed_twelve_bit() {
    let (w, h) = (10_u16, 4_u16);
    let samples = test_samples(u32::from(w), u32::from(h), 12);
    let mut prd = b"21810002".to_vec();
    for v in [h, w, h, w] {
        prd.extend(v.to_be_bytes());
    }
    prd.extend([12, 12, 0x59, 0, 0, 0, 0, 1]);
    let mut wbg = vec![2, 2, 2, 2];
    for v in [512_u16, 256, 256, 384] {
        wbg.extend(v.to_be_bytes());
    }
    let mut blocks = Vec::new();
    for (name, body) in [(b"\0PRD", &prd), (b"\0WBG", &wbg)] {
        blocks.extend(name);
        blocks.extend((body.len() as u32).to_be_bytes());
        blocks.extend(body);
    }
    let mut file = b"\0MRM".to_vec();
    file.extend((blocks.len() as u32).to_be_bytes());
    file.extend(blocks);
    file.extend(pack_bits(&samples, 12, usize::from(w)));
    save_seed(&file);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.samples, samples);
    assert_eq!(mosaic.as_shot_neutral, [0.5, 1.0, 256.0 / 384.0]);
}

fn new_raf(w: u32, h: u32, bits: u32, data: &[u8], pattern: &[u8]) -> Vec<u8> {
    let mut records = Vec::new();
    let mut put = |tag: u16, value: &[u8]| {
        records.extend(tag.to_be_bytes());
        records.extend((value.len() as u16).to_be_bytes());
        records.extend(value);
    };
    put(0x0100, &[0, h as u8, 0, w as u8]);
    put(0x0110, &[0, 1, 0, 2]);
    put(0x0111, &[0, 4, 0, 8]);
    put(0x0131, pattern);
    let mut directory = 4_u32.to_be_bytes().to_vec();
    directory[3] = 4;
    directory.extend(records);
    let data_at = 512_u32;
    let mut section = b"II*\0\x08\0\0\0\x01\0\x00\xF0\x0D\0\x01\0\0\0\x1A\0\0\0\0\0\0\0".to_vec();
    let entries: [(u16, u16, u32, u32); 6] = [
        (0xF001, 4, 1, w),
        (0xF002, 4, 1, h),
        (0xF003, 4, 1, bits),
        (0xF007, 4, 1, data_at),
        (0xF008, 4, 1, data.len() as u32),
        (0xF00E, 4, 1, 0),
    ];
    section.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        section.extend(tag.to_le_bytes());
        section.extend(kind.to_le_bytes());
        section.extend(count.to_le_bytes());
        section.extend(value.to_le_bytes());
    }
    section.extend(0_u32.to_le_bytes());
    section.resize(data_at as usize, 0);
    section.extend(data);
    let mut file = b"FUJIFILMCCD-RAW 0201FF383501".to_vec();
    file.extend(b"X-TEST");
    file.resize(84, 0);
    let dir_at = 120_u32;
    let section_at = dir_at + directory.len() as u32;
    for v in [0, 0, dir_at, directory.len() as u32, section_at, section.len() as u32] {
        file.extend(v.to_be_bytes());
    }
    file.resize(dir_at as usize, 0);
    file.extend(directory);
    file.extend(section);
    file
}

#[test]
fn fujifilm_raf_uncompressed_with_an_x_trans_pattern() {
    let (w, h) = (12_u32, 6_u32);
    let samples = test_samples(w, h, 14);
    let x_trans: [u8; 36] = [
        0, 2, 1, 2, 0, 1, 1, 1, 0, 1, 1, 2, 1, 1, 2, 1, 1, 0, 2, 0, 1, 0, 2, 1, 1, 1, 2, 1, 1, 0, 1, 1, 0, 1, 1, 2,
    ];
    let reversed: Vec<u8> = x_trans.iter().rev().copied().collect();
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = new_raf(w, h, 14, &data, &reversed);
    save_seed(&file);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.samples, samples);
    assert_eq!(mosaic.model, "X-TEST");
    let cfa = mosaic.cfa.clone().unwrap();
    assert_eq!((cfa.rows, cfa.cols, cfa.pattern), (6, 6, x_trans.to_vec()));
    assert_eq!(mosaic.crop, [2, 1, 8, 4]);
    let image = mosaic.develop(Tone::Srgb).unwrap();
    assert_eq!((image.width(), image.height()), (8, 4));
}

#[test]
fn fujifilm_raf_packed_12_and_14_bit() {
    let (w, h) = (12_u32, 6_u32);
    let bayer: Vec<u8> = (0..36).map(|i| [0, 1, 1, 2][(i / 6 % 2) * 2 + i % 2]).rev().collect();
    let samples12 = test_samples(w, h, 12);
    let packed12: Vec<u8> = samples12
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|&[a, b]| [a as u8, ((a >> 8) as u8) | ((b as u8) << 4), (b >> 4) as u8])
        .collect();
    let samples14 = test_samples(w, h, 14);
    let mut bits = Vec::new();
    for s in &samples14 {
        bits.extend((0..14).rev().map(|k| (s >> k) & 1));
    }
    let packed14: Vec<u8> = bits
        .chunks(32)
        .flat_map(|word| {
            let v = word
                .iter()
                .enumerate()
                .fold(0_u32, |acc, (k, &b)| acc | (u32::from(b) << (31 - k)));
            v.to_le_bytes()
        })
        .collect();
    for (bit_depth, data, samples) in [(12, packed12, samples12), (14, packed14, samples14)] {
        let file = new_raf(w, h, bit_depth, &data, &bayer);
        save_seed(&file);
        let mosaic = raw::decode_mosaic(&file).unwrap();
        assert_eq!(mosaic.samples, samples, "{bit_depth}");
        assert_eq!(mosaic.cfa.unwrap().pattern, [0, 1, 1, 2]);
    }
}

fn old_raf(records: &[(u16, Vec<u8>)], samples: &[u16], little_endian: bool) -> Vec<u8> {
    let mut directory = (records.len() as u32).to_be_bytes().to_vec();
    for (tag, value) in records {
        directory.extend(tag.to_be_bytes());
        directory.extend((value.len() as u16).to_be_bytes());
        directory.extend(value);
    }
    let section: Vec<u8> = samples
        .iter()
        .flat_map(|s| {
            if little_endian {
                s.to_le_bytes()
            } else {
                s.to_be_bytes()
            }
        })
        .collect();
    let mut file = b"FUJIFILMCCD-RAW 0201FF129502".to_vec();
    file.extend(b"SUPERCCD-TEST");
    file.resize(84, 0);
    let dir_at = 120_u32;
    let section_at = dir_at + directory.len() as u32;
    for v in [0, 0, dir_at, directory.len() as u32, section_at, section.len() as u32] {
        file.extend(v.to_be_bytes());
    }
    file.resize(dir_at as usize, 0);
    file.extend(directory);
    file.extend(section);
    file
}

#[test]
fn fujifilm_superccd_is_turned_upright() {
    for (stored_w, stored_h, interleaved, little_endian) in [(24_u16, 40_u16, false, true), (44, 20, true, false)] {
        let samples: Vec<u16> = (0..u32::from(stored_w) * u32::from(stored_h))
            .map(|i| 1000 + (i % 7) as u16)
            .collect();
        let size = |v: u16| v.to_be_bytes();
        let records = vec![
            (0x0100, [size(stored_h), size(stored_w)].concat()),
            (0x0121, [size(20), size(40)].concat()),
            (0x0122, vec![0; 8]),
        ];
        let file = old_raf(&records, &samples, little_endian);
        save_seed(&file);
        let mosaic = raw::decode_mosaic(&file).unwrap();
        assert_eq!(mosaic.samples, samples);
        assert_eq!(mosaic.layout, raw::SensorLayout::Diagonal { interleaved });
        assert_eq!(mosaic.active_area, [0, 2, u32::from(stored_h), u32::from(stored_w) - 2]);
        let cfa = mosaic.cfa.clone().unwrap();
        assert_eq!((cfa.rows, cfa.cols), if interleaved { (2, 4) } else { (4, 2) });
        let image = mosaic.develop(Tone::Linear).unwrap();
        assert_eq!((image.width(), image.height()), (26, 28));
        let centre = image.samples_u16()[(14 * 26 + 13) * 3..][..3].to_vec();
        assert!(
            centre.iter().all(|&v| v.abs_diff(centre[1]) < 400 && v > 500),
            "{centre:?}"
        );
        let mut sr = records;
        sr[2].1 = vec![0, 0, 0, 16, 0, 20, 0, 16];
        raw::decode_mosaic(&old_raf(&sr, &samples, little_endian)).unwrap_err();
    }
}

#[cfg(feature = "jxl")]
#[test]
fn linear_raw_with_jpeg_xl_tiles_decodes_exactly() {
    let (w, h, t) = (40_u32, 24_u32, 32_u32);
    let samples = test_samples(w * 3, h, 16);
    let mut tiles = Vec::new();
    for ty in 0..h.div_ceil(t) {
        for tx in 0..w.div_ceil(t) {
            let mut tile = vec![0_u16; (t * t * 3) as usize];
            for y in 0..t.min(h - ty * t) {
                for x in 0..t.min(w - tx * t) {
                    for c in 0..3 {
                        tile[((y * t + x) * 3 + c) as usize] =
                            samples[(((ty * t + y) * w + tx * t + x) * 3 + c) as usize];
                    }
                }
            }
            let image = Image::from_u16(t, t, 16, ColorType::Rgb, tile).unwrap();
            tiles.push(image.encode(Encode::Jxl).unwrap());
        }
    }
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 52546,
        predictor: 1,
        chunk: (t, t),
        tiled: true,
    };
    let extra = vec![shorts(262, &[34892]), shorts(277, &[3]), shorts(258, &[16, 16, 16])];
    let file = build_dng(&layout, &tiles, extra);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.planes, 3);
    assert_eq!(mosaic.samples, samples);
}

#[test]
fn planar_linear_raw_is_interleaved() {
    let (w, h) = (8, 6);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let samples: Vec<u16> = (0..w * h * 3).map(|i| (i * 37 % 60000) as u16).collect();
    let planes: Vec<Vec<u8>> = (0..3)
        .map(|p| {
            (0..(w * h) as usize)
                .flat_map(|i| samples[i * 3 + p].to_le_bytes())
                .collect()
        })
        .collect();
    let extra = vec![
        shorts(262, &[34892]),
        shorts(277, &[3]),
        shorts(258, &[16, 16, 16]),
        shorts(284, &[2]),
    ];
    let file = build_dng(&layout, &planes, extra);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.planes, 3);
    assert_eq!(mosaic.samples, samples);
}

#[test]
fn metadata_of_cr3_and_mrw_containers_comes_from_their_tiff_blocks() {
    let tiff = build_tiff(b"II*\0\0\0\0\0", vec![shorts(274, &[6]), ascii(271, "Canon")], &[]);
    let boxed = |kind: &[u8; 4], body: &[u8]| {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    };
    let mut canon = vec![
        0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x6A, 0x48,
    ];
    canon.extend(boxed(b"CMT1", &tiff));
    let mut cr3 = boxed(b"ftyp", b"crx \0\0\0\x01crx isom");
    cr3.extend(boxed(b"moov", &boxed(b"uuid", &canon)));
    let meta = imagia::metadata(&cr3).unwrap();
    assert_eq!(meta.exif.as_deref(), Some(&tiff[..]));
    assert_eq!(meta.orientation, Some(imagia::ops::Orientation::Rotate90));

    let mut mrw = b"\0MRM".to_vec();
    let mut blocks = b"\0TTW".to_vec();
    blocks.extend((tiff.len() as u32).to_be_bytes());
    blocks.extend(&tiff);
    mrw.extend((blocks.len() as u32).to_be_bytes());
    mrw.extend(blocks);
    let meta = imagia::metadata(&mrw).unwrap();
    assert_eq!(meta.orientation, Some(imagia::ops::Orientation::Rotate90));
}

#[test]
fn partial_decoding_keeps_what_a_truncated_file_holds() {
    let (w, h) = (16_u32, 32_u32);
    let samples = test_samples(w, h, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, 8),
        tiled: false,
    };
    let chunks: Vec<Vec<u8>> = samples
        .chunks((w * 8) as usize)
        .map(|rows| rows.iter().flat_map(|s| s.to_le_bytes()).collect())
        .collect();
    let file = build_dng(&layout, &chunks, Vec::new());
    let cut = &file[..file.len() - (w * 12 * 2) as usize];
    raw::decode_mosaic(cut).unwrap_err();
    let image = Decode::new(cut).format(Format::Raw).partial(true).run().unwrap();
    assert_eq!((image.width(), image.height()), (w, h));
}

/// A Panasonic RW2 with the given `RawFormat` whose data is `blocks` (16 bytes each) in the chunk order of the format:
/// every 0x4000-byte chunk starts its stream at byte 0x1FF8.
fn panasonic_file(w: u16, h: u16, bits: u16, format: u16, blocks: &[[u8; 16]]) -> Vec<u8> {
    let mut stream: Vec<u8> = blocks.iter().flatten().copied().collect();
    stream.resize(stream.len().div_ceil(0x4000) * 0x4000, 0);
    let mut payload = Vec::new();
    for chunk in stream.as_chunks_mut::<0x4000>().0 {
        chunk.rotate_right(0x1FF8);
        payload.extend_from_slice(chunk);
    }
    let tags = |offset: u32| {
        vec![
            ascii(271, "Panasonic"),
            ascii(272, "DC-TEST"),
            shorts(0x02, &[w]),
            shorts(0x03, &[h]),
            shorts(0x04, &[2]),
            shorts(0x05, &[2]),
            shorts(0x06, &[h]),
            shorts(0x07, &[w]),
            shorts(0x09, &[3]),
            shorts(0x0A, &[bits]),
            shorts(0x1C, &[100]),
            shorts(0x1D, &[100]),
            shorts(0x1E, &[100]),
            shorts(0x24, &[512]),
            shorts(0x25, &[256]),
            shorts(0x26, &[384]),
            shorts(0x2D, &[format]),
            longs(0x118, &[offset]),
        ]
    };
    let probe = build_tiff(b"IIU\0\0\0\0\0", tags(0), &payload);
    build_tiff(b"IIU\0\0\0\0\0", tags((probe.len() - payload.len()) as u32), &payload)
}

#[test]
fn panasonic_plain_fourteen_bit_blocks_skip_the_chunk_rotation() {
    let (w, h) = (18_u16, 4_u16);
    let samples = test_samples(u32::from(w), u32::from(h), 14);
    let blocks: Vec<[u8; 16]> = samples
        .chunks(9)
        .map(|nine| {
            let bits = nine.iter().rev().fold(0_u128, |acc, &s| (acc << 14) | u128::from(s));
            bits.to_le_bytes()
        })
        .collect();
    let file = panasonic_file(w, h, 14, 5, &blocks);
    assert_eq!(raw::detect(&file), Some(raw::Maker::PanasonicRw2));
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(
        (mosaic.width, mosaic.height, mosaic.bits),
        (u32::from(w), u32::from(h), 14)
    );
    assert_eq!(mosaic.samples, samples);
    assert_eq!(mosaic.active_area, [2, 2, u32::from(h), u32::from(w)]);
    assert_eq!(mosaic.black, [100.0; 4]);
    assert_eq!(mosaic.as_shot_neutral, [0.5, 1.0, 256.0 / 384.0]);
    assert_eq!(mosaic.cfa.as_ref().unwrap().pattern, [1, 2, 0, 1]);
    mosaic.develop(Tone::Srgb).unwrap();
}

#[test]
fn panasonic_delta_blocks_with_two_chunks() {
    let (w, h) = (28_u16, 600_u16);
    let samples: Vec<u16> = (0..u32::from(w) * u32::from(h))
        .map(|i| (1500 + (i * 7919 % 121) as i32 - 60) as u16)
        .collect();
    let blocks: Vec<[u8; 16]> = samples
        .chunks(14)
        .map(|px| {
            let mut fields = vec![(u32::from(px[0]), 12), (u32::from(px[1]), 12)];
            for group in 0..4 {
                fields.push((0, 2));
                for i in 0..3 {
                    let k = 2 + group * 3 + i;
                    let delta = i32::from(px[k]) - i32::from(px[k - 2]) + 128;
                    assert!((1..=255).contains(&delta));
                    fields.push((delta as u32, 8));
                }
            }
            let mut bits = 0_u128;
            let mut used = 0;
            for (value, width) in fields {
                used += width;
                bits |= u128::from(value) << (128 - used);
            }
            bits.to_le_bytes()
        })
        .collect();
    assert!(blocks.len() * 16 > 0x4000);
    let file = panasonic_file(w, h, 12, 4, &blocks);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.samples, samples);
    assert_eq!(mosaic.black, [115.0; 4]);
}

/// An `OLYMPUS\0II` maker note (offsets from its start) with the given (tag, type, count, value bytes) entries.
fn olympus_note(entries: &[(u16, u16, u32, Vec<u8>)]) -> Vec<u8> {
    let mut note = b"OLYMPUS\0II\x03\0".to_vec();
    let ifd_len = 2 + 12 * entries.len() + 4;
    let mut data_at = note.len() + ifd_len;
    let mut data: Vec<u8> = Vec::new();
    note.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        note.extend(tag.to_le_bytes());
        note.extend(kind.to_le_bytes());
        note.extend(count.to_le_bytes());
        if value.len() <= 4 {
            let mut field = value.clone();
            field.resize(4, 0);
            note.extend(field);
        } else {
            note.extend((data_at as u32).to_le_bytes());
            data.extend(value);
            data_at += value.len();
        }
    }
    note.extend(0_u32.to_le_bytes());
    note.extend(data);
    note
}

#[test]
fn olympus_interlaced_rows_and_the_phase_from_the_thumbnail() {
    let (w, h) = (64_usize, 48_usize);
    let patch = |x: usize, y: usize| -> [f64; 3] {
        let k = x / 16 + (y / 12) * 4;
        [
            0.1 + 0.8 * ((k * 5) % 7) as f64 / 6.0,
            0.1 + 0.8 * ((k * 3) % 5) as f64 / 4.0,
            0.1 + 0.8 * ((k * 2) % 3) as f64 / 2.0,
        ]
    };
    let mut mosaic = vec![0_u16; w * h];
    for y in 0..h {
        for x in 0..w {
            let channel = match (y % 2, x % 2) {
                (0, 0) => 2,
                (1, 1) => 0,
                _ => 1,
            };
            mosaic[y * w + x] = (patch(x, y)[channel] * 1000.0) as u16;
        }
    }
    let rgb: Vec<u8> = (0..w * h)
        .flat_map(|i| patch(i % w, i / w).map(|v| (255.0 * v.powf(1.0 / 2.4)).round() as u8))
        .collect();
    let thumbnail = Image::from_u8(w as u32, h as u32, ColorType::Rgb, rgb)
        .unwrap()
        .encode(Encode::Jpeg {
            quality: 95,
            subsampling: imagia::Subsampling::S444,
        })
        .unwrap();
    let identity: Vec<u8> = [256_i16, 0, 0, 0, 256, 0, 0, 0, 256]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let note = olympus_note(&[
        (0x0100, 7, thumbnail.len() as u32, thumbnail),
        (0x1011, 3, 9, identity),
        (0x1017, 3, 2, vec![0, 1, 0, 0]),
        (0x1018, 3, 2, vec![0, 1, 0, 0]),
    ]);
    let stride = w * 3 / 2;
    let rows = |parity: usize| -> Vec<u8> {
        let picked: Vec<u16> = (parity..h)
            .step_by(2)
            .flat_map(|y| mosaic[y * w..(y + 1) * w].to_vec())
            .collect();
        pack_bits(&picked, 12, w)
    };
    let file_with = |payload: &[u8]| {
        let tags = vec![
            ascii(271, "OLYMPUS IMAGING CORP."),
            ascii(272, "TEST"),
            longs(256, &[w as u32]),
            longs(257, &[h as u32]),
            shorts(258, &[12]),
            shorts(259, &[1]),
            longs(273, &[0]),
            longs(279, &[(stride * h) as u32]),
            undefined(37500, note.clone()),
        ];
        build_tiff(b"IIRO\0\0\0\0", tags, payload)
    };
    let mut payload = rows(0);
    payload.resize(payload.len().next_multiple_of(2048), 0);
    payload.extend(rows(1));
    let file = file_with(&payload);
    assert_eq!(raw::detect(&file), Some(raw::Maker::OlympusOrf));
    let decoded = raw::decode_mosaic(&file).unwrap();
    assert_eq!(decoded.samples, mosaic);
    assert_eq!(decoded.cfa.as_ref().unwrap().pattern, [2, 1, 1, 0]);
    assert_eq!(
        decoded.preview_matrix,
        Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
    );
    let preview = Decode::new(&file).format(Format::Raw).raw_preview(true).run().unwrap();
    assert_eq!((preview.width(), preview.height()), (w as u32, h as u32));
    let big = Decode::new(&file)
        .format(Format::Raw)
        .raw_preview(true)
        .raw_preview_min_long_edge(u32::MAX)
        .run()
        .unwrap();
    assert_eq!(big, Decode::new(&file).format(Format::Raw).run().unwrap());
    let small = Decode::new(&file)
        .format(Format::Raw)
        .raw_preview(true)
        .raw_preview_min_long_edge(1)
        .run()
        .unwrap();
    assert_eq!(small, preview);
}

#[test]
fn default_scale_stretches_the_developed_picture() {
    let (w, h) = (16, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let data: Vec<u8> = test_samples(w, h, 16).iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = build_dng(&layout, &[data], vec![srationals(50718, &[2.0, 1.0])]);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.default_scale, [2.0, 1.0]);
    let image = mosaic.develop(Tone::Linear).unwrap();
    assert_eq!((image.width(), image.height()), (w * 2, h));
}

#[test]
fn cfa_plane_colour_remaps_the_pattern_values() {
    let (w, h) = (16, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let data: Vec<u8> = test_samples(w, h, 16).iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = build_dng(&layout, &[data], vec![bytes(50710, &[2, 1, 0])]);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!(mosaic.cfa.as_ref().unwrap().pattern, [2, 1, 1, 0]);
}

#[test]
fn staggered_cfa_layout_is_refused() {
    let (w, h) = (16, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let data: Vec<u8> = test_samples(w, h, 16).iter().flat_map(|s| s.to_le_bytes()).collect();
    let file = build_dng(&layout, std::slice::from_ref(&data), vec![shorts(50711, &[1])]);
    raw::decode_mosaic(&file).unwrap();
    let file = build_dng(&layout, &[data], vec![shorts(50711, &[3])]);
    raw::decode_mosaic(&file).unwrap_err();
}

#[test]
fn trim_bounds_crops_the_developed_picture() {
    let (w, h) = (16, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let data: Vec<u8> = test_samples(w, h, 16).iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut list = 1u32.to_be_bytes().to_vec();
    for v in [6u32, 0x0103_0000, 0, 16, 2, 4, 12, 10] {
        list.extend(v.to_be_bytes());
    }
    let file = build_dng(&layout, &[data], vec![undefined(51022, list)]);
    let image = raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap();
    assert_eq!((image.width(), image.height()), (6, 10));
}

#[test]
fn warp_rectilinear_resamples_the_developed_picture() {
    let (w, h) = (16, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let data: Vec<u8> = test_samples(w, h, 16).iter().flat_map(|s| s.to_le_bytes()).collect();
    let develop = |kr0: f64| {
        let mut params = 1u32.to_be_bytes().to_vec();
        for v in [kr0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5] {
            params.extend(v.to_be_bytes());
        }
        let mut list = 1u32.to_be_bytes().to_vec();
        for v in [1u32, 0x0103_0000, 0, params.len() as u32] {
            list.extend(v.to_be_bytes());
        }
        list.extend(params);
        let file = build_dng(&layout, std::slice::from_ref(&data), vec![undefined(51022, list)]);
        raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap()
    };
    let plain = {
        let file = build_dng(&layout, std::slice::from_ref(&data), Vec::new());
        raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap()
    };
    assert_eq!(develop(1.0).pixels(), plain.pixels());
    assert_ne!(develop(0.5).pixels(), plain.pixels());
}

#[test]
fn warp_fisheye_resamples_the_developed_picture() {
    let (w, h) = (16, 16);
    let layout = Layout {
        width: w,
        height: h,
        bits: 16,
        compression: 1,
        predictor: 1,
        chunk: (w, h),
        tiled: false,
    };
    let data: Vec<u8> = test_samples(w, h, 16).iter().flat_map(|s| s.to_le_bytes()).collect();
    let develop = |opcode: u32, k: [f64; 4]| {
        let mut params = 1u32.to_be_bytes().to_vec();
        for v in k.into_iter().chain([0.5, 0.5]) {
            params.extend(v.to_be_bytes());
        }
        let mut list = 1u32.to_be_bytes().to_vec();
        for v in [opcode, 0x0103_0000, 0, params.len() as u32] {
            list.extend(v.to_be_bytes());
        }
        list.extend(params);
        let file = build_dng(&layout, std::slice::from_ref(&data), vec![undefined(51022, list)]);
        raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap()
    };
    let plain = {
        let file = build_dng(&layout, std::slice::from_ref(&data), Vec::new());
        raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap()
    };
    assert_eq!(develop(2, [1.0, 0.0, 0.0, 0.0]).width(), plain.width());
    assert_ne!(develop(2, [1.0, 0.0, 0.0, 0.0]).pixels(), plain.pixels());
    assert_ne!(
        develop(2, [1.0, 0.0, 0.0, 0.0]).pixels(),
        develop(2, [0.5, 0.0, 0.0, 0.0]).pixels()
    );
}

#[cfg(all(feature = "tiff", feature = "metadata"))]
#[test]
fn a_scanner_tiff_with_a_raw_makers_name_is_a_plain_picture() {
    let samples: Vec<u16> = (0..64 * 48).map(|i| (i * 37 % 65521) as u16).collect();
    let picture = imagia::Image::from_u16(64, 48, 16, imagia::ColorType::Gray, samples).unwrap();
    let plain = picture.encode(imagia::Encode::Tiff).unwrap();
    let named = imagia::edit_exif(&plain, |e| e.set("Make", "EPSON")).unwrap();
    assert_ne!(&*named, &plain[..]);
    assert_eq!(imagia::decode(&named).unwrap(), picture);
}

#[test]
fn compressed_planes_of_different_lengths_use_their_own_byte_counts() {
    let (w, h) = (16_u32, 12_u32);
    let layout = Layout {
        compression: 8,
        chunk: (w, h / 2),
        ..wide_layout(w, h, 16, 8, 1)
    };
    let plane = |p: u32, i: u32| match p {
        0 => 7,
        1 => (i * 7919 % 65521) as u16,
        _ => (i * 3) as u16,
    };
    let pixels = w * h;
    let chunks: Vec<Vec<u8>> = (0..3)
        .flat_map(|p| [0..pixels / 2, pixels / 2..pixels].map(|part| (p, part)))
        .map(|(p, part)| {
            let raw: Vec<u8> = part.flat_map(|i| plane(p, i).to_le_bytes()).collect();
            miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6)
        })
        .collect();
    assert!(chunks[0].len() < chunks[2].len());
    let extra = vec![
        shorts(262, &[34892]),
        shorts(277, &[3]),
        shorts(258, &[16, 16, 16]),
        shorts(284, &[2]),
    ];
    let mosaic = raw::decode_mosaic(&build_dng(&layout, &chunks, extra)).unwrap();
    let expected: Vec<u16> = (0..pixels).flat_map(|i| [0, 1, 2].map(|p| plane(p, i))).collect();
    assert_eq!(mosaic.samples, expected);
}

#[test]
fn a_crop_that_wraps_around_is_ignored() {
    let (w, h) = (16, 6);
    let payload: Vec<u8> = test_samples(w, h, 14).iter().flat_map(|s| s.to_le_bytes()).collect();
    let crop = vec![longs(50719, &[u32::MAX, 0]), longs(50720, &[3, h])];
    let mosaic = raw::decode_mosaic(&sony_file(w, h, 14, &payload, crop)).unwrap();
    assert_eq!(mosaic.crop, [0, 0, w, h]);
    mosaic.develop(Tone::Srgb).unwrap();
}

#[test]
fn a_nikon_file_of_one_row_decodes() {
    // smoother most significant bit first than in 32-bit words, which starts the test for interlaced rows
    let samples: Vec<u16> = (0..16).map(|i| 0x123 + i).collect();
    let payload = pack_bits(&samples, 12, samples.len());
    let tags = vec![
        ascii(271, "NIKON CORPORATION"),
        ascii(272, "NIKON TEST"),
        longs(256, &[samples.len() as u32]),
        longs(257, &[1]),
        shorts(258, &[12]),
        shorts(259, &[1]),
        shorts(262, &[32803]),
        longs(273, &[0]),
        longs(279, &[payload.len() as u32]),
        shorts(33421, &[2, 2]),
        bytes(33422, &[0, 1, 1, 2]),
    ];
    let mosaic = raw::decode_mosaic(&build_tiff(b"II*\0\0\0\0\0", tags, &payload)).unwrap();
    assert_eq!((mosaic.width, mosaic.height), (16, 1));
}

/// A one-plane linear raw picture of 16-bit samples, no colour filter pattern.
fn monochrome_dng(w: u32, h: u32, samples: &[u16], mut extra: Vec<Tag>) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    extra.push(shorts(262, &[34892]));
    build_dng(&wide_layout(w, h, 16, 1, 1), &[data], extra)
}

#[test]
fn monochrome_raw_runs_its_opcode_lists() {
    let (w, h) = (4, 2);
    // MapPolynomial y = x / 2 over the whole picture, plane 0
    let mut list = 1_u32.to_be_bytes().to_vec();
    for v in [8_u32, 0x0103_0000, 0, 36 + 16, 0, 0, h, w, 0, 1, 1, 1, 1] {
        list.extend(v.to_be_bytes());
    }
    for c in [0.0_f64, 0.5] {
        list.extend(c.to_be_bytes());
    }
    for tag in [51009, 51022] {
        let file = monochrome_dng(w, h, &[40000; 8], vec![undefined(tag, list.clone())]);
        let image = raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap();
        assert_eq!(image.samples_u16(), [20000; 24], "tag {tag}");
    }
}

#[test]
fn the_white_level_stays_white_with_black_level_deltas() {
    let (w, h) = (4, 2);
    let deltas = vec![
        srationals(50715, &[1000.0, 900.0, 1000.0, 900.0]),
        srationals(50716, &[500.0, 0.0]),
    ];
    let samples = [65535, 65535, 1500, 1400, 65535, 65535, 1000, 900];
    let image = raw::decode_mosaic(&monochrome_dng(w, h, &samples, deltas))
        .unwrap()
        .develop(Tone::Linear)
        .unwrap();
    let first = image.samples_u16().iter().step_by(3).copied().collect::<Vec<_>>();
    assert_eq!(first, [65535, 65535, 0, 0, 65535, 65535, 0, 0]);
}

#[test]
fn a_white_point_given_as_chromaticity_balances_like_a_neutral() {
    let (w, h) = (16, 16);
    // ColorMatrix1 of `build_dng` times the XYZ of xy (0.3127, 0.3290), over its largest value
    let neutral = [0.3499, 1.0, 0.7344];
    for (level, clipped, expected) in [(0.5, false, 32768.0), (1.0, true, 65535.0)] {
        let samples = (0..w * h).map(|i| match (i % w % 2, i / w % 2) {
            _ if clipped => 65535,
            (0, 0) => (65535.0 * level * neutral[0]) as u16,
            (1, 1) => (65535.0 * level * neutral[2]) as u16,
            _ => (65535.0 * level) as u16,
        });
        let data: Vec<u8> = samples.flat_map(|s: u16| s.to_le_bytes()).collect();
        let extra = vec![srationals(50728, &[]), srationals(50729, &[0.3127, 0.3290])];
        let file = build_dng(&wide_layout(w, h, 16, 1, 1), &[data], extra);
        let image = raw::decode_mosaic(&file).unwrap().develop(Tone::Linear).unwrap();
        for v in image.samples_u16().iter().copied() {
            assert!((f64::from(v) - expected).abs() < 200.0, "{v} at level {level}");
        }
    }
}
