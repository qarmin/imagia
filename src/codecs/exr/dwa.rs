//! DWAA and DWAB (lossy DCT) decoding. A block holds up to five streams: Huffman or zlib coded AC coefficients, zlib
//! coded DC coefficients, zlib coded raw channels ("unknown") and zlib coded run-length channels. R, G and B channels of
//! one layer are decoded as a Y, Cb, Cr triple; every 8x8 block is dequantised by the encoder already (the coefficients
//! are half floats), so decoding is an inverse DCT in a gamma-like space followed by the conversion to linear light.

use super::{Channel, corrupt, interleave, rle_decode, undo_predictor};
use crate::{Result, prelude::*};

pub(super) const HEADER_SIZES: usize = 11;
pub(super) const UNKNOWN: u8 = 0;
pub(super) const LOSSY_DCT: u8 = 1;
pub(super) const RLE: u8 = 2;
pub(super) const END_OF_BLOCK: u16 = 0xFF00;

#[rustfmt::skip]
pub(super) const ZIGZAG: [usize; 64] = [
     0,  1,  8, 16,  9,  2,  3, 10,
    17, 24, 32, 25, 18, 11,  4,  5,
    12, 19, 26, 33, 40, 48, 41, 34,
    27, 20, 13,  6,  7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36,
    29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46,
    53, 60, 61, 54, 47, 55, 62, 63,
];

pub(super) struct Rule {
    suffix: Vec<u8>,
    csc: i32,
    scheme: u8,
    case_insensitive: bool,
    pixel_type: u8,
}

pub(super) fn parse_rules(mut rules: &[u8]) -> Result<Vec<Rule>> {
    let mut out = Vec::new();
    while !rules.is_empty() {
        let end = rules
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| corrupt("bad DWA channel rule"))?;
        let suffix = rules[..end].to_vec();
        let [flags, pixel_type, ..] = rules[end + 1..] else {
            return Err(corrupt("bad DWA channel rule"));
        };
        out.push(Rule {
            suffix,
            csc: i32::from(flags >> 4) - 1,
            scheme: (flags >> 2) & 3,
            case_insensitive: flags & 1 != 0,
            pixel_type,
        });
        rules = &rules[end + 3..];
    }
    Ok(out)
}

pub(super) struct Class {
    pub(super) scheme: u8,
    pub(super) csc: i32,
}

pub(super) fn classify(channel: &Channel, rules: &[Rule]) -> Class {
    let name = channel.name.as_slice();
    let suffix = name.iter().rposition(|&b| b == b'.').map_or(name, |i| &name[i + 1..]);
    for rule in rules {
        let same = if rule.case_insensitive {
            rule.suffix.eq_ignore_ascii_case(suffix)
        } else {
            rule.suffix == suffix
        };
        if same && i32::from(rule.pixel_type) == channel.kind {
            return Class {
                scheme: rule.scheme,
                csc: rule.csc,
            };
        }
    }
    Class {
        scheme: UNKNOWN,
        csc: -1,
    }
}

fn inflate(data: &[u8], size: usize) -> Result<Vec<u8>> {
    if size == 0 {
        return Ok(Vec::new());
    }
    let out = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, size)
        .map_err(|_| corrupt("bad DWA zlib data"))?;
    if out.len() != size {
        return Err(corrupt("DWA stream has the wrong size"));
    }
    Ok(out)
}

fn read_sizes(packed: &[u8]) -> Result<[usize; HEADER_SIZES]> {
    let mut sizes = [0usize; HEADER_SIZES];
    let head = packed
        .get(..8 * HEADER_SIZES)
        .ok_or_else(|| corrupt("short DWA block").with_kind(crate::ErrorKind::Truncated))?;
    for (slot, bytes) in sizes.iter_mut().zip(head.as_chunks::<8>().0) {
        let value = i64::from_le_bytes(*bytes);
        *slot = usize::try_from(value).map_err(|_| corrupt("negative DWA size"))?;
    }
    Ok(sizes)
}

/// Factors of the 8x8 inverse DCT; `OpenEXR` computes them with pi as 3.14159, which shifts its output by up to a
/// half ulp, so they are kept to decode the same halves.
struct DctFactors {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    g: f32,
}

impl DctFactors {
    fn new() -> Self {
        #[allow(clippy::approx_constant)]
        const OPENEXR_PI: f32 = 3.14159;
        let factor = |n: f32, k: f32| 0.5 * (n * OPENEXR_PI / k).cos();
        Self {
            a: factor(1.0, 4.0),
            b: factor(1.0, 16.0),
            c: factor(1.0, 8.0),
            d: factor(3.0, 16.0),
            e: factor(5.0, 16.0),
            f: factor(3.0, 8.0),
            g: factor(7.0, 16.0),
        }
    }

