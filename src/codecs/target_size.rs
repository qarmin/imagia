//! Rate control for the lossy codecs that only have a quality knob: bisection for the best quality that fits a size.

use crate::{Error, Result, prelude::*};

const MAX_QUALITY: u8 = 100;

/// The output of `encode` at the highest quality (0 to 100) whose size is at most `max_bytes`, assuming size grows with quality.
pub(super) fn fit(max_bytes: u64, mut encode: impl FnMut(u8) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    let fits = |bytes: &[u8]| bytes.len() as u64 <= max_bytes;
    let top = encode(MAX_QUALITY)?;
    if fits(&top) {
        return Ok(top);
    }
    let lowest = encode(0)?;
    if !fits(&lowest) {
        return Err(Error::InvalidArgument(format!(
            "even the lowest quality needs {} bytes, above the {max_bytes} allowed",
            lowest.len()
        )));
    }
    let (mut low, mut high) = (0, MAX_QUALITY);
    let mut best = lowest;
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        let candidate = encode(middle)?;
        if fits(&candidate) {
            low = middle;
            best = candidate;
        } else {
            high = middle;
        }
    }
    Ok(best)
}
