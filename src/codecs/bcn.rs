//! BC1-BC7 block decoders (DirectX texture compression), used by the DDS, VTF and KTX readers.

fn expand565(v: u16) -> [u8; 3] {
    let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
    [
        ((r << 3) | (r >> 2)) as u8,
        ((g << 2) | (g >> 4)) as u8,
        ((b << 3) | (b >> 2)) as u8,
    ]
}

pub(crate) fn bc1_block(block: &[u8], force_opaque: bool) -> ([[u8; 4]; 16], bool) {
    let (c0, c1) = (
        u16::from_le_bytes([block[0], block[1]]),
        u16::from_le_bytes([block[2], block[3]]),
    );
    let (a, b) = (expand565(c0), expand565(c1));
    let mix = |wa: u32, wb: u32, div: u32| -> [u8; 3] {
        std::array::from_fn(|i| ((wa * u32::from(a[i]) + wb * u32::from(b[i])) / div) as u8)
    };
    let four = c0 > c1 || force_opaque;
    let palette = [
        [a[0], a[1], a[2], 255],
        [b[0], b[1], b[2], 255],
        if four {
            let m = mix(2, 1, 3);
            [m[0], m[1], m[2], 255]
        } else {
            let m = mix(1, 1, 2);
            [m[0], m[1], m[2], 255]
        },
        if four {
            let m = mix(1, 2, 3);
            [m[0], m[1], m[2], 255]
        } else {
            [0, 0, 0, 0]
        },
    ];
    let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let mut out = [[0; 4]; 16];
    let mut punch = false;
    for (i, px) in out.iter_mut().enumerate() {
        let index = (bits >> (2 * i)) & 3;
        *px = palette[index as usize];
        punch |= px[3] == 0;
    }
    (out, punch)
}

pub(crate) fn bc4_block(block: &[u8]) -> [u8; 16] {
    let (a0, a1) = (u32::from(block[0]), u32::from(block[1]));
    let palette: [u8; 8] = if a0 > a1 {
        std::array::from_fn(|i| match i {
            0 => a0 as u8,
            1 => a1 as u8,
            k => (((8 - k as u32) * a0 + (k as u32 - 1) * a1) / 7) as u8,
        })
    } else {
        std::array::from_fn(|i| match i {
            0 => a0 as u8,
            1 => a1 as u8,
            6 => 0,
            7 => 255,
            k => (((6 - k as u32) * a0 + (k as u32 - 1) * a1) / 5) as u8,
        })
    };
    let bits = block[2..8].iter().rev().fold(0u64, |acc, &b| (acc << 8) | u64::from(b));
    std::array::from_fn(|i| palette[((bits >> (3 * i)) & 7) as usize])
}

/// Signed BC4 (SNORM) block with the -1..1 range mapped to 0..255 (-127 is 0, 127 is 255).
pub(crate) fn bc4_block_signed(block: &[u8]) -> [u8; 16] {
    let (a0, a1) = (
        f32::from(block[0] as i8).max(-127.0),
        f32::from(block[1] as i8).max(-127.0),
    );
    let palette: [f32; 8] = if a0 > a1 {
        std::array::from_fn(|i| match i {
            0 => a0,
            1 => a1,
            k => ((8 - k) as f32 * a0 + (k - 1) as f32 * a1) / 7.0,
        })
    } else {
        std::array::from_fn(|i| match i {
            0 => a0,
            1 => a1,
            6 => -127.0,
            7 => 127.0,
            k => ((6 - k) as f32 * a0 + (k - 1) as f32 * a1) / 5.0,
        })
    };
    let bits = block[2..8].iter().rev().fold(0u64, |acc, &b| (acc << 8) | u64::from(b));
    std::array::from_fn(|i| {
        let v = palette[((bits >> (3 * i)) & 7) as usize];
        ((v + 127.0) * 255.0 / 254.0).round() as u8
    })
}

struct Bits<'a> {
    block: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn read(&mut self, count: usize) -> u32 {
        let mut v = 0;
        for i in 0..count {
            let bit = (self.block[self.pos >> 3] >> (self.pos & 7)) & 1;
            v |= u32::from(bit) << i;
            self.pos += 1;
        }
        v
    }
}

