use crate::{Error, Image, Pixels, Result, prelude::*};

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

    /// The rows read of the displayed picture; `None` when they are columns there.
    #[cfg(any(feature = "jpeg", feature = "png", feature = "webp", feature = "tiff"))]
    pub(crate) fn turn_extent(self, extent: crate::Extent) -> Option<crate::Extent> {
        match self {
            Self::Normal | Self::FlipHorizontal => Some(extent),
            Self::Rotate180 | Self::FlipVertical => Some(extent.upside_down()),
            Self::Transpose | Self::Rotate90 | Self::Transverse | Self::Rotate270 => None,
        }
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
    let layout = (image.width() as usize, image.channels());
    let pixels = match image.pixels() {
        Pixels::U8(s) => Pixels::U8(gather(s, layout, (width, height), source)),
        Pixels::U16(s) => Pixels::U16(gather(s, layout, (width, height), source)),
    };
    Image::new(width, height, image.bits(), image.color(), pixels).unwrap_or_else(|_| image.clone())
}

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

impl Orientation {
    /// The size a stored picture of `width` x `height` is displayed at.
    pub const fn displayed(self, width: u32, height: u32) -> (u32, u32) {
        if self.swaps_sides() {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// Where the displayed pixel `(x, y)` lies in a stored picture of `width` x `height` (both at least 1).
    pub(super) fn source(self, width: usize, height: usize) -> impl Fn(usize, usize) -> (usize, usize) {
        let (right, bottom) = (width - 1, height - 1);
        move |x, y| match self {
            Self::Normal => (x, y),
            Self::FlipHorizontal => (right - x, y),
            Self::Rotate180 => (right - x, bottom - y),
            Self::FlipVertical => (x, bottom - y),
            Self::Transpose => (y, x),
            Self::Rotate90 => (y, bottom - x),
            Self::Transverse => (right - y, bottom - x),
            Self::Rotate270 => (right - y, x),
        }
    }
}

/// Where displayed pixels lie in a stored picture of `width` x `height`, as pixel offsets: the first displayed pixel, one step right and one row down.
struct Steps {
    origin: isize,
    right: isize,
    down: isize,
}

impl Steps {
    fn new(orientation: Orientation, width: usize, height: usize) -> Self {
        let source = orientation.source(width, height);
        let offset = |(x, y): (usize, usize)| (y * width + x) as isize;
        let origin = offset(source(0, 0));
        let (shown_width, shown_height) = orientation.displayed(width as u32, height as u32);
        let right = if shown_width > 1 {
            offset(source(1, 0)) - origin
        } else {
            0
        };
        let down = if shown_height > 1 {
            offset(source(0, 1)) - origin
        } else {
            0
        };
        Self { origin, right, down }
    }
}

fn gather_pixels<const N: usize>(pixels: &[u8], steps: &Steps, (width, _): (u32, u32)) -> Vec<u8> {
    let stored = pixels.as_chunks::<N>().0;
    let mut out = vec![0; pixels.len()];
    for (row, shown) in out.as_chunks_mut::<N>().0.chunks_exact_mut(width as usize).enumerate() {
        let mut at = steps.origin + row as isize * steps.down;
        for pixel in shown {
            *pixel = stored[at as usize];
            at += steps.right;
        }
    }
    out
}

/// Turns tightly packed 8-bit samples of `width` x `height` with `channels` samples per pixel (any layout: gray, RGB, RGBA, ...) stored with `orientation` into how they are displayed, without building an [`Image`]; returns the displayed width, height and samples.
pub fn orient_u8(
    width: u32,
    height: u32,
    channels: usize,
    pixels: &[u8],
    orientation: Orientation,
) -> Result<(u32, u32, Vec<u8>)> {
    if width == 0
        || height == 0
        || channels == 0
        || pixels.len() as u64 != u64::from(width) * u64::from(height) * channels as u64
    {
        return Err(Error::InvalidArgument(format!(
            "{} bytes are no {width}x{height} picture of {channels} channels",
            pixels.len()
        )));
    }
    let (shown_width, shown_height) = orientation.displayed(width, height);
    let shown = (shown_width, shown_height);
    let steps = Steps::new(orientation, width as usize, height as usize);
    let samples = match channels {
        1 => gather_pixels::<1>(pixels, &steps, shown),
        2 => gather_pixels::<2>(pixels, &steps, shown),
        3 => gather_pixels::<3>(pixels, &steps, shown),
        4 => gather_pixels::<4>(pixels, &steps, shown),
        _ => gather(
            pixels,
            (width as usize, channels),
            shown,
            orientation.source(width as usize, height as usize),
        ),
    };
    Ok((shown_width, shown_height, samples))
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

    /// Applies an EXIF orientation value (1 to 8, as in the `Orientation` tag); other values leave the image as it is.
    pub fn apply_exif_orientation(&self, value: u16) -> Self {
        Orientation::from_exif(value).map_or_else(|| self.clone(), |o| self.apply_orientation(o))
    }

    /// Turns an image stored with an EXIF orientation into how it should be displayed.
    pub fn apply_orientation(&self, orientation: Orientation) -> Self {
        let (width, height) = orientation.displayed(self.width(), self.height());
        remap(
            self,
            width,
            height,
            orientation.source(self.width() as usize, self.height() as usize),
        )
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
