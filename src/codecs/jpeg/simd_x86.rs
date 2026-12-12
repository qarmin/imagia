// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API, SIMD kernels) and is not endorsed by the original authors.

//! AVX2 kernels with the same arithmetic as their portable versions (bit-identical results, checked by tests
//! against them). Only reached after `is_x86_feature_detected!("avx2")`.
#![allow(unsafe_code)]

use std::arch::x86_64::{
    __m128i, __m256i, _mm_add_epi16, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8, _mm_cvtepu8_epi16,
    _mm_cvtsi32_si128, _mm_cvtsi128_si64, _mm_extract_epi16, _mm_loadl_epi64, _mm_loadu_si128, _mm_movemask_epi8,
    _mm_mullo_epi16, _mm_or_si128, _mm_packs_epi16, _mm_packs_epi32, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16,
    _mm_setr_epi8, _mm_setzero_si128, _mm_shuffle_epi8, _mm_srai_epi16, _mm_storeu_si128, _mm_sub_epi16,
    _mm_testz_si128, _mm_unpackhi_epi16, _mm_unpackhi_epi32, _mm_unpackhi_epi64, _mm_unpacklo_epi16,
    _mm_unpacklo_epi32, _mm_unpacklo_epi64, _mm256_abs_epi16, _mm256_add_epi16, _mm256_add_epi32,
    _mm256_broadcastsi128_si256, _mm256_castps_si256, _mm256_castsi256_si128, _mm256_cvtepi16_epi32,
    _mm256_cvtepi32_ps, _mm256_cvtepu8_epi16, _mm256_cvtsi256_si32, _mm256_extracti128_si256, _mm256_loadu_si256,
    _mm256_madd_epi16, _mm256_maddubs_epi16, _mm256_mulhi_epi16, _mm256_mulhi_epu16, _mm256_mullo_epi32,
    _mm256_or_si256, _mm256_packs_epi32, _mm256_packus_epi16, _mm256_permute2x128_si256, _mm256_permute4x64_epi64,
    _mm256_set_m128i, _mm256_set1_epi8, _mm256_set1_epi16, _mm256_set1_epi32, _mm256_setr_epi16, _mm256_setr_epi32,
    _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_sign_epi16, _mm256_slli_epi16, _mm256_slli_epi32,
    _mm256_sra_epi32, _mm256_srai_epi16, _mm256_srai_epi32, _mm256_srli_epi16, _mm256_srli_epi32, _mm256_storeu_si256,
    _mm256_sub_epi16, _mm256_sub_epi32, _mm256_subs_epu16, _mm256_unpackhi_epi8, _mm256_unpackhi_epi16,
    _mm256_unpackhi_epi32, _mm256_unpackhi_epi64, _mm256_unpacklo_epi8, _mm256_unpacklo_epi16, _mm256_unpacklo_epi32,
    _mm256_unpacklo_epi64,
};

#[inline(always)]
fn transpose(r: [__m256i; 8]) -> [__m256i; 8] {
    // SAFETY: these intrinsics only need AVX2, which every caller of this module guarantees (target_feature
    // functions below; this helper is inlined into them).
    unsafe {
        let t0 = _mm256_unpacklo_epi32(r[0], r[1]);
        let t1 = _mm256_unpackhi_epi32(r[0], r[1]);
        let t2 = _mm256_unpacklo_epi32(r[2], r[3]);
        let t3 = _mm256_unpackhi_epi32(r[2], r[3]);
        let t4 = _mm256_unpacklo_epi32(r[4], r[5]);
        let t5 = _mm256_unpackhi_epi32(r[4], r[5]);
        let t6 = _mm256_unpacklo_epi32(r[6], r[7]);
        let t7 = _mm256_unpackhi_epi32(r[6], r[7]);
        let u0 = _mm256_unpacklo_epi64(t0, t2);
        let u1 = _mm256_unpackhi_epi64(t0, t2);
        let u2 = _mm256_unpacklo_epi64(t1, t3);
        let u3 = _mm256_unpackhi_epi64(t1, t3);
        let u4 = _mm256_unpacklo_epi64(t4, t6);
        let u5 = _mm256_unpackhi_epi64(t4, t6);
        let u6 = _mm256_unpacklo_epi64(t5, t7);
        let u7 = _mm256_unpackhi_epi64(t5, t7);
        [
            _mm256_permute2x128_si256(u0, u4, 0x20),
            _mm256_permute2x128_si256(u1, u5, 0x20),
            _mm256_permute2x128_si256(u2, u6, 0x20),
            _mm256_permute2x128_si256(u3, u7, 0x20),
            _mm256_permute2x128_si256(u0, u4, 0x31),
            _mm256_permute2x128_si256(u1, u5, 0x31),
            _mm256_permute2x128_si256(u2, u6, 0x31),
            _mm256_permute2x128_si256(u3, u7, 0x31),
        ]
    }
}