const PARTITIONS_2: [u16; 64] = [
    52428, 34952, 61166, 60616, 51328, 65260, 65224, 60544, 51200, 65516, 65152, 59392, 65512, 65280, 65520, 61440,
    63248, 142, 28928, 2254, 140, 29456, 12544, 36046, 2188, 12560, 26214, 13932, 6120, 4080, 29070, 14748, 43690,
    61680, 23130, 13260, 15420, 21930, 38550, 42330, 29646, 5064, 12876, 15324, 27030, 49980, 39270, 1632, 626, 1252,
    20032, 10016, 51510, 37740, 14790, 25500, 37686, 40134, 33150, 59160, 52464, 4044, 30532, 60962,
];
const PARTITIONS_3: [[u16; 2]; 64] = [
    [2252, 62976],
    [36040, 29440],
    [52352, 13072],
    [60416, 206],
    [13056, 52224],
    [204, 52224],
    [65280, 204],
    [52428, 13056],
    [3840, 61440],
    [4080, 61440],
    [240, 65280],
    [17476, 34952],
    [26214, 34952],
    [8738, 52428],
    [4972, 60544],
    [140, 29456],
    [14024, 51200],
    [2254, 12544],
    [13104, 52416],
    [61440, 3276],
    [238, 60928],
    [34952, 30464],
    [8896, 52224],
    [17456, 13056],
    [3106, 204],
    [836, 64648],
    [27030, 1632],
    [39264, 26112],
    [816, 51340],
    [102, 63744],
    [49708, 3264],
    [35840, 29456],
    [4864, 60544],
    [50176, 2254],
    [76, 60544],
    [8738, 17476],
    [240, 3840],
    [9362, 18724],
    [10562, 17044],
    [49932, 3120],
    [49212, 960],
    [170, 65280],
    [43520, 21760],
    [12336, 52428],
    [49344, 3084],
    [37008, 26214],
    [40970, 4080],
    [43680, 21840],
    [2730, 61440],
    [57568, 3598],
    [28784, 34952],
    [26208, 39312],
    [3808, 57358],
    [1904, 34952],
    [1638, 61440],
    [26112, 39168],
    [102, 65280],
    [3264, 49164],
    [816, 52428],
    [24576, 36864],
    [32896, 2056],
    [4112, 61166],
    [10, 65520],
    [2254, 29456],
];
const ANCHOR_2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2,
    15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
];
const ANCHOR_3_1: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15, 8, 15, 3,
    5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
];
const ANCHOR_3_2: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8,
    15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

pub(super) const WEIGHTS_2: [u32; 4] = [0, 21, 43, 64];
pub(super) const WEIGHTS_3: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const WEIGHTS_4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

fn weight(index: u32, bits: usize) -> u32 {
    match bits {
        2 => WEIGHTS_2[index as usize],
        3 => WEIGHTS_3[index as usize],
        _ => WEIGHTS_4[index as usize],
    }
}

struct Mode {
    subsets: usize,
    partition_bits: usize,
    rotation_bits: usize,
    index_select: bool,
    color_bits: usize,
    alpha_bits: usize,
    endpoint_p: bool,
    shared_p: bool,
    index_bits: usize,
    index2_bits: usize,
}

const fn mode(
    subsets: usize,
    partition_bits: usize,
    rotation_bits: usize,
    index_select: bool,
    color_bits: usize,
    alpha_bits: usize,
    endpoint_p: bool,
    shared_p: bool,
    index_bits: usize,
    index2_bits: usize,
) -> Mode {
    Mode {
        subsets,
        partition_bits,
        rotation_bits,
        index_select,
        color_bits,
        alpha_bits,
        endpoint_p,
        shared_p,
        index_bits,
        index2_bits,
    }
}

const MODES: [Mode; 8] = [
    mode(3, 4, 0, false, 4, 0, true, false, 3, 0),
    mode(2, 6, 0, false, 6, 0, false, true, 3, 0),
    mode(3, 6, 0, false, 5, 0, false, false, 2, 0),
    mode(2, 6, 0, false, 7, 0, true, false, 2, 0),
    mode(1, 0, 2, true, 5, 6, false, false, 2, 3),
    mode(1, 0, 2, false, 7, 8, false, false, 2, 2),
    mode(1, 0, 0, false, 7, 7, true, false, 4, 0),
    mode(2, 6, 0, false, 5, 5, true, false, 2, 0),
];

