//! Neighbourhood filters, equalisation, trimming, channel extraction and bilevel conversion.
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Image};

fn gray(w: u32, h: u32, v: Vec<u8>) -> Image {
    Image::from_u8(w, h, ColorType::Gray, v).unwrap()
}

#[test]
fn convolution_with_known_kernels() {
    let mut v = vec![0u8; 9];
    v[4] = 90;
    let image = gray(3, 3, v);
    let identity = [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(image.convolve(&identity, 3, 1.0).unwrap(), image);
    assert!(image.box_blur(1).unwrap().as_u8().unwrap().iter().all(|&s| s == 10));
    image.convolve(&identity, 2, 1.0).unwrap_err();
    image.convolve(&identity[..8], 3, 1.0).unwrap_err();
    image.convolve(&identity, 3, 0.0).unwrap_err();
}

#[test]
fn blur_keeps_flat_images_and_alpha_and_spreads_an_impulse_symmetrically() {
    let flat = Image::from_u8(5, 4, ColorType::Rgba, [40, 80, 120, 7].repeat(20)).unwrap();
    assert_eq!(flat.gaussian_blur(1.5).unwrap(), flat);
    assert_eq!(flat.sharpen(1.0, 2.0).unwrap(), flat);
    let mut v = vec![0u8; 81];
    v[40] = 255;
    let impulse = gray(9, 9, v);
    let blurred = impulse.gaussian_blur(1.0).unwrap();
    let s = blurred.as_u8().unwrap();
    assert!(s[40] > s[41] && s[41] > s[42]);
    assert_eq!((s[39], s[41], s[31], s[49]), (s[41], s[39], s[49], s[31]));
    assert_eq!(impulse.sharpen(1.0, 0.0).unwrap(), impulse);
    impulse.gaussian_blur(0.0).unwrap_err();
}

#[test]
fn equalize_stretches_the_used_levels() {
    let image = gray(4, 1, vec![10, 10, 20, 30]);
    assert_eq!(image.equalize().as_u8().unwrap(), &[0, 0, 128, 255]);
    let flat = gray(2, 2, vec![77; 4]);
    assert_eq!(flat.equalize(), flat);
}

#[test]
fn trim_crops_the_uniform_border() {
    let mut v = vec![0u8; 6 * 5];
    for y in 1..3 {
        for x in 2..4 {
            v[y * 6 + x] = 255;
        }
    }
    let trimmed = gray(6, 5, v).trim(0).unwrap();
    assert_eq!((trimmed.width(), trimmed.height()), (2, 2));
    assert_eq!(trimmed.as_u8().unwrap(), &[255; 4]);
    gray(3, 3, vec![5; 9]).trim(0).unwrap_err();
    let noisy = gray(3, 1, vec![100, 102, 200]);
    assert_eq!(noisy.trim(3).unwrap().width(), 1);
}

#[test]
fn channels_can_be_extracted() {
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![1, 2, 3, 4, 5, 6]).unwrap();
    assert_eq!(image.extract_channel(1).unwrap(), gray(2, 1, vec![2, 5]));
    image.extract_channel(3).unwrap_err();
}

#[test]
fn threshold_and_dither_give_one_bit_images() {
    let image = gray(2, 1, vec![10, 200]);
    let bits = image.threshold(0.5).unwrap();
    assert_eq!(bits.bits(), 1);
    assert_eq!(bits.samples_u16(), [0, 1]);
    let flat = gray(4, 4, vec![128; 16]);
    let dithered = flat.dither_bilevel().unwrap();
    let ones = dithered.samples_u16().iter().filter(|&&v| v == 1).count();
    assert_eq!(dithered.bits(), 1);
    assert!((7..=9).contains(&ones), "{ones}");
    assert!(
        gray(3, 3, vec![0; 9])
            .dither_bilevel()
            .unwrap()
            .samples_u16()
            .iter()
            .all(|&v| v == 0)
    );
}

#[test]
fn median_removes_outliers_and_sobel_finds_edges() {
    let mut v = vec![0u8; 9];
    v[4] = 255;
    let speck = gray(3, 3, v);
    assert!(speck.median_filter(1).unwrap().as_u8().unwrap().iter().all(|&s| s == 0));
    assert_eq!(speck.median_filter(0).unwrap(), speck);
    let step = gray(4, 3, [0, 0, 255, 255].repeat(3));
    let edges = step.sobel().unwrap();
    assert_eq!(&edges.as_u8().unwrap()[..4], &[0, 255, 255, 0]);
    assert!(
        gray(3, 3, vec![9; 9])
            .sobel()
            .unwrap()
            .as_u8()
            .unwrap()
            .iter()
            .all(|&s| s == 0)
    );
}

