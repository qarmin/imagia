#[cfg(any(test, feature = "fuzzing"))]
use crate::codecs::heif::image::ColorInfo;
use crate::codecs::heif::image::{ChromaFormat, RgbaImage, RgbaImage16, YuvImage};

#[derive(Clone, Copy)]
struct Matrix {
    kr: f32,
    kb: f32,
}

/// Chromaticities (R, G, B, white point as CIE xy) of the ISO 23091-2 colour primaries that matter for photos.
fn primaries_xy(code: u16) -> Option<[(f64, f64); 4]> {
    const D65: (f64, f64) = (0.3127, 0.3290);
    Some(match code {
        1 => [(0.640, 0.330), (0.300, 0.600), (0.150, 0.060), D65],
        4 => [(0.670, 0.330), (0.210, 0.710), (0.140, 0.080), (0.310, 0.316)],
        5 => [(0.640, 0.330), (0.290, 0.600), (0.150, 0.060), D65],
        6 | 7 => [(0.630, 0.340), (0.310, 0.595), (0.155, 0.070), D65],
        8 => [(0.681, 0.319), (0.243, 0.692), (0.145, 0.049), (0.310, 0.316)],
        9 => [(0.708, 0.292), (0.170, 0.797), (0.131, 0.046), D65],
        11 => [(0.680, 0.320), (0.265, 0.690), (0.150, 0.060), (0.314, 0.351)],
        12 => [(0.680, 0.320), (0.265, 0.690), (0.150, 0.060), D65],
        22 => [(0.630, 0.340), (0.295, 0.605), (0.155, 0.077), D65],
        _ => return None,
    })
}

/// Luma coefficients (Kr, Kb) derived from the primaries: the Y row of the RGB to XYZ matrix.
fn derived_coefficients(primaries: u16) -> Option<Matrix> {
    let [(xr, yr), (xg, yg), (xb, yb), (xw, yw)] = primaries_xy(primaries)?;
    // Solve [xr/yr xg/yg xb/yb; 1 1 1; zr/yr zg/yg zb/yb] * S = white (X, 1, Z); S are the luminance weights.
    let col = |x: f64, y: f64| [x / y, 1.0, (1.0 - x - y) / y];
    let (r, g, b) = (col(xr, yr), col(xg, yg), col(xb, yb));
    let w = [xw / yw, 1.0, (1.0 - xw - yw) / yw];
    let det = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        a[0] * (b[1] * c[2] - b[2] * c[1]) - b[0] * (a[1] * c[2] - a[2] * c[1]) + c[0] * (a[1] * b[2] - a[2] * b[1])
    };
    let d = det(r, g, b);
    if d.abs() < 1e-9 {
        return None;
    }
    Some(Matrix {
        kr: (det(w, g, b) / d) as f32,
        kb: (det(r, g, w) / d) as f32,
    })
}

/// Matrix coefficients per ISO 23091-2; `None` means identity (GBR). Unspecified falls back to BT.601 like libheif.
fn matrix_for(mc: u16, primaries: u16) -> Option<Matrix> {
    match mc {
        0 => None,
        1 => Some(Matrix { kr: 0.2126, kb: 0.0722 }),
        4 => Some(Matrix { kr: 0.30, kb: 0.11 }),
        7 => Some(Matrix { kr: 0.212, kb: 0.087 }),
        9 | 10 => Some(Matrix { kr: 0.2627, kb: 0.0593 }),
        12 => Some(derived_coefficients(primaries).unwrap_or(Matrix { kr: 0.299, kb: 0.114 })),
        _ => Some(Matrix { kr: 0.299, kb: 0.114 }),
    }
}

/// YCgCo-Ro (matrix 16) from the integer lifting steps; `y`, `cg` and `co` are raw samples of `bit_depth` bits.
fn ycgco_ro(bit_depth: u8, y: u16, cg: u16, co: u16) -> (f32, f32, f32) {
    let d = i32::from(bit_depth);
    let mid = 1i32 << (d - 1);
    let (y, cg, co) = (i32::from(y), i32::from(cg) - mid, i32::from(co) - mid);
    let t = y - (cg >> 1);
    let g = cg + t;
    let b = t - (co >> 1);
    let r = b + co;
    let scale = 1.0 / ((1u32 << (d - 2).max(0)) - 1).max(1) as f32;
    (r as f32 * scale, g as f32 * scale, b as f32 * scale)
}

fn pq_eotf(e: f32) -> f32 {
    const M1: f32 = 0.159_301_76;
    const M2: f32 = 78.84375;
    const C1: f32 = 0.835_937_5;
    const C2: f32 = 18.851_562;
    const C3: f32 = 18.6875;
    let p = e.clamp(0.0, 1.0).powf(1.0 / M2);
    ((p - C1).max(0.0) / (C2 - C3 * p)).powf(1.0 / M1)
}

