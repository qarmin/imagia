//! End-to-end tests of the container and the shared pipeline using a fake one-byte-per-sample codec.

use common::{ItemSpec, build, bx, full, pack_bits};
use imagia::codecs::heif::{ChromaFormat, CodecBackend, ColorInfo, Decoder, Error, FourCc, Limits, Result, YuvImage};

use crate::heif_common as common;

struct FakeCodec;

impl CodecBackend for FakeCodec {
    fn handles(&self, item_type: FourCc) -> bool {
        &item_type == b"fake"
    }

    /// Payload: width, height, then a flat luma value; chroma is neutral.
    fn decode(&self, _config: &[u8], payload: &[u8]) -> Result<YuvImage> {
        let [w, h, luma] = payload else {
            return Err(Error::Invalid("fake payload"));
        };
        let mut y = YuvImage::new(u32::from(*w), u32::from(*h), 8, ChromaFormat::Yuv444)?;
        y.color = ColorInfo {
            matrix: 1,
            full_range: true,
            ..ColorInfo::default()
        };
        y.planes[0].fill(u16::from(*luma));
        y.planes[1].fill(128);
        y.planes[2].fill(128);
        Ok(y)
    }
}

fn hvcc_prop() -> Vec<u8> {
    bx(*b"hvcC", &[1])
}

fn decode(file: &[u8]) -> Result<imagia::codecs::heif::RgbaImage> {
    Decoder::new(file, FakeCodec, Limits::default())?.decode_primary()
}

#[test]
fn single_item_with_rotation() {
    let props = vec![hvcc_prop(), bx(*b"irot", &[1])];
    let items = [ItemSpec {
        id: 1,
        kind: b"fake",
        payload: vec![2, 1, 255],
        props: vec![1, 2],
    }];
    let img = decode(&build(&items, &props, &[], 1)).unwrap();
    assert_eq!((img.width, img.height), (1, 2));
    assert_eq!(&img.data[..4], &[255, 255, 255, 255]);
}

#[test]
fn grid_of_two_tiles() {
    let props = vec![hvcc_prop()];
    let items = [
        ItemSpec {
            id: 1,
            kind: b"grid",
            payload: vec![0, 0, 0, 1, 0, 4, 0, 2],
            props: vec![],
        },
        ItemSpec {
            id: 2,
            kind: b"fake",
            payload: vec![2, 2, 0],
            props: vec![1],
        },
        ItemSpec {
            id: 3,
            kind: b"fake",
            payload: vec![2, 2, 255],
            props: vec![1],
        },
    ];
    let img = decode(&build(&items, &props, &[(b"dimg", 1, vec![2, 3])], 1)).unwrap();
    assert_eq!((img.width, img.height), (4, 2));
    assert_eq!(img.data[0], 0);
    assert_eq!(img.data[3 * 4], 255);
}

/// A codec whose first tile is the last one to finish.
struct SlowFirstTile;

const SLOW_LUMA: u8 = 10;

impl CodecBackend for SlowFirstTile {
    fn handles(&self, item_type: FourCc) -> bool {
        FakeCodec.handles(item_type)
    }

