use super::{
    Gray,
    brief::{BriefOptions, Pairs},
};
use crate::{Image, Result};

const PRESMOOTH_SIGMA: f32 = 2.0;

/// A rotation-aware BRIEF descriptor: the patch orientation in radians and the descriptor bits (bit `i` is bit `i % 8`
/// of byte `i / 8`).
#[derive(Clone, Debug, PartialEq)]
pub struct OrientedDescriptor {
    pub angle: f32,
    pub bits: Vec<u8>,
}

fn patch_angle(gray: &Gray, kx: usize, ky: usize, radius: i64) -> f32 {
    let (mut m10, mut m01) = (0.0_f64, 0.0_f64);
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy > radius * radius {
                continue;
            }
            let v = f64::from(gray.at((kx as i64 + dx) as usize, (ky as i64 + dy) as usize));
            m10 += dx as f64 * v;
            m01 += dy as f64 * v;
        }
    }
    m01.atan2(m10) as f32
}

/// ORB-style descriptors of `keypoints` (x, y): the orientation of each patch is the direction of its intensity centroid
/// (circular patch of `patch_radius`) and the BRIEF point pairs are rotated by it, so the descriptor of a rotated copy of
/// a patch matches the original. `None` for keypoints closer to the border than `patch_radius` times the square root of
/// two (the rotated pairs must stay inside the image).
pub fn oriented_brief_descriptors(
    image: &Image,
    keypoints: &[(u32, u32)],
    options: &BriefOptions,
) -> Result<Vec<Option<OrientedDescriptor>>> {
    let gray = Gray::of(&image.gaussian_blur(PRESMOOTH_SIGMA)?);
    let pairs = Pairs::new(options);
    let radius = i64::from(options.patch_radius);
    let margin = (f64::from(options.patch_radius) * core::f64::consts::SQRT_2).ceil() as usize;
    Ok(keypoints
        .iter()
        .map(|&(kx, ky)| {
            let (kx, ky) = (kx as usize, ky as usize);
            if kx < margin || ky < margin || kx + margin >= gray.w || ky + margin >= gray.h {
                return None;
            }
            let angle = patch_angle(&gray, kx, ky, radius);
            let (sin, cos) = f64::from(angle).sin_cos();
            let sample = |(dx, dy): (i32, i32)| {
                let (dx, dy) = (f64::from(dx), f64::from(dy));
                let rx = (cos * dx - sin * dy).round() as i64;
                let ry = (sin * dx + cos * dy).round() as i64;
                gray.at((kx as i64 + rx) as usize, (ky as i64 + ry) as usize)
            };
            let mut bits = vec![0_u8; options.bits.div_ceil(8)];
            for (i, [a, b]) in pairs.0.iter().enumerate() {
                if sample(*a) < sample(*b) {
                    bits[i / 8] |= 1 << (i % 8);
                }
            }
            Some(OrientedDescriptor { angle, bits })
        })
        .collect())
}
