// `inverse_transform_add` for AVX2.

use std::arch::x86_64::*;
use std::cmp;
use std::mem::MaybeUninit;
use std::ops::{Add, Mul, Neg, Shr, Sub};

use super::{transpose_square, zeroed, BLOCK, I32X8, LANES};
use crate::rav1e::tiling::PlaneRegionMut;
use crate::rav1e::transform::consts::*;
use crate::rav1e::transform::inverse::{rust::INV_INTERMEDIATE_SHIFTS, COSPI_INV, INV_COS_BIT, SINPI_INV};
use crate::rav1e::transform::{get_1d_tx_types, TxSize, TxType};
use crate::rav1e::util::*;

// the operators are inlined into functions compiled for AVX2 and into nothing else
impl Add for I32X8 {
  type Output = Self;

  #[inline(always)]
  fn add(self, b: Self) -> Self {
    // SAFETY: vectors are only used by functions that need AVX2.
    Self(unsafe { _mm256_add_epi32(self.0, b.0) })
  }
}

impl Sub for I32X8 {
  type Output = Self;

  #[inline(always)]
  fn sub(self, b: Self) -> Self {
    // SAFETY: vectors are only used by functions that need AVX2.
    Self(unsafe { _mm256_sub_epi32(self.0, b.0) })
  }
}

impl Neg for I32X8 {
  type Output = Self;

  #[inline(always)]
  fn neg(self) -> Self {
    Self::default() - self
  }
}

impl Mul<I32X8> for i32 {
  type Output = I32X8;

  #[inline(always)]
  fn mul(self, b: I32X8) -> I32X8 {
    // SAFETY: vectors are only used by functions that need AVX2.
    I32X8(unsafe { _mm256_mullo_epi32(_mm256_set1_epi32(self), b.0) })
  }
}

impl Shr<i32> for I32X8 {
  type Output = Self;

  #[inline(always)]
  fn shr(self, bit: i32) -> Self {
    // SAFETY: vectors are only used by functions that need AVX2.
    Self(unsafe { _mm256_sra_epi32(self.0, _mm_cvtsi32_si128(bit)) })
  }
}

#[target_feature(enable = "avx2")]
#[inline]
fn round_shift(value: I32X8, bit: usize) -> I32X8 {
  value.round_shift(bit as i32)
}

#[target_feature(enable = "avx2")]
#[inline]
fn half_btf(w0: i32, in0: I32X8, w1: i32, in1: I32X8, bit: usize) -> I32X8 {
  round_shift(w0 * in0 + w1 * in1, bit)
}

#[target_feature(enable = "avx2")]
#[inline]
fn clamp_value(value: I32X8, bit: usize) -> I32X8 {
  let limit = 1 << (bit - 1);
  value.clamp(-limit, limit - 1)
}

impl_inverse_1d!(I32X8, target_feature(enable = "avx2"));

type InvTxfmFn = unsafe fn(input: &[I32X8], output: &mut [I32X8], range: usize);

/// By type and by the binary logarithm of the size, the first one is 4.
static INV_TXFM_FNS: [[Option<InvTxfmFn>; 5]; 5] = [
  [Some(av1_idct4), Some(av1_idct8), Some(av1_idct16), Some(av1_idct32), Some(av1_idct64)],
  [Some(av1_iadst4), Some(av1_iadst8), Some(av1_iadst16), None, None],
  [Some(av1_iflipadst4), Some(av1_iflipadst8), Some(av1_iflipadst16), None, None],
  [Some(av1_iidentity4), Some(av1_iidentity8), Some(av1_iidentity16), Some(av1_iidentity32), None],
  [Some(av1_iwht4), None, None, None, None],
];

