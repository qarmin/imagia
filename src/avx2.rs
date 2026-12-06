//! Runs a closure with AVX2 and FMA enabled when the CPU has them, so the autovectoriser uses 256-bit lanes (no result changes: Rust never fuses multiply-adds on its own).

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn run_avx2<R>(f: impl FnOnce() -> R) -> R {
    f()
}

#[inline]
pub(crate) fn with_avx2<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
        // SAFETY: AVX2 and FMA were detected on this CPU.
        return unsafe { run_avx2(f) };
    }
    f()
}