#[test]
fn gaussian_blur_matches_a_direct_clamped_convolution() {
    let (w, h) = (23usize, 11usize);
    let data: Vec<u8> = (0..w * h * 4).map(|i| ((i * 37 + i / 7) % 256) as u8).collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgba, data.clone()).unwrap();
    for sigma in [0.6f32, 1.5, 4.0] {
        let radius = (sigma * 3.0).ceil() as isize;
        let mut kernel: Vec<f32> = (-radius..=radius)
            .map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp())
            .collect();
        let total: f32 = kernel.iter().sum();
        for v in &mut kernel {
            *v /= total;
        }
        let at = |x: isize, y: isize, k: usize| {
            f32::from(data[((y.clamp(0, h as isize - 1) as usize) * w + x.clamp(0, w as isize - 1) as usize) * 4 + k])
        };
        let blurred = image.gaussian_blur(sigma).unwrap();
        let got = blurred.as_u8().unwrap();
        for y in 0..h as isize {
            for x in 0..w as isize {
                for k in 0..4 {
                    let expected = if k == 3 {
                        at(x, y, 3)
                    } else {
                        let mut sum = 0.0;
                        for (j, wy) in kernel.iter().enumerate() {
                            for (i, wx) in kernel.iter().enumerate() {
                                sum += wy * wx * at(x + i as isize - radius, y + j as isize - radius, k);
                            }
                        }
                        sum
                    };
                    let diff = (f32::from(got[(y as usize * w + x as usize) * 4 + k]) - expected).abs();
                    assert!(diff <= 1.0, "sigma {sigma} at {x},{y},{k}: {diff}");
                }
            }
        }
    }
}

#[test]
fn sharpen_threshold_skips_small_differences() {
    let data: Vec<u8> = (0..64).map(|i| if i % 8 < 4 { 100 } else { 104 }).collect();
    let image = Image::from_u8(8, 8, ColorType::Gray, data).unwrap();
    assert_ne!(image.sharpen(1.0, 2.0).unwrap(), image);
    assert_eq!(image.sharpen_threshold(1.0, 2.0, 10).unwrap(), image);
    assert_eq!(
        image.sharpen_threshold(1.0, 2.0, 0).unwrap(),
        image.sharpen(1.0, 2.0).unwrap()
    );
}

#[test]
fn running_sum_box_blur_matches_the_direct_square_mean() {
    let (w, h) = (17usize, 9usize);
    let data: Vec<u8> = (0..w * h * 3).map(|i| ((i * 53 + i / 5) % 256) as u8).collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap();
    for radius in [0usize, 1, 3, 12] {
        let size = 2 * radius + 1;
        let direct = image
            .convolve(&vec![1.0; size * size], size, (size * size) as f32)
            .unwrap();
        let fast = image.box_blur(radius).unwrap();
        let worst = direct
            .as_u8()
            .unwrap()
            .iter()
            .zip(fast.as_u8().unwrap())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(worst <= 1, "radius {radius}: worst difference {worst}");
    }
}

#[test]
fn fast_blur_approximates_gaussian_blur() {
    let (w, h) = (64usize, 48usize);
    let data: Vec<u8> = (0..w * h)
        .map(|i| (((i % w) / 8 + (i / w) / 8) % 2 * 200) as u8)
        .collect();
    let image = gray(w as u32, h as u32, data);
    for sigma in [2.0f32, 6.0] {
        let exact = image.gaussian_blur(sigma).unwrap();
        let fast = image.fast_blur(sigma).unwrap();
        let mean: f64 = exact
            .as_u8()
            .unwrap()
            .iter()
            .zip(fast.as_u8().unwrap())
            .map(|(&a, &b)| f64::from(a.abs_diff(b)))
            .sum::<f64>()
            / (w * h) as f64;
        assert!(mean < 6.0, "sigma {sigma}: mean difference {mean}");
    }
    image.fast_blur(0.0).unwrap_err();
}

#[test]
fn threaded_gaussian_blur_matches_the_serial_one() {
    let data: Vec<u8> = (0..37 * 29 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let image = Image::from_u8(37, 29, ColorType::Rgb, data).unwrap();
    let serial = image.gaussian_blur(2.0).unwrap();
    for threads in [0, 2, 5] {
        assert_eq!(image.gaussian_blur_threads(2.0, threads).unwrap(), serial);
    }
    image.gaussian_blur_threads(0.0, 2).unwrap_err();
}

#[test]
fn threaded_convolve_and_median_match_serial() {
    let data: Vec<u8> = (0..13 * 9 * 4).map(|i| (i * 37 % 251) as u8).collect();
    let image = Image::from_u8(13, 9, ColorType::Rgba, data).unwrap();
    let kernel = [1.0, 2.0, 1.0, 2.0, 4.0, 2.0, 1.0, 2.0, 1.0];
    for threads in [2, 5, 0] {
        assert_eq!(
            image.convolve_threads(&kernel, 3, 16.0, threads).unwrap(),
            image.convolve(&kernel, 3, 16.0).unwrap()
        );
        assert_eq!(
            image.median_filter_threads(2, threads).unwrap(),
            image.median_filter(2).unwrap()
        );
    }
}

#[test]
fn blurs_refuse_radii_that_no_picture_needs() {
    let image = gray(3, 3, (0..9).collect());
    for sigma in [f32::INFINITY, f32::MAX, f32::NAN, 0.0, -1.0] {
        image.gaussian_blur(sigma).unwrap_err();
        image.fast_blur(sigma).unwrap_err();
    }
    image.box_blur(usize::MAX).unwrap_err();
    let wide = image.gaussian_blur(1000.0).unwrap();
    assert!(wide.as_u8().unwrap().iter().all(|&v| (3..=5).contains(&v)), "{wide:?}");
    image.convolve(&[], usize::MAX, 1.0).unwrap_err();
}
