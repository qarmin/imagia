//! The Netpbm family: PBM, PGM, PPM (P1-P6, ASCII and binary) and PAM (P7), plus decoding of XV 3-3-2 thumbnails (`P7 332`). Samples with a maximum value other than
//! 2^n-1 are scaled to n bits, PBM is returned as 1-bit gray with 1 = white. PFM (float) is decoded to 16-bit gray or RGB: values are
//! clamped to 0..1 and scaled, as stored (no gamma), NaN becomes 0.

use super::DecodeOptions;
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result, prelude::*};

const CODEC: &str = "pnm";
/// Depth of the integer picture a PFM file decodes to.
const PFM_BITS: u8 = 16;

/// Header fields and ASCII samples: separated by white space, `#` starts a comment anywhere, also right after a token.
pub(super) struct Tokens<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) at: usize,
}

impl<'a> Tokens<'a> {
    fn skip_blanks(&mut self) {
        while let Some(&b) = self.bytes.get(self.at) {
            if b == b'#' {
                while self.bytes.get(self.at).is_some_and(|&c| c != b'\n') {
                    self.at += 1;
                }
            } else if b.is_ascii_whitespace() {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    pub(super) fn token(&mut self) -> Option<&'a [u8]> {
        self.skip_blanks();
        let start = self.at;
        while self
            .bytes
            .get(self.at)
            .is_some_and(|&b| !b.is_ascii_whitespace() && b != b'#')
        {
            self.at += 1;
        }
        (self.at > start).then(|| &self.bytes[start..self.at])
    }

    pub(super) fn number(&mut self) -> Result<u32> {
        let token = self
            .token()
            .ok_or_else(|| Error::corrupt(CODEC, "truncated header").with_kind(crate::ErrorKind::Truncated))?;
        core::str::from_utf8(token)
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| Error::corrupt(CODEC, "bad number in header").with_kind(crate::ErrorKind::BadHeader))
    }

    /// The raster starts after the single white space byte, or the comment line, that ends the header.
    pub(super) fn binary_start(&self) -> usize {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let separator = if rest.first() == Some(&b'#') {
            rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len())
        } else {
            0
        };
        self.at + separator + 1
    }
}

struct Header {
    width: u32,
    height: u32,
    maxval: u32,
    color: ColorType,
    ascii: bool,
    bitmap: bool,
    xv332: bool,
    data: usize,
}

fn parse_pam(t: &mut Tokens) -> Result<Header> {
    let (mut width, mut height, mut depth, mut maxval) = (0, 0, 0, 0);
    loop {
        let key = t
            .token()
            .ok_or_else(|| Error::corrupt(CODEC, "truncated PAM header").with_kind(crate::ErrorKind::Truncated))?;
        match key {
            b"ENDHDR" => break,
            b"WIDTH" => width = t.number()?,
            b"HEIGHT" => height = t.number()?,
            b"DEPTH" => depth = t.number()?,
            b"MAXVAL" => maxval = t.number()?,
            b"TUPLTYPE" => {
                // the value is the rest of the line
                while t.bytes.get(t.at).is_some_and(|&c| c != b'\n') {
                    t.at += 1;
                }
            }
            _ => return Err(Error::corrupt(CODEC, "unknown PAM header field").with_kind(crate::ErrorKind::BadHeader)),
        }
    }
    let color = match depth {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        4 => ColorType::Rgba,
        other => return Err(Error::unsupported(CODEC, format!("PAM depth {other}"))),
    };
    Ok(Header {
        width,
        height,
        maxval,
        color,
        ascii: false,
        bitmap: false,
        xv332: false,
        data: t.binary_start(),
    })
}

fn parse_xv332(t: &mut Tokens) -> Result<Header> {
    let width = t.number()?;
    let height = t.number()?;
    let maxval = t.number()?;
    if maxval != 255 {
        return Err(Error::corrupt(
            CODEC,
            "XV thumbnail with a maximum value other than 255",
        ));
    }
    Ok(Header {
        width,
        height,
        maxval,
        color: ColorType::Rgb,
        ascii: false,
        bitmap: false,
        xv332: true,
        data: t.binary_start(),
    })
}

fn expand_xv332(index: u8) -> [u8; 3] {
    let scale = |v: u8, max: u16| ((u16::from(v) * 255 + max / 2) / max) as u8;
    [scale(index >> 5, 7), scale((index >> 2) & 7, 7), scale(index & 3, 3)]
}