pub(super) fn subset_of(subsets: usize, partition: usize, pixel: usize) -> usize {
    match subsets {
        1 => 0,
        2 => usize::from((PARTITIONS_2[partition] >> pixel) & 1),
        _ => {
            let [one, two] = PARTITIONS_3[partition];
            if (one >> pixel) & 1 == 1 {
                1
            } else if (two >> pixel) & 1 == 1 {
                2
            } else {
                0
            }
        }
    }
}

pub(super) fn anchor(subsets: usize, partition: usize, subset: usize) -> usize {
    match (subsets, subset) {
        (_, 0) => 0,
        (2, _) => usize::from(ANCHOR_2[partition]),
        (_, 1) => usize::from(ANCHOR_3_1[partition]),
        _ => usize::from(ANCHOR_3_2[partition]),
    }
}

fn expand(value: u32, bits: usize) -> u32 {
    let shifted = value << (8 - bits);
    shifted | (shifted >> bits)
}

fn lerp(a: u32, b: u32, w: u32) -> u8 {
    ((a * (64 - w) + b * w + 32) >> 6) as u8
}

/// Decodes one BC7 block to RGBA, row-major. A reserved mode yields transparent black.
pub(super) fn bc7_block(block: &[u8]) -> [[u8; 4]; 16] {
    let first = block[0];
    if first == 0 {
        return [[0; 4]; 16];
    }
    let number = first.trailing_zeros() as usize;
    let m = &MODES[number];
    let mut bits = Bits { block, pos: number + 1 };
    let partition = bits.read(m.partition_bits) as usize;
    let rotation = bits.read(m.rotation_bits);
    let index_select = m.index_select && bits.read(1) == 1;
    let endpoints = m.subsets * 2;
    let mut ep = [[0u32; 4]; 6];
    for channel in 0..3 {
        for e in ep.iter_mut().take(endpoints) {
            e[channel] = bits.read(m.color_bits);
        }
    }
    for e in ep.iter_mut().take(endpoints) {
        e[3] = if m.alpha_bits > 0 { bits.read(m.alpha_bits) } else { 255 };
    }
    let mut color_width = m.color_bits;
    let mut alpha_width = m.alpha_bits;
    if m.endpoint_p || m.shared_p {
        let mut p = [0u32; 6];
        if m.endpoint_p {
            p.iter_mut().take(endpoints).for_each(|v| *v = bits.read(1));
        } else {
            for s in 0..m.subsets {
                let v = bits.read(1);
                p[2 * s] = v;
                p[2 * s + 1] = v;
            }
        }
        for (e, p) in ep.iter_mut().zip(p).take(endpoints) {
            for v in e.iter_mut().take(3) {
                *v = (*v << 1) | p;
            }
            if m.alpha_bits > 0 {
                e[3] = (e[3] << 1) | p;
            }
        }
        color_width += 1;
        if m.alpha_bits > 0 {
            alpha_width += 1;
        }
    }
    for e in ep.iter_mut().take(endpoints) {
        for v in e.iter_mut().take(3) {
            *v = expand(*v, color_width);
        }
        if m.alpha_bits > 0 {
            e[3] = expand(e[3], alpha_width);
        }
    }

    let anchors: [usize; 3] = std::array::from_fn(|s| anchor(m.subsets, partition, s));
    let mut first_indices = [0u32; 16];
    let mut second_indices = [0u32; 16];
    for (target, width) in [(&mut first_indices, m.index_bits), (&mut second_indices, m.index2_bits)] {
        if width == 0 {
            continue;
        }
        for (pixel, slot) in target.iter_mut().enumerate() {
            let subset = subset_of(m.subsets, partition, pixel);
            let is_anchor = anchors[subset] == pixel;
            *slot = bits.read(width - usize::from(is_anchor));
        }
    }

    std::array::from_fn(|pixel| {
        let subset = subset_of(m.subsets, partition, pixel);
        let (a, b) = (ep[subset * 2], ep[subset * 2 + 1]);
        let (color_index, color_bits, alpha_index, alpha_bits) = if m.index2_bits == 0 {
            (first_indices[pixel], m.index_bits, first_indices[pixel], m.index_bits)
        } else if index_select {
            (second_indices[pixel], m.index2_bits, first_indices[pixel], m.index_bits)
        } else {
            (first_indices[pixel], m.index_bits, second_indices[pixel], m.index2_bits)
        };
        let (cw, aw) = (weight(color_index, color_bits), weight(alpha_index, alpha_bits));
        let mut out = [
            lerp(a[0], b[0], cw),
            lerp(a[1], b[1], cw),
            lerp(a[2], b[2], cw),
            if m.alpha_bits > 0 { lerp(a[3], b[3], aw) } else { 255 },
        ];
        if rotation != 0 {
            out.swap(3, rotation as usize - 1);
        }
        out
    })
}

