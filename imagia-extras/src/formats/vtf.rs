//! Valve Texture Format (VTF 7.0 to 7.5): a header, an optional low-resolution thumbnail, then the mip levels from the
//! smallest to the largest, each holding frames, then cube faces or volume slices. Reads frame 0, face or slice 0 of the
//! largest mip; writes version 7.2 with a single mip level and no thumbnail.

use imagia::{
    ColorType, CustomInfo, Image, Pixels, Result,
    bcn::{bc1_block, bc4_block, half_to_unit_u16},
};

use crate::{
    Options,
    support::{corrupt, unsupported},
};

const CODEC: &str = "vtf";
const MIN_HEADER: usize = 63;
const ENVMAP_FLAG: u32 = 0x4000;
const HIGH_RES_TAG: [u8; 3] = [0x30, 0, 0];

#[derive(Clone, Copy, PartialEq)]
enum PixelFormat {
    Rgba8888 = 0,
    Abgr8888 = 1,
    Rgb888 = 2,
    Bgr888 = 3,
    Rgb565 = 4,
    I8 = 5,
    Ia88 = 6,
    A8 = 8,
    Rgb888Bluescreen = 9,
    Bgr888Bluescreen = 10,
    Argb8888 = 11,
    Bgra8888 = 12,
    Dxt1 = 13,
    Dxt3 = 14,
    Dxt5 = 15,
    Bgrx8888 = 16,
    Bgr565 = 17,
    Bgrx5551 = 18,
    Bgra4444 = 19,
    Dxt1OneBitAlpha = 20,
    Bgra5551 = 21,
    Uv88 = 22,
    Uvwq8888 = 23,
    Rgba16161616F = 24,
    Rgba16161616 = 25,
    Uvlx8888 = 26,
    Ati2n = 34,
    Ati1n = 35,
}

impl PixelFormat {
    /// The ATI formats are 34/35 in Alien Swarm and later engines, 37/38 in Source 2013.
    const fn from_id(id: i32) -> Option<Self> {
        Some(match id {
            0 => Self::Rgba8888,
            1 => Self::Abgr8888,
            2 => Self::Rgb888,
            3 => Self::Bgr888,
            4 => Self::Rgb565,
            5 => Self::I8,
            6 => Self::Ia88,
            8 => Self::A8,
            9 => Self::Rgb888Bluescreen,
            10 => Self::Bgr888Bluescreen,
            11 => Self::Argb8888,
            12 => Self::Bgra8888,
            13 => Self::Dxt1,
            14 => Self::Dxt3,
            15 => Self::Dxt5,
            16 => Self::Bgrx8888,
            17 => Self::Bgr565,
            18 => Self::Bgrx5551,
            19 => Self::Bgra4444,
            20 => Self::Dxt1OneBitAlpha,
            21 => Self::Bgra5551,
            22 => Self::Uv88,
            23 => Self::Uvwq8888,
            24 => Self::Rgba16161616F,
            25 => Self::Rgba16161616,
            26 => Self::Uvlx8888,
            34 | 37 => Self::Ati2n,
            35 | 38 => Self::Ati1n,
            _ => return None,
        })
    }

    const fn block_bytes(self) -> Option<usize> {
        match self {
            Self::Dxt1 | Self::Dxt1OneBitAlpha | Self::Ati1n => Some(8),
            Self::Dxt3 | Self::Dxt5 | Self::Ati2n => Some(16),
            _ => None,
        }
    }

    const fn pixel_bytes(self) -> usize {
        match self {
            Self::I8 | Self::A8 => 1,
            Self::Ia88
            | Self::Rgb565
            | Self::Bgr565
            | Self::Bgrx5551
            | Self::Bgra4444
            | Self::Bgra5551
            | Self::Uv88 => 2,
            Self::Rgb888 | Self::Bgr888 | Self::Rgb888Bluescreen | Self::Bgr888Bluescreen => 3,
            Self::Rgba16161616F | Self::Rgba16161616 => 8,
            _ => 4,
        }
    }

    fn level_size(self, w: usize, h: usize) -> Option<usize> {
        match self.block_bytes() {
            Some(bytes) => w.div_ceil(4).checked_mul(h.div_ceil(4))?.checked_mul(bytes),
            None => w.checked_mul(h)?.checked_mul(self.pixel_bytes()),
        }
    }