    fn decode(&self, config: &[u8], payload: &[u8]) -> Result<YuvImage> {
        if payload[2] == SLOW_LUMA {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        FakeCodec.decode(config, payload)
    }
}

/// Luma of the first column of a grid of one column with tiles of width 2 and the given heights and luma values.
fn column_of_tiles(tiles: &[(u8, u8)], height: u16, limits: Limits) -> Result<Vec<u8>> {
    let mut items = vec![ItemSpec {
        id: 1,
        kind: b"grid",
        payload: common::grid_payload(tiles.len() as u8, 1, 2, height),
        props: vec![],
    }];
    items.extend(tiles.iter().zip(2..).map(|(&(rows, luma), id)| ItemSpec {
        id,
        kind: b"fake",
        payload: vec![2, rows, luma],
        props: vec![1],
    }));
    let targets = items[1..].iter().map(|i| i.id).collect();
    let file = build(&items, &[hvcc_prop()], &[(b"dimg", 1, targets)], 1);
    let image = Decoder::new(&file, SlowFirstTile, limits)?.decode_primary()?;
    Ok(image.data.chunks(8).map(|row| row[0]).collect())
}

#[test]
fn grid_tiles_of_other_sizes_do_not_depend_on_the_order_of_the_threads() {
    for max_threads in [1, 4] {
        let strict = Limits {
            max_threads,
            ..Limits::default()
        };
        let partial = Limits {
            partial: true,
            ..strict
        };
        let column = |tiles: &[(u8, u8)], height, limits| column_of_tiles(tiles, height, limits);

        assert_eq!(
            column(&[(2, 10), (3, 90)], 4, strict).unwrap(),
            [10, 10, 90, 90],
            "larger tile"
        );
        assert_eq!(
            column(&[(2, 10), (1, 90)], 3, strict).unwrap(),
            [10, 10, 90],
            "smaller tile at the edge"
        );

        let hole = [(2, 10), (1, 90), (2, 200)];
        column(&hole, 6, strict).expect_err("a tile that leaves a hole");
        assert_eq!(column(&hole, 6, partial).unwrap(), [10, 10, 128, 128, 200, 200]);

        let short = [(1, 10), (2, 90)];
        column(&short, 4, strict).expect_err("cells of the size of the first tile do not cover the picture");
        assert_eq!(column(&short, 4, partial).unwrap(), [10, 90, 128, 128]);
    }
}

#[test]
fn alpha_auxiliary_item() {
    let auxc = full(*b"auxC", 0, b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0");
    let props = vec![hvcc_prop(), auxc];
    let items = [
        ItemSpec {
            id: 1,
            kind: b"fake",
            payload: vec![1, 1, 200],
            props: vec![1],
        },
        ItemSpec {
            id: 2,
            kind: b"fake",
            payload: vec![1, 1, 64],
            props: vec![1, 2],
        },
    ];
    let img = decode(&build(&items, &props, &[(b"auxl", 2, vec![1])], 1)).unwrap();
    assert_eq!(&img.data[..4], &[200, 200, 200, 64]);
}

#[test]
fn rejects_truncated_and_oversized_input() {
    let props = vec![hvcc_prop()];
    let items = [ItemSpec {
        id: 1,
        kind: b"fake",
        payload: vec![1, 1, 1],
        props: vec![1],
    }];
    let file = build(&items, &props, &[], 1);
    for cut in 0..file.len() - 1 {
        // must never panic, only return an error or (for cuts inside mdat) fail on the extent
        let _ = Decoder::new(&file[..cut], FakeCodec, Limits::default()).and_then(|d| d.decode_primary());
    }
    let limits = Limits {
        max_pixels: 0,
        ..Limits::default()
    };
    let ispe = full(*b"ispe", 0, &[0, 0, 0, 1, 0, 0, 0, 1]);
    let big = build(
        &[ItemSpec {
            id: 1,
            kind: b"fake",
            payload: vec![1, 1, 1],
            props: vec![1, 2],
        }],
        &[hvcc_prop(), ispe],
        &[],
        1,
    );
    assert!(matches!(
        Decoder::new(&big, FakeCodec, limits).unwrap().decode_primary(),
        Err(Error::LimitExceeded(_))
    ));
}

struct PanicCodec;

impl CodecBackend for PanicCodec {
    fn handles(&self, item_type: FourCc) -> bool {
        &item_type == b"fake"
    }

    fn decode(&self, _config: &[u8], _payload: &[u8]) -> Result<YuvImage> {
        panic!("boom");
    }
}

#[test]
fn codec_panic_becomes_error() {
    let items = [ItemSpec {
        id: 1,
        kind: b"fake",
        payload: vec![1, 1, 1],
        props: vec![1],
    }];
    let file = build(&items, &[hvcc_prop()], &[], 1);
    let r = Decoder::new(&file, PanicCodec, Limits::default())
        .unwrap()
        .decode_primary();
    assert_eq!(r, Err(Error::Invalid("decoder panicked on this input")));
}

struct HvcFake;

impl CodecBackend for HvcFake {
    fn handles(&self, item_type: FourCc) -> bool {
        &item_type == b"hvc1"
    }

    fn decode(&self, config: &[u8], payload: &[u8]) -> Result<YuvImage> {
        assert_eq!(config, [7, 7]);
        FakeCodec.decode(&[], payload)
    }
}

/// `ftyp` + `moov` (one `pict` track with an `hvc1` entry) + `mdat` holding two samples; no `meta` at all.
fn sequence_file() -> Vec<u8> {
    let ftyp = bx(*b"ftyp", b"msf1\0\0\0\0msf1");
    let build_moov = |sample_offset: u32| {
        let mut entry = vec![0; 6 + 2 + 16];
        entry.extend_from_slice(&[0, 2, 0, 1]);
        entry.extend_from_slice(&[0; 4 + 4 + 4 + 2 + 32 + 2 + 2]);
        entry.extend(bx(*b"hvcC", &[7, 7]));
        let mut stsd = 1u32.to_be_bytes().to_vec();
        stsd.extend(bx(*b"hvc1", &entry));
        let stsz = full(
            *b"stsz",
            0,
            &[
                &0u32.to_be_bytes()[..],
                &2u32.to_be_bytes(),
                &3u32.to_be_bytes(),
                &3u32.to_be_bytes(),
            ]
            .concat(),
        );
        let stco = full(
            *b"stco",
            0,
            &[&1u32.to_be_bytes()[..], &sample_offset.to_be_bytes()].concat(),
        );
        let stbl = bx(*b"stbl", &[full(*b"stsd", 0, &stsd), stsz, stco].concat());
        let hdlr = full(*b"hdlr", 0, &[&[0u8; 4][..], b"pict"].concat());
        let mdia = bx(*b"mdia", &[hdlr, bx(*b"minf", &stbl)].concat());
        bx(*b"moov", &bx(*b"trak", &mdia))
    };
    let base = (ftyp.len() + build_moov(0).len() + 8) as u32;
    [ftyp, build_moov(base), bx(*b"mdat", &[2, 1, 255, 9, 9, 9])].concat()
}

#[test]
fn first_frame_of_an_image_sequence() {
    let file = sequence_file();
    let img = Decoder::new(&file, HvcFake, Limits::default())
        .unwrap()
        .decode_primary()
        .unwrap();
    assert_eq!((img.width, img.height), (2, 1));
    assert_eq!(&img.data[..4], &[255, 255, 255, 255]);
}

#[test]
fn info_applies_rotation_without_decoding() {
    let ispe = full(*b"ispe", 0, &[0, 0, 0, 2, 0, 0, 0, 1]);
    let pixi = full(*b"pixi", 0, &[1, 10]);
    let props = vec![hvcc_prop(), bx(*b"irot", &[1]), ispe, pixi];
    let items = [ItemSpec {
        id: 1,
        kind: b"fake",
        payload: vec![],
        props: vec![1, 2, 3, 4],
    }];
    let file = build(&items, &props, &[], 1);
    let info = Decoder::new(&file, PanicCodec, Limits::default())
        .unwrap()
        .info()
        .unwrap();
    assert_eq!(
        (info.width, info.height, info.bit_depth, info.has_alpha),
        (1, 2, Some(10), false)
    );
}

struct MiniCodec;

impl CodecBackend for MiniCodec {
    fn handles(&self, item_type: FourCc) -> bool {
        &item_type == b"av01"
    }

    /// Payload: a flat luma value; the picture size comes from `ispe`, which the test reads back as the 4x2 size.
    fn decode(&self, config: &[u8], payload: &[u8]) -> Result<YuvImage> {
        let [luma] = payload else {
            return Err(Error::Invalid("mini payload"));
        };
        assert_eq!(config, [9, 8], "codec configuration of the mini box");
        let mut y = YuvImage::new(4, 2, 8, ChromaFormat::Yuv444)?;
        y.color = ColorInfo {
            matrix: 1,
            full_range: true,
            ..ColorInfo::default()
        };
        y.planes[0].fill(u16::from(*luma));
        y.planes[1].fill(128);
        y.planes[2].fill(128);
        Ok(y)
    }
}

fn mini_file(orientation: u32) -> Vec<u8> {
    let mut mini = pack_bits(&[
        (0, 2),
        (0, 1), // explicit_codec_types
        (0, 1), // float
        (1, 1), // full_range
        (0, 1), // alpha
        (0, 1), // explicit_cicp
        (0, 1), // hdr
        (0, 1), // icc
        (0, 1), // exif
        (0, 1), // xmp
        (0, 2), // 4:4:4
        (orientation - 1, 3),
        (0, 1),  // small dimensions
        (3, 7),  // width 4
        (1, 7),  // height 2
        (0, 1),  // 8 bit
        (0, 1),  // small codec config sizes
        (0, 1),  // small item data sizes
        (2, 3),  // two bytes of codec config
        (0, 15), // one byte of item data
    ]);
    mini.extend_from_slice(&[9, 8, 200]);
    let mut file = bx(*b"ftyp", b"mif3avif");
    file.extend(bx(*b"mini", &mini));
    file
}

#[test]
fn mini_box_is_expanded_to_an_item() {
    let file = mini_file(1);
    let img = Decoder::new(&file, MiniCodec, Limits::default())
        .unwrap()
        .decode_primary()
        .unwrap();
    assert_eq!((img.width, img.height), (4, 2));
    assert!(
        img.data
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0].abs_diff(200) <= 1 && p[3] == 255)
    );
}

