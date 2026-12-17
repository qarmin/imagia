use imagia::{ColorType, Decode, Encode, Image, Pixels};

fn picture(w: u32, h: u32) -> Image {
    let data: Vec<u8> = (0..w as usize * h as usize * 3)
        .map(|i| (i / 3 % 251) as u8 ^ ((i as u32).wrapping_mul(2_654_435_761) >> 29) as u8)
        .collect();
    Image::from_u8(w, h, ColorType::Rgb, data).expect("buffer matches the dimensions")
}

fn rows_equal(a: &Image, b: &Image, rows: std::ops::Range<usize>) -> bool {
    let (Pixels::U8(a_px), Pixels::U8(b_px)) = (a.pixels(), b.pixels()) else {
        panic!("8-bit pixels expected")
    };
    let row = a.width() as usize * 3;
    a_px[rows.start * row..rows.end * row] == b_px[rows.start * row..rows.end * row]
}

#[test]
fn truncated_modular_file_keeps_the_complete_groups() {
    let image = picture(600, 600);
    let bytes = image.encode(Encode::Jxl).unwrap();
    let cut = &bytes[..bytes.len() * 7 / 10];
    Decode::new(cut).run().unwrap_err();
    let partial = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((partial.width(), partial.height()), (600, 600));
    assert_ne!(partial, image);
    assert!(rows_equal(&partial, &image, 0..200), "the first group row is complete");
    assert_eq!(Decode::new(&bytes).partial(true).run().unwrap(), image);
}

#[test]
fn truncated_lossy_file_keeps_the_complete_groups() {
    let image = picture(600, 600);
    let bytes = image.encode(Encode::JxlLossy { quality: 90 }).unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    let cut = &bytes[..bytes.len() * 7 / 10];
    Decode::new(cut).run().unwrap_err();
    let partial = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((partial.width(), partial.height()), (600, 600));
    assert_ne!(partial, whole);
    assert!(rows_equal(&partial, &whole, 0..200), "the first group row is complete");
    assert_eq!(Decode::new(&bytes).partial(true).run().unwrap(), whole);
}

#[test]
fn lossy_groups_without_data_show_the_lf_image() {
    let image = picture(600, 600);
    let bytes = image.encode(Encode::JxlLossy { quality: 90 }).unwrap();
    let cut = &bytes[..bytes.len() * 7 / 10];
    let partial = Decode::new(cut).partial(true).run().unwrap();
    let Pixels::U8(px) = partial.pixels() else {
        panic!("8-bit pixels expected")
    };
    let last_rows = &px[500 * 600 * 3..];
    let mean = last_rows.iter().map(|&v| u64::from(v)).sum::<u64>() / last_rows.len() as u64;
    assert!((60..200).contains(&mean), "mean {mean}");
}
