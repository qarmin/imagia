//! APNG: frames composed onto the canvas, and the encoder that stores what changed between them.

use super::{
    AnimFrame, CODEC, DEFAULT, Info, SIGNATURE, compress_rows, corrupt, decode_pixels, parse, placed, write_chunk,
};
use crate::{ColorType, Error, Image, Pixels, Result, codecs::DecodeOptions, prelude::*};

const RGBA: usize = 4;

/// RGBA samples of the whole picture at the depth of the file.
#[derive(Clone)]
enum Canvas {
    Bytes(Vec<u8>),
    Words(Vec<u16>),
}

impl Canvas {
    fn new(samples: usize, deep: bool) -> Self {
        if deep {
            Self::Words(vec![0; samples])
        } else {
            Self::Bytes(vec![0; samples])
        }
    }

    fn image(&self, width: u32, height: u32) -> Result<Image> {
        let (bits, pixels) = match self {
            Self::Bytes(samples) => (8, Pixels::U8(samples.clone())),
            Self::Words(samples) => (16, Pixels::U16(samples.clone())),
        };
        Image::new(width, height, bits, ColorType::Rgba, pixels)
    }
}

/// The place of a frame on a canvas of `stride` pixels per row.
#[derive(Clone, Copy)]
struct Rect {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    stride: usize,
}

impl Rect {
    fn rows<S>(self, canvas: &mut [S]) -> impl Iterator<Item = &mut [S]> {
        canvas
            .chunks_exact_mut(self.stride * RGBA)
            .skip(self.y)
            .take(self.height)
            .map(move |row| &mut row[self.x * RGBA..(self.x + self.width) * RGBA])
    }
}

fn draw<S: Copy + Default + PartialEq + Into<u64> + TryFrom<u64>>(
    canvas: &mut [S],
    rect: Rect,
    color: ColorType,
    samples: &[S],
    opaque: S,
    replace: bool,
) {
    let channels = color.channels();
    let max: u64 = opaque.into();
    for (row, source) in rect.rows(canvas).zip(samples.chunks_exact(rect.width * channels)) {
        for (dst, src) in row
            .as_chunks_mut::<RGBA>()
            .0
            .iter_mut()
            .zip(source.chunks_exact(channels))
        {
            let rgba = match color {
                ColorType::Gray => [src[0], src[0], src[0], opaque],
                ColorType::GrayAlpha => [src[0], src[0], src[0], src[1]],
                ColorType::Rgb => [src[0], src[1], src[2], opaque],
                ColorType::Rgba | ColorType::Cmyk => [src[0], src[1], src[2], src[3]],
            };
            if replace || rgba[3] == opaque {
                *dst = rgba;
            } else if rgba[3] != S::default() {
                let (above, below): (u64, u64) = (rgba[3].into(), dst[3].into());
                let alpha = above * max + below * (max - above);
                for (dst, src) in dst.iter_mut().zip(rgba).take(3) {
                    let mixed = src.into() * above * max + (*dst).into() * below * (max - above);
                    *dst = S::try_from((mixed + alpha / 2) / alpha).unwrap_or(opaque);
                }
                dst[3] = S::try_from((alpha + max / 2) / max).unwrap_or(opaque);
            }
        }
    }
}

/// APNG frames composed onto the canvas as RGBA of 8 bits, or 16 for a 16-bit file, one per call (the default image is skipped when it is not part
/// of the animation); a PNG without animation gives its image as the only frame. A file that breaks after the first
/// frame ends the iteration without an error.
pub(crate) struct Frames {
    info: Info,
    idat: Vec<u8>,
    options: DecodeOptions,
    pending: alloc::vec::IntoIter<AnimFrame>,
    canvas: Canvas,
    still: Option<crate::Frame>,
    produced: usize,
    done: bool,
}

