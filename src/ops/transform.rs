use crate::{Error, Image, Pixels, Result};

/// EXIF orientation values 1-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Normal = 1,
    FlipHorizontal = 2,
    Rotate180 = 3,
    FlipVertical = 4,
    Transpose = 5,
    Rotate90 = 6,
    Transverse = 7,
    Rotate270 = 8,
}

impl Orientation {
    /// True when applying the orientation exchanges width and height.
    pub const fn swaps_sides(self) -> bool {
        matches!(
            self,
            Self::Transpose | Self::Rotate90 | Self::Transverse | Self::Rotate270
        )
    }

    pub fn from_exif(value: u16) -> Option<Self> {
        Some(match value {
            1 => Self::Normal,
            2 => Self::FlipHorizontal,
            3 => Self::Rotate180,
            4 => Self::FlipVertical,
            5 => Self::Transpose,
            6 => Self::Rotate90,
            7 => Self::Transverse,
            8 => Self::Rotate270,
            _ => return None,
        })
    }
}

/// Maps every output pixel to a source pixel, on the samples as stored (no widening of 8-bit images).
fn remap(image: &Image, width: u32, height: u32, source: impl Fn(usize, usize) -> (usize, usize)) -> Image {
    fn gather<T: Copy>(
        s: &[T],
        (sw, c): (usize, usize),
        (width, height): (u32, u32),
        source: impl Fn(usize, usize) -> (usize, usize),
    ) -> Vec<T> {
        let mut out = Vec::with_capacity(width as usize * height as usize * c);
        for y in 0..height as usize {
            for x in 0..width as usize {
                let (sx, sy) = source(x, y);
                let at = (sy * sw + sx) * c;
                out.extend_from_slice(&s[at..at + c]);
            }
        }
        out
    }
    let layout = (image.width() as usize, image.channels());
    let pixels = match image.pixels() {
        Pixels::U8(s) => Pixels::U8(gather(s, layout, (width, height), source)),
        Pixels::U16(s) => Pixels::U16(gather(s, layout, (width, height), source)),
    };
    Image::new(width, height, image.bits(), image.color(), pixels).unwrap_or_else(|_| image.clone())
}

impl Image {
    pub fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Self> {
        if width == 0
            || height == 0
            || x.saturating_add(width) > self.width()
            || y.saturating_add(height) > self.height()
        {
            return Err(Error::InvalidArgument(format!(
                "crop {width}x{height}+{x}+{y} outside {}x{}",
                self.width(),
                self.height()
            )));
        }
        Ok(remap(self, width, height, |cx, cy| (cx + x as usize, cy + y as usize)))
    }

    pub fn flip_horizontal(&self) -> Self {
        let w = self.width() as usize;
        remap(self, self.width(), self.height(), |x, y| (w - 1 - x, y))
    }

    pub fn flip_vertical(&self) -> Self {
        let h = self.height() as usize;
        remap(self, self.width(), self.height(), |x, y| (x, h - 1 - y))
    }

    /// Clockwise.
    pub fn rotate90(&self) -> Self {
        let h = self.height() as usize;
        remap(self, self.height(), self.width(), |x, y| (y, h - 1 - x))
    }

    pub fn rotate180(&self) -> Self {
        let (w, h) = (self.width() as usize, self.height() as usize);
        remap(self, self.width(), self.height(), |x, y| (w - 1 - x, h - 1 - y))
    }

    /// Clockwise.
    pub fn rotate270(&self) -> Self {
        let w = self.width() as usize;
        remap(self, self.height(), self.width(), |x, y| (w - 1 - y, x))
    }

    /// Turns an image stored with an EXIF orientation into how it should be displayed.
    /// Applies an EXIF orientation value (1 to 8, as in the `Orientation` tag); other values leave the image as it is.
    pub fn apply_exif_orientation(&self, value: u16) -> Self {
        Orientation::from_exif(value).map_or_else(|| self.clone(), |o| self.apply_orientation(o))
    }

    pub fn apply_orientation(&self, orientation: Orientation) -> Self {
        match orientation {
            Orientation::Normal => self.clone(),
            Orientation::FlipHorizontal => self.flip_horizontal(),
            Orientation::Rotate180 => self.rotate180(),
            Orientation::FlipVertical => self.flip_vertical(),
            Orientation::Transpose => remap(self, self.height(), self.width(), |x, y| (y, x)),
            Orientation::Rotate90 => self.rotate90(),
            Orientation::Transverse => {
                let (w, h) = (self.width() as usize, self.height() as usize);
                remap(self, self.height(), self.width(), |x, y| (w - 1 - y, h - 1 - x))
            }
            Orientation::Rotate270 => self.rotate270(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{ColorType, Image};

    fn img() -> Image {
        // 3x2: 1 2 3 / 4 5 6
        Image::from_u8(3, 2, ColorType::Gray, vec![1, 2, 3, 4, 5, 6]).unwrap()
    }

    #[test]
    fn rotations_and_flips() {
        assert_eq!(img().rotate90().as_u8().unwrap(), &[4, 1, 5, 2, 6, 3]);
        assert_eq!(img().rotate270().as_u8().unwrap(), &[3, 6, 2, 5, 1, 4]);
        assert_eq!(img().rotate180().as_u8().unwrap(), &[6, 5, 4, 3, 2, 1]);
        assert_eq!(img().flip_horizontal().as_u8().unwrap(), &[3, 2, 1, 6, 5, 4]);
        assert_eq!(img().flip_vertical().as_u8().unwrap(), &[4, 5, 6, 1, 2, 3]);
        assert_eq!(img().crop(1, 0, 2, 2).unwrap().as_u8().unwrap(), &[2, 3, 5, 6]);
        assert_eq!(img().rotate90().rotate270(), img());
    }
}
