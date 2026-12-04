//! QOI, farbfeld, PNM, BMP and TGA: encode/decode round trips, the corpus against each other, damaged input.
#![cfg(feature = "simple")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use imgalifier::{ColorType, Decode, Encode, Format, Image, Pixels};

fn noise(len: usize, max: u16, seed: u32) -> Vec<u16> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state % (u32::from(max) + 1)) as u16
        })
        .collect()
}

fn image(width: u32, height: u32, bits: u8, color: ColorType, seed: u32) -> Image {
    let max = imgalifier::max_value(bits);
    let samples = noise(width as usize * height as usize * color.channels(), max, seed);
    Image::from_samples(width, height, bits, color, samples).unwrap()
}

fn round_trip(how: Encode, img: &Image) -> Image {
    let bytes = img.encode(how).unwrap();
    assert_eq!(
        Format::detect(&bytes),
        Some(how.format()),
        "{how:?} output is not recognised"
    );
    Decode::new(&bytes).run().unwrap()
}

#[test]
fn lossless_round_trips() {
    use ColorType::{Gray, GrayAlpha, Rgb, Rgba};
    let cases: &[(Encode, &[(ColorType, u8)])] = &[
        (Encode::Qoi, &[(Rgb, 8), (Rgba, 8)]),
        (
            Encode::Pnm,
            &[
                (Gray, 1),
                (Gray, 8),
                (Gray, 12),
                (Gray, 16),
                (Rgb, 8),
                (Rgb, 16),
                (GrayAlpha, 8),
                (Rgba, 8),
                (Rgba, 16),
            ],
        ),
        (Encode::Bmp, &[(Gray, 1), (Gray, 8), (Rgb, 8), (Rgba, 8)]),
        (Encode::Tga, &[(Gray, 8), (GrayAlpha, 8), (Rgb, 8), (Rgba, 8)]),
        (Encode::Farbfeld, &[(Rgba, 16)]),
        (Encode::Gif, &[(Gray, 8)]),
        (Encode::Pcx, &[(Gray, 8), (Rgb, 8)]),
        (
            Encode::Sgi,
            &[(Gray, 8), (GrayAlpha, 8), (Rgb, 8), (Rgba, 8), (Gray, 16), (Rgb, 16)],
        ),
        (Encode::Ico, &[(Rgba, 8)]),
        (Encode::Sun, &[(Gray, 1), (Gray, 8), (Rgb, 8)]),
        (Encode::Wbmp, &[(Gray, 1)]),
        (Encode::Xbm, &[(Gray, 1)]),
        (Encode::Xpm, &[(Rgb, 8)]),
        (Encode::Xwd, &[(Rgb, 8)]),
        (Encode::Pgx, &[(Gray, 8), (Gray, 12), (Gray, 16)]),
        (
            Encode::Miff,
            &[
                (Gray, 8),
                (GrayAlpha, 8),
                (Rgb, 8),
                (Rgba, 8),
                (Gray, 16),
                (GrayAlpha, 16),
                (Rgb, 16),
                (Rgba, 16),
            ],
        ),
        (Encode::Fits, &[(Gray, 8), (Gray, 16), (Rgb, 8), (Rgb, 16)]),
        (
            Encode::Dpx,
            &[
                (Gray, 8),
                (Gray, 10),
                (Gray, 16),
                (Rgb, 8),
                (Rgb, 10),
                (Rgb, 16),
                (Rgba, 8),
                (Rgba, 10),
            ],
        ),
    ];
    for &(how, kinds) in cases {
        for &(color, bits) in kinds {
            for (w, h) in [(1, 1), (7, 5), (33, 9), (64, 3)] {
                let img = image(w, h, bits, color, w * 31 + h);
                assert_eq!(round_trip(how, &img), img, "{how:?} {color:?} {bits}-bit {w}x{h}");
            }
        }
    }
}

#[test]
fn gif_tables_palettes_and_transparency() {
    // 256 gray levels of noise fill the 4096-entry LZW table several times
    let big = image(300, 200, 8, ColorType::Gray, 9);
    assert_eq!(round_trip(Encode::Gif, &big), big);
    let colors: Vec<u8> = (0..40u32)
        .flat_map(|i| [(i % 5) as u8 * 60, (i % 3) as u8 * 100, 7])
        .collect();
    let rgb = Image::from_u8(8, 5, ColorType::Rgb, colors).unwrap();
    assert_eq!(round_trip(Encode::Gif, &rgb), rgb);
    let rgba: Vec<u8> = (0..16u32)
        .flat_map(|i| [i as u8 * 10, 5, 9, if i % 4 == 0 { 0 } else { 255 }])
        .collect();
    let mut expected = rgba.clone();
    for p in expected.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] == 0) {
        p[..3].fill(0);
    }
    let img = Image::from_u8(4, 4, ColorType::Rgba, rgba).unwrap();
    assert_eq!(round_trip(Encode::Gif, &img).as_u8().unwrap(), expected);
    image(40, 40, 8, ColorType::Rgb, 2).encode(Encode::Gif).unwrap_err();
}

#[test]
fn flat_images_use_sgi_and_pcx_runs() {
    let flat = Image::from_u8(300, 4, ColorType::Gray, vec![7; 1200]).unwrap();
    for how in [Encode::Sgi, Encode::Pcx] {
        assert_eq!(round_trip(how, &flat), flat, "{how:?}");
    }
}

