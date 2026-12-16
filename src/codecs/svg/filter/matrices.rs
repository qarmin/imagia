//! The 4x5 colour matrices of `feColorMatrix` types and of the CSS filter functions.

pub(super) const SIZE: usize = 20;
pub(super) type Matrix = [f32; SIZE];

pub(super) const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
];

pub(super) fn saturate(s: f32) -> Matrix {
    [
        0.213 + 0.787 * s,
        0.715 - 0.715 * s,
        0.072 - 0.072 * s,
        0.0,
        0.0,
        0.213 - 0.213 * s,
        0.715 + 0.285 * s,
        0.072 - 0.072 * s,
        0.0,
        0.0,
        0.213 - 0.213 * s,
        0.715 - 0.715 * s,
        0.072 + 0.928 * s,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
    ]
}

pub(super) fn hue_rotate(degrees: f32) -> Matrix {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let a = |constant: f32, cos_factor: f32, sin_factor: f32| constant + cos * cos_factor + sin * sin_factor;
    [
        a(0.213, 0.787, -0.213),
        a(0.715, -0.715, -0.715),
        a(0.072, -0.072, 0.928),
        0.0,
        0.0,
        a(0.213, -0.213, 0.143),
        a(0.715, 0.285, 0.140),
        a(0.072, -0.072, -0.283),
        0.0,
        0.0,
        a(0.213, -0.213, -0.787),
        a(0.715, -0.715, 0.715),
        a(0.072, 0.928, 0.072),
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
    ]
}

pub(super) fn grayscale(amount: f32) -> Matrix {
    let a = 1.0 - amount.min(1.0);
    [
        0.2126 + 0.7874 * a,
        0.7152 - 0.7152 * a,
        0.0722 - 0.0722 * a,
        0.0,
        0.0,
        0.2126 - 0.2126 * a,
        0.7152 + 0.2848 * a,
        0.0722 - 0.0722 * a,
        0.0,
        0.0,
        0.2126 - 0.2126 * a,
        0.7152 - 0.7152 * a,
        0.0722 + 0.9278 * a,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
    ]
}

pub(super) fn sepia(amount: f32) -> Matrix {
    let a = 1.0 - amount.min(1.0);
    [
        0.393 + 0.607 * a,
        0.769 - 0.769 * a,
        0.189 - 0.189 * a,
        0.0,
        0.0,
        0.349 - 0.349 * a,
        0.686 + 0.314 * a,
        0.168 - 0.168 * a,
        0.0,
        0.0,
        0.272 - 0.272 * a,
        0.534 - 0.534 * a,
        0.131 + 0.869 * a,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
    ]
}
