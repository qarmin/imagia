//! Olympus ORF: a TIFF with its own magic numbers (`IIRO`, `IIRS`, `MMOR`). The maker note comes in three styles:
//! `OLYMP\0` (offsets from the start of the file), `OLYMPUS\0II` (directory at byte 12, offsets from the note) and
//! `OM SYSTEM\0\0\0II` (directory at byte 16). The embedded JPEGs are `PreviewImageStart`/`Length` (`0x0101`, `0x0102`)
//! of the `CameraSettings` directory (`0x2020`), or `PreviewImageData` (`0x0081`), `PreviewImageStart`/`Length`
//! (`0x0088`, `0x0089`) and `ThumbnailImage` (`0x0100`) of the note itself (`ExifTool` Olympus tables).
//!
//! Sensor data: the uncompressed layouts of older cameras are decoded (found by locating `LibRaw`'s rows in sample
//! files). Compact cameras pack 12-bit rows most significant bit first, the even rows one after the other from the
//! strip offset, the odd rows from the next multiple of 2048 bytes after the strip offset; a file whose rows follow
//! each other is told apart by its first two stored rows, which then hold different colours per column. The E-1,
//! E-10 and E-20 store left aligned 16-bit words (shifted down by the zero low bits they all share), the E-300 and
//! E-330 12-bit samples least significant bits first with a padding byte after every 15 bytes. Levels and white
//! balance come from the old-style note: `BlackLevel` (`0x1012`), `RedBalance`/`BlueBalance` (`0x1017`, `0x1018`,
//! 256 = 1) and `ColorMatrix` (`0x1011`, white balanced camera RGB to sRGB, rows summing to 256). The Bayer phase is
//! not stored: the greens are found from the picture and red is told from blue by which of the two choices gives
//! colours closer to the embedded JPEG through the file's colour matrix (coarse cells, the JPEG is lens corrected). The Olympus compressed data (newer bodies) is not decoded.

use super::{
    RawMosaic,
    bayer::{self, BLUE, Bayer, Pattern, RED},
    corrupt, preview_fit, samples,
    tiff::{Entry, Ifd, Tiff, first_uint, strip_bytes_total, uints},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const MAKER_NOTE: u16 = 37500;
const CAMERA_SETTINGS: u16 = 0x2020;
const CS_PREVIEW_START: u16 = 0x0101;
const CS_PREVIEW_LENGTH: u16 = 0x0102;
const PREVIEW_DATA: u16 = 0x0081;
const PREVIEW_START: u16 = 0x0088;
const PREVIEW_LENGTH: u16 = 0x0089;
const THUMBNAIL: u16 = 0x0100;
const COLOR_MATRIX: u16 = 0x1011;
const BLACK_LEVEL: u16 = 0x1012;
const RED_BALANCE: u16 = 0x1017;
const BLUE_BALANCE: u16 = 0x1018;
const ODD_ROWS_ALIGN: usize = 2048;
const EXIF_CFA_PATTERN: u16 = 0xA302;

/// The maker note as a TIFF view (offsets relative to its base) and its directory; Epson writes the `OLYMP\0` style
/// with `EPSON\0` in front.
pub(super) struct MakerNote<'a> {
    view: Tiff<'a>,
    ifd: Ifd,
}

impl<'a> MakerNote<'a> {
    pub(super) fn find(tiff: &Tiff<'a>) -> Option<Self> {
        let ifds = tiff.all_ifds().ok()?;
        let entry = ifds.iter().find_map(|i| i.get(MAKER_NOTE))?;
        let at = entry.value_offset();
        let note = tiff.bytes(entry);
        let (base, order_at, ifd_at) = if note.starts_with(b"OLYMPUS\0") {
            (at, Some(8), 12)
        } else if note.starts_with(b"OM SYSTEM\0") {
            (at, Some(12), 16)
        } else if note.starts_with(b"OLYMP\0") || note.starts_with(b"EPSON\0") {
            (0, None, at + 8)
        } else {
            return None;
        };
        let little = match order_at {
            Some(o) => note.get(o..o + 2)? == b"II",
            None => tiff.little,
        };
        let view = Tiff::with_order(tiff.data.get(base..)?, little);
        let ifd = view.ifd_at(ifd_at as u64).ok()?;
        Some(Self { view, ifd })
    }

