#![no_main]

use imgalifier::ops::Orientation;
use imgalifier::{ColorType, Image, Metadata, MakerNote};

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = MakerNote::parse(data);
    let _ = imgalifier::decode_gain_map(data);
    if let Ok(meta) = imgalifier::metadata(data) {
        let _ = meta.maker_note();
        let _ = meta.parsed_exif();
        let _ = imgalifier::embed_metadata(
            data,
            &Metadata {
                exif: Some(b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec()),
                xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>".to_vec()),
                icc: meta.icc.clone(),
                cicp: meta.cicp,
                ..Metadata::default()
            },
        );
    }
    let image = Image::from_u8(2, 2, ColorType::Rgb, vec![90; 12]);
    if let Ok(image) = image {
        let _ = imgalifier::to_srgb(&image, data);
    }
    let _ = imgalifier::crop_jpeg(data, 0, 0, 8, 8);
    let _ = imgalifier::transform_jpeg_trimmed(data, Orientation::Rotate90);
});