fn parse_header(bytes: &[u8]) -> Result<Header> {
    let header = parse_fields(bytes)?;
    if header.width == 0 || header.height == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    if header.maxval == 0 || header.maxval > u32::from(u16::MAX) {
        return Err(Error::corrupt(CODEC, format!("maximum value {}", header.maxval)));
    }
    Ok(header)
}

/// Size and layout from the header alone, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Result<crate::Info> {
    let (width, height, bits, color) = if is_pfm(bytes) {
        let h = parse_pfm_header(bytes)?;
        (h.width, h.height, PFM_BITS, h.color)
    } else {
        let h = parse_header(bytes)?;
        (h.width, h.height, bit_length(h.maxval), h.color)
    };
    Ok(crate::Info {
        format: crate::Format::Pnm,
        width,
        height,
        bits,
        channels: color.channels(),
    })
}

fn parse_fields(bytes: &[u8]) -> Result<Header> {
    let mut t = Tokens { bytes, at: 0 };
    let magic = t
        .token()
        .ok_or_else(|| Error::corrupt(CODEC, "missing magic").with_kind(crate::ErrorKind::BadHeader))?;
    let kind = match magic {
        [b'P', k @ b'1'..=b'7'] => *k,
        [b'P', b'F' | b'f'] => return Err(Error::unsupported(CODEC, "float samples (PFM)")),
        _ => return Err(Error::corrupt(CODEC, "bad magic").with_kind(crate::ErrorKind::BadHeader)),
    };
    if kind == b'7' {
        let after_magic = t.at;
        if matches!(t.token(), Some(b"332")) {
            return parse_xv332(&mut t);
        }
        t.at = after_magic;
        return parse_pam(&mut t);
    }
    let width = t.number()?;
    let height = t.number()?;
    let bitmap = matches!(kind, b'1' | b'4');
    let maxval = if bitmap { 1 } else { t.number()? };
    Ok(Header {
        width,
        height,
        maxval,
        color: if matches!(kind, b'3' | b'6') {
            ColorType::Rgb
        } else {
            ColorType::Gray
        },
        ascii: matches!(kind, b'1' | b'2' | b'3'),
        bitmap,
        xv332: false,
        data: t.binary_start(),
    })
}

fn bit_length(maxval: u32) -> u8 {
    (32 - maxval.leading_zeros()) as u8
}

fn is_pfm(bytes: &[u8]) -> bool {
    matches!(bytes.get(..2), Some(b"PF" | b"Pf"))
}

struct PfmHeader {
    width: u32,
    height: u32,
    color: ColorType,
    little: bool,
    data: usize,
}

fn parse_pfm_header(bytes: &[u8]) -> Result<PfmHeader> {
    let mut t = Tokens { bytes, at: 0 };
    let magic = t
        .token()
        .ok_or_else(|| Error::corrupt(CODEC, "missing magic").with_kind(crate::ErrorKind::BadHeader))?;
    let color = if magic == b"PF" {
        ColorType::Rgb
    } else {
        ColorType::Gray
    };
    let (width, height) = (t.number()?, t.number()?);
    let scale: f32 = t
        .token()
        .and_then(|s| core::str::from_utf8(s).ok())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| Error::corrupt(CODEC, "bad PFM scale"))?;
    if width == 0 || height == 0 || scale == 0.0 || !scale.is_finite() {
        return Err(Error::corrupt(CODEC, "bad PFM header").with_kind(crate::ErrorKind::BadHeader));
    }
    Ok(PfmHeader {
        width,
        height,
        color,
        little: scale < 0.0,
        data: t.binary_start(),
    })
}

fn decode_pfm(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    let PfmHeader {
        width,
        height,
        color,
        little,
        data,
    } = parse_pfm_header(bytes)?;
    options.limits.check(width, height, color.channels(), 2)?;
    let (w, h, channels) = (width as usize, height as usize, color.channels());
    let row = w * channels;
    let body_len = row
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| Error::corrupt(CODEC, "size overflows"))?;
    let data = bytes.get(data.min(bytes.len())..).unwrap_or_default();
    let padded;
    let body = if options.partial && data.len() < body_len {
        crate::report::record_rows_from_bottom(data.len() / (row * 4), h);
        padded = [data, &vec![0; body_len - data.len()]].concat();
        &padded[..body_len]
    } else {
        data.get(..body_len)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data").with_kind(crate::ErrorKind::Truncated))?
    };
    let mut out = vec![0f32; row * h];
    for (y, line) in body.chunks_exact(row * 4).enumerate() {
        let dest = &mut out[(h - 1 - y) * row..][..row];
        for (slot, sample) in dest.iter_mut().zip(line.as_chunks::<4>().0) {
            let value = if little {
                f32::from_le_bytes(*sample)
            } else {
                f32::from_be_bytes(*sample)
            };
            *slot = value;
        }
    }
    FloatImage::new(width, height, color, out)
}

pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    if is_pfm(bytes) {
        return decode_pfm(bytes, options);
    }
    decode(bytes, options).map(|image| FloatImage::from_image(&image))
}

fn encode_pfm(image: &FloatImage) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let channels = image.channels();
    let color_channels = if image.color().is_gray() { 1 } else { 3 };
    let mut out = format!("{}\n{w} {h}\n-1.0\n", if color_channels == 1 { "Pf" } else { "PF" }).into_bytes();
    for y in (0..h).rev() {
        for x in 0..w {
            for c in 0..color_channels {
                out.extend_from_slice(&image.data()[(y * w + x) * channels + c].to_le_bytes());
            }
        }
    }
    out
}

pub(crate) fn encode_pfm_float(image: &FloatImage) -> Vec<u8> {
    encode_pfm(image)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if is_pfm(bytes) {
        return decode_pfm(bytes, options)?.to_image(PFM_BITS);
    }
    let h = parse_header(bytes)?;
    options.limits.check(
        h.width,
        h.height,
        h.color.channels(),
        if h.maxval > 255 { 2 } else { 1 },
    )?;
    let count = (h.width as usize)
        .checked_mul(h.height as usize)
        .and_then(|p| p.checked_mul(h.color.channels()))
        .ok_or_else(|| Error::corrupt(CODEC, "size overflows"))?;
    let data = bytes.get(h.data.min(bytes.len())..).unwrap_or_default();
    let binary_len = match (h.xv332, h.bitmap, h.ascii) {
        (true, ..) => count / 3,
        (_, true, false) => (h.width as usize).div_ceil(8) * h.height as usize,
        (_, false, false) => count * if h.maxval > 255 { 2 } else { 1 },
        _ => 0,
    };
    let padded;
    let data = if options.partial && data.len() < binary_len {
        let row_bytes = binary_len / (h.height as usize).max(1);
        crate::report::record_rows(data.len() / row_bytes.max(1), h.height as usize);
        padded = [data, &vec![0; binary_len - data.len()]].concat();
        &padded[..]
    } else {
        data
    };
    let truncated = || Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated);
    if h.xv332 {
        let indices = data.get(..count / 3).ok_or_else(truncated)?;
        let rgb = indices.iter().flat_map(|&i| expand_xv332(i)).collect();
        return Image::from_u8(h.width, h.height, ColorType::Rgb, rgb);
    }
    let mut samples: Vec<u16> = Vec::new();
    if h.bitmap && !h.ascii {
        let row = (h.width as usize).div_ceil(8);
        let rows = data.get(..row * h.height as usize).ok_or_else(truncated)?;
        samples.reserve(count);
        for r in rows.chunks_exact(row) {
            samples.extend((0..h.width as usize).map(|x| u16::from(r[x / 8] >> (7 - x % 8) & 1 == 0)));
        }
    } else if h.bitmap {
        let mut t = Tokens { bytes: data, at: 0 };
        samples.reserve(count);
        let mut first_bad = None;
        for i in 0..count {
            t.skip_blanks();
            let digit = data.get(t.at);
            t.at += 1;
            match digit {
                Some(b'0') => samples.push(1),
                Some(b'1') => samples.push(0),
                _ if options.partial => {
                    first_bad.get_or_insert(i);
                    samples.push(1);
                }
                Some(_) => return Err(Error::corrupt(CODEC, "bad bitmap digit")),
                None => return Err(truncated()),
            }
        }
        if let Some(i) = first_bad {
            crate::report::record_rows(i / h.width as usize, h.height as usize);
        }
    } else if h.ascii {
        let mut t = Tokens { bytes: data, at: 0 };
        samples.reserve(count);
        let mut first_bad = None;
        let mut cut = false;
        for i in 0..count {
            let number = if cut { Err(truncated()) } else { t.number() };
            let v = match number {
                Ok(v) => v,
                Err(_) if options.partial => {
                    first_bad.get_or_insert(i);
                    cut = true;
                    0
                }
                Err(_) => return Err(truncated()),
            };
            let v = u16::try_from(v).ok().filter(|&v| u32::from(v) <= h.maxval);
            samples.push(match v {
                Some(v) => v,
                None if options.partial => {
                    first_bad.get_or_insert(i);
                    h.maxval as u16
                }
                None => return Err(Error::corrupt(CODEC, "sample above the maximum value")),
            });
        }
        if let Some(i) = first_bad {
            crate::report::record_rows(i / (h.width as usize * h.color.channels()), h.height as usize);
        }
    } else if h.maxval < 256 {
        if h.maxval == 255 {
            let v = data.get(..count).ok_or_else(truncated)?.to_vec();
            return Image::from_u8(h.width, h.height, h.color, v);
        }
        samples.extend(data.get(..count).ok_or_else(truncated)?.iter().map(|&b| u16::from(b)));
    } else {
        let raw = data.get(..count * 2).ok_or_else(truncated)?;
        samples.extend(raw.as_chunks::<2>().0.iter().map(|&b| u16::from_be_bytes(b)));
    }
    let bits = bit_length(h.maxval);
    let full = (1u32 << bits) - 1;
    for v in &mut samples {
        if u32::from(*v) > h.maxval {
            return Err(Error::corrupt(CODEC, "sample above the maximum value"));
        }
        if h.maxval != full {
            *v = ((u32::from(*v) * full + h.maxval / 2) / h.maxval) as u16;
        }
    }
    Image::from_samples(h.width, h.height, bits, h.color, samples)
}

