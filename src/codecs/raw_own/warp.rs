//! DNG `WarpRectilinear` (opcode 1) and `WarpFisheye` (opcode 2): lens corrections resampled bilinearly.

use crate::{
    Result,
    image::{Image, Pixels},
};

/// Coefficients `kr0..kr3, kt0, kt1` of one plane.
pub(super) type PlaneWarp = [f64; 6];

/// Warps `image`; `planes` holds one entry per channel or a single one used for every channel, `centre` is the
/// optical centre in 0..1 of the image size.
pub(super) fn warp_rectilinear(image: &Image, planes: &[PlaneWarp], centre: [f64; 2]) -> Result<Image> {
    warp(image, planes, centre, false)
}

/// Fisheye variant: the planes use `kr0..kr3` only and the source radius is `atan(r)` run through the polynomial.
pub(super) fn warp_fisheye(image: &Image, planes: &[PlaneWarp], centre: [f64; 2]) -> Result<Image> {
    warp(image, planes, centre, true)
}

fn warp(image: &Image, planes: &[PlaneWarp], centre: [f64; 2], fisheye: bool) -> Result<Image> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let channels = image.channels();
    let cx = (w as f64 - 1.0) * centre[0];
    let cy = (h as f64 - 1.0) * centre[1];
    let far = |c: f64, size: usize| c.max(size as f64 - 1.0 - c);
    let m = far(cx, w).hypot(far(cy, h)).max(1e-9);
    let max = f64::from(u16::MAX >> (16 - u32::from(image.bits().min(16))));
    let sample = |data: &dyn Fn(usize) -> f64, x: f64, y: f64, ch: usize| -> f64 {
        let (x, y) = (x.clamp(0.0, w as f64 - 1.0), y.clamp(0.0, h as f64 - 1.0));
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let at = |xx: usize, yy: usize| data((yy * w + xx) * channels + ch);
        (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy
    };
    let source: Box<dyn Fn(usize) -> f64> = match image.pixels() {
        Pixels::U8(v) => Box::new(move |i| f64::from(v[i])),
        Pixels::U16(v) => Box::new(move |i| f64::from(v[i])),
    };
    let mut out = vec![0.0_f64; w * h * channels];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = ((x as f64 - cx) / m, (y as f64 - cy) / m);
            let r2 = dx * dx + dy * dy;
            for ch in 0..channels {
                let [kr0, kr1, kr2, kr3, kt0, kt1] = planes[ch.min(planes.len() - 1)];
                let (f, tx, ty) = if fisheye {
                    let r = r2.sqrt();
                    let t2 = r.atan().powi(2);
                    let ratio = if r < 1e-12 {
                        kr0
                    } else {
                        r.atan() * (kr0 + t2 * (kr1 + t2 * (kr2 + t2 * kr3))) / r
                    };
                    (ratio, 0.0, 0.0)
                } else {
                    let f = kr0 + r2 * (kr1 + r2 * (kr2 + r2 * kr3));
                    let tx = kt0 * 2.0 * dx * dy + kt1 * (r2 + 2.0 * dx * dx);
                    let ty = kt0 * (r2 + 2.0 * dy * dy) + kt1 * 2.0 * dx * dy;
                    (f, tx, ty)
                };
                let sx = cx + m * (f * dx + tx);
                let sy = cy + m * (f * dy + ty);
                out[(y * w + x) * channels + ch] = sample(&*source, sx, sy, ch);
            }
        }
    }
    let pixels = match image.pixels() {
        Pixels::U8(_) => Pixels::U8(out.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect()),
        Pixels::U16(_) => Pixels::U16(out.iter().map(|v| v.round().clamp(0.0, max) as u16).collect()),
    };
    Image::new(image.width(), image.height(), image.bits(), image.color(), pixels)
}
