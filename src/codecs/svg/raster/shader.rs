//! What a fill is painted with: a colour, a gradient or a repeated picture.

use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

use super::{
    geom::{Point, Transform},
    pixmap::Pixmap,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Color {
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        let f = |v: u8| f32::from(v) / 255.0;
        Self {
            r: f(r),
            g: f(g),
            b: f(b),
            a: f(a),
        }
    }

    pub fn from_rgba([r, g, b, a]: [f32; 4]) -> Self {
        Self {
            r: r.clamp(0.0, 1.0),
            g: g.clamp(0.0, 1.0),
            b: b.clamp(0.0, 1.0),
            a: a.clamp(0.0, 1.0),
        }
    }

    pub fn rgba(&self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub fn alpha(&self) -> f32 {
        self.a
    }

    pub fn set_alpha(&mut self, a: f32) {
        self.a = a.clamp(0.0, 1.0);
    }

    pub(super) fn premultiplied(&self) -> [f32; 4] {
        [self.r * self.a, self.g * self.a, self.b * self.a, self.a]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadMode {
    Pad,
    Reflect,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Nearest,
    Bilinear,
    Bicubic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampling {
    pub filter: Filter,
    /// Edge pixels extend outwards instead of the tile repeating.
    pub pad: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct GradientStop {
    offset: f32,
    color: Color,
}

impl GradientStop {
    pub fn new(offset: f32, color: Color) -> Self {
        Self { offset, color }
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    Linear {
        start: Point,
        /// The gradient vector divided by its squared length: t is the dot product with it.
        along: Point,
    },
    /// Two-point conical: the circle (`focal`, `focal_radius`) at t = 0 and (`center`, `radius`) at t = 1.
    Radial {
        focal: Point,
        focal_radius: f32,
        center_delta: Point,
        radius_delta: f32,
    },
    /// Angle around `center`, clockwise on the page (y down) from the positive x axis; t is 0 at `start` and 1 at
    /// `start + 1 / inv_span`, both in turns.
    Sweep { center: Point, start: f32, inv_span: f32 },
}

#[derive(Clone, Debug)]
pub enum Shader {
    Solid(Color),
    Gradient {
        kind: Kind,
        stops: Rc<Ramp>,
        spread: SpreadMode,
        /// Device to gradient space.
        inverse: Transform,
    },
    /// A tile repeated in both directions (or an image with its edge pixels extended); `inverse` maps device
    /// pixels to tile pixels.
    Tile {
        tile: Rc<Pixmap>,
        opacity: f32,
        inverse: Transform,
        sampling: Sampling,
    },
}

/// Scales within this distance of 1 count as no scaling, which selects nearest-neighbour sampling.
const FULL_TURN_DEGREES: f32 = 360.0;
const UNIT_SCALE_TOLERANCE: f32 = 1.0e-4;

fn finite(points: &[Point]) -> bool {
    points.iter().all(|p| p.is_finite())
}

impl Shader {
    /// `None` when the gradient is degenerate or the transform cannot be inverted.
    pub fn linear(
        start: Point,
        end: Point,
        stops: Vec<GradientStop>,
        spread: SpreadMode,
        ts: Transform,
    ) -> Option<Self> {
        let delta = end - start;
        if stops.is_empty() || !finite(&[start, end]) || delta.length() <= f32::EPSILON {
            return None;
        }
        Some(Self::Gradient {
            kind: Kind::Linear {
                start,
                along: Point::new(delta.x / delta.length_squared(), delta.y / delta.length_squared()),
            },
            stops: Rc::new(Ramp::new(stops)),
            spread,
            inverse: ts.invert()?,
        })
    }

    pub fn radial(
        focal: Point,
        focal_radius: f32,
        center: Point,
        radius: f32,
        stops: Vec<GradientStop>,
        spread: SpreadMode,
        ts: Transform,
    ) -> Option<Self> {
        if stops.is_empty() || !finite(&[focal, center]) || focal_radius < 0.0 || radius < 0.0 {
            return None;
        }
        Some(Self::Gradient {
            kind: Kind::Radial {
                focal,
                focal_radius,
                center_delta: center - focal,
                radius_delta: radius - focal_radius,
            },
            stops: Rc::new(Ramp::new(stops)),
            spread,
            inverse: ts.invert()?,
        })
    }

    /// A sweep from `start_degrees` to `end_degrees`, clockwise on the page.
    pub fn sweep(
        center: Point,
        start_degrees: f32,
        end_degrees: f32,
        stops: Vec<GradientStop>,
        spread: SpreadMode,
        ts: Transform,
    ) -> Option<Self> {
        let span = (end_degrees - start_degrees) / FULL_TURN_DEGREES;
        if stops.is_empty() || !finite(&[center]) || !(span.is_finite() && span.abs() > f32::EPSILON) {
            return None;
        }
        Some(Self::Gradient {
            kind: Kind::Sweep {
                center,
                start: start_degrees / FULL_TURN_DEGREES,
                inv_span: span.recip(),
            },
            stops: Rc::new(Ramp::new(stops)),
            spread,
            inverse: ts.invert()?,
        })
    }

    /// `None` when the transform (tile pixels to user space) cannot be inverted.
    pub fn tile(tile: Rc<Pixmap>, opacity: f32, ts: Transform) -> Option<Self> {
        Some(Self::Tile {
            tile,
            opacity,
            inverse: ts.invert()?,
            sampling: Sampling {
                filter: Filter::Bicubic,
                pad: false,
            },
        })
    }

    /// An image drawn at `ts` (image pixels to user space) with the given filter.
    pub fn image(image: Rc<Pixmap>, opacity: f32, filter: Filter, ts: Transform) -> Option<Self> {
        Some(Self::Tile {
            tile: image,
            opacity,
            inverse: ts.invert()?,
            sampling: Sampling { filter, pad: true },
        })
    }

    /// The shader as seen through the transform the path is drawn with (the gradient moves with the shape).
    pub(super) fn under(&self, ts: Transform) -> Self {
        match (self, ts.invert()) {
            (
                Self::Gradient {
                    kind,
                    stops,
                    spread,
                    inverse,
                },
                Some(back),
            ) => Self::Gradient {
                kind: kind.clone(),
                stops: Rc::clone(stops),
                spread: *spread,
                inverse: inverse.pre_concat(back),
            },
            (
                Self::Tile {
                    tile,
                    opacity,
                    inverse,
                    sampling,
                },
                Some(back),
            ) => Self::Tile {
                tile: Rc::clone(tile),
                opacity: *opacity,
                inverse: inverse.pre_concat(back),
                sampling: *sampling,
            },
            _ => self.clone(),
        }
    }

    /// Premultiplied colours at the centres of the device pixels (`x`.., `y`); transparent where a gradient is
    /// undefined. A solid shader fills the colour.
    pub(super) fn colors_at(&self, x: i32, y: i32, out: &mut [[f32; 4]]) {
        match self {
            Self::Solid(c) => out.fill(c.premultiplied()),
            Self::Tile {
                tile,
                opacity,
                inverse,
                sampling,
            } => sample_tile(tile, *opacity, inverse, *sampling, x, y, out),
            Self::Gradient {
                kind,
                stops,
                spread,
                inverse,
            } => {
                stops.note_use(out.len());
                for (n, chunk) in out.chunks_mut(PARAM_CHUNK).enumerate() {
                    let mut ts = [0.0f32; PARAM_CHUNK];
                    let ts = &mut ts[..chunk.len()];
                    gradient_ts(kind, inverse, x + (n * PARAM_CHUNK) as i32, y, ts);
                    for (c, t) in chunk.iter_mut().zip(ts.iter()) {
                        *c = if t.is_nan() {
                            [0.0; 4]
                        } else {
                            stops.at(spread_t(*t, *spread))
                        };
                    }
                }
            }
        }
    }

    /// Same as `colors_at` as premultiplied bytes, once the gradient has switched to its colour table; false
    /// when it has not.
    pub(super) fn bytes_at(&self, x: i32, y: i32, out: &mut [[u8; 4]]) -> bool {
        let Self::Gradient {
            kind,
            stops,
            spread,
            inverse,
        } = self
        else {
            return false;
        };
        stops.note_use(out.len());
        let Some(table) = stops.table8.get() else {
            return false;
        };
        let Ok(table) = <&[[u8; 4]; TABLE_SIZE]>::try_from(&**table) else {
            return false;
        };
        crate::avx2::with_avx2(
            #[inline(always)]
            || {
                for (n, chunk) in out.chunks_mut(PARAM_CHUNK).enumerate() {
                    let mut ts = [0.0f32; PARAM_CHUNK];
                    let ts = &mut ts[..chunk.len()];
                    gradient_ts(kind, inverse, x + (n * PARAM_CHUNK) as i32, y, ts);
                    spread_all(ts, *spread);
                    for (c, t) in chunk.iter_mut().zip(ts.iter()) {
                        let entry = table[table_index_i32(*t) as usize & (TABLE_SIZE - 1)];
                        *c = if t.is_nan() { [0; 4] } else { entry };
                    }
                }
            },
        );
        true
    }
}

const PARAM_CHUNK: usize = 128;

/// The parameter of the angle `turns` (in 0..1); a turn earlier or later is used when it lands inside the sweep.
fn sweep_t(turns: f32, start: f32, inv_span: f32) -> f32 {
    let t = (turns - start) * inv_span;
    if (0.0..=1.0).contains(&t) {
        return t;
    }
    [-1.0, 1.0]
        .into_iter()
        .map(|shift| (turns + shift - start) * inv_span)
        .find(|t| (0.0..=1.0).contains(t))
        .unwrap_or(t)
}

/// Writes the gradient parameter of consecutive device pixel centres into `out`, NaN where it is undefined.
#[inline(always)]
fn gradient_ts(kind: &Kind, inverse: &Transform, x: i32, y: i32, out: &mut [f32]) {
    let origin = inverse.map(Point::new(x as f32 + 0.5, y as f32 + 0.5));
    let step = Point::new(inverse.sx, inverse.ky);
    match kind {
        Kind::Linear { start, along } => {
            let first = (origin.x - start.x) * along.x + (origin.y - start.y) * along.y;
            let delta = step.x * along.x + step.y * along.y;
            for (i, t) in out.iter_mut().enumerate() {
                *t = first + delta * i as f32;
            }
        }
        Kind::Sweep {
            center,
            start,
            inv_span,
        } => {
            for (i, t) in out.iter_mut().enumerate() {
                let d = origin + step * i as f32 - *center;
                let turns = (-d.y).atan2(d.x) / std::f32::consts::TAU;
                *t = sweep_t(turns - turns.floor(), *start, *inv_span);
            }
        }
        Kind::Radial {
            focal,
            focal_radius,
            center_delta,
            radius_delta,
        } => {
            let centered =
                *focal_radius == 0.0 && center_delta.x == 0.0 && center_delta.y == 0.0 && *radius_delta > 0.0;
            if centered {
                let inv_radius = 1.0 / radius_delta;
                for (i, t) in out.iter_mut().enumerate() {
                    let d = origin + step * i as f32 - *focal;
                    *t = (d.x * d.x + d.y * d.y).sqrt() * inv_radius;
                }
                return;
            }
            let a = center_delta.x * center_delta.x + center_delta.y * center_delta.y - radius_delta * radius_delta;
            if a.abs() < LINEAR_QUADRATIC_EPSILON {
                for (i, t) in out.iter_mut().enumerate() {
                    *t = radial_t_linear(
                        origin + step * i as f32 - *focal,
                        *focal_radius,
                        *center_delta,
                        *radius_delta,
                    );
                }
            } else {
                for (i, t) in out.iter_mut().enumerate() {
                    *t = radial_t(
                        origin + step * i as f32 - *focal,
                        *focal_radius,
                        *center_delta,
                        *radius_delta,
                        a,
                    );
                }
            }
        }
    }
}

#[inline(always)]
fn table_index(t: f32) -> usize {
    (t * (TABLE_SIZE - 1) as f32 + 0.5) as usize
}

#[inline(always)]
fn table_index_i32(t: f32) -> i32 {
    (t * (TABLE_SIZE - 1) as f32 + 0.5) as i32
}

#[inline(always)]
fn spread_all(ts: &mut [f32], spread: SpreadMode) {
    match spread {
        SpreadMode::Pad => ts.iter_mut().for_each(|t| *t = spread_t(*t, SpreadMode::Pad)),
        SpreadMode::Repeat => ts.iter_mut().for_each(|t| *t = spread_t(*t, SpreadMode::Repeat)),
        SpreadMode::Reflect => ts.iter_mut().for_each(|t| *t = spread_t(*t, SpreadMode::Reflect)),
    }
}

#[inline(always)]
fn spread_t(t: f32, spread: SpreadMode) -> f32 {
    match spread {
        SpreadMode::Pad => t.clamp(0.0, 1.0),
        SpreadMode::Repeat => t - t.floor(),
        SpreadMode::Reflect => {
            let m = t.rem_euclid(2.0);
            if m > 1.0 { 2.0 - m } else { m }
        }
    }
}

const LINEAR_QUADRATIC_EPSILON: f32 = 1.0e-9;

/// The quadratic degenerates to a linear equation (`a` is zero): NaN without a solution.
#[inline(always)]
fn radial_t_linear(p: Point, fr: f32, cd: Point, dr: f32) -> f32 {
    let b = p.x * cd.x + p.y * cd.y + fr * dr;
    let c = p.x * p.x + p.y * p.y - fr * fr;
    let t = c / (2.0 * b);
    if b.abs() >= 1.0e-12 && fr + t * dr >= 0.0 {
        t
    } else {
        f32::NAN
    }
}

/// The largest t with `|p - t * cd| = fr + t * dr` and a non-negative radius, NaN without one; branch free so that
/// a row of pixels vectorises.
#[inline(always)]
#[allow(clippy::suspicious_operation_groupings, reason = "quadratic discriminant b^2 - a*c")]
fn radial_t(p: Point, fr: f32, cd: Point, dr: f32, a: f32) -> f32 {
    let b = p.x * cd.x + p.y * cd.y + fr * dr;
    let c = p.x * p.x + p.y * p.y - fr * fr;
    let disc = b * b - a * c;
    let s = disc.max(0.0).sqrt();
    let (t1, t2) = ((b + s) / a, (b - s) / a);
    let (hi, lo) = (t1.max(t2), t1.min(t2));
    let t = if fr + hi * dr >= 0.0 { hi } else { lo };
    if disc >= 0.0 && fr + t * dr >= 0.0 { t } else { f32::NAN }
}

/// Evaluated pixels after which a colour table replaces the stop search.
const TABLE_AFTER_PIXELS: u32 = 512;
const TABLE_SIZE: usize = 2048;

/// The colour ramp of a gradient. Large fills switch to a table of premultiplied colours, unless a hard stop
/// (two equal offsets) would be smeared by it.
#[derive(Debug)]
pub struct Ramp {
    stops: Vec<GradientStop>,
    smooth: bool,
    evaluated: Cell<u32>,
    table: OnceCell<Box<[[f32; 4]]>>,
    table8: OnceCell<Box<[[u8; 4]]>>,
}

impl Ramp {
    fn new(stops: Vec<GradientStop>) -> Self {
        let smooth = stops.windows(2).all(|w| w[0].offset < w[1].offset);
        Self {
            stops,
            smooth,
            evaluated: Cell::new(0),
            table: OnceCell::new(),
            table8: OnceCell::new(),
        }
    }

    fn note_use(&self, pixels: usize) {
        if self.smooth && self.table.get().is_none() {
            let total = self.evaluated.get().saturating_add(pixels as u32);
            self.evaluated.set(total);
            if total >= TABLE_AFTER_PIXELS {
                let table: Box<[[f32; 4]]> = (0..TABLE_SIZE)
                    .map(|i| lookup(&self.stops, i as f32 / (TABLE_SIZE - 1) as f32))
                    .collect();
                let bytes = table.iter().map(|c| c.map(|v| (v * 255.0 + 0.5) as u8)).collect();
                let _ = self.table8.set(bytes);
                let _ = self.table.set(table);
            }
        }
    }

    #[inline]
    fn at(&self, t: f32) -> [f32; 4] {
        match self.table.get() {
            Some(table) => table[table_index(t)],
            None => lookup(&self.stops, t),
        }
    }
}

fn lookup(stops: &[GradientStop], t: f32) -> [f32; 4] {
    let straight = |c: &Color| [c.r, c.g, c.b, c.a];
    let first = &stops[0];
    let last = &stops[stops.len() - 1];
    let c = if t <= first.offset {
        straight(&first.color)
    } else if t >= last.offset {
        straight(&last.color)
    } else {
        let i = stops.partition_point(|s| s.offset <= t).max(1);
        let (a, b) = (&stops[i - 1], &stops[i]);
        let span = b.offset - a.offset;
        let k = if span > 0.0 { (t - a.offset) / span } else { 1.0 };
        let (ca, cb) = (straight(&a.color), straight(&b.color));
        std::array::from_fn(|n| ca[n] + (cb[n] - ca[n]) * k)
    };
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

fn is_translation(ts: &Transform) -> bool {
    let unit = |v: f32| (v - 1.0).abs() < UNIT_SCALE_TOLERANCE;
    unit(ts.sx) && unit(ts.sy) && ts.kx.abs() < UNIT_SCALE_TOLERANCE && ts.ky.abs() < UNIT_SCALE_TOLERANCE
}

/// Weights of the Mitchell filter (B = C = 1/3) for the sample 0.5 or 1.5 pixels from the centre.
fn cubic_near(t: f32) -> f32 {
    t * (t * (-21.0 / 18.0 * t + 27.0 / 18.0) + 9.0 / 18.0) + 1.0 / 18.0
}

fn cubic_far(t: f32) -> f32 {
    t * t * (7.0 / 18.0 * t - 6.0 / 18.0)
}

fn sample_tile(
    tile: &Pixmap,
    opacity: f32,
    inverse: &Transform,
    sampling: Sampling,
    x: i32,
    y: i32,
    out: &mut [[f32; 4]],
) {
    let (width, height) = (tile.width() as i32, tile.height() as i32);
    let data = tile.data();
    let view = TileView {
        data,
        width,
        height,
        pad: sampling.pad,
    };
    let texel = |ix: i32, iy: i32| view.texel(ix, iy);
    let mut p = inverse.map(Point::new(x as f32 + 0.5, y as f32 + 0.5));
    let step = Point::new(inverse.sx, inverse.ky);
    if !sampling.pad {
        // Whole tiles shifted away keep the cheap index wrap below in range for the row.
        let wrap_start = |v: f32, n: i32| v - floor_i32(v / n as f32) as f32 * n as f32;
        p = Point::new(wrap_start(p.x, width), wrap_start(p.y, height));
    }
    let translation = is_translation(inverse);
    let filter = if translation { Filter::Nearest } else { sampling.filter };
    if translation {
        let iy = if sampling.pad {
            floor_i32(p.y).clamp(0, height - 1)
        } else {
            wrap_index(floor_i32(p.y), height)
        };
        let row = data[iy as usize * width as usize * 4..][..width as usize * 4]
            .as_chunks::<4>()
            .0;
        let scale = opacity * BYTE_TO_UNIT;
        let x0 = floor_i32(p.x);
        let mut ix = if sampling.pad { x0 } else { wrap_index(x0, width) };
        for slot in out.iter_mut() {
            let t = &row[ix.clamp(0, width - 1) as usize];
            *slot = t.map(|v| f32::from(v) * scale);
            ix += 1;
            if !sampling.pad && ix == width {
                ix = 0;
            }
        }
        return;
    }
    for slot in out.iter_mut() {
        *slot = match filter {
            Filter::Nearest => texel(floor_i32(p.x), floor_i32(p.y)).map(|v| v * opacity),
            Filter::Bilinear => {
                let (fx, fy) = (p.x - 0.5, p.y - 0.5);
                let (x0, y0) = (floor_i32(fx), floor_i32(fy));
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                let [a, b, c, d] = view.quad(x0, y0);
                let (wx, wy) = ([tx, ty].map(|t| (t * BILINEAR_STEPS) as u32)).into();
                let weights = [
                    (BILINEAR_STEPS_U32 - wx) * (BILINEAR_STEPS_U32 - wy),
                    wx * (BILINEAR_STEPS_U32 - wy),
                    (BILINEAR_STEPS_U32 - wx) * wy,
                    wx * wy,
                ];
                let scale = opacity * BYTE_TO_UNIT / BILINEAR_WEIGHT_SUM;
                std::array::from_fn(|k| {
                    let sum = weights[0] * u32::from(a[k])
                        + weights[1] * u32::from(b[k])
                        + weights[2] * u32::from(c[k])
                        + weights[3] * u32::from(d[k]);
                    sum as f32 * scale
                })
            }
            Filter::Bicubic => bicubic(&view, p, opacity),
        };
        p = p + step;
    }
}

struct TileView<'a> {
    data: &'a [u8],
    width: i32,
    height: i32,
    pad: bool,
}

impl TileView<'_> {
    #[inline(always)]
    fn column(&self, ix: i32) -> usize {
        (if self.pad {
            ix.clamp(0, self.width - 1)
        } else {
            wrap_index(ix, self.width)
        }) as usize
    }

    /// The index of the first texel of row `iy`.
    #[inline(always)]
    fn row(&self, iy: i32) -> usize {
        let iy = if self.pad {
            iy.clamp(0, self.height - 1)
        } else {
            wrap_index(iy, self.height)
        };
        iy as usize * self.width as usize
    }

    #[inline(always)]
    fn bytes(&self, ix: i32, iy: i32) -> [u8; 4] {
        let (ix, iy) = if self.pad {
            (ix.clamp(0, self.width - 1), iy.clamp(0, self.height - 1))
        } else {
            (wrap_index(ix, self.width), wrap_index(iy, self.height))
        };
        let at = (iy as usize * self.width as usize + ix as usize) * 4;
        std::array::from_fn(|c| self.data[at + c])
    }

    #[inline(always)]
    fn quad(&self, x: i32, y: i32) -> [[u8; 4]; 4] {
        if x >= 0 && y >= 0 && x + 1 < self.width && y + 1 < self.height {
            let at = (y as usize * self.width as usize + x as usize) * 4;
            let below = at + self.width as usize * 4;
            let pair = |at: usize| -> [[u8; 4]; 2] {
                std::array::from_fn(|i| std::array::from_fn(|c| self.data[at + i * 4 + c]))
            };
            let [a, b] = pair(at);
            let [c, d] = pair(below);
            [a, b, c, d]
        } else {
            [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(|(x, y)| self.bytes(x, y))
        }
    }

    #[inline(always)]
    fn texel(&self, ix: i32, iy: i32) -> [f32; 4] {
        self.bytes(ix, iy).map(|v| f32::from(v) * BYTE_TO_UNIT)
    }
}

const BILINEAR_STEPS_U32: u32 = 256;
const BILINEAR_STEPS: f32 = BILINEAR_STEPS_U32 as f32;
const BILINEAR_WEIGHT_SUM: f32 = BILINEAR_STEPS * BILINEAR_STEPS;
const BYTE_TO_UNIT: f32 = 1.0 / 255.0;

const SAMPLE_LIMIT: f32 = 1.0e9;

/// `floor` as an integer without a library call, limited so that neighbour arithmetic cannot overflow.
#[inline(always)]
fn floor_i32(v: f32) -> i32 {
    let v = v.clamp(-SAMPLE_LIMIT, SAMPLE_LIMIT);
    let t = v as i32;
    t - i32::from((t as f32) > v)
}

#[inline(always)]
fn wrap_index(i: i32, n: i32) -> i32 {
    if (0..n).contains(&i) {
        i
    } else if (-n..0).contains(&i) {
        i + n
    } else if (n..2 * n).contains(&i) {
        i - n
    } else {
        i.rem_euclid(n)
    }
}

#[inline(always)]
fn bicubic(view: &TileView, p: Point, opacity: f32) -> [f32; 4] {
    let fraction = |v: f32| v - floor_i32(v) as f32;
    let (fx, fy) = (fraction(p.x + 0.5), fraction(p.y + 0.5));
    let weights = |f: f32| [cubic_far(1.0 - f), cubic_near(1.0 - f), cubic_near(f), cubic_far(f)];
    let (wx, wy) = (weights(fx), weights(fy));
    let (x0, y0) = (floor_i32(p.x - 1.5), floor_i32(p.y - 1.5));
    let columns: [usize; 4] = std::array::from_fn(|i| view.column(x0 + i as i32));
    let mut sum = [0.0f32; 4];
    for (j, wj) in wy.iter().enumerate() {
        let row = view.row(y0 + j as i32);
        let mut line = [0.0f32; 4];
        for (i, wi) in wx.iter().enumerate() {
            let at = (row + columns[i]) * 4;
            let texel: [u8; 4] = std::array::from_fn(|k| view.data[at + k]);
            for k in 0..4 {
                line[k] += wi * f32::from(texel[k]);
            }
        }
        for k in 0..4 {
            sum[k] += wj * line[k];
        }
    }
    sum = sum.map(|v| v * BYTE_TO_UNIT);
    let alpha = sum[3].clamp(0.0, 1.0);
    [
        sum[0].clamp(0.0, alpha) * opacity,
        sum[1].clamp(0.0, alpha) * opacity,
        sum[2].clamp(0.0, alpha) * opacity,
        alpha * opacity,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT_TO_PAGE: Transform = Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, 0.0);

    fn sweep_at(shader: &Shader, x: i32, y: i32) -> f32 {
        let Shader::Gradient { kind, inverse, .. } = shader else {
            panic!("not a gradient");
        };
        let mut t = [0.0];
        gradient_ts(kind, inverse, x, y, &mut t);
        t[0]
    }

    #[test]
    fn sweep_runs_clockwise_on_the_page_from_the_positive_x_axis() {
        let stops = || {
            vec![
                GradientStop::new(0.0, Color::BLACK),
                GradientStop::new(1.0, Color::BLACK),
            ]
        };
        let shader = Shader::sweep(Point::new(0.0, 0.0), 0.0, 360.0, stops(), SpreadMode::Pad, FONT_TO_PAGE).unwrap();
        assert!((sweep_at(&shader, 10, 0) - 0.0).abs() < 0.05);
        assert!((sweep_at(&shader, 0, 10) - 0.25).abs() < 0.05);
        assert!((sweep_at(&shader, -10, 0) - 0.5).abs() < 0.05);
        assert!((sweep_at(&shader, 0, -10) - 0.75).abs() < 0.05);
    }

    #[test]
    fn sweep_with_a_negative_start_wraps_into_range() {
        let stops = vec![
            GradientStop::new(0.0, Color::BLACK),
            GradientStop::new(1.0, Color::BLACK),
        ];
        let shader = Shader::sweep(Point::new(0.0, 0.0), -90.0, 90.0, stops, SpreadMode::Pad, FONT_TO_PAGE).unwrap();
        assert!((sweep_at(&shader, 0, -10) - 0.0).abs() < 0.05);
        assert!((sweep_at(&shader, 0, 10) - 1.0).abs() < 0.05);
    }
}
