//! End-to-end tests with real HEVC data: one-frame MP4s encoded by libx265 (see `scripts/make_test_hevc.py`), whose
//! `hvcC` and sample are wrapped in HEIC containers built here: plain items, alpha, grids, transforms, the `mini` box
//! and mangled inputs.

#![cfg(feature = "hevc")]

use common::{ItemSpec, MiniSpec, build, bx, clap, coded_item, grid_payload, ispe, nclx};
use imagia::codecs::heif::{Decoder, Error, Limits, RgbaImage, decode_heic, heic_info, hevc::HevcBackend};

use crate::heif_common as common;

macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!("../heif_fixtures/hevc/", $name, ".mp4")) as &[u8]
    };
}

const YUV420_8: &[u8] = fixture!("blocks_420_8bit");
const YUV420_10: &[u8] = fixture!("blocks_420_10bit");
const YUV420_LIMITED: &[u8] = fixture!("blocks_420_limited");
const YUV444: &[u8] = fixture!("blocks_444_8bit");
const YUV422: &[u8] = fixture!("blocks_422_8bit");
const MONO: &[u8] = fixture!("blocks_mono_8bit");
const ALPHA_GRAY: &[u8] = fixture!("alpha_gray");
const SIZE_40X24: &[u8] = fixture!("blocks_40x24");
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
const ORIGINAL: [[u8; 3]; 4] = [RED, GREEN, BLUE, YELLOW];

/// One `hvc1` item (id 1) with `av1C`-like config (`hvcC`), `ispe` and the extra properties.
fn heic(mp4: &[u8], size: (u32, u32), extra: Vec<Vec<u8>>) -> Vec<u8> {
    let item = coded_item(mp4, *b"hvcC");
    let mut props = vec![bx(*b"hvcC", &item.config), ispe(size.0, size.1)];
    props.extend(extra);
    let assoc: Vec<u8> = (1..=props.len() as u8).collect();
    build(
        &[ItemSpec {
            id: 1,
            kind: b"hvc1",
            payload: item.payload,
            props: assoc,
        }],
        &props,
        &[],
        1,
    )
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
}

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

#[test]
fn chroma_formats_and_bit_depths_decode_to_the_source_colours() {
    // 4:2:0 8 bit, 4:2:0 10 bit, 4:4:4, 4:2:2: the container carries no colour information, the VUI of the stream does
    for (data, tolerance) in [(YUV420_8, 6), (YUV420_10, 6), (YUV444, 4), (YUV422, 6)] {
        let img = decode_heic(&heic(data, (32, 32), vec![])).unwrap();
        assert_blocks(&img, ORIGINAL, tolerance);
        assert!(blocks(&img).iter().all(|p| p[3] == 255));
    }
}

#[test]
fn limited_range_is_expanded_using_the_container_or_the_stream() {
    let from_stream = decode_heic(&heic(YUV420_LIMITED, (32, 32), vec![])).unwrap();
    assert_blocks(&from_stream, ORIGINAL, 8);
    let from_container = decode_heic(&heic(YUV420_LIMITED, (32, 32), vec![nclx(1, 13, 1, false)])).unwrap();
    assert_blocks(&from_container, ORIGINAL, 8);
    let wrong_range = decode_heic(&heic(YUV420_LIMITED, (32, 32), vec![nclx(1, 13, 1, true)])).unwrap();
    let [red, ..] = blocks(&wrong_range);
    assert!(
        red[0] < 250 || red[1] > 5,
        "declaring full range for limited data must dull the picture: {red:?}"
    );
}

#[test]
fn monochrome_is_gray() {
    let img = decode_heic(&heic(MONO, (32, 32), vec![])).unwrap();
    let [red, green, blue, yellow] = blocks(&img);
    for p in [red, green, blue, yellow] {
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
    }
    assert!((40..90).contains(&red[0]) && (130..200).contains(&green[0]));
    assert!((5..45).contains(&blue[0]) && (150..200).contains(&yellow[0]));
}

#[test]
fn picture_size_that_is_not_a_multiple_of_the_coding_block() {
    let img = decode_heic(&heic(SIZE_40X24, (40, 24), vec![])).unwrap();
    assert_eq!((img.width, img.height), (40, 24));
    assert_close(pixel(&img, 4, 4), RED, 8, "top-left");
    assert_close(pixel(&img, 36, 20), YELLOW, 8, "bottom-right");
}

