//! `decode_jpeg_components`: the samples a PDF reader's `DCTDecode` filter needs.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Encode, Image, Subsampling, YccOutput};

const SIZE: (u32, u32) = (45, 29);

fn picture(color: ColorType) -> Image {
    let (w, h) = SIZE;
    let n = color.channels();
    let data = (0..(w * h) as usize * n)
        .map(|i| {
            let (x, y, c) = (i / n % w as usize, i / n / w as usize, i % n);
            ((x * 255 / w as usize + y * 2 + c * 70) % 256) as u8
        })
        .collect();
    Image::from_u8(w, h, color, data).unwrap()
}

fn jpeg(image: &Image, subsampling: Subsampling) -> Vec<u8> {
    image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling,
        })
        .unwrap()
}

fn inks() -> Vec<u8> {
    let (w, h) = SIZE;
    (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [
                x * 255 / (w - 1),
                y * 255 / (h - 1),
                (x + y) * 255 / (w + h - 2),
                (x * 3 + y) % 64,
            ]
            .map(|v| v as u8)
        })
        .collect()
}

#[test]
fn gray_and_converted_rgb_are_what_decode_gives() {
    for (color, subsampling) in [
        (ColorType::Gray, Subsampling::S444),
        (ColorType::Rgb, Subsampling::S420),
        (ColorType::Rgb, Subsampling::S444),
    ] {
        let bytes = jpeg(&picture(color), subsampling);
        let decoded = imagia::decode(&bytes).unwrap();
        let components = imagia::decode_jpeg_components(&bytes, YccOutput::Rgb).unwrap();
        assert_eq!((components.width, components.height), SIZE);
        assert_eq!(components.components, color.channels());
        assert_eq!(components.data, decoded.as_u8().unwrap(), "{color:?} {subsampling:?}");
    }
}

#[test]
fn stored_ycbcr_converts_to_about_the_rgb_of_decode() {
    for subsampling in [Subsampling::S444, Subsampling::S422, Subsampling::S420] {
        let bytes = jpeg(&picture(ColorType::Rgb), subsampling);
        let rgb = imagia::decode(&bytes).unwrap();
        let stored = imagia::decode_jpeg_components(&bytes, YccOutput::Stored).unwrap();
        assert_eq!(stored.components, 3);
        assert_ne!(stored.data, rgb.as_u8().unwrap(), "the samples stay YCbCr");
        for (ycc, rgb) in stored
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .zip(rgb.as_u8().unwrap().as_chunks::<3>().0)
        {
            let (y, cb, cr) = (f32::from(ycc[0]), f32::from(ycc[1]) - 128.0, f32::from(ycc[2]) - 128.0);
            let converted = [y + 1.402 * cr, y - 0.344_136 * cb - 0.714_136 * cr, y + 1.772 * cb];
            for (value, expected) in converted.into_iter().zip(rgb) {
                assert!(
                    (value.clamp(0.0, 255.0) - f32::from(*expected)).abs() <= 3.0,
                    "{ycc:?} -> {rgb:?}"
                );
            }
        }
    }
}

/// The fixture holds the YCbCr samples Pillow 12.1.1 gets from libjpeg-turbo (`Image.draft("YCbCr", size)`).
#[test]
fn stored_ycbcr_equals_the_samples_of_libjpeg() {
    let bytes = include_bytes!("../data/progressive-420-q95.jpg");
    let stored = imagia::decode_jpeg_components(bytes, YccOutput::Stored).unwrap();
    assert_eq!((stored.width, stored.height, stored.components), (61, 37, 3));
    assert!(stored.data == include_bytes!("../data/progressive-420-q95.ycc"));
}

#[test]
fn cmyk_and_ycck_keep_the_samples_as_stored() {
    let (w, h) = SIZE;
    for ycck in [false, true] {
        let bytes = imagia::encode_jpeg_cmyk(w, h, &inks(), 95, ycck).unwrap();
        let stored = imagia::decode_jpeg_components(&bytes, YccOutput::Rgb).unwrap();
        assert_eq!((stored.width, stored.height, stored.components), (w, h, 4));
        assert_eq!(stored.adobe_transform, Some(if ycck { 2 } else { 0 }));
        let (_, _, ink) = imagia::decode_jpeg_cmyk(&bytes).unwrap();
        let black_stored: Vec<u8> = stored.data.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        let black_ink: Vec<u8> = ink.as_chunks::<4>().0.iter().map(|p| 255 - p[3]).collect();
        assert_eq!(black_stored, black_ink, "K is stored inverted (Adobe), ycck {ycck}");
        if !ycck {
            let inverted: Vec<u8> = ink.iter().map(|v| 255 - v).collect();
            assert_eq!(stored.data, inverted, "plain CMYK is every ink inverted");
        }
    }
}

#[test]
fn narrow_subsampled_planes_repeat_their_samples_like_libjpeg() {
    // Adobe transform 0 makes the subsampled second and third components green and blue
    const ADOBE_RGB: [u8; 16] = *b"\xFF\xEE\x00\x0EAdobe\x00\x64\x00\x00\x00\x00\x00";
    let decoded = |width: u32| {
        let samples = (0..width * 4).flat_map(|i| [(i * 37 % 256) as u8, (i % width * 60) as u8, 128]);
        let image = Image::from_u8(width, 4, ColorType::Rgb, samples.collect()).unwrap();
        let mut file = jpeg(&image, Subsampling::S420);
        file.splice(2..2, ADOBE_RGB);
        let decoded = imagia::decode(&file).unwrap();
        assert_eq!(decoded.color(), ColorType::Rgb);
        decoded.samples_u16()
    };
    let greens = |samples: &[u16], width: usize| -> Vec<u16> { (0..width).map(|x| samples[x * 3 + 1]).collect() };
    let narrow = decoded(4);
    let row = greens(&narrow, 4);
    assert_eq!((row[0], row[2]), (row[1], row[3]));
    assert_ne!(row[0], row[2]);
    assert_eq!(row, greens(&narrow[12..], 4));
    let wide = greens(&decoded(6), 6);
    assert_ne!(wide[1], wide[0], "three samples are interpolated");
}
