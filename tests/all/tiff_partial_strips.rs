//! `Decode::partial` inside a strip or tile of a TIFF: a file with a single strip keeps the rows before a cut.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Image, TiffCompression, Verdict};

const COMPRESSIONS: [TiffCompression; 5] = [
    TiffCompression::None,
    TiffCompression::Lzw,
    TiffCompression::PackBits,
    TiffCompression::Deflate,
    TiffCompression::Zstd,
];

fn picture(width: u32, height: u32) -> Image {
    let mut state = 0x9E37_79B9u32;
    let data = (0..width * height * 3)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (i / 90 % 200 + state % 9) as u8
        })
        .collect();
    Image::from_u8(width, height, ColorType::Rgb, data).unwrap()
}

fn fixture(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiff");
    std::fs::read(dir.join(name)).unwrap()
}

fn rows_agree(a: &Image, b: &Image) -> Vec<bool> {
    let len = a.width() as usize * a.channels();
    assert_eq!(
        (a.width(), a.height(), a.channels()),
        (b.width(), b.height(), b.channels())
    );
    let (a, b) = (a.samples_u16(), b.samples_u16());
    a.chunks(len).zip(b.chunks(len)).map(|(x, y)| x == y).collect()
}

/// The valid rows of `file` cut to each percentage, checked against `image`.
fn valid_rows_of_cuts(file: &[u8], image: &Image, name: &str) -> Vec<usize> {
    [30, 55, 80]
        .map(|percent| {
            let report = Decode::new(&file[..file.len() * percent / 100]).run_report();
            assert_eq!(report.verdict, Verdict::Partial, "{name} {percent}%");
            let extent = report.extent.unwrap();
            assert_eq!(extent.total_rows, image.height() as usize, "{name} {percent}%");
            let agree = rows_agree(&report.image.unwrap(), image);
            assert!(agree[..extent.valid_rows].iter().all(|&same| same), "{name} {percent}%");
            extent.valid_rows
        })
        .to_vec()
}

#[test]
fn a_cut_strip_keeps_its_rows() {
    // One strip, and many strips read in parallel batches.
    for (width, height) in [(60, 100), (400, 500)] {
        let image = picture(width, height);
        // The blocks of Zstandard are larger than the only strip of the small picture.
        let small = height < 200;
        for compression in COMPRESSIONS
            .into_iter()
            .filter(|&c| !small || c != TiffCompression::Zstd)
        {
            let file = image.encode(Encode::TiffWith { compression }).unwrap();
            let name = format!("{compression:?} {width}x{height}");
            let valid = valid_rows_of_cuts(&file, &image, &name);
            for (percent, rows) in [30, 55, 80].into_iter().zip(valid) {
                let expected = height as usize * percent / 100;
                assert!(
                    rows.abs_diff(expected) <= height as usize / 8,
                    "{name}: {rows} rows of a file cut to {percent}%"
                );
            }
        }
    }
}

#[test]
fn a_cut_group_4_strip_keeps_its_rows() {
    let (width, height) = (200u32, 160u32);
    let bits = (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            u16::from((x * x / 40 + y * 3) % 23 >= 9)
        })
        .collect();
    let image = Image::from_samples(width, height, 1, ColorType::Gray, bits).unwrap();
    let file = image
        .encode(Encode::TiffWith {
            compression: TiffCompression::CcittG4,
        })
        .unwrap();
    let whole = imagia::decode(&file).unwrap();
    assert_eq!(whole, image);
    let valid = valid_rows_of_cuts(&file, &whole, "G4");
    assert!(valid[0] > 10 && valid[1] > valid[0] && valid[2] > valid[1], "{valid:?}");
}

#[test]
fn a_bad_group_3_row_does_not_lose_the_following_ones() {
    const FEW_ROWS: usize = 5;
    for name in ["g3-1d.tif", "g3-1d-fill.tif", "g3-2d.tif", "g3-2d-fill.tif"] {
        let file = fixture(name);
        let whole = imagia::decode(&file).unwrap();
        let (mut checked, mut local, mut noticed) = (0, 0, 0);
        for at in (file.len() / 5..file.len() / 2).step_by(13) {
            let mut damaged = file.clone();
            damaged[at] ^= 0x3C;
            damaged[at + 1] ^= 0x99;
            let Ok(image) = Decode::new(&damaged).partial(true).run() else {
                continue;
            };
            if (image.width(), image.height()) != (whole.width(), whole.height()) {
                continue;
            }
            let wrong = rows_agree(&image, &whole).iter().filter(|&&same| !same).count();
            if wrong == 0 {
                continue;
            }
            checked += 1;
            local += usize::from(wrong <= FEW_ROWS);
            noticed += usize::from(Decode::new(&damaged).strict(true).run().is_err());
        }
        // A damaged end of line loses a row and moves the ones below, any other damage stays local.
        assert!(
            local > 0 && local * 2 >= checked,
            "{name}: {local} of {checked} stayed local"
        );
        assert!(noticed > 0, "{name}: strict accepts every damage");
    }
}

#[cfg(feature = "jpeg")]
#[test]
fn the_extent_of_a_damaged_jpeg_tile_counts_picture_rows() {
    let file = fixture("jpeg-tiled.tif");
    let whole = imagia::decode(&file).unwrap();
    let mut partial = 0;
    for at in (file.len() / 6..file.len() * 5 / 6).step_by(97) {
        let mut damaged = file.clone();
        damaged[at..at + 6].fill(0xFF);
        let report = Decode::new(&damaged).run_report();
        if let (Verdict::Partial, Some(extent)) = (report.verdict, report.extent) {
            // Without a directory only a tile is found.
            let image = report.image.unwrap();
            assert_eq!(extent.total_rows, image.height() as usize, "damaged at {at}");
            partial += usize::from(image.height() == whole.height());
        }
    }
    assert!(partial > 0);
}
