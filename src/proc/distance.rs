use super::Gray;
use crate::Image;

/// Euclidean distance of every foreground pixel to the nearest background pixel (0 for background).
#[derive(Clone, Debug, PartialEq)]
pub struct DistanceMap {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

impl DistanceMap {
    pub fn get(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }
}

const FAR: f32 = 1e20;
const BEYOND: f64 = 1e30;

/// Squared distance transform of one line (Felzenszwalb and Huttenlocher), in place. The envelope is computed in `f64`:
/// the squares of positions above 4096 are not exact in `f32`.
fn line(f: &mut [f32], v: &mut Vec<usize>, z: &mut Vec<f64>, d: &mut Vec<f32>) {
    let n = f.len();
    v.clear();
    v.resize(n, 0);
    z.clear();
    z.resize(n + 1, 0.0);
    z[0] = -BEYOND;
    z[1] = BEYOND;
    let mut k = 0;
    for q in 1..n {
        let s = loop {
            let p = v[k];
            let s = (f64::from(f[q]) - f64::from(f[p]) + (q * q - p * p) as f64) / (2 * (q - p)) as f64;
            if s <= z[k] && k > 0 {
                k -= 1;
            } else {
                break s;
            }
        };
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = BEYOND;
    }
    d.clear();
    k = 0;
    for q in 0..n {
        #[expect(
            clippy::while_float,
            reason = "z is a monotonic envelope, the loop ends at the sentinel entry"
        )]
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        d.push((q as f32 - p as f32).powi(2) + f[p]);
    }
    f.copy_from_slice(d);
}

/// The distance transform of the non-zero pixels of `image`'s luminance.
pub fn distance_transform(image: &Image) -> DistanceMap {
    distance_transform_parallel(image, 1)
}

/// [`distance_transform`] with the columns and rows spread over `threads` threads (same result).
pub fn distance_transform_parallel(image: &Image, threads: usize) -> DistanceMap {
    let mut map = squared_distance_transform_parallel(image, threads);
    for v in &mut map.data {
        *v = v.sqrt();
    }
    map
}

/// Like [`distance_transform`], but the squared Euclidean distance (exact integers in `f32`, infinite without background).
pub fn squared_distance_transform(image: &Image) -> DistanceMap {
    squared_distance_transform_parallel(image, 1)
}

/// [`squared_distance_transform`] with the columns and rows spread over `threads` threads (same result).
pub fn squared_distance_transform_parallel(image: &Image, threads: usize) -> DistanceMap {
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let grid: Vec<f32> = gray.data.iter().map(|&v| if v == 0 { 0.0 } else { FAR }).collect();
    let columns: Vec<usize> = (0..w).collect();
    let done_columns: Vec<Vec<f32>> = crate::threading::map_parallel(&columns, threads, |&x| {
        let mut column: Vec<f32> = (0..h).map(|y| grid[y * w + x]).collect();
        line(&mut column, &mut Vec::new(), &mut Vec::new(), &mut Vec::new());
        column
    });
    let rows: Vec<usize> = (0..h).collect();
    let done_rows: Vec<Vec<f32>> = crate::threading::map_parallel(&rows, threads, |&y| {
        let mut row: Vec<f32> = done_columns.iter().map(|column| column[y]).collect();
        line(&mut row, &mut Vec::new(), &mut Vec::new(), &mut Vec::new());
        row
    });
    let data = done_rows
        .into_iter()
        .flatten()
        .map(|s| if s >= FAR / 2.0 { f32::INFINITY } else { s })
        .collect();
    DistanceMap {
        width: w,
        height: h,
        data,
    }
}

/// Summed-area table of the luminance: the sum over any rectangle in constant time.
#[derive(Clone, Debug)]
pub struct IntegralImage {
    width: usize,
    height: usize,
    sums: Vec<u64>,
    squares: Vec<u64>,
}

impl IntegralImage {
    pub fn new(image: &Image) -> Self {
        Self::of_gray(&Gray::of(image))
    }

    pub(crate) fn of_gray(gray: &Gray) -> Self {
        let (w, h) = (gray.w, gray.h);
        let mut sums = vec![0_u64; (w + 1) * (h + 1)];
        let mut squares = vec![0_u64; (w + 1) * (h + 1)];
        for y in 0..h {
            let (mut row, mut row_squares) = (0_u64, 0_u64);
            for x in 0..w {
                let v = u64::from(gray.at(x, y));
                row += v;
                row_squares += v * v;
                let i = (y + 1) * (w + 1) + x + 1;
                sums[i] = sums[y * (w + 1) + x + 1] + row;
                squares[i] = squares[y * (w + 1) + x + 1] + row_squares;
            }
        }
        Self {
            width: w,
            height: h,
            sums,
            squares,
        }
    }

    /// Sum of the `w` x `h` rectangle with its top left corner at (`x`, `y`), cut at the image border.
    pub fn sum(&self, x: usize, y: usize, w: usize, h: usize) -> u64 {
        let (x0, y0) = (x.min(self.width), y.min(self.height));
        let (x1, y1) = (
            x.saturating_add(w).min(self.width),
            y.saturating_add(h).min(self.height),
        );
        let at = |px: usize, py: usize| self.sums[py * (self.width + 1) + px];
        at(x1, y1) + at(x0, y0) - at(x1, y0) - at(x0, y1)
    }

    /// Sum of the squared samples of the rectangle (see [`Self::sum`]).
    pub fn sum_squares(&self, x: usize, y: usize, w: usize, h: usize) -> u64 {
        let (x0, y0) = (x.min(self.width), y.min(self.height));
        let (x1, y1) = (
            x.saturating_add(w).min(self.width),
            y.saturating_add(h).min(self.height),
        );
        let at = |px: usize, py: usize| self.squares[py * (self.width + 1) + px];
        at(x1, y1) + at(x0, y0) - at(x1, y0) - at(x0, y1)
    }

    /// Population variance of the samples of the rectangle (see [`Self::sum`]).
    pub fn variance(&self, x: usize, y: usize, w: usize, h: usize) -> f64 {
        let (x1, y1) = (
            x.saturating_add(w).min(self.width),
            y.saturating_add(h).min(self.height),
        );
        let area = (x1.saturating_sub(x) * y1.saturating_sub(y)).max(1) as f64;
        let mean = self.sum(x, y, w, h) as f64 / area;
        (self.sum_squares(x, y, w, h) as f64 / area - mean * mean).max(0.0)
    }

    pub fn mean(&self, x: usize, y: usize, w: usize, h: usize) -> f64 {
        let (x1, y1) = (
            x.saturating_add(w).min(self.width),
            y.saturating_add(h).min(self.height),
        );
        let area = (x1.saturating_sub(x) * y1.saturating_sub(y)).max(1);
        self.sum(x, y, w, h) as f64 / area as f64
    }
}
