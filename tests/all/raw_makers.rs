//! Raw formats without a small sample file: Canon sRAW, Kodak KDC, Panasonic `RawFormat` 8 and Phase One IIQ files built here from the layouts described in `src/codecs/raw_own`.
#![cfg(feature = "raw")]
#![allow(clippy::unwrap_used)]

use imagia::{
    ColorType, Decode, Encode, Error, Format, Image, Limits,
    raw::{self, Maker, Tone},
};

use crate::raw_own::{Tag, ascii, build_tiff, longs, pack_bits, save_seed, shorts, undefined};

#[derive(Default)]
struct BitWriter {
    bits: Vec<bool>,
}

impl BitWriter {
    fn put(&mut self, value: u32, count: u32) {
        self.bits.extend((0..count).rev().map(|k| (value >> k) & 1 == 1));
    }

    fn bytes(&self, fold: fn(u8, (usize, bool)) -> u8) -> Vec<u8> {
        self.bits
            .chunks(8)
            .map(|c| c.iter().copied().enumerate().fold(0, fold))
            .collect()
    }

    fn msb_first(&self) -> Vec<u8> {
        self.bytes(|byte, (i, bit)| byte | u8::from(bit) << (7 - i))
    }

    fn lsb_first(&self) -> Vec<u8> {
        self.bytes(|byte, (i, bit)| byte | u8::from(bit) << i)
    }
}

/// The category and the extra bits of a difference in the JPEG form.
fn category(difference: i32) -> (u32, u32) {
    let count = 32 - difference.unsigned_abs().leading_zeros();
    let extra = if difference < 0 {
        difference + (1 << count) - 1
    } else {
        difference
    };
    (count, extra as u32)
}

const SRAW_CENTRE: i32 = 1 << 14;

/// A lossless JPEG of 15 bits with luma sampled 2 x `v` and one Cb and Cr per block. Every block is its luma samples, Cb and Cr; the chroma is given relative to the centre.
fn sraw_jpeg(width: u16, height: u16, v: u8, blocks_per_row: usize, blocks: &[&[i32]]) -> Vec<u8> {
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC3, 0, 17, 15];
    jpeg.extend(height.to_be_bytes());
    jpeg.extend(width.to_be_bytes());
    jpeg.extend([3, 1, 0x20 | v, 0, 2, 0x11, 0, 3, 0x11, 0]);
    // The categories 0 to 15 as codes of five bits.
    jpeg.extend([0xFF, 0xC4, 0, 35, 0, 0, 0, 0, 0, 16]);
    jpeg.extend([0; 11]);
    jpeg.extend(0..16_u8);
    jpeg.extend([0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0, 3, 0, 1, 0, 0]);
    let mut bits = BitWriter::default();
    let mut previous = [SRAW_CENTRE; 3];
    for row in blocks.chunks(blocks_per_row) {
        let mut row_start = [None; 3];
        for block in row {
            let luma_count = block.len() - 2;
            for (i, &value) in block.iter().enumerate() {
                let component = (i + 1).saturating_sub(luma_count);
                let value = if component > 0 { value + SRAW_CENTRE } else { value };
                let (count, extra) = category(value - previous[component]);
                bits.put(count, 5);
                bits.put(extra, count);
                previous[component] = value;
                row_start[component].get_or_insert(value);
            }
        }
        previous = row_start.map(Option::unwrap);
    }
    for byte in bits.msb_first() {
        jpeg.push(byte);
        if byte == 0xFF {
            jpeg.push(0);
        }
    }
    jpeg.extend([0xFF, 0xD9]);
    jpeg
}

fn canon_file(jpeg: &[u8], slices: Option<[u16; 3]>) -> Vec<u8> {
    let mut tags = vec![
        ascii(271, "Canon"),
        ascii(272, "Canon EOS Test"),
        shorts(259, &[6]),
        longs(273, &[0]),
        longs(279, &[jpeg.len() as u32]),
    ];
    tags.extend(slices.map(|s| shorts(0xC640, &s)));
    build_tiff(b"II*\0\x10\0\0\0CR\x02\0\0\0\0\0", tags, jpeg)
}

