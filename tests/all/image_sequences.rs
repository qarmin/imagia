//! Image sequences of HEIF (HEVC) and AVIF files from `scripts/make_test_sequences.py`: a 16x12 square that moves by 8 pixels per frame, in the `inter*` files a 20x20 one that moves by 6 over a moving texture. HEVC pictures are checked against the MD5 hash x265 stored of its own reconstruction, AVIF ones against what `avifdec` writes.
#![cfg(all(feature = "avif", feature = "heif", feature = "png"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{ColorType, Decode, Error, Frame, Image, Limits};

const FRAMES: usize = 3;
const INTER_FRAMES: usize = 9;
const BACKGROUND: [u16; 4] = [40, 90, 160, 128];
const SQUARE: [u16; 4] = [220, 60, 40, 255];
/// Room for the loss of the encoder and the chroma of neighbouring pixels.
const LOSS: u16 = 6;

fn file(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sequence_fixtures");
    std::fs::read(dir.join(name)).unwrap()
}

fn checked_frames(name: &str, count: usize) -> Vec<Frame> {
    let frames = Decode::new(&file(name)).strict(true).frames().unwrap();
    assert_eq!(frames.len(), count, "{name}");
    assert!(frames.iter().all(|f| f.delay_ms == 40), "{name}");
    frames
}

fn pixel(image: &Image, x: usize, y: usize) -> Vec<u16> {
    let channels = image.color().channels();
    let at = (y * image.width() as usize + x) * channels;
    image.samples_u16()[at..at + channels].to_vec()
}

fn assert_near(got: &[u16], expected: &[u16], scale: u16, what: &str) {
    for (g, e) in got.iter().zip(expected) {
        assert!(
            g.abs_diff(e * scale) <= LOSS * scale,
            "{what}: {got:?} against {expected:?}"
        );
    }
}

fn assert_square_moves(name: &str, color: ColorType, bits: u8) {
    let scale = if bits == 8 { 1 } else { 257 };
    for (n, frame) in checked_frames(name, FRAMES).iter().enumerate() {
        let what = format!("{name} frame {n}");
        assert_eq!((frame.image.color(), frame.image.bits()), (color, bits), "{what}");
        let inside = pixel(&frame.image, 8 * n + 8, 14);
        assert_near(&inside, &SQUARE[..inside.len()], scale, &what);
        let outside = pixel(&frame.image, 44, 4);
        assert_near(&outside, &BACKGROUND[..outside.len()], scale, &what);
    }
}

#[test]
fn hevc_pictures_of_a_sequence_match_their_hashes() {
    assert_square_moves("intra.heics", ColorType::Rgb, 8);
    assert_square_moves("intra10.heics", ColorType::Rgb, 16);
}

/// `first` is the number of the first frame of the file in the drawn sequence.
fn assert_predicted_square_moves(name: &str, first: usize, count: usize, bits: u8) {
    let scale = if bits == 8 { 1 } else { 257 };
    for (n, frame) in (first..).zip(checked_frames(name, count)) {
        let what = format!("{name} frame {n}");
        assert_eq!(
            (frame.image.color(), frame.image.bits()),
            (ColorType::Rgb, bits),
            "{what}"
        );
        for (x, y) in [(6 * n + 4, 24), (6 * n + 15, 35)] {
            assert_near(&pixel(&frame.image, x, y), &SQUARE[..3], scale, &what);
        }
        for x in [(6 * n).checked_sub(3), Some(6 * n + 23)].into_iter().flatten() {
            assert!(pixel(&frame.image, x, 30)[0] < 150 * scale, "{what} next to the square");
        }
    }
}

#[test]
fn predicted_hevc_pictures_match_their_hashes_in_the_order_of_presentation() {
    assert_predicted_square_moves("inter.heics", 0, INTER_FRAMES, 8);
    assert_predicted_square_moves("inter10.heics", 0, INTER_FRAMES, 16);
}

#[test]
fn leading_pictures_without_their_references_are_left_out() {
    // Decoded as CRA(4) RASL(2 1 3) CRA(8) RASL(6 5 7): the second random access point does not start the sequence.
    assert_predicted_square_moves("inter-leading.heics", 4, 5, 8);
}

#[test]
fn a_missing_reference_picture_is_an_error() {
    const RASL: [u8; 2] = [8, 9];
    let mut bytes = file("inter-leading.heics");
    let mdat = bytes.windows(4).position(|w| w == b"mdat").unwrap();
    let end = mdat - 4 + u32::from_be_bytes(bytes[mdat - 4..mdat].try_into().unwrap()) as usize;
    let mut at = mdat + 4;
    let mut changed = 0;
    while at < end {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let unit_type = bytes[at + 4] >> 1;
        if RASL.contains(&unit_type) {
            // RASL_N and RASL_R become TRAIL_N and TRAIL_R.
            bytes[at + 4] = (unit_type - RASL[0]) << 1;
            changed += 1;
        }
        at += 4 + length;
    }
    assert_eq!(changed, 6);
    let error = Decode::new(&bytes).frames().unwrap_err().to_string();
    assert!(error.contains("missing reference picture"), "{error}");
}

#[test]
fn an_auxiliary_hevc_track_is_the_alpha_channel() {
    assert_square_moves("alpha.heics", ColorType::Rgba, 8);
}