impl Frames {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        let mut parsed = parse(bytes, true, options)?;
        let (w, h) = (parsed.info.width as usize, parsed.info.height as usize);
        let deep = parsed.info.depth == 16;
        let mut still = None;
        let mut pending = Vec::new();
        let count = parsed.animation_frames.unwrap_or(0) as usize;
        if count == 0 || parsed.frames.is_empty() {
            let (color, pixels) = decode_pixels(
                &parsed.info,
                parsed.info.width,
                parsed.info.height,
                &parsed.idat,
                options,
            )?;
            let bits = if deep { 16 } else { 8 };
            let image = Image::new(parsed.info.width, parsed.info.height, bits, color, pixels)?;
            still = Some(crate::Frame { image, delay_ms: 0 });
        } else {
            options
                .limits
                .check(w as u32, h as u32, RGBA, if deep { 2 } else { 1 })?;
            pending = core::mem::take(&mut parsed.frames);
            pending.truncate(count);
        }
        let canvas = Canvas::new(if still.is_some() { 0 } else { w * h * RGBA }, deep);
        Ok(Self {
            info: parsed.info,
            idat: parsed.idat,
            options: *options,
            pending: pending.into_iter(),
            canvas,
            still,
            produced: 0,
            done: false,
        })
    }

    pub(crate) fn frame_bytes(&self) -> u64 {
        u64::from(self.info.width) * u64::from(self.info.height) * RGBA as u64 * u64::from(self.info.depth.div_ceil(8))
    }

    fn compose(&mut self, frame: &AnimFrame) -> Result<crate::Frame> {
        let (w, h) = (self.info.width as usize, self.info.height as usize);
        let data = if frame.uses_idat { &self.idat } else { &frame.data };
        let (fx, fy, fw, fh) = (
            frame.x as usize,
            frame.y as usize,
            frame.width as usize,
            frame.height as usize,
        );
        if fw == 0 || fh == 0 || fx.saturating_add(fw) > w || fy.saturating_add(fh) > h {
            return Err(corrupt("frame outside the canvas"));
        }
        let (color, pixels) = decode_pixels(&self.info, fw as u32, fh as u32, data, &self.options)?;
        let before = (frame.dispose == placed::DISPOSE_PREVIOUS).then(|| self.canvas.clone());
        let rect = Rect {
            x: fx,
            y: fy,
            width: fw,
            height: fh,
            stride: w,
        };
        let replace = frame.blend == placed::BLEND_SOURCE;
        match (&mut self.canvas, &pixels) {
            (Canvas::Bytes(canvas), Pixels::U8(samples)) => draw(canvas, rect, color, samples, u8::MAX, replace),
            (Canvas::Words(canvas), Pixels::U16(samples)) => draw(canvas, rect, color, samples, u16::MAX, replace),
            _ => return Err(corrupt("frame of another depth")),
        }
        let den = if frame.delay_den == 0 {
            100
        } else {
            u32::from(frame.delay_den)
        };
        let composed = crate::Frame {
            image: self.canvas.image(w as u32, h as u32)?,
            delay_ms: u32::from(frame.delay_num) * 1000 / den,
        };
        match frame.dispose {
            placed::DISPOSE_BACKGROUND => match &mut self.canvas {
                Canvas::Bytes(canvas) => rect.rows(canvas).for_each(|row| row.fill(0)),
                Canvas::Words(canvas) => rect.rows(canvas).for_each(|row| row.fill(0)),
            },
            placed::DISPOSE_PREVIOUS => {
                if let Some(before) = before {
                    self.canvas = before;
                }
            }
            _ => {}
        }
        Ok(composed)
    }
}

impl Iterator for Frames {
    type Item = Result<crate::Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        if let Some(frame) = self.still.take() {
            self.done = true;
            return Some(Ok(frame));
        }
        let Some(frame) = self.pending.next() else {
            self.done = true;
            return None;
        };
        match crate::error::guard("png", || self.compose(&frame)) {
            Ok(frame) => {
                self.produced += 1;
                Some(Ok(frame))
            }
            Err(e) => {
                self.done = true;
                (self.produced == 0).then_some(Err(e))
            }
        }
    }
}

