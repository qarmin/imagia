//! End-to-end tests with real AV1 data: small AVIF files encoded by libaom (see `scripts/make_test_avifs.py`) covering
//! chroma formats, bit depths, ranges, matrices, alpha and odd sizes, plus containers rebuilt around their payloads
//! (grid, rotation, mirror, clean aperture) and mangled inputs.

use common::{ItemSpec, build, bx, clap, grid_payload, ispe, nclx, single_item};
use imagia::codecs::avif::{Av1Backend, Decoder, Error, Limits, RgbaImage, avif_info, decode_avif};

use crate::avif_common as common;

macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!("../avif_fixtures/encoded/", $name, ".avif")) as &[u8]
    };
}

const GBR_8: &[u8] = fixture!("blocks_gbr_8bit");
const YUV420_FULL: &[u8] = fixture!("blocks_420_8bit_full");
const YUV420_LIMITED: &[u8] = fixture!("blocks_420_8bit_limited");
const YUV420_BT601: &[u8] = fixture!("blocks_420_8bit_bt601");
const YUV422: &[u8] = fixture!("blocks_422_8bit_full");
const YUV444: &[u8] = fixture!("blocks_444_8bit_full");
const YUV420_10: &[u8] = fixture!("blocks_420_10bit");
const YUV444_12: &[u8] = fixture!("blocks_444_12bit");
const MONO: &[u8] = fixture!("blocks_mono_8bit");
const ALPHA: &[u8] = fixture!("blocks_420_alpha");
const GRADIENT: &[u8] = fixture!("gradient_33x17");
const SINGLE_PIXEL: &[u8] = fixture!("single_pixel");
const TILES: [&[u8]; 4] = [
    fixture!("tile0"),
    fixture!("tile1"),
    fixture!("tile2"),
    fixture!("tile3"),
];

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const YELLOW: [u8; 3] = [200, 200, 50];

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
}

/// The four 16x16 colour blocks of a 32x32 picture, sampled in their middle: top-left, top-right, bottom-left, bottom-right.
fn blocks(img: &RgbaImage) -> [[u8; 4]; 4] {
    assert_eq!((img.width, img.height), (32, 32));
    [
        pixel(img, 8, 8),
        pixel(img, 24, 8),
        pixel(img, 8, 24),
        pixel(img, 24, 24),
    ]
}

fn assert_blocks(img: &RgbaImage, expected: [[u8; 3]; 4], tolerance: u8) {
    for (i, (actual, want)) in blocks(img).into_iter().zip(expected).enumerate() {
        assert_close(actual, want, tolerance, &format!("block {i}"));
    }
}

const ORIGINAL: [[u8; 3]; 4] = [RED, GREEN, BLUE, YELLOW];

#[test]
fn rgb_stored_as_gbr_identity_decodes_exactly() {
    let img = decode_avif(GBR_8).unwrap();
    assert_blocks(&img, ORIGINAL, 1);
    assert!(blocks(&img).iter().all(|p| p[3] == 255));
}

#[test]
fn chroma_formats_and_ranges_decode_to_the_source_colours() {
    // 4:2:0 full range, 4:2:0 limited range, 4:2:0 BT.601, 4:2:2, 4:4:4
    for (data, tolerance) in [
        (YUV420_FULL, 6),
        (YUV420_LIMITED, 8),
        (YUV420_BT601, 8),
        (YUV422, 6),
        (YUV444, 4),
    ] {
        assert_blocks(&decode_avif(data).unwrap(), ORIGINAL, tolerance);
    }
}

#[test]
fn high_bit_depth_is_reduced_to_eight_bits() {
    assert_blocks(&decode_avif(YUV420_10).unwrap(), ORIGINAL, 6);
    assert_blocks(&decode_avif(YUV444_12).unwrap(), ORIGINAL, 4);
}

#[test]
fn monochrome_is_gray_with_the_luma_of_the_source() {
    let img = decode_avif(MONO).unwrap();
    let [red, green, blue, yellow] = blocks(&img);
    for p in [red, green, blue, yellow] {
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
        assert_eq!(p[3], 255);
    }
    assert!((40..90).contains(&red[0]), "red luma {}", red[0]);
    assert!((130..200).contains(&green[0]), "green luma {}", green[0]);
    assert!((5..45).contains(&blue[0]), "blue luma {}", blue[0]);
    assert!((150..200).contains(&yellow[0]), "yellow luma {}", yellow[0]);
}

#[test]
fn alpha_plane_becomes_the_alpha_channel() {
    let img = decode_avif(ALPHA).unwrap();
    let alphas = blocks(&img).map(|p| p[3]);
    for (got, want) in alphas.into_iter().zip([255u8, 192, 128, 64]) {
        assert!(got.abs_diff(want) <= 3, "alpha {got} instead of {want}");
    }
    assert_blocks(&img, ORIGINAL, 6);
}