fn pq_oetf(y: f32) -> f32 {
    const M1: f32 = 0.159_301_76;
    const M2: f32 = 78.84375;
    const C1: f32 = 0.835_937_5;
    const C2: f32 = 18.851_562;
    const C3: f32 = 18.6875;
    let p = y.clamp(0.0, 1.0).powf(M1);
    ((C1 + C2 * p) / (1.0 + C3 * p)).powf(M2)
}

/// ICtCp with the PQ transfer (BT.2100) to PQ encoded RGB in BT.2020 primaries; `i` is 0..1, `ct` and `cp` centred.
fn ictcp_pq_to_rgb(i: f32, ct: f32, cp: f32) -> (f32, f32, f32) {
    let lp = i + 0.008_609_037 * ct + 0.111_029_625 * cp;
    let mp = i - 0.008_609_037 * ct - 0.111_029_625 * cp;
    let sp = i + 0.560_031_3 * ct - 0.320_627_17 * cp;
    let (l, m, s) = (pq_eotf(lp), pq_eotf(mp), pq_eotf(sp));
    let r = 3.436_606_7 * l - 2.506_452_1 * m + 0.069_845_42 * s;
    let g = -0.791_329_56 * l + 1.983_600_5 * m - 0.192_270_9 * s;
    let b = -0.025_949_9 * l - 0.098_913_71 * m + 1.124_863_6 * s;
    (pq_oetf(r), pq_oetf(g), pq_oetf(b))
}

fn hlg_inverse_oetf(e: f32) -> f32 {
    const A: f32 = 0.178_832_77;
    const B: f32 = 0.284_668_92;
    const C: f32 = 0.559_910_7;
    let e = e.clamp(0.0, 1.0);
    if e <= 0.5 {
        e * e / 3.0
    } else {
        (((e - C) / A).exp() + B) / 12.0
    }
}

fn hlg_oetf(y: f32) -> f32 {
    const A: f32 = 0.178_832_77;
    const B: f32 = 0.284_668_92;
    const C: f32 = 0.559_910_7;
    let y = y.clamp(0.0, 1.0);
    if y <= 1.0 / 12.0 {
        (3.0 * y).sqrt()
    } else {
        A * (12.0 * y - B).ln() + C
    }
}

/// ICtCp with the HLG transfer (BT.2100) to HLG encoded BT.2020 RGB, without any OOTF.
fn ictcp_hlg_to_rgb(i: f32, ct: f32, cp: f32) -> (f32, f32, f32) {
    let lp = i + 0.015_718_58 * ct + 0.209_581_07 * cp;
    let mp = i - 0.015_718_58 * ct - 0.209_581_07 * cp;
    let sp = i + 1.021_271_1 * ct - 0.605_274_5 * cp;
    let (l, m, s) = (hlg_inverse_oetf(lp), hlg_inverse_oetf(mp), hlg_inverse_oetf(sp));
    let r = 3.436_606_7 * l - 2.506_452_1 * m + 0.069_845_42 * s;
    let g = -0.791_329_56 * l + 1.983_600_5 * m - 0.192_270_9 * s;
    let b = -0.025_949_9 * l - 0.098_913_71 * m + 1.124_863_6 * s;
    (hlg_oetf(r), hlg_oetf(g), hlg_oetf(b))
}

fn ictcp_to_rgb(transfer: u16, i: f32, ct: f32, cp: f32) -> (f32, f32, f32) {
    if transfer == 18 {
        ictcp_hlg_to_rgb(i, ct, cp)
    } else {
        ictcp_pq_to_rgb(i, ct, cp)
    }
}

fn is_ictcp(color: &crate::codecs::heif::image::ColorInfo) -> bool {
    color.matrix == 14 && matches!(color.transfer, 16 | 18)
}

struct MatrixRow {
    kr: f32,
    kb: f32,
    y_off: f32,
    y_scale: f32,
}

fn to8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline(always)]
fn matrix_row_body(k: &MatrixRow, luma_row: &[u16], cb_row: &[f32], cr_row: &[f32], row: &mut [u8]) {
    let kg = 1.0 - k.kr - k.kb;
    let (cr_k, cb_k) = (2.0 * (1.0 - k.kr), 2.0 * (1.0 - k.kb));
    let it = row
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(luma_row)
        .zip(cb_row.iter().zip(cr_row));
    for ((px, &luma), (&cb, &cr)) in it {
        let l = (f32::from(luma) - k.y_off) * k.y_scale;
        let r = l + cr_k * cr;
        let b = l + cb_k * cb;
        let g = (l - k.kr * r - k.kb * b) / kg;
        let [pr, pg, pb, _] = px;
        *pr = to8(r);
        *pg = to8(g);
        *pb = to8(b);
    }
}

