#![allow(clippy::unwrap_used)]

use imagia::{Batch, ColorType, Decode, Encode, Image};

fn picture(w: u32, h: u32, seed: u32) -> Image {
    let mut state = seed;
    let data: Vec<u8> = (0..w * h * 3)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if i % 4 == 0 {
                (state >> 24) as u8
            } else {
                ((i / 3) % 251) as u8
            }
        })
        .collect();
    Image::from_u8(w, h, ColorType::Rgb, data).unwrap()
}

#[test]
fn png_encode_threads_round_trip() {
    let image = picture(1500, 1200, 1);
    let single = image.encode_threaded(Encode::Png, 1).unwrap();
    let multi = image.encode_threaded(Encode::Png, 4).unwrap();
    for bytes in [&single, &multi] {
        assert_eq!(Decode::new(bytes).run().unwrap().as_u8(), image.as_u8());
    }
}

#[test]
fn png_single_thread_matches_default_encoder_output_for_small_images() {
    let image = picture(64, 48, 2);
    assert_eq!(
        image.encode_threaded(Encode::Png, 1).unwrap(),
        image.encode_threaded(Encode::Png, 8).unwrap()
    );
}

#[test]
fn tiff_encode_threads_round_trip() {
    let image = picture(1200, 1000, 3);
    let how = Encode::TiffWith {
        compression: imagia::TiffCompression::Deflate,
    };
    for threads in [1, 4] {
        let bytes = image.encode_threaded(how, threads).unwrap();
        for decode_threads in [1, 4] {
            let back = Decode::new(&bytes).threads(decode_threads).run().unwrap();
            assert_eq!(back.as_u8(), image.as_u8());
        }
    }
}

#[test]
fn batch_matches_single_decodes() {
    let images: Vec<Image> = (0..6).map(|n| picture(100 + n * 7, 80, n)).collect();
    let files: Vec<Vec<u8>> = images.iter().map(|i| i.encode(Encode::Png).unwrap()).collect();
    let inputs: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    for batch in [
        Batch::new().threads(1),
        Batch::new().threads(4),
        Batch::new().threads(8).per_image(2),
    ] {
        let out = batch.decode(&inputs, |d| d);
        assert_eq!(out.len(), images.len());
        for (got, want) in out.into_iter().zip(&images) {
            assert_eq!(got.unwrap().as_u8(), want.as_u8());
        }
    }
}

#[test]
fn batch_hands_over_each_picture_with_its_index() {
    let images: Vec<Image> = (0..7).map(|n| picture(60 + n * 9, 40, n)).collect();
    let mut files: Vec<Vec<u8>> = images.iter().map(|i| i.encode(Encode::Png).unwrap()).collect();
    files.push(b"not an image".to_vec());
    let inputs: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let limits = imagia::Limits {
        max_pixels: 100 * 40,
        ..Default::default()
    };
    for threads in [1, 4] {
        let mut got: Vec<Option<Option<Image>>> = vec![None; inputs.len()];
        Batch::new().threads(threads).decode_each(
            &inputs,
            |d| d.limits(limits),
            |index, result| assert!(got[index].replace(result.ok()).is_none(), "{index} twice"),
        );
        for (index, result) in got.into_iter().enumerate() {
            let want = images.get(index).filter(|image| image.width() <= 100);
            assert_eq!(result.expect("handed over").as_ref(), want, "{index}");
        }
    }
}

#[test]
fn batch_reports_errors_per_input() {
    let good = picture(10, 10, 9).encode(Encode::Png).unwrap();
    let bad = b"not an image".to_vec();
    let out = Batch::new()
        .threads(2)
        .decode(&[good.as_slice(), bad.as_slice()], |d| d);
    out[0].as_ref().unwrap();
    out[1].as_ref().unwrap_err();
}

#[test]
fn batch_encode_keeps_order() {
    let images: Vec<Image> = (0..4).map(|n| picture(50 + n * 5, 40, n)).collect();
    let refs: Vec<&Image> = images.iter().collect();
    let out = Batch::new().threads(3).encode(&refs, |_| Encode::Png);
    for (bytes, image) in out.into_iter().zip(&images) {
        assert_eq!(Decode::new(&bytes.unwrap()).run().unwrap().as_u8(), image.as_u8());
    }
}

#[cfg(feature = "dds")]
#[test]
fn dds_block_compression_is_identical_for_any_thread_count() {
    let image = picture(512, 512, 5);
    for format in [imagia::BlockFormat::Bc1, imagia::BlockFormat::Bc3] {
        let one = image.encode_threaded(Encode::DdsBlock { format }, 1).unwrap();
        let many = image.encode_threaded(Encode::DdsBlock { format }, 4).unwrap();
        assert!(one == many, "{format:?}");
    }
}

#[test]
fn png_decode_bands_match_the_serial_decode() {
    let rgb = picture(1400, 900, 5);
    let wide_samples: Vec<u16> = (0..1400u32 * 900 * 2)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 16) as u16)
        .collect();
    let wide = Image::from_samples(1400, 900, 16, ColorType::GrayAlpha, wide_samples).unwrap();
    for image in [rgb, wide] {
        let bytes = image.encode_threaded(Encode::Png, 1).unwrap();
        let single = Decode::new(&bytes).threads(1).run().unwrap();
        let banded = Decode::new(&bytes).threads(4).run().unwrap();
        assert_eq!(single, banded);
        assert_eq!(single, image);
    }
}

#[test]
fn interlaced_png_decode_passes_match_the_serial_decode() {
    let image = picture(1400, 900, 9);
    let bytes = image.encode_threaded(Encode::PngInterlaced, 1).unwrap();
    let single = Decode::new(&bytes).threads(1).run().unwrap();
    let parallel = Decode::new(&bytes).threads(4).run().unwrap();
    assert_eq!(single, parallel);
    assert_eq!(single, image);
}
