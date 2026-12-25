//! Formats without restart points (QOI, GIF) decode on after a damaged stretch, but with too many or too few pixels: everything behind it is shifted.

use crate::prelude::*;

/// Sum of the differences between two rows of samples.
#[cfg(feature = "qoi")]
pub(super) fn sample_difference(a: &[u8], b: &[u8]) -> u64 {
    a.iter().zip(b).map(|(&a, &b)| u64::from(a.abs_diff(b))).sum()
}

/// `height` rows from a stream that holds another number of pixels than the picture: the rows before the damage are counted from the start, those after it from the end.
///
/// The change is made where neighbouring rows fit best. `None` when the stream has too few rows to cover the picture that way.
pub(super) fn realigned(
    values: &[u8],
    row_len: usize,
    height: usize,
    difference: impl Fn(&[u8], &[u8]) -> u64,
) -> Option<Vec<u8>> {
    let available = (values.len() / row_len).min(height);
    if available == 0 || available * 2 < height {
        return None;
    }
    let front = |y: usize| &values[y * row_len..][..row_len];
    let back = |y: usize| &values[values.len() - (height - y) * row_len..][..row_len];
    let (first, last) = (height - available, available);
    // the cost of a change before row `first`, then moved down row by row
    let mut cost: i128 = (1..first).map(|y| i128::from(difference(front(y - 1), front(y)))).sum();
    cost += (first + 1..height)
        .map(|y| i128::from(difference(back(y - 1), back(y))))
        .sum::<i128>();
    let (mut best, mut change) = (i128::MAX, first);
    for y in first..=last {
        let seam = if y == 0 || y == height {
            0
        } else {
            i128::from(difference(front(y - 1), back(y)))
        };
        if cost + seam < best {
            (best, change) = (cost + seam, y);
        }
        if y < last {
            if y > 0 {
                cost += i128::from(difference(front(y - 1), front(y)));
            }
            if y + 1 < height {
                cost -= i128::from(difference(back(y), back(y + 1)));
            }
        }
    }
    let mut out = Vec::with_capacity(row_len * height);
    out.extend_from_slice(&values[..change * row_len]);
    out.extend_from_slice(&values[values.len() - (height - change) * row_len..]);
    Some(out)
}
