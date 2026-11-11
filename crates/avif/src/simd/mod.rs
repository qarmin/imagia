//! Runtime-dispatched SIMD kernels for the vendored rav1d. Every kernel must stay bit-exact with its scalar original.

#[cfg(target_arch = "x86_64")]
pub(crate) mod cdef_avx2;
#[cfg(target_arch = "x86_64")]
pub(crate) mod wiener_avx2;

/// Entry point for the differential fuzz target (feature `fuzzing`).
#[cfg(all(feature = "fuzzing", target_arch = "x86_64"))]
#[doc(hidden)]
pub fn fuzz_cdef_avx2(data: &[u8]) {
    cdef_avx2::check_against_reference(data);
}

/// Entry point for the differential fuzz target of the Wiener passes (feature `fuzzing`).
#[cfg(all(feature = "fuzzing", target_arch = "x86_64"))]
#[doc(hidden)]
pub fn fuzz_wiener_avx2(data: &[u8]) {
    wiener_avx2::check_against_reference(data);
}
