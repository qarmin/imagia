//! Canon sRAW and sRAW2 of CR2 files: a lossless JPEG with three components, Y at 2x1 sampling and Cb and Cr at 1x1,
//! 15 bits. The scan delivers `[Y1 Y2 Cb Cr]` per pair of pixels; its samples are cut into vertical slices (`0xC640`,
//! widths in samples) as for the full raw. Cb and Cr belong to the even pixel; the odd pixel takes the mean of its
//! two neighbours (the last one repeats its left). Colour is `R = Y + Cr`, `B = Y + Cb`, `G = Y - (778 Cb + 2048 Cr) / 4096`
//! with Cb and Cr centred on half the range. All of it was fitted to LibRaw's RGB of 16 files (residual below one
//! step on the even pixels); LibRaw then scales the channels by gains of its own that the files do not state (the
//! green one is the same on every file, the others follow the white balance), so the result keeps the camera's white
//! balance and the picture is developed with unit multipliers. The sampling 2x2 (mRAW) is not decoded.

use super::bayer;
use super::tiff::{Ifd, Tiff, uints};
use super::{RawMosaic, corrupt, unsupported};
use crate::Result;
use crate::codecs::DecodeOptions;
use crate::codecs::jpeg_lossless::decode_interleaved;

const SLICES: u16 = 0xC640;
const PIXELS_PER_MCU: usize = 2;
const SAMPLES_PER_MCU: usize = 4;

/// RGB of one pixel from its luma and the (already interpolated) chroma, centred.
#[inline]
fn rgb(y: i32, cb: i32, cr: i32) -> [i32; 3] {
    [y + cr, y - ((778 * cb + 2048 * cr) >> 12), y + cb]
}

pub(super) fn decode(
    tiff: &Tiff<'_>,
    ifd0: &Ifd,
    raw: &Ifd,
    stream: &[u8],
    options: &DecodeOptions,
) -> Result<RawMosaic> {
    let frame = decode_interleaved(stream)?;
    if frame.factors != [(2, 1), (1, 1), (1, 1)] {
        return Err(unsupported("Canon mRAW (vertically subsampled chroma)"));
    }
    let total = frame.samples.len();
    let slices: Vec<usize> = match uints(tiff, raw, SLICES).as_slice() {
        [n, w, last] if *w > 0 && *last > 0 && *n < 64 => {
            let mut list = vec![*w as usize; *n as usize];
            list.push(*last as usize);
            list
        }
        _ => vec![frame.mcu_cols * SAMPLES_PER_MCU],
    };
    let row_samples: usize = slices.iter().sum();
    if row_samples == 0 || !row_samples.is_multiple_of(SAMPLES_PER_MCU) || !total.is_multiple_of(row_samples) {
        return Err(corrupt("sRAW slices do not divide the JPEG frame"));
    }
    let (width, height) = (row_samples / SAMPLES_PER_MCU * PIXELS_PER_MCU, total / row_samples);
    options.limits.check(width as u32, height as u32, 3, 2)?;

    let mut raster = vec![0_u16; total];
    let (mut stream_at, mut x0) = (0, 0);
    for &sw in &slices {
        for y in 0..height {
            raster[y * row_samples + x0..y * row_samples + x0 + sw]
                .copy_from_slice(&frame.samples[stream_at..stream_at + sw]);
            stream_at += sw;
        }
        x0 += sw;
    }

    let centre = 1_i32 << (frame.precision - 1);
    let max_value = (1_i32 << 16) - 1;
    let mut samples = vec![0_u16; width * height * 3];
    for (row, out) in raster
        .chunks_exact(row_samples)
        .zip(samples.chunks_exact_mut(width * 3))
    {
        let mcus = row.as_chunks::<SAMPLES_PER_MCU>().0;
        for (m, &[y1, y2, cb, cr]) in mcus.iter().enumerate() {
            let (cb, cr) = (i32::from(cb) - centre, i32::from(cr) - centre);
            let (next_cb, next_cr) = mcus
                .get(m + 1)
                .map_or((cb, cr), |n| (i32::from(n[2]) - centre, i32::from(n[3]) - centre));
            let odd = ((cb + next_cb + 1) >> 1, (cr + next_cr + 1) >> 1);
            for (x, (luma, (cb, cr))) in [(y1, (cb, cr)), (y2, odd)].into_iter().enumerate() {
                let px = &mut out[(m * PIXELS_PER_MCU + x) * 3..][..3];
                for (o, v) in px.iter_mut().zip(rgb(i32::from(luma), cb, cr)) {
                    *o = v.clamp(0, max_value) as u16;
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
        opcode_list2: Vec::new(),
        opcode_list3: Vec::new(),
        orientation,
    })
}
