use super::Gray;
use crate::{Image, Result};

const PAIR_SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const LCG_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const LCG_INCREMENT: u64 = 1_442_695_040_888_963_407;
const PRESMOOTH_SIGMA: f32 = 2.0;

/// BRIEF settings: descriptor length in bits (a multiple of 8) and the half size of the square patch around a keypoint
/// from which the point pairs are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BriefOptions {
    pub bits: usize,
    pub patch_radius: u32,
}

impl Default for BriefOptions {
    fn default() -> Self {
        Self {
            bits: 256,
            patch_radius: 15,
        }
    }
}

pub(super) struct Pairs(pub(super) Vec<[(i32, i32); 2]>);

impl Pairs {
    pub(super) fn new(options: &BriefOptions) -> Self {
        let mut state = PAIR_SEED;
        let radius = i64::from(options.patch_radius);
        let mut next = || {
            state = state.wrapping_mul(LCG_MULTIPLIER).wrapping_add(LCG_INCREMENT);
            ((state >> 33) as i64 % (2 * radius + 1) - radius) as i32
        };
        Self(
            (0..options.bits)
                .map(|_| [(next(), next()), (next(), next())])
                .collect(),
        )
    }
}

/// BRIEF binary descriptors of `keypoints` (x, y): the image is smoothed, then every bit compares the luminance at one
/// of a fixed pseudo-random point pairs inside the patch (the same pairs for every call, so descriptors of different
/// images are comparable). `None` for keypoints whose patch leaves the image. Bit `i` is bit `i % 8` of byte `i / 8`.
pub fn brief_descriptors(
    image: &Image,
    keypoints: &[(u32, u32)],
    options: &BriefOptions,
) -> Result<Vec<Option<Vec<u8>>>> {
    let gray = Gray::of(&image.gaussian_blur(PRESMOOTH_SIGMA)?);
    let pairs = Pairs::new(options);
    let radius = options.patch_radius as usize;
    Ok(keypoints
        .iter()
        .map(|&(kx, ky)| {
            let (kx, ky) = (kx as usize, ky as usize);
            if kx < radius || ky < radius || kx + radius >= gray.w || ky + radius >= gray.h {
                return None;
            }
            let mut bytes = vec![0_u8; options.bits.div_ceil(8)];
            for (i, [a, b]) in pairs.0.iter().enumerate() {
                let sample = |(dx, dy): (i32, i32)| {
                    gray.at(
                        (kx as i64 + i64::from(dx)) as usize,
                        (ky as i64 + i64::from(dy)) as usize,
                    )
                };
                if sample(*a) < sample(*b) {
                    bytes[i / 8] |= 1 << (i % 8);
                }
            }
            Some(bytes)
        })
        .collect())
}

/// The number of differing bits of two descriptors (of the shorter length).
pub fn descriptor_distance(a: &[u8], b: &[u8]) -> u32 {
    a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum()
}

/// For every descriptor of `a` the index of the nearest descriptor of `b` and the Hamming distance, when the distance is
/// at most `max_distance` (`None` otherwise or when `b` is empty).
pub fn match_descriptors(a: &[Vec<u8>], b: &[Vec<u8>], max_distance: u32) -> Vec<Option<(usize, u32)>> {
    a.iter()
        .map(|da| {
            b.iter()
                .enumerate()
                .map(|(j, db)| (j, descriptor_distance(da, db)))
                .min_by_key(|&(_, d)| d)
                .filter(|&(_, d)| d <= max_distance)
        })
        .collect()
}
