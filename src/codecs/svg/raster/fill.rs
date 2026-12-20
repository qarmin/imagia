//! Anti-aliased polygon filling by signed area accumulation: every edge adds the exact area it covers to the cells
//! it crosses, a running sum along the row gives the winding coverage. Memory is bounded by a band of the output
//! region, work by the number of edges times bands, and coordinates far outside the region are clamped.

use core::cell::RefCell;

use super::geom::{IRect, Point};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRule {
    Winding,
    EvenOdd,
}

/// Cells of the accumulation buffer per band (16 MiB of f32).
const BAND_CELLS: usize = 1 << 22;
/// Larger coordinates are clamped; whatever is that far away is outside every picture we can allocate.
const COORDINATE_LIMIT: f32 = 1.0e7;

struct Band {
    width: usize,
    rows: usize,
    stride: usize,
    cells: Vec<f32>,
    /// The first and the last cell written in every row (`first > last` when the row is untouched).
    first: Vec<u32>,
    last: Vec<u32>,
}

impl Band {
    fn add_vertical(&mut self, x: f32, y_start: f32, y_end: f32, dir: f32) {
        let x = x.clamp(0.0, self.width as f32);
        let x_floor = x.floor();
        let x_i = x_floor as usize;
        let frac = x - x_floor;
        let first = y_start.floor() as usize;
        let last = (y_end.ceil() as usize).min(self.rows);
        let right = (x_i + 1) as u32;
        for y in first..last {
            let dy = ((y + 1) as f32).min(y_end) - (y as f32).max(y_start);
            if dy <= 0.0 {
                continue;
            }
            let d = dy * dir;
            let row = &mut self.cells[y * self.stride..(y + 1) * self.stride];
            row[x_i] += d - d * frac;
            row[x_i + 1] += d * frac;
            self.first[y] = self.first[y].min(x_i as u32);
            self.last[y] = self.last[y].max(right);
        }
    }

    #[allow(clippy::float_cmp, reason = "horizontal and vertical edges are special cases")]
    fn add_line(&mut self, p0: Point, p1: Point) {
        if p0.y == p1.y {
            return;
        }
        let (dir, a, b) = if p0.y < p1.y { (1.0, p0, p1) } else { (-1.0, p1, p0) };
        let height = self.rows as f32;
        if b.y <= 0.0 || a.y >= height {
            return;
        }
        if a.x == b.x {
            self.add_vertical(a.x, a.y.max(0.0), b.y.min(height), dir);
            return;
        }
        let dxdy = (b.x - a.x) / (b.y - a.y);
        let (mut x, y_start) = if a.y < 0.0 { (a.x - a.y * dxdy, 0.0) } else { (a.x, a.y) };
        let y_end = b.y.min(height);
        let width = self.width as f32;
        let first = y_start.floor() as usize;
        let last = (y_end.ceil() as usize).min(self.rows);
        for y in first..last {
            let top = (y as f32).max(y_start);
            let bottom = ((y + 1) as f32).min(y_end);
            let dy = bottom - top;
            if dy <= 0.0 {
                continue;
            }
            let x_next = x + dxdy * dy;
            let d = dy * dir;
            let (lo, hi) = if x < x_next { (x, x_next) } else { (x_next, x) };
            let (lo, hi) = (lo.clamp(0.0, width), hi.clamp(0.0, width));
            x = x_next;
            let row = &mut self.cells[y * self.stride..(y + 1) * self.stride];
            let lo_floor = lo.floor();
            let lo_i = lo_floor as usize;
            let hi_ceil = hi.ceil();
            let hi_i = hi_ceil as usize;
            self.first[y] = self.first[y].min(lo_i as u32);
            self.last[y] = self.last[y].max(hi_i.max(lo_i + 1) as u32);
            if hi_i <= lo_i + 1 {
                let mid = f32::midpoint(lo, hi) - lo_floor;
                row[lo_i] += d - d * mid;
                row[lo_i + 1] += d * mid;
            } else {
                let s = 1.0 / (hi - lo);
                let lo_frac = lo - lo_floor;
                let a0 = 0.5 * s * (1.0 - lo_frac) * (1.0 - lo_frac);
                let hi_frac = hi - hi_ceil + 1.0;
                let am = 0.5 * s * hi_frac * hi_frac;
                row[lo_i] += d * a0;
                if hi_i == lo_i + 2 {
                    row[lo_i + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - lo_frac);
                    row[lo_i + 1] += d * (a1 - a0);
                    for cell in &mut row[lo_i + 2..hi_i - 1] {
                        *cell += d * s;
                    }
                    let a2 = a1 + (hi_i - lo_i - 3) as f32 * s;
                    row[hi_i - 1] += d * (1.0 - a2 - am);
                }
                row[hi_i] += d * am;
            }
        }
    }
}

fn coverage(winding: f32, rule: FillRule) -> u8 {
    let t = winding.abs();
    let c = match rule {
        FillRule::Winding => t.min(1.0),
        FillRule::EvenOdd => {
            let m = t % 2.0;
            if m > 1.0 { 2.0 - m } else { m }
        }
    };
    (c * 255.0 + 0.5) as u8
}

/// A run of this many empty pixels ends a span handed to the row callback (thin outlines leave the middle empty).
const GAP_RUN: usize = 24;

