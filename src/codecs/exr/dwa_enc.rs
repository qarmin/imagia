//! DWAA and DWAB encoding, the inverse of `dwa::decode`: R, G and B (half) become Y, Cb, Cr in a gamma-like space, every 8x8
//! block is transformed with an orthonormal DCT and each coefficient is rounded to the half with the most zero mantissa
//! bits inside an error tolerance (the JPEG quantisation tables scaled by the quality level). Other half channels named
//! Y, BY or RY take the same path alone, A is run-length coded, everything else (and all FLOAT channels) is deflated as is.

use super::{
    Channel,
    dwa::{END_OF_BLOCK, HEADER_SIZES, LOSSY_DCT, RLE, UNKNOWN, ZIGZAG, classify, lossy_groups, parse_rules},
    f32_to_half, half_to_f32,
    piz::huffman_encode,
    reorder_and_predict, rle_encode,
};
use crate::prelude::*;

const LEVEL_SCALE: f32 = 100_000.0;
const VERSION: i64 = 2;
const AC_HUFFMAN: i64 = 0;
const AC_ZLIB: i64 = 1;
const ZLIB_LEVEL: u8 = 6;
const HALF_TYPE: u8 = 1;
const GAMMA: f32 = 2.2;
const ZERO_RUN_MARK: u16 = 0xFF00;
const MAX_DROPPED_BITS: u16 = 10;
const BLOCK: usize = 8;
const RULES: [(&str, i32, u8); 7] = [
    ("R", 0, LOSSY_DCT),
    ("G", 1, LOSSY_DCT),
    ("B", 2, LOSSY_DCT),
    ("Y", -1, LOSSY_DCT),
    ("BY", -1, LOSSY_DCT),
    ("RY", -1, LOSSY_DCT),
    ("A", -1, RLE),
];

#[rustfmt::skip]
const LUMA_TABLE: [f32; 64] = [
    16.0, 11.0, 10.0, 16.0, 24.0, 40.0, 51.0, 61.0,
    12.0, 12.0, 14.0, 19.0, 26.0, 58.0, 60.0, 55.0,
    14.0, 13.0, 16.0, 24.0, 40.0, 57.0, 69.0, 56.0,
    14.0, 17.0, 22.0, 29.0, 51.0, 87.0, 80.0, 62.0,
    18.0, 22.0, 37.0, 56.0, 68.0, 109.0, 103.0, 77.0,
    24.0, 35.0, 55.0, 64.0, 81.0, 104.0, 113.0, 92.0,
    49.0, 64.0, 78.0, 87.0, 103.0, 121.0, 120.0, 101.0,
    72.0, 92.0, 95.0, 98.0, 112.0, 100.0, 103.0, 99.0,
];

fn chroma_table() -> [f32; 64] {
    core::array::from_fn(|i| {
        let (y, x) = (i / BLOCK, i % BLOCK);
        match (y, x) {
            (0, 0) => 17.0,
            (0, 1) | (1, 0) => 18.0,
            (1, 1) => 21.0,
            (0, 2) | (2, 0) => 24.0,
            (1, 2) | (2, 1) => 26.0,
            (2, 2) => 56.0,
            (0, 3) | (3, 0) => 47.0,
            (1, 3) | (3, 1) => 66.0,
            _ => 99.0,
        }
    })
}

fn rules_bytes() -> Vec<u8> {
    let mut out = Vec::new();
    for (suffix, csc, scheme) in RULES {
        out.extend_from_slice(suffix.as_bytes());
        out.push(0);
        out.push((((csc + 1) as u8) << 4) | (scheme << 2));
        out.push(HALF_TYPE);
    }
    out
}

fn linear_to_nonlinear(x: f32) -> f32 {
    let magnitude = x.abs();
    let value = if magnitude <= 1.0 {
        magnitude.powf(1.0 / GAMMA)
    } else {
        magnitude.ln() / GAMMA + 1.0
    };
    value.copysign(x)
}