/// Plain-text P1, P2 and P3 files (gray and RGB; alpha is dropped), lines of at most 70 characters.
pub(crate) fn encode_ascii(image: &Image) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (bitmap, color) = if image.color() == ColorType::Gray && image.bits() == 1 {
        (true, ColorType::Gray)
    } else if matches!(image.color(), ColorType::Gray | ColorType::GrayAlpha) {
        (false, ColorType::Gray)
    } else {
        (false, ColorType::Rgb)
    };
    let flat = if bitmap { image.clone() } else { image.to_color(color) };
    let channels = color.channels();
    let samples = flat.samples_u16();
    let mut out = if bitmap {
        format!("P1\n{w} {h}\n")
    } else {
        format!(
            "P{}\n{w} {h}\n{}\n",
            if channels == 1 { 2 } else { 3 },
            flat.max_value()
        )
    }
    .into_bytes();
    let mut line = 0;
    for (i, &v) in samples.iter().enumerate() {
        let text = if bitmap {
            u16::from(v == 0).to_string()
        } else {
            v.to_string()
        };
        let row_end = (i + 1) % (w * channels) == 0;
        if line + text.len() + 1 > 70 {
            out.push(b'\n');
            line = 0;
        }
        out.extend_from_slice(text.as_bytes());
        line += text.len() + 1;
        if row_end {
            out.push(b'\n');
            line = 0;
        } else {
            out.push(b' ');
        }
    }
    out
}

pub(crate) fn encode(image: &Image) -> Vec<u8> {
    let (w, h) = (image.width(), image.height());
    let maxval = image.max_value();
    if image.color() == ColorType::Gray && image.bits() == 1 {
        let mut out = format!("P4\n{w} {h}\n").into_bytes();
        for row in image.samples_u16().chunks_exact(w as usize) {
            for byte in row.chunks(8) {
                out.push(
                    byte.iter()
                        .enumerate()
                        .fold(0u8, |acc, (i, &v)| acc | (u8::from(v == 0) << (7 - i))),
                );
            }
        }
        return out;
    }
    let pam =
        |depth, tuple| format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH {depth}\nMAXVAL {maxval}\nTUPLTYPE {tuple}\nENDHDR\n");
    let header = match image.color() {
        ColorType::Gray => format!("P5\n{w} {h}\n{maxval}\n"),
        ColorType::Rgb => format!("P6\n{w} {h}\n{maxval}\n"),
        ColorType::GrayAlpha => pam(2, "GRAYSCALE_ALPHA"),
        ColorType::Rgba | ColorType::Cmyk => pam(4, "RGB_ALPHA"),
    };
    let mut out = header.into_bytes();
    match image.pixels() {
        Pixels::U8(v) => out.extend_from_slice(v),
        Pixels::U16(v) => out.extend(v.iter().flat_map(|s| s.to_be_bytes())),
    }
    out
}