/// Block at `plane[at..]` (8 rows, `stride` apart) -> islow DCT -> reciprocal quantisation, natural order.
#[target_feature(enable = "avx2")]
pub(crate) fn fdct_quantize_natural(plane: &[u8], at: usize, stride: usize, div: &[[u16; 64]; 3], out: &mut [i16; 64]) {
    let block = &plane[at..at + 7 * stride + 8];
    // SAFETY: `r < 8`, so the 8 bytes at `r * stride` lie inside `block`; loadl needs no alignment.
    let bytes: [__m128i; 8] =
        std::array::from_fn(|r| unsafe { _mm_loadl_epi64(block.as_ptr().add(r * stride).cast()) });
    let splat = _mm_shuffle_epi8(bytes[0], _mm_setzero_si128());
    let same = bytes
        .iter()
        .fold(_mm_set1_epi8(-1), |m, &r| _mm_and_si128(m, _mm_cmpeq_epi8(r, splat)));
    if _mm_movemask_epi8(same) & 0xFF == 0xFF {
        // A constant block (dark borders, flat areas) has only the DC, 64 * (sample - 128) out of the islow DCT.
        *out = [0; 64];
        out[0] = quantize_dc(64 * (i32::from(block[0]) - 128), div);
        return;
    }
    let row = |r: usize| _mm_sub_epi16(_mm_cvtepu8_epi16(bytes[r]), _mm_set1_epi16(128));
    let rows: [__m256i; 4] = std::array::from_fn(|r| _mm256_set_m128i(row(r + 4), row(r)));
    let [a, b, c, d] = fdct_transpose16(rows);
    let [y0, y1, y2, y3] = fdct_pass16::<false>(a, b, c, d);
    let y4 = _mm256_permute2x128_si256::<0x20>(y1, y3);
    let y1 = _mm256_permute2x128_si256::<0x31>(y1, y3);
    let [a, b, c, d] = fdct_transpose16([y0, y1, y2, y4]);
    let [o04, o31, o26, o75] = fdct_pass16::<true>(a, b, c, d);
    let coef = [
        _mm256_permute2x128_si256::<0x30>(o04, o31),
        _mm256_permute2x128_si256::<0x20>(o26, o31),
        _mm256_permute2x128_si256::<0x31>(o04, o75),
        _mm256_permute2x128_si256::<0x21>(o26, o75),
    ];
    let [recip, corr, scale] = div;
    for (k, &x) in coef.iter().enumerate() {
        // SAFETY: `t[k * 16..k * 16 + 16]` is 16 in-bounds u16 (32 bytes); loadu has no alignment requirement.
        let load = |t: &[u16; 64]| unsafe { _mm256_loadu_si256(t[k * 16..k * 16 + 16].as_ptr().cast()) };
        let q = _mm256_mulhi_epu16(
            _mm256_mulhi_epu16(_mm256_add_epi16(_mm256_abs_epi16(x), load(corr)), load(recip)),
            load(scale),
        );
        let q = _mm256_sign_epi16(q, x);
        // SAFETY: `out[k * 16..k * 16 + 16]` is 16 in-bounds i16 (32 bytes).
        unsafe { _mm256_storeu_si256(out[k * 16..k * 16 + 16].as_mut_ptr().cast(), q) };
    }
}

/// Lane 0 of the vector quantisation below, in the same 16-bit arithmetic.
#[inline(always)]
fn quantize_dc(x: i32, div: &[[u16; 64]; 3]) -> i16 {
    let [recip, corr, scale] = div;
    let a = (x.unsigned_abs() as u16).wrapping_add(corr[0]);
    let q = ((u32::from(a) * u32::from(recip[0])) >> 16) as u16;
    let q = ((u32::from(q) * u32::from(scale[0])) >> 16) as i16;
    match x.signum() {
        -1 => q.wrapping_neg(),
        0 => 0,
        _ => q,
    }
}

/// Quantised natural-order coefficients -> zigzag order (AC below zero minus one, as the Huffman coder emits them)
/// and size categories; returns the zigzag non-zero mask. A separate pass from the DCT so that the DCTs of a
/// whole MCU run back to back.
#[target_feature(enable = "avx2")]
pub(crate) fn zigzag_sizes(coefs: &[i16; 64], zz: &mut [i16; 64], sizes: &mut [u8; 64]) -> u64 {
    // SAFETY: row r of `coefs` is 8 in-bounds i16 (16 bytes); loadu needs no alignment.
    let natural: [__m128i; 8] =
        std::array::from_fn(|r| unsafe { _mm_loadu_si128(coefs[r * 8..r * 8 + 8].as_ptr().cast()) });
    // A flat block (only DC) is common in dark or smooth areas: the coder reads nothing but zz[0] then.
    let ac = natural[1..]
        .iter()
        .fold(_mm_andnot_si128(_mm_cvtsi32_si128(0xFFFF), natural[0]), |a, &v| {
            _mm_or_si128(a, v)
        });
    if _mm_testz_si128(ac, ac) != 0 {
        zz[0] = coefs[0];
        return 0;
    }
    let mut zigzag = [_mm_setzero_si128(); 8];
    for (j, masks) in ZIGZAG_SHUFFLE.iter().enumerate() {
        let mut v = _mm_setzero_si128();
        for (r, mask) in masks.iter().enumerate() {
            if ZIGZAG_ROW_USED[j][r] {
                // SAFETY: 16-byte in-bounds const array; loadu has no alignment requirement.
                v = _mm_or_si128(
                    v,
                    _mm_shuffle_epi8(natural[r], unsafe { _mm_loadu_si128(mask.as_ptr().cast()) }),
                );
            }
        }
        // The Huffman coder wants negative values minus one (their low bits are the extra bits).
        let adjusted = _mm_add_epi16(v, _mm_srai_epi16::<15>(v));
        // SAFETY: `zz[j * 8..j * 8 + 8]` is 8 in-bounds i16 (16 bytes).
        unsafe { _mm_storeu_si128(zz[j * 8..j * 8 + 8].as_mut_ptr().cast(), adjusted) };
        zigzag[j] = v;
    }
    zz[0] = _mm_extract_epi16::<0>(zigzag[0]) as i16;
    // Size category = float exponent - 126 of |v| (0 stays 0 through the saturating subtraction).
    let size16 = |v: __m128i, w: __m128i| {
        let a = _mm256_abs_epi16(_mm256_set_m128i(w, v));
        let exponent = |x: __m256i| _mm256_srli_epi32::<23>(_mm256_castps_si256(_mm256_cvtepi32_ps(x)));
        let lo = exponent(_mm256_unpacklo_epi16(a, _mm256_setzero_si256()));
        let hi = exponent(_mm256_unpackhi_epi16(a, _mm256_setzero_si256()));
        _mm256_subs_epu16(_mm256_packs_epi32(lo, hi), _mm256_set1_epi16(126))
    };
    for half in 0..2 {
        let z = &zigzag[4 * half..4 * half + 4];
        let bytes = _mm256_permute4x64_epi64::<0xD8>(_mm256_packus_epi16(size16(z[0], z[1]), size16(z[2], z[3])));
        // SAFETY: `sizes[half * 32..half * 32 + 32]` is 32 in-bounds bytes.
        unsafe { _mm256_storeu_si256(sizes[half * 32..half * 32 + 32].as_mut_ptr().cast(), bytes) };
    }
    // packs keeps zero as zero and anything else non-zero.
    let mut mask = 0_u64;
    for half in 0..4 {
        let bytes = _mm_packs_epi16(zigzag[2 * half], zigzag[2 * half + 1]);
        let zero = _mm_movemask_epi8(_mm_cmpeq_epi8(bytes, _mm_setzero_si128())) as u32;
        mask |= u64::from(!zero & 0xFFFF) << (16 * half);
    }
    mask
}

