//! Floating point maths for `no_std` builds: `core` has no `sqrt`, `exp`, `sin` and the like, so this trait gives `f32`
//! and `f64` the same method names on top of `libm`. With the `std` feature the module does not exist and the inherent
//! methods of the standard library are used, so the std build is unchanged.

#[allow(dead_code, reason = "which functions are needed depends on the enabled codecs")]
pub(crate) trait FloatMath: Sized {
    fn sqrt(self) -> Self;
    fn cbrt(self) -> Self;
    fn powf(self, n: Self) -> Self;
    fn powi(self, n: i32) -> Self;
    fn exp(self) -> Self;
    fn exp2(self) -> Self;
    fn ln(self) -> Self;
    fn log2(self) -> Self;
    fn log10(self) -> Self;
    fn log(self, base: Self) -> Self;
    fn sin(self) -> Self;
    fn cos(self) -> Self;
    fn tan(self) -> Self;
    fn sin_cos(self) -> (Self, Self);
    fn asin(self) -> Self;
    fn acos(self) -> Self;
    fn atan(self) -> Self;
    fn atan2(self, other: Self) -> Self;
    fn sinh(self) -> Self;
    fn cosh(self) -> Self;
    fn tanh(self) -> Self;
    fn hypot(self, other: Self) -> Self;
    fn floor(self) -> Self;
    fn ceil(self) -> Self;
    fn round(self) -> Self;
    fn round_ties_even(self) -> Self;
    fn trunc(self) -> Self;
    fn fract(self) -> Self;
    fn abs(self) -> Self;
    fn signum(self) -> Self;
    fn mul_add(self, a: Self, b: Self) -> Self;
    fn rem_euclid(self, rhs: Self) -> Self;
    fn copysign(self, sign: Self) -> Self;
}

macro_rules! float_math {
    ($t:ident, $sqrt:ident, $cbrt:ident, $pow:ident, $exp:ident, $exp2:ident, $log:ident, $log2:ident, $log10:ident, $sin:ident, $cos:ident, $tan:ident, $asin:ident, $acos:ident, $atan:ident, $atan2:ident, $sinh:ident, $cosh:ident, $tanh:ident, $hypot:ident, $floor:ident, $ceil:ident, $round:ident, $rint:ident, $trunc:ident, $fma:ident, $copysign:ident, $fabs:ident) => {
        impl FloatMath for $t {
            fn sqrt(self) -> Self {
                libm::$sqrt(self)
            }
            fn cbrt(self) -> Self {
                libm::$cbrt(self)
            }
            fn powf(self, n: Self) -> Self {
                libm::$pow(self, n)
            }
            // repeated squaring like compiler-rt's `__powi`, which the standard library's `powi` compiles to
            fn powi(self, n: i32) -> Self {
                let mut base = self;
                let mut e = n.unsigned_abs();
                let mut r: Self = 1.0;
                loop {
                    if e & 1 != 0 {
                        r *= base;
                    }
                    e >>= 1;
                    if e == 0 {
                        break;
                    }
                    base *= base;
                }
                if n < 0 { 1.0 / r } else { r }
            }
            fn exp(self) -> Self {
                libm::$exp(self)
            }
            fn exp2(self) -> Self {
                libm::$exp2(self)
            }
            fn ln(self) -> Self {
                libm::$log(self)
            }
            fn log2(self) -> Self {
                libm::$log2(self)
            }
            fn log10(self) -> Self {
                libm::$log10(self)
            }
            fn log(self, base: Self) -> Self {
                libm::$log(self) / libm::$log(base)
            }
            fn sin(self) -> Self {
                libm::$sin(self)
            }
            fn cos(self) -> Self {
                libm::$cos(self)
            }
            fn tan(self) -> Self {
                libm::$tan(self)
            }
            fn sin_cos(self) -> (Self, Self) {
                (libm::$sin(self), libm::$cos(self))
            }
            fn asin(self) -> Self {
                libm::$asin(self)
            }
            fn acos(self) -> Self {
                libm::$acos(self)
            }
            fn atan(self) -> Self {
                libm::$atan(self)
            }
            fn atan2(self, other: Self) -> Self {
                libm::$atan2(self, other)
            }
            fn sinh(self) -> Self {
                libm::$sinh(self)
            }
            fn cosh(self) -> Self {
                libm::$cosh(self)
            }
            fn tanh(self) -> Self {
                libm::$tanh(self)
            }
            fn hypot(self, other: Self) -> Self {
                libm::$hypot(self, other)
            }
            fn floor(self) -> Self {
                libm::$floor(self)
            }
            fn ceil(self) -> Self {
                libm::$ceil(self)
            }
            fn round(self) -> Self {
                libm::$round(self)
            }
            fn round_ties_even(self) -> Self {
                libm::$rint(self)
            }
            fn trunc(self) -> Self {
                libm::$trunc(self)
            }
            fn fract(self) -> Self {
                self - libm::$trunc(self)
            }
            fn abs(self) -> Self {
                libm::$fabs(self)
            }
            fn signum(self) -> Self {
                if self.is_nan() {
                    self
                } else {
                    libm::$copysign(1.0, self)
                }
            }
            fn mul_add(self, a: Self, b: Self) -> Self {
                libm::$fma(self, a, b)
            }
            fn rem_euclid(self, rhs: Self) -> Self {
                let r = self % rhs;
                if r < 0.0 { r + rhs.abs() } else { r }
            }
            fn copysign(self, sign: Self) -> Self {
                libm::$copysign(self, sign)
            }
        }
    };
}