/// Eight pixels per step with the same operation order as [`matrix_row_body`] (no fused operations), so the bytes match.
///
/// # Safety
///
/// The CPU must support AVX2.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn matrix_row_avx2(k: &MatrixRow, luma_row: &[u16], cb_row: &[f32], cr_row: &[f32], row: &mut [u8]) {
    use core::arch::x86_64::{
        __m128i, __m256i, _mm_loadu_si128, _mm256_add_epi32, _mm256_add_ps, _mm256_and_si256, _mm256_cvtepi32_ps,
        _mm256_cvtepu16_epi32, _mm256_cvttps_epi32, _mm256_div_ps, _mm256_loadu_ps, _mm256_loadu_si256, _mm256_max_ps,
        _mm256_min_ps, _mm256_mul_ps, _mm256_or_si256, _mm256_set1_epi32, _mm256_set1_ps, _mm256_setzero_ps,
        _mm256_slli_epi32, _mm256_storeu_si256, _mm256_sub_ps,
    };

    let n = luma_row.len().min(cb_row.len()).min(cr_row.len()).min(row.len() / 4);
    let full = n / 8 * 8;
    let kg = 1.0 - k.kr - k.kb;
    let (y_off, y_scale) = (_mm256_set1_ps(k.y_off), _mm256_set1_ps(k.y_scale));
    let (cr_k, cb_k) = (_mm256_set1_ps(2.0 * (1.0 - k.kr)), _mm256_set1_ps(2.0 * (1.0 - k.kb)));
    let (kr, kb, kg) = (_mm256_set1_ps(k.kr), _mm256_set1_ps(k.kb), _mm256_set1_ps(kg));
    let (zero, one) = (_mm256_setzero_ps(), _mm256_set1_ps(1.0));
    let (scale, half) = (_mm256_set1_ps(255.0), _mm256_set1_ps(0.5));
    let to8 = |v: core::arch::x86_64::__m256| {
        _mm256_cvttps_epi32(_mm256_add_ps(
            _mm256_mul_ps(_mm256_min_ps(_mm256_max_ps(v, zero), one), scale),
            half,
        ))
    };
    let colour_mask = _mm256_set1_epi32(0x00ff_ffff);
    for i in (0..full).step_by(8) {
        let (Some(luma), Some(cb), Some(cr), Some(out)) = (
            luma_row.get(i..i + 8),
            cb_row.get(i..i + 8),
            cr_row.get(i..i + 8),
            row.get_mut(i * 4..i * 4 + 32),
        ) else {
            break;
        };
        // SAFETY: every slice above holds the 8 elements read or written here.
        unsafe {
            let luma = _mm256_cvtepi32_ps(_mm256_cvtepu16_epi32(_mm_loadu_si128(luma.as_ptr().cast::<__m128i>())));
            let l = _mm256_mul_ps(_mm256_sub_ps(luma, y_off), y_scale);
            let cr = _mm256_loadu_ps(cr.as_ptr());
            let cb = _mm256_loadu_ps(cb.as_ptr());
            let r = _mm256_add_ps(l, _mm256_mul_ps(cr_k, cr));
            let b = _mm256_add_ps(l, _mm256_mul_ps(cb_k, cb));
            let g = _mm256_div_ps(
                _mm256_sub_ps(_mm256_sub_ps(l, _mm256_mul_ps(kr, r)), _mm256_mul_ps(kb, b)),
                kg,
            );
            let colour = _mm256_or_si256(
                _mm256_or_si256(to8(r), _mm256_slli_epi32::<8>(to8(g))),
                _mm256_slli_epi32::<16>(to8(b)),
            );
            let existing = _mm256_loadu_si256(out.as_ptr().cast::<__m256i>());
            let alpha = _mm256_and_si256(existing, _mm256_set1_epi32(!0x00ff_ffff));
            let merged = _mm256_add_epi32(_mm256_and_si256(colour, colour_mask), alpha);
            _mm256_storeu_si256(out.as_mut_ptr().cast::<__m256i>(), merged);
        }
    }
    if let (Some(luma), Some(cb), Some(cr), Some(out)) = (
        luma_row.get(full..n),
        cb_row.get(full..n),
        cr_row.get(full..n),
        row.get_mut(full * 4..n * 4),
    ) {
        matrix_row_body(k, luma, cb, cr, out);
    }
}

/// Same arithmetic as the scalar code (no fused operations), so the AVX2 build gives identical bytes.
fn matrix_row(k: &MatrixRow, luma_row: &[u16], cb_row: &[f32], cr_row: &[f32], row: &mut [u8]) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 support was just detected.
        unsafe { matrix_row_avx2(k, luma_row, cb_row, cr_row, row) };
        return;
    }
    matrix_row_body(k, luma_row, cb_row, cr_row, row);
}

#[inline(always)]
fn expand_chroma_body(src: &[u16], sx: u32, c_mid: f32, c_scale: f32, first: usize, out: &mut [f32]) {
    for (x, o) in out.iter_mut().enumerate().skip(first) {
        *o = (f32::from(src.get(x >> sx).copied().unwrap_or(0)) - c_mid) * c_scale;
    }
}