fn dct_matrix() -> [[f32; BLOCK]; BLOCK] {
    core::array::from_fn(|k| {
        let scale = if k == 0 { 0.125f32.sqrt() } else { 0.5 };
        core::array::from_fn(|n| scale * ((2 * n + 1) as f32 * k as f32 * core::f32::consts::PI / 16.0).cos())
    })
}

fn forward_dct(matrix: &[[f32; BLOCK]; BLOCK], block: &[f32; 64]) -> [f32; 64] {
    let mut rows = [0f32; 64];
    for y in 0..BLOCK {
        for k in 0..BLOCK {
            rows[y * BLOCK + k] = (0..BLOCK).map(|n| matrix[k][n] * block[y * BLOCK + n]).sum();
        }
    }
    let mut out = [0f32; 64];
    for x in 0..BLOCK {
        for k in 0..BLOCK {
            out[k * BLOCK + x] = (0..BLOCK).map(|n| matrix[k][n] * rows[n * BLOCK + x]).sum();
        }
    }
    out
}

/// The half within `tolerance` of `value` that has the most low mantissa bits cleared (zero when `value` is within it).
fn quantise(value: f32, tolerance: f32) -> u16 {
    if value.abs() <= tolerance {
        return 0;
    }
    let exact = f32_to_half(value);
    let sign = exact & 0x8000;
    let magnitude = exact & 0x7FFF;
    for dropped in (1..=MAX_DROPPED_BITS).rev() {
        let rounded = (magnitude + (1 << (dropped - 1))) & !((1 << dropped) - 1);
        if rounded < 0x7C00 && (half_to_f32(rounded | sign) - value).abs() <= tolerance {
            return rounded | sign;
        }
    }
    exact
}

fn to_nonlinear(bits: u16) -> f32 {
    if bits & 0x7C00 == 0x7C00 {
        0.0
    } else {
        linear_to_nonlinear(half_to_f32(bits))
    }
}

struct Streams {
    ac: Vec<u16>,
    dc: Vec<u16>,
}

fn encode_group(planes: &[&[u16]], w: usize, h: usize, level: f32, streams: &mut Streams) {
    let (blocks_x, blocks_y) = (w.div_ceil(BLOCK), h.div_ceil(BLOCK));
    let components = planes.len();
    let matrix = dct_matrix();
    let base = level / LEVEL_SCALE;
    let chroma = chroma_table();
    let first_dc = streams.dc.len();
    streams.dc.resize(first_dc + components * blocks_x * blocks_y, 0);
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let mut pixels = [[0f32; 64]; 3];
            for (c, plane) in planes.iter().enumerate() {
                for y in 0..BLOCK {
                    for x in 0..BLOCK {
                        let (px, py) = ((bx * BLOCK + x).min(w - 1), (by * BLOCK + y).min(h - 1));
                        pixels[c][y * BLOCK + x] = to_nonlinear(plane[py * w + px]);
                    }
                }
            }
            if components == 3 {
                for i in 0..64 {
                    let [r, g, b] = [pixels[0][i], pixels[1][i], pixels[2][i]];
                    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    pixels[0][i] = y;
                    pixels[1][i] = (b - y) / 1.8556;
                    pixels[2][i] = (r - y) / 1.5747;
                }
            }
            for c in 0..components {
                let table = if c == 0 { &LUMA_TABLE } else { &chroma };
                let coefficients = forward_dct(&matrix, &pixels[c]);
                let quantised: [u16; 64] =
                    core::array::from_fn(|k| quantise(coefficients[ZIGZAG[k]], base * table[ZIGZAG[k]]));
                streams.dc[first_dc + c * blocks_x * blocks_y + by * blocks_x + bx] = quantised[0];
                let mut zeros = 0u16;
                for &bits in &quantised[1..] {
                    if bits == 0 {
                        zeros += 1;
                    } else {
                        if zeros > 0 {
                            streams.ac.push(ZERO_RUN_MARK | zeros);
                            zeros = 0;
                        }
                        streams.ac.push(bits);
                    }
                }
                if zeros > 0 {
                    streams.ac.push(END_OF_BLOCK);
                }
            }
        }
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    if data.is_empty() {
        Vec::new()
    } else {
        miniz_oxide::deflate::compress_to_vec_zlib(data, ZLIB_LEVEL)
    }
}

