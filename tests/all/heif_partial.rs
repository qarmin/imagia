//! `Decode::partial` of HEIF files with one coded picture, an overlay, an alpha plane or raw samples; the HEVC picture
//! has coding tree units of 16x16 pixels (`scripts/make_test_hevc.py`).

#![cfg(feature = "hevc")]

use imagia::{Decode, Image, Verdict};

use crate::heif_common::{ItemSpec, build, bx, coded_item, full, ispe};

const PICTURE: &[u8] = include_bytes!("../heif_fixtures/hevc/small_units.mp4");
const RAW_RGBA: &[u8] = include_bytes!("../corpus/heif/src00-64x48-heif-enc-unci-rgba.heic");
const WIDTH: usize = 96;
const HEIGHT: usize = 90;
const UNIT: usize = 16;
const FILTER_REACH: usize = 4;

fn coded(id: u16, payload: Vec<u8>, props: Vec<u8>) -> ItemSpec {
    ItemSpec {
        id,
        kind: b"hvc1",
        payload,
        props,
    }
}

/// A file with one picture, whose data ends the file.
fn picture(mp4: &[u8]) -> Vec<u8> {
    let item = coded_item(mp4, *b"hvcC");
    let props = [bx(*b"hvcC", &item.config), ispe(WIDTH as u32, HEIGHT as u32)];
    build(&[coded(1, item.payload, vec![1, 2])], &props, &[], 1)
}

fn rows(image: &Image, range: core::ops::Range<usize>) -> &[u8] {
    let row = image.width() as usize * image.channels();
    &image.as_u8().unwrap()[range.start * row..range.end * row]
}

fn partial(file: &[u8]) -> Image {
    Decode::new(file).run().expect_err("the damage is an error by default");
    Decode::new(file).partial(true).run().unwrap()
}

#[test]
fn a_cut_picture_keeps_the_rows_before_the_cut() {
    let file = picture(PICTURE);
    let whole = Decode::new(&file).run().unwrap();
    let data = coded_item(PICTURE, *b"hvcC").payload.len();
    let mut previous = HEIGHT;
    for percent in [2, 10, 30, 50, 70, 85] {
        let cut = &file[..file.len() - data * percent / 100];
        let report = Decode::new(cut).run_report();
        assert_eq!(report.verdict, Verdict::Partial, "{percent} percent cut");
        let (image, extent) = (report.image.unwrap(), report.extent.unwrap());
        assert_eq!((image.width() as usize, image.height() as usize), (WIDTH, HEIGHT));
        assert_eq!(extent.total_rows, HEIGHT);
        assert!(extent.valid_rows <= previous, "{percent} percent cut");
        assert_eq!(rows(&image, 0..extent.valid_rows), rows(&whole, 0..extent.valid_rows));
        let damaged = extent.valid_rows..(extent.valid_rows + FILTER_REACH + UNIT).min(HEIGHT);
        assert_ne!(
            rows(&image, damaged.clone()),
            rows(&whole, damaged),
            "{percent} percent cut"
        );
        previous = extent.valid_rows;
        if percent == 50 {
            assert!(rows(&image, 80..HEIGHT).iter().all(|&v| v == 128 || v == 130), "gray");
        }
    }
    let report = Decode::new(&file[..file.len() - data + 20]).run_report();
    assert_eq!(report.verdict, Verdict::Lost, "nothing but a slice header");
}

#[test]
fn a_lost_alpha_plane_leaves_the_picture_opaque_and_a_cut_one_its_lower_part() {
    let item = coded_item(PICTURE, *b"hvcC");
    let props = [
        bx(*b"hvcC", &item.config),
        ispe(WIDTH as u32, HEIGHT as u32),
        full(*b"auxC", 0, b"urn:mpeg:hevc:2015:auxid:1\0"),
    ];
    let items = [
        coded(1, item.payload.clone(), vec![1, 2]),
        coded(2, item.payload.clone(), vec![1, 2, 3]),
    ];
    let file = build(&items, &props, &[(b"auxl", 2, vec![1])], 1);
    let whole = Decode::new(&file).run().unwrap();
    let alpha =
        |image: &Image, y: usize| -> Vec<u8> { rows(image, y..y + 1).iter().skip(3).step_by(4).copied().collect() };
    let colours =
        |image: &Image| -> Vec<u8> { image.as_u8().unwrap().chunks(4).flat_map(|p| p[..3].to_vec()).collect() };

    let lost = partial(&file[..file.len() - item.payload.len()]);
    assert_eq!(colours(&lost), colours(&whole));
    assert!((0..HEIGHT).all(|y| alpha(&lost, y).iter().all(|&a| a == 255)));

    let cut = partial(&file[..file.len() - item.payload.len() / 2]);
    assert_eq!(colours(&cut), colours(&whole));
    assert_eq!(alpha(&cut, 0), alpha(&whole, 0));
    assert_eq!(alpha(&cut, HEIGHT - 1), vec![255; WIDTH]);
}

#[test]
fn an_overlay_skips_the_layers_that_fail() {
    let item = coded_item(PICTURE, *b"hvcC");
    let props = [
        bx(*b"hvcC", &item.config),
        ispe(WIDTH as u32, HEIGHT as u32),
        ispe(200, 90),
    ];
    let mut description = vec![0, 0, 0x40, 0, 0x40, 0, 0x40, 0, 0xFF, 0xFF, 0, 200, 0, HEIGHT as u8];
    description.extend([0, 0, 0, 0, 0, 100, 0, 0]);
    let overlay = ItemSpec {
        id: 1,
        kind: b"iovl",
        payload: description,
        props: vec![3],
    };
    let items = [
        overlay,
        coded(2, item.payload.clone(), vec![1, 2]),
        coded(3, item.payload.clone(), vec![1, 2]),
    ];
    let file = build(&items, &props, &[(b"dimg", 1, vec![2, 3])], 1);
    let whole = Decode::new(&file).run().unwrap();
    let image = partial(&file[..file.len() - item.payload.len()]);
    let row = rows(&image, 50..51);
    assert_eq!(row[..WIDTH * 3], rows(&whole, 50..51)[..WIDTH * 3]);
    assert!(row[WIDTH * 3..].iter().all(|&v| v == 0x40), "the canvas shows");

    let report = Decode::new(&file[..file.len() - 2 * item.payload.len()]).run_report();
    assert_eq!(report.verdict, Verdict::Lost, "no layer is left");
}

#[test]
fn cut_raw_samples_keep_the_rows_that_are_there() {
    let whole = Decode::new(RAW_RGBA).run().unwrap();
    let height = whole.height() as usize;
    let samples = whole.as_u8().unwrap().len();
    let report = Decode::new(&RAW_RGBA[..RAW_RGBA.len() - samples / 8]).run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    let (image, extent) = (report.image.unwrap(), report.extent.unwrap());
    assert_eq!(rows(&image, 0..extent.valid_rows), rows(&whole, 0..extent.valid_rows));
    assert_eq!(extent.valid_rows, height * 7 / 8);
    assert!(
        rows(&image, height - 1..height)
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 255)
    );
}
