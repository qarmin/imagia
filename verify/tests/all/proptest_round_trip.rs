//! Round trips of random images through the lossless professional codecs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use imgalifier::dicom::{FrameShape, TransferSyntax, decode_frame};
use imgalifier::{ColorType, Encode, Image};
use proptest::prelude::*;

fn noise(len: usize, max: u16, seed: u32) -> Vec<u16> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state % (u32::from(max) + 1)) as u16
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn random_images_round_trip(width in 1_u32..40, height in 1_u32..40, bits in 2_u8..=16, rgb in any::<bool>(), seed in any::<u32>()) {
        let color = if rgb { ColorType::Rgb } else { ColorType::Gray };
        let samples = noise(width as usize * height as usize * color.channels(), imgalifier::max_value(bits), seed);
        let image = Image::from_samples(width, height, bits, color, samples).unwrap();
        for how in [Encode::JpegLossless { predictor: 1 + (seed % 7) as u8 }, Encode::JpegLs, Encode::Rle] {
            let shape = FrameShape::new(width, height, bits, color);
            let ts = match how { Encode::JpegLs => TransferSyntax::JpegLsLossless, Encode::Rle => TransferSyntax::RleLossless, _ => TransferSyntax::JpegLossless };
            let bytes = image.encode(how).unwrap();
            let back = decode_frame(ts, &bytes, shape).unwrap();
            prop_assert_eq!(&back, &image, "{:?}", how);
        }
        if width >= 2 && height >= 2 {
            for how in [Encode::Jpeg2000 { resolutions: 6, codeblock: 64 }, Encode::Htj2k { decompositions: 5, rpcl: false }] {
                let back = imgalifier::decode(&image.encode(how).unwrap()).unwrap();
                prop_assert_eq!(&back, &image, "{:?}", how);
            }
        }
    }
}
