//! Lossy WebP encoder: the rate distortion mode choice and fitted probabilities must keep the error low for the size.

use imagia::{ColorType, Decode, Encode, Image};

const SIZE: usize = 160;

fn picture() -> Image {
    let mut data = Vec::with_capacity(SIZE * SIZE * 3);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let edge = if x + y > SIZE { 70.0 } else { 0.0 };
            for c in 0..3 {
                let wave = (x as f32 * 0.07 + c as f32).sin() * (y as f32 * 0.05).cos();
                data.push((90.0 + 60.0 * wave + edge).clamp(0.0, 255.0) as u8);
            }
        }
    }
    Image::from_u8(SIZE as u32, SIZE as u32, ColorType::Rgb, data).unwrap()
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn smooth_picture_is_small_and_close_to_the_source() {
    let source = picture();
    let file = source.encode(Encode::WebpLossy { quality: 75 }).unwrap();
    let decoded = Decode::new(&file).run().unwrap().to_color(ColorType::Rgb);
    let db = psnr(source.as_u8().unwrap(), decoded.as_u8().unwrap());
    assert!(db > 36.0, "{db} dB");
    assert!(file.len() < SIZE * SIZE * 3 / 12, "{} bytes", file.len());
}

#[test]
fn higher_quality_lowers_the_error() {
    let source = picture();
    let error = |quality| {
        let file = source.encode(Encode::WebpLossy { quality }).unwrap();
        let decoded = Decode::new(&file).run().unwrap().to_color(ColorType::Rgb);
        psnr(source.as_u8().unwrap(), decoded.as_u8().unwrap())
    };
    assert!(error(90) > error(50) + 2.0);
}
