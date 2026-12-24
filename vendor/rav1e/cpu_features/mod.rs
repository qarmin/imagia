// The levels of imagia: the portable code, and AVX2 (Rust intrinsics and `avx2_dispatch!`). The assembly of rav1e is not vendored.

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd)]
pub enum CpuFeatureLevel {
  RUST,
  #[cfg(target_arch = "x86_64")]
  AVX2,
}

impl CpuFeatureLevel {
  #[cfg(target_arch = "x86_64")]
  #[inline]
  pub fn has_avx2(self) -> bool {
    self >= Self::AVX2
  }
}

impl Default for CpuFeatureLevel {
  fn default() -> Self {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
      return Self::AVX2;
    }
    Self::RUST
  }
}
