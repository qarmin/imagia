#![cfg(all(
    feature = "png",
    feature = "tiff",
    feature = "webp",
    feature = "jpeg2000",
    feature = "htj2k"
))]
#![allow(clippy::unwrap_used)]

use imgalifier::{Batch, ColorType, Decode, Encode, Image};

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let data: Vec<u8> = (0..w as usize * h as usize * channels)
        .map(|i| {
            let pixel = (i / channels) as u32;
            (pixel % w * 3
                + pixel / w * 5
                + (i % channels) as u32 * 40
                + ((i as u32).wrapping_mul(2_654_435_761) >> 29)) as u8
        })
        .collect();
    Image::from_u8(w, h, color, data).unwrap()
}

#[test]
fn jpeg2000_decode_does_not_depend_on_threads() {
    for color in [ColorType::Gray, ColorType::Rgb] {
        let image = picture(300, 220, color);
        let file = image.encode(Encode::JPEG2000_DEFAULT).unwrap();
        let single = Decode::new(&file).threads(1).run().unwrap();
        for threads in [2, 4, 0] {
            assert_eq!(Decode::new(&file).threads(threads).run().unwrap(), single);
        }
        assert_eq!(single, image);
    }
}

#[test]
fn jpeg2000_encode_does_not_depend_on_threads() {
    let image = picture(257, 190, ColorType::Rgb);
    let how = Encode::Jpeg2000 {
        resolutions: 4,
        codeblock: 32,
    };
    assert_eq!(
        image.encode_threaded(how, 1).unwrap(),
        image.encode_threaded(how, 4).unwrap()
    );
}

#[test]
fn htj2k_decode_does_not_depend_on_threads() {
    let image = picture(260, 200, ColorType::Rgb);
    let file = image.encode(Encode::HTJ2K_DEFAULT).unwrap();
    let single = Decode::new(&file).threads(1).run().unwrap();
    assert_eq!(Decode::new(&file).threads(4).run().unwrap(), single);
}

#[test]
fn mixed_format_batch_matches_single_decodes_for_every_budget() {
    let image = picture(120, 90, ColorType::Rgb);
    let files: Vec<Vec<u8>> = [
        Encode::Png,
        Encode::Tiff,
        Encode::Webp,
        Encode::JPEG2000_DEFAULT,
        Encode::HTJ2K_DEFAULT,
    ]
    .into_iter()
    .map(|how| image.encode(how).unwrap())
    .collect();
    let inputs: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let single: Vec<Image> = inputs
        .iter()
        .map(|bytes| Decode::new(bytes).threads(1).run().unwrap())
        .collect();
    for batch in [
        Batch::new().threads(1),
        Batch::new().threads(3),
        Batch::new().threads(16),
        Batch::new().threads(8).per_image(1),
    ] {
        let out = batch.decode(&inputs, |d| d);
        assert_eq!(out.len(), single.len());
        for (got, want) in out.iter().zip(&single) {
            assert_eq!(got.as_ref().unwrap(), want);
        }
    }
}

/// Every corpus file (or `IMGALIFIER_DIFF_DIR`, e.g. the T.803 conformance streams) decodes the same with 1 and 4
/// threads: tiles and the code-blocks of a resolution are decoded in parallel.
#[test]
fn jpeg2000_files_decode_the_same_with_threads() {
    let dir = std::env::var("IMGALIFIER_DIFF_DIR").unwrap_or_else(|_| "tests/corpus/jpeg2000".into());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.map(|e| e.unwrap().path()) {
        let bytes = std::fs::read(&path).unwrap();
        let single = Decode::new(&bytes).threads(1).run();
        let multi = Decode::new(&bytes).threads(4).run();
        match (single, multi) {
            (Ok(a), Ok(b)) => assert!(a == b, "{}", path.display()),
            (Err(_), Err(_)) => {}
            (a, b) => panic!("{}: {:?} vs {:?}", path.display(), a.is_ok(), b.is_ok()),
        }
    }
}
