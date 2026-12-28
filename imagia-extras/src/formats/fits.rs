//! FITS primary images: BITPIX 8 and 16 (16-bit signed data is shifted by 32768 into unsigned samples, as BZERO
//! does), 2 axes as gray or 3 axes of 3 as RGB planes. Rows are stored bottom-up. 32 and 64-bit integers keep their 16 most significant bits.

use imagia::{ColorType, FloatImage, Image, Result};

use crate::{
    Options,
    support::{check_size, corrupt, unsupported},
};

const CODEC: &str = "fits";
const BLOCK: usize = 2880;
const CARD: usize = 80;

struct Header {
    bitpix: i64,
    axes: Vec<usize>,
    bzero: f64,
    bscale: f64,
    data: usize,
}

impl Header {
    /// Width, height and colour planes; axes of length 1 after the second one hold no data of their own.
    fn dimensions(&self) -> Result<(usize, usize, usize)> {
        let (sides, rest) = self
            .axes
            .split_at_checked(2)
            .ok_or_else(|| unsupported(CODEC, format!("axes {:?}", self.axes)))?;
        let (w, ht) = (sides[0], sides[1]);
        if w == 0 || ht == 0 {
            return Err(corrupt(CODEC, "empty image"));
        }
        match rest {
            [3, ones @ ..] if ones.iter().all(|&n| n == 1) => Ok((w, ht, 3)),
            ones if ones.iter().all(|&n| n == 1) => Ok((w, ht, 1)),
            _ => Err(unsupported(CODEC, format!("axes {:?}", self.axes))),
        }
    }
}

fn parse(bytes: &[u8]) -> Result<Header> {
    let mut h = Header {
        bitpix: 0,
        axes: Vec::new(),
        bzero: 0.0,
        bscale: 1.0,
        data: 0,
    };
    let mut naxis = 0;
    for (n, card) in bytes.as_chunks::<CARD>().0.iter().enumerate() {
        let key = String::from_utf8_lossy(&card[..8]);
        let key = key.trim_end();
        let rest = String::from_utf8_lossy(&card[10..]);
        let value = rest.split('/').next().unwrap_or("").trim();
        let number = || {
            // FITS also allows the Fortran exponent letter D
            value
                .replace(['D', 'd'], "E")
                .parse::<f64>()
                .map_err(|_| corrupt(CODEC, format!("bad value for {key}")))
        };
        match key {
            "END" => {
                h.data = ((n + 1) * CARD).div_ceil(BLOCK) * BLOCK;
                h.axes.truncate(naxis);
                return Ok(h);
            }
            "BITPIX" => h.bitpix = number()? as i64,
            "NAXIS" => {
                naxis = number()? as usize;
                h.axes = vec![0; naxis.min(8)];
            }
            "BZERO" => h.bzero = number()?,
            "BSCALE" => h.bscale = number()?,
            k => {
                if let Some(i) = k.strip_prefix("NAXIS").and_then(|i| i.parse::<usize>().ok())
                    && let Some(slot) = h.axes.get_mut(i.wrapping_sub(1))
                {
                    *slot = number()? as usize;
                }
            }
        }
    }
    Err(corrupt(CODEC, "no END card"))
}

