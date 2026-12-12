//! Dequantisation matrices of VarDCT frames: the 17 parameter sets (defaults or coded in the LF global section), expanded to one weight per coefficient and channel.

use super::transform::TransformType;
use crate::codecs::jxl_dec::bitreader::BitReader;
use crate::codecs::jxl_dec::modular::image::decode_stream;
use crate::codecs::jxl_dec::modular::ma::MaConfig;
use crate::codecs::jxl_dec::modular::transform::ChannelInfo;
use crate::{Error, Result};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

/// One transform of each of the 17 matrix classes, in bitstream order.
const SET_LIST: [TransformType; 17] = {
    use TransformType::{
        Afv0, Dct2, Dct4, Dct4x8, Dct8, Dct8x16, Dct8x32, Dct16, Dct16x32, Dct32, Dct32x64, Dct64, Dct64x128, Dct128,
        Dct128x256, Dct256, Hornuss,
    };
    [
        Dct8, Hornuss, Dct2, Dct4, Dct16, Dct32, Dct8x16, Dct8x32, Dct16x32, Dct4x8, Afv0, Dct64, Dct32x64, Dct128,
        Dct64x128, Dct256, Dct128x256,
    ]
};

type Triple<T> = [T; 3];

enum Encoding {
    Hornuss(Triple<[f32; 3]>),
    Dct2(Triple<[f32; 6]>),
    Dct4 {
        params: Triple<[f32; 2]>,
        dct: Triple<Vec<f32>>,
    },
    Dct4x8 {
        params: Triple<[f32; 1]>,
        dct: Triple<Vec<f32>>,
    },
    Afv {
        params: Triple<[f32; 9]>,
        dct: Triple<Vec<f32>>,
        dct4x4: Triple<Vec<f32>>,
    },
    Dct(Triple<Vec<f32>>),
    Raw {
        denominator: f32,
        channels: Triple<Vec<i32>>,
    },
}

const SEQ_A: [f32; 7] = [
    -1.025,
    -0.78,
    -0.65012,
    -0.19041574,
    -0.20819396,
    -0.421064,
    -0.32733846,
];
const SEQ_B: [f32; 7] = [
    -0.30419582,
    -0.36330363,
    -0.3566038,
    -0.34430745,
    -0.33699593,
    -0.30180866,
    -0.27321684,
];
const SEQ_C: [f32; 7] = [-1.2, -1.2, -0.8, -0.7, -0.7, -0.4, -0.5];
const DCT4X8_PARAMS: [[f32; 4]; 3] = [
    [2198.0505, -0.96269625, -0.7619425, -0.65511405],
    [764.36554, -0.926302, -0.967523, -0.2784529],
    [527.10754, -1.4594386, -1.4500821, -1.5843723],
];
const DCT4_PARAMS: [[f32; 4]; 3] = [
    [2200.0, 0.0, 0.0, 0.0],
    [392.0, 0.0, 0.0, 0.0],
    [112.0, -0.25, -0.25, -0.5],
];

fn common_seq(a: f32, b: f32, c: f32) -> Encoding {
    let make = |first: f32, seq: &[f32; 7]| {
        let mut v = vec![first];
        v.extend_from_slice(seq);
        v
    };
    Encoding::Dct([make(a, &SEQ_A), make(b, &SEQ_B), make(c, &SEQ_C)])
}

fn vec3(rows: [&[f32]; 3]) -> Triple<Vec<f32>> {
    rows.map(|r| r.to_vec())
}

