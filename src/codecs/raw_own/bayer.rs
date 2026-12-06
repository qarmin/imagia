//! Shared pieces of the maker format readers: building a Bayer [`RawMosaic`] from what a maker file stores, black
//! levels measured on masked sensor areas, and finding the Bayer phase from the picture when the file does not say it.

use super::tiff::{Ifd, Tiff, first_uint, text};
use super::{Cfa, RawMosaic, corrupt};
use crate::Result;

pub(super) const RED: u8 = 0;
pub(super) const GREEN: u8 = 1;
pub(super) const BLUE: u8 = 2;

/// The 2x2 colour pattern in row order, origin at the top-left corner of the active area.
pub(super) type Pattern = [u8; 4];

/// Everything a maker reader knows about one Bayer sensor dump.
pub(super) struct Bayer {
    pub make: String,
    pub model: String,
    pub width: usize,
    pub height: usize,
    pub bits: u8,
    pub samples: Vec<u16>,
    pub pattern: Pattern,
    /// top, left, bottom, right of the active area in the stored image.
    pub active: [u32; 4],
    /// Final crop inside the active area as x, y, width, height; the whole active area when `None`.
    pub crop: Option<[u32; 4]>,
    /// Black per 2x2 pattern position (relative to the active area origin).
    pub black: [f64; 4],
    pub white: f64,
    /// White balance multipliers for red, green and blue as shot.
    pub wb: Option<[f64; 3]>,
    pub orientation: u16,
}

impl Bayer {
    pub fn into_mosaic(self) -> Result<RawMosaic> {
        let [top, left, bottom, right] = self.active;
        if self.samples.len() != self.width * self.height
            || top >= bottom
            || left >= right
            || bottom as usize > self.height
            || right as usize > self.width
        {
            return Err(corrupt("raw image geometry"));
        }
        let (area_w, area_h) = (right - left, bottom - top);
        let crop = match self.crop {
            Some([x, y, w, h]) if w > 0 && h > 0 && x + w <= area_w && y + h <= area_h => [x, y, w, h],
            _ => [0, 0, area_w, area_h],
        };
        let as_shot_neutral = match self.wb {
            Some([r, g, b]) if r > 0.0 && g > 0.0 && b > 0.0 => vec![g / r, 1.0, g / b],
            _ => Vec::new(),
        };
        Ok(RawMosaic {
            make: self.make,
            model: self.model,
            width: self.width as u32,
            height: self.height as u32,
            planes: 1,
            bits: self.bits,
            samples: self.samples,
            cfa: Some(Cfa {
                rows: 2,
                cols: 2,
                pattern: self.pattern.to_vec(),
            }),
            active_area: self.active,
            crop,
            black_repeat: [2, 2],
            black: self.black.to_vec(),
            black_delta_h: Vec::new(),
            black_delta_v: Vec::new(),
            white: vec![self.white],
            calibrations: Vec::new(),
            analog_balance: Vec::new(),
            as_shot_neutral,
            as_shot_white_xy: None,
            orientation: self.orientation,
        })
    }
}

/// `Make`, `Model` and `Orientation` of the first directory.
pub(super) fn identity(tiff: &Tiff<'_>, ifd0: &Ifd) -> (String, String, u16) {
    let orientation = first_uint(tiff, ifd0, 274)
        .and_then(|o| u16::try_from(o).ok())
        .filter(|o| (1..=8).contains(o))
        .unwrap_or(1);
    (text(tiff, ifd0, 271), text(tiff, ifd0, 272), orientation)
}

/// Shifts a pattern whose origin is at `(0, 0)` of the stored image to the active area origin `(left, top)`.
pub(super) fn shift_pattern(pattern: Pattern, left: u32, top: u32) -> Pattern {
    let (dx, dy) = ((left & 1) as usize, (top & 1) as usize);
    std::array::from_fn(|i| {
        let (x, y) = (i % 2, i / 2);
        pattern[((y + dy) % 2) * 2 + (x + dx) % 2]
    })
}

/// A 2x2 TIFF/EP `CFAPattern` (codes 0 red, 1 green, 2 blue).
pub(super) fn tiff_pattern(tiff: &Tiff<'_>, ifd: &Ifd) -> Option<Pattern> {
    let dims = super::tiff::uints(tiff, ifd, 33421);
    let bytes = tiff.bytes(ifd.get(33422)?);
    if !(dims.is_empty() || dims == [2, 2]) {
        return None;
    }
    let pattern: Pattern = bytes.try_into().ok()?;
    let rgb = pattern.iter().all(|&c| c <= BLUE)
        && pattern.iter().filter(|&&c| c == GREEN).count() == 2
        && pattern.contains(&RED)
        && pattern.contains(&BLUE);
    rgb.then_some(pattern)
}