// Component ids of the BC6H endpoint fields: endpoint (w, x, y, z) * 3 + channel (r, g, b).
const RW: u8 = 0;
const GW: u8 = 1;
const BW: u8 = 2;
const RX: u8 = 3;
const GX: u8 = 4;
const BX: u8 = 5;
const RY: u8 = 6;
const GY: u8 = 7;
const BY: u8 = 8;
const RZ: u8 = 9;
const GZ: u8 = 10;
const BZ: u8 = 11;

/// A run of header bits: component, highest and lowest bit it fills, and whether the stream order is reversed.
#[derive(Clone, Copy)]
struct Field(u8, u8, u8, bool);

const fn f(id: u8, hi: u8, lo: u8) -> Field {
    Field(id, hi, lo, false)
}

const fn r(id: u8, hi: u8, lo: u8) -> Field {
    Field(id, hi, lo, true)
}

#[rustfmt::skip]
const BC6H_LAYOUTS: [&[Field]; 14] = [
    &[
        f(GY, 4, 4), f(BY, 4, 4), f(BZ, 4, 4), f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 4, 0), f(GZ, 4, 4),
        f(GY, 3, 0), f(GX, 4, 0), f(BZ, 0, 0), f(GZ, 3, 0), f(BX, 4, 0), f(BZ, 1, 1), f(BY, 3, 0), f(RY, 4, 0),
        f(BZ, 2, 2), f(RZ, 4, 0), f(BZ, 3, 3),
    ],
    &[
        f(GY, 5, 5), f(GZ, 4, 4), f(GZ, 5, 5), f(RW, 6, 0), f(BZ, 0, 0), f(BZ, 1, 1), f(BY, 4, 4), f(GW, 6, 0),
        f(BY, 5, 5), f(BZ, 2, 2), f(GY, 4, 4), f(BW, 6, 0), f(BZ, 3, 3), f(BZ, 5, 5), f(BZ, 4, 4), f(RX, 5, 0),
        f(GY, 3, 0), f(GX, 5, 0), f(GZ, 3, 0), f(BX, 5, 0), f(BY, 3, 0), f(RY, 5, 0), f(RZ, 5, 0),
    ],
    &[
        f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 4, 0), f(RW, 10, 10), f(GY, 3, 0), f(GX, 3, 0), f(GW, 10, 10),
        f(BZ, 0, 0), f(GZ, 3, 0), f(BX, 3, 0), f(BW, 10, 10), f(BZ, 1, 1), f(BY, 3, 0), f(RY, 4, 0), f(BZ, 2, 2),
        f(RZ, 4, 0), f(BZ, 3, 3),
    ],
    &[
        f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 3, 0), f(RW, 10, 10), f(GZ, 4, 4), f(GY, 3, 0), f(GX, 4, 0),
        f(GW, 10, 10), f(GZ, 3, 0), f(BX, 3, 0), f(BW, 10, 10), f(BZ, 1, 1), f(BY, 3, 0), f(RY, 3, 0), f(BZ, 0, 0),
        f(BZ, 2, 2), f(RZ, 3, 0), f(GY, 4, 4), f(BZ, 3, 3),
    ],
    &[
        f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 3, 0), f(RW, 10, 10), f(BY, 4, 4), f(GY, 3, 0), f(GX, 3, 0),
        f(GW, 10, 10), f(BZ, 0, 0), f(GZ, 3, 0), f(BX, 4, 0), f(BW, 10, 10), f(BY, 3, 0), f(RY, 3, 0), f(BZ, 1, 1),
        f(BZ, 2, 2), f(RZ, 3, 0), f(BZ, 4, 4), f(BZ, 3, 3),
    ],
    &[
        f(RW, 8, 0), f(BY, 4, 4), f(GW, 8, 0), f(GY, 4, 4), f(BW, 8, 0), f(BZ, 4, 4), f(RX, 4, 0), f(GZ, 4, 4),
        f(GY, 3, 0), f(GX, 4, 0), f(BZ, 0, 0), f(GZ, 3, 0), f(BX, 4, 0), f(BZ, 1, 1), f(BY, 3, 0), f(RY, 4, 0),
        f(BZ, 2, 2), f(RZ, 4, 0), f(BZ, 3, 3),
    ],
    &[
        f(RW, 7, 0), f(GZ, 4, 4), f(BY, 4, 4), f(GW, 7, 0), f(BZ, 2, 2), f(GY, 4, 4), f(BW, 7, 0), f(BZ, 3, 3),
        f(BZ, 4, 4), f(RX, 5, 0), f(GY, 3, 0), f(GX, 4, 0), f(BZ, 0, 0), f(GZ, 3, 0), f(BX, 4, 0), f(BZ, 1, 1),
        f(BY, 3, 0), f(RY, 5, 0), f(RZ, 5, 0),
    ],
    &[
        f(RW, 7, 0), f(BZ, 0, 0), f(BY, 4, 4), f(GW, 7, 0), f(GY, 5, 5), f(GY, 4, 4), f(BW, 7, 0), f(GZ, 5, 5),
        f(BZ, 4, 4), f(RX, 4, 0), f(GZ, 4, 4), f(GY, 3, 0), f(GX, 5, 0), f(GZ, 3, 0), f(BX, 4, 0), f(BZ, 1, 1),
        f(BY, 3, 0), f(RY, 4, 0), f(BZ, 2, 2), f(RZ, 4, 0), f(BZ, 3, 3),
    ],
    &[
        f(RW, 7, 0), f(BZ, 1, 1), f(BY, 4, 4), f(GW, 7, 0), f(BY, 5, 5), f(GY, 4, 4), f(BW, 7, 0), f(BZ, 5, 5),
        f(BZ, 4, 4), f(RX, 4, 0), f(GZ, 4, 4), f(GY, 3, 0), f(GX, 4, 0), f(BZ, 0, 0), f(GZ, 3, 0), f(BX, 5, 0),
        f(BY, 3, 0), f(RY, 4, 0), f(BZ, 2, 2), f(RZ, 4, 0), f(BZ, 3, 3),
    ],
    &[
        f(RW, 5, 0), f(GZ, 4, 4), f(BZ, 0, 0), f(BZ, 1, 1), f(BY, 4, 4), f(GW, 5, 0), f(GY, 5, 5), f(BY, 5, 5),
        f(BZ, 2, 2), f(GY, 4, 4), f(BW, 5, 0), f(GZ, 5, 5), f(BZ, 3, 3), f(BZ, 5, 5), f(BZ, 4, 4), f(RX, 5, 0),
        f(GY, 3, 0), f(GX, 5, 0), f(GZ, 3, 0), f(BX, 5, 0), f(BY, 3, 0), f(RY, 5, 0), f(RZ, 5, 0),
    ],
    &[f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 9, 0), f(GX, 9, 0), f(BX, 9, 0)],
    &[
        f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 8, 0), f(RW, 10, 10), f(GX, 8, 0), f(GW, 10, 10), f(BX, 8, 0),
        f(BW, 10, 10),
    ],
    &[
        f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 7, 0), r(RW, 11, 10), f(GX, 7, 0), r(GW, 11, 10), f(BX, 7, 0),
        r(BW, 11, 10),
    ],
    &[
        f(RW, 9, 0), f(GW, 9, 0), f(BW, 9, 0), f(RX, 3, 0), r(RW, 15, 10), f(GX, 3, 0), r(GW, 15, 10), f(BX, 3, 0),
        r(BW, 15, 10),
    ],
];

