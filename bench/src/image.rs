use anyhow::{Result, ensure};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Photometric {
    Monochrome,
    Rgb,
}

impl Photometric {
    pub fn components(self) -> usize {
        match self {
            Self::Monochrome => 1,
            Self::Rgb => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub width: u16,
    pub height: u16,
    pub bits: u8,
    pub photometric: Photometric,
}

impl Shape {
    pub fn components(self) -> usize {
        self.photometric.components()
    }

    pub fn pixels(self) -> usize {
        usize::from(self.width) * usize::from(self.height)
    }

    pub fn samples(self) -> usize {
        self.pixels() * self.components()
    }

    pub fn bytes_per_sample(self) -> usize {
        if self.bits <= 8 { 1 } else { 2 }
    }

    /// Size of the native (uncompressed) DICOM pixel data: Bits Allocated 8 or 16.
    pub fn native_bytes(self) -> usize {
        self.samples() * self.bytes_per_sample()
    }

    pub fn max_value(self) -> u16 {
        u16::MAX >> (16 - self.bits)
    }
}

/// One frame, samples interleaved by pixel (Planar Configuration 0) in row-major order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub shape: Shape,
    pub samples: Vec<u16>,
}

impl Image {
    pub fn new(shape: Shape, samples: Vec<u16>) -> Result<Self> {
        ensure!(
            samples.len() == shape.samples(),
            "sample count {} != {}",
            samples.len(),
            shape.samples()
        );
        let max = shape.max_value();
        ensure!(samples.iter().all(|&s| s <= max), "sample above {} bits", shape.bits);
        Ok(Self { shape, samples })
    }

    pub fn from_bytes(shape: Shape, bytes: &[u8]) -> Result<Self> {
        let samples = if shape.bits <= 8 {
            bytes.iter().map(|&b| u16::from(b)).collect()
        } else {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| u16::from_le_bytes(p))
                .collect()
        };
        Self::new(shape, samples)
    }

    /// One byte per sample up to 8 bits, two little-endian bytes above.
    pub fn native_bytes(&self) -> Vec<u8> {
        if self.shape.bits <= 8 {
            self.u8_samples()
        } else {
            self.samples.iter().flat_map(|s| s.to_le_bytes()).collect()
        }
    }

    pub fn u8_samples(&self) -> Vec<u8> {
        self.samples.iter().map(|&s| s.to_le_bytes()[0]).collect()
    }

    pub fn planes(&self) -> Vec<Vec<u16>> {
        let c = self.shape.components();
        (0..c)
            .map(|k| self.samples.iter().skip(k).step_by(c).copied().collect())
            .collect()
    }

    pub fn from_planes(shape: Shape, planes: &[Vec<u16>]) -> Result<Self> {
        ensure!(
            planes.len() == shape.components(),
            "{} planes for {:?}",
            planes.len(),
            shape.photometric
        );
        let mut samples = Vec::with_capacity(shape.samples());
        for i in 0..shape.pixels() {
            for plane in planes {
                samples.push(*plane.get(i).ok_or_else(|| anyhow::anyhow!("plane too short"))?);
            }
        }
        Self::new(shape, samples)
    }
}

impl Image {
    pub fn to_imgalifier(&self) -> imgalifier::Image {
        let color = match self.shape.photometric {
            Photometric::Monochrome => imgalifier::ColorType::Gray,
            Photometric::Rgb => imgalifier::ColorType::Rgb,
        };
        let s = self.shape;
        imgalifier::Image::from_samples(
            u32::from(s.width),
            u32::from(s.height),
            s.bits,
            color,
            self.samples.clone(),
        )
        .unwrap_or_else(|e| panic!("bench image is always valid: {e}"))
    }

    pub fn from_imgalifier(image: &imgalifier::Image) -> Result<Self> {
        let photometric = match image.color() {
            imgalifier::ColorType::Gray => Photometric::Monochrome,
            imgalifier::ColorType::Rgb => Photometric::Rgb,
            other => anyhow::bail!("{other:?}"),
        };
        let shape = Shape {
            width: u16::try_from(image.width())?,
            height: u16::try_from(image.height())?,
            bits: image.bits(),
            photometric,
        };
        Self::new(shape, image.samples_u16())
    }
}
