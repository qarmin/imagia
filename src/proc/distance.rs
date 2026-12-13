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

/// Squared distance transform of one line (Felzenszwalb and Huttenlocher), in place.
fn line(f: &mut [f32], v: &mut Vec<usize>, z: &mut Vec<f32>, d: &mut Vec<f32>) {
    let n = f.len();
    v.clear();
    v.resize(n, 0);
    z.clear();
    z.resize(n + 1, 0.0);
    z[0] = -FAR;
    z[1] = FAR;
    let mut k = 0;
    for q in 1..n {
        let s = loop {
            let p = v[k];
            let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * q as f32 - 2.0 * p as f32);
            if s <= z[k] && k > 0 {
                k -= 1;
            } else {
                break s;
            }
        };
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = FAR;
    }
    d.clear();
    k = 0;
    for q in 0..n {
        #[expect(
            clippy::while_float,
            reason = "z is a monotonic envelope, the loop ends at the sentinel entry"
        )]
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        d.push((q as f32 - p as f32).powi(2) + f[p]);
    }
    f.copy_from_slice(d);
}

/// The distance transform of the non-zero pixels of `image`'s luminance.
pub fn distance_transform(image: &Image) -> DistanceMap {
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let mut grid: Vec<f32> = gray.data.iter().map(|&v| if v == 0 { 0.0 } else { FAR }).collect();
    let (mut v, mut z, mut d) = (Vec::new(), Vec::new(), Vec::new());
    let mut column = vec![0.0_f32; h];
    for x in 0..w {
        for y in 0..h {
            column[y] = grid[y * w + x];
        }
        line(&mut column, &mut v, &mut z, &mut d);
        for y in 0..h {
            grid[y * w + x] = column[y];
        }
    }
    for row in grid.chunks_exact_mut(w) {
        line(row, &mut v, &mut z, &mut d);
    }
    let data = grid
        .iter()
        .map(|&s| if s >= FAR / 2.0 { f32::INFINITY } else { s.sqrt() })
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
}

impl IntegralImage {
    pub fn new(image: &Image) -> Self {
        Self::of_gray(&Gray::of(image))
    }

    pub(crate) fn of_gray(gray: &Gray) -> Self {
        let (w, h) = (gray.w, gray.h);
        let mut sums = vec![0_u64; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0_u64;
            for x in 0..w {
                row += u64::from(gray.at(x, y));
                sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
            }
        }
        Self {
            width: w,
            height: h,
            sums,
        }
    }

    /// Sum of the `w` x `h` rectangle with its top left corner at (`x`, `y`), cut at the image border.
    pub fn sum(&self, x: usize, y: usize, w: usize, h: usize) -> u64 {
        let (x0, y0) = (x.min(self.width), y.min(self.height));
        let (x1, y1) = ((x + w).min(self.width), (y + h).min(self.height));
        let at = |px: usize, py: usize| self.sums[py * (self.width + 1) + px];
        at(x1, y1) + at(x0, y0) - at(x1, y0) - at(x0, y1)
    }

    pub fn mean(&self, x: usize, y: usize, w: usize, h: usize) -> f64 {
        let (x1, y1) = ((x + w).min(self.width), (y + h).min(self.height));
        let area = (x1.saturating_sub(x) * y1.saturating_sub(y)).max(1);
        self.sum(x, y, w, h) as f64 / area as f64
    }
}
