//! The row writer: finished MCU rows become interleaved pixels (gray, RGB or RGBA) or are copied into component
//! planes that keep the sampling of the file.

use super::{Component, Scratch, upsample_row, ycc_to_rgb};
use crate::{ColorType, Image, prelude::*};

const CMYK_CHANNELS: usize = 4;

/// What the decoder writes out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// Gray or RGB pixels at the output size.
    Pixels,
    /// Opaque RGBA pixels at the output size (gray replicated), for GUI textures.
    Rgba,
    /// Every component at its own (scaled) size, one plane after the other, without upsampling or colour conversion.
    Planes,
    /// Interleaved C, M, Y, K ink amounts (0 none, 255 full) of a four-component stream.
    Cmyk,
    /// The four components of a stream interleaved as stored: no YCCK conversion, the Adobe inversion kept.
    CmykStored,
    /// The three components of a stream at the output size, interleaved as stored.
    YccStored,
}

impl Target {
    pub(super) fn keeps_inks(self) -> bool {
        matches!(self, Self::Cmyk | Self::CmykStored)
    }
}

/// How a four-component stream stores its inks.
#[derive(Clone, Copy)]
pub(super) struct CmykLayout {
    /// Components 0 to 2 are YCC (Adobe transform 2) and become RGB first.
    pub(super) ycck: bool,
    /// Values are stored as 255 minus the ink (every Adobe stream).
    pub(super) inverted: bool,
}

/// Where one component lives in the output buffer (rows tightly packed, `width` samples each).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlaneRect {
    pub offset: usize,
    pub width: usize,
    pub height: usize,
    /// Sample rows of this component per MCU row.
    pub strip_rows: usize,
}

/// A decoded picture: `data` holds the pixels for [`Target::Pixels`], the planes described by `planes` for
/// [`Target::Planes`].
pub(crate) struct Decoded {
    pub width: usize,
    pub height: usize,
    pub gray: bool,
    pub rgba: bool,
    pub data: Vec<u8>,
    pub planes: Vec<PlaneRect>,
    /// How many output pixels one chroma sample covers, horizontally and vertically (1, 1 for gray).
    pub chroma_factors: (usize, usize),
}

impl Decoded {
    pub(crate) fn into_image(self) -> Image {
        let color = match (self.rgba, self.gray) {
            (true, _) => ColorType::Rgba,
            (false, true) => ColorType::Gray,
            (false, false) => ColorType::Rgb,
        };
        Image::from_u8(self.width as u32, self.height as u32, color, self.data).unwrap_or_else(|_| unreachable_image())
    }
}

#[cold]
#[expect(clippy::unreachable, reason = "a 1x1 gray image always fits")]
fn unreachable_image() -> Image {
    Image::from_u8(1, 1, ColorType::Gray, vec![0]).unwrap_or_else(|_| unreachable!())
}

#[inline(always)]
fn interleave_three(first: &[u8], second: &[u8], third: &[u8], out: &mut [u8]) {
    for (((px, &a), &b), &c) in out.as_chunks_mut::<3>().0.iter_mut().zip(first).zip(second).zip(third) {
        *px = [a, b, c];
    }
}

/// Turns finished MCU rows into output rows, one MCU row behind the decoder (fancy upsampling looks one chroma
/// row ahead).
pub(super) struct Output {
    /// First MCU row held in `pixels` (0 for the whole image, the band start for a band).
    pub(super) mcu_base: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    /// Output rows per MCU row.
    pub(super) luma_strip: usize,
    pub(super) gray: bool,
    /// Three components stored as RGB (Adobe transform 0): copied, not converted.
    pub(super) rgb: bool,
    /// [`Target::YccStored`]: three components upsampled, but not converted.
    pub(super) keep_ycc: bool,
    /// [`Target::Rgba`]: every row is made gray or RGB in `staging`, then widened into `pixels`.
    pub(super) rgba: bool,
    pub(super) staging: Vec<u8>,
    pub(super) do_fancy: bool,
    pub(super) expand: [(usize, usize); 4],
    /// Four components: `Some` while the rows are written as ink amounts, `finish` converts them to RGB unless `keep_inks`.
    pub(super) cmyk: Option<CmykLayout>,
    pub(super) keep_inks: bool,
    /// Empty for [`Target::Pixels`]; the component planes in `pixels` otherwise.
    pub(super) planes: Vec<PlaneRect>,
    pub(super) pixels: Vec<u8>,
    pub(super) rows: [Vec<u8>; 4],
    pub(super) scratch: Scratch,
}

