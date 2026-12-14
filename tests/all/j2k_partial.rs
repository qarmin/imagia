#![cfg(feature = "jpeg2000")]

use imagia::{ColorType, Decode, Encode, Image, Pixels};

fn picture(w: u32, h: u32) -> Image {
    let data: Vec<u8> = (0..w as usize * h as usize * 3)
        .map(|i| (i / 3 % 251) as u8 ^ ((i as u32).wrapping_mul(2_654_435_761) >> 29) as u8)
        .collect();
    Image::from_u8(w, h, ColorType::Rgb, data).expect("buffer matches the dimensions")
}

fn tiled() -> Encode {
    Encode::Jpeg2000With {
        resolutions: 3,
        codeblock: 32,
        style: 0,
        tile: 64,
        layers: 1,
        order: 0,
    }
}

fn region_equal(a: &Image, b: &Image, x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> bool {
    let (Pixels::U8(a_px), Pixels::U8(b_px)) = (a.pixels(), b.pixels()) else {
        panic!("8-bit pixels expected")
    };
    let w = a.width() as usize;
    y.into_iter().all(|row| {
        let range = (row * w + x.start) * 3..(row * w + x.end) * 3;
        a_px[range.clone()] == b_px[range]
    })
}

#[test]
fn missing_tiles_are_mid_gray_and_complete_tiles_stay() {
    let image = picture(256, 256);
    let bytes = image.encode(tiled()).unwrap();
    let cut = &bytes[..bytes.len() / 2];
    let partial = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((partial.width(), partial.height()), (256, 256));
    assert_ne!(partial, image);
    assert!(
        region_equal(&partial, &image, 0..256, 0..64),
        "the first tile row is complete"
    );
    let Pixels::U8(px) = partial.pixels() else { panic!() };
    let last = (255 * 256 + 255) * 3;
    assert_eq!(
        &px[last..last + 3],
        &[128, 128, 128],
        "the missing last tile is mid gray"
    );
    assert_eq!(Decode::new(&bytes).partial(true).run().unwrap(), image);
}

#[test]
fn damaged_tile_part_header_keeps_earlier_tiles() {
    let image = picture(256, 256);
    let mut bytes = image.encode(tiled()).unwrap();
    let sots: Vec<usize> = bytes
        .windows(2)
        .enumerate()
        .filter(|(_, w)| *w == [0xFF, 0x90])
        .map(|(i, _)| i)
        .collect();
    assert!(sots.len() >= 16);
    let at = sots[8];
    bytes[at + 1] = 0x00;
    bytes[at + 2..at + 6].fill(0);
    let partial = Decode::new(&bytes).partial(true).run().unwrap();
    assert!(region_equal(&partial, &image, 0..256, 0..64));
    assert!(region_equal(&partial, &image, 0..64, 64..128));
}

#[test]
fn bad_packet_data_does_not_fail_the_whole_image() {
    let image = picture(128, 128);
    let bytes = image.encode(tiled()).unwrap();
    for start in (200..bytes.len() - 8).step_by(397) {
        let mut damaged = bytes.clone();
        damaged[start..start + 8].fill(0xFF);
        let _ = Decode::new(&damaged).partial(true).run();
    }
}
