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

    /// Bresenham line, both ends included.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), color: &[u16]) {
        let (mut x, mut y) = from;
        let (dx, dy) = ((to.0 - x).abs(), -(to.1 - y).abs());
        let (sx, sy) = (if x < to.0 { 1 } else { -1 }, if y < to.1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            self.put(x, y, color);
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

    /// Outline of the `width` x `height` rectangle with its top left corner at (`x`, `y`).
    pub fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: &[u16]) {
        if width <= 0 || height <= 0 {
            return;
        }
        let (x1, y1) = (x + width - 1, y + height - 1);
        self.line((x, y), (x1, y), color);
        self.line((x, y1), (x1, y1), color);
        self.line((x, y), (x, y1), color);
        self.line((x1, y), (x1, y1), color);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: &[u16]) {
        for py in y.max(0)..(y + height).min(self.height) {
            for px in x.max(0)..(x + width).min(self.width) {
                self.put(px, py, color);
            }
        }
    }

    /// Outline of a circle (midpoint algorithm).
    pub fn circle(&mut self, centre: (i32, i32), radius: i32, color: &[u16]) {
        let (cx, cy) = centre;
        let (mut x, mut y, mut err) = (radius, 0, 1 - radius);
        while x >= y {
            for (px, py) in [(x, y), (y, x), (-y, x), (-x, y), (-x, -y), (-y, -x), (y, -x), (x, -y)] {
                self.put(cx + px, cy + py, color);
            }
            y += 1;
            if err < 0 {
                err += 2 * y + 1;
            } else {
                x -= 1;
                err += 2 * (y - x) + 1;
            }
        }
    }

    pub fn fill_circle(&mut self, centre: (i32, i32), radius: i32, color: &[u16]) {
        self.fill_ellipse(centre, radius, radius, color);
    }

    /// Outline of an axis-aligned ellipse with the half axes `rx` and `ry`.
    pub fn ellipse(&mut self, centre: (i32, i32), rx: i32, ry: i32, color: &[u16]) {
        let mut previous: Option<(i32, i32)> = None;
        let steps = (4 * (rx.max(ry)).max(1)) as usize;
        for i in 0..=steps {
            let t = i as f64 / steps as f64 * core::f64::consts::TAU;
            let p = (
                centre.0 + (f64::from(rx) * t.cos()).round() as i32,
                centre.1 + (f64::from(ry) * t.sin()).round() as i32,
            );
            match previous {
                Some(q) => self.line(q, p, color),
                None => self.put(p.0, p.1, color),
            }
            previous = Some(p);
        }
    }

    pub fn fill_ellipse(&mut self, centre: (i32, i32), rx: i32, ry: i32, color: &[u16]) {
        if rx < 0 || ry < 0 {
            return;
        }
        for dy in -ry..=ry {
            let span = if ry == 0 {
                rx
            } else {
                (f64::from(rx) * (1.0 - (f64::from(dy) / f64::from(ry)).powi(2)).max(0.0).sqrt()).round() as i32
            };
            for dx in -span..=span {
                self.put(centre.0 + dx, centre.1 + dy, color);
            }
        }
    }

    /// Closed outline through the points.
    pub fn polygon(&mut self, points: &[(i32, i32)], color: &[u16]) {
        for (i, &p) in points.iter().enumerate() {
            self.line(p, points[(i + 1) % points.len()], color);
        }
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
                    let t = f64::from(y - y0) / f64::from(y1 - y0);
                    crossings.push(f64::from(x0) + t * f64::from(x1 - x0));
                }
            }
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.as_chunks::<2>().0 {
                for x in pair[0].round() as i32..=pair[1].round() as i32 {
                    self.put(x, y, color);
                }
            }
        }
    }

    /// A cross with arms of `size` pixels, e.g. to mark a detected corner.
    pub fn cross(&mut self, centre: (i32, i32), size: i32, color: &[u16]) {
        self.line((centre.0 - size, centre.1), (centre.0 + size, centre.1), color);
        self.line((centre.0, centre.1 - size), (centre.0, centre.1 + size), color);
    }
}

impl TryFrom<Canvas> for Image {
    type Error = Error;

    fn try_from(canvas: Canvas) -> Result<Self> {
        canvas.into_image()
    }
}
