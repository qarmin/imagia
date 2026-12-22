//! Points, rectangles and affine transforms in f32.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    pub fn length_squared(self) -> f32 {
        self.x * self.x + self.y * self.y
    }
}

impl core::ops::Add for Point {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl core::ops::Sub for Point {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl core::ops::Mul<f32> for Point {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Rect {
    /// `None` unless the values are finite and ordered.
    pub fn from_ltrb(left: f32, top: f32, right: f32, bottom: f32) -> Option<Self> {
        let ok = left.is_finite() && top.is_finite() && right.is_finite() && bottom.is_finite();
        (ok && left <= right && top <= bottom).then_some(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    pub fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Option<Self> {
        Self::from_ltrb(x, y, x + width, y + height)
    }

    pub fn left(&self) -> f32 {
        self.left
    }

    pub fn top(&self) -> f32 {
        self.top
    }

    pub fn right(&self) -> f32 {
        self.right
    }

    pub fn bottom(&self) -> f32 {
        self.bottom
    }

    pub fn x(&self) -> f32 {
        self.left
    }

    pub fn y(&self) -> f32 {
        self.top
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn union(&self, o: &Self) -> Self {
        Self {
            left: self.left.min(o.left),
            top: self.top.min(o.top),
            right: self.right.max(o.right),
            bottom: self.bottom.max(o.bottom),
        }
    }

    pub fn intersect(&self, o: &Self) -> Option<Self> {
        Self::from_ltrb(
            self.left.max(o.left),
            self.top.max(o.top),
            self.right.min(o.right),
            self.bottom.min(o.bottom),
        )
    }

    pub fn inflate(&self, by: f32) -> Option<Self> {
        Self::from_ltrb(self.left - by, self.top - by, self.right + by, self.bottom + by)
    }

    /// The bounds of the four corners after `ts`.
    pub fn transform(&self, ts: Transform) -> Option<Self> {
        let corners = [
            Point::new(self.left, self.top),
            Point::new(self.right, self.top),
            Point::new(self.right, self.bottom),
            Point::new(self.left, self.bottom),
        ]
        .map(|p| ts.map(p));
        let mut r = Self::from_ltrb(corners[0].x, corners[0].y, corners[0].x, corners[0].y)?;
        for c in &corners[1..] {
            r = r.union(&Self::from_ltrb(c.x, c.y, c.x, c.y)?);
        }
        Some(r)
    }
}

/// An integer pixel rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl IRect {
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width as i32)
    }

    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height as i32)
    }

    pub fn intersect(&self, o: &Self) -> Option<Self> {
        let (l, t) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = (self.right().min(o.right()), self.bottom().min(o.bottom()));
        (r > l && b > t).then(|| Self {
            x: l,
            y: t,
            width: (r - l) as u32,
            height: (b - t) as u32,
        })
    }

    /// The smallest pixel rectangle that contains `r`, saturated into the i32 range.
    pub fn enclosing(r: &Rect) -> Option<Self> {
        const LIMIT: f32 = 1.0e9;
        let (l, t) = (
            r.left.floor().clamp(-LIMIT, LIMIT) as i32,
            r.top.floor().clamp(-LIMIT, LIMIT) as i32,
        );
        let (rr, b) = (
            r.right.ceil().clamp(-LIMIT, LIMIT) as i32,
            r.bottom.ceil().clamp(-LIMIT, LIMIT) as i32,
        );
        (rr > l && b > t).then(|| Self {
            x: l,
            y: t,
            width: (rr - l) as u32,
            height: (b - t) as u32,
        })
    }
}

/// `x' = sx x + kx y + tx`, `y' = ky x + sy y + ty`; the argument order of `from_row` is the one of SVG's `matrix(a b c d e f)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub sx: f32,
    pub ky: f32,
    pub kx: f32,
    pub sy: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self::identity()
    }
}

impl Transform {
    pub const fn identity() -> Self {
        Self::from_row(1.0, 0.0, 0.0, 1.0, 0.0, 0.0)
    }

    pub const fn from_row(sx: f32, ky: f32, kx: f32, sy: f32, tx: f32, ty: f32) -> Self {
        Self { sx, ky, kx, sy, tx, ty }
    }

    pub const fn from_translate(tx: f32, ty: f32) -> Self {
        Self::from_row(1.0, 0.0, 0.0, 1.0, tx, ty)
    }

    pub fn from_rotate(degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self::from_row(cos, sin, -sin, cos, 0.0, 0.0)
    }

    pub const fn from_scale(sx: f32, sy: f32) -> Self {
        Self::from_row(sx, 0.0, 0.0, sy, 0.0, 0.0)
    }

    pub fn is_finite(&self) -> bool {
        [self.sx, self.ky, self.kx, self.sy, self.tx, self.ty]
            .iter()
            .all(|v| v.is_finite())
    }

    pub fn determinant(&self) -> f32 {
        self.sx * self.sy - self.kx * self.ky
    }

    /// Finite and with a determinant that is not (nearly) zero.
    pub fn is_valid(&self) -> bool {
        self.is_finite() && self.determinant().abs() > f32::EPSILON * f32::EPSILON
    }

    /// `self` applied after `other`.
    #[allow(clippy::suspicious_operation_groupings, reason = "matrix product")]
    pub fn pre_concat(&self, o: Self) -> Self {
        Self::from_row(
            self.sx * o.sx + self.kx * o.ky,
            self.ky * o.sx + self.sy * o.ky,
            self.sx * o.kx + self.kx * o.sy,
            self.ky * o.kx + self.sy * o.sy,
            self.sx * o.tx + self.kx * o.ty + self.tx,
            self.ky * o.tx + self.sy * o.ty + self.ty,
        )
    }

    pub fn pre_translate(&self, tx: f32, ty: f32) -> Self {
        self.pre_concat(Self::from_translate(tx, ty))
    }

    pub fn post_translate(&self, tx: f32, ty: f32) -> Self {
        Self::from_translate(tx, ty).pre_concat(*self)
    }

    pub fn invert(&self) -> Option<Self> {
        let det = self.determinant();
        if !self.is_valid() {
            return None;
        }
        let inv = 1.0 / det;
        let r = Self::from_row(
            self.sy * inv,
            -self.ky * inv,
            -self.kx * inv,
            self.sx * inv,
            (self.kx * self.ty - self.sy * self.tx) * inv,
            (self.ky * self.tx - self.sx * self.ty) * inv,
        );
        r.is_finite().then_some(r)
    }

    pub fn map(&self, p: Point) -> Point {
        Point::new(
            self.sx * p.x + self.kx * p.y + self.tx,
            self.ky * p.x + self.sy * p.y + self.ty,
        )
    }

    /// The smaller of the two scales along the principal axes (the singular values); 0 for a singular transform.
    pub fn min_scale(&self) -> f32 {
        let det = self.determinant().abs();
        let energy = self.sx * self.sx + self.kx * self.kx + self.ky * self.ky + self.sy * self.sy;
        let largest = f32::midpoint(energy, (energy * energy - 4.0 * det * det).max(0.0).sqrt()).sqrt();
        if largest > 0.0 { det / largest } else { 0.0 }
    }

    /// The geometric mean of the scales; how many device pixels a user unit is.
    pub fn mean_scale(&self) -> f32 {
        self.determinant().abs().sqrt()
    }
}
