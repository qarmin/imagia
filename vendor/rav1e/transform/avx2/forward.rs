// `forward_transform` for AVX2.

use std::arch::x86_64::*;
use std::mem::MaybeUninit;

use super::{transpose_square, zeroed, BLOCK, I32X8, LANES};
use crate::rav1e::transform::forward_shared::*;
use crate::rav1e::transform::{valid_av1_transform, TxSize, TxType};
use crate::rav1e::util::Coefficient;

type TxfmFunc = unsafe fn(&mut [I32X8]);

impl_1d_tx!(target_feature(enable = "avx2"), unsafe);

impl TxOperations for I32X8 {
  #[target_feature(enable = "avx2")]
  #[inline]
  unsafe fn zero() -> Self {
    Self::default()
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  unsafe fn tx_mul<const SHIFT: i32>(self, mul: i32) -> Self {
    Self(_mm256_mullo_epi32(self.0, _mm256_set1_epi32(mul))).round_shift(SHIFT)
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  unsafe fn rshift1(self) -> Self {
    let negative = _mm256_srai_epi32::<31>(self.0);
    Self(_mm256_srai_epi32::<1>(_mm256_sub_epi32(self.0, negative)))
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  unsafe fn add(self, b: Self) -> Self {
    Self(_mm256_add_epi32(self.0, b.0))
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  unsafe fn sub(self, b: Self) -> Self {
    Self(_mm256_sub_epi32(self.0, b.0))
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  unsafe fn add_avg(self, b: Self) -> Self {
    Self(_mm256_srai_epi32::<1>(_mm256_add_epi32(self.0, b.0)))
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  unsafe fn sub_avg(self, b: Self) -> Self {
    Self(_mm256_srai_epi32::<1>(_mm256_sub_epi32(self.0, b.0)))
  }
}

/// `av1_round_shift_array` for a shift of the configuration, whose sign is the opposite.
#[target_feature(enable = "avx2")]
#[inline]
fn shift_all(vectors: &mut [I32X8], left: i8) {
  let left = i32::from(left);
  if left == 0 {
    return;
  }
  for vector in vectors {
    *vector = if left > 0 { vector.shift_left(left) } else { vector.round_shift(-left) };
  }
}

/// The transform of the portable code, on 8 columns and then on 8 rows at a time.
///
/// # Panics
///
/// - If called with an invalid combination of `tx_size` and `tx_type`
#[target_feature(enable = "avx2")]
pub fn forward_transform<T: Coefficient>(
  input: &[i16], output: &mut [MaybeUninit<T>], stride: usize,
  tx_size: TxSize, tx_type: TxType, bd: usize,
) {
  assert!(valid_av1_transform(tx_size, tx_type));
  let (width, height) = (tx_size.width(), tx_size.height());
  let cfg = Txfm2DFlipCfg::fwd(tx_type, tx_size, bd);
  let column_transform = get_func(cfg.txfm_type_col);
  let row_transform = get_func(cfg.txfm_type_row);

  // `width` vectors for every 8 rows
  let mut storage = [MaybeUninit::uninit(); BLOCK];
  let rows = zeroed(&mut storage, width * height.div_ceil(LANES));

  for left in (0..width).step_by(LANES) {
    let lanes = LANES.min(width);
    let mut storage = [MaybeUninit::uninit(); 64];
    let columns = zeroed(&mut storage, height);
    for (r, vector) in columns.iter_mut().enumerate() {
      let source = if cfg.ud_flip { height - r - 1 } else { r };
      let samples = &input[source * stride + left..][..lanes];
      let mut values = [0; LANES];
      if let Ok(samples) = <&[i16; LANES]>::try_from(samples) {
        values = samples.map(i32::from);
      } else {
        for (value, &sample) in values.iter_mut().zip(samples) {
          *value = i32::from(sample);
        }
      }
      *vector = values.into();
    }

    shift_all(columns, cfg.shift[0]);
    // SAFETY: this function runs only with AVX2.
    unsafe { column_transform(columns) };
    shift_all(columns, cfg.shift[1]);

    for top in (0..height).step_by(LANES) {
      let group = &mut rows[top / LANES * width..][..width];
      transpose_square(columns, top, group, left);
    }
  }

  // the coefficients are stored by columns, in squares of at most 32x32: the first 32 rows come first, then the first 32 columns
  let output_stride = height.min(32);
  for top in (0..height).step_by(LANES) {
    let vectors = &mut rows[top / LANES * width..][..width];
    if cfg.lr_flip {
      vectors.reverse();
    }
    // SAFETY: this function runs only with AVX2.
    unsafe { row_transform(vectors) };
    shift_all(vectors, cfg.shift[2]);

    let below = if top >= 32 { output_stride * width.min(32) } else { 0 };
    for (c, &vector) in vectors.iter().enumerate() {
      let start = below + height * (c & !31) + (c & 31) * output_stride + (top & 31);
      let lanes: [i32; LANES] = vector.into();
      let target = &mut output[start..][..LANES.min(height)];
      if let Ok(target) = <&mut [MaybeUninit<T>; LANES]>::try_from(&mut *target) {
        *target = lanes.map(|value| MaybeUninit::new(T::cast_from(value)));
      } else {
        for (coefficient, value) in target.iter_mut().zip(lanes) {
          coefficient.write(T::cast_from(value));
        }
      }
    }
  }
}