    /// One 8-point inverse transform, in `OpenEXR`'s order of operations.
    fn pass(&self, x: [f32; 8]) -> [f32; 8] {
        let Self { a, b, c, d, e, f, g } = *self;
        let alpha = [c * x[2], f * x[2], c * x[6], f * x[6]];
        let beta = [
            b * x[1] + d * x[3] + e * x[5] + g * x[7],
            d * x[1] - g * x[3] - b * x[5] - e * x[7],
            e * x[1] - b * x[3] + g * x[5] + d * x[7],
            g * x[1] - e * x[3] + d * x[5] - b * x[7],
        ];
        let theta = [
            a * (x[0] + x[4]),
            alpha[0] + alpha[3],
            alpha[1] - alpha[2],
            a * (x[0] - x[4]),
        ];
        let gamma = [
            theta[0] + theta[1],
            theta[3] + theta[2],
            theta[3] - theta[2],
            theta[0] - theta[1],
        ];
        [
            gamma[0] + beta[0],
            gamma[1] + beta[1],
            gamma[2] + beta[2],
            gamma[3] + beta[3],
            gamma[3] - beta[3],
            gamma[2] - beta[2],
            gamma[1] - beta[1],
            gamma[0] - beta[0],
        ]
    }

    fn inverse(&self, coefficients: &[f32; 64], dc_only: bool) -> [f32; 64] {
        if dc_only {
            return [coefficients[0] * 3.535_536e-1 * 3.535_536e-1; 64];
        }
        let mut data = *coefficients;
        for row in data.as_chunks_mut::<8>().0 {
            *row = self.pass(*row);
        }
        for column in 0..8 {
            let out = self.pass(core::array::from_fn(|i| data[i * 8 + column]));
            for (i, value) in out.into_iter().enumerate() {
                data[i * 8 + column] = value;
            }
        }
        data
    }
}

/// Half float bits to f32.
fn half_to_f32(bits: u16) -> f32 {
    super::half_to_f32(bits)
}

/// Half bits of the nonlinear value to half bits of the linear one, for every half.
fn linear_table() -> &'static [u16] {
    static TABLE: crate::sync::OnceLock<Vec<u16>> = crate::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=u16::MAX)
            .map(|h| {
                if h & 0x7C00 == 0x7C00 {
                    0
                } else {
                    super::f32_to_half(nonlinear_to_linear(half_to_f32(h)))
                }
            })
            .collect()
    })
}

pub(super) fn nonlinear_to_linear(x: f32) -> f32 {
    let magnitude = x.abs();
    let linear = if magnitude <= 1.0 {
        magnitude.powf(2.2)
    } else {
        9.025_013_f32.powf(magnitude - 1.0)
    };
    linear.copysign(x)
}

/// Run-length coded planes hold all first bytes of the samples, then all second bytes, and so on.
fn unplanar(data: &[u8], width: usize) -> Vec<u8> {
    let count = data.len() / width;
    (0..data.len()).map(|i| data[(i % width) * count + i / width]).collect()
}

struct Planes<'a> {
    w: usize,
    h: usize,
    dc: &'a [u16],
    ac: &'a [u16],
    ac_at: usize,
    dct: DctFactors,
}

impl Planes<'_> {
    /// Decodes the lossy channels of one group (a Y, Cb, Cr triple or a single channel) into `out` planes of linear
    /// half values, `dc_at` being the first DC coefficient of the group.
    fn decode_group(&mut self, components: usize, dc_at: usize) -> Result<Vec<Vec<u16>>> {
        let lut = linear_table();
        let (blocks_x, blocks_y) = (self.w.div_ceil(8), self.h.div_ceil(8));
        let per_component = blocks_x * blocks_y;
        let mut planes = vec![vec![0u16; self.w * self.h]; components];
        for by in 0..blocks_y {
            for bx in 0..blocks_x {
                let mut pixels = [[0f32; 64]; 3];
                for (c, block) in pixels.iter_mut().enumerate().take(components) {
                    let mut zigzag = [0u16; 64];
                    zigzag[0] = *self
                        .dc
                        .get(dc_at + c * per_component + by * blocks_x + bx)
                        .ok_or_else(|| corrupt("short DWA DC data").with_kind(crate::ErrorKind::Truncated))?;
                    let mut k = 1;
                    while k < 64 {
                        let symbol = *self
                            .ac
                            .get(self.ac_at)
                            .ok_or_else(|| corrupt("short DWA AC data").with_kind(crate::ErrorKind::Truncated))?;
                        self.ac_at += 1;
                        if symbol == END_OF_BLOCK {
                            break;
                        }
                        if symbol >> 8 == 0xFF {
                            k += usize::from(symbol & 0xFF);
                        } else {
                            zigzag[k] = symbol;
                            k += 1;
                        }
                    }
                    let mut coefficients = [0f32; 64];
                    for (i, &bits) in zigzag.iter().enumerate() {
                        coefficients[ZIGZAG[i]] = half_to_f32(bits);
                    }
                    *block = self
                        .dct
                        .inverse(&coefficients, zigzag[1..].iter().all(|&bits| bits == 0));
                }
                if components == 3 {
                    for i in 0..64 {
                        let (y, cb, cr) = (pixels[0][i], pixels[1][i], pixels[2][i]);
                        pixels[0][i] = y + 1.5747 * cr;
                        pixels[1][i] = y - 0.1873 * cb - 0.4682 * cr;
                        pixels[2][i] = y + 1.8556 * cb;
                    }
                }
                for (c, plane) in planes.iter_mut().enumerate() {
                    for y in 0..8.min(self.h - by * 8) {
                        for x in 0..8.min(self.w - bx * 8) {
                            plane[(by * 8 + y) * self.w + bx * 8 + x] =
                                lut[usize::from(super::f32_to_half(pixels[c][y * 8 + x]))];
                        }
                    }
                }
            }
        }
        Ok(planes)
    }
}