fn words_to_bytes(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// `raw` holds the rows of a block, channel by channel inside a row, `names` sorted as in the file.
pub(super) fn encode(raw: &[u8], half: bool, names: &[&str], w: usize, h: usize, level: f32) -> Vec<u8> {
    let size = if half { 2 } else { 4 };
    let channels: Vec<Channel> = names
        .iter()
        .map(|name| Channel {
            name: name.as_bytes().to_vec(),
            kind: if half { i32::from(HALF_TYPE) } else { 2 },
            linear: false,
        })
        .collect();
    let rules_data = rules_bytes();
    let rules = parse_rules(&rules_data).unwrap_or_default();
    let classes: Vec<_> = channels.iter().map(|c| classify(c, &rules)).collect();
    let line = w * size;
    let plane = |index: usize| -> Vec<u8> {
        (0..h)
            .flat_map(|y| {
                let start = (y * channels.len() + index) * line;
                raw[start..start + line].iter().copied()
            })
            .collect()
    };

    let (mut unknown, mut run_length) = (Vec::new(), Vec::new());
    let mut lossy: Vec<Vec<u16>> = vec![Vec::new(); channels.len()];
    for (index, class) in classes.iter().enumerate() {
        let bytes = plane(index);
        match class.scheme {
            LOSSY_DCT => {
                lossy[index] = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| u16::from_le_bytes(*b))
                    .collect();
            }
            RLE => {
                let count = bytes.len() / size;
                run_length.extend((0..bytes.len()).map(|i| bytes[(i % count) * size + i / count]));
            }
            _ => unknown.extend_from_slice(&bytes),
        }
    }
    debug_assert!(
        classes
            .iter()
            .all(|c| c.scheme == LOSSY_DCT || c.scheme == RLE || c.scheme == UNKNOWN)
    );

    let mut streams = Streams {
        ac: Vec::new(),
        dc: Vec::new(),
    };
    for group in lossy_groups(&channels, &classes) {
        let planes: Vec<&[u16]> = group.iter().map(|&i| lossy[i].as_slice()).collect();
        encode_group(&planes, w, h, level, &mut streams);
    }

    let unknown_packed = deflate(&unknown);
    let (ac_method, ac_packed) = if streams.ac.is_empty() {
        (AC_HUFFMAN, Vec::new())
    } else {
        let huffman = huffman_encode(&streams.ac);
        let zlib = deflate(&words_to_bytes(&streams.ac));
        if zlib.len() < huffman.len() {
            (AC_ZLIB, zlib)
        } else {
            (AC_HUFFMAN, huffman)
        }
    };
    let dc_packed = deflate(&reorder_and_predict(&words_to_bytes(&streams.dc)));
    let run_encoded = rle_encode(&run_length);
    let run_packed = deflate(&run_encoded);

    let sizes: [i64; HEADER_SIZES] = [
        VERSION,
        unknown.len() as i64,
        unknown_packed.len() as i64,
        ac_packed.len() as i64,
        dc_packed.len() as i64,
        run_packed.len() as i64,
        run_encoded.len() as i64,
        run_length.len() as i64,
        streams.ac.len() as i64,
        streams.dc.len() as i64,
        ac_method,
    ];
    let mut out: Vec<u8> = sizes.iter().flat_map(|v| v.to_le_bytes()).collect();
    out.extend_from_slice(&((rules_data.len() + 2) as u16).to_le_bytes());
    out.extend_from_slice(&rules_data);
    for part in [&unknown_packed, &ac_packed, &dc_packed, &run_packed] {
        out.extend_from_slice(part);
    }
    out
}