/// Nearest-neighbour horizontal upsampling of one chroma row to centred, scaled `f32` samples.
fn expand_chroma(src: &[u16], sx: u32, c_mid: f32, c_scale: f32, out: &mut [f32]) {
    #[cfg(target_arch = "x86_64")]
    if sx <= 1 && std::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 support was just detected.
        unsafe { expand_chroma_avx2(src, sx, c_mid, c_scale, out) };
        return;
    }
    expand_chroma_body(src, sx, c_mid, c_scale, 0, out);
}

/// # Safety
///
/// The CPU must support AVX2 and `sx` must be 0 or 1.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn expand_chroma_avx2(src: &[u16], sx: u32, c_mid: f32, c_scale: f32, out: &mut [f32]) {
    use core::arch::x86_64::{
        __m128i, _mm_cvtepu16_epi32, _mm_loadl_epi64, _mm_loadu_si128, _mm256_cvtepi32_ps, _mm256_cvtepu16_epi32,
        _mm256_mul_ps, _mm256_permutevar8x32_ps, _mm256_set1_ps, _mm256_setr_epi32, _mm256_storeu_ps, _mm256_sub_ps,
    };

    let (mid, scale) = (_mm256_set1_ps(c_mid), _mm256_set1_ps(c_scale));
    let duplicate = _mm256_setr_epi32(0, 0, 1, 1, 2, 2, 3, 3);
    let mut done = 0;
    for start in (0..out.len() / 8 * 8).step_by(8) {
        let Some(dst) = out.get_mut(start..start + 8) else {
            break;
        };
        let samples = if sx == 0 {
            let Some(s) = src.get(start..start + 8) else { break };
            // SAFETY: `s` holds exactly 8 samples (16 readable bytes).
            unsafe { _mm256_cvtepi32_ps(_mm256_cvtepu16_epi32(_mm_loadu_si128(s.as_ptr().cast::<__m128i>()))) }
        } else {
            let Some(s) = src.get(start / 2..start / 2 + 4) else {
                break;
            };
            // SAFETY: `s` holds exactly 4 samples (8 readable bytes).
            let four = unsafe { _mm_cvtepu16_epi32(_mm_loadl_epi64(s.as_ptr().cast::<__m128i>())) };
            _mm256_permutevar8x32_ps(
                _mm256_cvtepi32_ps(core::arch::x86_64::_mm256_castsi128_si256(four)),
                duplicate,
            )
        };
        let v = _mm256_mul_ps(_mm256_sub_ps(samples, mid), scale);
        // SAFETY: `dst` holds exactly 8 floats (32 writable bytes).
        unsafe { _mm256_storeu_ps(dst.as_mut_ptr(), v) };
        done = start + 8;
    }
    expand_chroma_body(src, sx, c_mid, c_scale, done, out);
}

/// Converts to 8-bit RGBA with nearest-neighbour chroma upsampling; `alpha` is an optional monochrome plane.
pub fn yuv_to_rgba(yuv: &YuvImage, alpha: Option<&YuvImage>) -> RgbaImage {
    yuv_to_rgba_threaded(yuv, alpha, 1)
}

/// Like [`yuv_to_rgba`], converting horizontal bands on up to `threads` threads (the result is identical); `threads` is
/// ignored without the `threads` feature.
pub fn yuv_to_rgba_threaded(yuv: &YuvImage, alpha: Option<&YuvImage>, threads: usize) -> RgbaImage {
    convert_image(yuv, alpha, threads, false)
}

