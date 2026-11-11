//! Runtime-dispatched SIMD kernels for the vendored rav1d. Every kernel must stay bit-exact with its scalar original.

#[cfg(target_arch = "x86_64")]
pub(crate) mod cdef_avx2;
