//! Fujifilm `SuperCCD`: the photosites sit on a grid turned by 45 degrees. A logical sensor row of `fuji_width` samples
//! is one stored row (`interleaved` false), or two logical rows share a stored row sample by sample. Logical row `r`,
//! column `c` lands at row `fuji_width - 1 - c + r / 2`, column `c + (r + 1) / 2` of an upright Bayer "diamond" picture,
//! which is developed and then turned back into a rectangle of `(fuji_width - 1) * sqrt 2` by `rows / 2 * sqrt 2`
//! pixels. Layout and sizes found by matching `LibRaw`'s unrotated and developed output on 13 CC0 samples (black box).

use super::{
    Cfa, RawMosaic, SensorLayout,
    develop::{self, Tone},
    mosaic::Previews,
};
use crate::{ColorType, Image, Result};

/// Colours of logical rows 0 to 3, columns 0 and 1: red blue, green green, blue red, green green.
const LOGICAL_PATTERN: [u8; 8] = [0, 2, 1, 1, 2, 0, 1, 1];

/// Width and height of the logical sensor inside the active area.
pub(super) fn logical_size(m: &RawMosaic, interleaved: bool) -> (usize, usize) {
    let [top, left, bottom, right] = m.active_area.map(|v| v as usize);
    let (w, h) = (right - left, bottom - top);
    if interleaved { (w / 2, h * 2) } else { (w, h) }
}

fn stored_index(m: &RawMosaic, interleaved: bool, row: usize, col: usize) -> usize {
    let [top, left, ..] = m.active_area.map(|v| v as usize);
    let (y, x) = if interleaved {
        (row / 2, col * 2 + row % 2)
    } else {
        (row, col)
    };
    (top + y) * m.width as usize + left + x
}

/// The stored layout and active area (top, left, bottom, right) for record `0x0121` (`a`, `b`): the logical sensor is
/// `b / 2` wide and `2 * a` rows high, or the other way round, whichever fits the stored size; centred in it.
pub(super) fn layout(a: u32, b: u32, stored_w: u32, stored_h: u32) -> Option<(bool, [u32; 4])> {
    [(b / 2, a), (a, b / 2)].into_iter().find_map(|(width, half_rows)| {
        if width == 0 || half_rows == 0 {
            return None;
        }
        let (used_w, used_h, interleaved) = if stored_w >= width && stored_h >= 2 * half_rows {
            (width, 2 * half_rows, false)
        } else if stored_w >= 2 * width && stored_h >= half_rows {
            (2 * width, half_rows, true)
        } else {
            return None;
        };
        let (left, top) = ((stored_w - used_w) / 2, (stored_h - used_h) / 2);
        Some((interleaved, [top, left, top + used_h, left + used_w]))
    })
}

/// The colour filter pattern in stored coordinates (from the active area origin).
pub(super) fn stored_cfa(interleaved: bool) -> Cfa {
    if interleaved {
        let pattern = (0..2)
            .flat_map(|y| (0..4).map(move |x| LOGICAL_PATTERN[((2 * y + x % 2) % 4) * 2 + x / 2 % 2]))
            .collect();
        Cfa {
            rows: 2,
            cols: 4,
            pattern,
        }
    } else {
        Cfa {
            rows: 4,
            cols: 2,
            pattern: LOGICAL_PATTERN.to_vec(),
        }
    }
}

fn diamond_position(fuji_width: usize, row: usize, col: usize) -> (usize, usize) {
    (fuji_width - 1 - col + row / 2, col + row.div_ceil(2))
}

fn diamond_cfa(fuji_width: usize) -> Cfa {
    let mut pattern = vec![0; 4];
    for row in 0..4 {
        for col in 0..2 {
            let (y, x) = diamond_position(fuji_width, row, col);
            pattern[(y % 2) * 2 + x % 2] = LOGICAL_PATTERN[row * 2 + col];
        }
    }
    Cfa {
        rows: 2,
        cols: 2,
        pattern,
    }
}

/// The upright Bayer picture of a `SuperCCD` mosaic; sites outside the sensor hold the black level.
fn diamond(m: &RawMosaic, interleaved: bool) -> RawMosaic {
    let (fuji_width, rows) = logical_size(m, interleaved);
    let size = fuji_width + rows / 2;
    let black = m.black.first().copied().unwrap_or(0.0).clamp(0.0, 65535.0) as u16;
    let mut samples = vec![black; size * size];
    for row in 0..rows {
        for col in 0..fuji_width {
            let (y, x) = diamond_position(fuji_width, row, col);
            samples[y * size + x] = m.samples[stored_index(m, interleaved, row, col)];
        }
    }
    RawMosaic {
        width: size as u32,
        height: size as u32,
        samples,
        cfa: Some(diamond_cfa(fuji_width)),
        active_area: [0, 0, size as u32, size as u32],
        crop: [0, 0, size as u32, size as u32],
        black_repeat: [1, 1],
        black: vec![f64::from(black)],
        black_delta_h: Vec::new(),
        black_delta_v: Vec::new(),
        preview_matrix: m.colour_from_preview(),
        previews: Previews::default(),
        layout: SensorLayout::Rectangular,
        opcode_list1: Vec::new(),
        opcode_list2: Vec::new(),
        opcode_list3: Vec::new(),
        ..m.clone_header()
    }
}

/// Output size: `(fuji_width - 1) * sqrt 2` by `rows / 2 * sqrt 2`, rounded down.
fn output_size(fuji_width: usize, rows: usize) -> (usize, usize) {
    let r2 = core::f64::consts::SQRT_2;
    (
        ((fuji_width - 1) as f64 * r2) as usize,
        ((rows / 2) as f64 * r2) as usize,
    )
}