/// `DOTRANSPOSE` of `jfdctint-avx2.asm`: rows (r, r+4) per register in, (1|0, 3|2, 4|5, 6|7) out.
#[inline(always)]
fn fdct_transpose16([a, b, c, d]: [__m256i; 4]) -> [__m256i; 4] {
    // SAFETY: AVX2 only, inlined into `fdct_quantize_natural`.
    unsafe {
        let (t5, t6) = (_mm256_unpacklo_epi16(a, b), _mm256_unpackhi_epi16(a, b));
        let (t7, t8) = (_mm256_unpacklo_epi16(c, d), _mm256_unpackhi_epi16(c, d));
        [
            _mm256_permute4x64_epi64::<0x8D>(_mm256_unpacklo_epi32(t5, t7)),
            _mm256_permute4x64_epi64::<0x8D>(_mm256_unpackhi_epi32(t5, t7)),
            _mm256_permute4x64_epi64::<0xD8>(_mm256_unpacklo_epi32(t6, t8)),
            _mm256_permute4x64_epi64::<0xD8>(_mm256_unpackhi_epi32(t6, t8)),
        ]
    }
}

/// `DODCT` of `jfdctint-avx2.asm`: islow on 16-bit lanes, the multiplications regrouped into `pmaddwd` pairs
/// (exactly the same integers). In: data1_0, data3_2, data4_5, data6_7; out: data0_4, data3_1, data2_6, data7_5.
#[inline(always)]
fn fdct_pass16<const SECOND: bool>(d10: __m256i, d32: __m256i, d45: __m256i, d67: __m256i) -> [__m256i; 4] {
    const F_0_298: i16 = 2446;
    const F_0_390: i16 = 3196;
    const F_0_541: i16 = 4433;
    const F_0_765: i16 = 6270;
    const F_0_899: i16 = 7373;
    const F_1_175: i16 = 9633;
    const F_1_501: i16 = 12299;
    const F_1_847: i16 = 15137;
    const F_1_961: i16 = 16069;
    const F_2_053: i16 = 16819;
    const F_2_562: i16 = 20995;
    const F_3_072: i16 = 25172;
    // SAFETY: AVX2 only, inlined into `fdct_quantize_natural`.
    unsafe {
        let lanes = |lo: [i16; 2], hi: [i16; 2]| {
            let w = |p: [i16; 2]| ((u32::from(p[1] as u16) << 16) | u32::from(p[0] as u16)) as i32;
            _mm256_setr_epi32(w(lo), w(lo), w(lo), w(lo), w(hi), w(hi), w(hi), w(hi))
        };
        let shift = if SECOND { 15 } else { 11 };
        let round = _mm256_set1_epi32(1 << (shift - 1));
        let descale = |v: __m256i| _mm256_sra_epi32(_mm256_add_epi32(v, round), _mm_cvtsi32_si128(shift));
        let swap = |v: __m256i| _mm256_permute2x128_si256::<0x01>(v, v);

        let tmp67 = _mm256_sub_epi16(d10, d67);
        let tmp10 = _mm256_add_epi16(d10, d67);
        let tmp32 = _mm256_add_epi16(d32, d45);
        let tmp45 = _mm256_sub_epi16(d32, d45);

        let tmp01 = swap(tmp10);
        let t1011 = _mm256_add_epi16(tmp01, tmp32);
        let t1312 = _mm256_sub_epi16(tmp01, tmp32);
        let one_neg = _mm256_setr_epi16(1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1, -1);
        let s = _mm256_add_epi16(swap(t1011), _mm256_sign_epi16(t1011, one_neg));
        let out04 = if SECOND {
            _mm256_srai_epi16::<2>(_mm256_add_epi16(s, _mm256_set1_epi16(2)))
        } else {
            _mm256_slli_epi16::<2>(s)
        };

        let t1213 = swap(t1312);
        let k26 = lanes([F_0_541 + F_0_765, F_0_541], [F_0_541 - F_1_847, F_0_541]);
        let lo = descale(_mm256_madd_epi16(_mm256_unpacklo_epi16(t1312, t1213), k26));
        let hi = descale(_mm256_madd_epi16(_mm256_unpackhi_epi16(t1312, t1213), k26));
        let out26 = _mm256_packs_epi32(lo, hi);

        let z34 = _mm256_add_epi16(tmp45, tmp67);
        let z43 = swap(z34);
        let kz = lanes([F_1_175 - F_1_961, F_1_175], [F_1_175 - F_0_390, F_1_175]);
        let z_lo = _mm256_madd_epi16(_mm256_unpacklo_epi16(z34, z43), kz);
        let z_hi = _mm256_madd_epi16(_mm256_unpackhi_epi16(z34, z43), kz);

        let tmp76 = swap(tmp67);
        let k75 = lanes([F_0_298 - F_0_899, -F_0_899], [F_2_053 - F_2_562, -F_2_562]);
        let lo = descale(_mm256_add_epi32(
            _mm256_madd_epi16(_mm256_unpacklo_epi16(tmp45, tmp76), k75),
            z_lo,
        ));
        let hi = descale(_mm256_add_epi32(
            _mm256_madd_epi16(_mm256_unpackhi_epi16(tmp45, tmp76), k75),
            z_hi,
        ));
        let out75 = _mm256_packs_epi32(lo, hi);

        let tmp54 = swap(tmp45);
        let k31 = lanes([F_3_072 - F_2_562, -F_2_562], [F_1_501 - F_0_899, -F_0_899]);
        let lo = descale(_mm256_add_epi32(
            _mm256_madd_epi16(_mm256_unpacklo_epi16(tmp67, tmp54), k31),
            z_lo,
        ));
        let hi = descale(_mm256_add_epi32(
            _mm256_madd_epi16(_mm256_unpackhi_epi16(tmp67, tmp54), k31),
            z_hi,
        ));
        let out31 = _mm256_packs_epi32(lo, hi);
        [out04, out31, out26, out75]
    }
}