/// Two slices of one block each, so the stream holds the left column of blocks first.
fn sliced_sraw() -> Vec<u8> {
    let blocks: [&[i32]; 4] = [
        &[1000, 1100, 100, 200],
        &[2000, 2100, 0, 0],
        &[1200, 1300, 301, -200],
        &[2200, 2300, -50, 51],
    ];
    canon_file(&sraw_jpeg(4, 2, 1, 2, &blocks), Some([1, 4, 4]))
}

#[test]
fn canon_sraw_with_halved_chroma_columns_and_slices() {
    let file = sliced_sraw();
    assert_eq!(raw::detect(&file), Some(Maker::CanonCr2));
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!((mosaic.width, mosaic.height, mosaic.planes), (4, 2, 3));
    assert!(mosaic.cfa.is_none());
    #[rustfmt::skip]
    let expected = [
        1200, 882, 1100,   1100, 1062, 1301,  1000, 1243, 1501,  1100, 1343, 1601,
        2000, 2000, 2000,  2126, 2092, 2075,  2251, 2184, 2150,  2351, 2284, 2250,
    ];
    assert_eq!(mosaic.samples, expected);
    let picture = mosaic.develop(Tone::Srgb).unwrap();
    assert_eq!((picture.width(), picture.height()), (4, 2));
}

#[test]
fn canon_mraw_interpolates_the_chroma_of_the_rows_between() {
    let blocks: [&[i32]; 2] = [&[1000, 1010, 1020, 1030, 4, 40], &[2000, 2010, 2020, 2030, 9, 0]];
    let file = canon_file(&sraw_jpeg(2, 4, 2, 1, &blocks), None);
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!((mosaic.width, mosaic.height, mosaic.planes), (2, 4, 3));
    #[rustfmt::skip]
    let expected = [
        1040, 980, 1004,   1050, 990, 1014,
        1040, 1009, 1027,  1050, 1019, 1037,
        2000, 1999, 2009,  2010, 2009, 2019,
        2020, 2019, 2029,  2030, 2029, 2039,
    ];
    assert_eq!(mosaic.samples, expected);
}

/// The scan has a predictor that is not supported too: the limits have to refuse the file before its scan is looked at.
#[test]
fn canon_sraw_is_checked_against_the_limits_before_decoding() {
    let mut file = sliced_sraw();
    let scan = file.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    file[scan + 11] = 2;
    assert!(matches!(raw::decode_mosaic(&file), Err(Error::Unsupported { .. })));
    let limits = Limits {
        max_pixels: 7,
        ..Limits::default()
    };
    let result = Decode::new(&file).format(Format::Raw).limits(limits).run();
    assert!(matches!(result, Err(Error::LimitExceeded { .. })), "{result:?}");
}

fn patch(x: usize, y: usize) -> [f64; 3] {
    let k = x / 16 + (y / 12) * 4;
    [
        0.1 + 0.8 * ((k * 5) % 7) as f64 / 6.0,
        0.1 + 0.8 * ((k * 3) % 5) as f64 / 4.0,
        0.1 + 0.8 * ((k * 2) % 3) as f64 / 2.0,
    ]
}

/// A mosaic of coloured patches and the JPEG of the same picture.
fn patches(w: usize, h: usize, pattern: [usize; 4]) -> (Vec<u16>, Vec<u8>) {
    let samples = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            (patch(x, y)[pattern[y % 2 * 2 + x % 2]] * 4000.0) as u16
        })
        .collect();
    let rgb = (0..w * h)
        .flat_map(|i| patch(i % w, i / w).map(|v| (255.0 * v.powf(1.0 / 2.4)).round() as u8))
        .collect();
    let jpeg = Image::from_u8(w as u32, h as u32, ColorType::Rgb, rgb)
        .unwrap()
        .encode(Encode::Jpeg {
            quality: 95,
            subsampling: imagia::Subsampling::S444,
        })
        .unwrap();
    (samples, jpeg)
}

const KDC_SHIFT: usize = 64;

/// A list whose values stand 64 bytes after the position the tag points to.
fn shifted_list(tag: u16, values: &[u32]) -> Tag {
    let mut list = longs(tag, values);
    list.data.splice(0..0, [0; KDC_SHIFT]);
    list
}