/// All frames of an APNG; see [`Frames`].
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    let frames = Frames::open(bytes, options)?;
    let frame_bytes = frames.frame_bytes();
    let mut out = Vec::new();
    for frame in frames {
        out.push(frame?);
        crate::animation::check_total(out.len(), frame_bytes, options)?;
    }
    Ok(out)
}

/// Layout of the canvases the encoder compares: RGBA rows of `width` pixels with big endian samples of `sample` bytes.
#[derive(Clone, Copy)]
struct Layout {
    width: usize,
    height: usize,
    /// Bytes per sample.
    sample: usize,
    /// Channels that are stored: 3 when every frame is opaque.
    channels: usize,
}

impl Layout {
    const fn pixel(self) -> usize {
        RGBA * self.sample
    }

    const fn stored_pixel(self) -> usize {
        self.channels * self.sample
    }

    fn is_opaque(self, pixel: &[u8]) -> bool {
        pixel[(RGBA - 1) * self.sample..].iter().all(|&v| v == u8::MAX)
    }
}

struct FramePlan {
    x0: usize,
    y0: usize,
    fw: usize,
    fh: usize,
    compressed: Vec<u8>,
    blend_over: bool,
}

fn pack_rect(canvas: &[u8], layout: Layout, (x0, y0, fw, fh): (usize, usize, usize, usize)) -> Vec<u8> {
    let pixel = layout.pixel();
    let mut out = Vec::with_capacity(fw * fh * layout.stored_pixel());
    for y in y0..y0 + fh {
        let row = &canvas[(y * layout.width + x0) * pixel..][..fw * pixel];
        for p in row.chunks_exact(pixel) {
            out.extend_from_slice(&p[..layout.stored_pixel()]);
        }
    }
    out
}