/// `ZIGZAG_SHUFFLE[j][r]`: pshufb mask taking from natural row r the i16s of zigzag positions 8j..8j+8.
const ZIGZAG_SHUFFLE: [[[u8; 16]; 8]; 8] = {
    let mut m = [[[0x80_u8; 16]; 8]; 8];
    let mut k = 0;
    while k < 64 {
        let n = super::enc::NATURAL_ORDER[k];
        let (j, e) = (k / 8, k % 8);
        m[j][n / 8][2 * e] = (2 * (n % 8)) as u8;
        m[j][n / 8][2 * e + 1] = (2 * (n % 8) + 1) as u8;
        k += 1;
    }
    m
};

const ZIGZAG_ROW_USED: [[bool; 8]; 8] = {
    let mut used = [[false; 8]; 8];
    let mut k = 0;
    while k < 64 {
        used[k / 8][super::enc::NATURAL_ORDER[k] / 8] = true;
        k += 1;
    }
    used
};

/// `jpeg_idct_4x4` with dequantisation, as `jpeg_dec::idct_4x4`: pass 1 on 8 column lanes (column 4 is computed
/// and ignored), pass 2 per output row.
#[target_feature(enable = "avx2")]
pub(crate) fn idct_4x4(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    const CONST_BITS: i32 = 13;
    const PASS1_BITS: i32 = 2;
    let row = |k: usize| {
        let b = &block[k * 8..k * 8 + 8];
        let qq = &q[k * 8..k * 8 + 8];
        let coef = _mm256_setr_epi32(
            b[0].into(),
            b[1].into(),
            b[2].into(),
            b[3].into(),
            b[4].into(),
            b[5].into(),
            b[6].into(),
            b[7].into(),
        );
        _mm256_mullo_epi32(
            coef,
            _mm256_setr_epi32(qq[0], qq[1], qq[2], qq[3], qq[4], qq[5], qq[6], qq[7]),
        )
    };
    let mul = |a: __m256i, k: i32| _mm256_mullo_epi32(a, _mm256_set1_epi32(k));
    let add = |a: __m256i, b: __m256i| _mm256_add_epi32(a, b);
    let sub = |a: __m256i, b: __m256i| _mm256_sub_epi32(a, b);
    let tmp0 = _mm256_slli_epi32::<{ CONST_BITS + 1 }>(row(0));
    let tmp2 = sub(mul(row(2), 15137), mul(row(6), 6270));
    let tmp10 = add(tmp0, tmp2);
    let tmp12 = sub(tmp0, tmp2);
    let (z1, z2, z3, z4) = (row(7), row(5), row(3), row(1));
    let t0 = add(add(mul(z1, -1730), mul(z2, 11893)), add(mul(z3, -17799), mul(z4, 8697)));
    let t2 = add(add(mul(z1, -4176), mul(z2, -4926)), add(mul(z3, 7373), mul(z4, 20995)));
    let round = _mm256_set1_epi32(1 << (CONST_BITS - PASS1_BITS));
    let shift = |v: __m256i| _mm256_srai_epi32::<{ CONST_BITS - PASS1_BITS + 1 }>(add(v, round));
    let ws = [
        shift(add(tmp10, t2)),
        shift(add(tmp12, t0)),
        shift(sub(tmp12, t0)),
        shift(sub(tmp10, t2)),
    ];
    // Pass 2 on the 4 rows: transpose so lanes are rows (lanes 4..7 unused), elements are columns.
    let zero = _mm256_setzero_si256();
    let c = transpose([ws[0], ws[1], ws[2], ws[3], zero, zero, zero, zero]);
    let tmp0 = _mm256_slli_epi32::<{ CONST_BITS + 1 }>(c[0]);
    let tmp2 = sub(mul(c[2], 15137), mul(c[6], 6270));
    let tmp10 = add(tmp0, tmp2);
    let tmp12 = sub(tmp0, tmp2);
    let (z1, z2, z3, z4) = (c[7], c[5], c[3], c[1]);
    let t0 = add(add(mul(z1, -1730), mul(z2, 11893)), add(mul(z3, -17799), mul(z4, 8697)));
    let t2 = add(add(mul(z1, -4176), mul(z2, -4926)), add(mul(z3, 7373), mul(z4, 20995)));
    let round2 = _mm256_set1_epi32((1 << (CONST_BITS + PASS1_BITS + 3)) + (128 << (CONST_BITS + PASS1_BITS + 3 + 1)));
    let fin = |v: __m256i| _mm256_srai_epi32::<{ CONST_BITS + PASS1_BITS + 3 + 1 }>(add(v, round2));
    // Output columns 0..3, lanes = rows; transpose back so each vector is one output row.
    let cols = [
        fin(add(tmp10, t2)),
        fin(add(tmp12, t0)),
        fin(sub(tmp12, t0)),
        fin(sub(tmp10, t2)),
    ];
    let rows = transpose([cols[0], cols[1], cols[2], cols[3], zero, zero, zero, zero]);
    for (r, v) in rows.iter().take(4).enumerate() {
        let w16 = _mm256_packs_epi32(*v, *v);
        let w8 = _mm256_packus_epi16(w16, w16);
        let px = (_mm256_cvtsi256_si32(w8) as u32).to_le_bytes();
        out[r * stride..r * stride + 4].copy_from_slice(&px);
    }
}

