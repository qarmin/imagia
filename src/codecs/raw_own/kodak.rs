//! Kodak KDC of the `EasyShare` Z and P series (Z981, Z990, Z1015, P712, P880): TIFF files whose sub-IFD holds the
//! sensor data as 12-bit samples packed two in three bytes, most significant bits first, with no `StripOffsets` tag.
//! Tag `0xFD04` lists the strip offsets and `0xFD06` the byte counts, `0x0116` gives the rows per strip; both lists are
//! stored 64 bytes after the position their tags point to, and the data of a strip starts 64 bytes after its offset
//! (the counts are 64 short of 16 rows). The strips follow each other without gaps, so the image is one raster of
//! `(count + 64) / rows` bytes per row; the last strip is short. No colour pattern is stored: the greens are found
//! from the data and the phase of red and blue from the embedded JPEG, as for Olympus. Found by locating `LibRaw`'s
//! first samples in the file and by reading the tag arrays of five files; `LibRaw`'s mosaic is identical.

use super::{
    RawMosaic,
    bayer::{self, BLUE, Bayer, Pattern, RED},
    corrupt, dng, preview_fit, samples,
    tiff::{Ifd, Tiff, first_uint},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const ROWS_PER_STRIP: u16 = 0x0116;
const STRIP_OFFSETS: u16 = 0xFD04;
const STRIP_BYTES: u16 = 0xFD06;
/// Degrees of colour error below which the preview does not tell the phases apart (the P712 thumbnail); all five
/// sample cameras have red in the odd columns.
const INDECISIVE: f64 = 0.5;
/// Added to the value positions of the two lists and to every strip offset.
const SHIFT: usize = 64;

fn list(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> Option<Vec<usize>> {
    let entry = ifd.get(tag)?;
    let start = entry.value_offset().checked_add(SHIFT)?;
    let count = usize::try_from(entry.count).ok()?;
    let bytes = tiff.data.get(start..start.checked_add(count.checked_mul(4)?)?)?;
    Some(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| {
                let v = if tiff.little {
                    u32::from_le_bytes(*c)
                } else {
                    u32::from_be_bytes(*c)
                };
                v as usize
            })
            .collect(),
    )
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifds = tiff.all_ifds()?;
    let ifd = ifds
        .iter()
        .find(|i| i.get(STRIP_OFFSETS).is_some() && i.get(STRIP_BYTES).is_some())
        .ok_or_else(|| unsupported("Kodak KDC without strip lists"))?;
    let rows_per_strip = first_uint(tiff, ifd, ROWS_PER_STRIP)
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&v| v > 0)
        .ok_or_else(|| corrupt("KDC rows per strip"))?;
    let (Some(offsets), Some(counts)) = (list(tiff, ifd, STRIP_OFFSETS), list(tiff, ifd, STRIP_BYTES)) else {
        return Err(corrupt("KDC strip lists"));
    };
    let strips = offsets.len();
    if strips == 0 || counts.len() != strips {
        return Err(corrupt("KDC strip lists"));
    }
    // The last count can be -64 (a last strip of no rows).
    let counts: Vec<usize> = counts
        .iter()
        .map(|&c| (c as u32).wrapping_add(SHIFT as u32) as usize)
        .collect();
    let row_bytes = counts[0] / rows_per_strip;
    if row_bytes == 0 || !row_bytes.is_multiple_of(3) {
        return Err(corrupt("KDC row length"));
    }
    let width = row_bytes / 3 * 2;
    let height = (strips - 1) * rows_per_strip + counts[strips - 1] / row_bytes;
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let start = offsets[0].saturating_add(SHIFT);
    let data = tiff
        .data
        .get(start..start.saturating_add(row_bytes * height))
        .ok_or_else(|| corrupt("KDC data too short").with_kind(crate::ErrorKind::Truncated))?;
    let mut samples = Vec::with_capacity(width * height);
    samples::unpack(data, 12, false, width * height, &mut samples)?;

    let active = [0, 0, height as u32, width as u32];
    let greens_main = bayer::greens_on_main_diagonal(&samples, width, active);
    let guess = bayer::pattern_red_in_even_columns(greens_main, 0);
    let swapped: Pattern = guess.map(|c| match c {
        RED => BLUE,
        BLUE => RED,
        other => other,
    });
    let white = bayer::saturation(&samples, width, active, 4095.0);
    let (make, model, orientation) = bayer::identity(tiff, &tiff.first_ifd()?);
    let mut mosaic = Bayer {
        make,
        model,
        width,
        height,
        bits: 12,
        samples,
        pattern: guess,
        active,
        crop: None,
        black: [0.0; 4],
        white,
        wb: None,
        orientation,
    }
    .into_mosaic()?;

    let mut jpegs = dng::preview_jpegs(tiff);
    preview_fit::order_candidates(&mut jpegs);
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let error = |m: &RawMosaic| {
        jpegs
            .iter()
            .find_map(|j| preview_fit::colour_error(m, j, &identity, options.limits))
            .ok_or_else(|| unsupported("KDC Bayer phase: no embedded JPEG to tell red from blue"))
    };
    let as_guessed = error(&mosaic)?;

    if let Some(cfa) = mosaic.cfa.as_mut() {
        cfa.pattern = swapped.to_vec();
    }
    if error(&mosaic)? > as_guessed + INDECISIVE
        && let Some(cfa) = mosaic.cfa.as_mut()
    {
        cfa.pattern = guess.to_vec();
    }
    Ok(mosaic)
}
