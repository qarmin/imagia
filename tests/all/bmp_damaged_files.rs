#![cfg(feature = "bmp")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{ColorType, Decode, Encode, Image};

fn gradient(w: u32, h: u32) -> Image {
    let data = (0..w * h * 3).map(|i| (i * 7 % 251) as u8 | 1).collect();
    Image::from_u8(w, h, ColorType::Rgb, data).unwrap()
}

#[test]
fn partial_decode_of_a_truncated_file_keeps_the_rows_before_the_cut() {
    let original = gradient(20, 20);
    let bytes = original.encode(Encode::Bmp).unwrap();
    let cut = &bytes[..bytes.len() - 20 * 3 * 5];
    Decode::new(cut).run().unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width(), image.height()), (20, 20));
    let (kept, full) = (image.as_u8().unwrap(), original.as_u8().unwrap());
    let row = 20 * 3;
    assert_eq!(&kept[15 * row..], &full[15 * row..]);
    assert!(kept[..5 * row].iter().all(|&b| b == 0));
}

#[test]
fn partial_decode_of_an_intact_file_matches_the_plain_decode() {
    let bytes = gradient(9, 7).encode(Encode::Bmp).unwrap();
    assert_eq!(
        Decode::new(&bytes).partial(true).run().unwrap(),
        Decode::new(&bytes).run().unwrap()
    );
}

#[test]
fn partial_decode_of_a_truncated_rle_file_keeps_the_rows_before_the_cut() {
    let data = (0..32 * 32).map(|i| (i * 37 % 251) as u8).collect();
    let original = Image::from_u8(32, 32, ColorType::Gray, data).unwrap();
    let bytes = original.encode(Encode::BmpRle).unwrap();
    let cut = &bytes[..bytes.len() - 20];
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width(), image.height()), (32, 32));
    let (kept, full) = (image.as_u8().unwrap(), original.as_u8().unwrap());
    assert_eq!(&kept[32 * 24..], &full[32 * 24..]);
}
