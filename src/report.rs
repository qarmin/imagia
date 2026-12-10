use crate::{Decode, Error, Image};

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
                };
            }
            Err(e) => e,
        };
        match self.strict(false).partial(true).run() {
            Ok(image) => DecodeReport {
                verdict: Verdict::Partial,
                image: Some(image),
                strict_error: Some(strict_error),
                error: Some(error),
                partial_error: None,
            },
            Err(e) => DecodeReport {
                verdict: Verdict::Lost,
                image: None,
                strict_error: Some(strict_error),
                error: Some(error),
                partial_error: Some(e),
            },
        }
    }
}
