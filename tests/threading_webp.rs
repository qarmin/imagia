#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let data: Vec<u8> = (0..w as usize * h as usize * channels)
        .map(|i| {
            ((i / channels) as u32 % w * 3
                + (i / channels) as u32 / w * 5
                + (i % channels) as u32 * 40
                + ((i as u32).wrapping_mul(2_654_435_761) >> 29)) as u8
        })
        .collect();
    Image::from_u8(w, h, color, data).unwrap()
}

#[test]
fn lossless_webp_output_does_not_depend_on_threads() {
    for color in [ColorType::Rgb, ColorType::Rgba] {
        let image = picture(700, 520, color);
        let single = image.encode_threaded(Encode::Webp, 1).unwrap();
        let multi = image.encode_threaded(Encode::Webp, 4).unwrap();
        assert_eq!(single, multi);
        assert_eq!(Decode::new(&multi).run().unwrap(), image);
    }
}

#[test]
fn lossy_webp_with_alpha_does_not_depend_on_threads() {
    let image = picture(600, 500, ColorType::Rgba);
    let how = Encode::WebpLossy { quality: 80 };
    assert_eq!(
        image.encode_threaded(how, 1).unwrap(),
        image.encode_threaded(how, 4).unwrap()
    );
}
