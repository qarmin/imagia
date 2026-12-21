//! Turning borrowed 8-bit buffers into how their EXIF orientation displays them.
#![allow(clippy::unwrap_used)]

use imagia::{
    ColorType, ErrorKind, Image,
    ops::{Orientation, orient_u8},
};

const ALL: [Orientation; 8] = [
    Orientation::Normal,
    Orientation::FlipHorizontal,
    Orientation::Rotate180,
    Orientation::FlipVertical,
    Orientation::Transpose,
    Orientation::Rotate90,
    Orientation::Transverse,
    Orientation::Rotate270,
];

fn samples(width: u32, height: u32, channels: usize) -> Vec<u8> {
    (0..width as usize * height as usize * channels)
        .map(|i| (i * 7 % 251) as u8)
        .collect()
}

#[test]
fn orient_u8_matches_apply_orientation_for_every_orientation_and_layout() {
    for (color, channels) in [(ColorType::Gray, 1), (ColorType::Rgb, 3), (ColorType::Rgba, 4)] {
        let (width, height) = (5, 3);
        let pixels = samples(width, height, channels);
        let image = Image::from_u8(width, height, color, pixels.clone()).unwrap();
        for orientation in ALL {
            let expected = image.apply_orientation(orientation);
            let (shown_width, shown_height, shown) = orient_u8(width, height, channels, &pixels, orientation).unwrap();
            assert_eq!(
                (shown_width, shown_height),
                (expected.width(), expected.height()),
                "{orientation:?}"
            );
            assert_eq!((shown_width, shown_height), orientation.displayed(width, height));
            assert_eq!(shown, expected.as_u8().unwrap(), "{orientation:?} {channels}");
        }
    }
}

#[test]
fn the_named_turns_agree_with_their_orientations() {
    let image = Image::from_u8(4, 3, ColorType::Gray, samples(4, 3, 1)).unwrap();
    assert_eq!(image.apply_orientation(Orientation::Rotate90), image.rotate90());
    assert_eq!(image.apply_orientation(Orientation::Rotate180), image.rotate180());
    assert_eq!(image.apply_orientation(Orientation::Rotate270), image.rotate270());
    assert_eq!(
        image.apply_orientation(Orientation::FlipHorizontal),
        image.flip_horizontal()
    );
    assert_eq!(
        image.apply_orientation(Orientation::FlipVertical),
        image.flip_vertical()
    );
    assert_eq!(
        image.apply_orientation(Orientation::Transpose),
        image.rotate90().flip_horizontal()
    );
    assert_eq!(
        image.apply_orientation(Orientation::Transverse),
        image.rotate270().flip_horizontal()
    );
}

#[test]
fn orient_u8_refuses_a_buffer_of_the_wrong_size() {
    assert_eq!(
        orient_u8(2, 2, 4, &[0; 15], Orientation::Rotate90).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        orient_u8(0, 2, 4, &[], Orientation::Rotate90).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        orient_u8(2, 2, 0, &[], Orientation::Rotate90).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
}