/// Lossy channels in coding order: Y, Cb, Cr triples sharing a layer prefix (sorted by prefix), then the single channels.
pub(super) fn lossy_groups(channels: &[Channel], classes: &[Class]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut in_group = vec![false; channels.len()];
    let mut prefixes: Vec<&[u8]> = Vec::new();
    for (index, class) in classes.iter().enumerate() {
        if class.scheme == LOSSY_DCT && class.csc >= 0 {
            let name = channels[index].name.as_slice();
            let prefix = name
                .iter()
                .rposition(|&b| b == b'.')
                .map_or(&name[..0], |i| &name[..=i]);
            if !prefixes.contains(&prefix) {
                prefixes.push(prefix);
            }
        }
    }
    prefixes.sort_unstable();
    for prefix in prefixes {
        let mut triple = [usize::MAX; 3];
        for (index, class) in classes.iter().enumerate() {
            let name = channels[index].name.as_slice();
            let own = name
                .iter()
                .rposition(|&b| b == b'.')
                .map_or(&name[..0], |i| &name[..=i]);
            if class.scheme == LOSSY_DCT && own == prefix && (0..3).contains(&class.csc) {
                triple[class.csc as usize] = index;
            }
        }
        if triple.iter().all(|&i| i != usize::MAX) {
            for &i in &triple {
                in_group[i] = true;
            }
            groups.push(triple.to_vec());
        }
    }
    for (index, class) in classes.iter().enumerate() {
        if class.scheme == LOSSY_DCT && !in_group[index] {
            groups.push(vec![index]);
        }
    }
    groups
}