/// The smallest rectangle that turns `base` (the canvas before the frame, none for the first frame) into `canvas`, stored
/// either as is or, when no changed pixel is translucent, with the unchanged pixels transparent for blend over.
fn plan_frame(canvas: &[u8], base: Option<&[u8]>, layout: Layout) -> FramePlan {
    let (w, h, pixel) = (layout.width, layout.height, layout.pixel());
    let (mut x0, mut y0, mut x1, mut y1) = (0, 0, w, h);
    if let Some(base) = base {
        (x0, y0, x1, y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * pixel;
                if base[i..i + pixel] != canvas[i..i + pixel] {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x1 == 0 {
            (x0, y0, x1, y1) = (0, 0, 1, 1);
        }
    }
    let (fw, fh) = (x1 - x0, y1 - y0);
    let rect = (x0, y0, fw, fh);
    let mut compressed = compress_rows(
        &pack_rect(canvas, layout, rect),
        fh,
        fw * layout.stored_pixel(),
        layout.stored_pixel(),
        DEFAULT,
    );
    let mut blend_over = false;
    if let (Some(base), 4) = (base, layout.channels) {
        let mut over = pack_rect(canvas, layout, rect);
        let mut valid = true;
        for y in 0..fh {
            for x in 0..fw {
                let i = ((y0 + y) * w + x0 + x) * pixel;
                if base[i..i + pixel] == canvas[i..i + pixel] {
                    over[(y * fw + x) * pixel..][..pixel].fill(0);
                } else if !layout.is_opaque(&canvas[i..i + pixel]) {
                    valid = false;
                }
            }
        }
        if valid {
            let candidate = compress_rows(&over, fh, fw * pixel, pixel, DEFAULT);
            if candidate.len() < compressed.len() {
                (compressed, blend_over) = (candidate, true);
            }
        }
    }
    FramePlan {
        x0,
        y0,
        fw,
        fh,
        compressed,
        blend_over,
    }
}

/// APNG: every frame after the first stores only the bounding box of the pixels that changed; blend over with the
/// unchanged pixels transparent is used instead of blend source when it is smaller and no changed pixel is translucent.
/// With an alpha channel the previous frame is also disposed to the background (transparent) when that makes the
/// rectangle of the next frame smaller, or to the previous canvas (dispose op 2) when the frame after it returns to
/// what was there before. One frame of more than 8 bits makes the file a 16-bit one.
pub(crate) fn encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let (w, h) = (first.image.width() as usize, first.image.height() as usize);
    let deep = frames.iter().any(|f| f.image.bits() > 8);
    let mut canvases: Vec<Vec<u8>> = Vec::with_capacity(frames.len());
    for f in frames {
        if (f.image.width() as usize, f.image.height() as usize) != (w, h) {
            return Err(Error::unsupported(CODEC, "all frames need the same size"));
        }
        canvases.push(placed::rgba_bytes(&f.image, deep)?);
    }
    let mut layout = Layout {
        width: w,
        height: h,
        sample: if deep { 2 } else { 1 },
        channels: RGBA,
    };
    let pixel = layout.pixel();
    let opaque = canvases
        .iter()
        .all(|c| c.chunks_exact(pixel).all(|p| layout.is_opaque(p)));
    if opaque {
        layout.channels = 3;
    }
    let mut plans: Vec<FramePlan> = Vec::with_capacity(frames.len());
    let mut disposes = vec![0u8; frames.len()];
    for (n, canvas) in canvases.iter().enumerate() {
        let base = (n > 0).then(|| canvases[n - 1].as_slice());
        let mut plan = plan_frame(canvas, base, layout);
        if n > 0 && !opaque {
            let previous = &plans[n - 1];
            let mut cleared = canvases[n - 1].clone();
            for y in previous.y0..previous.y0 + previous.fh {
                cleared[(y * w + previous.x0) * pixel..(y * w + previous.x0 + previous.fw) * pixel].fill(0);
            }
            if cleared != canvases[n - 1] {
                let alternative = plan_frame(canvas, Some(&cleared), layout);
                if alternative.compressed.len() < plan.compressed.len() {
                    disposes[n - 1] = placed::DISPOSE_BACKGROUND;
                    plan = alternative;
                }
            }
        }
        // Restoring the canvas of two frames back is exact only when that frame was left in place.
        if n >= 2 && disposes[n - 2] == placed::DISPOSE_NONE && canvases[n - 2] != canvases[n - 1] {
            let alternative = plan_frame(canvas, Some(&canvases[n - 2]), layout);
            if alternative.compressed.len() < plan.compressed.len() {
                disposes[n - 1] = placed::DISPOSE_PREVIOUS;
                plan = alternative;
            }
        }
        plans.push(plan);
    }
    let mut out = Vec::new();
    out.extend_from_slice(SIGNATURE);
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&(w as u32).to_be_bytes());
    header.extend_from_slice(&(h as u32).to_be_bytes());
    header.extend_from_slice(&[
        if deep { 16 } else { 8 },
        if opaque { placed::COLOR_RGB } else { placed::COLOR_RGBA },
        0,
        0,
        0,
    ]);
    write_chunk(&mut out, *b"IHDR", &header);
    if frames.len() > 1 {
        let mut actl = (frames.len() as u32).to_be_bytes().to_vec();
        actl.extend_from_slice(&u32::from(loops).to_be_bytes());
        write_chunk(&mut out, *b"acTL", &actl);
    }
    let mut sequence = 0u32;
    for (n, (frame, plan)) in frames.iter().zip(&plans).enumerate() {
        if frames.len() > 1 {
            let mut fctl = Vec::with_capacity(26);
            for v in [sequence, plan.fw as u32, plan.fh as u32, plan.x0 as u32, plan.y0 as u32] {
                fctl.extend_from_slice(&v.to_be_bytes());
            }
            fctl.extend_from_slice(&placed::delay_fraction(frame.delay_ms));
            fctl.extend_from_slice(&[disposes[n], u8::from(plan.blend_over)]);
            sequence += 1;
            write_chunk(&mut out, *b"fcTL", &fctl);
        }
        if n == 0 {
            write_chunk(&mut out, *b"IDAT", &plan.compressed);
        } else {
            let mut body = sequence.to_be_bytes().to_vec();
            body.extend_from_slice(&plan.compressed);
            sequence += 1;
            write_chunk(&mut out, *b"fdAT", &body);
        }
    }
    write_chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}