/// Bits of the mode field (2 or 5) to the layout index, `None` for reserved modes.
fn bc6h_mode(first: u8) -> Option<(usize, usize)> {
    match first & 3 {
        0 => return Some((0, 2)),
        1 => return Some((1, 2)),
        _ => {}
    }
    let index = match first & 31 {
        2 => 2,
        6 => 3,
        10 => 4,
        14 => 5,
        18 => 6,
        22 => 7,
        26 => 8,
        30 => 9,
        3 => 10,
        7 => 11,
        11 => 12,
        15 => 13,
        _ => return None,
    };
    Some((index, 5))
}

const BC6H_WIDTH: [u32; 14] = [10, 7, 11, 11, 11, 9, 8, 8, 8, 6, 10, 11, 12, 16];
const BC6H_DELTA: [[u32; 3]; 14] = [
    [5, 5, 5],
    [6, 6, 6],
    [5, 4, 4],
    [4, 5, 4],
    [4, 4, 5],
    [5, 5, 5],
    [6, 5, 5],
    [5, 6, 5],
    [5, 5, 6],
    [6, 6, 6],
    [10, 10, 10],
    [9, 9, 9],
    [8, 8, 8],
    [4, 4, 4],
];

fn sign_extend(v: i32, bits: u32) -> i32 {
    let shift = 32 - bits;
    (v << shift) >> shift
}

