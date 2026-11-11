//! `jpeg` items inside HEIF: colour, subsampling, grayscale, colour metadata of the container, limits and broken data.
//! The fixtures are synthetic images made by `scripts/make_test_jpegs.py`.

#![cfg(feature = "jpeg")]
#![expect(clippy::indexing_slicing, reason = "test helpers on known-size buffers")]

mod common;

use common::{ItemSpec, build, bx, full};
use imgalifier_heif::{CodecBackend, Decoder, Error, FourCc, Limits, Result, RgbaImage, YuvImage};

struct NoCodec;

impl CodecBackend for NoCodec {
    fn handles(&self, _item_type: FourCc) -> bool {
        false
    }

    fn decode(&self, _config: &[u8], _payload: &[u8]) -> Result<YuvImage> {
        Err(Error::Unsupported("no codec"))
    }
}

const BLOCKS_444: &[u8] = include_bytes!("fixtures/blocks_444.jpg");
const BLOCKS_420: &[u8] = include_bytes!("fixtures/blocks_420.jpg");
const GRADIENT_GRAY: &[u8] = include_bytes!("fixtures/gradient_gray.jpg");
const CMYK: &[u8] = include_bytes!("fixtures/cmyk.jpg");

fn ispe(w: u32, h: u32) -> Vec<u8> {
    let mut body = w.to_be_bytes().to_vec();
    body.extend_from_slice(&h.to_be_bytes());
    full(*b"ispe", 0, &body)
}

fn nclx(matrix: u16, full_range: bool) -> Vec<u8> {
    let mut body = b"nclx".to_vec();
    body.extend_from_slice(&1u16.to_be_bytes());
    body.extend_from_slice(&13u16.to_be_bytes());
    body.extend_from_slice(&matrix.to_be_bytes());
    body.push(if full_range { 0x80 } else { 0 });
    bx(*b"colr", &body)
}

fn file(jpeg: &[u8], width: u32, height: u32, extra: Vec<Vec<u8>>) -> Vec<u8> {
    let mut props = vec![ispe(width, height)];
    let mut assoc = vec![1u8];
    for (i, p) in extra.into_iter().enumerate() {
        props.push(p);
        assoc.push(i as u8 + 2);
    }
    let items = [ItemSpec {
        id: 1,
        kind: b"jpeg",
        payload: jpeg.to_vec(),
        props: assoc,
    }];
    build(&items, &props, &[], 1)
}

fn decode_with(data: &[u8], limits: Limits) -> Result<RgbaImage> {
    Decoder::new(data, NoCodec, limits)?.decode_primary()
}

fn decode(data: &[u8]) -> Result<RgbaImage> {
    decode_with(data, Limits::default())
}

fn pixel(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.data[i], img.data[i + 1], img.data[i + 2], img.data[i + 3]]
}

fn assert_close(actual: [u8; 4], expected: [u8; 3], tolerance: u8, what: &str) {
    for c in 0..3 {
        assert!(
            actual[c].abs_diff(expected[c]) <= tolerance,
            "{what}: {actual:?} is not within {tolerance} of {expected:?}"
        );
    }
    assert_eq!(actual[3], 255, "{what}: JPEG items are opaque");
}

const BLOCK_COLOURS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [200, 200, 50]];

fn check_blocks(img: &RgbaImage, size: u32, tolerance: u8) {
    assert_eq!((img.width, img.height), (size * 2, size * 2));
    for (i, colour) in BLOCK_COLOURS.iter().enumerate() {
        let (bx, by) = ((i as u32 % 2) * size, (i as u32 / 2) * size);
        // sample the middle of the block, away from the colour edges where chroma subsampling bleeds
        assert_close(
            pixel(img, bx + size / 2, by + size / 2),
            *colour,
            tolerance,
            &format!("block {i}"),
        );
    }
}

#[test]
fn colour_jpeg_444_decodes_to_the_block_colours() {
    check_blocks(&decode(&file(BLOCKS_444, 16, 16, vec![])).unwrap(), 8, 6);
}

#[test]
fn colour_jpeg_420_decodes_to_the_block_colours() {
    check_blocks(&decode(&file(BLOCKS_420, 32, 32, vec![])).unwrap(), 16, 8);
}

#[test]
fn grayscale_jpeg_stays_gray_and_keeps_its_gradient() {
    let img = decode(&file(GRADIENT_GRAY, 16, 8, vec![])).unwrap();
    assert_eq!((img.width, img.height), (16, 8));
    for x in 0..16 {
        let p = pixel(&img, x, 4);
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
        assert!(p[0].abs_diff((x * 16) as u8) <= 3, "column {x}: {p:?}");
    }
}

#[test]
fn nclx_of_the_container_does_not_recolour_a_jpeg() {
    let plain = decode(&file(BLOCKS_444, 16, 16, vec![])).unwrap();
    for (matrix, full_range) in [(1, false), (9, false), (0, true), (6, false)] {
        let tagged = decode(&file(BLOCKS_444, 16, 16, vec![nclx(matrix, full_range)])).unwrap();
        assert_eq!(tagged.data, plain.data, "matrix {matrix}, full range {full_range}");
    }
}

#[test]
fn rotation_applies_to_jpeg_items() {
    let rotated = decode(&file(BLOCKS_444, 16, 16, vec![bx(*b"irot", &[1])])).unwrap();
    // 90 degrees counter-clockwise: the top-right block (green) ends up top-left
    assert_close(pixel(&rotated, 4, 4), [0, 255, 0], 6, "rotated top-left block");
    assert_close(pixel(&rotated, 12, 4), [200, 200, 50], 6, "rotated top-right block");
    assert_close(pixel(&rotated, 4, 12), [255, 0, 0], 6, "rotated bottom-left block");
    assert_close(pixel(&rotated, 12, 12), [0, 0, 255], 6, "rotated bottom-right block");
}

#[test]
fn pixel_limit_is_checked_before_decoding() {
    let limits = Limits {
        max_pixels: 100,
        ..Limits::default()
    };
    let err = decode_with(&file(BLOCKS_444, 16, 16, vec![]), limits).unwrap_err();
    assert!(matches!(err, Error::LimitExceeded(_)), "{err:?}");
}

#[test]
fn cmyk_jpeg_is_reported_as_unsupported() {
    let err = decode(&file(CMYK, 8, 8, vec![])).unwrap_err();
    assert!(matches!(err, Error::Unsupported(_)), "{err:?}");
}

#[test]
fn damaged_jpeg_data_is_an_error_not_a_panic() {
    decode(&file(b"definitely not a jpeg", 16, 16, vec![])).expect_err("must fail");
    decode(&file(&[], 16, 16, vec![])).expect_err("must fail");
    for cut in [2, 20, 100, BLOCKS_444.len() / 2, BLOCKS_444.len() - 1] {
        // a cut stream may still decode (zune-jpeg is lenient); it must simply never panic
        let _ = decode(&file(&BLOCKS_444[..cut], 16, 16, vec![]));
    }
}

#[test]
fn info_uses_ispe_without_decoding_the_jpeg() {
    let data = file(b"not decoded", 640, 480, vec![]);
    let info = Decoder::new(&data, NoCodec, Limits::default()).unwrap().info().unwrap();
    assert_eq!((info.width, info.height, info.has_alpha), (640, 480, false));
}