/// Converts to 16-bit RGBA (nearest-neighbour chroma, same colour handling as [`yuv_to_rgba`]); the samples are
/// scaled from their own depth to the full 16-bit range.
pub fn yuv_to_rgba16(yuv: &YuvImage, alpha: Option<&YuvImage>) -> RgbaImage16 {
    let (w, h) = (yuv.width as usize, yuv.height as usize);
    let max = ((1u32 << yuv.bit_depth) - 1) as f32;
    let matrix = matrix_for(yuv.color.matrix, yuv.color.primaries);
    let (sx, sy) = yuv.chroma.shifts();
    let (cw, _) = yuv.plane_dims(1);
    let (y_off, y_scale, c_scale) = if yuv.color.full_range {
        (0.0, 1.0 / max, 1.0 / max)
    } else {
        let s = (1u32 << yuv.bit_depth.saturating_sub(8)) as f32;
        (16.0 * s, 1.0 / (219.0 * s), 1.0 / (224.0 * s))
    };
    let c_mid = (1u32 << (yuv.bit_depth - 1)) as f32;
    let ictcp = is_ictcp(&yuv.color);
    let special = yuv.color.matrix == 16 || yuv.color.matrix == 8 || ictcp;
    let ycc = yuv.chroma != ChromaFormat::Monochrome && !special && matrix.is_some();
    let gbr = yuv.chroma == ChromaFormat::Yuv444 && !special && matrix.is_none();
    let to16 = |v: f32| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16;
    let mut data = vec![0u16; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let luma = f32::from(yuv.planes[0].get(y * w + x).copied().unwrap_or(0));
            let l = (luma - y_off) * y_scale;
            let chroma_at = |plane: usize| {
                let at = (y >> sy) * cw + (x >> sx);
                f32::from(yuv.planes.get(plane).and_then(|p| p.get(at)).copied().unwrap_or(0))
            };
            let (r, g, b) = if yuv.chroma == ChromaFormat::Monochrome {
                (l, l, l)
            } else if yuv.color.matrix == 16 {
                let raw = |plane: usize| chroma_at(plane) as u16;
                ycgco_ro(yuv.bit_depth, luma as u16, raw(1), raw(2))
            } else if yuv.color.matrix == 8 {
                let cb = (chroma_at(1) - c_mid) * c_scale;
                let cr = (chroma_at(2) - c_mid) * c_scale;
                (l - cb + cr, l + cb, l - cb - cr)
            } else if ictcp {
                let ct = (chroma_at(1) - c_mid) * c_scale;
                let cp = (chroma_at(2) - c_mid) * c_scale;
                ictcp_to_rgb(yuv.color.transfer, l, ct, cp)
            } else if let (true, Some(m)) = (ycc, &matrix) {
                let cb = (chroma_at(1) - c_mid) * c_scale;
                let cr = (chroma_at(2) - c_mid) * c_scale;
                let r = l + 2.0 * (1.0 - m.kr) * cr;
                let b = l + 2.0 * (1.0 - m.kb) * cb;
                (r, (l - m.kr * r - m.kb * b) / (1.0 - m.kr - m.kb), b)
            } else if gbr {
                ((chroma_at(2) - y_off) * y_scale, l, (chroma_at(1) - y_off) * y_scale)
            } else {
                (l, l, l)
            };
            let px = &mut data[(y * w + x) * 4..][..4];
            px[0] = to16(r);
            px[1] = to16(g);
            px[2] = to16(b);
            px[3] = 65535;
        }
    }
    if let Some(a) = alpha {
        let amax = ((1u32 << a.bit_depth) - 1) as f32;
        let (a_off, a_scale) = if a.color.full_range {
            (0.0, 1.0 / amax)
        } else {
            let s = (1u32 << a.bit_depth.saturating_sub(8)) as f32;
            (16.0 * s, 1.0 / (219.0 * s))
        };
        let aw = a.width as usize;
        for y in 0..h {
            for x in 0..w {
                if let Some(&v) = a.planes[0].get(y * aw + x) {
                    data[(y * w + x) * 4 + 3] = to16((f32::from(v) - a_off) * a_scale);
                }
            }
        }
    }
    RgbaImage16 {
        width: yuv.width,
        height: yuv.height,
        data,
    }
}

/// The per-pixel conversion without the row-wise fast path; the reference for differential tests and fuzzing.
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub fn yuv_to_rgba_reference(yuv: &YuvImage, alpha: Option<&YuvImage>) -> RgbaImage {
    convert_image(yuv, alpha, 1, true)
}