/// BITPIX -32 and -64 with BSCALE and BZERO applied, values unclamped; integer data is the integer decode divided by
/// its maximum.
pub fn decode_float(bytes: &[u8], options: &Options) -> Result<FloatImage> {
    if !bytes.starts_with(b"SIMPLE  =") {
        return Err(corrupt(CODEC, "missing header"));
    }
    let h = parse(bytes)?;
    if !matches!(h.bitpix, -32 | -64) {
        return decode(bytes, options).map(|image| FloatImage::from_image(&image));
    }
    let (w, ht, planes) = h.dimensions()?;
    check_size(options, w, ht, planes, 4)?;
    let size = (-h.bitpix) as usize / 8;
    let data = bytes
        .get(h.data..h.data + w * ht * planes * size)
        .ok_or_else(|| corrupt(CODEC, "truncated data"))?;
    let value = |i: usize| -> f32 {
        let v = if size == 4 {
            f64::from(f32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]))
        } else {
            let mut b = [0u8; 8];
            b.copy_from_slice(&data[i..i + 8]);
            f64::from_be_bytes(b)
        };
        (v * h.bscale + h.bzero) as f32
    };
    let mut out = Vec::with_capacity(w * ht * planes);
    for y in 0..ht {
        for x in 0..w {
            for p in 0..planes {
                out.push(value(((p * ht + (ht - 1 - y)) * w + x) * size));
            }
        }
    }
    let color = if planes == 3 { ColorType::Rgb } else { ColorType::Gray };
    FloatImage::new(w as u32, ht as u32, color, out)
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    if !bytes.starts_with(b"SIMPLE  =") {
        return Err(corrupt(CODEC, "missing header"));
    }
    let h = parse(bytes)?;
    if matches!(h.bitpix, -32 | -64) {
        return decode_float(bytes, options)?.to_image(16);
    }
    let (w, ht, planes) = h.dimensions()?;
    if matches!(h.bitpix, 32 | 64) && (h.bscale - 1.0).abs() <= f64::EPSILON {
        return decode_wide_integers(&h, bytes, (w, ht, planes), options);
    }
    if (h.bscale - 1.0).abs() > f64::EPSILON || !matches!(h.bitpix, 8 | 16) {
        return Err(unsupported(
            CODEC,
            format!("BITPIX {} with BSCALE {}", h.bitpix, h.bscale),
        ));
    }
    check_size(options, w, ht, planes, 2)?;
    let width_bytes = h.bitpix as usize / 8;
    let data = bytes
        .get(h.data..h.data + w * ht * planes * width_bytes)
        .ok_or_else(|| corrupt(CODEC, "truncated data"))?;
    let color = if planes == 3 { ColorType::Rgb } else { ColorType::Gray };
    let at = |p: usize, y: usize, x: usize| ((p * ht + (ht - 1 - y)) * w + x) * width_bytes;
    let order = || (0..ht).flat_map(move |y| (0..w).flat_map(move |x| (0..planes).map(move |p| (p, y, x))));
    if h.bitpix == 8 {
        if h.bzero.abs() > f64::EPSILON {
            return Err(unsupported(CODEC, "BZERO with 8-bit data"));
        }
        return Image::from_u8(
            w as u32,
            ht as u32,
            color,
            order().map(|(p, y, x)| data[at(p, y, x)]).collect(),
        );
    }
    let shift = match h.bzero as i64 {
        0 | 32768 => 32768i32,
        other => return Err(unsupported(CODEC, format!("BZERO {other}"))),
    };
    let out = order()
        .map(|(p, y, x)| {
            let i = at(p, y, x);
            (i32::from(i16::from_be_bytes([data[i], data[i + 1]])) + shift) as u16
        })
        .collect();
    Image::from_u16(w as u32, ht as u32, 16, color, out)
}

/// BITPIX 32 and 64: signed data is shifted into unsigned range (BZERO 0), unsigned data stored with BZERO 2^31 or 2^63
/// is taken as it is; the 16 most significant bits are kept.
fn decode_wide_integers(h: &Header, bytes: &[u8], dims: (usize, usize, usize), options: &Options) -> Result<Image> {
    let (w, ht, planes) = dims;
    let size = h.bitpix as usize / 8;
    let half = 1u128 << (h.bitpix - 1);
    // ImageMagick writes 2^31 with seven significant digits (2147484000)
    if h.bzero != 0.0 && (h.bzero - half as f64).abs() > half as f64 * 1e-5 {
        return Err(unsupported(
            CODEC,
            format!("BZERO {} with BITPIX {}", h.bzero, h.bitpix),
        ));
    }
    check_size(options, w, ht, planes, 2)?;
    let data = bytes
        .get(h.data..h.data + w * ht * planes * size)
        .ok_or_else(|| corrupt(CODEC, "truncated data"))?;
    let color = if planes == 3 { ColorType::Rgb } else { ColorType::Gray };
    let mut out = Vec::with_capacity(w * ht * planes);
    for y in 0..ht {
        for x in 0..w {
            for p in 0..planes {
                let i = ((p * ht + (ht - 1 - y)) * w + x) * size;
                let mut raw = [0u8; 8];
                raw[..size].copy_from_slice(&data[i..i + size]);
                let signed = i128::from(i64::from_be_bytes(raw) >> (64 - 8 * size as u32));
                out.push(((signed + half as i128) >> (h.bitpix - 16)) as u16);
            }
        }
    }
    Image::from_u16(w as u32, ht as u32, 16, color, out)
}

