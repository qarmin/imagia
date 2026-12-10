//! PKM container of ETC textures: `PKM 10` or `PKM 20`, texture type, padded and real sizes in big-endian 16-bit
//! fields, then 4x4 blocks in row-major order. Decodes ETC1, ETC2 RGB, ETC2 RGBA (EAC alpha), ETC2 RGBA1 and EAC
//! R11/RG11 (as 16-bit gray and RGB with zero blue); the encoder writes ETC1 individual blocks (flip 0) only, lossy.

use super::{DecodeOptions, etc};
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "pkm";
const HEADER: usize = 16;
const BLOCK: usize = 8;

/// The PKM texture types this decoder reads; numbers follow etcpack's `ETC2PACKAGE_*` list.
#[derive(Clone, Copy)]
enum Texture {
    Etc1,
    Etc2Rgb,
    Etc2Rgba,
    Etc2PunchThrough,
    R11,
    Rg11,
}

impl Texture {
    fn from_type(value: usize) -> Result<Self> {
        Ok(match value {
            0 => Self::Etc1,
            1 => Self::Etc2Rgb,
            3 => Self::Etc2Rgba,
            4 => Self::Etc2PunchThrough,
            5 => Self::R11,
            6 => Self::Rg11,
            _ => {
                return Err(Error::unsupported(
                    CODEC,
                    "texture types other than ETC1, ETC2 RGB/RGBA/RGBA1, R11 and RG11",
                ));
            }
        })
    }

    const fn block_size(self) -> usize {
        match self {
            Self::Etc2Rgba | Self::Rg11 => 16,
            _ => BLOCK,
        }
    }

    const fn color(self) -> ColorType {
        match self {
            Self::Etc1 | Self::Etc2Rgb | Self::Rg11 => ColorType::Rgb,
            Self::Etc2Rgba | Self::Etc2PunchThrough => ColorType::Rgba,
            Self::R11 => ColorType::Gray,
        }
    }

    const fn bits(self) -> u8 {
        match self {
            Self::R11 | Self::Rg11 => 16,
            _ => 8,
        }
    }

    /// Decodes one block into 16 pixels of `color().channels()` samples, widened to u16.
    fn decode_block(self, block: &[u8]) -> [[u16; 4]; 16] {
        let half = |at: usize| -> [u8; BLOCK] { block[at..at + BLOCK].try_into().expect("block length") };
        let widen11 = |v: u16| (v << 5) | (v >> 6);
        let colour = |kind| etc::colour_block(half(0), kind).map(|p| p.map(u16::from));
        match self {
            Self::Etc1 => colour(etc::Colour::Etc1),
            Self::Etc2Rgb => colour(etc::Colour::Etc2),
            Self::Etc2PunchThrough => colour(etc::Colour::Etc2PunchThrough),
            Self::Etc2Rgba => {
                let alpha = etc::eac_alpha(half(0));
                let mut pixels = etc::colour_block(half(BLOCK), etc::Colour::Etc2).map(|p| p.map(u16::from));
                for (pixel, a) in pixels.iter_mut().zip(alpha) {
                    pixel[3] = u16::from(a);
                }
                pixels
            }
            Self::R11 => etc::eac_r11(half(0)).map(|r| [widen11(r), 0, 0, 0]),
            Self::Rg11 => {
                let (r, g) = (etc::eac_r11(half(0)), etc::eac_r11(half(BLOCK)));
                std::array::from_fn(|i| [widen11(r[i]), widen11(g[i]), 0, 0])
            }
        }
    }
}

fn field(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < HEADER || &bytes[..4] != b"PKM " || !matches!(&bytes[4..6], b"10" | b"20") {
        return Err(Error::corrupt(CODEC, "bad magic or truncated header"));
    }
    let texture = Texture::from_type(field(bytes, 6))?;
    let (w, h) = (field(bytes, 12), field(bytes, 14));
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "zero width or height"));
    }
    let channels = texture.color().channels();
    let bytes_per_sample = usize::from(texture.bits() / 8);
    options.limits.check(w as u32, h as u32, channels, bytes_per_sample)?;
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let block_size = texture.block_size();
    let data = bytes
        .get(HEADER..HEADER + blocks_x * blocks_y * block_size)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated block data"))?;
    let mut out = vec![0u16; w * h * channels];
    for (n, block) in data.chunks_exact(block_size).enumerate() {
        let (bx, by) = (n % blocks_x * 4, n / blocks_x * 4);
        let pixels = texture.decode_block(block);
        for y in 0..4.min(h - by) {
            for x in 0..4.min(w - bx) {
                let at = ((by + y) * w + bx + x) * channels;
                out[at..at + channels].copy_from_slice(&pixels[y * 4 + x][..channels]);
            }
        }
    }
    let pixels = if texture.bits() == 8 {
        Pixels::U8(out.into_iter().map(|v| v as u8).collect())
    } else {
        Pixels::U16(out)
    };
    Image::new(w as u32, h as u32, texture.bits(), texture.color(), pixels)
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "only 8-bit RGB"));
    };
    if image.bits() != 8 || image.color() != ColorType::Rgb {
        return Err(Error::unsupported(CODEC, "only 8-bit RGB"));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "dimensions above 65535"));
    }
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = Vec::with_capacity(HEADER + blocks_x * blocks_y * BLOCK);
    out.extend_from_slice(b"PKM 10\0\0");
    for value in [blocks_x * 4, blocks_y * 4, w, h] {
        out.extend_from_slice(&(value as u16).to_be_bytes());
    }
    out.extend(etc::encode_etc1_blocks(samples, w, h, false));
    Ok(out)
}