fn kdc_file(w: usize, h: usize, samples: &[u16], jpeg: &[u8]) -> Vec<u8> {
    const ROWS: usize = 16;
    let row_bytes = w * 3 / 2;
    let payload = pack_bits(samples, 12, w);
    let strips = h.div_ceil(ROWS);
    let tags = |payload_at: usize| {
        let offsets: Vec<u32> = (0..strips)
            .map(|s| (payload_at + s * ROWS * row_bytes).saturating_sub(KDC_SHIFT) as u32)
            .collect();
        let counts: Vec<u32> = (0..strips)
            .map(|s| ((h - s * ROWS).min(ROWS) * row_bytes) as u32 - KDC_SHIFT as u32)
            .collect();
        vec![
            ascii(271, "EASTMAN KODAK COMPANY"),
            ascii(272, "KODAK TEST ZOOM DIGITAL CAMERA"),
            shorts(0x0116, &[ROWS as u16]),
            undefined(0xC000, jpeg.to_vec()),
            shifted_list(0xFD04, &offsets),
            shifted_list(0xFD06, &counts),
        ]
    };
    let header = b"II*\0\0\0\0\0";
    let payload_at = build_tiff(header, tags(0), &payload).len() - payload.len();
    build_tiff(header, tags(payload_at), &payload)
}

#[test]
fn kodak_kdc_takes_the_colour_phase_from_the_preview() {
    let (w, h) = (64, 40);
    for pattern in [[0, 1, 1, 2], [2, 1, 1, 0], [1, 0, 2, 1], [1, 2, 0, 1]] {
        let (samples, jpeg) = patches(w, h, pattern);
        let file = kdc_file(w, h, &samples, &jpeg);
        assert_eq!(raw::detect(&file), Some(Maker::KodakDcr));
        let mosaic = raw::decode_mosaic(&file).unwrap();
        assert_eq!((mosaic.width, mosaic.height, mosaic.bits), (w as u32, h as u32, 12));
        assert_eq!(mosaic.samples, samples);
        assert_eq!(mosaic.cfa.unwrap().pattern, pattern.map(|c| c as u8), "{pattern:?}");
    }
}

/// `(length, code)` of the bit counts 0 to 16, the table of a GH6.
const RW2_TABLE: [(u16, u16); 17] = [
    (10, 0x3FE),
    (11, 0x7FE),
    (8, 0xFE),
    (9, 0x1FE),
    (7, 0x7E),
    (4, 0xE),
    (4, 0xC),
    (3, 4),
    (3, 2),
    (2, 0),
    (3, 3),
    (3, 5),
    (4, 0xD),
    (5, 0x1E),
    (6, 0x3E),
    (12, 0xFFE),
    (12, 0xFFF),
];

/// The columns `left..left + columns` of a picture as the stream of one stripe, with its length in bits.
fn rw2_stripe(samples: &[u16], width: usize, left: usize, columns: usize, rows: usize) -> (Vec<u8>, u32) {
    let mut bits = BitWriter::default();
    let at = |x: usize, y: usize| i32::from(samples[y * width + left + x]);
    for pair in 0..rows / 2 {
        for x in 0..columns {
            for y in [2 * pair, 2 * pair + 1] {
                let base = match (x, pair) {
                    (2.., _) => at(x - 2, y),
                    (_, 0) => 0,
                    _ => at(x, y - 2),
                };
                let (count, extra) = category(at(x, y) - base);
                let (length, code) = RW2_TABLE[count as usize];
                bits.put(u32::from(code), u32::from(length));
                bits.put(extra, count);
            }
        }
    }
    (bits.lsb_first(), bits.bits.len() as u32)
}

fn counted_list(tag: u16, values: &[u32], unit: usize) -> Tag {
    let mut data = (values.len() as u16).to_le_bytes().to_vec();
    data.extend(values.iter().flat_map(|v| v.to_le_bytes()[..unit].to_vec()));
    undefined(tag, data)
}