/// The transform of the portable code, on 8 rows and then on 8 columns at a time.
#[target_feature(enable = "avx2")]
pub fn inverse_transform_add<T: Pixel>(
  input: &[T::Coeff], output: &mut PlaneRegionMut<'_, T>, tx_size: TxSize,
  tx_type: TxType, bd: usize,
) {
  let (width, height) = (tx_size.width(), tx_size.height());
  let tx_types_1d = get_1d_tx_types(tx_type);
  let function = |kind: usize, log2: usize| {
    INV_TXFM_FNS[kind][log2 - 2].expect("no transform of this type and size")
  };
  let row_transform = function(tx_types_1d.1 as usize, tx_size.width_log2());
  let column_transform = function(tx_types_1d.0 as usize, tx_size.height_log2());
  let lossless = tx_type == TxType::WHT_WHT;
  let narrow = tx_size.rect_ratio_log2().abs() == 1;

  // transforms of 64 points have coefficients for the first 32 only, the others stay zero
  let (coded_width, coded_height) = (width.min(32), height.min(32));
  let input = &input[..coded_width * coded_height];

  // `height` vectors for every 8 columns
  let mut storage = [MaybeUninit::uninit(); BLOCK];
  let columns = zeroed(&mut storage, height * width.div_ceil(LANES));

  let range = bd + 8;
  for top in (0..coded_height).step_by(LANES) {
    let mut storage = [MaybeUninit::uninit(); 64];
    let coefficients = zeroed(&mut storage, width);
    let mut empty = true;
    for (vector, column) in
      coefficients.iter_mut().zip(input.chunks_exact(coded_height))
    {
      let source = &column[top..][..LANES.min(coded_height)];
      let mut lanes = [0; LANES];
      if let Ok(source) = <&[T::Coeff; LANES]>::try_from(source) {
        lanes = source.map(i32::cast_from);
      } else {
        for (lane, &value) in lanes.iter_mut().zip(source) {
          *lane = i32::cast_from(value);
        }
      }
      let raw = I32X8::from(lanes);
      if raw.is_zero() {
        continue;
      }
      empty = false;
      let value = if narrow {
        round_shift(INV_SQRT2 * raw, SQRT2_BITS)
      } else if lossless {
        raw >> 2
      } else {
        raw
      };
      *vector = clamp_value(value, range);
    }
    // every transform turns zeros into zeros
    if empty {
      continue;
    }

    let mut storage = [MaybeUninit::uninit(); 64];
    let transformed = zeroed(&mut storage, width);
    // SAFETY: this function runs only with AVX2.
    unsafe { row_transform(coefficients, transformed, range) };
    for left in (0..width).step_by(LANES) {
      let group = &mut columns[left / LANES * height..][..height];
      transpose_square(transformed, left, group, top);
    }
  }

  let range = cmp::max(bd + 6, 16);
  let shift = INV_INTERMEDIATE_SHIFTS[tx_size as usize];
  let max = (1 << bd) - 1;
  for left in (0..width).step_by(LANES) {
    let group = &mut columns[left / LANES * height..][..height];
    for vector in group.iter_mut() {
      *vector = clamp_value(round_shift(*vector, shift), range);
    }
    let mut storage = [MaybeUninit::uninit(); 64];
    let residual = zeroed(&mut storage, height);
    // SAFETY: this function runs only with AVX2.
    unsafe { column_transform(group, residual, range) };

    for (row, &residual) in output.rows_iter_mut().zip(residual.iter()) {
      let residual = if lossless { residual } else { round_shift(residual, 4) };
      let pixels = &mut row[left..][..LANES.min(width)];
      if let Ok(pixels) = <&mut [T; LANES]>::try_from(&mut *pixels) {
        let sum = I32X8::from(pixels.map(|pixel| pixel.as_())) + residual;
        let lanes: [i32; LANES] = sum.clamp(0, max).into();
        *pixels = lanes.map(T::cast_from);
      } else {
        let lanes: [i32; LANES] = residual.into();
        for (pixel, residual) in pixels.iter_mut().zip(lanes) {
          let value: i32 = (*pixel).as_();
          *pixel = T::cast_from(clamp(value + residual, 0, max));
        }
      }
    }
  }
}