    const fn color(self) -> ColorType {
        match self {
            Self::I8 | Self::Ati1n => ColorType::Gray,
            Self::Ia88 | Self::A8 => ColorType::GrayAlpha,
            Self::Rgb888
            | Self::Bgr888
            | Self::Rgb565
            | Self::Bgr565
            | Self::Bgrx8888
            | Self::Bgrx5551
            | Self::Dxt1
            | Self::Uv88
            | Self::Ati2n => ColorType::Rgb,
            _ => ColorType::Rgba,
        }
    }
}

fn u16_at(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Bit replication of a `bits`-wide value to 8 bits.
const fn widen(value: u16, bits: u32) -> u8 {
    let v = (value as u32 & ((1 << bits) - 1)) << (8 - bits);
    (v | v >> bits) as u8
}

fn decode_blocks(format: PixelFormat, data: &[u8], w: usize, h: usize, out: &mut Vec<u8>) {
    let block_size = format.block_bytes().unwrap_or(16);
    let channels = format.color().channels();
    let blocks_per_row = w.div_ceil(4);
    let mut pixels_out = vec![0u8; w * h * channels];
    for (n, block) in data.chunks_exact(block_size).enumerate() {
        let pixels: [[u8; 4]; 16] = match format {
            PixelFormat::Dxt1 | PixelFormat::Dxt1OneBitAlpha => bc1_block(block, false).0,
            PixelFormat::Ati1n => bc4_block(block).map(|v| [v, 0, 0, 0]),
            PixelFormat::Ati2n => {
                let (red, green) = (bc4_block(&block[..8]), bc4_block(&block[8..]));
                std::array::from_fn(|i| [red[i], green[i], 0, 255])
            }
            PixelFormat::Dxt3 => {
                let mut pixels = bc1_block(&block[8..], true).0;
                for (i, p) in pixels.iter_mut().enumerate() {
                    p[3] = ((block[i / 2] >> (4 * (i % 2))) & 15) * 17;
                }
                pixels
            }
            _ => {
                let mut pixels = bc1_block(&block[8..], true).0;
                pixels.iter_mut().zip(bc4_block(block)).for_each(|(p, a)| p[3] = a);
                pixels
            }
        };
        let (bx, by) = (n % blocks_per_row, n / blocks_per_row);
        for (i, p) in pixels.iter().enumerate() {
            let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
            if x < w && y < h {
                let at = (y * w + x) * channels;
                pixels_out[at..at + channels].copy_from_slice(&p[..channels]);
            }
        }
    }
    out.extend_from_slice(&pixels_out);
}

fn convert(format: PixelFormat, data: &[u8], w: usize, h: usize) -> Pixels {
    let mut out = Vec::with_capacity(w * h * format.color().channels());
    let words = || data.as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p));
    let quads = || data.as_chunks::<4>().0.iter();
    let triples = || data.as_chunks::<3>().0.iter();
    match format {
        PixelFormat::I8 | PixelFormat::Ia88 | PixelFormat::Rgb888 | PixelFormat::Rgba8888 => {
            out.extend_from_slice(data);
        }
        PixelFormat::Uvwq8888 | PixelFormat::Uvlx8888 => out.extend_from_slice(data),
        PixelFormat::A8 => out.extend(data.iter().flat_map(|&a| [0, a])),
        PixelFormat::Uv88 => out.extend(data.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[1], 0])),
        PixelFormat::Bgr888 => out.extend(triples().flat_map(|p| [p[2], p[1], p[0]])),
        PixelFormat::Rgb888Bluescreen | PixelFormat::Bgr888Bluescreen => {
            out.extend(triples().flat_map(|p| {
                let [r, g, b] = if format == PixelFormat::Rgb888Bluescreen {
                    *p
                } else {
                    [p[2], p[1], p[0]]
                };
                if [r, g, b] == [0, 0, 255] {
                    [0; 4]
                } else {
                    [r, g, b, 255]
                }
            }));
        }
        PixelFormat::Abgr8888 => out.extend(quads().flat_map(|p| [p[3], p[2], p[1], p[0]])),
        // stored as G, B, A, R whatever the name says (VTFLib, srctools)
        PixelFormat::Argb8888 => out.extend(quads().flat_map(|p| [p[3], p[0], p[1], p[2]])),
        PixelFormat::Bgra8888 => out.extend(quads().flat_map(|p| [p[2], p[1], p[0], p[3]])),
        PixelFormat::Bgrx8888 => out.extend(quads().flat_map(|p| [p[2], p[1], p[0]])),
        PixelFormat::Rgb565 => out.extend(words().flat_map(|v| [widen(v, 5), widen(v >> 5, 6), widen(v >> 11, 5)])),
        PixelFormat::Bgr565 => out.extend(words().flat_map(|v| [widen(v >> 11, 5), widen(v >> 5, 6), widen(v, 5)])),
        PixelFormat::Bgrx5551 => out.extend(words().flat_map(|v| [widen(v >> 10, 5), widen(v >> 5, 5), widen(v, 5)])),
        PixelFormat::Bgra5551 => out.extend(words().flat_map(|v| {
            [
                widen(v >> 10, 5),
                widen(v >> 5, 5),
                widen(v, 5),
                if v >> 15 == 1 { 255 } else { 0 },
            ]
        })),
        PixelFormat::Bgra4444 => {
            out.extend(words().flat_map(|v| [widen(v >> 8, 4), widen(v >> 4, 4), widen(v, 4), widen(v >> 12, 4)]));
        }
        PixelFormat::Rgba16161616 => return Pixels::U16(words().collect()),
        PixelFormat::Rgba16161616F => return Pixels::U16(words().map(half_to_unit_u16).collect()),
        _ => decode_blocks(format, data, w, h, &mut out),
    }
    Pixels::U8(out)
}