fn unquantize(v: i32, bits: u32, signed: bool) -> i32 {
    if signed {
        if bits >= 16 {
            return v;
        }
        let (negative, magnitude) = (v < 0, v.abs());
        let m = if magnitude == 0 {
            0
        } else if magnitude >= (1 << (bits - 1)) - 1 {
            0x7FFF
        } else {
            ((magnitude << 15) + 0x4000) >> (bits - 1)
        };
        if negative { -m } else { m }
    } else if bits >= 15 {
        v
    } else if v == 0 {
        0
    } else if v == (1 << bits) - 1 {
        0xFFFF
    } else {
        ((v << 16) + 0x8000) >> bits
    }
}

fn to_half(v: i32, signed: bool) -> u16 {
    if signed {
        let scaled = (v.abs() * 31) >> 5;
        (scaled | if v < 0 { 0x8000 } else { 0 }) as u16
    } else {
        ((v * 31) >> 6) as u16
    }
}

/// Decodes one BC6H block to half-float bit patterns (RGB, row-major). A reserved mode yields zeros.
pub(super) fn bc6h_block(block: &[u8], signed: bool) -> [[u16; 3]; 16] {
    let Some((mode, mode_bits)) = bc6h_mode(block[0]) else {
        return [[0; 3]; 16];
    };
    let mut bits = Bits { block, pos: mode_bits };
    let mut values = [0i32; 12];
    for &Field(id, hi, lo, reversed) in BC6H_LAYOUTS[mode] {
        let count = u32::from(hi - lo + 1);
        let mut v = bits.read(count as usize);
        if reversed {
            v = v.reverse_bits() >> (32 - count);
        }
        values[id as usize] |= (v as i32) << lo;
    }
    let one_subset = mode >= 10;
    let partition = if one_subset { 0 } else { bits.read(5) as usize };
    let width = BC6H_WIDTH[mode];
    let transformed = mode != 9 && mode != 10;
    let mut endpoints = [[0i32; 3]; 4];
    for channel in 0..3 {
        let delta_bits = BC6H_DELTA[mode][channel];
        let mask = ((1i64 << width) - 1) as i32;
        let base = if signed {
            sign_extend(values[channel], width)
        } else {
            values[channel]
        };
        endpoints[0][channel] = base;
        for e in 1..4 {
            let raw = values[e * 3 + channel];
            if !transformed {
                endpoints[e][channel] = if signed { sign_extend(raw, width) } else { raw };
                continue;
            }
            let delta = sign_extend(raw, delta_bits);
            // not sign-extended again below 16 bits, as in bcdec: only streams with overflowing deltas differ from the specification
            let sum = (values[channel] + delta) & mask;
            endpoints[e][channel] = if signed && width >= 16 {
                sign_extend(sum, width)
            } else {
                sum
            };
        }
    }
    for e in &mut endpoints {
        for v in e.iter_mut() {
            *v = unquantize(*v, width, signed);
        }
    }

    let (index_bits, anchor_second) = if one_subset {
        (4, 0)
    } else {
        (3, usize::from(ANCHOR_2[partition]))
    };
    let indices: [u32; 16] = std::array::from_fn(|pixel| {
        let subset = if one_subset { 0 } else { subset_of(2, partition, pixel) };
        let anchor = pixel == 0 || (subset == 1 && pixel == anchor_second);
        bits.read(index_bits - usize::from(anchor))
    });
    std::array::from_fn(|pixel| {
        let subset = if one_subset { 0 } else { subset_of(2, partition, pixel) };
        let (a, b) = (endpoints[subset * 2], endpoints[subset * 2 + 1]);
        let w = weight(indices[pixel], index_bits) as i32;
        std::array::from_fn(|c| to_half((a[c] * (64 - w) + b[c] * w + 32) >> 6, signed))
    })
}

/// A half float clamped to [0, 1] as a 16-bit sample.
pub(super) fn half_to_unit_u16(h: u16) -> u16 {
    let (sign, exp, mant) = (h >> 15, i32::from((h >> 10) & 31), f32::from(h & 0x3FF));
    let value = match exp {
        _ if sign == 1 => 0.0,
        0 => mant * 2f32.powi(-24),
        31 if mant == 0.0 => 1.0,
        31 => 0.0,
        _ => (1.0 + mant / 1024.0) * 2f32.powi(exp - 15),
    };
    (value.min(1.0) * 65535.0 + 0.5) as u16
}