pub(super) fn develop(m: &RawMosaic, interleaved: bool, tone: Tone, threads: usize) -> Result<Image> {
    let (fuji_width, rows) = logical_size(m, interleaved);
    if fuji_width < 2 || rows < 2 {
        return Err(super::corrupt("SuperCCD sensor too small"));
    }
    let picture = develop::develop_square(&diamond(m, interleaved), Tone::Linear, threads)?;
    let (size_w, size_h) = (picture.width() as usize, picture.height() as usize);
    let linear = picture.samples_u16();
    let table = develop::output_table(tone);
    let (out_w, out_h) = output_size(fuji_width, rows);
    let step = core::f64::consts::FRAC_1_SQRT_2;
    let mut out = vec![0_u16; out_w * out_h * 3];
    crate::threading::for_each_chunk_mut(&mut out, out_w * 3 * 32, threads, |band, chunk| {
        for (r, line) in chunk.chunks_exact_mut(out_w * 3).enumerate() {
            let y = (band * 32 + r) as f64;
            for (x, px) in line.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let (col, half_row) = (x as f64 * step, y * step);
                let fy = (fuji_width - 1) as f64 - col + half_row;
                let fx = col + half_row;
                let (y0, x0) = (fy.floor().max(0.0) as usize, fx.floor().max(0.0) as usize);
                let (y0, x0) = (y0.min(size_h - 2), x0.min(size_w - 2));
                let (wy, wx) = ((fy - y0 as f64).clamp(0.0, 1.0), (fx - x0 as f64).clamp(0.0, 1.0));
                for (c, v) in px.iter_mut().enumerate() {
                    let at = |yy: usize, xx: usize| f64::from(linear[(yy * size_w + xx) * 3 + c]);
                    let top = at(y0, x0) * (1.0 - wx) + at(y0, x0 + 1) * wx;
                    let bottom = at(y0 + 1, x0) * (1.0 - wx) + at(y0 + 1, x0 + 1) * wx;
                    let value = (top * (1.0 - wy) + bottom * wy).round().clamp(0.0, 65535.0) as usize;
                    *v = table[value];
                }
            }
        }
    });
    Image::from_u16(out_w as u32, out_h as u32, 16, ColorType::Rgb, out)
}

/// A three-plane picture at a quarter of the output size, upright, for the colour estimate from the embedded JPEG:
/// each pixel is the mean of the red, green and blue sites of one four-row pattern block.
pub(super) fn colour_proxy(m: &RawMosaic, interleaved: bool) -> Option<RawMosaic> {
    let (fuji_width, rows) = logical_size(m, interleaved);
    let (out_w, out_h) = output_size(fuji_width, rows);
    let (w, h) = (out_w / 4, out_h / 4);
    if w < 8 || h < 8 {
        return None;
    }
    let step = core::f64::consts::FRAC_1_SQRT_2;
    let mut samples = Vec::with_capacity(w * h * 3);
    for py in 0..h {
        for px in 0..w {
            let col = ((4 * px + 2) as f64 * step) as usize & !1;
            let row = ((4 * py + 2) as f64 * core::f64::consts::SQRT_2) as usize & !3;
            let (col, row) = (col.min(fuji_width - 2), row.min(rows - 4));
            let mut sums = [0_u32; 3];
            let mut counts = [0_u32; 3];
            for dy in 0..4 {
                for dx in 0..2 {
                    let colour = usize::from(LOGICAL_PATTERN[dy * 2 + dx]);
                    sums[colour] += u32::from(m.samples[stored_index(m, interleaved, row + dy, col + dx)]);
                    counts[colour] += 1;
                }
            }
            samples.extend((0..3).map(|c| (sums[c] / counts[c].max(1)) as u16));
        }
    }
    Some(RawMosaic {
        width: w as u32,
        height: h as u32,
        planes: 3,
        samples,
        cfa: None,
        active_area: [0, 0, h as u32, w as u32],
        crop: [0, 0, w as u32, h as u32],
        black_repeat: [1, 1],
        black: vec![m.black.first().copied().unwrap_or(0.0); 3],
        black_delta_h: Vec::new(),
        black_delta_v: Vec::new(),
        white: vec![m.white.first().copied().unwrap_or(65535.0); 3],
        preview_matrix: None,
        previews: Previews::default(),
        layout: SensorLayout::Rectangular,
        opcode_list1: Vec::new(),
        opcode_list2: Vec::new(),
        opcode_list3: Vec::new(),
        ..m.clone_header()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_fit_the_stored_sizes_of_the_samples() {
        assert_eq!(layout(1388, 3688, 1904, 2776), Some((false, [0, 30, 2776, 1874])));
        assert_eq!(layout(1076, 2848, 1472, 2160), Some((false, [4, 24, 2156, 1448])));
        assert_eq!(layout(2060, 5472, 5600, 2060), Some((true, [0, 64, 2060, 5536])));
        assert_eq!(layout(1440, 4288, 2944, 2192), Some((true, [24, 32, 2168, 2912])));
        assert_eq!(layout(4000, 4000, 100, 100), None);
    }

    #[test]
    fn the_diamond_is_a_bayer_pattern() {
        for fuji_width in [1844, 1845] {
            let cfa = diamond_cfa(fuji_width);
            for row in 0..8 {
                for col in 0..6 {
                    let (y, x) = diamond_position(fuji_width, row, col);
                    assert_eq!(cfa.colour_at(x, y), LOGICAL_PATTERN[(row % 4) * 2 + col % 2]);
                }
            }
        }
        assert_eq!(diamond_cfa(1844).pattern, [1, 2, 0, 1]);
    }

    #[test]
    fn interleaved_pattern_follows_the_logical_one() {
        assert_eq!(stored_cfa(true).pattern, [0, 1, 2, 1, 2, 1, 0, 1]);
    }
}