    fn sub_ifd(&self, tag: u16) -> Option<Ifd> {
        let offset = *self.view.uints(self.ifd.get(tag)?).first()?;
        self.view.ifd_at(offset).ok()
    }

    fn uint(&self, ifd: &Ifd, tag: u16) -> Option<u64> {
        first_uint(&self.view, ifd, tag)
    }

    fn slice(&self, start: Option<u64>, len: Option<u64>) -> Option<&'a [u8]> {
        let start = usize::try_from(start?).ok()?;
        let len = usize::try_from(len?).ok()?;
        self.view.data.get(start..start.checked_add(len)?)
    }

    fn blob(&self, tag: u16) -> Option<&'a [u8]> {
        self.ifd.get(tag).map(|e: &Entry| self.view.bytes(e))
    }

    pub(super) fn uints(&self, tag: u16) -> Vec<u64> {
        self.ifd.get(tag).map(|e| self.view.uints(e)).unwrap_or_default()
    }

    fn signed(&self, tag: u16) -> Vec<i16> {
        self.ifd
            .get(tag)
            .map(|e| self.view.uints(e).iter().map(|&v| v as u16 as i16).collect())
            .unwrap_or_default()
    }
}

/// The embedded JPEGs of the maker note and of the TIFF directories, largest first.
pub(super) fn previews<'a>(tiff: &Tiff<'a>) -> Vec<&'a [u8]> {
    let mut found = super::dng::preview_jpegs(tiff);
    if let Some(note) = MakerNote::find(tiff) {
        let settings = note.sub_ifd(CAMERA_SETTINGS);
        let from_settings = settings
            .as_ref()
            .and_then(|s| note.slice(note.uint(s, CS_PREVIEW_START), note.uint(s, CS_PREVIEW_LENGTH)));
        let from_note = note.slice(
            note.uint(&note.ifd, PREVIEW_START),
            note.uint(&note.ifd, PREVIEW_LENGTH),
        );
        found.extend(
            [from_settings, from_note, note.blob(PREVIEW_DATA), note.blob(THUMBNAIL)]
                .into_iter()
                .flatten()
                .filter(|b| b.starts_with(&[0xFF, 0xD8])),
        );
    }
    let area = |b: &&[u8]| samples::frame_header(b).map_or(0, |(_, w, h, _)| w * h);
    found.sort_by_key(|b| core::cmp::Reverse(area(b)));
    found.dedup_by_key(|b| b.as_ptr());
    found
}

/// True when the two rows hold the same colours in the same columns (two rows apart in the Bayer pattern) rather than
/// shifted by one column (neighbouring rows).
pub(super) fn same_colour_rows(rows: [&[u8]; 2], width: usize) -> bool {
    let mut unpacked = [Vec::new(), Vec::new()];
    for (row, out) in rows.iter().zip(&mut unpacked) {
        if samples::unpack(row, 12, false, width, out).is_err() {
            return false;
        }
    }
    let [a, b] = &unpacked;
    let distance = |shift: usize| -> u64 { a.iter().zip(&b[shift..]).map(|(x, y)| u64::from(x.abs_diff(*y))).sum() };
    distance(0) < distance(1)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    /// 16-bit words in file byte order, the samples left aligned (E-1, E-10, E-20).
    Words,
    /// 12-bit samples least significant bits first, 15 bytes for 10 samples and one padding byte (E-300, E-330).
    Padded12,
    /// 12-bit samples most significant bits first, rows either in order or even rows first (compact cameras).
    Packed12,
}

