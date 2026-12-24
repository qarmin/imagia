//! Radiance HDR: the eight scanline orientations, run-length corner cases, sizes beyond `u32` and values RGBE cannot hold.
#![cfg(feature = "hdr")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, EncodeFloat, Error, FloatImage, Limits};

const ONE: u8 = 129;

/// 3x2 picture whose red channel counts the pixels in the order they are stored.
fn stored(resolution: &str) -> Vec<u8> {
    let mut file = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n{resolution}\n").into_bytes();
    for n in 0..6u8 {
        file.extend_from_slice(&[n * 8, 0, 0, ONE]);
    }
    file
}

fn red_order(resolution: &str) -> Vec<u8> {
    let image = Decode::new(&stored(resolution)).run_float().unwrap();
    assert_eq!((image.width(), image.height()), (3, 2), "{resolution}");
    image.data().iter().step_by(3).map(|v| (v * 16.0) as u8).collect()
}

#[test]
fn every_orientation_puts_the_pixels_in_place() {
    // Radiance: the first axis counts scanlines, `-Y` starts at the top, `+X` at the left
    for (resolution, expected) in [
        ("-Y 2 +X 3", [0, 1, 2, 3, 4, 5]),
        ("-Y 2 -X 3", [2, 1, 0, 5, 4, 3]),
        ("+Y 2 +X 3", [3, 4, 5, 0, 1, 2]),
        ("+Y 2 -X 3", [5, 4, 3, 2, 1, 0]),
        ("+X 3 -Y 2", [0, 2, 4, 1, 3, 5]),
        ("-X 3 -Y 2", [4, 2, 0, 5, 3, 1]),
        ("+X 3 +Y 2", [1, 3, 5, 0, 2, 4]),
        ("-X 3 +Y 2", [5, 3, 1, 4, 2, 0]),
    ] {
        assert_eq!(red_order(resolution), expected, "{resolution}");
    }
    for bad in ["-Y 2 +Y 3", "2 3", "-Y 0 +X 3", "*Y 2 +X 3"] {
        assert!(
            matches!(Decode::new(&stored(bad)).run(), Err(Error::Corrupt { .. })),
            "{bad}"
        );
    }
}

#[test]
fn a_side_beyond_u32_does_not_slip_past_the_limits() {
    for resolution in [
        "-Y 1 +X 4294967297",
        "-Y 4294967297 +X 1",
        "-Y 1 +X 4611686018427387905",
    ] {
        for limits in [Limits::default(), Limits::none()] {
            let result = Decode::new(&stored(resolution)).limits(limits).run();
            assert!(matches!(result, Err(Error::Corrupt { .. })), "{resolution}: {result:?}");
        }
    }
}

#[test]
fn old_style_runs_take_their_high_bytes_from_further_run_pixels() {
    let file = |width: usize, body: &[[u8; 4]]| {
        let mut file = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X {width}\n").into_bytes();
        file.extend(body.iter().flatten());
        file
    };
    let first = [128, 64, 32, ONE];
    // 1 + 0x02 + 0x0100 pixels
    let long = file(259, &[first, [1, 1, 1, 2], [1, 1, 1, 1]]);
    let image = Decode::new(&long).run_float().unwrap();
    assert_eq!(image.data(), [1.0, 0.5, 0.25].repeat(259));
    // runs of length zero only move the shift on, also past the width of the counter
    let mut zeros = vec![first];
    zeros.resize(12, [1, 1, 1, 0]);
    zeros.push([64, 64, 64, ONE]);
    let image = Decode::new(&file(2, &zeros)).run_float().unwrap();
    assert_eq!(image.data(), [1.0, 0.5, 0.25, 0.5, 0.5, 0.5]);
    Decode::new(&file(4, &[first, [1, 1, 1, 9]])).run().unwrap_err();
}

#[test]
fn values_beyond_rgbe_are_clamped_when_encoding() {
    let largest = 255.0 * 2f32.powi(119);
    let data = vec![
        f32::INFINITY,
        1.0,
        0.0,
        f32::MAX,
        f32::NAN,
        -1.0,
        largest,
        largest / 2.0,
        0.0,
        f32::NAN,
        f32::NAN,
        f32::NAN,
        f32::NEG_INFINITY,
        0.5,
        1e-40,
    ];
    let image = FloatImage::new(5, 1, ColorType::Rgb, data).unwrap();
    let bytes = image.encode(EncodeFloat::Hdr).unwrap();
    let back = Decode::new(&bytes).run_float().unwrap();
    let half = 127.0 * 2f32.powi(119);
    assert_eq!(
        back.data(),
        [
            largest, 0.0, 0.0, largest, 0.0, 0.0, largest, half, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0
        ]
    );
}

#[test]
fn a_cut_bottom_up_file_reports_the_rows_at_the_bottom() {
    let mut file = stored("+Y 2 +X 3");
    file.truncate(file.len() - 4);
    let report = Decode::new(&file).run_report();
    let extent = report.extent.unwrap();
    assert_eq!((extent.valid_rows, extent.total_rows, extent.bottom_up), (1, 2, true));
    let red: Vec<u16> = report.image.unwrap().samples_u16().iter().step_by(3).copied().collect();
    assert_eq!(red[..3], [0, 0, 0]);
    assert!(red[4] > 0 && red[5] > red[4]);
}