impl Output {
    /// Samples per pixel of the colour conversion: 1 for gray, 4 for CMYK, 3 otherwise.
    fn color_channels(&self) -> usize {
        if self.gray {
            1
        } else if self.cmyk.is_some() {
            CMYK_CHANNELS
        } else {
            3
        }
    }

    fn channels(&self) -> usize {
        if self.rgba { 4 } else { self.color_channels() }
    }

    /// A copy that owns the output of the MCU rows `mcu_rows` only.
    pub(super) fn band(&self, mcu_rows: core::ops::Range<usize>) -> Self {
        let rows_of =
            |strip: usize, height: usize| (mcu_rows.end * strip).min(height) - (mcu_rows.start * strip).min(height);
        let mut planes = Vec::with_capacity(self.planes.len());
        let mut len = 0;
        for p in &self.planes {
            let height = rows_of(p.strip_rows, p.height);
            planes.push(PlaneRect {
                offset: len,
                height,
                ..*p
            });
            len += p.width * height;
        }
        if planes.is_empty() {
            len = rows_of(self.luma_strip, self.height) * self.width * self.channels();
        }
        Self {
            mcu_base: mcu_rows.start,
            width: self.width,
            height: self.height,
            luma_strip: self.luma_strip,
            gray: self.gray,
            rgb: self.rgb,
            keep_ycc: self.keep_ycc,
            rgba: self.rgba,
            staging: self.staging.clone(),
            do_fancy: self.do_fancy,
            expand: self.expand,
            cmyk: self.cmyk,
            keep_inks: self.keep_inks,
            planes,
            pixels: vec![0; len],
            rows: self.rows.clone(),
            scratch: self.scratch.clone(),
        }
    }

    /// Copies the output of a finished `band` into place.
    pub(super) fn merge(&mut self, band: &Self) {
        if self.planes.is_empty() {
            let at = band.mcu_base * self.luma_strip * self.width * self.channels();
            self.pixels[at..at + band.pixels.len()].copy_from_slice(&band.pixels);
            return;
        }
        for (whole, part) in self.planes.iter().zip(&band.planes) {
            let at = whole.offset + band.mcu_base * whole.strip_rows * whole.width;
            let len = part.width * part.height;
            self.pixels[at..at + len].copy_from_slice(&band.pixels[part.offset..part.offset + len]);
        }
    }

    #[inline(always)]
    pub(super) fn emit<const AVX2: bool>(&mut self, comps: &[Component], mcu_row: usize) {
        if !self.planes.is_empty() {
            self.emit_planes(comps, mcu_row);
            return;
        }
        let luma = &comps[0];
        let first = mcu_row * luma.strip_rows;
        let last = ((mcu_row + 1) * luma.strip_rows).min(self.height);
        let y_base = self.mcu_base * self.luma_strip;
        let w = self.width;
        let channels = self.color_channels();
        let row_len = w * channels;
        for y in first..last {
            let at = (y - y_base) * w;
            if let Some(layout) = self.cmyk {
                self.emit_inks::<AVX2>(comps, y, layout, at);
                continue;
            }
            let row = if self.rgba {
                &mut self.staging[..row_len]
            } else {
                &mut self.pixels[at * channels..][..row_len]
            };
            let yrow = &luma.row(y)[..w];
            if self.gray {
                row.copy_from_slice(yrow);
            } else if self.rgb {
                interleave_three(yrow, &comps[1].row(y)[..w], &comps[2].row(y)[..w], row);
            } else {
                for k in 0..2 {
                    let (he, ve) = self.expand[k + 1];
                    upsample_row::<AVX2>(
                        &comps[k + 1],
                        y,
                        he,
                        ve,
                        self.do_fancy,
                        &mut self.rows[k][..w],
                        &mut self.scratch,
                    );
                }
                let (cb, cr) = (&self.rows[0][..w], &self.rows[1][..w]);
                if self.keep_ycc {
                    interleave_three(yrow, cb, cr, row);
                } else {
                    ycc_to_rgb::<AVX2>(yrow, cb, cr, row);
                }
            }
            if self.rgba {
                widen_to_rgba(
                    &self.staging[..row_len],
                    self.gray,
                    &mut self.pixels[at * 4..(at + w) * 4],
                );
            }
        }
    }

