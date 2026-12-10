//! Canon sRAW and sRAW2 (Y at 2x1 sampling) and mRAW/sRAW1 (2x2) of CR2 files: a lossless JPEG with three components,
//! Cb and Cr at 1x1, 15 bits. The scan delivers `[Y1 Y2 Cb Cr]` per pair of pixels (`[Y00 Y10 Y01 Y11 Cb Cr]` per 2x2
//! block); its samples are cut into vertical slices (`0xC640`, widths in samples, one JPEG row of MCUs per slice row)
//! as for the full raw. Cb and Cr belong to the top left pixel of the MCU; the pixel to its right takes the mean of
//! its two horizontal neighbours (the last one repeats its left), the row below the mean of the rows above and below
//! (the last repeats), rounding up at every step. Colour is `R = Y + Cr`, `B = Y + Cb`, `G = Y - (778 Cb + 2048 Cr) / 4096`
//! with Cb and Cr centred on half the range. All of it was fitted to LibRaw's RGB of 16 files (residual below one
//! step on the even pixels); LibRaw then scales the channels by gains of its own that the files do not state (the
//! green one is the same on every file, the others follow the white balance), so the result keeps the camera's white
//! balance and the picture is developed with unit multipliers. Older bodies use other constants (see `rgb`).

use super::tiff::{Ifd, Tiff, uints};
use super::{RawMosaic, bayer, corrupt, unsupported};
use crate::Result;
use crate::codecs::DecodeOptions;
use crate::codecs::jpeg_lossless::decode_interleaved;

const SLICES: u16 = 0xC640;

/// RGB of one pixel from its luma and the (already interpolated) chroma, centred. Bodies of the ColorData versions 4
/// to 9 (Digic 4: 50D, 5D Mark II, 7D, 60D, 1D Mark IV) store the chroma at a quarter of the amplitude of the others.
#[inline]
fn rgb(y: i32, cb: i32, cr: i32, legacy: bool) -> [i32; 3] {
    if legacy {
        [
            y + ((22929 * cr) >> 12),
            y + ((-5640 * cb - 11751 * cr) >> 12),
            y + ((29040 * cb) >> 12),
        ]
    } else {
        [y + cr, y - ((778 * cb + 2048 * cr) >> 12), y + cb]
    }
}

pub(super) fn decode(
    tiff: &Tiff<'_>,
    ifd0: &Ifd,
    raw: &Ifd,
    stream: &[u8],
    legacy: bool,
    options: &DecodeOptions,
) -> Result<RawMosaic> {
    let frame = decode_interleaved(stream)?;
    let rows_per_mcu = match frame.factors.as_slice() {
        [(2, v @ (1 | 2)), (1, 1), (1, 1)] => *v,
        _ => return Err(unsupported("Canon sRAW with sampling factors other than 2x1 and 2x2")),
    };
    let samples_per_mcu = 2 * rows_per_mcu + 2;
    let total = frame.samples.len();
    let slices: Vec<usize> = match uints(tiff, raw, SLICES).as_slice() {
        [n, w, last] if *w > 0 && *last > 0 && *n < 64 => {
            let mut list = vec![*w as usize; *n as usize];
            list.push(*last as usize);
            list
        }
        _ => vec![frame.mcu_cols * samples_per_mcu],
    };
    let row_samples: usize = slices.iter().sum();
    if row_samples == 0 || !row_samples.is_multiple_of(samples_per_mcu) || !total.is_multiple_of(row_samples) {
        return Err(corrupt("sRAW slices do not divide the JPEG frame"));
    }
    let (mcu_cols, mcu_rows) = (row_samples / samples_per_mcu, total / row_samples);
    let (width, height) = (mcu_cols * 2, mcu_rows * rows_per_mcu);
    options.limits.check(width as u32, height as u32, 3, 2)?;

    let mut raster = vec![0_u16; total];
    let (mut stream_at, mut x0) = (0, 0);
    for &sw in &slices {
        for y in 0..mcu_rows {
            raster[y * row_samples + x0..y * row_samples + x0 + sw]
                .copy_from_slice(&frame.samples[stream_at..stream_at + sw]);
            stream_at += sw;
        }
        x0 += sw;
    }

    let centre = 1_i32 << (frame.precision - 1);
    let chroma_at = |mcu: &[u16]| {
        let [cb, cr] = [mcu[samples_per_mcu - 2], mcu[samples_per_mcu - 1]].map(|v| i32::from(v) - centre);
        [cb, cr]
    };
    // Chroma of every pixel column on the top pixel row of each MCU row.
    let mut top = vec![[0_i32; 2]; width * mcu_rows];
    for (row, out) in raster.chunks_exact(row_samples).zip(top.chunks_exact_mut(width)) {
        let mcus: Vec<&[u16]> = row.chunks_exact(samples_per_mcu).collect();
        for (m, mcu) in mcus.iter().enumerate() {
            let here = chroma_at(mcu);
            let next = mcus.get(m + 1).map_or(here, |n| chroma_at(n));
            out[2 * m] = here;
            out[2 * m + 1] = [0, 1].map(|c| (here[c] + next[c] + 1) >> 1);
        }
    }

    let max_value = (1_i32 << 16) - 1;
    let mut samples = vec![0_u16; width * height * 3];
    for (j, row) in raster.chunks_exact(row_samples).enumerate() {
        for (m, mcu) in row.chunks_exact(samples_per_mcu).enumerate() {
            for dy in 0..rows_per_mcu {
                for dx in 0..2 {
                    let x = 2 * m + dx;
                    let chroma = if dy == 0 {
                        top[j * width + x]
                    } else {
                        let below = top[(j + 1).min(mcu_rows - 1) * width + x];
                        let above = top[j * width + x];
                        [0, 1].map(|c| (above[c] + below[c] + 1) >> 1)
                    };
                    let luma = i32::from(mcu[dy * 2 + dx]);
                    let at = ((j * rows_per_mcu + dy) * width + x) * 3;
                    for (o, v) in samples[at..at + 3]
                        .iter_mut()
                        .zip(rgb(luma, chroma[0], chroma[1], legacy))
                    {
                        *o = v.clamp(0, max_value) as u16;
                    }
                }
            }
        }
    }
    let white = f64::from(samples.iter().copied().max().unwrap_or(1).max(1));

    let (make, model, orientation) = bayer::identity(tiff, ifd0);
    Ok(RawMosaic {
        make,
        model,
        width: width as u32,
        height: height as u32,
        planes: 3,
        bits: frame.precision,
        samples,
        cfa: None,
        active_area: [0, 0, height as u32, width as u32],
        crop: [0, 0, width as u32, height as u32],
        black_repeat: [1, 1],
        black: vec![0.0; 3],
        black_delta_h: Vec::new(),
        black_delta_v: Vec::new(),
        white: vec![white; 3],
        calibrations: Vec::new(),
        analog_balance: Vec::new(),
        as_shot_neutral: vec![1.0; 3],
        as_shot_white_xy: None,
        preview_matrix: None,
        previews: super::mosaic::Previews::default(),
        layout: super::mosaic::SensorLayout::Rectangular,
        opcode_list1: Vec::new(),
        opcode_list2: Vec::new(),
        opcode_list3: Vec::new(),
        orientation,
        default_scale: [1.0, 1.0],
    })
}