#[test]
fn odd_sizes_and_a_single_pixel() {
    let img = decode_avif(GRADIENT).unwrap();
    assert_eq!((img.width, img.height), (33, 17));
    let (left, right) = (pixel(&img, 0, 8), pixel(&img, 32, 8));
    let (top, bottom) = (pixel(&img, 16, 0), pixel(&img, 16, 16));
    assert!(
        left[0] < 20 && right[0] > 235,
        "red ramps left to right: {left:?} {right:?}"
    );
    assert!(
        top[1] < 20 && bottom[1] > 235,
        "green ramps top to bottom: {top:?} {bottom:?}"
    );
    let one = decode_avif(SINGLE_PIXEL).unwrap();
    assert_eq!((one.width, one.height, one.data.len()), (1, 1, 4));
}

#[test]
fn info_matches_the_decoded_picture_without_decoding() {
    for (data, w, h, alpha, depth) in [
        (YUV420_FULL, 32, 32, false, 8),
        (YUV420_10, 32, 32, false, 10),
        (YUV444_12, 32, 32, false, 12),
        (ALPHA, 32, 32, true, 8),
        (GRADIENT, 33, 17, false, 8),
        (SINGLE_PIXEL, 1, 1, false, 8),
    ] {
        let info = avif_info(data).unwrap();
        assert_eq!(
            (info.width, info.height, info.has_alpha, info.bit_depth),
            (w, h, alpha, Some(depth))
        );
        let img = decode_avif(data).unwrap();
        assert_eq!((img.width, img.height), (w, h));
    }
}

#[test]
fn depth_comes_from_the_codec_configuration_without_pixi() {
    for (data, bits) in [(YUV420_FULL, 8), (YUV420_10, 16), (YUV444_12, 16)] {
        let mut bare = data.to_vec();
        let at = bare.windows(4).position(|w| w == b"pixi").unwrap();
        bare[at..at + 4].copy_from_slice(b"skip");
        let image = imagia::decode(&bare).unwrap();
        assert_eq!(image.bits(), bits);
        assert_eq!(image, imagia::decode(data).unwrap());
        assert_eq!(imagia::info(&bare).unwrap().bits, bits);
    }
}

#[test]
fn decoding_is_deterministic_and_independent_of_the_thread_count() {
    for data in [YUV420_FULL, ALPHA, YUV444_12] {
        let reference = decode_avif(data).unwrap();
        assert_eq!(decode_avif(data).unwrap().data, reference.data);
        for threads in [1, 2, 4] {
            let backend = Av1Backend {
                threads,
                ..Av1Backend::default()
            };
            let limits = Limits {
                max_threads: threads as usize,
                ..Limits::default()
            };
            let img = Decoder::new(data, backend, limits).unwrap().decode_primary().unwrap();
            assert_eq!(img.data, reference.data, "{threads} threads");
        }
    }
}

#[test]
fn pixel_limits_are_enforced_before_decoding() {
    let limits = Limits {
        max_pixels: 100,
        ..Limits::default()
    };
    let backend = Av1Backend {
        max_pixels: 100,
        ..Av1Backend::default()
    };
    let err = Decoder::new(YUV420_FULL, backend, limits)
        .unwrap()
        .decode_primary()
        .unwrap_err();
    assert!(matches!(err, Error::LimitExceeded(_)), "{err:?}");
}

/// Items of an AVIF built from the four 16x16 tile fixtures: ids 2..=5, properties 1..=4 are their `av1C`, 5 is `ispe`.
fn grid_file(canvas: (u16, u16), tile_count: usize, ispe_size: (u32, u32)) -> Vec<u8> {
    let tiles: Vec<_> = TILES.iter().map(|t| single_item(t)).collect();
    let mut props: Vec<Vec<u8>> = tiles.iter().map(|t| bx(*b"av1C", &t.config)).collect();
    props.push(ispe(16, 16));
    props.push(ispe(ispe_size.0, ispe_size.1));
    let mut items = vec![ItemSpec {
        id: 1,
        kind: b"grid",
        payload: grid_payload(2, 2, canvas.0, canvas.1),
        props: vec![6],
    }];
    for (i, tile) in tiles.iter().enumerate().take(tile_count) {
        items.push(ItemSpec {
            id: i as u16 + 2,
            kind: b"av01",
            payload: tile.payload.clone(),
            props: vec![i as u8 + 1, 5],
        });
    }
    let targets: Vec<u16> = (2..2 + tile_count as u16).collect();
    build(&items, &props, &[(b"dimg", 1, targets)], 1)
}

#[test]
fn grid_of_real_tiles_is_assembled_in_raster_order() {
    let img = decode_avif(&grid_file((32, 32), 4, (32, 32))).unwrap();
    assert_blocks(&img, ORIGINAL, 4);
}

#[test]
fn grid_canvas_smaller_than_the_tiles_is_cropped() {
    let img = decode_avif(&grid_file((30, 28), 4, (30, 28))).unwrap();
    assert_eq!((img.width, img.height), (30, 28));
    assert_close(pixel(&img, 8, 8), RED, 4, "top-left");
    assert_close(pixel(&img, 29, 27), YELLOW, 4, "bottom-right");
}

