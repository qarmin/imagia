//! The clean-room raw decoder on DNG files built here (one per sample coding) and on the files our own DNG encoder writes.
//! Real-camera files are checked against LibRaw and rawler by `scripts/verify_raw_libraw.py`.
#![cfg(feature = "raw-own")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::raw::{self, Tone};
use imgalifier::{ColorType, Decode, Encode, Format, Image, RawBackend};

struct Tag {
    tag: u16,
    kind: u16,
    count: u32,
    data: Vec<u8>,
}

fn shorts(tag: u16, v: &[u16]) -> Tag {
    Tag {
        tag,
        kind: 3,
        count: v.len() as u32,
        data: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

fn longs(tag: u16, v: &[u32]) -> Tag {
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
        longs(50717, &[(1_u32 << layout.bits) - 1]),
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

/// With `IMGALIFIER_SAVE_SEEDS` set, the built files go to `tmp/test_out/raw_own_seeds/` as fuzzer seeds (`just fuzz-seeds`).
fn save_seed(file: &[u8]) {
    if std::env::var_os("IMGALIFIER_SAVE_SEEDS").is_none() {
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

fn pack_bits(samples: &[u16], bits: u32, row_len: usize) -> Vec<u8> {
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
fn dng_written_by_our_encoder_reads_back_through_both_entry_points() {
    let (w, h) = (32u32, 24u32);
    let image = Image::from_u8(w, h, ColorType::Rgb, vec![140; (w * h * 3) as usize]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    assert_eq!(raw::detect(&bytes), Some(raw::Maker::Dng));
    let mosaic = raw::decode_mosaic(&bytes).unwrap();
    assert_eq!((mosaic.width, mosaic.height), (w, h));
    let through_decode = Decode::new(&bytes)
        .format(Format::Raw)
        .raw_backend(RawBackend::Own)
        .run()
        .unwrap();
    assert_eq!(through_decode, mosaic.develop(Tone::Srgb).unwrap());
    let mean = through_decode.samples_u16().iter().map(|&v| u64::from(v)).sum::<u64>() / u64::from(w * h * 3);
    assert!(mean > 8000 && mean < 60000, "mean {mean}");
}

#[test]
fn other_makers_are_named_and_reported_as_unsupported() {
    let err = raw::decode_mosaic(b"FUJIFILMCCD-RAW 0201FF383501").unwrap_err();
    assert!(err.to_string().contains("Fujifilm RAF"), "{err}");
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
    assert!(started.elapsed().as_secs() < 5);
}
