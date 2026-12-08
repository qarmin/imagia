//! Neighbourhood filters, equalisation, trimming, channel extraction and bilevel conversion.
#![allow(clippy::unwrap_used)]
use imgalifier::{ColorType, Image};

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