/// `jdcolor.c` `ycc_rgb_convert` for whole groups of 16 pixels, as `jpeg_dec::ycc_to_rgb`; returns how many pixels
/// it converted (the caller does the rest). 16-bit arithmetic as `jdcolext-avx2.asm`: each product splits into a
/// whole multiple of the input plus a 16-bit fraction, which gives exactly the 32-bit tables' values.
#[target_feature(enable = "avx2")]
pub(crate) fn ycc_to_rgb(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) -> usize {
    let n = y.len().min(cb.len()).min(cr.len()).min(out.len() / 3) / 16 * 16;
    // Byte i of output block k (bytes 16k..16k+15 of 48) is pixel (16k+i)/3, channel (16k+i)%3.
    let mask = |k: usize, channel: usize| {
        let mut m = [0x80_u8 as i8; 16];
        for (i, v) in m.iter_mut().enumerate() {
            let j = 16 * k + i;
            if j % 3 == channel {
                *v = (j / 3) as i8;
            }
        }
        _mm_setr_epi8(
            m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11], m[12], m[13], m[14], m[15],
        )
    };
    let masks: [[__m128i; 3]; 3] = std::array::from_fn(|k| std::array::from_fn(|c| mask(k, c)));
    let c128 = _mm256_set1_epi16(128);
    let one = _mm256_set1_epi16(1);
    // FIX(1.402) - FIX(1), -(FIX(2) - FIX(1.772)), (-FIX(0.34414), FIX(1) - FIX(0.71414)).
    let f0_402 = _mm256_set1_epi16((91881 - 65536_i32) as i16);
    let mf0_228 = _mm256_set1_epi16((116130 - 131072_i32) as i16);
    let g_pair = _mm256_set1_epi32(((65536 - 46802) << 16) | (-22554_i32 & 0xFFFF));
    let half = _mm256_set1_epi32(32768);
    let narrow = |v: __m256i| _mm_packus_epi16(_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v));
    // SAFETY: 16 in-bounds bytes; loadu needs no alignment.
    let load = |s: &[u8; 16]| _mm256_cvtepu8_epi16(unsafe { _mm_loadu_si128(s.as_ptr().cast()) });
    // (2x * c >> 16 + 1) >> 1 = (x * c + 32768) >> 16
    let scaled = |x: __m256i, c: __m256i| {
        _mm256_srai_epi16::<1>(_mm256_add_epi16(_mm256_mulhi_epi16(_mm256_add_epi16(x, x), c), one))
    };
    let g_frac = |pairs: __m256i| _mm256_srai_epi32::<16>(_mm256_add_epi32(_mm256_madd_epi16(pairs, g_pair), half));
    let convert = |yy: __m256i, u: __m256i, v: __m256i| {
        let b_y = _mm256_add_epi16(_mm256_add_epi16(scaled(u, mf0_228), u), u);
        let r_y = _mm256_add_epi16(scaled(v, f0_402), v);
        let g = _mm256_packs_epi32(g_frac(_mm256_unpacklo_epi16(u, v)), g_frac(_mm256_unpackhi_epi16(u, v)));
        let g_y = _mm256_sub_epi16(g, v);
        (
            _mm256_add_epi16(yy, r_y),
            _mm256_add_epi16(yy, g_y),
            _mm256_add_epi16(yy, b_y),
        )
    };
    // 32 pixels per step: unpacking the bytes with zero puts pixels 0-7 and 16-23 in the low halves of the two
    // vectors and 8-15 and 24-31 in the others, so the final packs bring them back in order without a lane permute.
    let zero = _mm256_setzero_si256();
    let wide_masks: [[__m256i; 3]; 3] =
        std::array::from_fn(|k| std::array::from_fn(|c| _mm256_broadcastsi128_si256(masks[k][c])));
    let wide = n / 32 * 32;
    let groups = y[..wide]
        .as_chunks::<32>()
        .0
        .iter()
        .zip(cb[..wide].as_chunks::<32>().0)
        .zip(cr[..wide].as_chunks::<32>().0)
        .zip(out[..wide * 3].as_chunks_mut::<96>().0);
    for (((y32, cb32), cr32), out96) in groups {
        // SAFETY: 32 in-bounds bytes; loadu needs no alignment.
        let (y32, cb32, cr32) = unsafe {
            (
                _mm256_loadu_si256(y32.as_ptr().cast()),
                _mm256_loadu_si256(cb32.as_ptr().cast()),
                _mm256_loadu_si256(cr32.as_ptr().cast()),
            )
        };
        let (lo_r, lo_g, lo_b) = convert(
            _mm256_unpacklo_epi8(y32, zero),
            _mm256_sub_epi16(_mm256_unpacklo_epi8(cb32, zero), c128),
            _mm256_sub_epi16(_mm256_unpacklo_epi8(cr32, zero), c128),
        );
        let (hi_r, hi_g, hi_b) = convert(
            _mm256_unpackhi_epi8(y32, zero),
            _mm256_sub_epi16(_mm256_unpackhi_epi8(cb32, zero), c128),
            _mm256_sub_epi16(_mm256_unpackhi_epi8(cr32, zero), c128),
        );
        let (r, g, b) = (
            _mm256_packus_epi16(lo_r, hi_r),
            _mm256_packus_epi16(lo_g, hi_g),
            _mm256_packus_epi16(lo_b, hi_b),
        );
        for (k, m) in wide_masks.iter().enumerate() {
            let block = _mm256_or_si256(
                _mm256_or_si256(_mm256_shuffle_epi8(r, m[0]), _mm256_shuffle_epi8(g, m[1])),
                _mm256_shuffle_epi8(b, m[2]),
            );
            // SAFETY: both targets are 16 in-bounds bytes of `out96`; storeu needs no alignment.
            unsafe {
                _mm_storeu_si128(out96[16 * k..].as_mut_ptr().cast(), _mm256_castsi256_si128(block));
                _mm_storeu_si128(
                    out96[48 + 16 * k..].as_mut_ptr().cast(),
                    _mm256_extracti128_si256::<1>(block),
                );
            }
        }
    }
    let groups = y[wide..n]
        .as_chunks::<16>()
        .0
        .iter()
        .zip(cb[wide..n].as_chunks::<16>().0)
        .zip(cr[wide..n].as_chunks::<16>().0)
        .zip(out[wide * 3..n * 3].as_chunks_mut::<48>().0);
    for (((y16, cb16), cr16), out48) in groups {
        let yy = load(y16);
        let u = _mm256_sub_epi16(load(cb16), c128);
        let v = _mm256_sub_epi16(load(cr16), c128);
        let (r, g, b) = convert(yy, u, v);
        let (r, g, b) = (narrow(r), narrow(g), narrow(b));
        for (m, dst) in masks.iter().zip(out48.as_chunks_mut::<16>().0) {
            let block = _mm_or_si128(
                _mm_or_si128(_mm_shuffle_epi8(r, m[0]), _mm_shuffle_epi8(g, m[1])),
                _mm_shuffle_epi8(b, m[2]),
            );
            // SAFETY: `dst` is 16 bytes; storeu needs no alignment.
            unsafe { _mm_storeu_si128(dst.as_mut_ptr().cast(), block) };
        }
    }
    n
}