fn default_encoding(kind: TransformType) -> Encoding {
    use TransformType::{
        Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8, Dct8x4, Dct8x16, Dct8x32, Dct16, Dct16x8, Dct16x32, Dct32,
        Dct32x8, Dct32x16, Dct32x64, Dct64, Dct64x32, Dct64x128, Dct128, Dct128x64, Dct128x256, Dct256, Dct256x128,
        Hornuss,
    };
    match kind {
        Dct8 => Encoding::Dct(vec3([
            &[3150.0, 0.0, -0.4, -0.4, -0.4, -2.0],
            &[560.0, 0.0, -0.3, -0.3, -0.3, -0.3],
            &[512.0, -2.0, -1.0, 0.0, -1.0, -2.0],
        ])),
        Hornuss => Encoding::Hornuss([[280.0, 3160.0, 3160.0], [60.0, 864.0, 864.0], [18.0, 200.0, 200.0]]),
        Dct2 => Encoding::Dct2([
            [3840.0, 2560.0, 1280.0, 640.0, 480.0, 300.0],
            [960.0, 640.0, 320.0, 180.0, 140.0, 120.0],
            [640.0, 320.0, 128.0, 64.0, 32.0, 16.0],
        ]),
        Dct4 => Encoding::Dct4 {
            params: [[1.0; 2]; 3],
            dct: DCT4_PARAMS.map(|v| v.to_vec()),
        },
        Dct16 => Encoding::Dct(vec3([
            &[
                8996.873,
                -1.3000778,
                -0.4942453,
                -0.43909377,
                -0.6350102,
                -0.9017726,
                -1.6162099,
            ],
            &[
                3191.4836,
                -0.67424583,
                -0.80745816,
                -0.4492584,
                -0.3586544,
                -0.3132239,
                -0.37615025,
            ],
            &[
                1157.504, -2.0531423, -1.4, -0.5068713, -0.4270873, -1.4856834, -4.920914,
            ],
        ])),
        Dct32 => Encoding::Dct(vec3([
            &[15718.408, -1.025, -0.98, -0.9012, -0.4, -0.48819396, -0.421064, -0.27],
            &[
                7305.7637,
                -0.8041958,
                -0.76330364,
                -0.5566038,
                -0.49785304,
                -0.43699592,
                -0.40180868,
                -0.27321684,
            ],
            &[
                3803.5317,
                -3.0607336,
                -2.041327,
                -2.023565,
                -0.54953897,
                -0.4,
                -0.4,
                -0.3,
            ],
        ])),
        Dct8x16 | Dct16x8 => Encoding::Dct(vec3([
            &[7240.7734, -0.7, -0.7, -0.2, -0.2, -0.2, -0.5],
            &[1448.1547, -0.5, -0.5, -0.5, -0.2, -0.2, -0.2],
            &[506.85413, -1.4, -0.2, -0.5, -0.5, -1.5, -3.6],
        ])),
        Dct8x32 | Dct32x8 => Encoding::Dct(vec3([
            &[
                16283.249, -1.7812846, -1.6309059, -1.0382179, -0.85, -0.7, -0.9, -1.2360638,
            ],
            &[5089.1577, -0.3200494, -0.3536285, -0.3034, -0.61, -0.5, -0.5, -0.6],
            &[
                3397.7761,
                -0.32132736,
                -0.3450762,
                -0.7034,
                -0.9,
                -1.0,
                -1.0,
                -1.1754606,
            ],
        ])),
        Dct16x32 | Dct32x16 => Encoding::Dct(vec3([
            &[13844.971, -0.971138, -0.658, -0.42026, -0.22712, -0.2206, -0.226, -0.6],
            &[
                4798.964,
                -0.6112531,
                -0.8377079,
                -0.7901486,
                -0.26927274,
                -0.38272768,
                -0.22924222,
                -0.20719099,
            ],
            &[1807.2369, -1.2, -1.2, -0.7, -0.7, -0.7, -0.4, -0.5],
        ])),
        Dct4x8 | Dct8x4 => Encoding::Dct4x8 {
            params: [[1.0]; 3],
            dct: DCT4X8_PARAMS.map(|v| v.to_vec()),
        },
        Afv0 | Afv1 | Afv2 | Afv3 => Encoding::Afv {
            params: [
                [3072.0, 3072.0, 256.0, 256.0, 256.0, 414.0, 0.0, 0.0, 0.0],
                [1024.0, 1024.0, 50.0, 50.0, 50.0, 58.0, 0.0, 0.0, 0.0],
                [384.0, 384.0, 12.0, 12.0, 12.0, 22.0, -0.25, -0.25, -0.25],
            ],
            dct: DCT4X8_PARAMS.map(|v| v.to_vec()),
            dct4x4: DCT4_PARAMS.map(|v| v.to_vec()),
        },
        Dct64 => common_seq(23966.166, 8380.191, 4493.024),
        Dct32x64 | Dct64x32 => common_seq(15358.898, 5597.3604, 2919.9617),
        Dct128 => common_seq(47932.332, 16760.383, 8986.048),
        Dct64x128 | Dct128x64 => common_seq(30717.797, 11194.721, 5839.9233),
        Dct256 => common_seq(95864.664, 33520.766, 17972.096),
        Dct128x256 | Dct256x128 => common_seq(61435.594, 24209.441, 12979.847),
    }
}

fn read_fixed<const N: usize>(r: &mut BitReader) -> Result<Triple<[f32; N]>> {
    let mut out = [[0f32; N]; 3];
    for v in out.iter_mut().flatten() {
        *v = r.read_f16()?;
    }
    Ok(out)
}

