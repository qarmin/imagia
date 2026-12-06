//! Display of monochrome frames as 8-bit gray: the Modality LUT (rescale or table), then the VOI LUT (a table of
//! PS3.3 C.11.2.1.1 or the window functions of C.11.2.1.2: LINEAR, LINEAR_EXACT, SIGMOID), then MONOCHROME1 inversion.

use super::Photometric;
use crate::{ColorType, Error, Image, Result};

/// Rescale Slope (0028,1053) and Rescale Intercept (0028,1052).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rescale {
    pub slope: f64,
    pub intercept: f64,
}

impl Rescale {
    pub const IDENTITY: Self = Self {
        slope: 1.0,
        intercept: 0.0,
    };
}

impl Default for Rescale {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// VOI LUT Function (0028,1056).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiFunction {
    #[default]
    Linear,
    LinearExact,
    Sigmoid,
}

impl VoiFunction {
    /// `None` for values the standard does not define.
    pub fn from_dicom(value: &str) -> Option<Self> {
        match value.trim_end_matches(['\0', ' ']) {
            "LINEAR" | "" => Some(Self::Linear),
            "LINEAR_EXACT" => Some(Self::LinearExact),
            "SIGMOID" => Some(Self::Sigmoid),
            _ => None,
        }
    }
}

/// Window Center (0028,1050) and Window Width (0028,1051) in rescaled units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub center: f64,
    pub width: f64,
    pub function: VoiFunction,
}

impl Window {
    /// A LINEAR_EXACT window mapping `min` to black and `max` to white, for frames without a stored window.
    pub fn from_range(min: f64, max: f64) -> Self {
        Self {
            center: f64::midpoint(min, max),
            width: (max - min).max(f64::MIN_POSITIVE),
            function: VoiFunction::LinearExact,
        }
    }

    /// The output in 0..=1 for a rescaled value.
    fn apply(self, x: f64) -> f64 {
        let (c, w) = (self.center, self.width);
        match self.function {
            VoiFunction::Linear => {
                let below = c - 0.5 - (w - 1.0) / 2.0;
                let above = c - 0.5 + (w - 1.0) / 2.0;
                if x <= below {
                    0.0
                } else if x > above {
                    1.0
                } else {
                    (x - (c - 0.5)) / (w - 1.0) + 0.5
                }
            }
            VoiFunction::LinearExact => ((x - c) / w + 0.5).clamp(0.0, 1.0),
            VoiFunction::Sigmoid => 1.0 / (1.0 + (-4.0 * (x - c) / w).exp()),
        }
    }

    fn validate(self) -> Result<()> {
        let min = if self.function == VoiFunction::Linear { 1.0 } else { 0.0 };
        if self.width.is_finite() && self.center.is_finite() && self.width >= min && self.width > 0.0 {
            Ok(())
        } else {
            Err(Error::InvalidArgument(format!(
                "window width {} for {:?}",
                self.width, self.function
            )))
        }
    }
}

/// An item of the Modality LUT Sequence (0028,3000) or VOI LUT Sequence (0028,3010): LUT Descriptor (entries, first
/// mapped value, bits per entry) and LUT Data. Values below the first mapped one take the first entry, values past
/// the table the last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lut {
    pub first: i32,
    pub bits: u8,
    pub data: Vec<u16>,
}

/// The VOI LUT stage.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Voi {
    /// The frame's own rescaled minimum and maximum, LINEAR_EXACT.
    #[default]
    Auto,
    Window(Window),
    Lut(Lut),
}

/// The Modality LUT stage: stored values to output units (Hounsfield units for CT).
#[derive(Debug, Clone, PartialEq)]
pub enum Modality {
    Rescale(Rescale),
    Lut(Lut),
}

impl Default for Modality {
    fn default() -> Self {
        Self::Rescale(Rescale::IDENTITY)
    }
}

