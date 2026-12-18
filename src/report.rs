use std::cell::Cell;

use crate::{Decode, Error, Image};

thread_local! {
    static EXTENT: Cell<Option<Option<Extent>>> = const { Cell::new(None) };
}

/// Called by codecs in partial mode; a no-op unless [`Decode::run_report`] is collecting on this thread.
#[cfg_attr(
    not(any(
        feature = "png",
        feature = "qoi",
        feature = "pnm",
        feature = "dds",
        feature = "psd",
        feature = "tga",
        feature = "dpx",
        feature = "hdr",
        feature = "jpeg",
        feature = "tiff",
        feature = "webp",
        feature = "jpeg2000"
    )),
    allow(dead_code, reason = "no reporting codec enabled")
)]
pub(crate) fn record_rows(valid_rows: usize, total_rows: usize) {
    EXTENT.with(|cell| {
        if cell.get().is_some() {
            cell.set(Some(Some(Extent { valid_rows, total_rows })));
        }
    });
}

/// How many rows of a partially decoded picture were read from the file; the others are filled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    /// Leading rows decoded from real data (rows after a cut, a deflate error or a bad filter type are not counted).
    pub valid_rows: usize,
    pub total_rows: usize,
}

impl Extent {
    /// Share of rows read from the file, 0.0 to 1.0 (1.0 for an empty picture).
    pub fn fraction(&self) -> f64 {
        if self.total_rows == 0 {
            1.0
        } else {
            self.valid_rows as f64 / self.total_rows as f64
        }
    }
}

/// What replaces the rows of a partial picture that were not read from the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillMode {
    /// Every sample zero, alpha too.
    Zeros,
    /// Mid-gray, alpha fully opaque.
    Gray,
    /// The last valid row repeated (mid-gray when no row is valid).
    PreviousRow,
    /// Colour zero and alpha zero (plain zeros for pictures without alpha).
    Transparent,
}

fn fill_rows<T: Copy>(samples: &mut [T], row_len: usize, valid_rows: usize, mode: FillMode, pixel: &[T]) {
    let start = valid_rows * row_len;
    if mode == FillMode::PreviousRow && valid_rows > 0 {
        let (head, tail) = samples.split_at_mut(start);
        let last = &head[start - row_len..];
        for row in tail.chunks_exact_mut(row_len) {
            row.copy_from_slice(last);
        }
    } else {
        for (i, sample) in samples[start..].iter_mut().enumerate() {
            *sample = pixel[i % pixel.len()];
        }
    }
}

/// How much of a file could be read, from the best to the worst case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Decodes with [`Decode::strict`]: nothing is damaged as far as the checks reach.
    Intact,
    /// Decodes completely by default, but strict checks fail (a bad checksum, trailing data, a missing end marker).
    Tolerated,
    /// Only [`Decode::partial`] gets a picture, parts of it are missing or concealed.
    Partial,
    /// Not even a partial picture.
    Lost,
}

/// The outcome of [`Decode::run_report`].
#[derive(Debug)]
pub struct DecodeReport {
    pub verdict: Verdict,
    /// The best picture the file gave: the exact one for `Intact` and `Tolerated`, the recovered one for `Partial`.
    pub image: Option<Image>,
    /// The error of the strict decode, `None` for `Intact`.
    pub strict_error: Option<Error>,
    /// The error of the default decode, `None` for `Intact` and `Tolerated`.
    pub error: Option<Error>,
    /// The error of the partial decode, `Some` only for `Lost`.
    pub partial_error: Option<Error>,
    /// For `Partial`: the decoded extent, when the codec reports it (PNG without interlacing so far).
    pub extent: Option<Extent>,
}

impl DecodeReport {
    /// Share of the picture read from the file: 1.0 for `Intact` and `Tolerated`, the extent's fraction for `Partial` (`None` when the codec reports no extent), 0.0 for `Lost`.
    pub fn recovered_fraction(&self) -> Option<f64> {
        match self.verdict {
            Verdict::Intact | Verdict::Tolerated => Some(1.0),
            Verdict::Partial => self.extent.map(|e| e.fraction()),
            Verdict::Lost => Some(0.0),
        }
    }

    /// Whether the file is worth repairing: not lost and at least `min_fraction` of it recovered (a `Partial` file without a reported extent counts as unknown and passes only when `min_fraction` is 0).
    pub fn is_repairable(&self, min_fraction: f64) -> bool {
        self.verdict != Verdict::Lost && self.recovered_fraction().unwrap_or(0.0) >= min_fraction
    }
}

impl DecodeReport {
    /// Replaces the rows after [`Extent::valid_rows`] of a `Partial` picture by `mode`; does nothing without an image or extent. The row count is rescaled when the picture was decoded at a smaller scale.
    pub fn fill_unrecovered(&mut self, mode: FillMode) {
        let (Some(image), Some(extent)) = (self.image.as_mut(), self.extent) else {
            return;
        };
        if self.verdict != Verdict::Partial || extent.total_rows == 0 {
            return;
        }
        let height = image.height() as usize;
        let valid = (extent.valid_rows * height / extent.total_rows).min(height);
        let channels = image.channels();
        let row_len = image.width() as usize * channels;
        let max = image.max_value();
        let alpha = image.color().has_alpha();
        let value = |c: usize| match mode {
            FillMode::Zeros | FillMode::Transparent => 0,
            FillMode::Gray | FillMode::PreviousRow if alpha && c == channels - 1 => max,
            FillMode::Gray | FillMode::PreviousRow => max.div_ceil(2),
        };
        let pixel: Vec<u16> = (0..channels).map(value).collect();
        if let Some(v) = image.as_u8_mut() {
            let pixel: Vec<u8> = pixel.iter().map(|&s| s as u8).collect();
            fill_rows(v, row_len, valid, mode, &pixel);
        } else if let Some(v) = image.as_u16_mut() {
            fill_rows(v, row_len, valid, mode, &pixel);
        }
    }
}

impl Decode<'_> {
    /// Sorts a file into intact, tolerated, partial and lost by decoding it up to three times (strict, default, partial); the scale, limits, threads and format of `self` apply to all of them, its `strict` and `partial` flags are overridden.
    pub fn run_report(self) -> DecodeReport {
        let strict_error = match self.clone().strict(true).partial(false).run() {
            Ok(image) => {
                return DecodeReport {
                    verdict: Verdict::Intact,
                    image: Some(image),
                    strict_error: None,
                    error: None,
                    partial_error: None,
                    extent: None,
                };
            }
            Err(e) => e,
        };
        let error = match self.clone().strict(false).partial(false).run() {
            Ok(image) => {
                return DecodeReport {
                    verdict: Verdict::Tolerated,
                    image: Some(image),
                    strict_error: Some(strict_error),
                    error: None,
                    partial_error: None,
                    extent: None,
                };
            }
            Err(e) => e,
        };
        EXTENT.with(|cell| cell.set(Some(None)));
        let result = self.strict(false).partial(true).run();
        let extent = EXTENT.with(|cell| cell.replace(None)).flatten();
        match result {
            Ok(image) => DecodeReport {
                verdict: Verdict::Partial,
                image: Some(image),
                strict_error: Some(strict_error),
                error: Some(error),
                partial_error: None,
                extent,
            },
            Err(e) => DecodeReport {
                verdict: Verdict::Lost,
                image: None,
                strict_error: Some(strict_error),
                error: Some(error),
                partial_error: Some(e),
                extent: None,
            },
        }
    }
}
