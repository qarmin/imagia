//! Block-compressed texture payloads (BC1-BC7, ETC1, ETC2, EAC) decoded into images, used by the KTX reader.
//! BC4/BC5 and RG11 give gray and RGB with a zero blue channel, EAC as 16-bit (signed values mapped from -1..1 to the
//! full range), BC6H clamped to 0..1 as 16-bit RGB (full range through `decode_float`).

use super::{bcn, etc};
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Block {
    Bc1 { alpha: bool },
    Bc2,
    Bc3,
    Bc4 { signed: bool },
    Bc5 { signed: bool },
    Bc6h { signed: bool },
    Bc7,
    Etc1,
    Etc2,
    Etc2PunchThrough,
    Etc2Eac,
    EacR11 { signed: bool },
    EacRg11 { signed: bool },
}

impl Block {
    pub(super) const fn bytes(self) -> usize {
        match self {
            Self::Bc1 { .. }
            | Self::Bc4 { .. }
            | Self::Etc1
            | Self::Etc2
            | Self::Etc2PunchThrough
            | Self::EacR11 { .. } => 8,
            _ => 16,
        }
    }

    pub(super) const fn color(self) -> ColorType {
        match self {
            Self::Bc1 { alpha: true } | Self::Bc2 | Self::Bc3 | Self::Bc7 | Self::Etc2PunchThrough | Self::Etc2Eac => {
                ColorType::Rgba
            }
            Self::Bc4 { .. } | Self::EacR11 { .. } => ColorType::Gray,
            _ => ColorType::Rgb,
        }
    }

    pub(super) const fn bits(self) -> u8 {
        match self {
            Self::Bc6h { .. } | Self::EacR11 { .. } | Self::EacRg11 { .. } => 16,
            _ => 8,
        }
    }

    /// Bytes of a `w` x `h` image of this block format.
    pub(super) fn data_size(self, w: usize, h: usize) -> Option<usize> {
        w.div_ceil(4).checked_mul(h.div_ceil(4))?.checked_mul(self.bytes())
    }

    fn pixels(self, block: &[u8]) -> [[u16; 4]; 16] {
        let half = |at: usize| -> [u8; 8] { block[at..at + 8].try_into().expect("block length") };
        let wide = |p: [[u8; 4]; 16]| p.map(|c| c.map(u16::from));
        let widen11 = |v: u16| (v << 5) | (v >> 6);
        let signed11 = |v: i16| ((i32::from(v) + 1023) * 65535 / 2046) as u16;
        match self {
            Self::Bc1 { alpha } => wide(bcn::bc1_block(block, false).0).map(|mut p| {
                if !alpha {
                    p[3] = 255;
                }
                p
            }),
            Self::Bc2 => {
                let (mut px, _) = bcn::bc1_block(&block[8..], true);
                for (i, p) in px.iter_mut().enumerate() {
                    p[3] = ((block[i / 2] >> (4 * (i % 2))) & 15) * 17;
                }
                wide(px)
            }
            Self::Bc3 => {
                let (mut px, _) = bcn::bc1_block(&block[8..], true);
                px.iter_mut().zip(bcn::bc4_block(block)).for_each(|(p, a)| p[3] = a);
                wide(px)
            }
            Self::Bc4 { signed } => {
                let decode = if signed { bcn::bc4_block_signed } else { bcn::bc4_block };
                decode(block).map(|v| [u16::from(v), 0, 0, 0])
            }
            Self::Bc5 { signed } => {
                let decode = if signed { bcn::bc4_block_signed } else { bcn::bc4_block };
                let (r, g) = (decode(block), decode(&block[8..]));
                std::array::from_fn(|i| [u16::from(r[i]), u16::from(g[i]), 0, 0])
            }
            Self::Bc6h { signed } => bcn::bc6h_block(block, signed).map(|p| {
                let [r, g, b] = p.map(bcn::half_to_unit_u16);
                [r, g, b, 0]
            }),
            Self::Bc7 => wide(bcn::bc7_block(block)),
            Self::Etc1 => wide(etc::colour_block(half(0), etc::Colour::Etc1)),
            Self::Etc2 => wide(etc::colour_block(half(0), etc::Colour::Etc2)),
            Self::Etc2PunchThrough => wide(etc::colour_block(half(0), etc::Colour::Etc2PunchThrough)),
            Self::Etc2Eac => {
                let mut px = etc::colour_block(half(8), etc::Colour::Etc2);
                px.iter_mut().zip(etc::eac_alpha(half(0))).for_each(|(p, a)| p[3] = a);
                wide(px)
            }
            Self::EacR11 { signed: false } => etc::eac_r11(half(0)).map(|r| [widen11(r), 0, 0, 0]),
            Self::EacR11 { signed: true } => etc::eac_r11_signed(half(0)).map(|r| [signed11(r), 0, 0, 0]),
            Self::EacRg11 { signed: false } => {
                let (r, g) = (etc::eac_r11(half(0)), etc::eac_r11(half(8)));
                std::array::from_fn(|i| [widen11(r[i]), widen11(g[i]), 0, 0])
            }
            Self::EacRg11 { signed: true } => {
                let (r, g) = (etc::eac_r11_signed(half(0)), etc::eac_r11_signed(half(8)));
                std::array::from_fn(|i| [signed11(r[i]), signed11(g[i]), 0, 0])
            }
        }
    }
}