fn convert_image(yuv: &YuvImage, alpha: Option<&YuvImage>, threads: usize, force_generic: bool) -> RgbaImage {
    let (w, h) = (yuv.width as usize, yuv.height as usize);
    let max = f32::from(((1u32 << yuv.bit_depth) - 1) as u16);
    let matrix = matrix_for(yuv.color.matrix, yuv.color.primaries);
    let (sx, sy) = yuv.chroma.shifts();
    let (cw, _) = yuv.plane_dims(1);
    let (y_off, y_scale, c_scale) = if yuv.color.full_range {
        (0.0, 1.0 / max, 1.0 / max)
    } else {
        let s = (1u32 << yuv.bit_depth.saturating_sub(8)) as f32;
        (16.0 * s, 1.0 / (219.0 * s), 1.0 / (224.0 * s))
    };
    let c_mid = f32::from((1u32 << (yuv.bit_depth - 1)) as u16);
    let (alpha_off, alpha_scale) = alpha.map_or((0.0, 1.0), |a| {
        let s = (1u32 << a.bit_depth.saturating_sub(8)) as f32;
        let amax = f32::from(((1u32 << a.bit_depth) - 1) as u16);
        if a.color.full_range {
            (0.0, 1.0 / amax)
        } else {
            (16.0 * s, 1.0 / (219.0 * s))
        }
    });
    let ictcp = is_ictcp(&yuv.color);
    let fast_matrix =
        (yuv.chroma != ChromaFormat::Monochrome && yuv.color.matrix != 16 && yuv.color.matrix != 8 && !ictcp)
            .then_some(matrix)
            .flatten();
    let gbr = yuv.chroma == ChromaFormat::Yuv444 && yuv.color.matrix != 16 && yuv.color.matrix != 8 && matrix.is_none();
    let fast = !force_generic && (yuv.chroma == ChromaFormat::Monochrome || fast_matrix.is_some() || gbr);
    let convert_rows = |first_row: usize, out: &mut [u8]| {
        let mut cb_full = vec![0.0f32; w];
        let mut cr_full = vec![0.0f32; w];
        for (r, row) in out.chunks_exact_mut(w * 4).enumerate() {
            let y = first_row + r;
            let Some(luma_row) = yuv.planes[0].get(y * w..(y + 1) * w) else {
                continue;
            };
            if gbr {
                let plane_row = |p: usize| {
                    yuv.planes
                        .get(p)
                        .and_then(|pl| pl.get(y * w..(y + 1) * w))
                        .unwrap_or(&[])
                };
                let (b_row, r_row) = (plane_row(1), plane_row(2));
                for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let scaled = |v: Option<&u16>| to8((f32::from(v.copied().unwrap_or(0)) - y_off) * y_scale);
                    let [pr, pg, pb, _] = px;
                    *pr = scaled(r_row.get(x));
                    *pg = to8((f32::from(luma_row.get(x).copied().unwrap_or(0)) - y_off) * y_scale);
                    *pb = scaled(b_row.get(x));
                }
            } else if let Some(m) = &fast_matrix {
                let start = (y >> sy) * cw;
                let cb_row = yuv.planes.get(1).and_then(|p| p.get(start..start + cw)).unwrap_or(&[]);
                let cr_row = yuv.planes.get(2).and_then(|p| p.get(start..start + cw)).unwrap_or(&[]);
                expand_chroma(cb_row, sx, c_mid, c_scale, &mut cb_full);
                expand_chroma(cr_row, sx, c_mid, c_scale, &mut cr_full);
                let k = MatrixRow {
                    kr: m.kr,
                    kb: m.kb,
                    y_off,
                    y_scale,
                };
                matrix_row(&k, luma_row, &cb_full, &cr_full, row);
            } else {
                for (px, &luma) in row.as_chunks_mut::<4>().0.iter_mut().zip(luma_row) {
                    let v = to8((f32::from(luma) - y_off) * y_scale);
                    let [pr, pg, pb, _] = px;
                    (*pr, *pg, *pb) = (v, v, v);
                }
            }
            if let Some(a) = alpha {
                let aw = a.width as usize;
                if let Some(ar) = a.planes[0].get(y * aw..y * aw + w) {
                    for (px, &av) in row.as_chunks_mut::<4>().0.iter_mut().zip(ar) {
                        if let Some(pa) = px.get_mut(3) {
                            *pa = to8((f32::from(av) - alpha_off) * alpha_scale);
                        }
                    }
                }
            }
        }
    };
    let convert_generic = |first_row: usize, out: &mut [u8]| {
        for (j, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let i = first_row * w + j;
            let (x, y) = (i % w, i / w);
            let luma = yuv.planes[0].get(i).copied().unwrap_or(0);
            let l = (f32::from(luma) - y_off) * y_scale;
            let (r, g, b) = if yuv.chroma == ChromaFormat::Monochrome {
                (l, l, l)
            } else {
                let ci = (y >> sy) * cw + (x >> sx);
                let cb = (f32::from(yuv.planes[1].get(ci).copied().unwrap_or(0)) - c_mid) * c_scale;
                let cr = (f32::from(yuv.planes[2].get(ci).copied().unwrap_or(0)) - c_mid) * c_scale;
                match &matrix {
                    _ if yuv.color.matrix == 16 => {
                        let raw = |plane: usize| yuv.planes[plane].get(ci).copied().unwrap_or(0);
                        ycgco_ro(yuv.bit_depth, luma, raw(1), raw(2))
                    }
                    _ if ictcp => ictcp_to_rgb(yuv.color.transfer, l, cb, cr),
                    _ if yuv.color.matrix == 8 => (l - cb + cr, l + cb, l - cb - cr),
                    None => {
                        // GBR: all three planes share the luma range, so scale them alike instead of re-centring chroma.
                        let plane = |p: usize| {
                            let v = yuv.planes.get(p).and_then(|pl| pl.get(ci)).copied().unwrap_or(0);
                            (f32::from(v) - y_off) * y_scale
                        };
                        (plane(2), l, plane(1))
                    }
                    Some(m) => {
                        let kg = 1.0 - m.kr - m.kb;
                        let r = l + 2.0 * (1.0 - m.kr) * cr;
                        let b = l + 2.0 * (1.0 - m.kb) * cb;
                        (r, (l - m.kr * r - m.kb * b) / kg, b)
                    }
                }
            };
            let [pr, pg, pb, pa] = px;
            *pr = to8(r);
            *pg = to8(g);
            *pb = to8(b);
            if let Some(a) = alpha
                && let Some(&av) = a.planes[0].get(y * a.width as usize + x)
            {
                *pa = to8((f32::from(av) - alpha_off) * alpha_scale);
            }
        }
    };
    let convert = |first_row: usize, out: &mut [u8]| {
        if fast {
            convert_rows(first_row, out);
        } else {
            convert_generic(first_row, out);
        }
    };
    #[cfg(feature = "threads")]
    {
        let threads = threads.clamp(1, h.max(1));
        if threads > 1 && w * h >= (1 << 18) {
            let mut data = vec![255u8; w * h * 4];
            let rows_per_band = h.div_ceil(threads);
            std::thread::scope(|scope| {
                for (n, band) in data.chunks_mut(rows_per_band * w * 4).enumerate() {
                    let convert = &convert;
                    scope.spawn(move || convert(n * rows_per_band, band));
                }
            });
            return RgbaImage {
                width: yuv.width,
                height: yuv.height,
                data,
            };
        }
    }
    #[cfg(not(feature = "threads"))]
    let _ = threads;
    let mut data = vec![255u8; w * h * 4];
    convert(0, &mut data);
    RgbaImage {
        width: yuv.width,
        height: yuv.height,
        data,
    }
}

