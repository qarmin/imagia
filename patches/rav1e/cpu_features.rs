// rav1e has no SIMD in Rust: its fast paths are NASM/NEON assembly, which is not vendored (no C toolchain), so only the portable level exists.

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Default)]
pub enum CpuFeatureLevel {
  #[default]
  RUST,
}
