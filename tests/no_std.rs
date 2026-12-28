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

#[cfg(feature = "jxl")]
#[test]
fn jxl_lossless_and_lossy() {
    for color in [ColorType::Gray, ColorType::Rgb, ColorType::Rgba] {
        round_trip_exact(Encode::Jxl, color);
        round_trip_exact(Encode::JxlLosslessWp, color);
    }
    let smooth = (0..SIDE * SIDE)
        .flat_map(|i| [i % SIDE * 3, i / SIDE * 3, i % SIDE + i / SIDE].map(|v| v as u8))
        .collect();
    let smooth = Image::from_u8(SIDE, SIDE, ColorType::Rgb, smooth).unwrap();
    let worst = worst_error(&smooth, Encode::JxlLossy { quality: 95 });
    assert!(worst <= 24, "worst sample error {worst}");
}

/// The EXIF of this file of `cjxl` is in a Brotli compressed box.
#[cfg(feature = "jxl")]
#[test]
fn jxl_compressed_exif() {
    let bytes = include_bytes!("data/jxl_meta/cjxl_brob_exif.jxl");
    let exif = imagia::metadata(bytes).unwrap().exif.unwrap();
    assert!(exif.starts_with(b"II*\0") || exif.starts_with(b"MM\0*"));
}

/// Largest difference of a sample after an RGB round trip.
#[cfg(any(feature = "jpeg", feature = "jxl"))]
fn worst_error(image: &Image, how: Encode) -> u8 {
    let back = imagia::decode(&image.encode(how).unwrap()).unwrap();
    let (a, b) = (image.as_u8().unwrap(), back.as_u8().unwrap());
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap()
}

#[cfg(feature = "jpeg")]
#[test]
fn jpeg_lossy_stays_close() {
    let how = Encode::Jpeg {
        quality: 95,
        subsampling: imagia::Subsampling::S444,
    };
    let worst = worst_error(&picture(ColorType::Rgb), how);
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

/// `strict` compares the pictures with the hashes x265 stored of its own reconstruction.
#[cfg(feature = "heif")]
#[test]
fn hevc_sequence_matches_its_hashes() {
    let bytes = include_bytes!("sequence_fixtures/inter10.heics");
    let decode = || Decode::new(bytes).strict(true).threads(4);
    let frames = decode().frames().unwrap();
    assert_eq!(frames.len(), 9);
    let lazy: Vec<_> = decode().frame_iter().unwrap().map(Result::unwrap).collect();
    assert!(lazy.iter().zip(&frames).all(|(a, b)| a.image == b.image) && lazy.len() == 9);
}

#[cfg(all(feature = "heif", feature = "png"))]
#[test]
fn heif_lossless_pictures() {
    round_trip_exact(Encode::HeifUncompressed, ColorType::Rgba);
    let source = imagia::decode(include_bytes!("corpus/png/src00-61x37-explicit-rgb8.png")).unwrap();
    for bytes in [
        &include_bytes!("corpus/heif/src00-61x37-heif-enc-matrix-identity-lossless.heic")[..],
        &include_bytes!("corpus/heif/src00-61x37-heif-enc-unci-brotli.heic")[..],
    ] {
        assert!(imagia::decode(bytes).unwrap() == source);
    }
}
