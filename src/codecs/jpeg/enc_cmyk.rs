//! Four-component 8-bit JPEG from ink amounts: Adobe CMYK (transform 0) or YCCK (transform 2), values inverted as
//! Photoshop writes them. Shares the float DCT and optimal Huffman writer of the 12-bit encoder; YCCK may subsample the chroma planes.

use super::enc12::{Geometry, Plane, Stream, write_stream};
use crate::{ColorType, Error, Image, Result, Subsampling, prelude::*};

const CODEC: &str = "jpeg";

/// `cmyk` is interleaved C, M, Y, K with 0 for no ink; `ycck` stores the inks themselves as YCbCr (the Adobe inversion cancels libjpeg's 255 - RGB) plus K.
pub(crate) fn encode(
    width: u32,
    height: u32,
    cmyk: &[u8],
    quality: u8,
    ycck: bool,
    subsampling: Subsampling,
) -> Result<Vec<u8>> {
    let wide: Vec<u16> = cmyk.iter().map(|&v| u16::from(v)).collect();
    encode_bits(width, height, 8, &wide, quality, ycck, subsampling)
}

/// A [`ColorType::Cmyk`] image of 8 or 12 bits as plain CMYK or, with `ycck`, YCCK.
pub(crate) fn encode_image(image: &Image, quality: u8, ycck: bool, subsampling: Subsampling) -> Result<Vec<u8>> {
    if image.color() != ColorType::Cmyk {
        return Err(Error::unsupported(CODEC, "YCCK needs a CMYK image"));
    }
    encode_bits(
        image.width(),
        image.height(),
        image.bits(),
        &image.samples_u16(),
        quality,
        ycck,
        subsampling,
    )
}

/// `encode` for samples of `bits` (8 or 12) bits, 0 for no ink and `2^bits - 1` for full ink.
pub(crate) fn encode_bits(
    width: u32,
    height: u32,
    bits: u8,
    cmyk: &[u16],
    quality: u8,
    ycck: bool,
    subsampling: Subsampling,
) -> Result<Vec<u8>> {
    if !matches!(bits, 8 | 12) {
        return Err(Error::unsupported(CODEC, "CMYK precision other than 8 or 12 bits"));
    }
    let (max, half) = (f32::from((1u16 << bits) - 1), f32::from(1u16 << (bits - 1)));
    if cmyk.iter().any(|&v| f32::from(v) > max) {
        return Err(Error::unsupported(CODEC, "CMYK sample above the precision"));
    }
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 {
        return Err(Error::unsupported(CODEC, "empty image"));
    }
    if cmyk.len() != w * h * 4 {
        return Err(Error::unsupported(CODEC, "CMYK buffer length does not match the size"));
    }
    let frame_w = u16::try_from(w).map_err(|_| Error::unsupported(CODEC, "width above 65535"))?;
    let frame_h = u16::try_from(h).map_err(|_| Error::unsupported(CODEC, "height above 65535"))?;
    let (ymh, ymv) = match subsampling {
        Subsampling::S444 => (1, 1),
        Subsampling::S422 => (2, 1),
        Subsampling::S420 => (2, 2),
    };
    if !ycck && (ymh, ymv) != (1, 1) {
        return Err(Error::unsupported(CODEC, "chroma subsampling needs YCCK"));
    }
    let (mcus_x, mcus_y) = (w.div_ceil(8 * ymh), h.div_ceil(8 * ymv));
    let (full_w, full_h) = (mcus_x * 8 * ymh, mcus_y * 8 * ymv);

    let mut data = vec![vec![0f32; full_w * full_h]; 4];
    for y in 0..full_h {
        for x in 0..full_w {
            let at = (y.min(h - 1) * w + x.min(w - 1)) * 4;
            let ink = |c: usize| max - f32::from(cmyk[at + c]);
            let i = y * full_w + x;
            if ycck {
                let (r, g, b) = (f32::from(cmyk[at]), f32::from(cmyk[at + 1]), f32::from(cmyk[at + 2]));
                data[0][i] = 0.299 * r + 0.587 * g + 0.114 * b;
                data[1][i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b + half;
                data[2][i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b + half;
            } else {
                for c in 0..3 {
                    data[c][i] = ink(c);
                }
            }
            data[3][i] = ink(3);
        }
    }
    let tables = if ycck { [0, 1, 1, 0] } else { [0; 4] };
    let planes: Vec<Plane> = data
        .into_iter()
        .zip(tables)
        .enumerate()
        .map(|(c, (data, table))| {
            if ycck && (c == 1 || c == 2) && (ymh, ymv) != (1, 1) {
                let (cw, ch) = (mcus_x * 8, mcus_y * 8);
                let mut sub = vec![0f32; cw * ch];
                for y in 0..ch {
                    for x in 0..cw {
                        let mut sum = 0.0;
                        for dy in 0..ymv {
                            for dx in 0..ymh {
                                sum += data[(y * ymv + dy) * full_w + x * ymh + dx];
                            }
                        }
                        sub[y * cw + x] = sum / (ymh * ymv) as f32;
                    }
                }
                Plane {
                    h: 1,
                    v: 1,
                    stride: cw,
                    rows: ch,
                    data: sub,
                    table,
                }
            } else {
                Plane {
                    h: ymh,
                    v: ymv,
                    stride: full_w,
                    rows: full_h,
                    data,
                    table,
                }
            }
        })
        .collect();
    let mut adobe = b"Adobe".to_vec();
    adobe.extend_from_slice(&[0, 100, 0, 0, 0, 0, if ycck { 2 } else { 0 }]);
    write_stream(
        &planes,
        Geometry {
            width: frame_w,
            height: frame_h,
            mcus_x,
            mcus_y,
        },
        quality,
        Stream {
            precision: bits,
            app14: Some(&adobe),
        },
    )
}