/// The stored rows as samples; the row count can exceed `height` by one for interlaced files that hold it.
fn read_rows(
    tiff: &Tiff<'_>,
    start: usize,
    width: usize,
    height: usize,
    layout: Layout,
    partial: bool,
) -> Result<(usize, Vec<u16>)> {
    let data = tiff.data;
    let stride = match layout {
        Layout::Words => width * 2,
        Layout::Padded12 => width / 10 * 16,
        Layout::Packed12 => width * 3 / 2,
    };
    let row_at = |at: usize| data.get(at..at.checked_add(stride)?);
    let even_rows = height.div_ceil(2);
    let odd_start = start + (even_rows * stride).next_multiple_of(ODD_ROWS_ALIGN);
    let interlaced = layout == Layout::Packed12
        && row_at(odd_start).is_some()
        && matches!((row_at(start), row_at(start + stride)), (Some(a), Some(b)) if same_colour_rows([a, b], width));
    let rows = if interlaced && odd_start + even_rows * stride <= data.len() {
        even_rows * 2
    } else {
        height
    };
    let locate = |y: usize| match (interlaced, y % 2) {
        (false, _) => start + y * stride,
        (true, 0) => start + y / 2 * stride,
        (true, _) => odd_start + y / 2 * stride,
    };
    let mut out = Vec::with_capacity(width * rows);
    for y in 0..rows {
        let Some(row) = row_at(locate(y)) else {
            if partial {
                out.resize(width * rows, 0);
                break;
            }
            return Err(corrupt("ORF data too short").with_kind(crate::ErrorKind::Truncated));
        };
        match layout {
            Layout::Words => out.extend(row.as_chunks::<2>().0.iter().map(|&c| {
                if tiff.little {
                    u16::from_le_bytes(c)
                } else {
                    u16::from_be_bytes(c)
                }
            })),
            Layout::Padded12 => {
                for group in row.as_chunks::<16>().0 {
                    for t in group[..15].as_chunks::<3>().0 {
                        out.push(u16::from(t[0]) | (u16::from(t[1] & 0x0F) << 8));
                        out.push(u16::from(t[1] >> 4) | (u16::from(t[2]) << 4));
                    }
                }
            }
            Layout::Packed12 => samples::unpack(row, 12, false, width, &mut out)?,
        }
    }
    Ok((rows, out))
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifd0 = tiff.first_ifd()?;
    let size = |tag| {
        first_uint(tiff, &ifd0, tag)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 1 && v <= 65535)
    };
    let (Some(width), Some(height)) = (size(256), size(257)) else {
        return Err(corrupt("ORF image size"));
    };
    let offsets = uints(tiff, &ifd0, 273);
    let pixels = width * height;
    let total = usize::try_from(strip_bytes_total(tiff, &ifd0)).unwrap_or(usize::MAX);
    let start = offsets
        .first()
        .and_then(|&o| usize::try_from(o).ok())
        .ok_or_else(|| corrupt("ORF strip offset"))?;
    let layout = if total >= pixels * 2 {
        Layout::Words
    } else if width.is_multiple_of(10) && total >= pixels / 10 * 16 {
        Layout::Padded12
    } else if width.is_multiple_of(2) && total >= pixels * 3 / 2 {
        Layout::Packed12
    } else {
        return Err(unsupported("Olympus compressed ORF"));
    };
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let (rows, mut samples_out) = read_rows(tiff, start, width, height, layout, options.partial)?;
    let bits = match layout {
        Layout::Words => {
            // The words are left aligned; a few stray low bits (E-10, E-400) do not count against the shift.
            let mut zeros = [0_usize; 17];
            for &v in &samples_out {
                zeros[v.trailing_zeros() as usize] += 1;
            }
            let allowed = samples_out.len() / 1000;
            let shift = (0..=8_u32)
                .rev()
                .find(|&k| zeros[..k as usize].iter().sum::<usize>() <= allowed)
                .unwrap_or(0);
            for v in &mut samples_out {
                *v >>= shift;
            }
            16 - shift as u8
        }
        Layout::Padded12 | Layout::Packed12 => 12,
    };

    let note = MakerNote::find(tiff);
    let black = note
        .as_ref()
        .and_then(|n| n.ifd.get(BLACK_LEVEL).map(|e| n.view.uints(e)))
        .and_then(|v| <[u64; 4]>::try_from(v.as_slice()).ok())
        .map_or([0.0; 4], |v| v.map(|b| b as f64));
    let balance = |tag| {
        note.as_ref()
            .and_then(|n| n.uint(&n.ifd, tag))
            .filter(|&v| v > 0)
            .map(|v| v as f64)
    };
    let wb = balance(RED_BALANCE)
        .zip(balance(BLUE_BALANCE))
        .map(|(r, b)| [r, 256.0, b]);
    let matrix = note.as_ref().map(|n| n.signed(COLOR_MATRIX)).and_then(|m| {
        (m.len() == 9).then(|| core::array::from_fn(|i| core::array::from_fn(|j| f64::from(m[i * 3 + j]) / 256.0)))
    });
    let (make, model, orientation) = bayer::identity(tiff, &ifd0);
    let right = width.saturating_sub(unused_columns(&model));
    let active = [0, 0, rows as u32, right as u32];
    let stored_pattern = exif_cfa_pattern(tiff);
    let pattern = stored_pattern.unwrap_or_else(|| {
        let greens_main = bayer::greens_on_main_diagonal(&samples_out, width, active);
        bayer::pattern_red_in_even_columns(greens_main, 0)
    });
    let white = bayer::saturation(&samples_out, width, active, f64::from((1_u32 << bits) - 1));
    let mut mosaic = Bayer {
        make,
        model,
        width,
        height: rows,
        bits,
        samples: samples_out,
        pattern,
        active,
        crop: None,
        black: bayer::black_by_colour(pattern, black),
        white,
        wb,
        orientation,
    }
    .into_mosaic()?;
    if stored_pattern.is_none() {
        choose_red_or_blue(tiff, &mut mosaic, pattern, matrix, options.limits)?;
    }
    mosaic.preview_matrix = matrix;
    Ok(mosaic)
}

