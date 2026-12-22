//! Runs only without the `std` feature (`cargo test --no-default-features --features alloc,png,... --test no_std`): the
//! library then uses libm, hashbrown, spin and its own `cpuid` detection, which these round trips exercise.
#![cfg(not(feature = "std"))]

use imagia::{ColorType, Decode, Encode, Image, Limits};

const SIDE: u32 = 67;

fn picture(color: ColorType) -> Image {
    let channels = color.channels();
    let mut data = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            for c in 0..channels as u32 {
                data.push(((x * 3 + y * 5 + c * 40 + (x * y) / 7) % 256) as u8);
            }
        }
    }
    Image::from_u8(SIDE, SIDE, color, data).unwrap()
}

fn round_trip_exact(how: Encode, color: ColorType) {
    let image = picture(color);
    let bytes = image.encode(how).unwrap();
    let back = imagia::decode(&bytes).unwrap();
    assert_eq!((back.width(), back.height()), (SIDE, SIDE));
    assert_eq!(back.to_color(color).as_u8(), image.as_u8(), "{how:?}");
}

#[cfg(feature = "png")]
#[test]
fn png() {
    round_trip_exact(Encode::Png, ColorType::Rgba);
    round_trip_exact(Encode::Png, ColorType::Gray);
}

#[cfg(feature = "bmp")]
#[test]
fn bmp() {
    round_trip_exact(Encode::Bmp, ColorType::Rgb);
}

#[cfg(feature = "tiff")]
#[test]
fn tiff() {
    round_trip_exact(Encode::Tiff, ColorType::Rgb);
}

#[cfg(feature = "qoi")]
#[test]
fn qoi() {
    round_trip_exact(Encode::Qoi, ColorType::Rgba);
}

#[cfg(feature = "webp")]
#[test]
fn webp_lossless_and_lossy() {
    round_trip_exact(Encode::Webp, ColorType::Rgba);
    round_trip_exact(Encode::WebpFast, ColorType::Rgba);
    let bytes = picture(ColorType::Rgb)
        .encode(Encode::WebpLossy { quality: 80 })
        .unwrap();
    assert_eq!(imagia::decode(&bytes).unwrap().width(), SIDE);
}

#[cfg(feature = "gif")]
#[test]
fn gif() {
    let bytes = picture(ColorType::Rgb).encode(Encode::Gif).unwrap();
    assert_eq!(imagia::decode(&bytes).unwrap().width(), SIDE);
}

#[cfg(feature = "jpeg")]
#[test]
fn jpeg_lossy_stays_close() {
    let image = picture(ColorType::Rgb);
    let bytes = image
        .encode(Encode::Jpeg {
            quality: 95,
            subsampling: imagia::Subsampling::S444,
        })
        .unwrap();
    let back = imagia::decode(&bytes).unwrap();
    let (a, b) = (image.as_u8().unwrap(), back.as_u8().unwrap());
    let worst = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
    assert!(worst <= 24, "worst sample error {worst}");
}

#[cfg(feature = "jpeg")]
#[test]
fn jpeg_scaled_and_threads_are_accepted() {
    let bytes = picture(ColorType::Rgb)
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: imagia::Subsampling::S420,
        })
        .unwrap();
    let half = Decode::new(&bytes)
        .scale(imagia::Scale::Half)
        .threads(4)
        .limits(Limits::default())
        .run()
        .unwrap();
    assert_eq!(half.width(), SIDE.div_ceil(2));
}

#[test]
fn garbage_is_an_error() {
    assert!(imagia::decode(&[0x12; 64]).is_err());
}