#[test]
fn mini_box_orientation_becomes_a_rotation() {
    let file = mini_file(6);
    let img = Decoder::new(&file, MiniCodec, Limits::default())
        .unwrap()
        .decode_primary()
        .unwrap();
    assert_eq!((img.width, img.height), (2, 4));
}

fn flat_file() -> Vec<u8> {
    let props = vec![hvcc_prop()];
    let items = [ItemSpec {
        id: 1,
        kind: b"fake",
        payload: vec![1, 1, 90],
        props: vec![1],
    }];
    build(&items, &props, &[], 1)
}

#[test]
fn a_truncated_trailing_box_after_meta_is_ignored() {
    let mut file = flat_file();
    // a `free` box that claims 1000 bytes but only has 3 left
    file.extend_from_slice(&1000u32.to_be_bytes());
    file.extend_from_slice(b"free");
    file.extend_from_slice(&[0, 0, 0]);
    let img = decode(&file).unwrap();
    assert_eq!(img.data[0], 90);
}

#[test]
fn a_file_cut_inside_meta_or_before_it_is_an_error() {
    let file = flat_file();
    let meta_start = 8 + 20; // ftyp box, then the meta box header
    for cut in [0, 4, 10, meta_start, meta_start + 10] {
        decode(&file[..cut]).expect_err(&format!("cut at {cut}"));
    }
}