/// `jdsample.c` fancy h2v1 (`V2 = false`) or h2v2 (`V2 = true`, `far` is the row blended in) upsampling of the inputs
/// `1..returned` (16 per step, each needs its right neighbour and room for 32 output bytes); the caller does the edges
/// and the rest. Sums as the portable code: h2v2 works on `3 * near + far`.
#[target_feature(enable = "avx2")]
pub(crate) fn upsample_h2_fancy<const V2: bool>(near: &[u8], far: &[u8], out: &mut [u8]) -> usize {
    let load = |s: &[u8]| {
        let v = s.first_chunk::<16>().expect("16 input bytes");
        // SAFETY: 16 in-bounds bytes; loadu needs no alignment.
        _mm256_cvtepu8_epi16(unsafe { _mm_loadu_si128(v.as_ptr().cast()) })
    };
    let sums = |at: usize| {
        let n = load(&near[at..]);
        if V2 {
            let f = load(&far[at..]);
            _mm256_add_epi16(_mm256_add_epi16(_mm256_add_epi16(n, n), n), f)
        } else {
            n
        }
    };
    let (c8, c7, c2, c1) = (
        _mm256_set1_epi16(8),
        _mm256_set1_epi16(7),
        _mm256_set1_epi16(2),
        _mm256_set1_epi16(1),
    );
    let mut i = 1;
    while i + 17 <= near.len() && 2 * (i + 16) <= out.len() {
        let (p, c, n) = (sums(i - 1), sums(i), sums(i + 1));
        let c3 = _mm256_add_epi16(_mm256_add_epi16(c, c), c);
        let (e, o) = if V2 {
            (
                _mm256_srli_epi16::<4>(_mm256_add_epi16(_mm256_add_epi16(c3, p), c8)),
                _mm256_srli_epi16::<4>(_mm256_add_epi16(_mm256_add_epi16(c3, n), c7)),
            )
        } else {
            (
                _mm256_srli_epi16::<2>(_mm256_add_epi16(_mm256_add_epi16(c3, p), c1)),
                _mm256_srli_epi16::<2>(_mm256_add_epi16(_mm256_add_epi16(c3, n), c2)),
            )
        };
        let pairs = _mm256_or_si256(e, _mm256_slli_epi16::<8>(o));
        let dst = out[2 * i..].first_chunk_mut::<32>().expect("32 output bytes");
        // SAFETY: 32 in-bounds bytes; storeu needs no alignment.
        unsafe { _mm256_storeu_si256(dst.as_mut_ptr().cast(), pairs) };
        i += 16;
    }
    i
}

const I_CONST_BITS: i32 = 13;
const I_PASS1_BITS: i32 = 2;

/// Interleaves two rows of 8 i16 into (a0,b0,a1,b1,...): low 128 bits from columns 0-3, high from 4-7.
#[inline(always)]
fn zip16(a: __m128i, b: __m128i) -> __m256i {
    // SAFETY: AVX2/SSE2 only, inlined into `idct_islow_madd`.
    unsafe { _mm256_set_m128i(_mm_unpackhi_epi16(a, b), _mm_unpacklo_epi16(a, b)) }
}

#[inline(always)]
fn pair(a: i16, b: i16) -> __m256i {
    let v = (u32::from(b as u16) << 16) | u32::from(a as u16);
    // SAFETY: AVX only, inlined into `idct_islow_madd`.
    unsafe { _mm256_set1_epi32(v as i32) }
}

/// One 8-point islow pass on 8 lanes (r[k] = element k as 8 i16); outputs 8 x 8 i32 before descale.
#[inline(always)]
fn idct_pass(r: &[__m128i; 8]) -> [__m256i; 8] {
    const F0_298: i16 = 2446;
    const F0_390: i16 = 3196;
    const F0_541: i16 = 4433;
    const F0_765: i16 = 6270;
    const F0_899: i16 = 7373;
    const F1_175: i16 = 9633;
    const F1_501: i16 = 12299;
    const F1_847: i16 = 15137;
    const F1_961: i16 = 16069;
    const F2_053: i16 = 16819;
    const F2_562: i16 = 20995;
    const F3_072: i16 = 25172;
    // SAFETY: AVX2 only, inlined into `idct_islow_madd`.
    unsafe {
        let z26 = zip16(r[2], r[6]);
        let tmp2 = _mm256_madd_epi16(z26, pair(F0_541, F0_541 - F1_847));
        let tmp3 = _mm256_madd_epi16(z26, pair(F0_541 + F0_765, F0_541));
        let s04 = _mm256_cvtepi16_epi32(_mm_add_epi16(r[0], r[4]));
        let d04 = _mm256_cvtepi16_epi32(_mm_sub_epi16(r[0], r[4]));
        let tmp0 = _mm256_slli_epi32::<I_CONST_BITS>(s04);
        let tmp1 = _mm256_slli_epi32::<I_CONST_BITS>(d04);
        let tmp10 = _mm256_add_epi32(tmp0, tmp3);
        let tmp13 = _mm256_sub_epi32(tmp0, tmp3);
        let tmp11 = _mm256_add_epi32(tmp1, tmp2);
        let tmp12 = _mm256_sub_epi32(tmp1, tmp2);
        let (t0, t1, t2, t3) = (r[7], r[5], r[3], r[1]);
        let z34 = zip16(_mm_add_epi16(t0, t2), _mm_add_epi16(t1, t3));
        let z3p = _mm256_madd_epi16(z34, pair(F1_175 - F1_961, F1_175));
        let z4p = _mm256_madd_epi16(z34, pair(F1_175, F1_175 - F0_390));
        let t03 = zip16(t0, t3);
        let t12 = zip16(t1, t2);
        let o0 = _mm256_add_epi32(_mm256_madd_epi16(t03, pair(F0_298 - F0_899, -F0_899)), z3p);
        let o3 = _mm256_add_epi32(_mm256_madd_epi16(t03, pair(-F0_899, F1_501 - F0_899)), z4p);
        let o1 = _mm256_add_epi32(_mm256_madd_epi16(t12, pair(F2_053 - F2_562, -F2_562)), z4p);
        let o2 = _mm256_add_epi32(_mm256_madd_epi16(t12, pair(-F2_562, F3_072 - F2_562)), z3p);
        [
            _mm256_add_epi32(tmp10, o3),
            _mm256_add_epi32(tmp11, o2),
            _mm256_add_epi32(tmp12, o1),
            _mm256_add_epi32(tmp13, o0),
            _mm256_sub_epi32(tmp13, o0),
            _mm256_sub_epi32(tmp12, o1),
            _mm256_sub_epi32(tmp11, o2),
            _mm256_sub_epi32(tmp10, o3),
        ]
    }
}

