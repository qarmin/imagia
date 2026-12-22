//! Resampling kernels beyond the ones `fast_image_resize` ships, named after their `ImageMagick` counterparts.

use core::f64::consts::PI;

use fast_image_resize::{Filter as Kernel, FilterType};

const WINDOWED_SINC_SUPPORT: f64 = 3.0;
const ROBIDOUX_B: f64 = 0.370_959_6;
const ROBIDOUX_C: f64 = 0.314_520_2;

fn sinc(x: f64) -> f64 {
    if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

fn keys_cubic(x: f64, b: f64, c: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        ((12.0 - 9.0 * b - 6.0 * c) * x.powi(3) + (-18.0 + 12.0 * b + 6.0 * c) * x.powi(2) + (6.0 - 2.0 * b)) / 6.0
    } else if x < 2.0 {
        ((-b - 6.0 * c) * x.powi(3)
            + (6.0 * b + 30.0 * c) * x.powi(2)
            + (-12.0 * b - 48.0 * c) * x
            + (8.0 * b + 24.0 * c))
            / 6.0
    } else {
        0.0
    }
}

fn windowed(x: f64, window: impl Fn(f64) -> f64) -> f64 {
    let t = x.abs() / WINDOWED_SINC_SUPPORT;
    if t >= 1.0 { 0.0 } else { sinc(x) * window(t) }
}

fn lanczos2(x: f64) -> f64 {
    if x.abs() >= 2.0 { 0.0 } else { sinc(x) * sinc(x / 2.0) }
}

fn hermite(x: f64) -> f64 {
    keys_cubic(x, 0.0, 0.0)
}

fn cubic_bspline(x: f64) -> f64 {
    keys_cubic(x, 1.0, 0.0)
}

fn robidoux(x: f64) -> f64 {
    keys_cubic(x, ROBIDOUX_B, ROBIDOUX_C)
}

fn quadratic(x: f64) -> f64 {
    let x = x.abs();
    if x < 0.5 {
        0.75 - x * x
    } else if x < 1.5 {
        0.5 * (x - 1.5) * (x - 1.5)
    } else {
        0.0
    }
}

fn sinc_truncated(x: f64) -> f64 {
    windowed(x, |_| 1.0)
}

fn hann(x: f64) -> f64 {
    windowed(x, |t| 0.5 + 0.5 * (PI * t).cos())
}

fn blackman(x: f64) -> f64 {
    windowed(x, |t| 0.42 + 0.5 * (PI * t).cos() + 0.08 * (2.0 * PI * t).cos())
}

fn bartlett(x: f64) -> f64 {
    windowed(x, |t| 1.0 - t)
}

fn welch(x: f64) -> f64 {
    windowed(x, |t| 1.0 - t * t)
}

fn cosine(x: f64) -> f64 {
    windowed(x, |t| (PI / 2.0 * t).cos())
}

fn bohman(x: f64) -> f64 {
    windowed(x, |t| (1.0 - t) * (PI * t).cos() + (PI * t).sin() / PI)
}

/// A named kernel with its support radius.
pub(super) struct Custom {
    pub name: &'static str,
    pub func: fn(f64) -> f64,
    pub support: f64,
}

impl Custom {
    pub(super) fn filter_type(&self) -> FilterType {
        let kernel = Kernel::new(self.name, self.func, self.support).expect("kernel supports are positive constants");
        FilterType::Custom(kernel)
    }
}

pub(super) const LANCZOS2: Custom = Custom {
    name: "Lanczos2",
    func: lanczos2,
    support: 2.0,
};
pub(super) const HERMITE: Custom = Custom {
    name: "Hermite",
    func: hermite,
    support: 1.0,
};
pub(super) const CUBIC_BSPLINE: Custom = Custom {
    name: "CubicBSpline",
    func: cubic_bspline,
    support: 2.0,
};
pub(super) const ROBIDOUX: Custom = Custom {
    name: "Robidoux",
    func: robidoux,
    support: 2.0,
};
pub(super) const QUADRATIC: Custom = Custom {
    name: "Quadratic",
    func: quadratic,
    support: 1.5,
};
pub(super) const SINC: Custom = Custom {
    name: "Sinc",
    func: sinc_truncated,
    support: WINDOWED_SINC_SUPPORT,
};
pub(super) const HANN: Custom = Custom {
    name: "Hann",
    func: hann,
    support: WINDOWED_SINC_SUPPORT,
};
pub(super) const BLACKMAN: Custom = Custom {
    name: "Blackman",
    func: blackman,
    support: WINDOWED_SINC_SUPPORT,
};
pub(super) const BARTLETT: Custom = Custom {
    name: "Bartlett",
    func: bartlett,
    support: WINDOWED_SINC_SUPPORT,
};
pub(super) const WELCH: Custom = Custom {
    name: "Welch",
    func: welch,
    support: WINDOWED_SINC_SUPPORT,
};
pub(super) const COSINE: Custom = Custom {
    name: "Cosine",
    func: cosine,
    support: WINDOWED_SINC_SUPPORT,
};
pub(super) const BOHMAN: Custom = Custom {
    name: "Bohman",
    func: bohman,
    support: WINDOWED_SINC_SUPPORT,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernels_peak_at_the_centre_and_vanish_outside() {
        for kernel in [
            LANCZOS2,
            HERMITE,
            CUBIC_BSPLINE,
            QUADRATIC,
            SINC,
            HANN,
            BLACKMAN,
            BARTLETT,
            WELCH,
            COSINE,
            BOHMAN,
            ROBIDOUX,
        ] {
            assert!((kernel.func)(0.0) > 0.5, "{}", kernel.name);
            assert_eq!((kernel.func)(3.5), 0.0, "{}", kernel.name);
            kernel.filter_type();
        }
    }
}