/// Differential check of the row-wise fast path against the per-pixel reference on a picture derived from `data`.
#[cfg(any(test, feature = "fuzzing"))]
#[doc(hidden)]
#[expect(clippy::indexing_slicing, reason = "indices are reduced modulo the array lengths")]
pub fn check_fast_path(data: &[u8]) {
    let mut bytes = data.iter().copied().cycle();
    let mut next = move || bytes.next().unwrap_or(0);
    let chroma = [
        ChromaFormat::Monochrome,
        ChromaFormat::Yuv420,
        ChromaFormat::Yuv422,
        ChromaFormat::Yuv444,
    ][usize::from(next() % 4)];
    let (w, h) = (u32::from(next() % 24) + 1, u32::from(next() % 24) + 1);
    let Ok(mut yuv) = YuvImage::new(w, h, next() % 16 + 1, chroma) else {
        return;
    };
    yuv.color = ColorInfo {
        primaries: u16::from(next() % 24),
        transfer: 2,
        matrix: u16::from(next() % 24),
        full_range: next() & 1 == 0,
    };
    let mask = (1u32 << yuv.bit_depth) - 1;
    for plane in &mut yuv.planes {
        for v in plane.iter_mut() {
            *v = ((u32::from(next()) << 8 | u32::from(next())) & mask) as u16;
        }
    }
    let alpha = (next() & 1 == 0)
        .then(|| {
            let mut a = YuvImage::new(w, h, next() % 16 + 1, ChromaFormat::Monochrome).ok()?;
            a.color.full_range = next() & 1 == 0;
            let amask = (1u32 << a.bit_depth) - 1;
            for v in &mut a.planes[0] {
                *v = ((u32::from(next()) << 8 | u32::from(next())) & amask) as u16;
            }
            Some(a)
        })
        .flatten();
    let fast = convert_image(&yuv, alpha.as_ref(), 1, false);
    let reference = convert_image(&yuv, alpha.as_ref(), 1, true);
    assert_eq!(
        fast.data, reference.data,
        "{chroma:?} {w}x{h} depth {} {:?}",
        yuv.bit_depth, yuv.color
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn ictcp_gray_axis_stays_gray_and_pq_round_trips() {
        for i in [0.1f32, 0.5, 0.75] {
            let (r, g, b) = super::ictcp_pq_to_rgb(i, 0.0, 0.0);
            for v in [r, g, b] {
                assert!((v - i).abs() < 2e-3, "{v} vs {i}");
            }
        }
        for e in [0.05f32, 0.4, 0.9] {
            assert!((super::pq_oetf(super::pq_eotf(e)) - e).abs() < 1e-4);
            assert!((super::hlg_oetf(super::hlg_inverse_oetf(e)) - e).abs() < 1e-4);
        }
        let (r, g, b) = super::ictcp_hlg_to_rgb(0.6, 0.0, 0.0);
        assert!((r - 0.6).abs() < 2e-3 && (g - 0.6).abs() < 2e-3 && (b - 0.6).abs() < 2e-3);
    }

    use super::*;

    #[test]
    fn ycgco_re_at_one_and_two_bits_does_not_overflow() {
        for depth in [1, 2, 3] {
            let mut y = YuvImage::new(2, 2, depth, ChromaFormat::Yuv444).unwrap();
            y.color.matrix = 16;
            y.color.full_range = true;
            let rgba = yuv_to_rgba(&y, None);
            assert_eq!(rgba.data.len(), 16);
        }
    }

    #[test]
    fn fast_path_matches_the_per_pixel_reference() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..3000 {
            let bytes: Vec<u8> = (0..4000)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state >> 24) as u8
                })
                .collect();
            check_fast_path(&bytes);
        }
    }

    #[test]
    fn full_range_gray_stays_gray() {
        let mut y = YuvImage::new(2, 2, 8, ChromaFormat::Yuv420).unwrap();
        y.color = ColorInfo {
            matrix: 1,
            full_range: true,
            ..ColorInfo::default()
        };
        y.planes[0].fill(128);
        y.planes[1].fill(128);
        y.planes[2].fill(128);
        let rgba = yuv_to_rgba(&y, None);
        assert!(
            rgba.data
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[0] == 128 && p[1] == 128 && p[2] == 128 && p[3] == 255)
        );
    }

    #[test]
    fn ycgco_re_is_the_exact_inverse_of_the_forward_transform() {
        // RGB (200, 100, 50) at 8 bit, coded in 10-bit planes: Co = R - B, t = B + Co/2, Cg = G - t, Y = t + Cg/2.
        let (r, g, b) = (200i32, 100i32, 50i32);
        let co = r - b;
        let t = b + (co >> 1);
        let cg = g - t;
        let luma = t + (cg >> 1);
        let mut y = YuvImage::new(1, 1, 10, ChromaFormat::Yuv444).unwrap();
        y.color = ColorInfo {
            matrix: 16,
            full_range: true,
            ..ColorInfo::default()
        };
        y.planes[0][0] = luma as u16;
        y.planes[1][0] = (cg + 512) as u16;
        y.planes[2][0] = (co + 512) as u16;
        assert_eq!(&yuv_to_rgba(&y, None).data[..3], &[200, 100, 50]);
    }

    #[test]
    fn derived_coefficients_reproduce_the_standard_ones() {
        let bt709 = derived_coefficients(1).unwrap();
        assert!((bt709.kr - 0.2126).abs() < 1e-3 && (bt709.kb - 0.0722).abs() < 1e-3);
        let bt2020 = derived_coefficients(9).unwrap();
        assert!((bt2020.kr - 0.2627).abs() < 1e-3 && (bt2020.kb - 0.0593).abs() < 1e-3);
        let p3 = derived_coefficients(12).unwrap();
        assert!((p3.kr - 0.2290).abs() < 1e-3 && (p3.kb - 0.0793).abs() < 1e-3);
    }

    #[test]
    fn ycgco_gray_stays_gray() {
        let mut y = YuvImage::new(1, 1, 8, ChromaFormat::Yuv444).unwrap();
        y.color = ColorInfo {
            matrix: 8,
            full_range: true,
            ..ColorInfo::default()
        };
        y.planes[0][0] = 100;
        y.planes[1][0] = 128;
        y.planes[2][0] = 128;
        assert_eq!(&yuv_to_rgba(&y, None).data[..3], &[100, 100, 100]);
    }

    #[test]
    fn limited_range_black_and_white() {
        let mut y = YuvImage::new(2, 1, 8, ChromaFormat::Yuv444).unwrap();
        y.color = ColorInfo {
            matrix: 6,
            full_range: false,
            ..ColorInfo::default()
        };
        y.planes[0].copy_from_slice(&[16, 235]);
        y.planes[1].fill(128);
        y.planes[2].fill(128);
        let rgba = yuv_to_rgba(&y, None);
        assert_eq!(&rgba.data[..3], &[0, 0, 0]);
        assert_eq!(&rgba.data[4..7], &[255, 255, 255]);
    }

    #[test]
    fn identity_matrix_planes_come_out_unchanged_at_8_bit() {
        // matrix 0 (GBR): plane 0 = G, plane 1 = B, plane 2 = R, all full range; every value must survive exactly
        let mut y = YuvImage::new(256, 1, 8, ChromaFormat::Yuv444).unwrap();
        y.color = ColorInfo {
            matrix: 0,
            full_range: true,
            ..ColorInfo::default()
        };
        for v in 0..256 {
            y.planes[0][v] = v as u16;
            y.planes[1][v] = (255 - v) as u16;
            y.planes[2][v] = ((v * 7) % 256) as u16;
        }
        let rgba = yuv_to_rgba(&y, None);
        for v in 0..256usize {
            let px = &rgba.data[v * 4..v * 4 + 4];
            assert_eq!(px, [((v * 7) % 256) as u8, v as u8, (255 - v) as u8, 255], "sample {v}");
        }
    }

    #[test]
    fn limited_range_luma_expands_to_full_range() {
        let mut y = YuvImage::new(3, 1, 8, ChromaFormat::Monochrome).unwrap();
        y.color = ColorInfo {
            matrix: 6,
            full_range: false,
            ..ColorInfo::default()
        };
        y.planes[0].copy_from_slice(&[16, 126, 235]);
        let rgba = yuv_to_rgba(&y, None);
        assert_eq!(
            rgba.data.as_chunks::<4>().0.iter().map(|p| p[0]).collect::<Vec<_>>(),
            vec![0, 128, 255]
        );
    }

    #[test]
    fn alpha_plane_is_scaled_to_eight_bits() {
        let mut y = YuvImage::new(2, 1, 8, ChromaFormat::Monochrome).unwrap();
        y.color.full_range = true;
        let mut a = YuvImage::new(2, 1, 10, ChromaFormat::Monochrome).unwrap();
        a.color.full_range = true;
        a.planes[0].copy_from_slice(&[0, 1023]);
        let rgba = yuv_to_rgba(&y, Some(&a));
        assert_eq!([rgba.data[3], rgba.data[7]], [0, 255]);
    }
}