/// 8 i32 (columns 0-3 low, 4-7 high, in column order after `zip16`) -> 8 i16.
#[inline(always)]
fn narrow(v: __m256i) -> __m128i {
    // SAFETY: AVX2 only, inlined into `idct_islow_madd`.
    unsafe { _mm_packs_epi32(_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v)) }
}

/// 16-bit islow IDCT with `pmaddwd`, the way libjpeg-turbo's AVX2 code pairs the multiplications (`a*c1 + b*c2`
/// in one instruction); the integer results equal `jpeg_dec::idct_8x8` for any valid stream.
#[target_feature(enable = "avx2")]
pub(crate) fn idct_islow_madd(block: &[i16; 64], q16: &[i16; 64], out: &mut [u8], stride: usize) {
    let mut rows = [_mm_setzero_si128(); 8];
    for (k, row) in rows.iter_mut().enumerate() {
        // SAFETY: rows k of the two 64-element arrays are 8 in-bounds i16 (16 bytes); loadu needs no alignment.
        let (b, qq) = unsafe {
            (
                _mm_loadu_si128(block[k * 8..k * 8 + 8].as_ptr().cast()),
                _mm_loadu_si128(q16[k * 8..k * 8 + 8].as_ptr().cast()),
            )
        };
        *row = _mm_mullo_epi16(b, qq);
    }
    let r1 = _mm256_set1_epi32(1 << (I_CONST_BITS - I_PASS1_BITS - 1));
    let p1 = idct_pass(&rows);
    let mut ws = [_mm_setzero_si128(); 8];
    for k in 0..8 {
        ws[k] = narrow(_mm256_srai_epi32::<{ I_CONST_BITS - I_PASS1_BITS }>(_mm256_add_epi32(
            p1[k], r1,
        )));
    }
    let p2 = idct_pass(&transpose16(ws));
    let r2 =
        _mm256_set1_epi32((1 << (I_CONST_BITS + I_PASS1_BITS + 3 - 1)) + (128 << (I_CONST_BITS + I_PASS1_BITS + 3)));
    let mut cols = [_mm_setzero_si128(); 8];
    for k in 0..8 {
        cols[k] = narrow(_mm256_srai_epi32::<{ I_CONST_BITS + I_PASS1_BITS + 3 }>(
            _mm256_add_epi32(p2[k], r2),
        ));
    }
    let res = transpose16(cols);
    for (r, v) in res.iter().enumerate() {
        let bytes = _mm_packus_epi16(*v, *v);
        let b = (_mm_cvtsi128_si64(bytes) as u64).to_le_bytes();
        out[r * stride..r * stride + 8].copy_from_slice(&b);
    }
}

#[inline(always)]
fn transpose16(r: [__m128i; 8]) -> [__m128i; 8] {
    // SAFETY: SSE2 only, inlined into AVX2 functions.
    unsafe {
        let a0 = _mm_unpacklo_epi16(r[0], r[1]);
        let a1 = _mm_unpackhi_epi16(r[0], r[1]);
        let a2 = _mm_unpacklo_epi16(r[2], r[3]);
        let a3 = _mm_unpackhi_epi16(r[2], r[3]);
        let a4 = _mm_unpacklo_epi16(r[4], r[5]);
        let a5 = _mm_unpackhi_epi16(r[4], r[5]);
        let a6 = _mm_unpacklo_epi16(r[6], r[7]);
        let a7 = _mm_unpackhi_epi16(r[6], r[7]);
        let b0 = _mm_unpacklo_epi32(a0, a2);
        let b1 = _mm_unpackhi_epi32(a0, a2);
        let b2 = _mm_unpacklo_epi32(a1, a3);
        let b3 = _mm_unpackhi_epi32(a1, a3);
        let b4 = _mm_unpacklo_epi32(a4, a6);
        let b5 = _mm_unpackhi_epi32(a4, a6);
        let b6 = _mm_unpacklo_epi32(a5, a7);
        let b7 = _mm_unpackhi_epi32(a5, a7);
        [
            _mm_unpacklo_epi64(b0, b4),
            _mm_unpackhi_epi64(b0, b4),
            _mm_unpacklo_epi64(b1, b5),
            _mm_unpackhi_epi64(b1, b5),
            _mm_unpacklo_epi64(b2, b6),
            _mm_unpackhi_epi64(b2, b6),
            _mm_unpacklo_epi64(b3, b7),
            _mm_unpackhi_epi64(b3, b7),
        ]
    }
}

/// Byte mask for `pshufb`: output byte i takes input byte `src(i)`, or zero when it is `None`.
#[inline(always)]
fn shuffle_mask(src: impl Fn(usize) -> Option<usize>) -> __m128i {
    let mut m = [0x80_u8 as i8; 16];
    for (i, v) in m.iter_mut().enumerate() {
        if let Some(j) = src(i) {
            *v = j as i8;
        }
    }
    // SAFETY: SSE2 only, inlined into AVX2 functions.
    unsafe {
        _mm_setr_epi8(
            m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11], m[12], m[13], m[14], m[15],
        )
    }
}