/// Mean per 2x2 position of the samples in `rect` (top, left, bottom, right); the positions are relative to
/// `origin` (x, y). `None` when the rectangle is too small to measure.
pub(super) fn masked_black(
    samples: &[u16],
    width: usize,
    rect: [usize; 4],
    origin: (usize, usize),
) -> Option<[f64; 4]> {
    let [top, left, bottom, right] = rect;
    if bottom <= top + 1 || right <= left + 1 || bottom * width > samples.len() || right > width {
        return None;
    }
    let mut sums = [0.0_f64; 4];
    let mut counts = [0_u64; 4];
    for y in top..bottom {
        let row = &samples[y * width..(y + 1) * width];
        for (x, &v) in row.iter().enumerate().take(right).skip(left) {
            let p = ((y + 2 - origin.1 % 2) % 2) * 2 + (x + 2 - origin.0 % 2) % 2;
            sums[p] += f64::from(v);
            counts[p] += 1;
        }
    }
    if counts.contains(&0) {
        return None;
    }
    Some(std::array::from_fn(|i| sums[i] / counts[i] as f64))
}

/// True when the two greens of a 2x2 cell (origin at the top-left of `active`) sit on its main diagonal: the green
/// pair of a cell differs much less between its two samples than red from blue. For files that do not store their
/// pattern.
pub(super) fn greens_on_main_diagonal(samples: &[u16], width: usize, active: [u32; 4]) -> bool {
    let [top, left, bottom, right] = active.map(|v| v as usize);
    let (mut main, mut anti) = (0_u64, 0_u64);
    for y in (top..bottom.saturating_sub(1)).step_by(8) {
        for x in (left..right.saturating_sub(1)).step_by(8) {
            let at = |dx: usize, dy: usize| i64::from(samples[(y + dy) * width + x + dx]);
            main += at(0, 0).abs_diff(at(1, 1));
            anti += at(1, 0).abs_diff(at(0, 1));
        }
    }
    main <= anti
}

/// The pattern at the active area origin `(left, top)` when the greens are where [`greens_on_main_diagonal`] says and
/// red sits in the even columns of the stored image.
pub(super) fn pattern_red_in_even_columns(greens_on_main: bool, left: u32) -> Pattern {
    let mut pattern = [GREEN; 4];
    let (a, b) = if greens_on_main { (1, 2) } else { (0, 3) };
    let a_column_even = (left as usize + a % 2).is_multiple_of(2);
    pattern[a] = if a_column_even { RED } else { BLUE };
    pattern[b] = if a_column_even { BLUE } else { RED };
    pattern
}

/// Black levels per pattern position from levels given per colour (red, green, green, blue order).
pub(super) fn black_by_colour(pattern: Pattern, rggb: [f64; 4]) -> [f64; 4] {
    let mut greens = [rggb[1], rggb[2]].into_iter();
    pattern.map(|c| match c {
        RED => rggb[0],
        BLUE => rggb[3],
        _ => greens.next().unwrap_or(rggb[1]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifting_by_one_column_swaps_the_columns() {
        assert_eq!(
            shift_pattern([RED, GREEN, GREEN, BLUE], 1, 0),
            [GREEN, RED, BLUE, GREEN]
        );
        assert_eq!(
            shift_pattern([RED, GREEN, GREEN, BLUE], 1, 1),
            [BLUE, GREEN, GREEN, RED]
        );
        assert_eq!(
            shift_pattern([RED, GREEN, GREEN, BLUE], 2, 4),
            [RED, GREEN, GREEN, BLUE]
        );
    }

    #[test]
    fn greens_are_found_from_a_synthetic_picture() {
        let (w, h) = (64, 64);
        let mut samples = vec![0_u16; w * h];
        for y in 0..h {
            for x in 0..w {
                samples[y * w + x] = match (x % 2, y % 2) {
                    (0, 0) => 1000 + (x * 7 % 13) as u16 * 40,
                    (1, 1) => 400 + (y * 5 % 11) as u16 * 30,
                    _ => 2000 + ((x + y) % 5) as u16,
                };
            }
        }
        assert!(!greens_on_main_diagonal(&samples, w, [0, 0, h as u32, w as u32]));
        assert!(greens_on_main_diagonal(&samples, w, [0, 1, h as u32, w as u32]));
        assert_eq!(pattern_red_in_even_columns(false, 0), [RED, GREEN, GREEN, BLUE]);
        assert_eq!(pattern_red_in_even_columns(true, 1), [GREEN, RED, BLUE, GREEN]);
        assert_eq!(pattern_red_in_even_columns(false, 2), [RED, GREEN, GREEN, BLUE]);
    }
}