/// Columns at the right edge of the stored rows that are not picture (`LibRaw`'s output is narrower by these on the
/// samples; the columns are dark).
fn unused_columns(model: &str) -> usize {
    match model {
        "E-300" | "E-500" => 20,
        "E-330" => 30,
        _ => 0,
    }
}

/// The Exif `CFAPattern` (`0xA302`: two 16-bit dimensions in either byte order, then the colour codes).
fn exif_cfa_pattern(tiff: &Tiff<'_>) -> Option<Pattern> {
    let ifds = tiff.all_ifds().ok()?;
    let bytes = tiff.bytes(ifds.iter().find_map(|i| i.get(EXIF_CFA_PATTERN))?);
    let (dims, codes) = bytes.split_first_chunk::<4>()?;
    if !matches!(dims, [0, 2, 0, 2] | [2, 0, 2, 0]) {
        return None;
    }
    let pattern: Pattern = codes.try_into().ok()?;
    let rgb = pattern.iter().filter(|&&c| c == bayer::GREEN).count() == 2
        && pattern.contains(&RED)
        && pattern.contains(&BLUE);
    rgb.then_some(pattern)
}

/// Files without an Exif `CFAPattern`: red is told from blue by which choice gives colours closer to the embedded JPEG
/// through the file's colour matrix.
fn choose_red_or_blue(
    tiff: &Tiff<'_>,
    mosaic: &mut RawMosaic,
    pattern: Pattern,
    matrix: Option<[[f64; 3]; 3]>,
    limits: crate::Limits,
) -> Result<()> {
    let swapped: Pattern = pattern.map(|c| match c {
        RED => BLUE,
        BLUE => RED,
        other => other,
    });
    let jpegs = previews(tiff);
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let judge = matrix.unwrap_or(identity);
    let error = |m: &RawMosaic| {
        jpegs
            .iter()
            .find_map(|j| preview_fit::colour_error(m, j, &judge, limits))
            .ok_or_else(|| unsupported("ORF Bayer phase: no embedded JPEG to tell red from blue"))
    };
    let as_found = error(mosaic)?;
    if let Some(cfa) = mosaic.cfa.as_mut() {
        cfa.pattern = swapped.to_vec();
    }
    if error(mosaic)? > as_found
        && let Some(cfa) = mosaic.cfa.as_mut()
    {
        cfa.pattern = pattern.to_vec();
    }
    Ok(())
}