/// Faces stored per frame: 6 for cube maps of 7.5, 7 (with a sphere map) for older ones unless the first frame is
/// -1 (`VTFLib`'s rule), else 1.
fn faces(flags: u32, minor: u32, first_frame: usize) -> usize {
    match flags & ENVMAP_FLAG {
        0 => 1,
        _ if minor >= 5 || first_frame == 0xFFFF => 6,
        _ => 7,
    }
}

/// Size and layout of the picture [`decode`] returns, from the header.
pub fn info(bytes: &[u8], options: &Options) -> Result<CustomInfo> {
    if bytes.len() < MIN_HEADER || bytes[..4] != *b"VTF\0" {
        return Err(corrupt(CODEC, "bad magic or truncated header"));
    }
    if u32_at(bytes, 4) != 7 || u32_at(bytes, 8) > 5 {
        return Err(unsupported(CODEC, "version other than 7.0 to 7.5"));
    }
    let (w, h) = (u16_at(bytes, 16), u16_at(bytes, 18));
    let format =
        PixelFormat::from_id(u32_at(bytes, 52) as i32).ok_or_else(|| unsupported(CODEC, "unknown image format"))?;
    if w == 0 || h == 0 || u16_at(bytes, 24) == 0 || bytes[56] == 0 {
        return Err(corrupt(CODEC, "zero width, height, frame or mip count"));
    }
    let color = format.color();
    let wide = matches!(format, PixelFormat::Rgba16161616 | PixelFormat::Rgba16161616F);
    options
        .limits
        .check(w as u32, h as u32, color.channels(), if wide { 2 } else { 1 })?;
    Ok(CustomInfo {
        width: w as u32,
        height: h as u32,
        bits: if wide { 16 } else { 8 },
        channels: color.channels(),
    })
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    if bytes.len() < MIN_HEADER || bytes[..4] != *b"VTF\0" {
        return Err(corrupt(CODEC, "bad magic or truncated header"));
    }
    let (major, minor) = (u32_at(bytes, 4), u32_at(bytes, 8));
    if major != 7 || minor > 5 {
        return Err(unsupported(CODEC, "version other than 7.0 to 7.5"));
    }
    let header_size = u32_at(bytes, 12) as usize;
    let (w, h) = (u16_at(bytes, 16), u16_at(bytes, 18));
    let flags = u32_at(bytes, 20);
    let frames = u16_at(bytes, 24);
    let first_frame = u16_at(bytes, 26);
    let format =
        PixelFormat::from_id(u32_at(bytes, 52) as i32).ok_or_else(|| unsupported(CODEC, "unknown image format"))?;
    let mips = usize::from(bytes[56]);
    let low_format = u32_at(bytes, 57) as i32;
    let (low_w, low_h) = (usize::from(bytes[61]), usize::from(bytes[62]));
    if w == 0 || h == 0 || frames == 0 || mips == 0 {
        return Err(corrupt(CODEC, "zero width, height, frame or mip count"));
    }
    let depth = if minor >= 2 && bytes.len() >= 65 {
        u16_at(bytes, 63).max(1)
    } else {
        1
    };
    let faces = faces(flags, minor, first_frame);
    let color = format.color();
    let wide = matches!(format, PixelFormat::Rgba16161616 | PixelFormat::Rgba16161616F);
    options
        .limits
        .check(w as u32, h as u32, color.channels(), if wide { 2 } else { 1 })?;

    let truncated = || corrupt(CODEC, "truncated image data");
    let mut start = None;
    if minor >= 3 {
        let count = bytes
            .get(68..72)
            .map(|_| u32_at(bytes, 68) as usize)
            .ok_or_else(truncated)?;
        for index in 0..count.min(32) {
            let at = 80 + index * 8;
            let entry = bytes.get(at..at + 8).ok_or_else(truncated)?;
            if entry[..3] == HIGH_RES_TAG {
                start = Some(u32_at(entry, 4) as usize);
            }
        }
    }
    let mut start = match start {
        Some(offset) => offset,
        None if minor >= 3 => return Err(corrupt(CODEC, "no high resolution image resource")),
        None => {
            let low = match PixelFormat::from_id(low_format) {
                Some(low) if low_w > 0 && low_h > 0 => low.level_size(low_w, low_h).ok_or_else(truncated)?,
                None if low_format != -1 && low_w > 0 && low_h > 0 => {
                    return Err(unsupported(CODEC, "unknown thumbnail format"));
                }
                _ => 0,
            };
            header_size.checked_add(low).ok_or_else(truncated)?
        }
    };
    for level in (1..mips).rev() {
        let side = |full: usize| full.checked_shr(level as u32).unwrap_or(0).max(1);
        let (lw, lh, ld) = (side(w), side(h), side(depth));
        start = format
            .level_size(lw, lh)
            .and_then(|size| size.checked_mul(frames * faces * ld))
            .and_then(|total| start.checked_add(total))
            .ok_or_else(truncated)?;
    }
    let data = start
        .checked_add(format.level_size(w, h).ok_or_else(truncated)?)
        .and_then(|end| bytes.get(start..end))
        .ok_or_else(truncated)?;
    Image::new(
        w as u32,
        h as u32,
        if wide { 16 } else { 8 },
        color,
        convert(format, data, w, h),
    )
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 {
        return Err(unsupported(CODEC, "only 8 bits"));
    }
    let (w, h) = (image.width(), image.height());
    if w > u32::from(u16::MAX) || h > u32::from(u16::MAX) {
        return Err(unsupported(CODEC, "width or height above 65535"));
    }
    let Pixels::U8(samples) = image.pixels() else {
        return Err(unsupported(CODEC, "only 8 bits"));
    };
    let (format, data): (PixelFormat, Vec<u8>) = match image.color() {
        ColorType::Gray => (PixelFormat::I8, samples.clone()),
        ColorType::GrayAlpha => (PixelFormat::Ia88, samples.clone()),
        ColorType::Rgb => (
            PixelFormat::Bgr888,
            samples
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0]])
                .collect(),
        ),
        ColorType::Rgba => (
            PixelFormat::Bgra8888,
            samples
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], p[3]])
                .collect(),
        ),
        ColorType::Cmyk => return Err(unsupported(CODEC, "CMYK images")),
    };
    let mut out = Vec::with_capacity(80 + data.len());
    out.extend_from_slice(b"VTF\0");
    out.extend_from_slice(&7u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&80u32.to_le_bytes());
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    for _ in 0..3 {
        out.extend_from_slice(&0.5f32.to_le_bytes());
    }
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&1.0f32.to_le_bytes());
    out.extend_from_slice(&(format as i32).to_le_bytes());
    out.push(1);
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.resize(80, 0);
    out.extend_from_slice(&data);
    Ok(out)
}