#[test]
fn a_file_without_ftyp_or_meta_is_rejected() {
    let file = flat_file();
    let ftyp_len = u32::from_be_bytes([file[0], file[1], file[2], file[3]]) as usize;
    decode(&file[ftyp_len..]).expect_err("no ftyp");
    decode(&file[..ftyp_len]).expect_err("no meta");
}

#[test]
fn trailing_junk_after_a_complete_file_is_ignored() {
    let mut file = flat_file();
    file.extend_from_slice(&[0xAB; 5]);
    assert_eq!(decode(&file).unwrap().data[0], 90);
}

#[test]
fn thumbnails_and_auxiliary_images_share_the_pixel_limit() {
    const COUNT: u16 = 5;
    let depth = full(*b"auxC", 0, b"urn:mpeg:hevc:2015:auxid:2\0");
    let items: Vec<ItemSpec> = (1..=1 + 2 * COUNT)
        .map(|id| ItemSpec {
            id,
            kind: b"fake",
            payload: vec![4, 4, id as u8],
            props: if id > 1 + COUNT { vec![1, 2] } else { vec![1] },
        })
        .collect();
    let refs: Vec<(&[u8; 4], u16, Vec<u16>)> = (2..=1 + 2 * COUNT)
        .map(|id| (if id > 1 + COUNT { b"auxl" } else { b"thmb" }, id, vec![1]))
        .collect();
    let file = build(&items, &[hvcc_prop(), depth], &refs, 1);
    let count = |max_pixels: u64| {
        let limits = Limits {
            max_pixels,
            ..Limits::default()
        };
        let decoder = Decoder::new(&file, FakeCodec, limits).unwrap();
        (
            decoder.decode_thumbnails().map(|t| t.len()),
            decoder.decode_auxiliary_images().map(|t| t.len()),
        )
    };
    assert!(matches!(count(5 * 16), (Ok(5), Ok(5))));
    assert!(matches!(
        count(5 * 16 - 1),
        (Err(Error::LimitExceeded(_)), Err(Error::LimitExceeded(_)))
    ));
}

#[test]
fn overlay_layers_are_painted_in_order_at_their_offsets() {
    let layer = |id, luma| ItemSpec {
        id,
        kind: b"fake",
        payload: vec![2, 2, luma],
        props: vec![1],
    };
    // version, flags, an opaque canvas of colour 16, 4x2 pixels, then the offsets (-1, 0), (0, 1) and (3, -1)
    let mut overlay = vec![0, 0, 16, 16, 16, 16, 16, 16, 255, 255, 0, 4, 0, 2];
    overlay.extend([-1i16, 0, 0, 1, 3, -1].iter().flat_map(|v| v.to_be_bytes()));
    let items = [
        ItemSpec {
            id: 1,
            kind: b"iovl",
            payload: overlay,
            props: vec![],
        },
        layer(2, 200),
        layer(3, 100),
        layer(4, 50),
    ];
    let file = build(&items, &[hvcc_prop()], &[(b"dimg", 1, vec![2, 3, 4])], 1);
    let decoder = Decoder::new(&file, FakeCodec, Limits::default()).unwrap();
    let expected = [200, 16, 16, 50, 100, 100, 16, 16];
    let narrow = decoder.decode_primary().unwrap();
    assert_eq!((narrow.width, narrow.height), (4, 2));
    assert_eq!(narrow.data, expected.map(|v: u8| [v, v, v, 255]).concat());
    let wide = decoder.decode_primary_16().unwrap();
    assert_eq!(
        wide.data,
        expected.map(|v| [v, v, v, 255].map(|s| u16::from(s) * 257)).concat()
    );
}