#[test]
fn ico_picks_the_largest_image_and_applies_the_mask() {
    let big = image(256, 256, 8, ColorType::Rgba, 4);
    assert_eq!(round_trip(Encode::Ico, &big), big);
    image(257, 2, 8, ColorType::Rgb, 1).encode(Encode::Ico).unwrap_err();
    // a 1x1 24-bit DIB with its AND mask set is transparent
    let mut dib = Vec::new();
    for v in [40u32, 1, 2] {
        dib.extend_from_slice(&v.to_le_bytes());
    }
    dib.extend_from_slice(&[1, 0, 24, 0]);
    dib.extend_from_slice(&[0; 24]);
    dib.extend_from_slice(&[10, 20, 30, 0]);
    dib.extend_from_slice(&[0x80, 0, 0, 0]);
    let mut ico = vec![0, 0, 1, 0, 1, 0, 1, 1, 0, 0, 1, 0, 24, 0];
    ico.extend_from_slice(&(dib.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&dib);
    let img = Decode::new(&ico).run().unwrap();
    assert_eq!(
        (img.color(), img.as_u8().unwrap()),
        (ColorType::Rgba, &[30, 20, 10, 0][..])
    );
}

#[test]
fn qoi_runs_and_every_chunk_type() {
    let flat = Image::from_u8(200, 3, ColorType::Rgb, vec![9; 200 * 3 * 3]).unwrap();
    assert_eq!(round_trip(Encode::Qoi, &flat), flat);
    let smooth: Vec<u8> = (0..4000u32)
        .flat_map(|i| [(i / 7) as u8, (i / 5) as u8, (i / 11) as u8, (i % 3) as u8 * 90])
        .collect();
    let img = Image::from_u8(100, 40, ColorType::Rgba, smooth).unwrap();
    assert_eq!(round_trip(Encode::Qoi, &img), img);
}

#[test]
fn encoders_widen_what_the_format_cannot_hold() {
    let gray = image(9, 4, 8, ColorType::Gray, 5);
    let qoi = round_trip(Encode::Qoi, &gray);
    assert_eq!(qoi.color(), ColorType::Rgb);
    let ff = round_trip(Encode::Farbfeld, &gray);
    assert_eq!((ff.color(), ff.bits()), (ColorType::Rgba, 16));
    assert_eq!(ff.pixels().get(0), Some(u16::from(gray.as_u8().unwrap()[0]) * 257));
    image(2, 2, 16, ColorType::Gray, 1).encode(Encode::Bmp).unwrap_err();
    image(2, 2, 16, ColorType::Rgb, 1).encode(Encode::Qoi).unwrap_err();
}

#[test]
fn pnm_variants() {
    let ascii = b"P3\n# comment\n2 1\n255\n255 0 0  0 0 255\n";
    let img = Decode::new(ascii).run().unwrap();
    assert_eq!(img.as_u8().unwrap(), [255, 0, 0, 0, 0, 255]);
    let bitmap = Decode::new(b"P1\n3 2\n010\n111\n").run().unwrap();
    assert_eq!((bitmap.bits(), bitmap.as_u8().unwrap()), (1, &[1, 0, 1, 0, 0, 0][..]));
    let packed = Decode::new(b"P4\n3 1\n\xA0").run().unwrap();
    assert_eq!(packed.as_u8().unwrap(), [0, 1, 0]);
    let scaled = Decode::new(b"P2\n2 1\n100\n0 100\n").run().unwrap();
    assert_eq!((scaled.bits(), scaled.as_u8().unwrap()), (7, &[0, 127][..]));
    let pam = b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 2\nMAXVAL 255\nTUPLTYPE GRAYSCALE_ALPHA\nENDHDR\n\x10\x20";
    let pam = Decode::new(pam).run().unwrap();
    assert_eq!(
        (pam.color(), pam.as_u8().unwrap()),
        (ColorType::GrayAlpha, &[0x10, 0x20][..])
    );
    Decode::new(b"P2\n1 1\n10\n11\n").run().unwrap_err();
    Decode::new(b"PF\n1 1\n-1\n\0\0\0\0").run().unwrap_err();
}

#[test]
fn bmp_orientation_and_rle() {
    let img = image(5, 4, 8, ColorType::Rgb, 3);
    let mut bytes = img.encode(Encode::Bmp).unwrap();
    // flip to a top-down file: negative height, rows reversed
    let stride = (5 * 24usize).div_ceil(32) * 4;
    let offset = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let rows: Vec<Vec<u8>> = bytes[offset..].chunks(stride).map(<[u8]>::to_vec).collect();
    for (i, row) in rows.iter().rev().enumerate() {
        bytes[offset + i * stride..][..stride].copy_from_slice(row);
    }
    bytes[22..26].copy_from_slice(&(-4i32).to_le_bytes());
    assert_eq!(Decode::new(&bytes).run().unwrap(), img);

    // 4x2 RLE8 with a palette of four grays: encoded run, absolute run, end of line, end of bitmap
    let mut rle = b"BM".to_vec();
    let palette: Vec<u8> = (0..256u32).flat_map(|i| [i as u8, i as u8, i as u8, 0]).collect();
    let data = [4, 10, 0, 0, 0, 3, 20, 21, 22, 0, 0, 1];
    let offset = 14 + 40 + palette.len();
    rle.extend_from_slice(&((offset + data.len()) as u32).to_le_bytes());
    rle.extend_from_slice(&[0; 4]);
    rle.extend_from_slice(&(offset as u32).to_le_bytes());
    rle.extend_from_slice(&40u32.to_le_bytes());
    rle.extend_from_slice(&4i32.to_le_bytes());
    rle.extend_from_slice(&2i32.to_le_bytes());
    rle.extend_from_slice(&[1, 0, 8, 0, 1, 0, 0, 0]);
    rle.extend_from_slice(&(data.len() as u32).to_le_bytes());
    rle.extend_from_slice(&[0; 8]);
    rle.extend_from_slice(&256u32.to_le_bytes());
    rle.extend_from_slice(&[0; 4]);
    rle.extend_from_slice(&palette);
    rle.extend_from_slice(&data);
    let img = Decode::new(&rle).run().unwrap();
    // the first stored row is the bottom one
    assert_eq!(img.as_u8().unwrap(), [20, 21, 22, 0, 10, 10, 10, 10]);
}

#[test]
fn tga_origins_and_rle() {
    let mut tga = vec![0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 24, 0x20];
    tga.extend_from_slice(&[0x81, 1, 2, 3]);
    let img = Decode::new(&tga).format(Format::Tga).run().unwrap();
    assert_eq!(img.as_u8().unwrap(), [3, 2, 1, 3, 2, 1]);
    let mut right_to_left = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 24, 0x30];
    right_to_left.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
    let img = Decode::new(&right_to_left).format(Format::Tga).run().unwrap();
    assert_eq!(img.as_u8().unwrap(), [6, 5, 4, 3, 2, 1]);
}

#[cfg(feature = "png")]
#[test]
fn deep_pnm_matches_png() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(pgm) = std::fs::read(dir.join("pnm/src00-64x48-pgm-16bit.pgm")) else {
        return;
    };
    let png = std::fs::read(dir.join("png/src00-64x48-gray16.png")).unwrap();
    let (pgm, png) = (Decode::new(&pgm).run().unwrap(), Decode::new(&png).run().unwrap());
    assert_eq!((pgm.bits(), pgm.color()), (16, ColorType::Gray));
    assert_eq!(pgm, png);
}

#[cfg(feature = "png")]
#[test]
fn dpx_matches_the_source_photo() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(png) = std::fs::read(dir.join("png/src00-61x37-rgb.png")) else {
        return;
    };
    let source = Decode::new(&png).run().unwrap();
    for file in ["dpx/src00-61x37-rgb10.dpx", "dpx/src00-61x37-rgb10-ffmpeg.dpx"] {
        let dpx = Decode::new(&std::fs::read(dir.join(file)).unwrap()).run().unwrap();
        assert_eq!((dpx.bits(), dpx.width(), dpx.height()), (10, 61, 37), "{file}");
        // the writers scale 8 to 10 bits by truncation or by bit replication
        let worst = source
            .samples_u16()
            .iter()
            .zip(dpx.samples_u16())
            .map(|(&v, d)| (i32::from(d) - i32::from(v) * 1023 / 255).abs())
            .max()
            .unwrap();
        assert!(worst <= 4, "{file}: off by {worst}");
    }
}

