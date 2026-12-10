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
        feature = "farbfeld",
        feature = "pnm",
        feature = "tga",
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
