//! Conversion of the composed canvas (colour channels, then extra channels, as 0..1 floats in the output encoding) to images.

use super::{
    headers::{ImageHeader, ec_type},
    vardct::hf_dequant::SamplePlane,
};
use crate::{ColorType, Error, FloatImage, Image, Result, image::Pixels, prelude::*, threading::for_each_chunk_mut};

const CODEC: &str = "jxl";

/// Colour type of the output and the canvas plane behind each of its channels.
pub(super) fn canvas_layout(image: &ImageHeader) -> (ColorType, Vec<usize>) {
    let meta = &image.metadata;
    let colour = image.colour_channels();
    let alpha_index = meta
        .extra_channels
        .iter()
        .position(|e| e.kind == ec_type::ALPHA && e.dim_shift == 0);
    let color = match (colour == 1, alpha_index.is_some()) {
        (true, false) => ColorType::Gray,
        (true, true) => ColorType::GrayAlpha,
        (false, false) => ColorType::Rgb,
        (false, true) => ColorType::Rgba,
    };
    let colour_planes = if meta.xyb_encoded { 3 } else { colour };
    (
        color,
        (0..colour).chain(alpha_index.map(|i| colour_planes + i)).collect(),
    )
}

/// Writes channel `out` of every `N`-channel pixel of `chunk` (which starts at sample `start`) from `plane`, rounded to `max`.
fn quantise_channel<const N: usize, T: Copy>(
    chunk: &mut [T],
    plane: &[f32],
    out: usize,
    max: f32,
    to_sample: impl Fn(f32) -> T,
) {
    for (pixel, &v) in chunk.as_chunks_mut::<N>().0.iter_mut().zip(plane) {
        pixel[out] = to_sample(v.clamp(0.0, 1.0) * max + 0.5);
    }
}

fn quantise_planes<T: Copy + Default + Send>(
    canvas: &[SamplePlane],
    wanted: &[usize],
    pixels: usize,
    max: f32,
    threads: usize,
    to_sample: impl Fn(f32) -> T + Sync,
) -> Result<Vec<T>> {
    let channels = wanted.len();
    let mut samples = vec![T::default(); pixels * channels];
    for (out, &index) in wanted.iter().enumerate() {
        let plane = canvas
            .get(index)
            .ok_or_else(|| Error::corrupt(CODEC, "missing channel"))?;
        if plane.data.len() != pixels {
            return Err(Error::corrupt(CODEC, "channel size"));
        }
        let band = 16_384;
        for_each_chunk_mut(&mut samples, band * channels, threads, |n, chunk| {
            let plane = &plane.data[n * band..];
            match channels {
                1 => quantise_channel::<1, T>(chunk, plane, out, max, &to_sample),
                2 => quantise_channel::<2, T>(chunk, plane, out, max, &to_sample),
                3 => quantise_channel::<3, T>(chunk, plane, out, max, &to_sample),
                _ => quantise_channel::<4, T>(chunk, plane, out, max, &to_sample),
            }
        });
    }
    Ok(samples)
}

pub(super) fn output_bits(image: &ImageHeader) -> u8 {
    image.metadata.bit_depth.bits_per_sample.clamp(1, 16) as u8
}

pub(super) fn canvas_to_image(canvas: &[SamplePlane], image: &ImageHeader, threads: usize) -> Result<Image> {
    let bits = output_bits(image);
    let max = ((1u32 << bits) - 1) as f32;
    let (color, wanted) = canvas_layout(image);
    let pixels = image.size.width as usize * image.size.height as usize;
    let (width, height) = (image.size.width, image.size.height);
    let pixels = if bits <= 8 {
        Pixels::U8(quantise_planes(canvas, &wanted, pixels, max, threads, |v| v as u8)?)
    } else {
        Pixels::U16(quantise_planes(canvas, &wanted, pixels, max, threads, |v| v as u16)?)
    };
    Image::new(width, height, bits, color, pixels)
}

pub(super) fn canvas_to_float(canvas: &[SamplePlane], image: &ImageHeader) -> Result<FloatImage> {
    let (color, wanted) = canvas_layout(image);
    let channels = color.channels();
    let pixels = image.size.width as usize * image.size.height as usize;
    let mut samples = vec![0f32; pixels * channels];
    for (out, index) in wanted.into_iter().enumerate() {
        let plane = canvas
            .get(index)
            .ok_or_else(|| Error::corrupt(CODEC, "missing channel"))?;
        if plane.data.len() != pixels {
            return Err(Error::corrupt(CODEC, "channel size"));
        }
        for (pixel, &v) in samples.chunks_exact_mut(channels).zip(&plane.data) {
            pixel[out] = v;
        }
    }
    FloatImage::new(image.size.width, image.size.height, color, samples)
}

pub(super) fn orient_float(image: &FloatImage, orientation: crate::ops::Orientation) -> Result<FloatImage> {
    use crate::ops::Orientation::{
        FlipHorizontal, FlipVertical, Normal, Rotate90, Rotate180, Rotate270, Transpose, Transverse,
    };
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let (out_w, out_h) = if matches!(orientation, Transpose | Rotate90 | Transverse | Rotate270) {
        (h, w)
    } else {
        (w, h)
    };
    let source = |x: usize, y: usize| match orientation {
        Normal => (x, y),
        FlipHorizontal => (w - 1 - x, y),
        Rotate180 => (w - 1 - x, h - 1 - y),
        FlipVertical => (x, h - 1 - y),
        Transpose => (y, x),
        Rotate90 => (y, h - 1 - x),
        Transverse => (w - 1 - y, h - 1 - x),
        Rotate270 => (w - 1 - y, x),
    };
    let mut data = Vec::with_capacity(image.data().len());
    for y in 0..out_h {
        for x in 0..out_w {
            let (sx, sy) = source(x, y);
            let at = (sy * w + sx) * c;
            data.extend_from_slice(&image.data()[at..at + c]);
        }
    }
    FloatImage::new(out_w as u32, out_h as u32, image.color(), data)
}
