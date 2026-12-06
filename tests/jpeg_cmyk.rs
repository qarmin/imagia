//! `decode_jpeg_cmyk` returns the ink amounts the RGB conversion of `decode` starts from (not compiled yet).
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

const FILES: [&str; 3] = [
    "src00-61x37-cmyk.jpg",
    "src00-61x37-magick-ycck.jpg",
    "src00-61x37-pillow-cmyk-adobe.jpg",
];

#[test]
fn ink_amounts_give_the_rgb_of_decode() {
    for name in FILES {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/corpus/jpeg")
            .join(name);
        let bytes = std::fs::read(path).unwrap();
        let (w, h, ink) = imgalifier::decode_jpeg_cmyk(&bytes).unwrap();
        let rgb = imgalifier::decode(&bytes).unwrap();
        assert_eq!((rgb.width(), rgb.height()), (w, h), "{name}");
        assert_eq!(ink.len(), (w * h * 4) as usize, "{name}");
        let expected: Vec<u8> = ink
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let light_k = 255 - u32::from(p[3]);
                [p[0], p[1], p[2]].map(|c| ((255 - u32::from(c)) * light_k / 255) as u8)
            })
            .collect();
        assert_eq!(rgb.as_u8().unwrap(), &expected[..], "{name}");
    }
}

#[test]
fn other_streams_are_refused() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg/src00-61x37-444-q90.jpg");
    imgalifier::decode_jpeg_cmyk(&std::fs::read(path).unwrap()).unwrap_err();
}