/// `jccolor.c` RGB->YCbCr for whole groups of 16 pixels of `C` bytes each (as `jpeg_enc::rgb_to_ycc`); returns how
/// many pixels it converted. The coefficients are split so each fits `pmaddwd`'s i16 (e.g. 38470 = 16384 + 22086);
/// the sums are the same integers.
#[target_feature(enable = "avx2")]
pub(crate) fn rgb_to_ycc<const C: usize>(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) -> usize {
    let n = y.len().min(cb.len()).min(cr.len()).min(rgb.len() / C) / 16 * 16;
    // Channel `ch` of pixel p sits at byte p*C+ch of the 16*C input bytes, read in C chunks of 16.
    let masks: [[__m128i; 4]; 3] = std::array::from_fn(|ch| {
        std::array::from_fn(|chunk| {
            shuffle_mask(|p| {
                let at = p * C + ch;
                (at / 16 == chunk).then_some(at % 16)
            })
        })
    });
    let pair = |a: i16, b: i16| _mm256_set1_epi32(((u32::from(b as u16) << 16) | u32::from(a as u16)) as i32);
    // Y = (r,g).(19595,16384) + (b,g).(7471,22086); Cb = (b,g).(16384,-21709) + (r,b).(-11059,16384);
    // Cr = (r,g).(16384,-27439) + (r,b).(16384,-5329).
    let k_y_rg = pair(19595, 16384);
    let k_y_bg = pair(7471, 22086);
    let k_cb_bg = pair(16384, -21709);
    let k_cb_rb = pair(-11059, 16384);
    let k_cr_rg = pair(16384, -27439);
    let k_cr_rb = pair(16384, -5329);
    let y_round = _mm256_set1_epi32(32768);
    let c_round = _mm256_set1_epi32((128 << 16) + 32767);
    let to_u8 = |lo: __m256i, hi: __m256i| {
        let w = _mm256_packs_epi32(lo, hi);
        let b = _mm256_packus_epi16(w, w);
        _mm256_castsi256_si128(_mm256_permute4x64_epi64::<0b00_00_10_00>(b))
    };
    let sum = |a: __m256i, ka: __m256i, b: __m256i, kb: __m256i, round: __m256i| {
        _mm256_srai_epi32::<16>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_madd_epi16(a, ka), _mm256_madd_epi16(b, kb)),
            round,
        ))
    };
    let groups = rgb[..n * C]
        .chunks_exact(16 * C)
        .zip(y[..n].as_chunks_mut::<16>().0)
        .zip(cb[..n].as_chunks_mut::<16>().0)
        .zip(cr[..n].as_chunks_mut::<16>().0);
    for (((px, y16), cb16), cr16) in groups {
        let mut chunks = [_mm_setzero_si128(); 4];
        for (c, chunk) in chunks.iter_mut().enumerate().take(C) {
            // SAFETY: `px` holds 16 * C bytes and c < C; loadu needs no alignment.
            *chunk = unsafe { _mm_loadu_si128(px.as_ptr().add(16 * c).cast()) };
        }
        let channel = |ch: usize| {
            let mut v = _mm_shuffle_epi8(chunks[0], masks[ch][0]);
            for c in 1..C {
                v = _mm_or_si128(v, _mm_shuffle_epi8(chunks[c], masks[ch][c]));
            }
            _mm256_cvtepu8_epi16(v)
        };
        let (r, g, b) = (channel(0), channel(1), channel(2));
        let (rg_lo, rg_hi) = (_mm256_unpacklo_epi16(r, g), _mm256_unpackhi_epi16(r, g));
        let (bg_lo, bg_hi) = (_mm256_unpacklo_epi16(b, g), _mm256_unpackhi_epi16(b, g));
        let (rb_lo, rb_hi) = (_mm256_unpacklo_epi16(r, b), _mm256_unpackhi_epi16(r, b));
        let yy = to_u8(
            sum(rg_lo, k_y_rg, bg_lo, k_y_bg, y_round),
            sum(rg_hi, k_y_rg, bg_hi, k_y_bg, y_round),
        );
        let uu = to_u8(
            sum(bg_lo, k_cb_bg, rb_lo, k_cb_rb, c_round),
            sum(bg_hi, k_cb_bg, rb_hi, k_cb_rb, c_round),
        );
        let vv = to_u8(
            sum(rg_lo, k_cr_rg, rb_lo, k_cr_rb, c_round),
            sum(rg_hi, k_cr_rg, rb_hi, k_cr_rb, c_round),
        );
        // SAFETY: each destination is 16 bytes; storeu needs no alignment.
        unsafe {
            _mm_storeu_si128(y16.as_mut_ptr().cast(), yy);
            _mm_storeu_si128(cb16.as_mut_ptr().cast(), uu);
            _mm_storeu_si128(cr16.as_mut_ptr().cast(), vv);
        }
    }
    n
}

/// `jcsample.c` h2v2 downsampling (bias 1,2,1,2,...) of 32 input columns -> 16 outputs at a time; returns how many
/// outputs it wrote.
#[target_feature(enable = "avx2")]
pub(crate) fn downsample_h2v2(s0: &[u8], s1: &[u8], out: &mut [u8]) -> usize {
    let n = out.len().min(s0.len() / 2).min(s1.len() / 2) / 16 * 16;
    let ones = _mm256_set1_epi8(1);
    let bias = _mm256_set1_epi32(0x0002_0001);
    let mut x = 0;
    while x < n {
        // SAFETY: `2 * x + 32 <= 2 * n` is within both rows; loadu needs no alignment.
        let (a, b) = unsafe {
            (
                _mm256_loadu_si256(s0[2 * x..2 * x + 32].as_ptr().cast()),
                _mm256_loadu_si256(s1[2 * x..2 * x + 32].as_ptr().cast()),
            )
        };
        let sum = _mm256_add_epi16(
            _mm256_add_epi16(_mm256_maddubs_epi16(a, ones), _mm256_maddubs_epi16(b, ones)),
            bias,
        );
        let v = _mm256_srli_epi16::<2>(sum);
        let packed = _mm256_permute4x64_epi64::<0b00_00_10_00>(_mm256_packus_epi16(v, v));
        // SAFETY: `x + 16 <= n <= out.len()`.
        unsafe { _mm_storeu_si128(out[x..x + 16].as_mut_ptr().cast(), _mm256_castsi256_si128(packed)) };
        x += 16;
    }
    n
}

/// `jcsample.c` h2v1 downsampling (bias 0,1,0,1,...), 16 outputs at a time; returns how many it wrote.
#[target_feature(enable = "avx2")]
pub(crate) fn downsample_h2v1(s: &[u8], out: &mut [u8]) -> usize {
    let n = out.len().min(s.len() / 2) / 16 * 16;
    let ones = _mm256_set1_epi8(1);
    let bias = _mm256_set1_epi32(0x0001_0000);
    let mut x = 0;
    while x < n {
        // SAFETY: `2 * x + 32 <= 2 * n <= s.len()`.
        let a = unsafe { _mm256_loadu_si256(s[2 * x..2 * x + 32].as_ptr().cast()) };
        let v = _mm256_srli_epi16::<1>(_mm256_add_epi16(_mm256_maddubs_epi16(a, ones), bias));
        let packed = _mm256_permute4x64_epi64::<0b00_00_10_00>(_mm256_packus_epi16(v, v));
        // SAFETY: `x + 16 <= n <= out.len()`.
        unsafe { _mm_storeu_si128(out[x..x + 16].as_mut_ptr().cast(), _mm256_castsi256_si128(packed)) };
        x += 16;
    }
    n
}