fn read_dct_params(r: &mut BitReader) -> Result<Triple<Vec<f32>>> {
    let count = r.read(4)? as usize + 1;
    let mut params = [vec![0f32; count], vec![0f32; count], vec![0f32; count]];
    for v in params.iter_mut().flatten() {
        *v = r.read_f16()?;
    }
    for p in &mut params {
        p[0] *= 64.0;
    }
    Ok(params)
}

fn read_encoding(
    r: &mut BitReader,
    kind: TransformType,
    tree: Option<&MaConfig>,
    stream_index: u32,
    bit_depth: u32,
) -> Result<Encoding> {
    let mode = r.read(3)?;
    if (1..=5).contains(&mode) && !matches!(kind.dequant_index(), 0 | 1 | 2 | 3 | 9 | 10) {
        return Err(bad("encoding mode not valid for this transform"));
    }
    Ok(match mode {
        0 => default_encoding(kind),
        1 => Encoding::Hornuss(read_fixed(r)?),
        2 => Encoding::Dct2(read_fixed(r)?),
        3 => Encoding::Dct4 {
            params: read_fixed(r)?,
            dct: read_dct_params(r)?,
        },
        4 => Encoding::Dct4x8 {
            params: read_fixed(r)?,
            dct: read_dct_params(r)?,
        },
        5 => {
            let mut params = read_fixed::<9>(r)?;
            for p in &mut params {
                for v in &mut p[..6] {
                    *v *= 64.0;
                }
            }
            Encoding::Afv {
                params,
                dct: read_dct_params(r)?,
                dct4x4: read_dct_params(r)?,
            }
        }
        6 => Encoding::Dct(read_dct_params(r)?),
        7 => {
            let (width, height) = kind.dequant_matrix_size();
            let denominator = r.read_f16()?;
            let infos = vec![ChannelInfo::new(width, height); 3];
            let mut channels = decode_stream(r, tree, infos, stream_index, bit_depth)?.into_iter();
            let mut take = || {
                channels
                    .next()
                    .map(|c| c.data)
                    .ok_or_else(|| bad("raw dequant matrix lacks channels"))
            };
            Encoding::Raw {
                denominator,
                channels: [take()?, take()?, take()?],
            }
        }
        _ => return Err(bad("unknown dequant matrix encoding")),
    })
}

fn interpolate(pos: f32, max: f32, bands: &[f32]) -> f32 {
    if let [only] = bands {
        return *only;
    }
    let scaled = pos * (bands.len() - 1) as f32 / max;
    let index = (scaled as usize).min(bands.len() - 2);
    let frac = scaled - index as f32;
    bands[index] * (bands[index + 1] / bands[index]).powf(frac)
}

fn mult(x: f32) -> f32 {
    if x > 0.0 { 1.0 + x } else { 1.0 / (1.0 - x) }
}

fn dct_quant_weights(params: &[f32], width: usize, height: usize) -> Result<Vec<f32>> {
    let mut bands = Vec::with_capacity(params.len());
    let mut last = params[0];
    bands.push(last);
    for &v in &params[1..] {
        last *= mult(v);
        if last <= 0.0 || !last.is_finite() {
            return Err(bad("dequant band is not positive"));
        }
        bands.push(last);
    }
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 / (width - 1) as f32;
            let dy = y as f32 / (height - 1) as f32;
            let distance = (dx * dx + dy * dy).sqrt();
            out.push(interpolate(distance, std::f32::consts::SQRT_2 + 1e-6, &bands));
        }
    }
    Ok(out)
}

fn hornuss_weights(p: &[f32; 3]) -> Vec<f32> {
    let mut w = vec![p[0]; 64];
    w[0] = 1.0;
    w[1] = p[1];
    w[8] = p[1];
    w[9] = p[2];
    w
}

fn dct2_weights(p: &[f32; 6]) -> Vec<f32> {
    let mut w = vec![0f32; 64];
    w[0] = 1.0;
    for (idx, &val) in p.iter().enumerate() {
        let dim = 1usize << (idx / 2);
        if idx % 2 == 0 {
            for y in 0..dim {
                for x in dim..dim * 2 {
                    w[y * 8 + x] = val;
                    w[x * 8 + y] = val;
                }
            }
        } else {
            for y in dim..dim * 2 {
                for x in dim..dim * 2 {
                    w[y * 8 + x] = val;
                }
            }
        }
    }
    w
}