#[test]
fn grid_with_missing_tiles_is_an_error() {
    decode_avif(&grid_file((32, 32), 3, (32, 32))).expect_err("three tiles for a 2x2 grid");
}

/// The 4:4:4 fixture rebuilt with extra transformative properties; `extra` come after `av1C` and `ispe`.
fn transformed(extra: Vec<Vec<u8>>) -> Vec<u8> {
    let item = single_item(YUV444);
    let mut props = vec![bx(*b"av1C", &item.config), ispe(32, 32)];
    props.extend(extra);
    let assoc: Vec<u8> = (1..=props.len() as u8).collect();
    build(
        &[ItemSpec {
            id: 1,
            kind: b"av01",
            payload: item.payload,
            props: assoc,
        }],
        &props,
        &[],
        1,
    )
}

#[test]
fn rotations_move_the_blocks_counter_clockwise() {
    // original: red green / blue yellow
    assert_blocks(
        &decode_avif(&transformed(vec![])).unwrap(),
        [RED, GREEN, BLUE, YELLOW],
        4,
    );
    assert_blocks(
        &decode_avif(&transformed(vec![bx(*b"irot", &[1])])).unwrap(),
        [GREEN, YELLOW, RED, BLUE],
        4,
    );
    assert_blocks(
        &decode_avif(&transformed(vec![bx(*b"irot", &[2])])).unwrap(),
        [YELLOW, BLUE, GREEN, RED],
        4,
    );
    assert_blocks(
        &decode_avif(&transformed(vec![bx(*b"irot", &[3])])).unwrap(),
        [BLUE, RED, YELLOW, GREEN],
        4,
    );
}

#[test]
fn mirrors_flip_about_the_named_axis() {
    // axis 0: top and bottom swap, axis 1: left and right swap
    assert_blocks(
        &decode_avif(&transformed(vec![bx(*b"imir", &[0])])).unwrap(),
        [BLUE, YELLOW, RED, GREEN],
        4,
    );
    assert_blocks(
        &decode_avif(&transformed(vec![bx(*b"imir", &[1])])).unwrap(),
        [GREEN, RED, YELLOW, BLUE],
        4,
    );
}

#[test]
fn clean_aperture_selects_a_block_and_rotation_follows_the_property_order() {
    // 16x16 aperture centred on the bottom-right block
    let img = decode_avif(&transformed(vec![clap(16, 16, 8, 8)])).unwrap();
    assert_eq!((img.width, img.height), (16, 16));
    assert_close(pixel(&img, 8, 8), YELLOW, 4, "cropped block");
    assert_close(pixel(&img, 1, 1), YELLOW, 4, "cropped corner");
    let tall = decode_avif(&transformed(vec![clap(16, 32, 8, 0), bx(*b"irot", &[1])])).unwrap();
    assert_eq!((tall.width, tall.height), (32, 16), "crop first, then rotate");
}

#[test]
fn color_information_of_the_container_wins_over_the_bitstream() {
    let item = single_item(YUV420_BT601);
    let build_with = |colr: Vec<u8>| {
        let props = vec![bx(*b"av1C", &item.config), ispe(32, 32), colr];
        build(
            &[ItemSpec {
                id: 1,
                kind: b"av01",
                payload: item.payload.clone(),
                props: vec![1, 2, 3],
            }],
            &props,
            &[],
            1,
        )
    };
    let correct = decode_avif(&build_with(nclx(1, 13, 6, true))).unwrap();
    assert_blocks(&correct, ORIGINAL, 8);
    let wrong = decode_avif(&build_with(nclx(1, 13, 1, true))).unwrap();
    let [red, ..] = blocks(&wrong);
    assert!(
        red[0].abs_diff(255) > 8 || red[1] > 20 || red[2] > 20,
        "a different matrix must change the picture: {red:?}"
    );
}

/// xorshift64, so the "random" corruption is the same on every run.
fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn truncated_files_never_panic() {
    for data in [YUV420_FULL, ALPHA, GBR_8] {
        for cut in (0..data.len()).step_by(5) {
            let _ = decode_avif(&data[..cut]);
        }
    }
}

#[test]
fn flipped_bits_never_panic_or_hang() {
    let started = std::time::Instant::now();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for data in [YUV420_FULL, ALPHA, YUV444_12, MONO] {
        for _ in 0..150 {
            let mut copy = data.to_vec();
            for _ in 0..=xorshift(&mut state) % 3 {
                let at = (xorshift(&mut state) % copy.len() as u64) as usize;
                copy[at] ^= 1 << (xorshift(&mut state) % 8);
            }
            let _ = decode_avif(&copy);
        }
    }
    assert!(
        started.elapsed() < std::time::Duration::from_secs(120),
        "corrupt inputs took {:?}",
        started.elapsed()
    );
}
