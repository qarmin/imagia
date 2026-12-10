//! `decode_jpeg_cmyk` returns the ink amounts the RGB conversion of `decode` starts from.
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

fn gradient(w: u32, h: u32) -> Vec<u8> {
    let mut ink = Vec::new();
    for y in 0..h {
        for x in 0..w {
            ink.extend_from_slice(&[
                (x * 255 / (w - 1)) as u8,
                (y * 255 / (h - 1)) as u8,
                ((x + y) * 255 / (w + h - 2)) as u8,
                ((x * 3 + y) % 64) as u8,
            ]);
        }
    }
    ink
}

#[test]
fn encoded_cmyk_and_ycck_read_back_close() {
    let (w, h) = (45, 29);
    let ink = gradient(w, h);
    for ycck in [false, true] {
        let jpeg = imgalifier::encode_jpeg_cmyk(w, h, &ink, 95, ycck).unwrap();
        let (rw, rh, back) = imgalifier::decode_jpeg_cmyk(&jpeg).unwrap();
        assert_eq!((rw, rh), (w, h));
        let sum: u64 = ink.iter().zip(&back).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = sum as f64 / ink.len() as f64;
        assert!(mean < 3.0, "ycck={ycck} mean error {mean}");
        let rgb = imgalifier::decode(&jpeg).unwrap();
        assert_eq!((rgb.width(), rgb.height()), (w, h));
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(format!("cmyk_enc_ycck{}.jpg", u8::from(ycck))), &jpeg).unwrap();
    }
}

#[test]
fn cmyk_encoder_rejects_bad_input() {
    imgalifier::encode_jpeg_cmyk(4, 4, &[0; 10], 90, false).unwrap_err();
    imgalifier::encode_jpeg_cmyk(0, 4, &[], 90, false).unwrap_err();
}

#[test]
fn subsampled_ycck_reads_back_close_and_plain_cmyk_refuses_it() {
    use imgalifier::Subsampling;
    let (w, h) = (45, 29);
    let ink = gradient(w, h);
    for subsampling in [Subsampling::S422, Subsampling::S420] {
        let full = imgalifier::encode_jpeg_cmyk(w, h, &ink, 95, true).unwrap();
        let jpeg = imgalifier::encode_jpeg_cmyk_with(w, h, &ink, 95, true, subsampling).unwrap();
        assert!(jpeg.len() < full.len(), "{subsampling:?}");
        let (rw, rh, back) = imgalifier::decode_jpeg_cmyk(&jpeg).unwrap();
        assert_eq!((rw, rh), (w, h));
        let sum: u64 = ink.iter().zip(&back).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = sum as f64 / ink.len() as f64;
        assert!(mean < 6.0, "{subsampling:?} mean error {mean}");
        imgalifier::encode_jpeg_cmyk_with(w, h, &ink, 95, false, subsampling).unwrap_err();
    }
}

#[test]
fn twelve_bit_cmyk_and_ycck_read_back_close() {
    let (w, h) = (45, 29);
    let ink: Vec<u16> = gradient(w, h)
        .iter()
        .map(|&v| u16::from(v) * 16 + u16::from(v) / 16)
        .collect();
    for ycck in [false, true] {
        let jpeg = imgalifier::encode_jpeg_cmyk16(w, h, 12, &ink, 95, ycck).unwrap();
        let (rw, rh, bits, back) = imgalifier::decode_jpeg_cmyk16(&jpeg).unwrap();
        assert_eq!((rw, rh, bits), (w, h, 12));
        let sum: u64 = ink.iter().zip(&back).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = sum as f64 / ink.len() as f64;
        assert!(mean < 48.0, "ycck={ycck} mean error {mean}");
        imgalifier::decode_jpeg_cmyk(&jpeg).unwrap_err();
        let rgb = imgalifier::decode(&jpeg).unwrap();
        assert_eq!((rgb.width(), rgb.height()), (w, h));
    }
    let eight =
        imgalifier::encode_jpeg_cmyk16(w, h, 8, &ink.iter().map(|v| v >> 4).collect::<Vec<_>>(), 95, false).unwrap();
    assert_eq!(imgalifier::decode_jpeg_cmyk16(&eight).unwrap().2, 8);
    imgalifier::encode_jpeg_cmyk16(w, h, 10, &ink, 95, false).unwrap_err();
    imgalifier::encode_jpeg_cmyk16(w, h, 12, &vec![5000; ink.len()], 95, false).unwrap_err();
}
