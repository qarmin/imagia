// The AVX2 kernels against the portable ones of rav1e on random blocks.

use std::mem::MaybeUninit;

use crate::rav1e::cpu_features::CpuFeatureLevel;
use crate::rav1e::dist::{cdef_dist_kernel, get_sad, get_satd, get_weighted_sse};
use crate::rav1e::frame::{AsRegion, Plane, PlaneOffset};
use crate::rav1e::mc::{put_8tap, prep_8tap, FilterMode};
use crate::rav1e::tiling::{Area, PlaneRegionMut};
use crate::rav1e::transform::{forward_transform, get_valid_txfm_types, inverse_transform_add, TxSize};
use crate::rav1e::util::{CastFromPrimitive, Coefficient, Pixel};

const SIDE: usize = 128;
const PADDING: usize = 16;

struct Random(u64);

impl Random {
  fn next(&mut self) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    self.0 >> 16
  }

  /// One of `0..end`, the ends of the range more often than the rest.
  fn below(&mut self, end: usize) -> usize {
    match self.next() % 8 {
      0 => 0,
      1 => end - 1,
      _ => self.next() as usize % end,
    }
  }

  fn signed(&mut self, limit: i32) -> i32 {
    self.below(2 * limit as usize + 1) as i32 - limit
  }

  fn plane<T: Pixel>(&mut self, bit_depth: usize) -> Plane<T> {
    let mut plane = Plane::new(SIDE, SIDE, 0, 0, PADDING, PADDING);
    for pixel in plane.data.iter_mut() {
      *pixel = T::cast_from(self.below(1 << bit_depth) as i32);
    }
    plane
  }

  /// A copy of `plane` that differs by a few steps.
  fn similar<T: Pixel>(&mut self, plane: &Plane<T>, bit_depth: usize) -> Plane<T> {
    let mut copy = plane.clone();
    for pixel in copy.data.iter_mut() {
      let value: i32 = (*pixel).into();
      *pixel = T::cast_from((value + self.signed(9)).clamp(0, (1 << bit_depth) - 1));
    }
    copy
  }
}

/// The level to compare with the portable one, `None` when this CPU does not have it.
fn vectors() -> Option<CpuFeatureLevel> {
  let level = CpuFeatureLevel::default();
  level.has_avx2().then_some(level)
}

const SIZES: [TxSize; TxSize::TX_SIZES_ALL] = {
  use TxSize::*;
  [
    TX_4X4, TX_8X8, TX_16X16, TX_32X32, TX_64X64, TX_4X8, TX_8X4, TX_8X16, TX_16X8, TX_16X32, TX_32X16, TX_32X64, TX_64X32, TX_4X16,
    TX_16X4, TX_8X32, TX_32X8, TX_16X64, TX_64X16,
  ]
};

fn check_transforms<T: Pixel>(bit_depth: usize) {
  let Some(avx2) = vectors() else { return };
  let mut random = Random(0x1234_5678_9abc_def1 + bit_depth as u64);
  for size in SIZES {
    for &kind in get_valid_txfm_types(size) {
      for round in 0..12 {
        let area = size.width() * size.height();
        let limit = if round % 3 == 0 { 20 } else { (1 << bit_depth) - 1 };
        let residual: Vec<i16> = (0..area).map(|_| random.signed(limit) as i16).collect();
        let forward = |cpu| {
          let mut output = vec![MaybeUninit::new(T::Coeff::cast_from(-1)); area];
          forward_transform(&residual, &mut output, size.width(), size, kind, bit_depth, cpu);
          output.into_iter().map(|v| unsafe { v.assume_init() }).collect::<Vec<T::Coeff>>()
        };
        let coefficients = forward(CpuFeatureLevel::RUST);
        assert_eq!(coefficients, forward(avx2), "forward {size:?} {kind:?} {bit_depth}");

        // the coefficients of a residual, and sparse ones that no residual has
        // (8-bit pictures take every `i16`, the products of the portable code overflow for deeper ones)
        let limit = if bit_depth == 8 { i32::from(i16::MAX) } else { 4 << bit_depth };
        let sparse = (0..area).map(|_| if random.next() % 9 == 0 { random.signed(limit) } else { 0 });
        let sparse: Vec<T::Coeff> = sparse.map(T::Coeff::cast_from).collect();
        let target: Plane<T> = random.plane(bit_depth);
        for input in [&coefficients, &sparse] {
          let inverse = |cpu| {
            let mut plane = target.clone();
            let area = Area::Rect { x: 8, y: 4, width: size.width(), height: size.height() };
            inverse_transform_add(input, &mut plane.region_mut(area), 0, size, kind, bit_depth, cpu);
            plane.data.to_vec()
          };
          assert_eq!(inverse(CpuFeatureLevel::RUST), inverse(avx2), "inverse {size:?} {kind:?} {bit_depth}");
        }
      }
    }
  }
}

#[test]
fn transforms_match() {
  check_transforms::<u8>(8);
  check_transforms::<u16>(10);
  check_transforms::<u16>(12);
}