fn dct4_weights(p: [f32; 2], dct: &[f32]) -> Result<Vec<f32>> {
    let mat = dct_quant_weights(dct, 4, 4)?;
    let mut w = vec![0f32; 64];
    for y in 0..4 {
        for x in 0..4 {
            let v = mat[y * 4 + x];
            w[y * 16 + x * 2] = v;
            w[y * 16 + x * 2 + 1] = v;
            w[(y * 2 + 1) * 8 + x * 2] = v;
            w[(y * 2 + 1) * 8 + x * 2 + 1] = v;
        }
    }
    w[1] /= p[0];
    w[8] /= p[0];
    w[9] /= p[1];
    Ok(w)
}

fn dct4x8_weights(p: [f32; 1], dct: &[f32]) -> Result<Vec<f32>> {
    let mat = dct_quant_weights(dct, 8, 4)?;
    let mut w = Vec::with_capacity(64);
    for row in mat.as_chunks::<8>().0 {
        w.extend_from_slice(row);
        w.extend_from_slice(row);
    }
    w[8] /= p[0];
    Ok(w)
}

fn afv_weights(p: &[f32; 9], dct: &[f32], dct4x4: &[f32]) -> Result<Vec<f32>> {
    const FREQS: [f32; 16] = [
        0.0, 0.0, 0.8517779, 5.3777843, 0.0, 0.0, 4.734748, 5.4492455, 1.659827, 4.0, 7.275749, 10.423227, 2.6629324,
        7.6306577, 8.962389, 12.971662,
    ];
    const FREQ_LO: f32 = FREQS[2];
    const FREQ_HI: f32 = FREQS[15];
    let weights_4x8 = dct_quant_weights(dct, 8, 4)?;
    let weights_4x4 = dct_quant_weights(dct4x4, 4, 4)?;
    let mut bands = [p[5], 0.0, 0.0, 0.0];
    for i in 1..4 {
        bands[i] = bands[i - 1] * mult(p[5 + i]);
    }
    let mut w = vec![0f32; 64];
    for y in 0..4 {
        for x in 0..4 {
            w[16 * y + 2 * x] = match (x, y) {
                (0, 0) => 1.0,
                (0, 1) => p[2],
                (1, 0) => p[3],
                (1, 1) => p[4],
                _ => interpolate(FREQS[y * 4 + x] - FREQ_LO, FREQ_HI - FREQ_LO + 1e-6, &bands),
            };
        }
    }
    for y in 0..4 {
        for x in 0..8 {
            w[16 * y + 8 + x] = if x == 0 && y == 0 { p[0] } else { weights_4x8[y * 8 + x] };
        }
        for x in 0..4 {
            w[16 * y + 2 * x + 1] = if x == 0 && y == 0 { p[1] } else { weights_4x4[y * 4 + x] };
        }
    }
    Ok(w)
}

fn into_matrix(kind: TransformType, encoding: Encoding) -> Result<Triple<Vec<f32>>> {
    let (width, height) = kind.dequant_matrix_size();
    let mut need_recip = true;
    let mut weights: Triple<Vec<f32>> = match encoding {
        Encoding::Dct(p) => [
            dct_quant_weights(&p[0], width, height)?,
            dct_quant_weights(&p[1], width, height)?,
            dct_quant_weights(&p[2], width, height)?,
        ],
        Encoding::Hornuss(p) => p.map(|p| hornuss_weights(&p)),
        Encoding::Dct2(p) => p.map(|p| dct2_weights(&p)),
        Encoding::Dct4 { params, dct } => [
            dct4_weights(params[0], &dct[0])?,
            dct4_weights(params[1], &dct[1])?,
            dct4_weights(params[2], &dct[2])?,
        ],
        Encoding::Dct4x8 { params, dct } => [
            dct4x8_weights(params[0], &dct[0])?,
            dct4x8_weights(params[1], &dct[1])?,
            dct4x8_weights(params[2], &dct[2])?,
        ],
        Encoding::Afv { params, dct, dct4x4 } => [
            afv_weights(&params[0], &dct[0], &dct4x4[0])?,
            afv_weights(&params[1], &dct[1], &dct4x4[1])?,
            afv_weights(&params[2], &dct[2], &dct4x4[2])?,
        ],
        Encoding::Raw { denominator, channels } => {
            need_recip = false;
            channels.map(|c| c.iter().map(|&v| v as f32 * denominator).collect())
        }
    };
    if need_recip {
        for w in weights.iter_mut().flatten() {
            *w = 1.0 / *w;
        }
    }
    for w in weights.iter().flatten() {
        if !(*w > 0.0 && *w < 1e8) {
            return Err(bad("dequant matrix element is out of range"));
        }
    }
    for w in &weights {
        if w.len() != width * height {
            return Err(bad("dequant matrix has the wrong size"));
        }
    }
    Ok(weights)
}