#[test]
fn info_reports_size_depth_and_alpha_without_decoding() {
    let info = heic_info(&heic(YUV420_10, (32, 32), vec![])).unwrap();
    assert_eq!((info.width, info.height, info.has_alpha), (32, 32, false));
}

#[test]
fn separate_alpha_item_becomes_the_alpha_channel() {
    let (color, alpha) = (coded_item(YUV444, *b"hvcC"), coded_item(ALPHA_GRAY, *b"hvcC"));
    let auxc = common::full(*b"auxC", 0, b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0");
    let props = vec![
        bx(*b"hvcC", &color.config),
        bx(*b"hvcC", &alpha.config),
        ispe(32, 32),
        auxc,
    ];
    let items = [
        ItemSpec {
            id: 1,
            kind: b"hvc1",
            payload: color.payload,
            props: vec![1, 3],
        },
        ItemSpec {
            id: 2,
            kind: b"hvc1",
            payload: alpha.payload,
            props: vec![2, 3, 4],
        },
    ];
    let img = decode_heic(&build(&items, &props, &[(b"auxl", 2, vec![1])], 1)).unwrap();
    assert_blocks(&img, ORIGINAL, 4);
    for (p, want) in blocks(&img).into_iter().zip([255u8, 192, 128, 64]) {
        assert!(p[3].abs_diff(want) <= 3, "alpha {} instead of {want}", p[3]);
    }
}

fn grid_file(canvas: (u16, u16), tile_count: usize) -> Vec<u8> {
    let tiles: Vec<_> = TILES.iter().map(|t| coded_item(t, *b"hvcC")).collect();
    let mut props: Vec<Vec<u8>> = tiles.iter().map(|t| bx(*b"hvcC", &t.config)).collect();
    props.push(ispe(32, 32));
    props.push(ispe(u32::from(canvas.0), u32::from(canvas.1)));
    let mut items = vec![ItemSpec {
        id: 1,
        kind: b"grid",
        payload: grid_payload(2, 2, canvas.0, canvas.1),
        props: vec![6],
    }];
    for (i, tile) in tiles.iter().enumerate().take(tile_count) {
        items.push(ItemSpec {
            id: i as u16 + 2,
            kind: b"hvc1",
            payload: tile.payload.clone(),
            props: vec![i as u8 + 1, 5],
        });
    }
    let targets: Vec<u16> = (2..2 + tile_count as u16).collect();
    build(&items, &props, &[(b"dimg", 1, targets)], 1)
}

#[test]
fn grid_of_four_tiles_and_its_cropped_canvas() {
    let img = decode_heic(&grid_file((64, 64), 4)).unwrap();
    assert_eq!((img.width, img.height), (64, 64));
    for (i, want) in ORIGINAL.into_iter().enumerate() {
        let (x, y) = ((i as u32 % 2) * 32 + 16, (i as u32 / 2) * 32 + 16);
        assert_close(pixel(&img, x, y), want, 4, &format!("tile {i}"));
    }
    let cropped = decode_heic(&grid_file((60, 50), 4)).unwrap();
    assert_eq!((cropped.width, cropped.height), (60, 50));
    assert_close(pixel(&cropped, 59, 49), YELLOW, 4, "bottom-right of the cropped canvas");
    decode_heic(&grid_file((64, 64), 3)).expect_err("three tiles for a 2x2 grid");
}

#[test]
fn rotation_mirror_and_clean_aperture_on_real_data() {
    let with = |extra| decode_heic(&heic(YUV444, (32, 32), extra)).unwrap();
    assert_blocks(&with(vec![bx(*b"irot", &[1])]), [GREEN, YELLOW, RED, BLUE], 4);
    assert_blocks(&with(vec![bx(*b"irot", &[2])]), [YELLOW, BLUE, GREEN, RED], 4);
    assert_blocks(&with(vec![bx(*b"imir", &[0])]), [BLUE, YELLOW, RED, GREEN], 4);
    assert_blocks(&with(vec![bx(*b"imir", &[1])]), [GREEN, RED, YELLOW, BLUE], 4);
    let cropped = with(vec![clap(16, 16, 8, 8)]);
    assert_eq!((cropped.width, cropped.height), (16, 16));
    assert_close(pixel(&cropped, 8, 8), YELLOW, 4, "cropped block");
}

#[test]
fn mini_box_around_real_hevc_data_matches_the_regular_container() {
    let item = coded_item(YUV444, *b"hvcC");
    let mini = MiniSpec {
        minor_brand: *b"heic",
        width: 32,
        height: 32,
        explicit_cicp: Some((1, 13, 1)),
        large_config: true,
        main_config: item.config,
        main_data: item.payload,
        ..MiniSpec::default()
    };
    let from_mini = decode_heic(&mini.file()).unwrap();
    assert_blocks(&from_mini, ORIGINAL, 4);
    let regular = decode_heic(&heic(YUV444, (32, 32), vec![nclx(1, 13, 1, true)])).unwrap();
    assert_eq!(
        from_mini.data, regular.data,
        "same bitstream, same colour description, same pixels"
    );
}

#[test]
fn mini_box_with_alpha_and_rotation() {
    let (color, alpha) = (coded_item(YUV444, *b"hvcC"), coded_item(ALPHA_GRAY, *b"hvcC"));
    let mini = MiniSpec {
        minor_brand: *b"heic",
        width: 32,
        height: 32,
        orientation: 6,
        explicit_cicp: Some((1, 13, 1)),
        large_config: true,
        main_config: color.config,
        main_data: color.payload,
        alpha: Some((alpha.payload, alpha.config)),
        ..MiniSpec::default()
    };
    let img = decode_heic(&mini.file()).unwrap();
    // orientation 6 is a 90 degree clockwise rotation: red green / blue yellow becomes blue red / yellow green
    assert_blocks(&img, [BLUE, RED, YELLOW, GREEN], 4);
    let alphas = blocks(&img).map(|p| p[3]);
    for (got, want) in alphas.into_iter().zip([128u8, 255, 64, 192]) {
        assert!(got.abs_diff(want) <= 3, "alpha {got} instead of {want}");
    }
}

#[test]
fn threads_do_not_change_the_result() {
    let file = grid_file((64, 64), 4);
    let reference = decode_heic(&file).unwrap();
    for max_threads in [1, 2, 8] {
        let limits = Limits {
            max_threads,
            ..Limits::default()
        };
        let img = Decoder::new(&file, HevcBackend::default(), limits)
            .unwrap()
            .decode_primary()
            .unwrap();
        assert_eq!(img.data, reference.data, "{max_threads} threads");
    }
}

#[test]
fn pixel_limit_is_enforced() {
    let limits = Limits {
        max_pixels: 100,
        ..Limits::default()
    };
    let err = Decoder::new(&heic(YUV444, (32, 32), vec![]), HevcBackend::default(), limits)
        .unwrap()
        .decode_primary()
        .unwrap_err();
    assert!(matches!(err, Error::LimitExceeded(_)), "{err:?}");
}

fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn truncated_and_corrupted_streams_never_panic() {
    let file = heic(YUV420_8, (32, 32), vec![]);
    for cut in (0..file.len()).step_by(7) {
        let _ = decode_heic(&file[..cut]);
    }
    let mut state = 0xD1B5_4A32_D192_ED03u64;
    let started = std::time::Instant::now();
    for _ in 0..400 {
        let mut copy = file.clone();
        for _ in 0..=xorshift(&mut state) % 3 {
            let at = (xorshift(&mut state) % copy.len() as u64) as usize;
            copy[at] ^= 1 << (xorshift(&mut state) % 8);
        }
        let _ = decode_heic(&copy);
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(120));
}

fn partial_grid(bytes: &[u8]) -> Result<RgbaImage, Error> {
    let limits = Limits {
        partial: true,
        ..Limits::default()
    };
    Decoder::new(bytes, HevcBackend::default(), limits)?.decode_primary()
}

#[test]
fn partial_grid_leaves_a_damaged_or_missing_tile_gray() {
    let file = grid_file((64, 64), 4);
    assert_eq!(partial_grid(&file).unwrap(), decode_heic(&file).unwrap());

    let cut = &file[..file.len() - TILES[3].len() / 2];
    decode_heic(cut).expect_err("strict decode of a cut file");
    let img = partial_grid(cut).unwrap();
    assert_close(pixel(&img, 16, 16), RED, 4, "tile 0 kept");
    assert_close(pixel(&img, 48, 16), GREEN, 4, "tile 1 kept");
    let gray = pixel(&img, 48, 48);
    assert_close(gray, [128; 3], 4, "missing tile");

    let mut damaged = file.clone();
    let at = damaged.len() - TILES[3].len() - TILES[2].len() / 2;
    damaged[at..at + 16].fill(0xFF);
    let img = partial_grid(&damaged).unwrap();
    assert_close(pixel(&img, 16, 16), RED, 4, "tile 0 kept");
}

#[test]
fn partial_grid_of_the_public_api() {
    let file = grid_file((64, 64), 4);
    let cut = &file[..file.len() - TILES[3].len() / 2];
    let img = imagia::Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((img.width(), img.height()), (64, 64));
}

/// The bytes of the slice data in the length-prefixed NAL units of an item, without the slice headers.
fn slice_data(payload: &[u8]) -> Vec<usize> {
    const SLICE_TYPES: core::ops::Range<u8> = 0..32;
    const HEADER: usize = 12;
    let mut at = 0;
    let mut positions = Vec::new();
    while let Some(length) = payload.get(at..at + 4) {
        let length = u32::from_be_bytes(length.try_into().unwrap()) as usize;
        let unit = at + 4..at + 4 + length;
        if SLICE_TYPES.contains(&(payload[unit.start] >> 1 & 0x3F)) {
            positions.extend(unit.clone().skip(HEADER));
        }
        at = unit.end;
    }
    positions
}

/// x265 computed the hashes, of 8 and 10-bit pictures and of planes of different sizes.
#[test]
fn strict_compares_pictures_with_the_hash_in_the_stream() {
    for (name, mp4, chroma_counts) in [
        ("MD5", fixture!("hash_md5"), true),
        ("CRC", fixture!("hash_crc"), false),
        ("checksum", fixture!("hash_checksum"), true),
    ] {
        let file = heic(mp4, (64, 48), Vec::new());
        let decode = |file: &[u8], strict: bool| imagia::Decode::new(file).threads(1).strict(strict).run();
        let original = decode(&file, true).unwrap();
        assert_eq!(decode(&file, false).unwrap(), original, "{name}");

        let payload = coded_item(mp4, *b"hvcC").payload;
        let start = file.len() - payload.len();
        let mut noticed = 0;
        for position in slice_data(&payload) {
            let mut damaged = file.clone();
            damaged[start + position] ^= 0x10;
            let Ok(picture) = decode(&damaged, false) else {
                continue;
            };
            if picture == original {
                continue;
            }
            match decode(&damaged, true) {
                Ok(_) => assert!(!chroma_counts, "{name}: byte {position} changed the picture unnoticed"),
                Err(error) => {
                    assert!(error.to_string().contains("hash"), "{name}: {error}");
                    noticed += 1;
                }
            }
        }
        // most damage ends in a decoding error, with or without strict
        assert!(noticed > 5, "{name}: {noticed}");
    }
}

/// An `iden` item (id 2) with the properties `own` over a coded item with the properties `source`.
fn identity_derivation(source: &[Vec<u8>], own: &[Vec<u8>]) -> Vec<u8> {
    let item = coded_item(SIZE_40X24, *b"hvcC");
    let mut props = vec![bx(*b"hvcC", &item.config)];
    props.extend_from_slice(source);
    props.extend_from_slice(own);
    let own_start = 2 + source.len() as u8;
    let items = [
        ItemSpec {
            id: 1,
            kind: b"hvc1",
            payload: item.payload,
            props: (1..own_start).collect(),
        },
        ItemSpec {
            id: 2,
            kind: b"iden",
            payload: Vec::new(),
            props: (own_start..own_start + own.len() as u8).collect(),
        },
    ];
    build(&items, &props, &[(b"dimg", 2, vec![1])], 2)
}

/// The picture an `iden` item starts from is the turned and cropped one, as libheif reads it.
#[test]
fn identity_derivation_keeps_the_transforms_of_its_source() {
    let turned = bx(*b"irot", &[1]);
    let mirrored = bx(*b"imir", &[1]);
    let cropped = clap(20, 24, 0, 0);
    for (source, own, size) in [
        (vec![], vec![turned.clone()], (24, 40)),
        (vec![turned.clone()], vec![], (24, 40)),
        (vec![turned.clone()], vec![mirrored.clone()], (24, 40)),
        (vec![cropped, turned], vec![mirrored], (24, 20)),
    ] {
        let direct = heic(SIZE_40X24, (40, 24), [source.clone(), own.clone()].concat());
        let expected = decode_heic(&direct).unwrap();
        assert_eq!((expected.width, expected.height), size);
        let derived = identity_derivation(&source, &own);
        assert_eq!(decode_heic(&derived).unwrap().data, expected.data, "{size:?}");
        let wide = |file: &[u8]| {
            let decoder = Decoder::new(file, HevcBackend::default(), Limits::default()).unwrap();
            decoder.decode_primary_16().unwrap().data
        };
        assert_eq!(wide(&derived), wide(&direct), "{size:?}");
    }
}
