//! What a raw decoder hands to the developing stage: the sensor samples as stored (after the linearization table) and
//! everything the file says about levels, colour and geometry. Layout and field meaning follow the DNG specification;
//! decoders of other container formats fill the same fields.

use super::opcodes::Opcode;

/// The repeating colour filter pattern; origin is the top-left corner of the active area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cfa {
    pub rows: usize,
    pub cols: usize,
    /// Plane colour codes in row order: 0 red, 1 green, 2 blue, 3 cyan, 4 magenta, 5 yellow, 6 white (DNG `CFAPlaneColor`).
    pub pattern: Vec<u8>,
}

impl Cfa {
    pub fn colour_at(&self, x: usize, y: usize) -> u8 {
        self.pattern[(y % self.rows) * self.cols + x % self.cols]
    }

    /// True when only red, green and blue filters are present.
    pub fn is_rgb(&self) -> bool {
        self.pattern.iter().all(|&c| c <= 2)
    }
}

/// Colour calibration of one illuminant (DNG `ColorMatrix`, `ForwardMatrix` and `CameraCalibration` tags).
#[derive(Debug, Clone, PartialEq)]
pub struct Calibration {
    /// EXIF `LightSource` code of the illuminant (21 = D65, 17 = Standard A, ...).
    pub illuminant: u16,
    /// XYZ (D50) to camera native space, `planes * 3` values in row order.
    pub color_matrix: Vec<f64>,
    /// Camera native space to XYZ (D50), `3 * planes` values, when the profile has one.
    pub forward_matrix: Option<Vec<f64>>,
    /// Reference camera to this camera, `planes * planes` values, when present.
    pub camera_calibration: Option<Vec<f64>>,
}

/// Decoded sensor data with the description needed to develop it.
#[derive(Debug, Clone, PartialEq)]
pub struct RawMosaic {
    pub make: String,
    pub model: String,
    pub width: u32,
    pub height: u32,
    /// Samples per pixel: 1 for a mosaic or monochrome sensor, 3 for demosaiced (`LinearRaw`) data.
    pub planes: usize,
    pub bits: u8,
    /// `width * height * planes` samples in row order, interleaved by plane.
    pub samples: Vec<u16>,
    pub cfa: Option<Cfa>,
    /// Active (unmasked) area as top, left, bottom, right.
    pub active_area: [u32; 4],
    /// Final image rectangle inside the active area as x, y, width, height (`DefaultCropOrigin` and `DefaultCropSize`).
    pub crop: [u32; 4],
    /// Rows and columns of the `black` pattern.
    pub black_repeat: [usize; 2],
    /// Black level per pattern position and plane (row, column, plane order).
    pub black: Vec<f64>,
    /// Per column and per row corrections of the black level, relative to the active area.
    pub black_delta_h: Vec<f64>,
    pub black_delta_v: Vec<f64>,
    /// Saturation level per plane.
    pub white: Vec<f64>,
    pub calibrations: Vec<Calibration>,
    pub analog_balance: Vec<f64>,
    pub as_shot_neutral: Vec<f64>,
    pub as_shot_white_xy: Option<[f64; 2]>,
    /// White balanced camera RGB to linear sRGB estimated from the file's embedded JPEG, for maker formats whose
    /// files carry no colour matrix (`calibrations` empty).
    pub preview_matrix: Option<[[f64; 3]; 3]>,
    /// Embedded JPEG renderings `preview_matrix` is estimated from on first use when the file sets none.
    pub(super) previews: Previews,
    /// Arrangement of the photosites the stored samples come from.
    pub layout: SensorLayout,
    /// DNG `OpcodeList1` bad pixel fixes, run on the stored samples when developing.
    pub opcode_list1: Vec<Opcode>,
    /// DNG `OpcodeList2`: value changes on the raw planes after levels (active area coordinates).
    pub opcode_list2: Vec<Opcode>,
    /// DNG `OpcodeList3`: value changes on the demosaiced picture.
    pub opcode_list3: Vec<Opcode>,
    /// EXIF orientation of the main image (1 when absent).
    pub orientation: u16,
    /// Horizontal and vertical factors the developed picture is scaled by (DNG `DefaultScale`, non-square pixels).
    pub default_scale: [f64; 2],
}

