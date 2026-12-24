//! Image sequences of HEIF (HEVC) and AVIF files from `scripts/make_test_sequences.py`: a 16x12 square that moves by 8 pixels per frame. HEVC pictures are checked against the MD5 hash x265 stored of its own reconstruction, AVIF ones against what `avifdec` writes.
#![cfg(all(feature = "avif", feature = "heif", feature = "png"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{ColorType, Decode, Frame, Image};

const FRAMES: usize = 3;
const BACKGROUND: [u16; 4] = [40, 90, 160, 128];
const SQUARE: [u16; 4] = [220, 60, 40, 255];
/// Room for the loss of the encoder and the chroma of neighbouring pixels.
const LOSS: u16 = 6;

fn file(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sequence_fixtures");
    std::fs::read(dir.join(name)).unwrap()
}

fn checked_frames(name: &str) -> Vec<Frame> {
    let frames = Decode::new(&file(name)).strict(true).frames().unwrap();
    assert_eq!(frames.len(), FRAMES, "{name}");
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
    for (n, frame) in checked_frames(name).iter().enumerate() {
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
        for (n, frame) in checked_frames(&format!("{name}.avif")).iter().enumerate() {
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
        let first = checked_frames(name).swap_remove(0).image;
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
