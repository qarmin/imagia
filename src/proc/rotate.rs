use super::geometry::{Interpolation, Projection, warp_parallel};
use crate::{Error, Image, Result};

/// Rotates by `radians` (clockwise on screen) about the centre on a canvas just large enough for the whole rotated
/// image; the new corners get `fill` (one value per channel, missing ones are 0).
pub fn rotate_about_center_no_crop(
    image: &Image,
    radians: f64,
    interpolation: Interpolation,
    fill: &[u16],
) -> Result<Image> {
    rotate_about_center_no_crop_parallel(image, radians, interpolation, fill, 1)
}

/// [`rotate_about_center_no_crop`] with the rows spread over up to `threads` threads (0 means all CPUs, same result).
pub fn rotate_about_center_no_crop_parallel(
    image: &Image,
    radians: f64,
    interpolation: Interpolation,
    fill: &[u16],
    threads: usize,
) -> Result<Image> {
    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    let rotation = Projection::rotation(radians);
    let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|(x, y)| rotation.apply(x - w / 2.0, y - h / 2.0));
    let (min_x, max_x) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
    let (min_y, max_y) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
    let (out_w, out_h) = (
        (max_x - min_x - 1e-9).ceil().max(1.0),
        (max_y - min_y - 1e-9).ceil().max(1.0),
    );
    if out_w * out_h > f64::from(u32::MAX) {
        return Err(Error::InvalidArgument(
            "rotate_about_center_no_crop: the canvas is too large".into(),
        ));
    }
    let transform = Projection::translation(out_w / 2.0, out_h / 2.0)
        .then(rotation)
        .then(Projection::translation(-w / 2.0, -h / 2.0));
    warp_parallel(
        image,
        &transform,
        interpolation,
        (out_w as u32, out_h as u32),
        fill,
        threads,
    )
}