fn four_cc_dds(four_cc: [u8; 4], width: u32, height: u32, blocks: &[u8]) -> Vec<u8> {
    let mut dds = image(1, 1, 8, ColorType::Gray, 1).encode(Encode::Dds).unwrap();
    dds.truncate(128);
    dds[12..16].copy_from_slice(&height.to_le_bytes());
    dds[16..20].copy_from_slice(&width.to_le_bytes());
    dds[80..84].copy_from_slice(&4u32.to_le_bytes());
    dds[84..88].copy_from_slice(&four_cc);
    dds.extend_from_slice(blocks);
    dds
}

#[test]
fn dds_block_compression() {
    // BC4 with a0 > a1: index 0 is a0, 1 is a1, 2 is (6 a0 + a1) / 7; indices are 3 bits each, least significant first
    let mut block = vec![255, 0, 0, 0, 0, 0, 0, 0];
    let indices: Vec<u64> = (0..16).map(|i| [0, 1, 2, 7][i % 4]).collect();
    let packed = indices.iter().enumerate().fold(0u64, |a, (i, &v)| a | (v << (3 * i)));
    block[2..8].copy_from_slice(&packed.to_le_bytes()[..6]);
    let img = Decode::new(&four_cc_dds(*b"ATI1", 4, 4, &block)).run().unwrap();
    assert_eq!(&img.as_u8().unwrap()[..4], &[255, 0, 218, 36]);
    // the six-value palette ends with 0 and 255
    block[0] = 0;
    block[1] = 255;
    let img = Decode::new(&four_cc_dds(*b"ATI1", 4, 4, &block)).run().unwrap();
    assert_eq!(&img.as_u8().unwrap()[..4], &[0, 255, 51, 255]);
    let bc5 = [block.clone(), vec![9; 8]].concat();
    let img = Decode::new(&four_cc_dds(*b"ATI2", 4, 4, &bc5)).run().unwrap();
    assert_eq!(
        (img.color(), &img.as_u8().unwrap()[..6]),
        (ColorType::Rgb, &[0, 9, 0, 255, 9, 0][..])
    );
    // BC1 with c0 <= c1 and index 3 is transparent
    let bc1 = [0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
    let img = Decode::new(&four_cc_dds(*b"DXT1", 4, 4, &bc1)).run().unwrap();
    assert_eq!((img.color(), img.as_u8().unwrap()[3]), (ColorType::Rgba, 0));
    Decode::new(&four_cc_dds(*b"DXT5", 8, 8, &[0; 16])).run().unwrap_err();
}

fn psd(channels: u16, width: u32, height: u32, depth: u16, mode: u16, compression: u16, data: &[u8]) -> Vec<u8> {
    let mut out = b"8BPS".to_vec();
    out.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&channels.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&depth.to_be_bytes());
    out.extend_from_slice(&mode.to_be_bytes());
    out.extend_from_slice(&[0; 12]);
    out.extend_from_slice(&compression.to_be_bytes());
    out.extend_from_slice(data);
    out
}

#[test]
fn psd_depths_modes_and_compression() {
    let gray16 = Decode::new(&psd(1, 2, 1, 16, 1, 0, &[0x12, 0x34, 0xFF, 0xFF]))
        .run()
        .unwrap();
    assert_eq!((gray16.bits(), gray16.as_u16().unwrap()), (16, &[0x1234, 0xFFFF][..]));
    // CMYK is stored inverted: all channels 255 is white, K = 0 is black
    let cmyk = Decode::new(&psd(4, 2, 1, 8, 4, 0, &[255, 255, 255, 255, 255, 255, 255, 255]))
        .run()
        .unwrap();
    assert_eq!(cmyk.as_u8().unwrap(), [255, 255, 255, 255, 255, 255]);
    let black = Decode::new(&psd(4, 1, 1, 8, 4, 0, &[255, 255, 255, 0])).run().unwrap();
    assert_eq!(black.as_u8().unwrap(), [0, 0, 0]);
    // PackBits: 1x2 RGBA rows, each row one repeat packet; row counts come first
    let rle = [
        0, 2, 0, 2, 0, 2, 0, 2, 0, 2, 0, 2, 0, 2, 0, 2, 0xFF, 10, 0xFF, 20, 0xFF, 30, 0xFF, 40, 0xFF, 50, 0xFF, 60,
        0xFF, 70, 0xFF, 80,
    ];
    let img = Decode::new(&psd(4, 1, 2, 8, 3, 1, &rle)).run().unwrap();
    assert_eq!(
        (img.color(), img.as_u8().unwrap()),
        (ColorType::Rgba, &[10, 30, 50, 70, 20, 40, 60, 80][..])
    );
    Decode::new(&psd(3, 1, 1, 8, 3, 2, &[0; 8])).run().unwrap_err();
}

#[test]
fn damaged_input_is_an_error_not_a_panic() {
    let img = image(13, 6, 8, ColorType::Gray, 11);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut samples: Vec<(Format, Vec<u8>)> = [
        Encode::Qoi,
        Encode::Farbfeld,
        Encode::Pnm,
        Encode::Bmp,
        Encode::Tga,
        Encode::Gif,
    ]
    .into_iter()
    .map(|how| (how.format(), img.encode(how).unwrap()))
    .collect();
    for file in [
        "bmp/src00-64x48-rgb-rle8.bmp",
        "tga/src00-64x48-rgb-rle.tga",
        "pnm/src00-64x48-ppm-ascii.ppm",
    ] {
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            samples.push((Format::detect(&bytes).unwrap(), bytes));
        }
    }
    for (format, bytes) in samples {
        for cut in 0..bytes.len().min(400) {
            let result = Decode::new(&bytes[..cut]).format(format).run();
            assert!(
                !matches!(result, Err(imgalifier::Error::Panic { .. })),
                "{format:?} cut at {cut}"
            );
        }
        for at in 0..bytes.len().min(300) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            let result = Decode::new(&damaged).format(format).run();
            assert!(
                !matches!(result, Err(imgalifier::Error::Panic { .. })),
                "{format:?} flip at {at}"
            );
        }
    }
}

#[test]
fn fuzz_regressions_never_panic_in_the_simple_codecs() {
    use Format::{
        Avs, Bmp, Dds, Dpx, Farbfeld, Fits, Gif, Hdr, Icns, Ico, Miff, Pcx, Pgx, Pnm, Psd, Qoi, Sgi, Sun, Tga, Wbmp,
        Xbm, Xpm, Xwd,
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/regressions");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let data = std::fs::read(&path).unwrap();
        for bytes in [&data[..], &data[data.len().min(1)..]] {
            for format in [
                Qoi, Farbfeld, Pnm, Bmp, Tga, Gif, Ico, Pcx, Sgi, Sun, Wbmp, Xbm, Xpm, Xwd, Miff, Icns, Pgx, Hdr, Fits,
                Dpx, Dds, Psd, Avs,
            ] {
                let result = Decode::new(bytes).format(format).run();
                assert!(
                    !matches!(result, Err(imgalifier::Error::Panic { .. })),
                    "{path:?} as {format:?}"
                );
            }
        }
    }
}