/// A half float (finite, infinite or NaN) as `f32`.
pub(super) fn half_to_f32(h: u16) -> f32 {
    let sign = if h >> 15 == 1 { -1.0 } else { 1.0 };
    let (exp, mant) = (i32::from((h >> 10) & 31), f32::from(h & 0x3FF));
    match exp {
        0 => sign * mant * 2f32.powi(-24),
        31 if mant == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        _ => sign * (1.0 + mant / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// A non-negative finite float as half-float bits, rounded to nearest and clamped to the largest half.
#[cfg(feature = "dds")]
pub(super) fn f32_to_half_unsigned(v: f32) -> u16 {
    let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 65504.0) };
    if v < 6.103_515_6e-5 {
        return (v * 16_777_216.0).round() as u16;
    }
    let bits = v.to_bits();
    let exp = (bits >> 23) as i32 - 127 + 15;
    let mant = bits & 0x7F_FFFF;
    let half = ((exp as u32) << 10) | (mant >> 13);
    (half + ((mant >> 12) & 1)).min(0x7BFF) as u16
}

/// One BC6H block (unsigned, mode 10: one region, 10-bit endpoints stored as they are, 4-bit indices) for 16 linear
/// RGB pixels. Endpoints are the two pixels farthest apart, indices are picked by the nearest linear value.
#[cfg(feature = "dds")]
pub(super) fn bc6h_mode10_block(pixels: &[[f32; 3]; 16]) -> [u8; 16] {
    let halves: [[u16; 3]; 16] = std::array::from_fn(|i| pixels[i].map(f32_to_half_unsigned));
    let quant = |h: u16| ((f32::from(h) - 15.5) / 31.0).round().clamp(0.0, 1023.0) as u16;
    let (mut first, mut second, mut widest) = (0, 0, -1.0f32);
    for i in 0..16 {
        for j in i + 1..16 {
            let distance: f32 = (0..3).map(|c| (pixels[i][c] - pixels[j][c]).powi(2)).sum();
            if distance > widest {
                (first, second, widest) = (i, j, distance);
            }
        }
    }
    let ends = [first, second].map(|i| halves[i].map(quant));
    let decoded = |e: u16| unquantize(i32::from(e), 10, false);
    let palette = |ends: &[[u16; 3]; 2], k: usize| -> [f32; 3] {
        let w = WEIGHTS_4[k] as i32;
        std::array::from_fn(|c| {
            let u = (decoded(ends[0][c]) * (64 - w) + decoded(ends[1][c]) * w + 32) >> 6;
            half_to_f32(to_half(u, false))
        })
    };
    let mut ends = ends;
    let mut index = [0usize; 16];
    for (i, p) in pixels.iter().enumerate() {
        index[i] = (0..16)
            .min_by(|&a, &b| {
                let error = |k: usize| -> f32 {
                    let q = palette(&ends, k);
                    (0..3).map(|c| (q[c] - p[c].clamp(0.0, 65504.0)).powi(2)).sum()
                };
                error(a).total_cmp(&error(b))
            })
            .unwrap_or(0);
    }
    if index[0] >= 8 {
        ends.swap(0, 1);
        for k in &mut index {
            *k = 15 - *k;
        }
    }
    let mut values = [0u32; 12];
    for c in 0..3 {
        values[c] = u32::from(ends[0][c]);
        values[3 + c] = u32::from(ends[1][c]);
    }
    let mut bits = 0u128;
    let mut at = 0u32;
    let mut put = |value: u32, count: u32| {
        bits |= u128::from(value & ((1u32 << count) - 1)) << at;
        at += count;
    };
    put(3, 5);
    for &Field(id, hi, lo, reversed) in BC6H_LAYOUTS[10] {
        let count = u32::from(hi - lo + 1);
        let mut v = (values[usize::from(id)] >> lo) & ((1u32 << count) - 1);
        if reversed {
            v = v.reverse_bits() >> (32 - count);
        }
        put(v, count);
    }
    for (i, &k) in index.iter().enumerate() {
        put(k as u32, if i == 0 { 3 } else { 4 });
    }
    bits.to_le_bytes()
}