    /// One row of ink amounts: every component upsampled to full width, YCCK turned into CMY, stored values un-inverted.
    #[inline(always)]
    fn emit_inks<const AVX2: bool>(&mut self, comps: &[Component], y: usize, layout: CmykLayout, at: usize) {
        let w = self.width;
        for (k, comp) in comps.iter().enumerate() {
            let (he, ve) = self.expand[k];
            upsample_row::<AVX2>(
                comp,
                y,
                he,
                ve,
                self.do_fancy,
                &mut self.rows[k][..w],
                &mut self.scratch,
            );
        }
        let out = &mut self.pixels[at * CMYK_CHANNELS..][..w * CMYK_CHANNELS];
        let [r0, r1, r2, r3] = &self.rows;
        if layout.ycck {
            let rgb = &mut self.staging[..w * 3];
            ycc_to_rgb::<AVX2>(&r0[..w], &r1[..w], &r2[..w], rgb);
            for ((px, c), &k) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(rgb.as_chunks::<3>().0)
                .zip(&r3[..w])
            {
                *px = [c[0], c[1], c[2], u8::MAX - k];
            }
        } else {
            let invert = |v: u8| if layout.inverted { u8::MAX - v } else { v };
            for (x, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *px = [invert(r0[x]), invert(r1[x]), invert(r2[x]), invert(r3[x])];
            }
        }
    }

    /// Ink amounts as RGB (or opaque RGBA), `(255 - ink) * (255 - black) / 255` as the other CMYK paths do.
    fn inks_to_pixels(&mut self) {
        let channels = if self.rgba { 4 } else { 3 };
        let inks = core::mem::take(&mut self.pixels);
        let mut out = Vec::with_capacity(inks.len() / CMYK_CHANNELS * channels);
        for px in inks.as_chunks::<4>().0 {
            let light = |ink: u8| u32::from(u8::MAX - ink);
            let k = light(px[3]);
            for &ink in &px[..3] {
                out.push((light(ink) * k / u32::from(u8::MAX)) as u8);
            }
            if self.rgba {
                out.push(u8::MAX);
            }
        }
        self.pixels = out;
    }

    fn emit_planes(&mut self, comps: &[Component], mcu_row: usize) {
        for (c, plane) in comps.iter().zip(&self.planes) {
            let base = self.mcu_base * c.strip_rows;
            for r in mcu_row * c.strip_rows..((mcu_row + 1) * c.strip_rows).min(c.height) {
                let at = plane.offset + (r - base) * c.width;
                self.pixels[at..at + c.width].copy_from_slice(&c.row(r)[..c.width]);
            }
        }
    }

    pub(super) fn finish(mut self) -> Decoded {
        if self.cmyk.is_some() && !self.keep_inks {
            self.inks_to_pixels();
        }
        Decoded {
            width: self.width,
            height: self.height,
            gray: self.gray,
            rgba: self.rgba,
            data: self.pixels,
            planes: self.planes,
            chroma_factors: if self.gray { (1, 1) } else { self.expand[1] },
        }
    }
}

/// One gray or RGB row as opaque RGBA.
#[inline(always)]
fn widen_to_rgba(row: &[u8], gray: bool, out: &mut [u8]) {
    let out = out.as_chunks_mut::<4>().0.iter_mut();
    if gray {
        for (o, &g) in out.zip(row) {
            *o = [g, g, g, u8::MAX];
        }
    } else {
        for (o, p) in out.zip(row.as_chunks::<3>().0) {
            *o = [p[0], p[1], p[2], u8::MAX];
        }
    }
}