#[test]
fn xpm_transparency_names_and_wide_colors() {
    let rgba: Vec<u8> = (0..16u32)
        .flat_map(|i| [i as u8 * 10, 5, 9, if i % 4 == 0 { 0 } else { 255 }])
        .collect();
    let mut expected = rgba.clone();
    for p in expected.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] == 0) {
        p[..3].fill(0);
    }
    let img = Image::from_u8(4, 4, ColorType::Rgba, rgba).unwrap();
    assert_eq!(round_trip(Encode::Xpm, &img).as_u8().unwrap(), expected);
    let many = image(90, 80, 8, ColorType::Rgb, 5);
    assert_eq!(round_trip(Encode::Xpm, &many), many, "two characters per pixel");
    image(4, 4, 8, ColorType::Rgba, 3).encode(Encode::Xpm).unwrap_err();
    let text =
        b"/* XPM */\nstatic char *x[] = {\n\"2 1 2 1\",\n\"a c black\",\n\"b c #FFFF00000000 s sym\",\n\"ab\"\n};\n";
    let decoded = Decode::new(text).run().unwrap();
    assert_eq!(decoded.as_u8().unwrap(), [0, 0, 0, 255, 0, 0]);
    Decode::new(b"/* XPM */\n\"2 1 1 1\",\n\"a c nosuchcolour\",\n\"aa\"")
        .run()
        .unwrap_err();
}

#[test]
fn xwd_masks_and_colormaps() {
    fn dump(w: u32, bpp: u32, class: u32, masks: [u32; 3], colors: &[[u16; 3]], data: &[u8]) -> Vec<u8> {
        let stride = (w * bpp).div_ceil(32) * 4;
        let fields: [u32; 25] = [
            100,
            7,
            2,
            bpp,
            w,
            1,
            0,
            0,
            8,
            0,
            32,
            bpp,
            stride,
            class,
            masks[0],
            masks[1],
            masks[2],
            8,
            colors.len() as u32,
            colors.len() as u32,
            w,
            1,
            0,
            0,
            0,
        ];
        let mut out: Vec<u8> = fields.iter().flat_map(|f| f.to_be_bytes()).collect();
        for (i, c) in colors.iter().enumerate() {
            out.extend_from_slice(&(i as u32).to_be_bytes());
            for v in c {
                out.extend_from_slice(&v.to_be_bytes());
            }
            out.extend_from_slice(&[7, 0]);
        }
        let mut row = data.to_vec();
        row.resize(stride as usize, 0);
        out.extend(row);
        out
    }
    let rgb565 = dump(2, 16, 4, [0xF800, 0x07E0, 0x001F], &[], &[0x1F, 0x00, 0xE0, 0x07]);
    assert_eq!(
        Decode::new(&rgb565).run().unwrap().as_u8().unwrap(),
        [0, 0, 255, 0, 255, 0]
    );
    let palette = dump(3, 8, 3, [0; 3], &[[0, 0, 0], [65535, 0, 0], [0, 0, 65535]], &[2, 1, 0]);
    assert_eq!(
        Decode::new(&palette).run().unwrap().as_u8().unwrap(),
        [0, 0, 255, 255, 0, 0, 0, 0, 0]
    );
    let gray = dump(2, 8, 3, [0; 3], &[[0, 0, 0], [65535, 65535, 65535]], &[1, 0]);
    let decoded = Decode::new(&gray).run().unwrap();
    assert_eq!((decoded.channels(), decoded.as_u8().unwrap()), (1, &[255u8, 0][..]));
}

#[test]
fn radiance_hdr_orientation_runs_and_exponents() {
    let mut file = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n+Y 2 -X 3\n".to_vec();
    // first stored row (the bottom one): 128 -> 0.5 with exponent 128, an old-style run of two copies of it
    file.extend_from_slice(&[128, 0, 64, 128, 1, 1, 1, 2]);
    // second stored row: exponent 0 is black, then full white, then half grey
    file.extend_from_slice(&[9, 9, 9, 0, 128, 128, 128, 129, 64, 64, 64, 129]);
    let image = Decode::new(&file).run().unwrap();
    assert_eq!((image.width(), image.height(), image.bits()), (3, 2, 16));
    let samples = image.as_u16().unwrap();
    // +Y flips the rows and -X mirrors each one: the first output row is the second stored row, reversed
    assert_eq!(&samples[..9], &[32768, 32768, 32768, 65535, 65535, 65535, 0, 0, 0]);
    assert_eq!(&samples[9..12], &[32768, 0, 16384]);
    assert_eq!(&samples[12..18], &[32768, 0, 16384, 32768, 0, 16384]);
}

#[test]
fn exr_compression_modes_agree() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/exr");
    let load = |name: &str| Decode::new(&std::fs::read(dir.join(name)).unwrap()).run().unwrap();
    let plain = load("src00-64x48-half-rgb-none.exr");
    assert_eq!(plain, load("src00-64x48-half-rgb-zip1.exr"));
    assert_eq!(plain, load("src00-64x48-half-rgb.exr"));
    assert_eq!(
        (plain.width(), plain.height(), plain.bits(), plain.channels()),
        (64, 48, 16, 3)
    );
}

#[test]
fn miff_reads_uncompressed_direct_class_only() {
    fn file(extra: &str, data: &[u8]) -> Vec<u8> {
        let mut out = format!(
            "id=ImageMagick version=1.0\nclass=DirectClass colors=0 {extra}\nnumber-channels=1\ncolumns=2 rows=1 depth=16\n{{ a comment: with colon }}\n:\x1a"
        )
        .into_bytes();
        out.extend_from_slice(data);
        out
    }
    let image = Decode::new(&file("", &[0x12, 0x34, 0xFF, 0xFF])).run().unwrap();
    assert_eq!((image.width(), image.bits(), image.channels()), (2, 16, 1));
    assert_eq!(image.pixels(), &imgalifier::Pixels::U16(vec![0x1234, 0xFFFF]));
    assert!(matches!(
        Decode::new(&file("compression=Zip", &[0; 4])).run(),
        Err(imgalifier::Error::Unsupported { .. })
    ));
    assert!(matches!(
        Decode::new(&file("", &[0; 3])).run(),
        Err(imgalifier::Error::Corrupt { .. })
    ));
}

#[test]
fn icns_reads_the_largest_png_and_refuses_legacy_icons() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/icns/src00-61x37-rgb.icns");
    let bytes = std::fs::read(corpus).unwrap();
    let image = Decode::new(&bytes).run().unwrap();
    assert_eq!((image.width(), image.height()), (61, 37));
    let legacy = [
        b"icns".as_slice(),
        &32_u32.to_be_bytes(),
        b"is32",
        &24_u32.to_be_bytes(),
        &[0; 16],
    ]
    .concat();
    assert!(matches!(
        Decode::new(&legacy).run(),
        Err(imgalifier::Error::Unsupported { .. })
    ));
}

