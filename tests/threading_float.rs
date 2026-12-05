use imgalifier::{ColorType, EncodeFloat, ExrCompression, FloatImage};

fn float_picture(w: u32, h: u32) -> FloatImage {
    let data: Vec<f32> = (0..w * h * 3).map(|i| ((i * 7919) % 1000) as f32 / 250.0).collect();
    FloatImage::new(w, h, ColorType::Rgb, data).unwrap()
}

#[test]
fn exr_output_does_not_depend_on_threads() {
    let image = float_picture(700, 500);
    for compression in [ExrCompression::Zip, ExrCompression::Piz, ExrCompression::Pxr24] {
        let how = EncodeFloat::ExrWith { half: true, compression };
        let single = image.encode_threaded(how, 1).unwrap();
        assert_eq!(single, image.encode_threaded(how, 4).unwrap());
    }
}

#[test]
fn tiled_exr_output_does_not_depend_on_threads() {
    let image = float_picture(700, 500);
    let how = EncodeFloat::ExrTiled { half: false, compression: ExrCompression::Zips, tile: 64 };
    assert_eq!(image.encode_threaded(how, 1).unwrap(), image.encode_threaded(how, 3).unwrap());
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
        EncodeFloat::ExrWith { half: false, compression: ExrCompression::Zip },
        EncodeFloat::ExrTiled { half: true, compression: ExrCompression::Piz, tile: 64 },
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
    assert_eq!(single.data(), imgalifier::Decode::new(&bytes).threads(4).run_float().unwrap().data());
    let single = imgalifier::Decode::new(&bytes).threads(1).run().unwrap();
    assert_eq!(single, imgalifier::Decode::new(&bytes).threads(4).run().unwrap());
}
