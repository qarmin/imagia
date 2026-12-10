#![cfg(feature = "jpeg-ls")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Format, Image};

fn picture(w: u32, h: u32) -> Image {
    let data: Vec<u8> = (0..w as usize * h as usize * 3)
        .map(|i| (i / 3 % 251) as u8 ^ ((i as u32).wrapping_mul(2_654_435_761) >> 29) as u8)
        .collect();
    Image::from_u8(w, h, ColorType::Rgb, data).unwrap()
}

fn rows_equal(a: &Image, b: &Image, rows: std::ops::Range<usize>) -> bool {
    let stride = a.width() as usize * 3;
    let (a, b) = (a.samples_u16(), b.samples_u16());
    rows.into_iter()
        .all(|y| a[y * stride..(y + 1) * stride] == b[y * stride..(y + 1) * stride])
}

fn partial(bytes: &[u8]) -> Image {
    Decode::new(bytes).format(Format::JpegLs).partial(true).run().unwrap()
}

#[test]
fn cut_file_keeps_the_rows_read() {
    let image = picture(64, 80);
    for encode in [Encode::JpegLs, Encode::JpegLsSample { near: 0 }] {
        let bytes = image.encode(encode).unwrap();
        let cut = &bytes[..bytes.len() * 2 / 3];
        Decode::new(cut).format(Format::JpegLs).run().unwrap_err();
        let got = partial(cut);
        assert_eq!((got.width(), got.height()), (64, 80));
        assert!(rows_equal(&image, &got, 0..40));
        let last = &got.samples_u16()[79 * 64 * 3..];
        assert!(last.iter().all(|&v| v == 0));
    }
}

#[test]
fn separate_scans_keep_the_components_read() {
    let image = picture(48, 48);
    let bytes = image.encode(Encode::JpegLsSeparate { near: 0 }).unwrap();
    let got = partial(&bytes[..bytes.len() * 2 / 3]);
    let (a, b) = (image.samples_u16(), got.samples_u16());
    let equal = a.iter().zip(b.iter()).step_by(3).filter(|(x, y)| x == y).count();
    assert!(equal >= 48 * 48 / 2, "{equal}");
}

#[test]
fn damaged_interval_is_skipped_at_the_next_restart_marker() {
    let image = picture(64, 80);
    let bytes = image.encode(Encode::JpegLsRestart { near: 0, rows: 16 }).unwrap();
    let markers: Vec<usize> = (0..bytes.len() - 1)
        .filter(|&i| bytes[i] == 0xFF && (0xD0..=0xD7).contains(&bytes[i + 1]))
        .collect();
    assert!(markers.len() >= 4);
    let mut damaged = bytes;
    damaged[markers[1] + 2..markers[2]].fill(0x55);
    Decode::new(&damaged).format(Format::JpegLs).run().unwrap_err();
    let got = partial(&damaged);
    assert!(rows_equal(&image, &got, 0..32));
    assert!(rows_equal(&image, &got, 48..80));
}

#[test]
fn intact_file_is_unchanged() {
    let image = picture(64, 80);
    let bytes = image.encode(Encode::JpegLs).unwrap();
    assert_eq!(partial(&bytes), image);
}