#[test]
fn icns_encoder_writes_one_square_icon() {
    let image = Image::from_u8(16, 16, ColorType::Rgba, vec![7; 16 * 16 * 4]).unwrap();
    let bytes = image.encode(Encode::Icns).unwrap();
    assert_eq!(&bytes[8..12], b"icp4");
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    let wide = Image::from_u8(16, 8, ColorType::Gray, vec![0; 16 * 8]).unwrap();
    wide.encode(Encode::Icns).unwrap_err();
}

#[test]
fn pgx_reads_both_byte_orders_and_refuses_signed_samples() {
    let big = Decode::new(b"PG ML + 12 2 1\n\x0f\xff\x01\x02").run().unwrap();
    assert_eq!(
        (big.bits(), big.pixels()),
        (12, &imgalifier::Pixels::U16(vec![0x0fff, 0x0102]))
    );
    let little = Decode::new(b"PG LM + 16 1 1\r\n\x02\x01").run().unwrap();
    assert_eq!(little.pixels(), &imgalifier::Pixels::U16(vec![0x0102]));
    assert!(matches!(
        Decode::new(b"PG ML - 8 1 1\n\x00").run(),
        Err(imgalifier::Error::Unsupported { .. })
    ));
    assert!(matches!(
        Decode::new(b"PG ML + 12 1 1\n\x20\x00").run(),
        Err(imgalifier::Error::Corrupt { .. })
    ));
}

#[test]
fn radiance_hdr_encoder_round_trips_within_rgbe_precision() {
    for width in [3u32, 8, 40, 300] {
        let height = 5;
        let samples: Vec<u16> = (0..width * height * 3)
            .map(|i| match (i / 3) % 50 {
                0..=20 => 40000,
                _ => ((i * 977) % 65536) as u16,
            })
            .collect();
        let image = Image::from_u16(width, height, 16, ColorType::Rgb, samples.clone()).unwrap();
        let bytes = image.encode(Encode::Hdr).unwrap();
        assert!(bytes.starts_with(b"#?RADIANCE"));
        let back = Decode::new(&bytes).run().unwrap();
        assert_eq!((back.width(), back.height()), (width, height));
        for (a, b) in samples.iter().zip(back.as_u16().unwrap()) {
            // the mantissa is shared by the three channels, so small ones lose more than 1/256 of themselves
            assert!(a.abs_diff(*b) <= 65535 / 128 + 1, "{a} vs {b} at width {width}");
        }
    }
}

#[test]
fn radiance_hdr_encoder_handles_black_and_gray() {
    let image = Image::from_u8(9, 1, ColorType::Gray, vec![0, 0, 0, 0, 0, 255, 255, 255, 255]).unwrap();
    let back = Decode::new(&image.encode(Encode::Hdr).unwrap()).run().unwrap();
    let samples = back.as_u16().unwrap();
    assert_eq!(&samples[..3], &[0, 0, 0]);
    assert!(samples[15..18].iter().all(|&s| s >= 65535 - 300));
}

#[test]
fn dds_bc7_matches_pillow() {
    let img = Decode::new(include_bytes!("data/bc7.dds")).run().unwrap();
    let expected = include_bytes!("data/bc7.rgba");
    assert_eq!((img.width(), img.height(), img.color()), (64, 128, ColorType::Rgba));
    let got = img.as_u8().unwrap();
    for (i, (g, e)) in got.chunks(4).zip(expected.chunks(4)).enumerate() {
        let block = (i / 64 / 4) * 16 + (i % 64) / 4;
        assert_eq!(g, e, "pixel {i} in block {block} (mode {})", block / 64);
    }
}

fn bc6h_mismatches(dds: &[u8], expected: &[u8]) -> Vec<usize> {
    let img = Decode::new(dds).run().unwrap();
    assert_eq!(
        (img.width(), img.height(), img.color(), img.bits()),
        (64, 224, ColorType::Rgb, 16)
    );
    let Pixels::U16(got) = img.pixels() else {
        panic!("not 16-bit")
    };
    let mut bad = vec![0; 14];
    for (i, (g, e)) in got.chunks(3).zip(expected.chunks(3)).enumerate() {
        let block = (i / 64 / 4) * 16 + (i % 64) / 4;
        let ours = [0, 1, 2].map(|c| (u32::from(g[c]) * 255 / 65535) as i32);
        if (0..3).any(|c| (ours[c] - i32::from(e[c])).abs() > 1) {
            bad[block / 64] += 1;
        }
    }
    bad
}

#[test]
fn dds_bc6h_matches_pillow() {
    let bad = bc6h_mismatches(include_bytes!("data/bc6h.dds"), include_bytes!("data/bc6h.rgb"));
    assert_eq!(bad, vec![0; 14], "mismatching pixels per mode");
}

#[test]
fn dds_bc6h_signed_matches_pillow() {
    let bad = bc6h_mismatches(
        include_bytes!("data/bc6h_signed.dds"),
        include_bytes!("data/bc6h_signed.rgb"),
    );
    assert_eq!(bad, vec![0; 14], "mismatching pixels per mode");
}

#[test]
fn exr_compressions_match_oiiotool() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/exr");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if name.ends_with(".ref.exr") {
            continue;
        }
        let reference = dir.join(name.replace(".exr", ".ref.exr"));
        let ours = Decode::new(&std::fs::read(&path).unwrap())
            .run()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let expected = Decode::new(&std::fs::read(reference).unwrap()).run().unwrap();
        assert_eq!(ours, expected, "{name}");
        checked += 1;
    }
    assert!(checked >= 15, "only {checked} fixtures");
}

#[test]
fn exr_encoder_round_trips() {
    for (color, w, h) in [
        (ColorType::Gray, 5, 3),
        (ColorType::GrayAlpha, 17, 20),
        (ColorType::Rgb, 33, 40),
        (ColorType::Rgba, 7, 1),
    ] {
        let n = w * h * color.channels();
        let data: Vec<u16> = (0..n).map(|i| ((i * 2654435761usize) >> 7) as u16).collect();
        let image = Image::from_u16(w as u32, h as u32, 16, color, data).unwrap();
        let bytes = image.encode(Encode::Exr).unwrap();
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{color:?}");
    }
}

#[test]
fn psd_zip_matches_raw() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    for name in ["gray8", "gray16", "rgb8", "rgb16"] {
        let read = |tag: &str| std::fs::read(dir.join(format!("psd_{name}_{tag}.psd"))).unwrap();
        let raw = Decode::new(&read("raw")).run().unwrap();
        assert_eq!(Decode::new(&read("zip")).run().unwrap(), raw, "{name} zip");
        assert_eq!(
            Decode::new(&read("zippred")).run().unwrap(),
            raw,
            "{name} zip with prediction"
        );
    }
}

