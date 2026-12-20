//! Runtime CPU feature detection. With the `std` feature `is_x86_feature_detected!` answers; without it `cpuid` is read
//! directly (once, cached), so a `no_std` build still picks the AVX2 kernels at run time instead of needing
//! `-C target-cpu`. `cpu_has!("avx2")` takes the feature names listed in the macro below.

#[cfg(all(not(feature = "std"), any(target_arch = "x86", target_arch = "x86_64")))]
#[allow(dead_code, reason = "which features are asked for depends on the enabled codecs")]
mod detect {
    #[cfg(target_arch = "x86")]
    use core::arch::x86::{__cpuid, __cpuid_count};
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::{__cpuid, __cpuid_count};
    use core::sync::atomic::{AtomicU32, Ordering};

    const KNOWN: u32 = 1 << 31;
    const AVX2: u32 = 1;
    const FMA: u32 = 1 << 1;
    const BMI1: u32 = 1 << 2;
    const BMI2: u32 = 1 << 3;
    const LZCNT: u32 = 1 << 4;
    const PCLMULQDQ: u32 = 1 << 5;
    const SSE41: u32 = 1 << 6;

    const CPUID_1_ECX_PCLMULQDQ: u32 = 1 << 1;
    const CPUID_1_ECX_SSE41: u32 = 1 << 19;
    const CPUID_1_ECX_FMA: u32 = 1 << 12;
    const CPUID_1_ECX_OSXSAVE: u32 = 1 << 27;
    const CPUID_1_ECX_AVX: u32 = 1 << 28;
    const CPUID_7_EBX_BMI1: u32 = 1 << 3;
    const CPUID_7_EBX_AVX2: u32 = 1 << 5;
    const CPUID_7_EBX_BMI2: u32 = 1 << 8;
    const CPUID_EXT_ECX_LZCNT: u32 = 1 << 5;
    const EXT_LEAF_LZCNT: u32 = 0x8000_0001;
    const XCR0_SSE_AVX_STATE: u64 = 0b110;

    static CACHE: AtomicU32 = AtomicU32::new(0);

    #[target_feature(enable = "xsave")]
    unsafe fn xcr0() -> u64 {
        // SAFETY: the caller checked that the CPU has XSAVE.
        unsafe { core::arch::x86_64::_xgetbv(0) }
    }

    fn probe() -> u32 {
        let max_leaf = __cpuid(0).eax;
        let leaf1 = __cpuid(1);
        let mut bits = KNOWN;
        let flag = |present: bool, bit: u32| if present { bit } else { 0 };
        bits |= flag(leaf1.ecx & CPUID_1_ECX_SSE41 != 0, SSE41);
        bits |= flag(leaf1.ecx & CPUID_1_ECX_PCLMULQDQ != 0, PCLMULQDQ);
        // the OS has to save the YMM registers, otherwise AVX instructions fault
        #[cfg(target_arch = "x86_64")]
        let avx_usable = leaf1.ecx & CPUID_1_ECX_OSXSAVE != 0
            && leaf1.ecx & CPUID_1_ECX_AVX != 0
            // SAFETY: OSXSAVE is set, so `xgetbv` exists.
            && unsafe { xcr0() } & XCR0_SSE_AVX_STATE == XCR0_SSE_AVX_STATE;
        #[cfg(target_arch = "x86")]
        let avx_usable = false;
        bits |= flag(avx_usable && leaf1.ecx & CPUID_1_ECX_FMA != 0, FMA);
        if max_leaf >= 7 {
            let leaf7 = __cpuid_count(7, 0);
            bits |= flag(avx_usable && leaf7.ebx & CPUID_7_EBX_AVX2 != 0, AVX2);
            bits |= flag(leaf7.ebx & CPUID_7_EBX_BMI1 != 0, BMI1);
            bits |= flag(leaf7.ebx & CPUID_7_EBX_BMI2 != 0, BMI2);
        }
        if __cpuid(0x8000_0000).eax >= EXT_LEAF_LZCNT {
            bits |= flag(__cpuid(EXT_LEAF_LZCNT).ecx & CPUID_EXT_ECX_LZCNT != 0, LZCNT);
        }
        bits
    }

    fn bits() -> u32 {
        let cached = CACHE.load(Ordering::Relaxed);
        if cached != 0 {
            return cached;
        }
        let bits = probe();
        CACHE.store(bits, Ordering::Relaxed);
        bits
    }

    pub(crate) fn avx2() -> bool {
        bits() & AVX2 != 0
    }
    pub(crate) fn fma() -> bool {
        bits() & FMA != 0
    }
    pub(crate) fn bmi1() -> bool {
        bits() & BMI1 != 0
    }
    pub(crate) fn bmi2() -> bool {
        bits() & BMI2 != 0
    }
    pub(crate) fn lzcnt() -> bool {
        bits() & LZCNT != 0
    }
    pub(crate) fn pclmulqdq() -> bool {
        bits() & PCLMULQDQ != 0
    }
    pub(crate) fn sse4_1() -> bool {
        bits() & SSE41 != 0
    }
}

#[cfg(all(not(feature = "std"), any(target_arch = "x86", target_arch = "x86_64")))]
pub(crate) use detect::*;

#[cfg(feature = "std")]
#[cfg_attr(
    not(any(target_arch = "x86", target_arch = "x86_64")),
    allow(unused_macros, unused_imports, reason = "only x86 code asks")
)]
macro_rules! cpu_has {
    ($feature:tt) => {
        ::std::is_x86_feature_detected!($feature)
    };
}

#[cfg(not(feature = "std"))]
#[cfg_attr(
    not(any(target_arch = "x86", target_arch = "x86_64")),
    allow(unused_macros, unused_imports, reason = "only x86 code asks")
)]
macro_rules! cpu_has {
    ("avx2") => {
        $crate::cpu::avx2()
    };
    ("fma") => {
        $crate::cpu::fma()
    };
    ("bmi1") => {
        $crate::cpu::bmi1()
    };
    ("bmi2") => {
        $crate::cpu::bmi2()
    };
    ("lzcnt") => {
        $crate::cpu::lzcnt()
    };
    ("pclmulqdq") => {
        $crate::cpu::pclmulqdq()
    };
    ("sse4.1") => {
        $crate::cpu::sse4_1()
    };
}

#[cfg_attr(
    not(any(target_arch = "x86", target_arch = "x86_64")),
    allow(unused_macros, unused_imports, reason = "only x86 code asks")
)]
pub(crate) use cpu_has;
