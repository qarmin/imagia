use crate::{Error, Image, Result};

/// A mutable copy of an image's samples for drawing; [`Canvas::into_image`] turns it back. Coordinates are signed and
/// anything outside the image is clipped. A colour holds one value per channel (missing ones are 0, values are
/// clamped to the image's range).
#[derive(Clone, Debug)]
pub struct Canvas {
    pub(super) width: i32,
    pub(super) height: i32,
    channels: usize,
    image: Image,
    samples: Vec<u16>,
    opacity: f32,
}

impl Canvas {
    pub fn new(image: &Image) -> Self {
        Self {
            width: image.width() as i32,
            height: image.height() as i32,
            channels: image.channels(),
            image: image.clone(),
            samples: image.samples_u16(),
            opacity: 1.0,
        }
    }

    /// Weight of the drawing colour in `0..=1` for every following draw call (alpha blending): each channel becomes
    /// `old + (colour - old) * opacity`, so 1 (the default) replaces the pixel.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    pub fn into_image(self) -> Result<Image> {
        Image::from_samples(
            self.width as u32,
            self.height as u32,
            self.image.bits(),
            self.image.color(),
            self.samples,
        )
    }

    pub fn put(&mut self, x: i32, y: i32, color: &[u16]) {
        self.put_weighted(x, y, color, 1.0);
    }

    /// Blends the colour in with `coverage * opacity`, used for antialiasing.
    pub(super) fn put_weighted(&mut self, x: i32, y: i32, color: &[u16], coverage: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let weight = self.opacity * coverage;
        let max = self.image.max_value();
        let at = (y as usize * self.width as usize + x as usize) * self.channels;
        for k in 0..self.channels {
            let new = color.get(k).copied().unwrap_or(0).min(max);
            let slot = &mut self.samples[at + k];
            *slot = if weight >= 1.0 {
                new
            } else {
                (f32::from(*slot) + (f32::from(new) - f32::from(*slot)) * weight).round() as u16
            };
        }
    }

    /// Colours every pixel of `outline` once, so pixels shared by its parts are not blended twice.
    pub(super) fn put_outline(&mut self, mut outline: Outline, color: &[u16]) {
        outline.points.sort_unstable();
        outline.points.dedup();
        for (y, x) in outline.points {
            self.put(x, y, color);
        }
    }

    pub(super) fn outline(&self) -> Outline {
        Outline {
            width: self.width,
            height: self.height,
            points: Vec::new(),
        }
    }

    /// Bresenham line, both ends included.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), color: &[u16]) {
        let mut outline = self.outline();
        outline.line(from, to);
        self.put_outline(outline, color);
    }

    /// Outline of the `width` x `height` rectangle with its top left corner at (`x`, `y`).
    pub fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: &[u16]) {
        if width <= 0 || height <= 0 {
            return;
        }
        let (x1, y1) = (x.saturating_add(width - 1), y.saturating_add(height - 1));
        self.polygon(&[(x, y), (x1, y), (x1, y1), (x, y1)], color);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: &[u16]) {
        for py in y.max(0)..y.saturating_add(height).min(self.height) {
            for px in x.max(0)..x.saturating_add(width).min(self.width) {
                self.put(px, py, color);
            }
        }
    }

    /// Outline of a circle (midpoint algorithm).
    pub fn circle(&mut self, centre: (i32, i32), radius: i32, color: &[u16]) {
        let (cx, cy) = (i64::from(centre.0), i64::from(centre.1));
        let radius = i64::from(radius);
        let mut outline = self.outline();
        let (mut x, mut y, mut err) = (radius, 0, 1 - radius);
        while x >= y {
            for (px, py) in [(x, y), (y, x), (-y, x), (-x, y), (-x, -y), (-y, -x), (y, -x), (x, -y)] {
                outline.put(cx + px, cy + py);
            }
            y += 1;
            if err < 0 {
                err += 2 * y + 1;
            } else {
                x -= 1;
                err += 2 * (y - x) + 1;
            }
        }
        self.put_outline(outline, color);
    }

    pub fn fill_circle(&mut self, centre: (i32, i32), radius: i32, color: &[u16]) {
        self.fill_ellipse(centre, radius, radius, color);
    }

    /// Outline of an axis-aligned ellipse with the half axes `rx` and `ry`.
    pub fn ellipse(&mut self, centre: (i32, i32), rx: i32, ry: i32, color: &[u16]) {
        let mut previous: Option<(i32, i32)> = None;
        let mut outline = self.outline();
        let steps = 4 * rx.max(ry).max(1) as usize;
        for i in 0..=steps {
            let t = i as f64 / steps as f64 * core::f64::consts::TAU;
            let p = (
                centre.0.saturating_add((f64::from(rx) * t.cos()).round() as i32),
                centre.1.saturating_add((f64::from(ry) * t.sin()).round() as i32),
            );
            outline.line(previous.unwrap_or(p), p);
            previous = Some(p);
        }
        self.put_outline(outline, color);
    }

    pub fn fill_ellipse(&mut self, centre: (i32, i32), rx: i32, ry: i32, color: &[u16]) {
        if rx < 0 || ry < 0 {
            return;
        }
        let (cx, cy) = (i64::from(centre.0), i64::from(centre.1));
        let (rx, ry) = (i64::from(rx), i64::from(ry));
        for y in (cy - ry).max(0)..=(cy + ry).min(i64::from(self.height) - 1) {
            let span = if ry == 0 {
                rx
            } else {
                (rx as f64 * (1.0 - ((y - cy) as f64 / ry as f64).powi(2)).max(0.0).sqrt()).round() as i64
            };
            for x in (cx - span).max(0)..=(cx + span).min(i64::from(self.width) - 1) {
                self.put(x as i32, y as i32, color);
            }
        }
    }

    /// Closed outline through the points.
    pub fn polygon(&mut self, points: &[(i32, i32)], color: &[u16]) {
        let mut outline = self.outline();
        for (i, &p) in points.iter().enumerate() {
            outline.line(p, points[(i + 1) % points.len()]);
        }
        self.put_outline(outline, color);
    }

    /// Scanline fill with the even-odd rule.
    pub fn fill_polygon(&mut self, points: &[(i32, i32)], color: &[u16]) {
        if points.len() < 3 {
            return;
        }
        let top = points.iter().map(|p| p.1).min().unwrap_or(0).max(0);
        let bottom = points.iter().map(|p| p.1).max().unwrap_or(0).min(self.height - 1);
        for y in top..=bottom {
            let mut crossings = Vec::new();
            for (i, &(x0, y0)) in points.iter().enumerate() {
                let (x1, y1) = points[(i + 1) % points.len()];
                if (y0 <= y && y1 > y) || (y1 <= y && y0 > y) {
                    let t = (f64::from(y) - f64::from(y0)) / (f64::from(y1) - f64::from(y0));
                    crossings.push(f64::from(x0) + t * (f64::from(x1) - f64::from(x0)));
                }
            }
            crossings.sort_by(f64::total_cmp);
            // spans that meet in one pixel must not blend it twice
            let mut next = 0;
            for pair in crossings.as_chunks::<2>().0 {
                let last = (pair[1].round() as i32).min(self.width - 1);
                for x in next.max(pair[0].round() as i32)..=last {
                    self.put(x, y, color);
                }
                next = next.max(last + 1);
            }
        }
    }

    /// A cross with arms of `size` pixels, e.g. to mark a detected corner.
    pub fn cross(&mut self, centre: (i32, i32), size: i32, color: &[u16]) {
        let (x, y) = centre;
        let mut outline = self.outline();
        outline.line((x.saturating_sub(size), y), (x.saturating_add(size), y));
        outline.line((x, y.saturating_sub(size)), (x, y.saturating_add(size)));
        self.put_outline(outline, color);
    }
}

/// The pixels of an outline inside the canvas, as (y, x).
pub(super) struct Outline {
    width: i32,
    height: i32,
    points: Vec<(i32, i32)>,
}

impl Outline {
    fn put(&mut self, x: i64, y: i64) {
        if (0..i64::from(self.width)).contains(&x) && (0..i64::from(self.height)).contains(&y) {
            self.points.push((y as i32, x as i32));
        }
    }

    pub(super) fn line(&mut self, from: (i32, i32), to: (i32, i32)) {
        let (mut x, mut y) = (i64::from(from.0), i64::from(from.1));
        let to = (i64::from(to.0), i64::from(to.1));
        let (dx, dy) = ((to.0 - x).abs(), -(to.1 - y).abs());
        let (sx, sy) = (if x < to.0 { 1 } else { -1 }, if y < to.1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            self.put(x, y);
            if (x, y) == to {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }
}

impl TryFrom<Canvas> for Image {
    type Error = Error;

    fn try_from(canvas: Canvas) -> Result<Self> {
        canvas.into_image()
    }
}