#[test]
fn psd_encoder_round_trips_and_imagemagick_reads_it() {
    let mut images = Vec::new();
    for (color, channels) in [
        (ColorType::Gray, 1usize),
        (ColorType::GrayAlpha, 2),
        (ColorType::Rgb, 3),
        (ColorType::Rgba, 4),
    ] {
        let (w, h) = (45u32, 31u32);
        let data: Vec<u8> = (0..w as usize * h as usize * channels)
            .map(|i| if i % 17 < 6 { 9 } else { (i * 7 % 251) as u8 })
            .collect();
        images.push(Image::from_u8(w, h, color, data).unwrap());
        let wide: Vec<u16> = (0..w as usize * h as usize * channels)
            .map(|i| (i * 977 % 65521) as u16)
            .collect();
        images.push(Image::from_u16(w, h, 16, color, wide).unwrap());
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/psd_enc");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, image) in images.iter().enumerate() {
        let bytes = image.encode(Encode::Psd).unwrap();
        assert_eq!(&Decode::new(&bytes).run().unwrap(), image, "image {n}");
        if image.color() == ColorType::Rgba || image.color() == ColorType::GrayAlpha {
            continue;
        }
        let (src, png) = (dir.join(format!("{n}.psd")), dir.join(format!("{n}.pnm")));
        std::fs::write(&src, &bytes).unwrap();
        let Ok(out) = std::process::Command::new("convert").arg(&src).arg(&png).output() else {
            continue;
        };
        assert!(
            out.status.success(),
            "image {n}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn bc_test_image(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..channels {
                let v = ((x * 5 + y * 3 + c as u32 * 40) % 256) as u8;
                data.push(if x % 9 == 4 && y % 7 < 3 { 255 - v } else { v });
            }
        }
    }
    Image::from_u8(w, h, color, data).unwrap()
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn dds_block_encoders_round_trip_with_good_quality() {
    use imgalifier::BlockFormat;
    for (format, color, min_psnr) in [
        (BlockFormat::Bc1, ColorType::Rgb, 22.0),
        (BlockFormat::Bc1, ColorType::Gray, 30.0),
        (BlockFormat::Bc3, ColorType::Rgba, 22.0),
        (BlockFormat::Bc4, ColorType::Gray, 32.0),
        (BlockFormat::Bc5, ColorType::GrayAlpha, 32.0),
    ] {
        for (w, h) in [(64, 48), (37, 23), (3, 2)] {
            let image = bc_test_image(w, h, color);
            let bytes = image.encode(Encode::DdsBlock { format }).unwrap();
            let back = Decode::new(&bytes).run().unwrap();
            assert_eq!((back.width(), back.height()), (w, h));
            let (a, b) = (image.to_color(ColorType::Rgba), back.to_color(ColorType::Rgba));
            let channels: &[usize] = match format {
                BlockFormat::Bc4 => &[0],
                BlockFormat::Bc5 => &[0, 1],
                BlockFormat::Bc1 => &[0, 1, 2],
                BlockFormat::Bc3 => &[0, 1, 2, 3],
            };
            for &c in channels {
                let pick = |img: &Image| img.as_u8().unwrap().chunks(4).map(|p| p[c]).collect::<Vec<u8>>();
                let db = psnr(&pick(&a), &pick(&b));
                assert!(
                    db > min_psnr || (w == 3 && db > 20.0),
                    "{format:?} {color:?} {w}x{h} channel {c}: {db:.1} dB"
                );
            }
        }
    }
}

#[test]
fn bc1_punch_through_alpha_survives() {
    let mut data = Vec::new();
    for y in 0..8u32 {
        for x in 0..8u32 {
            data.extend_from_slice(&[
                (x * 30) as u8,
                (y * 30) as u8,
                90,
                if (x + y) % 3 == 0 { 0 } else { 255 },
            ]);
        }
    }
    let image = Image::from_u8(8, 8, ColorType::Rgba, data).unwrap();
    let bytes = image
        .encode(Encode::DdsBlock {
            format: imgalifier::BlockFormat::Bc1,
        })
        .unwrap();
    let back = Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgba);
    for (a, b) in image.as_u8().unwrap().chunks(4).zip(back.as_u8().unwrap().chunks(4)) {
        assert_eq!(a[3], b[3]);
    }
}

#[test]
fn pillow_reads_the_block_compressed_files() {
    use imgalifier::BlockFormat;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/dds_enc");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, (format, color)) in [
        (BlockFormat::Bc1, ColorType::Rgb),
        (BlockFormat::Bc3, ColorType::Rgba),
        (BlockFormat::Bc4, ColorType::Gray),
        (BlockFormat::Bc5, ColorType::Rgb),
    ]
    .into_iter()
    .enumerate()
    {
        let image = bc_test_image(41, 27, color);
        let (src, raw) = (dir.join(format!("{n}.dds")), dir.join(format!("{n}.rgba")));
        let bytes = image.encode(Encode::DdsBlock { format }).unwrap();
        std::fs::write(&src, &bytes).unwrap();
        let script = "import sys\nfrom PIL import Image\nopen(sys.argv[2], 'wb').write(Image.open(sys.argv[1]).convert('RGBA').tobytes())";
        let Ok(out) = std::process::Command::new("python3")
            .args(["-I", "-c", script])
            .arg(&src)
            .arg(&raw)
            .output()
        else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let ours = Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgba);
        let theirs = std::fs::read(&raw).unwrap();
        let diff = ours
            .as_u8()
            .unwrap()
            .iter()
            .zip(&theirs)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(diff <= 1, "{format:?}: Pillow differs by {diff}");
    }
}

#[test]
fn cineon_corpus_matches_imagemagick() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/cineon");
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let mut checked = 0;
    for entry in entries {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        let image = Decode::new(&bytes).run().unwrap();
        let Ok(out) = std::process::Command::new("magick")
            .arg(&path)
            .args(["-set", "colorspace", "sRGB", "-depth", "16", "-endian", "MSB", "rgb:-"])
            .output()
        else {
            return;
        };
        let max = (1u32 << image.bits()) - 1;
        let ours: Vec<u16> = image
            .samples_u16()
            .iter()
            .map(|&v| (u32::from(v) * 65535 / max) as u16)
            .collect();
        let theirs: Vec<u16> = out.stdout.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        assert_eq!(ours.len(), theirs.len(), "{path:?}");
        let worst = ours.iter().zip(&theirs).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
        assert!(worst <= 1, "{path:?}: {worst}");
        checked += 1;
    }
    assert!(checked >= 12);
}