/// How the stored samples sit on the sensor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SensorLayout {
    /// Rows and columns of the stored picture are rows and columns of the sensor.
    #[default]
    Rectangular,
    /// Fujifilm `SuperCCD`: photosites on a grid turned by 45 degrees; with `interleaved`, two sensor rows share each
    /// stored row of the active area sample by sample. `cfa` describes the stored samples.
    Diagonal { interleaved: bool },
}

/// Candidate previews in the order worth trying and the estimate from the first that fits, computed once.
#[derive(Debug, Clone, Default)]
pub(super) struct Previews {
    pub jpegs: Vec<Vec<u8>>,
    /// Bounds on decoding a preview, those the file itself was decoded with.
    pub limits: crate::Limits,
    pub estimate: crate::sync::OnceLock<Option<[[f64; 3]; 3]>>,
}

impl PartialEq for Previews {
    fn eq(&self, other: &Self) -> bool {
        self.jpegs == other.jpegs
    }
}

impl RawMosaic {
    /// White balanced camera RGB to linear sRGB for a maker file without colour calibrations: `preview_matrix` when
    /// the file sets one, else the estimate from the embedded JPEG (computed on the first call).
    pub fn colour_from_preview(&self) -> Option<[[f64; 3]; 3]> {
        self.preview_matrix.or_else(|| {
            *self.previews.estimate.get_or_init(|| {
                let proxy = match self.layout {
                    SensorLayout::Rectangular => None,
                    SensorLayout::Diagonal { interleaved } => Some(super::superccd::colour_proxy(self, interleaved)?),
                };
                let target = proxy.as_ref().unwrap_or(self);
                self.previews
                    .jpegs
                    .iter()
                    .find_map(|jpeg| super::preview_fit::estimate(target, jpeg, self.previews.limits))
            })
        })
    }

    /// Everything but the samples, opcode lists and previews.
    pub(super) fn clone_header(&self) -> Self {
        Self {
            make: self.make.clone(),
            model: self.model.clone(),
            width: self.width,
            height: self.height,
            planes: self.planes,
            bits: self.bits,
            samples: Vec::new(),
            cfa: self.cfa.clone(),
            active_area: self.active_area,
            crop: self.crop,
            black_repeat: self.black_repeat,
            black: self.black.clone(),
            black_delta_h: self.black_delta_h.clone(),
            black_delta_v: self.black_delta_v.clone(),
            white: self.white.clone(),
            calibrations: self.calibrations.clone(),
            analog_balance: self.analog_balance.clone(),
            as_shot_neutral: self.as_shot_neutral.clone(),
            as_shot_white_xy: self.as_shot_white_xy,
            preview_matrix: self.preview_matrix,
            previews: Previews::default(),
            layout: self.layout,
            opcode_list1: Vec::new(),
            opcode_list2: Vec::new(),
            opcode_list3: Vec::new(),
            orientation: self.orientation,
            default_scale: self.default_scale,
        }
    }

    /// The black level of the sample at `(x, y)` of the stored image (active area origin applied) in plane `plane`.
    pub(super) fn black_at(&self, x: usize, y: usize, plane: usize) -> f64 {
        let [rows, cols] = self.black_repeat;
        let [top, left, ..] = self.active_area;
        let (ax, ay) = (x.saturating_sub(left as usize), y.saturating_sub(top as usize));
        let base = self
            .black
            .get(((ay % rows) * cols + ax % cols) * self.planes + plane)
            .copied()
            .unwrap_or(0.0);
        base + self.black_delta_h.get(ax).copied().unwrap_or(0.0) + self.black_delta_v.get(ay).copied().unwrap_or(0.0)
    }
}