/// All dequantisation matrices of a frame.
pub(crate) struct DequantMatrices(std::sync::Arc<MatrixData>);

struct MatrixData {
    matrices: Vec<Triple<Vec<f32>>>,
    transposed: Vec<Triple<Vec<f32>>>,
}

static DEFAULT_MATRICES: std::sync::OnceLock<std::sync::Arc<MatrixData>> = std::sync::OnceLock::new();

impl DequantMatrices {
    /// The built-in matrices (all-default flag set).
    pub(crate) fn defaults() -> Result<Self> {
        if let Some(data) = DEFAULT_MATRICES.get() {
            return Ok(Self(data.clone()));
        }
        let built = Self::build(SET_LIST.iter().map(|&k| default_encoding(k)).collect())?;
        Ok(Self(DEFAULT_MATRICES.get_or_init(|| built.0).clone()))
    }

    /// Reads the set from the LF global section; `first_stream_index` is `1 + 3 * num_lf_groups`.
    pub(crate) fn read(
        r: &mut BitReader,
        tree: Option<&MaConfig>,
        first_stream_index: u32,
        bit_depth: u32,
    ) -> Result<Self> {
        if r.read_bool()? {
            return Self::defaults();
        }
        let mut encodings = Vec::with_capacity(SET_LIST.len());
        for (i, &kind) in SET_LIST.iter().enumerate() {
            encodings.push(read_encoding(r, kind, tree, first_stream_index + i as u32, bit_depth)?);
        }
        Self::build(encodings)
    }

    fn build(encodings: Vec<Encoding>) -> Result<Self> {
        let mut matrices = Vec::with_capacity(encodings.len());
        for (&kind, encoding) in SET_LIST.iter().zip(encodings) {
            matrices.push(into_matrix(kind, encoding)?);
        }
        let transposed = matrices
            .iter()
            .zip(SET_LIST)
            .map(|(m, kind)| {
                let (width, height) = kind.dequant_matrix_size();
                m.clone().map(|plane| {
                    let mut out = vec![0f32; plane.len()];
                    for (i, v) in out.iter_mut().enumerate() {
                        *v = plane[(i % height) * width + i / height];
                    }
                    out
                })
            })
            .collect();
        Ok(Self(std::sync::Arc::new(MatrixData { matrices, transposed })))
    }

    /// Weights in raster order of the block as stored (width `dequant_matrix_size().0`).
    pub(crate) fn get(&self, channel: usize, kind: TransformType) -> &[f32] {
        &self.0.matrices[kind.dequant_index()][channel]
    }

    pub(crate) fn get_transposed(&self, channel: usize, kind: TransformType) -> &[f32] {
        &self.0.transposed[kind.dequant_index()][channel]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matrices_build_and_are_positive() {
        let set = DequantMatrices::defaults().unwrap();
        for kind in SET_LIST {
            let (w, h) = kind.dequant_matrix_size();
            for c in 0..3 {
                let m = set.get(c, kind);
                assert_eq!(m.len(), w * h);
                assert!(m.iter().all(|&v| v > 0.0 && v.is_finite()));
                assert_eq!(set.get_transposed(c, kind).len(), w * h);
            }
        }
    }

    #[test]
    fn dct8_dc_weight_is_the_reciprocal_of_the_first_band() {
        let set = DequantMatrices::defaults().unwrap();
        assert!((set.get(0, TransformType::Dct8)[0] - 1.0 / 3150.0).abs() < 1e-9);
        assert!((set.get(1, TransformType::Dct8)[0] - 1.0 / 560.0).abs() < 1e-9);
    }

    #[test]
    fn transposed_matrix_swaps_axes() {
        let set = DequantMatrices::defaults().unwrap();
        let kind = TransformType::Dct16x8;
        let (w, h) = kind.dequant_matrix_size();
        let m = set.get(0, kind);
        let t = set.get_transposed(0, kind);
        assert_eq!((w, h), (16, 8));
        for y in 0..h {
            for x in 0..w {
                assert_eq!(t[x * h + y], m[y * w + x]);
            }
        }
    }

    #[test]
    fn all_default_flag_reads_the_defaults() {
        let mut r = BitReader::new(&[1]);
        DequantMatrices::read(&mut r, None, 1, 8).unwrap();
    }

    #[test]
    fn hornuss_layout() {
        let w = hornuss_weights(&[2.0, 3.0, 4.0]);
        assert_eq!((w[0], w[1], w[8], w[9], w[10]), (1.0, 3.0, 3.0, 4.0, 2.0));
    }
}