pub(super) fn decode(packed: &[u8], channels: &[Channel], w: usize, h: usize) -> Result<Vec<u8>> {
    let sizes = read_sizes(packed)?;
    let [
        version,
        unknown_raw,
        unknown_packed,
        ac_packed,
        dc_packed,
        rle_packed,
        rle_unpacked,
        rle_raw,
        ac_count,
        dc_count,
        ac_method,
    ] = sizes;
    if version != 2 {
        return Err(crate::Error::unsupported("exr", "DWA block version other than 2"));
    }
    let plane_bytes: usize = channels
        .iter()
        .map(super::Channel::size)
        .sum::<usize>()
        .saturating_mul(w)
        .saturating_mul(h);
    let blocks = w
        .div_ceil(8)
        .saturating_mul(h.div_ceil(8))
        .saturating_mul(channels.len());
    // Every stream is bounded by the size of the block it describes
    let plausible = unknown_raw <= plane_bytes
        && rle_raw <= plane_bytes
        && rle_unpacked <= rle_raw.saturating_mul(2).saturating_add(16)
        && ac_count <= blocks.saturating_mul(64)
        && dc_count <= blocks
        && ac_method <= 1;
    if !plausible {
        return Err(corrupt("DWA sizes do not fit the block"));
    }
    let rules_at = 8 * HEADER_SIZES;
    let rules_size = usize::from(u16::from_le_bytes(
        packed
            .get(rules_at..rules_at + 2)
            .ok_or_else(|| corrupt("short DWA block").with_kind(crate::ErrorKind::Truncated))?
            .try_into()
            .map_err(|_| corrupt("short DWA block").with_kind(crate::ErrorKind::Truncated))?,
    ));
    let rules = parse_rules(
        packed
            .get(rules_at + 2..rules_at + rules_size)
            .ok_or_else(|| corrupt("bad DWA rule size"))?,
    )?;
    let mut at = rules_at + rules_size;
    let mut take = |n: usize| -> Result<&[u8]> {
        let part = packed
            .get(at..at.checked_add(n).ok_or_else(|| corrupt("bad DWA size"))?)
            .ok_or_else(|| corrupt("truncated DWA block").with_kind(crate::ErrorKind::Truncated))?;
        at += n;
        Ok(part)
    };
    let unknown = inflate(take(unknown_packed)?, unknown_raw)?;
    let ac_data = take(ac_packed)?;
    let dc_data = take(dc_packed)?;
    let rle_data = take(rle_packed)?;

    let ac: Vec<u16> = if ac_count == 0 {
        Vec::new()
    } else if ac_method == 0 {
        super::piz::huffman_decode(ac_data, ac_count)?
    } else {
        inflate(ac_data, ac_count.checked_mul(2).ok_or_else(|| corrupt("bad DWA size"))?)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect()
    };
    let dc: Vec<u16> = {
        let mut raw = inflate(dc_data, dc_count.checked_mul(2).ok_or_else(|| corrupt("bad DWA size"))?)?;
        undo_predictor(&mut raw);
        interleave(&raw)
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect()
    };
    let rle = if rle_raw == 0 {
        Vec::new()
    } else {
        rle_decode(&inflate(rle_data, rle_unpacked)?, rle_raw)?
    };

    let classes: Vec<Class> = channels.iter().map(|c| classify(c, &rules)).collect();
    let line_bytes: usize = channels.iter().map(|c| w * c.size()).sum();
    let offsets: Vec<usize> = channels
        .iter()
        .scan(0, |at, c| {
            let here = *at;
            *at += w * c.size();
            Some(here)
        })
        .collect();
    let mut out = vec![0u8; line_bytes * h];
    let mut put_plane = |index: usize, plane: &[u8]| {
        let row = w * channels[index].size();
        for (y, line) in plane.chunks_exact(row).enumerate().take(h) {
            let start = y * line_bytes + offsets[index];
            out[start..start + row].copy_from_slice(line);
        }
    };

    let (mut unknown_at, mut rle_at) = (0usize, 0usize);
    for (index, class) in classes.iter().enumerate() {
        let size = w * h * channels[index].size();
        match class.scheme {
            LOSSY_DCT => {}
            RLE => {
                let planar = rle
                    .get(rle_at..rle_at + size)
                    .ok_or_else(|| corrupt("short DWA RLE data").with_kind(crate::ErrorKind::Truncated))?;
                put_plane(index, &unplanar(planar, channels[index].size()));
                rle_at += size;
            }
            _ => {
                put_plane(
                    index,
                    unknown
                        .get(unknown_at..unknown_at + size)
                        .ok_or_else(|| corrupt("short DWA raw data").with_kind(crate::ErrorKind::Truncated))?,
                );
                unknown_at += size;
            }
        }
    }

    let groups = lossy_groups(channels, &classes);

    let mut planes = Planes {
        w,
        h,
        dc: &dc,
        ac: &ac,
        ac_at: 0,
        dct: DctFactors::new(),
    };
    let mut dc_at = 0;
    for group in groups {
        let decoded = planes.decode_group(group.len(), dc_at)?;
        dc_at += group.len() * w.div_ceil(8) * h.div_ceil(8);
        for (&index, plane) in group.iter().zip(&decoded) {
            let bytes: Vec<u8> = if channels[index].is_half() {
                plane.iter().flat_map(|&bits| bits.to_le_bytes()).collect()
            } else {
                plane.iter().flat_map(|&bits| half_to_f32(bits).to_le_bytes()).collect()
            };
            put_plane(index, &bytes);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_channel_is_copied_per_plane() {
        let d = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/exr_dwa/extra-channel-z.exr"
        ))
        .unwrap();
        let mut at = 8;
        loop {
            let e = at + d[at..].iter().position(|&b| b == 0).unwrap();
            if e == at {
                at += 1;
                break;
            }
            at = e + 1;
            at += d[at..].iter().position(|&b| b == 0).unwrap() + 1;
            let n = i32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize;
            at += 4 + n;
        }
        let o = u64::from_le_bytes(d[at..at + 8].try_into().unwrap()) as usize;
        let size = i32::from_le_bytes(d[o + 4..o + 8].try_into().unwrap()) as usize;
        let chunk = &d[o + 8..o + 8 + size];
        let channels: Vec<Channel> = ["A", "B", "G", "R", "Z"]
            .iter()
            .map(|n| Channel {
                name: n.as_bytes().to_vec(),
                kind: 1,
                linear: false,
            })
            .collect();
        let out = decode(chunk, &channels, 70, 32).unwrap();
        let line = 5 * 70 * 2;
        let z = &out[4 * 70 * 2..5 * 70 * 2];
        for (x, b) in z.chunks(2).enumerate() {
            let got = half_to_f32(u16::from_le_bytes([b[0], b[1]]));
            assert!((got - (x as f32 + 0.5) / 70.0).abs() < 0.01, "x {x}: {got}");
        }
        assert_eq!(out.len(), line * 32);
    }
}
