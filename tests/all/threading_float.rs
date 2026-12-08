#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, EncodeFloat, ExrCompression, FloatImage};

fn float_picture(w: u32, h: u32) -> FloatImage {
    let data: Vec<f32> = (0..u64::from(w * h * 3))
        .map(|i| ((i * 7919) % 1000) as f32 / 250.0)
        .collect();
    FloatImage::new(w, h, ColorType::Rgb, data).unwrap()
}

#[test]
fn exr_output_does_not_depend_on_threads() {
    let image = float_picture(700, 500);
    for compression in [ExrCompression::Zip, ExrCompression::Piz, ExrCompression::Pxr24] {
        let how = EncodeFloat::ExrWith {
            half: true,
            compression,
        };
        let single = image.encode_threaded(how, 1).unwrap();
        assert_eq!(single, image.encode_threaded(how, 4).unwrap());
    }
}

#[test]
fn tiled_exr_output_does_not_depend_on_threads() {
    let image = float_picture(700, 500);
    let how = EncodeFloat::ExrTiled {
        half: false,
        compression: ExrCompression::Zips,
        tile: 64,
    };
    assert_eq!(
        image.encode_threaded(how, 1).unwrap(),
        image.encode_threaded(how, 3).unwrap()
    );
}

#[test]
fn bc6h_output_does_not_depend_on_threads() {
    let image = float_picture(1100, 900);
    let single = image.encode_threaded(EncodeFloat::DdsBc6h, 1).unwrap();
    assert_eq!(single, image.encode_threaded(EncodeFloat::DdsBc6h, 4).unwrap());
}

#[test]
fn exr_decode_does_not_depend_on_threads() {
    let image = float_picture(700, 500);
    for how in [
        EncodeFloat::ExrWith {
            half: false,
            compression: ExrCompression::Zip,
        },
        EncodeFloat::ExrTiled {
            half: true,
            compression: ExrCompression::Piz,
            tile: 64,
        },
    ] {
        let bytes = image.encode(how).unwrap();
        let single = imgalifier::Decode::new(&bytes).threads(1).run_float().unwrap();
        let multi = imgalifier::Decode::new(&bytes).threads(4).run_float().unwrap();
        assert_eq!(single.data(), multi.data());
    }
}

#[test]
fn dds_block_decode_does_not_depend_on_threads() {
    let image = float_picture(1100, 900);
    let bytes = image.encode(EncodeFloat::DdsBc6h).unwrap();
    let single = imgalifier::Decode::new(&bytes).threads(1).run_float().unwrap();
    assert_eq!(
        single.data(),
        imgalifier::Decode::new(&bytes).threads(4).run_float().unwrap().data()
    );
    let single = imgalifier::Decode::new(&bytes).threads(1).run().unwrap();
    assert_eq!(single, imgalifier::Decode::new(&bytes).threads(4).run().unwrap());
}

#[test]
fn float_batch_matches_single_calls() {
    let images: Vec<FloatImage> = (0..4).map(|n| float_picture(64 + n * 9, 48)).collect();
    let refs: Vec<&FloatImage> = images.iter().collect();
    let how = |_: &FloatImage| EncodeFloat::Exr { half: false };
    let files = imgalifier::Batch::new().threads(3).encode_float(&refs, how);
    let files: Vec<Vec<u8>> = files.into_iter().map(Result::unwrap).collect();
    for (file, image) in files.iter().zip(&images) {
        assert_eq!(*file, image.encode(EncodeFloat::Exr { half: false }).unwrap());
    }
    let inputs: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let back = imgalifier::Batch::new()
        .threads(3)
        .per_image(1)
        .decode_float(&inputs, |d| d);
    for (got, want) in back.into_iter().zip(&images) {
        assert_eq!(got.unwrap().data(), want.data());
    }
}