#[test]
fn cineon_encoder_round_trips_and_imagemagick_reads_it() {
    for (bits, color) in [
        (8u8, ColorType::Rgb),
        (10, ColorType::Rgb),
        (16, ColorType::Rgb),
        (8, ColorType::Gray),
        (10, ColorType::Gray),
    ] {
        let (w, h) = (13u32, 7u32);
        let channels = color.channels();
        let max = (1u32 << bits) - 1;
        let samples: Vec<u16> = (0..w as usize * h as usize * channels)
            .map(|i| ((i as u32 * 37) % (max + 1)) as u16)
            .collect();
        let image = Image::from_samples(w, h, bits, color, samples).unwrap();
        let bytes = image.encode(Encode::Cineon).unwrap();
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{bits} {color:?}");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/cin_enc");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{bits}-{channels}.cin"));
        std::fs::write(&path, &bytes).unwrap();
        if channels == 1 {
            continue;
        }
        let Ok(out) = std::process::Command::new("magick")
            .arg(&path)
            .args(["-set", "colorspace", "sRGB", "-depth", "16", "-endian", "MSB", "rgb:-"])
            .output()
        else {
            return;
        };
        assert!(out.status.success());
        let theirs: Vec<u16> = out.stdout.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        let expected: Vec<u16> = image
            .samples_u16()
            .chunks(channels)
            .flat_map(|p| (0..3).map(move |c| p[if channels == 1 { 0 } else { c }]))
            .map(|v| (u32::from(v) * 65535 / max) as u16)
            .collect();
        assert_eq!(theirs.len(), expected.len());
        let worst = theirs
            .iter()
            .zip(&expected)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(worst <= 1, "{bits} {color:?}: ImageMagick differs by {worst}");
    }
}

#[test]
fn mtv_round_trips_and_matches_imagemagick() {
    let image = Image::from_u8(5, 3, ColorType::Rgb, (0..45).map(|v| v * 5).collect()).unwrap();
    let bytes = image.encode(Encode::Mtv).unwrap();
    assert_eq!(imgalifier::Format::detect(&bytes), Some(imgalifier::Format::Mtv));
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    let rgba = Image::from_u8(2, 2, ColorType::Rgba, vec![9; 16]).unwrap();
    assert_eq!(
        Decode::new(&rgba.encode(Encode::Mtv).unwrap())
            .run()
            .unwrap()
            .channels(),
        3
    );
    Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/enc.mtv");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    if let Ok(out) = std::process::Command::new("magick").arg(&path).arg("rgb:-").output() {
        assert_eq!(out.stdout, image.as_u8().unwrap());
    }
}

#[test]
fn dcx_pages_round_trip_and_imagemagick_reads_them() {
    let pages = [
        Image::from_u8(7, 5, ColorType::Rgb, (0..105).map(|v| (v * 3) as u8).collect()).unwrap(),
        Image::from_u8(9, 4, ColorType::Gray, (0..36).map(|v| (v * 7) as u8).collect()).unwrap(),
        Image::from_u8(3, 3, ColorType::Rgb, vec![200; 27]).unwrap(),
    ];
    let frames: Vec<imgalifier::Frame> = pages
        .iter()
        .map(|p| imgalifier::Frame {
            image: p.clone(),
            delay_ms: 0,
        })
        .collect();
    let bytes = imgalifier::encode_frames(&frames, Encode::Dcx, 0).unwrap();
    assert_eq!(imgalifier::Format::detect(&bytes), Some(imgalifier::Format::Dcx));
    let back = Decode::new(&bytes).frames().unwrap();
    assert_eq!(back.len(), 3);
    for (a, b) in pages.iter().zip(&back) {
        assert_eq!(&a.to_color(ColorType::Rgb), &b.image.to_color(ColorType::Rgb));
    }
    assert_eq!(Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgb), pages[0]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/enc.dcx");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    if let Ok(out) = std::process::Command::new("magick")
        .args(["identify", "-format", "%wx%h "])
        .arg(&path)
        .output()
    {
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "7x5 9x4 3x3");
    }
    let mut damaged = bytes;
    damaged[4] = 0xFF;
    let _ = Decode::new(&damaged).frames();
    let single = pages[0].encode(Encode::Dcx).unwrap();
    assert_eq!(Decode::new(&single).frames().unwrap().len(), 1);
}

#[cfg(all(feature = "png", feature = "jpeg"))]
#[test]
fn bmp_with_embedded_png_and_jpeg() {
    let img = image(13, 9, 8, ColorType::Rgb, 5);
    for (code, format) in [(5u32, Encode::Png), (4, Encode::JPEG_DEFAULT)] {
        let payload = img.encode(format).unwrap();
        let mut bmp = b"BM".to_vec();
        bmp.extend_from_slice(&(54 + payload.len() as u32).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&13i32.to_le_bytes());
        bmp.extend_from_slice(&9i32.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&0u16.to_le_bytes());
        bmp.extend_from_slice(&code.to_le_bytes());
        bmp.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bmp.extend_from_slice(&[0; 16]);
        bmp.extend_from_slice(&payload);
        let direct = Decode::new(&payload).run().unwrap();
        assert_eq!(Decode::new(&bmp).run().unwrap(), direct, "compression {code}");
        bmp.truncate(60);
        Decode::new(&bmp).run().unwrap_err();
    }
}

#[test]
fn viff_round_trips_and_matches_imagemagick() {
    for color in [ColorType::Gray, ColorType::Rgb, ColorType::Rgba] {
        let n = 7 * 5 * color.channels();
        let image = Image::from_u8(7, 5, color, (0..n).map(|v| (v * 11) as u8).collect()).unwrap();
        let bytes = image.encode(Encode::Viff).unwrap();
        assert_eq!(imgalifier::Format::detect(&bytes), Some(imgalifier::Format::Viff));
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{color:?}");
        Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tmp/enc_{color:?}.xv"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let wanted = match color {
            ColorType::Gray => "gray:-",
            ColorType::Rgb => "rgb:-",
            _ => "rgba:-",
        };
        if let Ok(out) = std::process::Command::new("magick")
            .arg(&path)
            .args(["-depth", "8", wanted])
            .output()
        {
            assert_eq!(out.stdout, image.as_u8().unwrap(), "{color:?}");
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let source = Decode::new(&std::fs::read(dir.join("png/src00-61x37-rgb.png")).unwrap())
        .run()
        .unwrap();
    let rgb = Decode::new(&std::fs::read(dir.join("viff/src00-61x37-rgb.xv")).unwrap())
        .run()
        .unwrap();
    assert_eq!(rgb, source);
}

#[test]
fn viff_colour_map_matches_imagemagick() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/viff/src00-61x37-palette.xv");
    let ours = Decode::new(&std::fs::read(&path).unwrap()).run().unwrap();
    if let Ok(out) = std::process::Command::new("magick")
        .arg(&path)
        .args(["-depth", "8", "rgb:-"])
        .output()
    {
        assert_eq!(out.stdout, ours.as_u8().unwrap());
    }
}

#[test]
fn hrz_round_trips_and_matches_imagemagick() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(root.join("tests/data/rgb-256x240.hrz")).unwrap();
    assert_eq!(imgalifier::Format::detect(&bytes), Some(imgalifier::Format::Hrz));
    let image = Decode::new(&bytes).run().unwrap();
    assert_eq!(
        (image.width(), image.height(), image.color()),
        (256, 240, ColorType::Rgb)
    );
    assert_eq!(image.encode(Encode::Hrz).unwrap(), bytes);
    if let Ok(out) = std::process::Command::new("magick")
        .arg(root.join("tests/data/rgb-256x240.hrz"))
        .args(["-depth", "8", "rgb:-"])
        .output()
    {
        assert_eq!(out.stdout, image.as_u8().unwrap());
    }
    Decode::new(&bytes[1..])
        .format(imgalifier::Format::Hrz)
        .run()
        .unwrap_err();
    Image::from_u8(4, 4, ColorType::Rgb, vec![0; 48])
        .unwrap()
        .encode(Encode::Hrz)
        .unwrap_err();
}