/// A 14-bit file of two stripes; `lefts` are the first columns it claims.
fn rw2_file(w: usize, h: usize, samples: &[u16], split: usize, lefts: [u32; 2]) -> Vec<u8> {
    let first = rw2_stripe(samples, w, 0, split, h);
    let second = rw2_stripe(samples, w, split, w - split, h);
    let payload = [first.0.as_slice(), &second.0].concat();
    let table: Vec<u8> = 17_u16
        .to_le_bytes()
        .into_iter()
        .chain(
            RW2_TABLE
                .iter()
                .flat_map(|&(length, code)| [length.to_le_bytes(), code.to_le_bytes()].concat()),
        )
        .collect();
    let tags = |at: u32| {
        vec![
            ascii(271, "Panasonic"),
            ascii(272, "DC-TEST"),
            shorts(0x02, &[w as u16]),
            shorts(0x03, &[h as u16]),
            shorts(0x09, &[1]),
            shorts(0x0A, &[14]),
            shorts(0x2D, &[8]),
            undefined(0x40, table.clone()),
            counted_list(0x44, &[at, at + first.0.len() as u32], 4),
            counted_list(0x45, &lefts, 4),
            counted_list(0x46, &[first.1, second.1], 4),
            counted_list(0x47, &[split as u32, (w - split) as u32], 2),
            counted_list(0x48, &[h as u32, h as u32], 2),
            longs(0x118, &[at]),
        ]
    };
    let header = b"IIU\0\0\0\0\0";
    let payload_at = build_tiff(header, tags(0), &payload).len() - payload.len();
    build_tiff(header, tags(payload_at as u32), &payload)
}

#[test]
fn panasonic_stripes_of_huffman_coded_differences() {
    let (w, h) = (14, 6);
    let samples: Vec<u16> = (0..w * h).map(|i| (i * i * 97 % 16384) as u16).collect();
    let file = rw2_file(w, h, &samples, 6, [0, 6]);
    assert_eq!(raw::detect(&file), Some(Maker::PanasonicRw2));
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!((mosaic.width, mosaic.height, mosaic.bits), (w as u32, h as u32, 14));
    assert_eq!(mosaic.samples, samples);
    let cut = &file[..file.len() - 8];
    raw::decode_mosaic(cut).unwrap_err();
    let partial = Decode::new(cut).format(Format::Raw).partial(true).run();
    assert!(partial.is_ok(), "{partial:?}");
}

/// The end of the second stripe wraps to column 7 where `usize` has 32 bits.
#[test]
fn panasonic_stripes_past_the_last_column_are_refused() {
    let (w, h) = (14, 6);
    let samples = vec![1000_u16; w * h];
    for left in [7, u32::MAX] {
        let file = rw2_file(w, h, &samples, 6, [0, left]);
        assert!(raw::decode_mosaic(&file).is_err(), "{left}");
    }
}

enum IiqValue {
    Plain(u32),
    Block(Vec<u8>),
}

/// An IIQ with its maker directory; the row offsets (tag `0x21c`) are relative to the sensor data, which comes last.
fn iiq_file(entries: &[(u32, IiqValue)], sensor: &[u8]) -> Vec<u8> {
    let directory_at = 24_usize;
    let mut file = b"II*\0\0\0\0\0IIIICwaR".to_vec();
    file.extend((directory_at as u32 - 8).to_le_bytes());
    file.resize(directory_at, 0);
    file.extend((entries.len() as u32 + 1).to_le_bytes());
    file.extend([0; 4]);
    let mut at = directory_at + 8 + 16 * (entries.len() + 1);
    let mut blocks: Vec<u8> = Vec::new();
    let mut push = |file: &mut Vec<u8>, tag: u32, kind: u32, block: &[u8]| {
        for v in [tag, kind, block.len() as u32, at as u32 - 8] {
            file.extend(v.to_le_bytes());
        }
        blocks.extend(block);
        at += block.len();
    };
    for (tag, value) in entries {
        match value {
            IiqValue::Plain(v) => [*tag, 4, 4, *v].iter().for_each(|v| file.extend(v.to_le_bytes())),
            IiqValue::Block(b) => push(&mut file, *tag, 1, b),
        }
    }
    push(&mut file, 0x10F, 1, sensor);
    file.extend(blocks);
    save_seed(&file);
    file
}

/// Rows of 32-bit words, most significant bit first inside a word.
fn words(bits: &mut BitWriter) -> Vec<u8> {
    bits.bits.resize(bits.bits.len().next_multiple_of(32), false);
    bits.msb_first()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[a, b, c, d]| [d, c, b, a])
        .collect()
}