float_math!(
    f32, sqrtf, cbrtf, powf, expf, exp2f, logf, log2f, log10f, sinf, cosf, tanf, asinf, acosf, atanf, atan2f, sinhf,
    coshf, tanhf, hypotf, floorf, ceilf, roundf, rintf, truncf, fmaf, copysignf, fabsf
);
float_math!(
    f64, sqrt, cbrt, pow, exp, exp2, log, log2, log10, sin, cos, tan, asin, acos, atan, atan2, sinh, cosh, tanh, hypot,
    floor, ceil, round, rint, trunc, fma, copysign, fabs
);

#[cfg(test)]
mod tests {
    use super::FloatMath;

    fn close(a: f64, b: f64, ulps: f64) {
        let tolerance = b.abs().max(1e-300) * f64::EPSILON * ulps;
        assert!((a - b).abs() <= tolerance, "{a} vs {b}");
    }

    #[test]
    fn libm_agrees_with_std() {
        for &x in &[0.0f64, 0.3, 1.0, 2.5, 17.25, 1000.5, -0.75, -3.5] {
            assert_eq!(FloatMath::floor(x), x.floor());
            assert_eq!(FloatMath::ceil(x), x.ceil());
            assert_eq!(FloatMath::round(x), x.round());
            assert_eq!(FloatMath::trunc(x), x.trunc());
            assert_eq!(FloatMath::abs(x), x.abs());
            assert_eq!(FloatMath::signum(x), x.signum());
            assert_eq!(FloatMath::round_ties_even(x), x.round_ties_even());
            assert_eq!(FloatMath::rem_euclid(x, 1.5), x.rem_euclid(1.5));
            assert_eq!(FloatMath::powi(x, 3), x.powi(3));
            assert_eq!(FloatMath::powi(x, -2), x.powi(-2));
            if x >= 0.0 {
                assert_eq!(FloatMath::sqrt(x), x.sqrt());
                close(FloatMath::cbrt(x), x.cbrt(), 2.0);
            }
            if x > 0.0 {
                close(FloatMath::ln(x), x.ln(), 2.0);
                close(FloatMath::log2(x), x.log2(), 2.0);
                close(FloatMath::log10(x), x.log10(), 2.0);
                close(FloatMath::powf(x, 1.7), x.powf(1.7), 4.0);
            }
            close(FloatMath::sin(x), x.sin(), 4.0);
            close(FloatMath::cos(x), x.cos(), 4.0);
            close(FloatMath::exp(x.min(20.0)), x.min(20.0).exp(), 4.0);
            close(FloatMath::atan2(x, 1.25), x.atan2(1.25), 4.0);
            let (s, c) = FloatMath::sin_cos(x);
            close(s, x.sin(), 4.0);
            close(c, x.cos(), 4.0);
        }
    }

    #[test]
    fn libm_agrees_with_std_for_f32() {
        for &x in &[0.0f32, 0.3, 1.0, 2.5, 17.25, -0.75, -3.5] {
            assert_eq!(FloatMath::floor(x), x.floor());
            assert_eq!(FloatMath::round(x), x.round());
            assert_eq!(FloatMath::powi(x, 2), x.powi(2));
            if x >= 0.0 {
                assert_eq!(FloatMath::sqrt(x), x.sqrt());
            }
            assert!((FloatMath::sin(x) - x.sin()).abs() < 2e-6);
            assert!((FloatMath::exp(x) - x.exp()).abs() <= x.exp() * 4e-7);
        }
    }
}