fn blocks_of<'a>(codec: &'static str, block: Block, data: &'a [u8], w: usize, h: usize) -> Result<&'a [u8]> {
    let size = block
        .data_size(w, h)
        .ok_or_else(|| Error::corrupt(codec, "block data size overflow"))?;
    data.get(..size)
        .ok_or_else(|| Error::corrupt(codec, "truncated block data"))
}

fn threads_for(w: usize, h: usize, threads: usize) -> usize {
    if w * h >= crate::threading::MIN_PARALLEL_BYTES / 8 {
        threads
    } else {
        1
    }
}

/// Decodes `w` x `h` pixels of `block` format from `data` (blocks in row-major order, partial blocks at the edges).
pub(super) fn decode(
    codec: &'static str,
    block: Block,
    data: &[u8],
    w: usize,
    h: usize,
    threads: usize,
) -> Result<Image> {
    let blocks = blocks_of(codec, block, data, w, h)?;
    let (color, size) = (block.color(), block.bytes());
    let channels = color.channels();
    let blocks_x = w.div_ceil(4);
    let mut out = vec![0u16; w * h * channels];
    crate::threading::for_each_chunk_mut(&mut out, 4 * w * channels, threads_for(w, h, threads), |by, rows| {
        let height = rows.len() / (w * channels);
        for bx in 0..blocks_x {
            let pixels = block.pixels(&blocks[(by * blocks_x + bx) * size..][..size]);
            for y in 0..height {
                for x in 0..4.min(w - bx * 4) {
                    let at = (y * w + bx * 4 + x) * channels;
                    rows[at..at + channels].copy_from_slice(&pixels[y * 4 + x][..channels]);
                }
            }
        }
    });
    let pixels = if block.bits() == 8 {
        Pixels::U8(out.into_iter().map(|v| v as u8).collect())
    } else {
        Pixels::U16(out)
    };
    Image::new(w as u32, h as u32, block.bits(), color, pixels)
}

/// BC6H with its full range (signed and above 1.0) as float RGB.
pub(super) fn decode_bc6h_float(
    codec: &'static str,
    signed: bool,
    data: &[u8],
    w: usize,
    h: usize,
    threads: usize,
) -> Result<FloatImage> {
    let block = Block::Bc6h { signed };
    let blocks = blocks_of(codec, block, data, w, h)?;
    let blocks_x = w.div_ceil(4);
    let mut rgb = vec![0f32; w * h * 3];
    crate::threading::for_each_chunk_mut(&mut rgb, 4 * w * 3, threads_for(w, h, threads), |by, rows| {
        let height = rows.len() / (w * 3);
        for bx in 0..blocks_x {
            let pixels = bcn::bc6h_block(&blocks[(by * blocks_x + bx) * 16..][..16], signed);
            for y in 0..height {
                for x in 0..4.min(w - bx * 4) {
                    let at = (y * w + bx * 4 + x) * 3;
                    for (o, &half) in rows[at..at + 3].iter_mut().zip(&pixels[y * 4 + x]) {
                        *o = bcn::half_to_f32(half);
                    }
                }
            }
        }
    });
    FloatImage::new(w as u32, h as u32, ColorType::Rgb, rgb)
}
