//! ICO, CUR and ICNS files with several images: which one is decoded, and the layout icon readers expect in what we write.
#![cfg(all(feature = "ico", feature = "icns", feature = "png"))]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Image};

fn solid(side: u32, rgba: [u8; 4]) -> Image {
    Image::from_u8(side, side, ColorType::Rgba, rgba.repeat((side * side) as usize)).unwrap()
}

/// 1-bit DIB of one colour for both palette entries, with an empty AND mask.
fn mono_dib(side: u32, bgr: [u8; 3]) -> Vec<u8> {
    let mut dib: Vec<u8> = [40, side, 2 * side].iter().flat_map(|v| v.to_le_bytes()).collect();
    dib.extend_from_slice(&[1, 0, 1, 0]);
    dib.resize(40, 0);
    dib.extend([[bgr[0], bgr[1], bgr[2], 0]; 2].concat());
    dib.resize(dib.len() + 2 * (side.div_ceil(32) * 4 * side) as usize, 0);
    dib
}

fn ico(kind: u8, entries: &[(u8, &[u8])]) -> Vec<u8> {
    let mut out = vec![0, 0, kind, 0, entries.len() as u8, 0];
    let mut offset = 6 + 16 * entries.len();
    for (side, payload) in entries {
        // planes and bit count (the hotspot of a cursor) stay 0, as many writers leave them
        out.extend_from_slice(&[*side, *side, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += payload.len();
    }
    out.extend(entries.iter().flat_map(|(_, payload)| payload.iter()));
    out
}

fn payload(ico: &[u8]) -> &[u8] {
    &ico[22..]
}

#[test]
fn the_deepest_of_equally_large_images_wins() {
    let deep = solid(16, [200, 100, 50, 255]);
    let deep_ico = deep.encode(Encode::Ico).unwrap();
    let png_ico = deep.encode(Encode::IcoPng).unwrap();
    let mono = mono_dib(16, [1, 2, 3]);
    for kind in [1, 2] {
        for deep_payload in [payload(&deep_ico), payload(&png_ico)] {
            for entries in [
                [(16, &mono[..]), (16, deep_payload)],
                [(16, deep_payload), (16, &mono[..])],
            ] {
                assert_eq!(Decode::new(&ico(kind, &entries)).run().unwrap(), deep);
            }
        }
    }
    let large_mono = mono_dib(32, [1, 2, 3]);
    let image = Decode::new(&ico(1, &[(16, payload(&deep_ico)), (32, &large_mono)]))
        .run()
        .unwrap();
    assert_eq!((image.width(), &image.samples_u16()[..3]), (32, &[3, 2, 1][..]));
}

#[test]
fn icon_dibs_have_the_plain_header_and_a_mask_of_the_transparent_pixels() {
    let mut rgba = [10, 20, 30, 255].repeat(9 * 2);
    rgba[4 * 8 + 3] = 0;
    rgba[4 * 9 + 3] = 128;
    let image = Image::from_u8(9, 2, ColorType::Rgba, rgba).unwrap();
    for how in [Encode::Ico, Encode::Cur { x: 0, y: 0 }] {
        let bytes = image.encode(how).unwrap();
        let dib = payload(&bytes);
        let field = |at: usize| u32::from_le_bytes(dib[at..at + 4].try_into().unwrap());
        assert_eq!(
            (field(0), field(4), field(8)),
            (40, 9, 4),
            "size, width, doubled height"
        );
        assert_eq!(dib[12..16], [1, 0, 32, 0]);
        assert_eq!(field(16), 0, "BI_RGB");
        assert_eq!(dib.len(), 40 + 9 * 2 * 4 + 2 * 4);
        // bottom row first: only the last pixel of the top row has alpha 0
        assert_eq!(dib[40 + 72..], [0, 0, 0, 0, 0, 0x80, 0, 0]);
        assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    }
}

#[test]
fn a_fully_transparent_icon_stays_transparent() {
    let image = solid(5, [9, 8, 7, 0]);
    assert_eq!(Decode::new(&image.encode(Encode::Ico).unwrap()).run().unwrap(), image);
}

fn icns(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let body: Vec<u8> = chunks
        .iter()
        .flat_map(|(kind, data)| [&kind[..], &(data.len() as u32 + 8).to_be_bytes(), data].concat())
        .collect();
    [&b"icns"[..], &(body.len() as u32 + 8).to_be_bytes(), &body].concat()
}

#[test]
fn icns_takes_the_icon_with_the_most_pixels_not_the_longest_data() {
    let noise: Vec<u8> = (0..32 * 32 * 4u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let small = Image::from_u8(32, 32, ColorType::Rgba, noise).unwrap();
    let large = solid(64, [1, 2, 3, 255]);
    let (small_png, large_png) = (small.encode(Encode::Png).unwrap(), large.encode(Encode::Png).unwrap());
    assert!(small_png.len() > large_png.len());
    let large_decoded = Decode::new(&large_png).run().unwrap();
    for file in [
        icns(&[(b"icp5", &small_png), (b"icp6", &large_png)]),
        icns(&[(b"icp6", &large_png), (b"icp5", &small_png)]),
    ] {
        assert_eq!(Decode::new(&file).run().unwrap(), large_decoded);
    }
    // a 48 pixel legacy icon beats a 32 pixel PNG, a PNG of the same size beats the legacy icon
    let runs = |v: u8, pixels: usize| [0xFF, v].repeat(pixels.div_ceil(130));
    let legacy = |pixels: usize| [runs(10, pixels), runs(20, pixels), runs(30, pixels)].concat();
    let file = icns(&[(b"icp5", &small_png), (b"ih32", &legacy(48 * 48))]);
    let image = Decode::new(&file).run().unwrap();
    assert_eq!((image.width(), &image.as_u8().unwrap()[..3]), (48, &[10, 20, 30][..]));
    let file = icns(&[(b"il32", &legacy(32 * 32)), (b"icp5", &small_png)]);
    assert_eq!(Decode::new(&file).run().unwrap(), small);
}

#[test]
fn icns_argb_icons_carry_their_alpha_first() {
    // per plane: a literal of two samples, then runs up to 256
    let plane = |first: u8, rest: u8| [&[1, first, rest][..], &[0xFC, rest, 0xFC, rest]].concat();
    let data = [b"ARGB".to_vec(), plane(0, 255), plane(1, 2), plane(3, 4), plane(5, 6)].concat();
    let image = Decode::new(&icns(&[(b"ic04", &data)])).run().unwrap();
    assert_eq!(
        (image.width(), image.height(), image.color()),
        (16, 16, ColorType::Rgba)
    );
    let samples = image.as_u8().unwrap();
    assert_eq!(samples[..4], [1, 3, 5, 0]);
    assert!(samples[4..].as_chunks::<4>().0.iter().all(|p| *p == [2, 4, 6, 255]));
    let cut = icns(&[(b"ic04", &data[..data.len() - 2])]);
    assert!(matches!(Decode::new(&cut).run(), Err(imagia::Error::Corrupt { .. })));
}

#[cfg(feature = "jpeg2000")]
#[test]
fn icns_reads_jpeg_2000_icons() {
    let large = solid(128, [40, 80, 120, 255]);
    let small = solid(32, [1, 2, 3, 255]).encode(Encode::Png).unwrap();
    let jp2 = large
        .encode(Encode::Jpeg2000 {
            resolutions: 5,
            codeblock: 64,
        })
        .unwrap();
    let file = icns(&[(b"icp5", &small), (b"ic07", &jp2)]);
    assert_eq!(Decode::new(&file).run().unwrap(), Decode::new(&jp2).run().unwrap());
}