fn card(out: &mut Vec<u8>, text: &str) {
    let mut c = text.as_bytes().to_vec();
    c.resize(CARD, b' ');
    out.extend_from_slice(&c);
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let planes = match image.color() {
        ColorType::Gray => 1,
        ColorType::Rgb => 3,
        other => return Err(unsupported(CODEC, format!("{other:?}"))),
    };
    let bitpix = match image.bits() {
        8 => 8,
        16 => 16,
        bits => return Err(unsupported(CODEC, format!("{bits}-bit samples"))),
    };
    let mut out = Vec::new();
    card(&mut out, &format!("{:<8}= {:>20}", "SIMPLE", "T"));
    card(&mut out, &format!("{:<8}= {:>20}", "BITPIX", bitpix));
    card(
        &mut out,
        &format!("{:<8}= {:>20}", "NAXIS", if planes == 1 { 2 } else { 3 }),
    );
    card(&mut out, &format!("{:<8}= {:>20}", "NAXIS1", w));
    card(&mut out, &format!("{:<8}= {:>20}", "NAXIS2", h));
    if planes == 3 {
        card(&mut out, &format!("{:<8}= {:>20}", "NAXIS3", 3));
    }
    if bitpix == 16 {
        card(&mut out, &format!("{:<8}= {:>20}", "BZERO", 32768));
    }
    card(&mut out, "END");
    out.resize(out.len().div_ceil(BLOCK) * BLOCK, b' ');
    let samples = image.samples_u16();
    for p in 0..planes {
        for y in (0..h).rev() {
            for x in 0..w {
                let v = samples[(y * w + x) * planes + p];
                if bitpix == 8 {
                    out.push(v as u8);
                } else {
                    out.extend_from_slice(&((i32::from(v) - 32768) as i16).to_be_bytes());
                }
            }
        }
    }
    out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
    Ok(out)
}

/// BITPIX -32, gray or RGB (alpha is dropped), rows bottom-up as FITS stores them.
pub fn encode_float(image: &FloatImage) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let planes = if image.color().is_gray() { 1 } else { 3 };
    let mut out = Vec::new();
    card(&mut out, &format!("{:<8}= {:>20}", "SIMPLE", "T"));
    card(&mut out, &format!("{:<8}= {:>20}", "BITPIX", -32));
    card(
        &mut out,
        &format!("{:<8}= {:>20}", "NAXIS", if planes == 1 { 2 } else { 3 }),
    );
    card(&mut out, &format!("{:<8}= {:>20}", "NAXIS1", w));
    card(&mut out, &format!("{:<8}= {:>20}", "NAXIS2", h));
    if planes == 3 {
        card(&mut out, &format!("{:<8}= {:>20}", "NAXIS3", 3));
    }
    card(&mut out, "END");
    out.resize(out.len().div_ceil(BLOCK) * BLOCK, b' ');
    let channels = image.channels();
    for p in 0..planes {
        for y in (0..h).rev() {
            for x in 0..w {
                out.extend_from_slice(&image.data()[(y * w + x) * channels + p].to_be_bytes());
            }
        }
    }
    out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
    out
}
