use crate::{Image, Result};

/// A pixel position, `y` grows downwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

impl From<(usize, usize)> for Point {
    fn from((x, y): (usize, usize)) -> Self {
        Self::new(x as i32, y as i32)
    }
}

/// An axis aligned rectangle of pixels with its top left corner at `(x, y)`; it may start outside the image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    /// The smallest rectangle containing all points, `None` for an empty slice.
    pub fn bounding(points: &[(usize, usize)]) -> Option<Self> {
        let (&first, rest) = points.split_first()?;
        let init = (first.0, first.1, first.0, first.1);
        let (x0, y0, x1, y1) = rest
            .iter()
            .fold(init, |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
        Some(Self::new(
            x0 as i32,
            y0 as i32,
            (x1 - x0 + 1) as u32,
            (y1 - y0 + 1) as u32,
        ))
    }

    /// The first column right of the rectangle.
    pub fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }

    /// The first row below the rectangle.
    pub fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }

    pub fn area(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn contains(&self, p: Point) -> bool {
        i64::from(p.x) >= i64::from(self.x)
            && i64::from(p.y) >= i64::from(self.y)
            && i64::from(p.x) < self.right()
            && i64::from(p.y) < self.bottom()
    }

    /// The overlap of two rectangles, `None` when it is empty.
    pub fn intersect(&self, other: &Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        (x1 > i64::from(x0) && y1 > i64::from(y0))
            .then(|| Self::new(x0, y0, (x1 - i64::from(x0)) as u32, (y1 - i64::from(y0)) as u32))
    }

    /// The smallest rectangle containing both; an empty rectangle is ignored.
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::new(x0, y0, (x1 - i64::from(x0)) as u32, (y1 - i64::from(y0)) as u32)
    }

    /// The part of the rectangle inside a `width` x `height` image, `None` when nothing is left.
    pub fn clip_to(&self, width: u32, height: u32) -> Option<Self> {
        self.intersect(&Self::new(0, 0, width, height))
    }
}

impl Image {
    /// Crops to the part of `rect` inside the image; an error when that part is empty.
    pub fn crop_rect(&self, rect: Rect) -> Result<Self> {
        let clipped = rect
            .clip_to(self.width(), self.height())
            .ok_or_else(|| crate::Error::InvalidArgument("crop rectangle lies outside the image".into()))?;
        self.crop(clipped.x as u32, clipped.y as u32, clipped.width, clipped.height)
    }
}