#[test]
fn palm_bitmaps_match_imagemagick() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/palm");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "palm") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(
            imgalifier::Format::detect(&bytes),
            Some(imgalifier::Format::Palm),
            "{path:?}"
        );
        let image = Decode::new(&bytes).run().unwrap();
        let expected = std::fs::read(path.with_extension("ref")).unwrap();
        assert_eq!((image.width(), image.height()), (61, 37));
        assert_eq!(image.as_u8().unwrap(), expected, "{path:?}");
        Decode::new(&bytes[..bytes.len() - 5]).run().unwrap_err();
        count += 1;
    }
    assert_eq!(count, 11);
}

#[test]
fn palm_encoder_round_trips_and_imagemagick_reads_it() {
    let few = Image::from_u8(
        9,
        7,
        ColorType::Rgb,
        (0..189).map(|v| ((v / 3) % 5 * 60) as u8).collect(),
    )
    .unwrap();
    let many = Image::from_u8(
        33,
        20,
        ColorType::Rgb,
        (0..33 * 20 * 3).map(|v| (v * 7 % 256) as u8).collect(),
    )
    .unwrap();
    for (image, exact) in [(few, true), (many, false)] {
        let bytes = image.encode(Encode::Palm).unwrap();
        assert_eq!(imgalifier::Format::detect(&bytes), Some(imgalifier::Format::Palm));
        let back = Decode::new(&bytes).run().unwrap();
        if exact {
            assert_eq!(back, image);
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tmp/enc_{exact}.palm"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        if let Ok(out) = std::process::Command::new("magick")
            .arg(&path)
            .args(["-depth", "8", "rgb:-"])
            .output()
        {
            assert_eq!(out.stdout, back.as_u8().unwrap(), "exact={exact}");
        }
    }
}

#[test]
fn otb_matches_imagemagick_and_round_trips() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["gray-61x37", "rect-200x130"] {
        let path = root.join(format!("tests/data/otb/{name}.otb"));
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(imgalifier::Format::detect(&bytes), Some(imgalifier::Format::Otb));
        let image = Decode::new(&bytes).run().unwrap();
        assert_eq!(image.encode(Encode::Otb).unwrap(), bytes, "{name}");
        if let Ok(out) = std::process::Command::new("magick")
            .arg(&path)
            .args(["-depth", "8", "gray:-"])
            .output()
        {
            let ours: Vec<u8> = image.as_u8().unwrap().iter().map(|&v| v * 255).collect();
            assert_eq!(out.stdout, ours, "{name}");
        }
        Decode::new(&bytes[..bytes.len() - 1])
            .format(imgalifier::Format::Otb)
            .run()
            .unwrap_err();
    }
}

#[test]
fn mat_matches_imagemagick_and_round_trips() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["rgb8", "gray8"] {
        let bytes = std::fs::read(root.join(format!("tests/data/mat/{name}.mat"))).unwrap();
        assert_eq!(imgalifier::Format::detect(&bytes), Some(imgalifier::Format::Mat));
        let image = Decode::new(&bytes).run().unwrap();
        let expected = std::fs::read(root.join(format!("tests/data/mat/{name}.ref"))).unwrap();
        assert_eq!(image.as_u8().unwrap(), expected, "{name}");
        assert_eq!(Decode::new(&image.encode(Encode::Mat).unwrap()).run().unwrap(), image);
        Decode::new(&bytes[..bytes.len() - 9]).run().unwrap_err();
    }
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
        let n = 6 * 5 * color.channels();
        let narrow = Image::from_u8(6, 5, color, (0..n).map(|v| (v * 7) as u8).collect()).unwrap();
        let wide = Image::from_u16(6, 5, 16, color, (0..n).map(|v| (v * 997) as u16).collect()).unwrap();
        for image in [narrow, wide] {
            let bytes = image.encode(Encode::Mat).unwrap();
            assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{color:?} {}", image.bits());
            let path = root.join("tmp/enc.mat");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &bytes).unwrap();
            let readable = matches!(color, ColorType::Gray | ColorType::Rgb);
            let converted = std::process::Command::new("magick")
                .arg(&path)
                .args([
                    "-depth",
                    &image.bits().to_string(),
                    if color == ColorType::Gray { "gray:-" } else { "rgb:-" },
                ])
                .output();
            if let (true, Ok(out)) = (readable, converted) {
                let expected: Vec<u8> = match image.pixels() {
                    imgalifier::Pixels::U8(v) => v.clone(),
                    imgalifier::Pixels::U16(v) => v.iter().flat_map(|s| s.to_ne_bytes()).collect(),
                };
                assert_eq!(out.stdout, expected, "{color:?} {}", image.bits());
            }
        }
    }
}

#[test]
fn mat_reads_compressed_elements() {
    let image = Image::from_u8(5, 4, ColorType::Rgb, (0..60).map(|v| (v * 3) as u8).collect()).unwrap();
    let plain = image.encode(Encode::Mat).unwrap();
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&plain[128..], 6);
    let mut bytes = plain[..128].to_vec();
    bytes.extend_from_slice(&15u32.to_le_bytes());
    bytes.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&packed);
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
}

#[test]
fn dds_mip_chain_is_written_and_readable() {
    let image = Image::from_u8(
        13,
        9,
        ColorType::Rgba,
        (0..13 * 9 * 4).map(|i| (i * 7 % 256) as u8).collect(),
    )
    .unwrap();
    assert_eq!(Decode::new(&image.encode(Encode::Dds).unwrap()).run().unwrap(), image);
    let bytes = image.encode(Encode::DdsMips).unwrap();
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    assert_eq!(u32::from_le_bytes(bytes[28..32].try_into().unwrap()), 4, "mip count");
    let expected: usize = [(13, 9), (6, 4), (3, 2), (1, 1)].iter().map(|(w, h)| w * h * 4).sum();
    assert_eq!(bytes.len(), 128 + expected);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/mips.dds");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let Ok(out) = std::process::Command::new("python3")
        .args(["-I", "-c", "from PIL import Image,DdsImagePlugin;import sys;im=Image.open(sys.argv[1]);im.load();print(im.size, im.mode, im.info.get('mipmap_count', None) if hasattr(im,'info') else None)"])
        .arg(&path)
        .output()
    else {
        return;
    };
    if out.status.success() {
        assert!(
            String::from_utf8_lossy(&out.stdout).starts_with("(13, 9) RGBA"),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    let gray = Image::from_u8(5, 1, ColorType::Gray, vec![0, 255, 0, 255, 100]).unwrap();
    let bytes = gray.encode(Encode::DdsMips).unwrap();
    assert_eq!(bytes.len(), 128 + 5 + 2 + 1);
    assert_eq!(Decode::new(&bytes).run().unwrap(), gray);
}