/// Calls `row(y, x, coverage)` for every row of `region` that the polygons (implicitly closed, device space) touch;
/// `coverage[i]` belongs to pixel `x + i`.
#[allow(clippy::needless_pass_by_value, reason = "cloned for each band")]
pub fn fill_polygons<'a>(
    polygons: impl Iterator<Item = &'a [Point]> + Clone,
    rule: FillRule,
    region: IRect,
    mut row: impl FnMut(i32, i32, &[u8]),
) {
    let width = region.width as usize;
    let stride = width + 2;
    let band_rows = (BAND_CELLS / stride).clamp(1, region.height as usize);
    let mut band = Band {
        width,
        rows: band_rows,
        stride,
        cells: take_cells(stride * band_rows),
        first: vec![u32::MAX; band_rows],
        last: vec![0; band_rows],
    };
    let mut coverage_row = vec![0u8; width];
    let origin = Point::new(region.x as f32, region.y as f32);
    let clamp = |p: Point| {
        Point::new(
            p.x.clamp(-COORDINATE_LIMIT, COORDINATE_LIMIT),
            p.y.clamp(-COORDINATE_LIMIT, COORDINATE_LIMIT),
        )
    };
    let mut top = 0usize;
    while top < region.height as usize {
        let rows = band_rows.min(region.height as usize - top);
        band.rows = rows;
        let shift = Point::new(origin.x, origin.y + top as f32);
        for polygon in polygons.clone() {
            let Some(&first) = polygon.first() else { continue };
            let mut previous = clamp(first) - shift;
            for p in polygon.iter().skip(1).copied().chain(core::iter::once(first)) {
                let p = clamp(p) - shift;
                band.add_line(previous, p);
                previous = p;
            }
        }
        for y in 0..rows {
            let (first, last) = (band.first[y] as usize, band.last[y] as usize);
            band.first[y] = u32::MAX;
            band.last[y] = 0;
            if first > last {
                continue;
            }
            let cells = &mut band.cells[(y * stride + first)..=(y * stride + last)];
            let visible = cells.len().min(width.saturating_sub(first));
            let place = (region.y + (top + y) as i32, region.x + first as i32);
            let mut sum = 0.0;
            let mut spans = Spans::default();
            let mut i = 0;
            while i < visible {
                let end = (i + CHUNK).min(visible);
                let chunk = &mut cells[i..end];
                if chunk.iter().fold(0u32, |acc, c| acc | (c.to_bits() & MAGNITUDE_BITS)) == 0 {
                    let value = coverage(sum, rule);
                    coverage_row[i..end].fill(value);
                    if let Some(span) = spans.run(value == 0, end - i, end) {
                        emit(&mut row, place, &coverage_row, span);
                    }
                } else {
                    for (k, cell) in chunk.iter_mut().enumerate() {
                        sum += *cell;
                        *cell = 0.0;
                        let value = coverage(sum, rule);
                        coverage_row[i + k] = value;
                        if let Some(span) = spans.run(value == 0, 1, i + k + 1) {
                            emit(&mut row, place, &coverage_row, span);
                        }
                    }
                }
                i = end;
            }
            if let Some(span) = spans.finish(visible) {
                emit(&mut row, place, &coverage_row, span);
            }
            // Cells past the visible width still collect the area of edges clamped to the right border.
            cells[visible..].fill(0.0);
        }
        top += rows;
    }
    give_cells(band.cells);
}

thread_local! {
    static KEPT_CELLS: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// The cells are all zero when a band is finished, so the kept buffer needs no clearing; fresh large
/// allocations are mapped and zeroed by the kernel on every call.
fn take_cells(len: usize) -> Vec<f32> {
    let mut cells = KEPT_CELLS.with(|kept| core::mem::take(&mut *kept.borrow_mut()));
    cells.resize(len, 0.0);
    cells
}

fn give_cells(cells: Vec<f32>) {
    if cells.capacity() <= BAND_CELLS {
        KEPT_CELLS.with(|kept| *kept.borrow_mut() = cells);
    }
}

/// Bits of an `f32` without the sign; OR-ing them over a chunk vectorises where `all(== 0.0)` exits early.
const MAGNITUDE_BITS: u32 = 0x7fff_ffff;

/// Cells tested together for being empty.
const CHUNK: usize = 16;

/// Splits a row of coverage into spans separated by long runs of empty pixels.
#[derive(Default)]
struct Spans {
    start: Option<usize>,
    zeros: usize,
}

impl Spans {
    /// Takes a run of `len` pixels ending before `end`; returns the span closed by it.
    fn run(&mut self, empty: bool, len: usize, end: usize) -> Option<(usize, usize)> {
        if !empty {
            self.zeros = 0;
            self.start.get_or_insert(end - len);
            return None;
        }
        self.zeros += len;
        if self.zeros >= GAP_RUN {
            return self.start.take().map(|start| (start, end - self.zeros));
        }
        None
    }

    fn finish(&mut self, end: usize) -> Option<(usize, usize)> {
        self.start.take().map(|start| (start, end - self.zeros))
    }
}

fn emit(row: &mut impl FnMut(i32, i32, &[u8]), place: (i32, i32), coverage: &[u8], span: (usize, usize)) {
    row(place.0, place.1 + span.0 as i32, &coverage[span.0..span.1]);
}