#[test]
fn phase_one_iiq_rows_levels_and_borders() {
    let (w, h) = (10_u32, 4_u32);
    let samples: Vec<u16> = (0..w * h).map(|i| (i * 397 % 16384) as u16).collect();
    let mut sensor = Vec::new();
    let mut starts = vec![0_u32; h as usize];
    // The rows are stored from the last to the first.
    for y in (0..h as usize).rev() {
        starts[y] = sensor.len() as u32;
        let mut bits = BitWriter::default();
        // Five zeros and a zero choose plain values of 16 bits for the even, then for the odd columns.
        bits.put(0, 12);
        for &s in &samples[y * w as usize..(y + 1) * w as usize] {
            bits.put(u32::from(s), 16);
        }
        sensor.extend(words(&mut bits));
    }
    let floats = |v: &[f32]| IiqValue::Block(v.iter().flat_map(|f| f.to_le_bytes()).collect());
    let shorts = |v: &[i16]| IiqValue::Block(v.iter().flat_map(|f| f.to_le_bytes()).collect());
    let entries = [
        (0x100, IiqValue::Plain(1)),
        (0x107, floats(&[2.0, 1.0, 1.6])),
        (0x108, IiqValue::Plain(w)),
        (0x109, IiqValue::Plain(h)),
        (0x10A, IiqValue::Plain(2)),
        (0x10B, IiqValue::Plain(1)),
        (0x10C, IiqValue::Plain(6)),
        (0x10D, IiqValue::Plain(100)),
        (0x10E, IiqValue::Plain(3)),
        (
            0x21C,
            IiqValue::Block(starts.iter().flat_map(|s| s.to_le_bytes()).collect()),
        ),
        (0x21D, IiqValue::Plain(1024)),
        (0x223, shorts(&[9, 9, 2, 4, -6, -6, 0, 1])),
    ];
    let file = iiq_file(&entries, &sensor);
    assert_eq!(raw::detect(&file), Some(Maker::PhaseOneIiq));
    let mosaic = raw::decode_mosaic(&file).unwrap();
    assert_eq!((mosaic.width, mosaic.height, mosaic.make.as_str()), (w, h, "Phase One"));
    let scaled: Vec<u16> = samples.iter().map(|s| s * 4).collect();
    assert_eq!(mosaic.samples, scaled);
    assert_eq!(mosaic.active_area, [1, 2, h, 8]);
    assert_eq!(mosaic.black, [1024.0; 4]);
    assert_eq!(mosaic.black_delta_v, [-3.0, 6.0, -0.5]);
    assert_eq!(mosaic.as_shot_neutral[..2], [0.5, 1.0]);
    assert!((mosaic.as_shot_neutral[2] - 0.625).abs() < 1e-6);
    assert_eq!(mosaic.orientation, 6);
}

/// The differences and the square curve of IIQ S: the codes 0 and 255 are the ends of the curve, 252 is `252 * 252 / 3.969 = 16000`.
#[test]
fn phase_one_iiq_small_follows_the_square_curve() {
    let mut bits = BitWriter::default();
    // One zero, a one and a zero: 8 bits for the even columns, the same for the odd ones.
    for _ in 0..2 {
        bits.put(0b010, 3);
    }
    // A field is the difference plus 127.
    for field in [127, 127 + 63, 127 + 126, 127 + 63, 127 + 126, 127 + 126, 127 + 3, 127] {
        bits.put(field, 8);
    }
    let entries = [
        (0x108, IiqValue::Plain(8)),
        (0x109, IiqValue::Plain(2)),
        (0x10E, IiqValue::Plain(5)),
        (0x21C, IiqValue::Block(vec![0; 8])),
    ];
    let mosaic = raw::decode_mosaic(&iiq_file(&entries, &words(&mut bits))).unwrap();
    // The even columns are the codes 0, 126, 252, 255, the odd ones 63, 126, 252, 252.
    let row = [0, 1000, 4000, 4000, 16000, 16000, 16383, 16000].map(|v| v * 4);
    assert_eq!(mosaic.samples, [row, row].concat());
}