fn check_interpolation<T: Pixel>(bit_depth: usize) {
  let Some(avx2) = vectors() else { return };
  let mut random = Random(0xfeed_beef_1357 + bit_depth as u64);
  let source: Plane<T> = random.plane(bit_depth);
  for width in [2, 4, 8, 16, 64, 128] {
    for height in [2, 4, 8, 32, 128] {
      for (col, row) in [(0, 0), (0, 5), (9, 0), (8, 8), (15, 1), (1, 15)] {
        for mode_x in [FilterMode::REGULAR, FilterMode::SMOOTH, FilterMode::SHARP, FilterMode::BILINEAR] {
          let mode_y = [FilterMode::REGULAR, FilterMode::SHARP][random.below(2)];
          let place = PlaneOffset { x: random.signed(3) as isize, y: random.signed(3) as isize };
          let what = format!("{width}x{height} {col} {row} {mode_x:?} {mode_y:?} {bit_depth}");
          let put = |cpu| {
            let mut target: Plane<T> = Plane::new(SIDE, SIDE, 0, 0, PADDING, PADDING);
            put_8tap(
              &mut target.as_region_mut(), source.slice(place), width, height, col, row, mode_x, mode_y, bit_depth, cpu,
            );
            target.data.to_vec()
          };
          assert_eq!(put(CpuFeatureLevel::RUST), put(avx2), "put {what}");
          let prep = |cpu| {
            let mut target = vec![0; width * height];
            prep_8tap(&mut target, source.slice(place), width, height, col, row, mode_x, mode_y, bit_depth, cpu);
            target
          };
          assert_eq!(prep(CpuFeatureLevel::RUST), prep(avx2), "prep {what}");
        }
      }
    }
  }
}

#[test]
fn interpolation_matches() {
  check_interpolation::<u8>(8);
  check_interpolation::<u16>(10);
  check_interpolation::<u16>(12);
}

fn check_distortion<T: Pixel>(bit_depth: usize) {
  let Some(avx2) = vectors() else { return };
  let mut random = Random(0xabcd_0123 + bit_depth as u64);
  for round in 0..60 {
    let first: Plane<T> = random.plane(bit_depth);
    let second = if round % 2 == 0 { random.similar(&first, bit_depth) } else { random.plane(bit_depth) };
    let at = Area::StartingAt { x: random.below(4) as isize, y: random.below(4) as isize };
    let (first, second) = (first.region(at), second.region(at));
    for (w, h) in [(4, 4), (8, 4), (4, 8), (8, 8), (16, 8), (64, 64), (124, 120), (12, 20), (20, 12), (31, 9), (37, 24)] {
      let what = format!("{w}x{h} {bit_depth}");
      let sad = |cpu| get_sad(&first, &second, w, h, bit_depth, cpu);
      assert_eq!(sad(CpuFeatureLevel::RUST), sad(avx2), "sad {what}");
      let satd = |cpu| get_satd(&first, &second, w, h, bit_depth, cpu);
      assert_eq!(satd(CpuFeatureLevel::RUST), satd(avx2), "satd {what}");
      let stride = w.div_ceil(4) + 1;
      let scale: Vec<u32> = (0..stride * h.div_ceil(4)).map(|_| random.below(1 << 16) as u32).collect();
      let sse = |cpu| get_weighted_sse(&first, &second, &scale, stride, w, h, bit_depth, cpu);
      assert_eq!(sse(CpuFeatureLevel::RUST), sse(avx2), "weighted sse {what}");
    }
    for (w, h) in [(8, 8), (8, 4), (4, 8), (5, 7), (8, 3)] {
      let distortion = |cpu| cdef_dist_kernel(&first, &second, w, h, bit_depth, cpu);
      assert_eq!(distortion(CpuFeatureLevel::RUST), distortion(avx2), "cdef distortion {w}x{h} {bit_depth}");
    }
  }
}

#[test]
fn distortion_matches() {
  check_distortion::<u8>(8);
  check_distortion::<u16>(10);
  check_distortion::<u16>(12);
}

fn check_cdef<T: Pixel>(bit_depth: usize) {
  let Some(avx2) = vectors() else { return };
  let mut random = Random(0x5555_7777 + bit_depth as u64);
  let shift = bit_depth - 8;
  for round in 0..4000 {
    // smooth contents, or the filter leaves everything as it is
    let base = random.below(1 << bit_depth) as i32;
    let spread = [3, 20, 1 << bit_depth][random.below(3)];
    let mut source: Plane<T> = Plane::new(24, 24, 0, 0, 0, 0);
    for pixel in source.data.iter_mut() {
      *pixel = T::cast_from((base + random.signed(spread)).clamp(0, (1 << bit_depth) - 1));
    }
    let (xdec, ydec) = [(0, 0), (1, 0), (1, 1)][round % 3];
    let primary = (random.below(16) << shift) as i32;
    let secondary = ([0, 1, 2, 4][random.below(4)] << shift) as i32;
    let damping = (2 + random.below(5) + shift) as i32;
    let direction = random.below(8);
    let edges = random.below(16) as u8;
    let filter = |cpu| {
      let mut target: Plane<T> = Plane::new(8, 8, 0, 0, 0, 0);
      let stride = source.cfg.stride;
      let input = source.data[source.cfg.yorigin * stride + source.cfg.xorigin..][8 * stride + 8..].as_ptr();
      // SAFETY: the block starts 8 rows and columns inside of 24x24 pixels.
      unsafe {
        crate::rav1e::cdef::rust::cdef_filter_block(
          &mut target.as_region_mut(), input, stride as isize, primary, secondary, direction, damping, bit_depth, xdec, ydec, edges, cpu,
        );
      }
      target.data.to_vec()
    };
    assert_eq!(
      filter(CpuFeatureLevel::RUST),
      filter(avx2),
      "{primary} {secondary} {direction} {damping} {edges} {xdec}{ydec} {bit_depth}"
    );
  }
}

#[test]
fn cdef_matches() {
  check_cdef::<u8>(8);
  check_cdef::<u16>(10);
  check_cdef::<u16>(12);
}
