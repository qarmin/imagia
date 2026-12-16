// Only the portable code paths exist in the vendored tree (no assembly, no intrinsics dispatch).

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Default)]
pub enum CpuFeatureLevel {
  #[default]
  RUST,
}