impl Lut {
    fn validate(&self, what: &str) -> Result<()> {
        if self.data.is_empty() || !(1..=16).contains(&self.bits) {
            return Err(Error::InvalidArgument(format!(
                "empty {what} or its bits outside 1..=16"
            )));
        }
        Ok(())
    }

    fn lookup(&self, x: f64) -> u16 {
        let index = (x.round() - f64::from(self.first)).clamp(0.0, (self.data.len() - 1) as f64) as usize;
        self.data[index]
    }
}

/// How a decoded frame's samples are read and shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// Pixel Representation (0028,0103) is 1: samples are two's complement in the image's bit depth.
    pub signed: bool,
    pub modality: Modality,
    pub voi: Voi,
    /// MONOCHROME1 is inverted after windowing; other values are not.
    pub photometric: Photometric,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            signed: false,
            modality: Modality::default(),
            voi: Voi::Auto,
            photometric: Photometric::Monochrome2,
        }
    }
}

/// A gray frame from `decode_frame` as an 8-bit image for display.
pub fn to_8bit(image: &Image, display: &Display) -> Result<Image> {
    if image.color() != ColorType::Gray {
        return Err(Error::InvalidArgument("windowing needs a one-sample frame".into()));
    }
    let bits = u32::from(image.bits());
    match &display.modality {
        Modality::Rescale(r) if !r.slope.is_finite() || !r.intercept.is_finite() => {
            return Err(Error::InvalidArgument(
                "rescale slope or intercept is not finite".into(),
            ));
        }
        Modality::Lut(lut) => lut.validate("Modality LUT")?,
        Modality::Rescale(_) => {}
    }
    let rescaled = |s: u16| {
        let raw = if display.signed && bits < 16 && s >> (bits - 1) & 1 == 1 {
            i32::from(s) - (1 << bits)
        } else if display.signed && bits == 16 {
            i32::from(s as i16)
        } else {
            i32::from(s)
        };
        match &display.modality {
            Modality::Rescale(r) => f64::from(raw) * r.slope + r.intercept,
            Modality::Lut(lut) => f64::from(lut.lookup(f64::from(raw))),
        }
    };
    let samples = image.samples_u16();
    let voi: Box<dyn Fn(f64) -> f64> = match &display.voi {
        Voi::Lut(lut) => {
            lut.validate("VOI LUT")?;
            let top = f64::from(crate::max_value(lut.bits));
            Box::new(move |x: f64| (f64::from(lut.lookup(x)) / top).min(1.0))
        }
        voi => {
            let window = match voi {
                Voi::Window(window) => *window,
                _ => {
                    let (min, max) = samples
                        .iter()
                        .map(|&s| rescaled(s))
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
                    Window::from_range(min, max)
                }
            };
            window.validate()?;
            Box::new(move |x| window.apply(x))
        }
    };
    let invert = display.photometric == Photometric::Monochrome1;
    let mut cache = std::collections::HashMap::new();
    let out = samples
        .iter()
        .map(|&s| {
            *cache.entry(s).or_insert_with(|| {
                let y = (voi(rescaled(s)) * 255.0).round() as u16;
                if invert { 255 - y } else { y }
            })
        })
        .collect();
    Image::from_samples(image.width(), image.height(), 8, ColorType::Gray, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(bits: u8, samples: Vec<u16>) -> Image {
        Image::from_samples(samples.len() as u32, 1, bits, ColorType::Gray, samples).unwrap()
    }

    fn linear(center: f64, width: f64) -> Window {
        Window {
            center,
            width,
            function: VoiFunction::Linear,
        }
    }

    #[test]
    fn linear_window_follows_the_standard_formula() {
        // C.11.2.1.2.1 example: center 2048, width 4096 maps 0 to 0 and 4095 to 255
        let image = gray(12, vec![0, 1, 2047, 2048, 4094, 4095]);
        let display = Display {
            voi: Voi::Window(linear(2048.0, 4096.0)),
            ..Display::default()
        };
        let out = to_8bit(&image, &display).unwrap().samples_u16();
        assert_eq!(out, vec![0, 0, 127, 128, 255, 255]);
        let narrow = Display {
            voi: Voi::Window(linear(100.0, 1.0)),
            ..Display::default()
        };
        let out = to_8bit(&gray(12, vec![98, 99, 100, 101]), &narrow)
            .unwrap()
            .samples_u16();
        assert_eq!(out, vec![0, 0, 255, 255]);
    }

    #[test]
    fn signed_ct_with_rescale_and_monochrome1() {
        // -1024 HU air .. 3071 HU bone stored as signed 16-bit with intercept 0; abdomen window 40/400
        let stored: Vec<u16> = [-1024_i16, -160, 40, 240, 3071].iter().map(|&v| v as u16).collect();
        let display = Display {
            signed: true,
            voi: Voi::Window(Window {
                center: 40.0,
                width: 400.0,
                function: VoiFunction::LinearExact,
            }),
            ..Display::default()
        };
        assert_eq!(
            to_8bit(&gray(16, stored), &display).unwrap().samples_u16(),
            vec![0, 0, 128, 255, 255]
        );
        let unsigned_with_intercept: Vec<u16> = [0_u16, 864, 1064, 1264, 4095].to_vec();
        let rescaled = Display {
            signed: false,
            modality: Modality::Rescale(Rescale {
                slope: 1.0,
                intercept: -1024.0,
            }),
            photometric: Photometric::Monochrome1,
            ..display
        };
        assert_eq!(
            to_8bit(&gray(12, unsigned_with_intercept), &rescaled)
                .unwrap()
                .samples_u16(),
            vec![255, 255, 127, 0, 0]
        );
    }

    #[test]
    fn signed_twelve_bit_samples_and_default_window() {
        let stored = vec![0x800, 0xFFF, 0, 0x7FF];
        let display = Display {
            signed: true,
            ..Display::default()
        };
        assert_eq!(
            to_8bit(&gray(12, stored), &display).unwrap().samples_u16(),
            vec![0, 127, 128, 255]
        );
    }

    #[test]
    fn voi_lut_clamps_below_and_above_the_table() {
        let display = Display {
            signed: true,
            voi: Voi::Lut(Lut {
                first: -2,
                bits: 12,
                data: vec![0, 1000, 2000, 4095],
            }),
            ..Display::default()
        };
        let stored: Vec<u16> = [-5_i16, -2, -1, 0, 1, 7].iter().map(|&v| v as u16).collect();
        assert_eq!(
            to_8bit(&gray(16, stored), &display).unwrap().samples_u16(),
            vec![0, 0, 62, 125, 255, 255]
        );
    }

    #[test]
    fn modality_lut_feeds_the_window() {
        let display = Display {
            modality: Modality::Lut(Lut {
                first: 0,
                bits: 16,
                data: vec![100, 200, 300, 400],
            }),
            voi: Voi::Window(Window {
                center: 250.0,
                width: 300.0,
                function: VoiFunction::LinearExact,
            }),
            ..Display::default()
        };
        assert_eq!(
            to_8bit(&gray(8, vec![0, 1, 2, 3, 9]), &display).unwrap().samples_u16(),
            vec![0, 85, 170, 255, 255]
        );
    }

    #[test]
    fn sigmoid_is_half_at_the_center_and_bad_windows_are_refused() {
        let display = Display {
            voi: Voi::Window(Window {
                center: 500.0,
                width: 200.0,
                function: VoiFunction::Sigmoid,
            }),
            ..Display::default()
        };
        assert_eq!(
            to_8bit(&gray(16, vec![500, 0, 1000]), &display).unwrap().samples_u16(),
            vec![128, 0, 255]
        );
        let bad = Display {
            voi: Voi::Window(linear(10.0, 0.5)),
            ..Display::default()
        };
        to_8bit(&gray(16, vec![1]), &bad).unwrap_err();
        let rgb = Image::from_samples(1, 1, 8, ColorType::Rgb, vec![1, 2, 3]).unwrap();
        to_8bit(&rgb, &Display::default()).unwrap_err();
    }
}
