use crate::Image;

const HASH_SIDE: usize = 8;
const DCT_SIDE: usize = 32;

/// Area-averaged gray thumbnail of `width` x `height` samples (every source pixel contributes to exactly one cell).
fn gray_thumbnail(image: &Image, width: usize, height: usize) -> Vec<f32> {
    let gray = image.to_gray8();
    let src = gray.as_u8().unwrap_or(&[]);
    let (sw, sh) = (gray.width() as usize, gray.height() as usize);
    let mut sum = vec![0.0f32; width * height];
    let mut count = vec![0.0f32; width * height];
    for y in 0..sh {
        let cy = y * height / sh;
        for x in 0..sw {
            let cell = cy * width + x * width / sw;
            sum[cell] += f32::from(src[y * sw + x]);
            count[cell] += 1.0;
        }
    }
    sum.iter()
        .zip(&count)
        .enumerate()
        .map(|(cell, (s, c))| {
            if *c > 0.0 {
                s / c
            } else {
                // more cells than pixels: the cell lies inside the pixel at its position
                f32::from(src[cell / width * sh / height * sw + cell % width * sw / width])
            }
        })
        .collect()
}

fn pack(bits: impl Iterator<Item = bool>) -> u64 {
    bits.fold(0, |acc, bit| (acc << 1) | u64::from(bit))
}

/// 64-bit average hash: the image is reduced to 8x8 gray and every cell becomes one bit (brighter than the mean).
pub fn average_hash(image: &Image) -> u64 {
    let cells = gray_thumbnail(image, HASH_SIDE, HASH_SIDE);
    let mean = cells.iter().sum::<f32>() / cells.len() as f32;
    pack(cells.iter().map(|&v| v > mean))
}

/// 64-bit difference hash: 9x8 gray, one bit per horizontal neighbour pair (left brighter than right).
pub fn difference_hash(image: &Image) -> u64 {
    let cells = gray_thumbnail(image, HASH_SIDE + 1, HASH_SIDE);
    pack((0..HASH_SIDE).flat_map(|y| {
        let row = &cells[y * (HASH_SIDE + 1)..(y + 1) * (HASH_SIDE + 1)];
        (0..HASH_SIDE).map(move |x| row[x] > row[x + 1])
    }))
}

/// 64-bit perceptual hash: 32x32 gray, 2-D DCT-II, the low 8x8 frequencies compared against their median (DC excluded).
pub fn perceptual_hash(image: &Image) -> u64 {
    let cells = gray_thumbnail(image, DCT_SIDE, DCT_SIDE);
    let basis: Vec<f32> = (0..HASH_SIDE)
        .flat_map(|k| {
            (0..DCT_SIDE).map(move |n| (core::f32::consts::PI / DCT_SIDE as f32 * (n as f32 + 0.5) * k as f32).cos())
        })
        .collect();
    let mut rows = vec![0.0f32; HASH_SIDE * DCT_SIDE];
    for y in 0..DCT_SIDE {
        for k in 0..HASH_SIDE {
            rows[y * HASH_SIDE + k] = (0..DCT_SIDE)
                .map(|x| cells[y * DCT_SIDE + x] * basis[k * DCT_SIDE + x])
                .sum();
        }
    }
    let mut coeffs = [0.0f32; HASH_SIDE * HASH_SIDE];
    for l in 0..HASH_SIDE {
        for k in 0..HASH_SIDE {
            coeffs[l * HASH_SIDE + k] = (0..DCT_SIDE)
                .map(|y| rows[y * HASH_SIDE + k] * basis[l * DCT_SIDE + y])
                .sum();
        }
    }
    let mut sorted = coeffs[1..].to_vec();
    sorted.sort_by(f32::total_cmp);
    let median = sorted[sorted.len() / 2];
    pack(coeffs.iter().map(|&c| c > median))
}

/// Number of differing bits between two hashes.
pub fn hash_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}
