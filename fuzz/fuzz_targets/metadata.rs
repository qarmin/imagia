#![no_main]

use imagia::ops::Orientation;
use imagia::{ColorType, Image, Metadata};

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = imagia::decode_gain_map(data);
    if let Ok(meta) = imagia::metadata(data) {
        let _ = meta.maker_note();
        let _ = meta.parsed_exif();
        let _ = imagia::embed_metadata(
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
    let _ = imagia::strip_metadata(data, imagia::MetadataKinds::all());
    let _ = imagia::edit_exif(data, |e| e.set("Artist", "Somebody"));
    let image = Image::from_u8(2, 2, ColorType::Rgb, vec![90; 12]);
    if let Ok(image) = image {
        let _ = imagia::to_srgb(&image, data);
    }
    let _ = imagia::crop_jpeg(data, 0, 0, 8, 8);
    let _ = imagia::transform_jpeg_trimmed(data, Orientation::Rotate90);
});