#[test]
fn strict_refuses_a_later_picture_that_differs_from_its_hash() {
    // Suffix SEI unit with a decoded picture hash message: 49 bytes, method 0 (MD5) and 16 bytes per plane.
    const MD5_MESSAGE: [u8; 5] = [40 << 1, 1, 132, 49, 0];
    let mut bytes = file("intra.heics");
    let hashes: Vec<usize> = (0..bytes.len() - MD5_MESSAGE.len())
        .filter(|&at| bytes[at..].starts_with(&MD5_MESSAGE))
        .collect();
    assert_eq!(hashes.len(), FRAMES);
    bytes[hashes[1] + 8] ^= 1;
    assert_eq!(Decode::new(&bytes).frames().unwrap().len(), FRAMES);
    Decode::new(&bytes).strict(true).frames().unwrap_err();
    let one_by_one = Decode::new(&bytes).strict(true).frame_iter().unwrap();
    assert_eq!(one_by_one.map(|f| f.is_ok()).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn avif_sequences_match_libavif() {
    let libavif_rounding = 65535 / 1023;
    for (name, color, bits, tolerance) in [
        ("deep", ColorType::Rgb, 16, libavif_rounding),
        ("gray", ColorType::Gray, 8, 1),
        ("premultiplied", ColorType::Rgba, 8, 2),
    ] {
        for (n, frame) in checked_frames(&format!("{name}.avif"), FRAMES).iter().enumerate() {
            let reference = imagia::decode(&file(&format!("ref-{name}-{n}.png"))).unwrap();
            assert_eq!((frame.image.color(), frame.image.bits()), (color, bits), "{name}");
            let reference = reference.to_color(color);
            assert_eq!(reference.bits(), bits, "{name}");
            let (got, expected) = (frame.image.samples_u16(), reference.samples_u16());
            let worst = got.iter().zip(&expected).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= tolerance, "{name} frame {n}: differs by {worst}");
        }
    }
}

#[test]
fn a_sequence_without_a_still_gives_its_first_picture() {
    for name in ["intra.heics", "intra10.heics", "gray.heics", "alpha.heics", "deep.avif"] {
        let bytes = file(name);
        let first = checked_frames(name, FRAMES).swap_remove(0).image;
        let info = imagia::info(&bytes).unwrap();
        assert_eq!((info.width, info.height, info.bits), (48, 32, first.bits()), "{name}");
        assert_eq!(info.channels, first.color().channels(), "{name}");
        assert_eq!(imagia::decode(&bytes).unwrap(), first, "{name}");
    }
}

#[test]
fn the_edit_list_tells_how_often_a_sequence_plays() {
    for (name, plays) in [
        ("deep.avif", 3),
        ("gray.avif", 0),
        ("premultiplied.avif", 1),
        ("intra.heics", 1),
    ] {
        assert_eq!(imagia::animation_loops(&file(name)), Some(plays), "{name}");
    }
}

/// `inter.heics` (96x64) whose track says 16x16.
fn sequence_larger_than_its_track() -> Vec<u8> {
    const SIZE_IN_ENTRY: usize = 4 + 6 + 2 + 16;
    let mut bytes = file("inter.heics");
    let at = SIZE_IN_ENTRY + bytes.windows(4).position(|w| w == b"hvc1").unwrap();
    let boxed = bytes[at..].windows(4).position(|w| w == [0, 96, 0, 64]);
    assert_eq!(boxed, Some(0));
    bytes[at..at + 4].copy_from_slice(&[0, 16, 0, 16]);
    bytes
}

#[test]
fn limits_hold_for_the_coded_size_of_hevc_pictures() {
    let bytes = sequence_larger_than_its_track();
    let with = |change: fn(&mut Limits)| {
        let mut limits = Limits::default();
        change(&mut limits);
        Decode::new(&bytes).limits(limits)
    };
    assert_eq!(with(|_| ()).frames().unwrap().len(), INTER_FRAMES);
    assert_eq!(with(|l| l.max_pixels = 96 * 64).frames().unwrap().len(), INTER_FRAMES);
    with(|l| l.max_pixels = 96 * 64 - 1).frames().unwrap_err();
    with(|l| l.max_pixels = 96 * 64 - 1).run().unwrap_err();
    let error = with(|l| l.max_bytes = 5 * 96 * 64 * 3).frames().unwrap_err();
    assert!(matches!(error, Error::LimitExceeded { .. }), "{error}");
}

#[test]
fn damaged_hevc_sequences_never_panic() {
    let bytes = file("alpha.heics");
    for len in (0..bytes.len()).step_by(5) {
        let _ = Decode::new(&bytes[..len]).frames();
    }
    for at in 0..bytes.len() {
        let mut damaged = bytes.clone();
        damaged[at] ^= 0x55;
        let _ = Decode::new(&damaged).partial(true).frames();
        let _ = imagia::animation_loops(&damaged);
    }
}

#[test]
fn damaged_predicted_pictures_never_panic() {
    for name in ["inter.heics", "inter10.heics", "inter-leading.heics"] {
        let bytes = file(name);
        for at in (0..bytes.len()).step_by(61) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 1 << (at % 8);
            let _ = Decode::new(&damaged).partial(true).frames();
        }
    }
}
