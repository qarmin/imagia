//! QOI, farbfeld, PNM, BMP and TGA: encode/decode round trips, the corpus against each other, damaged input.
#![cfg(all(
    feature = "common",
    feature = "professional",
    feature = "uncommon",
    feature = "retro"
))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use imagia::{ColorType, Decode, Encode, Format, Frame, Image, Pixels};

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
    let max = imagia::max_value(bits);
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
fn pcx_writes_bilevel_and_rgba() {
    let bits: Vec<u8> = (0..21 * 3).map(|i| u8::from(i % 3 == 0)).collect();
    let bilevel = Image::new(21, 3, 1, ColorType::Gray, Pixels::U8(bits)).unwrap();
    assert_eq!(round_trip(Encode::Pcx, &bilevel), bilevel);
    let rgba = image(9, 5, 8, ColorType::Rgba, 3);
    assert_eq!(round_trip(Encode::Pcx, &rgba), rgba);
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
    let xv = Decode::new(b"P7 332\n#XVVERSION:Version 3.10a\n#IMGINFO:2x1 Color\n#END_OF_COMMENTS\n2 1 255\n\xE0\x03")
        .run()
        .unwrap();
    assert_eq!(xv.as_u8().unwrap(), [255, 0, 0, 0, 0, 255]);
    Decode::new(b"P7 332\n2 1 255\n\xE0").run().unwrap_err();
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
                !matches!(result, Err(imagia::Error::Panic { .. })),
                "{format:?} cut at {cut}"
            );
        }
        for at in 0..bytes.len().min(300) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            let result = Decode::new(&damaged).format(format).run();
            assert!(
                !matches!(result, Err(imagia::Error::Panic { .. })),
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
                    !matches!(result, Err(imagia::Error::Panic { .. })),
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
    assert_eq!(image.pixels(), &imagia::Pixels::U16(vec![0x1234, 0xFFFF]));
    assert!(matches!(
        Decode::new(&file("compression=BZip", &[0; 4])).run(),
        Err(imagia::Error::Corrupt { .. })
    ));
    assert!(matches!(
        Decode::new(&file("compression=LZMA", &[0; 4])).run(),
        Err(imagia::Error::Corrupt { .. })
    ));
    assert!(matches!(
        Decode::new(&file("compression=JPEG", &[0; 4])).run(),
        Err(imagia::Error::Unsupported { .. })
    ));
    assert!(matches!(
        Decode::new(&file("", &[0; 3])).run(),
        Err(imagia::Error::Corrupt { .. })
    ));
}

#[test]
fn icns_reads_the_largest_png_and_refuses_other_icon_types() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/icns/src00-61x37-rgb.icns");
    let bytes = std::fs::read(corpus).unwrap();
    let image = Decode::new(&bytes).run().unwrap();
    assert_eq!((image.width(), image.height()), (61, 37));
    let legacy = [
        b"icns".as_slice(),
        &32_u32.to_be_bytes(),
        b"ic04",
        &24_u32.to_be_bytes(),
        &[0; 16],
    ]
    .concat();
    assert!(matches!(
        Decode::new(&legacy).run(),
        Err(imagia::Error::Unsupported { .. })
    ));
}

#[test]
fn icns_reads_legacy_rle_icons_with_their_masks() {
    let channel = |v: u8| [0xFD, v, 0xFD, v];
    let colours: Vec<u8> = [channel(10), channel(20), channel(30)].concat();
    let mut mask = vec![255u8; 256];
    mask[0] = 0;
    let chunk = |kind: &[u8; 4], data: &[u8]| [kind.as_slice(), &(data.len() as u32 + 8).to_be_bytes(), data].concat();
    let body = [chunk(b"is32", &colours), chunk(b"s8mk", &mask)].concat();
    let file = [b"icns".as_slice(), &(body.len() as u32 + 8).to_be_bytes(), &body].concat();
    let image = Decode::new(&file).run().unwrap();
    assert_eq!(
        (image.width(), image.height(), image.color()),
        (16, 16, ColorType::Rgba)
    );
    let samples = image.as_u8().unwrap();
    assert_eq!(&samples[..8], &[10, 20, 30, 0, 10, 20, 30, 255]);
    let opaque = [
        b"icns".as_slice(),
        &(colours.len() as u32 + 16).to_be_bytes(),
        &chunk(b"is32", &colours),
    ]
    .concat();
    assert_eq!(Decode::new(&opaque).run().unwrap().color(), ColorType::Rgb);
    let literal = [chunk(b"is32", &[0u8; 5])].concat();
    let broken = [b"icns".as_slice(), &(literal.len() as u32 + 8).to_be_bytes(), &literal].concat();
    assert!(matches!(Decode::new(&broken).run(), Err(imagia::Error::Corrupt { .. })));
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
fn pgx_reads_both_byte_orders_and_shifts_signed_samples() {
    let big = Decode::new(b"PG ML + 12 2 1\n\x0f\xff\x01\x02").run().unwrap();
    assert_eq!(
        (big.bits(), big.pixels()),
        (12, &imagia::Pixels::U16(vec![0x0fff, 0x0102]))
    );
    let little = Decode::new(b"PG LM + 16 1 1\r\n\x02\x01").run().unwrap();
    assert_eq!(little.pixels(), &imagia::Pixels::U16(vec![0x0102]));
    let signed = Decode::new(b"PG ML - 8 3 1\n\x80\x00\x7f").run().unwrap();
    assert_eq!(signed.pixels(), &imagia::Pixels::U8(vec![0, 128, 255]));
    let signed12 = Decode::new(b"PG LM - 12 2 1\n\x00\xf8\xff\x07").run().unwrap();
    assert_eq!(signed12.pixels(), &imagia::Pixels::U16(vec![0, 4095]));
    assert!(matches!(
        Decode::new(b"PG ML - 12 1 1\n\x10\x00").run(),
        Err(imagia::Error::Corrupt { .. })
    ));
    assert!(matches!(
        Decode::new(b"PG ML + 12 1 1\n\x20\x00").run(),
        Err(imagia::Error::Corrupt { .. })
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
    let img = Decode::new(include_bytes!("../data/bc7.dds")).run().unwrap();
    let expected = include_bytes!("../data/bc7.rgba");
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
    let bad = bc6h_mismatches(include_bytes!("../data/bc6h.dds"), include_bytes!("../data/bc6h.rgb"));
    assert_eq!(bad, vec![0; 14], "mismatching pixels per mode");
}

#[test]
fn dds_bc6h_signed_matches_pillow() {
    let bad = bc6h_mismatches(
        include_bytes!("../data/bc6h_signed.dds"),
        include_bytes!("../data/bc6h_signed.rgb"),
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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/psd_enc");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, image) in images.iter().enumerate() {
        let bytes = image.encode(Encode::Psd).unwrap();
        assert_eq!(&Decode::new(&bytes).run().unwrap(), image, "image {n}");
        if image.color() == ColorType::Rgba || image.color() == ColorType::GrayAlpha {
            continue;
        }
        let (src, png) = (dir.join(format!("{n}.psd")), dir.join(format!("{n}.pnm")));
        std::fs::write(&src, &bytes).unwrap();
        let Ok(out) = crate::external::command("convert").arg(&src).arg(&png).output() else {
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
fn bc7_mode_6_is_near_exact_on_smooth_pictures() {
    use imagia::BlockFormat;
    let (w, h) = (40u32, 28u32);
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            data.extend_from_slice(&[
                (x * 3 + y) as u8,
                (x + y * 4) as u8,
                (60 + x + y) as u8,
                (200 - x * 2) as u8,
            ]);
        }
    }
    let image = Image::from_u8(w, h, ColorType::Rgba, data).unwrap();
    let back = Decode::new(
        &image
            .encode(Encode::DdsBlock {
                format: BlockFormat::Bc7,
            })
            .unwrap(),
    )
    .run()
    .unwrap();
    let db = psnr(image.as_u8().unwrap(), back.as_u8().unwrap());
    assert!(db > 40.0, "{db} dB");
}

#[test]
fn bc7_two_subset_blocks_beat_a_single_line() {
    use imagia::BlockFormat;
    let (w, h) = (32u32, 16u32);
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let left = (x % 4) + (y % 4) < 4;
            let (a, b) = if left {
                ([220u8, 30, 20], [180u8, 60, 50])
            } else {
                ([20u8, 40, 230], [60u8, 80, 190])
            };
            let t = ((x * 7 + y * 3) % 8) as f32 / 7.0;
            let c: [u8; 3] = std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t) as u8);
            data.extend_from_slice(&c);
        }
    }
    let image = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();
    let bytes = image
        .encode(Encode::DdsBlock {
            format: BlockFormat::Bc7,
        })
        .unwrap();
    let modes: std::collections::BTreeSet<u32> = bytes[148..].chunks(16).map(|b| b[0].trailing_zeros()).collect();
    assert!(modes.contains(&1), "{modes:?}");
    let back = Decode::new(&bytes).run().unwrap();
    let db = psnr(image.as_u8().unwrap(), back.to_color(ColorType::Rgb).as_u8().unwrap());
    assert!(db > 38.0, "{db} dB");
}

#[test]
fn bc7_four_colour_blocks_use_mode_3() {
    use imagia::BlockFormat;
    let (w, h) = (32u32, 16u32);
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let left = (x % 4) + (y % 4) < 4;
            let odd = (x + y) % 2 == 1;
            let colour: [u8; 3] = match (left, odd) {
                (true, false) => [201, 37, 113],
                (true, true) => [187, 59, 101],
                (false, false) => [19, 143, 241],
                (false, true) => [33, 121, 229],
            };
            data.extend_from_slice(&colour);
        }
    }
    let image = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();
    let bytes = image
        .encode(Encode::DdsBlock {
            format: BlockFormat::Bc7,
        })
        .unwrap();
    let modes: std::collections::BTreeSet<u32> = bytes[148..].chunks(16).map(|b| b[0].trailing_zeros()).collect();
    assert!(modes.contains(&3), "{modes:?}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/dds_enc");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mode3.dds"), &bytes).unwrap();
    let back = Decode::new(&bytes).run().unwrap();
    let db = psnr(image.as_u8().unwrap(), back.to_color(ColorType::Rgb).as_u8().unwrap());
    assert!(db > 45.0, "{db} dB");
}

#[test]
fn dds_block_encoders_round_trip_with_good_quality() {
    use imagia::BlockFormat;
    for (format, color, min_psnr) in [
        (BlockFormat::Bc1, ColorType::Rgb, 22.0),
        (BlockFormat::Bc1, ColorType::Gray, 30.0),
        (BlockFormat::Bc2, ColorType::Rgba, 22.0),
        (BlockFormat::Bc3, ColorType::Rgba, 22.0),
        (BlockFormat::Bc4, ColorType::Gray, 32.0),
        (BlockFormat::Bc5, ColorType::GrayAlpha, 32.0),
        (BlockFormat::Bc7, ColorType::Rgba, 24.0),
        (BlockFormat::Bc7, ColorType::Rgb, 24.0),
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
                BlockFormat::Bc2 | BlockFormat::Bc3 | BlockFormat::Bc7 => &[0, 1, 2, 3],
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
            format: imagia::BlockFormat::Bc1,
        })
        .unwrap();
    let back = Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgba);
    for (a, b) in image.as_u8().unwrap().chunks(4).zip(back.as_u8().unwrap().chunks(4)) {
        assert_eq!(a[3], b[3]);
    }
}

#[test]
fn pillow_reads_the_block_compressed_files() {
    use imagia::BlockFormat;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/dds_enc");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, (format, color)) in [
        (BlockFormat::Bc1, ColorType::Rgb),
        (BlockFormat::Bc2, ColorType::Rgba),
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
        let Ok(out) = crate::external::command("python3")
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
        let Ok(out) = crate::external::command("magick")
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
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/cin_enc");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{bits}-{channels}.cin"));
        std::fs::write(&path, &bytes).unwrap();
        if channels == 1 {
            continue;
        }
        let Ok(out) = crate::external::command("magick")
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
    assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Mtv));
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
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/enc.mtv");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    if let Ok(out) = crate::external::command("magick").arg(&path).arg("rgb:-").output() {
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
    let frames: Vec<imagia::Frame> = pages
        .iter()
        .map(|p| imagia::Frame {
            image: p.clone(),
            delay_ms: 0,
        })
        .collect();
    let bytes = imagia::encode_frames(&frames, Encode::Dcx, 0).unwrap();
    assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Dcx));
    let back = Decode::new(&bytes).frames().unwrap();
    assert_eq!(back.len(), 3);
    for (a, b) in pages.iter().zip(&back) {
        assert_eq!(&a.to_color(ColorType::Rgb), &b.image.to_color(ColorType::Rgb));
    }
    assert_eq!(Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgb), pages[0]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/enc.dcx");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    if let Ok(out) = crate::external::command("magick")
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
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Viff));
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{color:?}");
        Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tmp/test_out/enc_{color:?}.xv"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let wanted = match color {
            ColorType::Gray => "gray:-",
            ColorType::Rgb => "rgb:-",
            _ => "rgba:-",
        };
        if let Ok(out) = crate::external::command("magick")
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
    if let Ok(out) = crate::external::command("magick")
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
    assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Hrz));
    let image = Decode::new(&bytes).run().unwrap();
    assert_eq!(
        (image.width(), image.height(), image.color()),
        (256, 240, ColorType::Rgb)
    );
    assert_eq!(image.encode(Encode::Hrz).unwrap(), bytes);
    if let Ok(out) = crate::external::command("magick")
        .arg(root.join("tests/data/rgb-256x240.hrz"))
        .args(["-depth", "8", "rgb:-"])
        .output()
    {
        assert_eq!(out.stdout, image.as_u8().unwrap());
    }
    Decode::new(&bytes[1..]).format(imagia::Format::Hrz).run().unwrap_err();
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
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Palm), "{path:?}");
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
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Palm));
        let back = Decode::new(&bytes).run().unwrap();
        if exact {
            assert_eq!(back, image);
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tmp/test_out/enc_{exact}.palm"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        if let Ok(out) = crate::external::command("magick")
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
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Otb));
        let image = Decode::new(&bytes).run().unwrap();
        assert_eq!(image.encode(Encode::Otb).unwrap(), bytes, "{name}");
        if let Ok(out) = crate::external::command("magick")
            .arg(&path)
            .args(["-depth", "8", "gray:-"])
            .output()
        {
            let ours: Vec<u8> = image.as_u8().unwrap().iter().map(|&v| v * 255).collect();
            assert_eq!(out.stdout, ours, "{name}");
        }
        Decode::new(&bytes[..bytes.len() - 1])
            .format(imagia::Format::Otb)
            .run()
            .unwrap_err();
    }
}

#[test]
fn mat_matches_imagemagick_and_round_trips() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["rgb8", "gray8"] {
        let bytes = std::fs::read(root.join(format!("tests/data/mat/{name}.mat"))).unwrap();
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Mat));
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
            let path = root.join("tmp/test_out/enc.mat");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &bytes).unwrap();
            let readable = matches!(color, ColorType::Gray | ColorType::Rgb);
            let converted = crate::external::command("magick")
                .arg(&path)
                .args([
                    "-depth",
                    &image.bits().to_string(),
                    if color == ColorType::Gray { "gray:-" } else { "rgb:-" },
                ])
                .output();
            if let (true, Ok(out)) = (readable, converted) {
                let expected: Vec<u8> = match image.pixels() {
                    imagia::Pixels::U8(v) => v.clone(),
                    imagia::Pixels::U16(v) => v.iter().flat_map(|s| s.to_ne_bytes()).collect(),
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
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/mips.dds");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let Ok(out) = crate::external::command("python3")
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

#[test]
fn pix_round_trips_and_is_detected() {
    let (w, h) = (300u32, 5u32);
    let rgb: Vec<u8> = (0..w * h * 3)
        .map(|i| if (i / 3) % 300 < 200 { 17 } else { (i * 7 % 251) as u8 })
        .collect();
    let gray: Vec<u8> = (0..w * h)
        .map(|i| if i % 300 < 250 { 9 } else { (i % 256) as u8 })
        .collect();
    for image in [
        imagia::Image::from_u8(w, h, imagia::ColorType::Rgb, rgb).unwrap(),
        imagia::Image::from_u8(w, h, imagia::ColorType::Gray, gray).unwrap(),
    ] {
        let bytes = image.encode(Encode::Pix).unwrap();
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Pix));
        assert_eq!(Decode::new(&bytes).run().unwrap(), image);
        Decode::new(&bytes[..bytes.len() - 1])
            .format(imagia::Format::Pix)
            .run()
            .unwrap_err();
    }
}

#[test]
fn rle_variants_of_tga_sun_and_bmp_round_trip_and_shrink_flat_images() {
    let (w, h) = (150u32, 20u32);
    let rgb: Vec<u8> = (0..w * h * 3)
        .map(|i| {
            let p = i / 3;
            if p % w < 100 { 0x80 } else { (p * 13 + i % 3 * 5) as u8 }
        })
        .collect();
    let image = imagia::Image::from_u8(w, h, imagia::ColorType::Rgb, rgb).unwrap();
    let gray = imagia::Image::from_u8(
        w,
        h,
        imagia::ColorType::Gray,
        (0..w * h)
            .map(|i| if i % 10 < 6 { 0x80 } else { (i % 251) as u8 })
            .collect(),
    )
    .unwrap();
    for (image, rle, plain) in [
        (&image, Encode::TgaRle, Encode::Tga),
        (&gray, Encode::TgaRle, Encode::Tga),
        (&image, Encode::SunRle, Encode::Sun),
        (&gray, Encode::SunRle, Encode::Sun),
        (&gray, Encode::BmpRle, Encode::Bmp),
    ] {
        let (packed, flat) = (image.encode(rle).unwrap(), image.encode(plain).unwrap());
        assert!(packed.len() < flat.len(), "{rle:?}: {} vs {}", packed.len(), flat.len());
        assert_eq!(&Decode::new(&packed).run().unwrap(), image, "{rle:?}");
    }
}

#[cfg(feature = "png")]
#[test]
fn ico_with_png_payload_round_trips() {
    for (w, h) in [(256u32, 256u32), (48, 31)] {
        let data: Vec<u8> = (0..w * h * 4).map(|i| (i * 31 % 253) as u8).collect();
        let image = imagia::Image::from_u8(w, h, imagia::ColorType::Rgba, data).unwrap();
        let bytes = image.encode(Encode::IcoPng).unwrap();
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Ico));
        assert_eq!(&bytes[22..30], b"\x89PNG\r\n\x1a\n");
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{w}x{h}");
    }
}

#[test]
fn quantized_gif_keeps_the_picture_close() {
    let (w, h) = (96u32, 64u32);
    let data: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [
                (x * 255 / w) as u8,
                (y * 255 / h) as u8,
                ((x + y) * 255 / (w + h)) as u8,
            ]
        })
        .collect();
    let image = imagia::Image::from_u8(w, h, imagia::ColorType::Rgb, data.clone()).unwrap();
    image.encode(Encode::Gif).unwrap_err();
    let mean_error = |dither: bool| {
        let bytes = image.encode(Encode::GifQuantized { dither }).unwrap();
        assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Gif));
        let back = Decode::new(&bytes).run().unwrap().to_color(imagia::ColorType::Rgb);
        let back = back.as_u8().unwrap();
        let total: u64 = back.iter().zip(&data).map(|(&a, &b)| u64::from(a.abs_diff(b))).sum();
        total as f64 / data.len() as f64
    };
    let (plain, dithered) = (mean_error(false), mean_error(true));
    assert!(plain < 24.0 && dithered < 24.0, "{plain} {dithered}");
}

#[test]
fn gif_quantized_with_neuquant_decodes_close_to_the_source() {
    let (w, h) = (64u32, 64u32);
    let data: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [
                (x * 255 / w) as u8,
                (y * 255 / h) as u8,
                ((x + y) * 255 / (w + h)) as u8,
            ]
        })
        .collect();
    let image = imagia::Image::from_u8(w, h, imagia::ColorType::Rgb, data.clone()).unwrap();
    let bytes = image
        .encode(Encode::GifQuantizedWith {
            dither: false,
            quantizer: imagia::Quantizer::NeuQuant { sample_factor: 1 },
        })
        .unwrap();
    assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Gif));
    let back = Decode::new(&bytes).run().unwrap().to_color(imagia::ColorType::Rgb);
    let total: u64 = back
        .as_u8()
        .unwrap()
        .iter()
        .zip(&data)
        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
        .sum();
    let mean = total as f64 / data.len() as f64;
    assert!(mean < 24.0, "{mean}");
}

#[test]
fn ascii_pnm_round_trips() {
    let rgb = imagia::Image::from_u8(23, 5, ColorType::Rgb, (0..23 * 5 * 3).map(|i| (i * 7) as u8).collect()).unwrap();
    let gray = imagia::Image::from_u8(9, 4, ColorType::Gray, (0..36).map(|i| (i * 9) as u8).collect()).unwrap();
    let deep = imagia::Image::from_u16(5, 3, 16, ColorType::Gray, (0..15).map(|i| i * 4001).collect()).unwrap();
    let bits = imagia::Image::new(
        11,
        3,
        1,
        ColorType::Gray,
        Pixels::U8((0..33).map(|i| (i % 3 == 0) as u8).collect()),
    )
    .unwrap();
    for (image, magic) in [(&rgb, b"P3"), (&gray, b"P2"), (&deep, b"P2"), (&bits, b"P1")] {
        let bytes = image.encode(Encode::PnmAscii).unwrap();
        assert!(bytes.starts_with(magic));
        assert!(bytes.split(|&b| b == b'\n').all(|l| l.len() <= 70));
        assert_eq!(&Decode::new(&bytes).run().unwrap(), image);
    }
}

#[test]
fn ilbm_round_trips_and_reads_palette_files() {
    for (w, h) in [(1u32, 1u32), (17, 5), (64, 9)] {
        let flat = |c: ColorType, n: usize| {
            imagia::Image::from_u8(
                w,
                h,
                c,
                (0..w as usize * h as usize * n)
                    .map(|i| if (i / n) % 11 < 6 { 77 } else { (i * 29 % 256) as u8 })
                    .collect(),
            )
            .unwrap()
        };
        for image in [
            flat(ColorType::Gray, 1),
            flat(ColorType::Rgb, 3),
            flat(ColorType::Rgba, 4),
        ] {
            let bytes = image.encode(Encode::Ilbm).unwrap();
            assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Ilbm));
            assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{w}x{h} {:?}", image.color());
        }
    }
    let chunk = |id: &[u8; 4], data: &[u8]| {
        let mut c = id.to_vec();
        c.extend_from_slice(&(data.len() as u32).to_be_bytes());
        c.extend_from_slice(data);
        if data.len() % 2 == 1 {
            c.push(0);
        }
        c
    };
    for compression in [0u8, 1] {
        let mut bmhd = vec![0, 4, 0, 2, 0, 0, 0, 0, 2, 0, compression, 0, 0, 0, 1, 1, 0, 4, 0, 2];
        bmhd[9] = 0;
        let mut body = Vec::new();
        for row in [[0u8, 1, 2, 3], [3, 2, 1, 0]] {
            for plane in 0..2 {
                let bits = row
                    .iter()
                    .enumerate()
                    .fold(0u8, |a, (x, &v)| a | ((v >> plane) & 1) << (7 - x));
                if compression == 1 {
                    body.extend_from_slice(&[1, bits, 0]);
                } else {
                    body.extend_from_slice(&[bits, 0]);
                }
            }
        }
        let mut form = b"ILBM".to_vec();
        form.extend(chunk(b"BMHD", &bmhd));
        form.extend(chunk(b"CMAP", &[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]));
        form.extend(chunk(b"BODY", &body));
        let mut file = b"FORM".to_vec();
        file.extend_from_slice(&(form.len() as u32).to_be_bytes());
        file.extend(form);
        let image = Decode::new(&file).run().unwrap();
        assert_eq!(
            image.as_u8().unwrap(),
            &[
                0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0
            ],
            "compression {compression}"
        );
    }
}

#[test]
fn dpx_writes_12_bit_samples() {
    for color in [ColorType::Gray, ColorType::Rgb, ColorType::Rgba] {
        let n = color.channels();
        let data: Vec<u16> = (0..9 * 5 * n).map(|i| (i * 131 % 4096) as u16).collect();
        let image = Image::from_u16(9, 5, 12, color, data).unwrap();
        let bytes = image.encode(Encode::Dpx).unwrap();
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{color:?}");
    }
}

#[test]
fn dpx_10_bit_luma_fills_words_from_the_bottom_and_rgb_from_the_top() {
    for (color, first_word) in [
        (ColorType::Gray, 1 << 2 | 2 << 12 | 3 << 22),
        (ColorType::Rgb, 1 << 22 | 2 << 12 | 3 << 2),
    ] {
        let data: Vec<u16> = (1..=4 * color.channels() as u16).collect();
        let image = Image::from_u16(4, 1, 10, color, data).unwrap();
        let bytes = image.encode(Encode::Dpx).unwrap();
        let offset = u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let word = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
        assert_eq!(word, first_word, "{color:?}");
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{color:?}");
    }
}

#[test]
fn miff_rle_round_trips_and_reads_hand_made_packets() {
    let flat = |c: ColorType, n: usize, deep: bool| {
        let count = 70 * 3 * n;
        if deep {
            Image::from_u16(
                70,
                3,
                16,
                c,
                (0..count)
                    .map(|i| if (i / n) % 40 < 25 { 900 } else { (i * 311) as u16 })
                    .collect(),
            )
            .unwrap()
        } else {
            Image::from_u8(
                70,
                3,
                c,
                (0..count)
                    .map(|i| if (i / n) % 40 < 25 { 9 } else { (i * 31) as u8 })
                    .collect(),
            )
            .unwrap()
        }
    };
    for image in [
        flat(ColorType::Gray, 1, false),
        flat(ColorType::Rgb, 3, false),
        flat(ColorType::Rgba, 4, true),
    ] {
        let packed = image.encode(Encode::MiffRle).unwrap();
        assert!(packed.len() < image.encode(Encode::Miff).unwrap().len());
        assert_eq!(Decode::new(&packed).run().unwrap(), image);
    }
    for image in [
        flat(ColorType::Gray, 1, false),
        flat(ColorType::Rgb, 3, false),
        flat(ColorType::Rgba, 4, true),
    ] {
        let packed = image.encode(Encode::MiffZip).unwrap();
        assert!(packed.len() < image.encode(Encode::Miff).unwrap().len());
        assert_eq!(Decode::new(&packed).run().unwrap(), image);
        if let Ok(dir) = std::env::current_dir() {
            let path = dir.join(format!("tmp/test_out/miff_zip_{}.miff", image.channels()));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &packed).unwrap();
            if let Ok(out) = crate::external::command("magick")
                .arg(&path)
                .arg("-depth")
                .arg("8")
                .arg("rgba:-")
                .output()
            {
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                assert_eq!(out.stdout.len(), 70 * 3 * 4);
            }
        }
    }
    let mut hand = b"id=ImageMagick version=1.0\nclass=DirectClass colors=0 compression=RLE\nnumber-channels=1\ncolumns=4 rows=1 depth=8\n:\x1a".to_vec();
    hand.extend_from_slice(&[7, 2, 9, 0]);
    assert_eq!(Decode::new(&hand).run().unwrap().as_u8().unwrap(), &[7, 7, 7, 9]);
}

#[test]
fn ico_with_several_sizes_opens_with_the_largest() {
    let frame = |size: u32, v: u8| imagia::Frame {
        image: Image::from_u8(
            size,
            size,
            ColorType::Rgba,
            [v, 2 * v, 3 * v, 255].repeat((size * size) as usize),
        )
        .unwrap(),
        delay_ms: 0,
    };
    let frames = [frame(16, 10), frame(48, 20), frame(32, 30)];
    for how in [Encode::Ico, Encode::IcoPng] {
        if how == Encode::IcoPng && !cfg!(feature = "png") {
            continue;
        }
        let bytes = imagia::encode_frames(&frames, how, 0).unwrap();
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 3);
        let largest = Decode::new(&bytes).run().unwrap();
        assert_eq!(largest, frames[1].image, "{how:?}");
    }
    imagia::encode_frames(&[], Encode::Ico, 0).unwrap_err();
}

#[test]
fn xbm_x10_short_words() {
    let x10 =
        "#define t_width 18\n#define t_height 2\nstatic short t_bits[] = {\n   0x0001, 0x0003,\n   0x8002, 0x0000};\n";
    let image = Decode::new(x10.as_bytes()).run().unwrap();
    assert_eq!((image.width(), image.height(), image.bits()), (18, 2, 1));
    let samples = image.as_u8().unwrap();
    let black = |x: usize, y: usize| samples[y * 18 + x] == 0;
    assert!(black(0, 0) && !black(1, 0) && black(16, 0) && black(17, 0) && !black(15, 0));
    assert!(black(15, 1) && black(1, 1) && !black(0, 1) && !black(16, 1));
    let x11 = "#define t_width 8\n#define t_height 1\nstatic unsigned char t_bits[] = { 0x01 };\n";
    Decode::new(x11.as_bytes()).run().unwrap();
    let wide = "#define t_width 8\n#define t_height 1\nstatic unsigned char t_bits[] = { 0x1ff };\n";
    Decode::new(wide.as_bytes()).run().unwrap_err();
}

#[test]
fn cursor_files_carry_the_hotspot() {
    let image = Image::from_u8(16, 16, ColorType::Rgba, [9, 8, 7, 255].repeat(256)).unwrap();
    let bytes = image.encode(Encode::Cur { x: 3, y: 5 }).unwrap();
    assert_eq!(bytes[2], 2);
    assert_eq!(
        (
            u16::from_le_bytes([bytes[10], bytes[11]]),
            u16::from_le_bytes([bytes[12], bytes[13]])
        ),
        (3, 5)
    );
    assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::Ico));
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    image.encode(Encode::Cur { x: 16, y: 0 }).unwrap_err();
}

#[test]
fn sixel_round_trips_exact_palettes_and_reads_hand_written_files() {
    let levels = [0u8, 128, 255];
    let rgb: Vec<u8> = (0..13 * 15 * 3).map(|i| levels[(i / 3 * 7 + i % 3) % 3]).collect();
    let img = Image::from_u8(13, 15, ColorType::Rgb, rgb).unwrap();
    assert_eq!(round_trip(Encode::Sixel, &img), img);

    let mut rgba = vec![255u8; 8 * 7 * 4];
    for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if i % 3 == 0 {
            p.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            p[..3].copy_from_slice(&[255, 0, 128]);
        }
    }
    let img = Image::from_u8(8, 7, ColorType::Rgba, rgba).unwrap();
    assert_eq!(round_trip(Encode::Sixel, &img), img);

    let red = Decode::new(&b"\x1bP0;0;0q\"1;1;4;6#1;2;100;0;0#1!4~\x1b\\"[..])
        .run()
        .unwrap();
    assert_eq!((red.width(), red.height(), red.color()), (4, 6, ColorType::Rgb));
    assert!(
        red.as_u8()
            .unwrap()
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0])
    );

    let two_bands = Decode::new(&b"\x1bP;;q#0;2;0;100;0#0N-#0~\x1b\\"[..]).run().unwrap();
    assert_eq!((two_bands.width(), two_bands.height()), (1, 12));
    let samples = two_bands.as_u8().unwrap();
    let green = |y: usize| samples[y * 3..y * 3 + 3] == [0, 255, 0];
    assert_eq!(
        (0..12).filter(|&y| green(y)).collect::<Vec<_>>(),
        vec![0, 1, 2, 3, 6, 7, 8, 9, 10, 11]
    );

    let many = image(40, 40, 8, ColorType::Rgb, 7);
    let back = round_trip(Encode::Sixel, &many);
    assert_eq!((back.width(), back.height()), (40, 40));
    Decode::new(&b"\x1bP0;0;0q#1;3;1;2;3~"[..]).run().unwrap_err();
}

#[test]
fn degas_round_trips_all_resolutions_packed_and_plain() {
    for (w, h, colours) in [(320u32, 200u32, 16usize), (640, 200, 4), (640, 400, 2)] {
        let levels = [0u8, 36, 73, 109, 146, 182, 219, 255];
        let rgb: Vec<u8> = (0..(w * h) as usize)
            .flat_map(|i| {
                let c = (i / 3 + i / w as usize) % colours;
                [levels[c % 8], levels[(c * 3) % 8], levels[(c * 5) % 8]]
            })
            .collect();
        let img = Image::from_u8(w, h, ColorType::Rgb, rgb).unwrap();
        for how in [Encode::Degas, Encode::DegasPacked] {
            assert_eq!(round_trip(how, &img), img, "{w}x{h} {how:?}");
        }
        let plain = img.encode(Encode::Degas).unwrap();
        assert_eq!(plain.len(), 32034);
        assert!(img.encode(Encode::DegasPacked).unwrap().len() < 32034 + 1024);
    }
    // Monochrome screens show a clear bit as white, so an all-black picture sets every bit.
    let black = Image::from_u8(640, 400, ColorType::Gray, vec![0; 640 * 400]).unwrap();
    for how in [Encode::Degas, Encode::Neochrome] {
        let file = black.encode(how).unwrap();
        let palette = if how == Encode::Degas { 2 } else { 4 };
        assert_eq!(&file[palette..palette + 4], &[0x07, 0x77, 0, 0], "{how:?}");
        assert!(file[file.len() - 32000..].iter().all(|&b| b == 0xFF), "{how:?}");
        assert_eq!(round_trip(how, &black), black.to_color(ColorType::Rgb), "{how:?}");
    }
    image(320, 200, 8, ColorType::Rgb, 3).encode(Encode::Degas).unwrap_err();
    image(100, 100, 8, ColorType::Rgb, 3).encode(Encode::Degas).unwrap_err();
    assert_eq!(imagia::Format::from_extension("pc1"), Some(imagia::Format::Degas));
}

#[test]
fn gem_round_trips_mono_and_palette_images_with_repeated_lines() {
    let bits: Vec<u8> = (0..37 * 20)
        .map(|i| u8::from((i % 37) / 5 % 2 == 0 || i / 37 > 12))
        .collect();
    let mono = Image::new(37, 20, 1, ColorType::Gray, Pixels::U8(bits)).unwrap();
    assert_eq!(round_trip(Encode::Gem, &mono), mono);

    let colours = [[255u8, 0, 0], [0, 128, 255], [10, 200, 30], [255, 255, 255], [0, 0, 0]];
    let rgb: Vec<u8> = (0..29 * 300)
        .flat_map(|i| colours[(i % 29 / 6 + i / 29 / 40) % 5])
        .collect();
    let img = Image::from_u8(29, 300, ColorType::Rgb, rgb).unwrap();
    assert_eq!(round_trip(Encode::Gem, &img), img);

    let gray = Image::from_u8(9, 9, ColorType::Gray, (0..81).map(|i| (i % 4 * 80) as u8).collect()).unwrap();
    assert_eq!(round_trip(Encode::Gem, &gray), gray);
    image(40, 40, 8, ColorType::Rgb, 5).encode(Encode::Gem).unwrap_err();
    assert_eq!(imagia::Format::from_extension("img"), Some(imagia::Format::Gem));
}

#[test]
fn spectrum_screens_round_trip_and_enforce_the_attribute_clash() {
    let mut file: Vec<u8> = noise(6912, 255, 11).into_iter().map(|v| v as u8).collect();
    for attribute in &mut file[6144..] {
        *attribute &= 0x7F;
    }
    file[0] = 0x55;
    let img = Decode::new(&file).format(Format::Scr).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (256, 192, ColorType::Rgb));
    let first_cell_ink = file[6144] & 7;
    let first_bit_set = file[0] & 0x80 != 0;
    let shown = if first_bit_set {
        first_cell_ink
    } else {
        file[6144] >> 3 & 7
    };
    let expected_index = shown | (file[6144] >> 6 & 1) << 3;
    let level = if expected_index & 8 != 0 { 0xFF } else { 0xCD };
    let on = |bit: u8| if expected_index >> bit & 1 == 1 { level } else { 0 };
    assert_eq!(&img.as_u8().unwrap()[..3], &[on(1), on(2), on(0)]);
    assert_eq!(round_trip(Encode::Scr, &img), img);

    let mut clash = img.as_u8().unwrap().to_vec();
    clash[0] = if clash[0] == 0 { 1 } else { clash[0] - 1 };
    let noisy = Image::from_u8(256, 192, ColorType::Rgb, clash).unwrap();
    let nearest = Decode::new(&noisy.encode(Encode::Scr).unwrap())
        .format(Format::Scr)
        .run()
        .unwrap();
    assert_eq!(nearest, img);
    image(255, 192, 8, ColorType::Rgb, 1).encode(Encode::Scr).unwrap_err();
    image(256, 192, 8, ColorType::Rgb, 1).encode(Encode::Scr).unwrap_err();
}

#[test]
fn koala_bitmaps_round_trip_through_the_c64_palette() {
    let mut file = vec![0u8; 10003];
    file[1] = 0x60;
    for (i, b) in noise(8000, 255, 21).into_iter().enumerate() {
        file[2 + i] = b as u8;
    }
    for (i, b) in noise(2001, 255, 22).into_iter().enumerate() {
        file[8002 + i] = b as u8;
    }
    file[10002] = 6;
    let img = Decode::new(&file).run().unwrap();
    assert_eq!(imagia::Format::detect(&file), Some(imagia::Format::Koala));
    assert_eq!((img.width(), img.height(), img.color()), (320, 200, ColorType::Rgb));
    assert_eq!(round_trip(Encode::Koala, &img), img);
    image(320, 200, 8, ColorType::Rgb, 2).encode(Encode::Koala).unwrap_err();
    image(160, 200, 8, ColorType::Rgb, 2).encode(Encode::Koala).unwrap_err();
}

#[test]
fn macpaint_round_trips_and_is_detected_by_its_structure() {
    let bits: Vec<u8> = (0..576 * 720)
        .map(|i| u8::from((i % 576 / 24 + i / 576 / 30) % 3 != 0))
        .collect();
    let img = Image::new(576, 720, 1, ColorType::Gray, Pixels::U8(bits)).unwrap();
    let bytes = img.encode(Encode::MacPaint).unwrap();
    assert!(bytes.len() > 512);
    assert_eq!(imagia::Format::detect(&bytes), Some(imagia::Format::MacPaint));
    assert_eq!(Decode::new(&bytes).run().unwrap(), img);
    Image::new(10, 10, 1, ColorType::Gray, Pixels::U8(vec![0; 100]))
        .unwrap()
        .encode(Encode::MacPaint)
        .unwrap_err();
    assert_eq!(imagia::Format::from_extension("pntg"), Some(imagia::Format::MacPaint));
}

#[test]
fn xpm_knows_the_x11_colour_names() {
    let xpm = "/* XPM */\nstatic char * t[] = {\n\"3 1 3 1\",\n\"a c SteelBlue\",\n\"b c DarkSlateGray\",\n\"c c lightgoldenrod\",\n\"abc\"\n};\n";
    let img = Decode::new(xpm.as_bytes()).run().unwrap();
    assert_eq!(img.as_u8().unwrap(), &[70, 130, 180, 47, 79, 79, 238, 221, 130]);
}

#[test]
fn palette_bmp_picks_the_depth_from_the_colour_count() {
    for (colours, depth) in [(2usize, 1u8), (5, 4), (16, 4), (17, 8), (200, 8)] {
        let rgb: Vec<u8> = (0..13 * 15)
            .flat_map(|i| {
                let c = (i * 7 + i / 13) % colours;
                [(c * 5 + 1) as u8, (c * 3) as u8, (255 - c) as u8]
            })
            .collect();
        let img = Image::from_u8(13, 15, ColorType::Rgb, rgb).unwrap();
        let bytes = img.encode(Encode::BmpPalette).unwrap();
        assert_eq!(
            u16::from_le_bytes([bytes[28], bytes[29]]),
            u16::from(depth),
            "{colours} colours"
        );
        assert_eq!(Decode::new(&bytes).run().unwrap(), img, "{colours} colours");
    }
    image(40, 40, 8, ColorType::Rgb, 4)
        .encode(Encode::BmpPalette)
        .unwrap_err();
    image(4, 4, 8, ColorType::Rgba, 4)
        .encode(Encode::BmpPalette)
        .unwrap_err();
}

#[test]
fn tga_and_pcx_palette_encoders_round_trip() {
    let rgb: Vec<u8> = (0..31 * 9)
        .flat_map(|i| {
            let c = (i / 4 + i / 31) % 40;
            [(c * 6 + 1) as u8, (c * 2) as u8, (250 - c) as u8]
        })
        .collect();
    let img = Image::from_u8(31, 9, ColorType::Rgb, rgb).unwrap();
    for how in [
        Encode::TgaPalette { rle: false },
        Encode::TgaPalette { rle: true },
        Encode::PcxPalette,
    ] {
        assert_eq!(round_trip(how, &img), img, "{how:?}");
    }
    let plain = img.encode(Encode::TgaPalette { rle: false }).unwrap();
    assert_eq!(plain[1], 1);
    assert_eq!(plain[2], 1);
    assert_eq!(img.encode(Encode::TgaPalette { rle: true }).unwrap()[2], 9);
    let gray = Image::from_u8(7, 3, ColorType::Gray, (0..21).map(|i| (i % 5 * 50) as u8).collect()).unwrap();
    assert_eq!(round_trip(Encode::PcxPalette, &gray), gray);
    assert_eq!(
        round_trip(Encode::TgaPalette { rle: true }, &gray),
        gray.to_color(ColorType::Rgb)
    );
    for how in [Encode::TgaPalette { rle: false }, Encode::PcxPalette] {
        image(30, 30, 8, ColorType::Rgb, 8).encode(how).unwrap_err();
        image(4, 4, 8, ColorType::Rgba, 8).encode(how).unwrap_err();
    }
}

#[test]
fn xpm2_files_decode_like_xpm3() {
    let xpm2 = "! XPM2\n2 2 2 1\n  c #FF0000\n. c #0000FF\n .\n. \n";
    let img = Decode::new(xpm2.as_bytes()).run().unwrap();
    assert_eq!(imagia::Format::detect(xpm2.as_bytes()), Some(imagia::Format::Xpm));
    assert_eq!(img.as_u8().unwrap(), &[255, 0, 0, 0, 0, 255, 0, 0, 255, 255, 0, 0]);
}

#[test]
fn miff_pseudo_class_images_are_expanded_through_the_colour_map() {
    let map = [255u8, 0, 0, 0, 255, 0, 0, 0, 255];
    let expected = [255u8, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];
    let plain = [
        b"id=ImageMagick version=1.0\nclass=PseudoClass colors=3\ncolumns=2 rows=2 depth=8\n:\x1a".as_slice(),
        &map,
        &[0, 0, 1, 2],
    ]
    .concat();
    let image = Decode::new(&plain).run().unwrap();
    assert_eq!((image.width(), image.height(), image.color()), (2, 2, ColorType::Rgb));
    assert_eq!(image.as_u8().unwrap(), &expected);
    let packed = [
        b"id=ImageMagick version=1.0\nclass=PseudoClass colors=3 compression=RLE\ncolumns=2 rows=2 depth=8\n:\x1a"
            .as_slice(),
        &map,
        &[0, 1, 1, 0, 2, 0],
    ]
    .concat();
    assert_eq!(Decode::new(&packed).run().unwrap(), image);
    // depth 16 (what `magick -type Palette` writes by default): 16-bit map entries and 16-bit indices
    let wide_map: Vec<u8> = map.iter().flat_map(|&v| [v, v]).collect();
    let wide = [
        b"id=ImageMagick version=1.0\nclass=PseudoClass colors=3\ncolumns=2 rows=2 depth=16\n:\x1a".as_slice(),
        &wide_map,
        &[0, 0, 0, 0, 0, 1, 0, 2],
    ]
    .concat();
    let wide = Decode::new(&wide).run().unwrap();
    assert_eq!(wide.bits(), 16);
    assert_eq!(
        wide.samples_u16(),
        expected.iter().map(|&v| u16::from(v) * 257).collect::<Vec<_>>()
    );
    let bad_index = [
        b"id=ImageMagick version=1.0\nclass=PseudoClass colors=3\ncolumns=2 rows=2 depth=8\n:\x1a".as_slice(),
        &map,
        &[0, 0, 1, 9],
    ]
    .concat();
    assert!(matches!(
        Decode::new(&bad_index).run(),
        Err(imagia::Error::Corrupt { .. })
    ));
}

#[test]
fn tim_textures_round_trip_in_all_pixel_modes() {
    let levels = [0u8, 8, 66, 132, 255];
    let colour = |i: usize| [levels[i % 5], levels[i / 5 % 5], levels[i / 25 % 5]];
    for (w, h, colours, mode) in [(8usize, 3usize, 12usize, 0u8), (6, 4, 100, 1)] {
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| colour(i * 7 % colours)).collect();
        let img = Image::from_u8(w as u32, h as u32, ColorType::Rgb, rgb).unwrap();
        let bytes = img.encode(Encode::Tim).unwrap();
        assert_eq!(bytes[4], mode | 8, "{colours} colours");
        assert_eq!(round_trip(Encode::Tim, &img), img, "{colours} colours");
    }
    let direct = image(5, 3, 8, ColorType::Rgb, 6);
    assert_eq!(direct.encode(Encode::Tim).unwrap()[4], 3);
    assert_eq!(round_trip(Encode::Tim, &direct), direct);
    let rgb: Vec<u8> = (0..5 * 2).flat_map(|i| colour(i % 3)).collect();
    let narrow = Image::from_u8(5, 2, ColorType::Rgb, rgb.clone()).unwrap();
    let padded = round_trip(Encode::Tim, &narrow);
    assert_eq!((padded.width(), padded.height()), (8, 2));
    assert_eq!(&padded.as_u8().unwrap()[..15], &rgb[..15]);
    assert_eq!(&padded.as_u8().unwrap()[21..24], &rgb[12..15]);
}

#[test]
fn utah_rle_round_trips_every_layout() {
    for (color, channels) in [
        (ColorType::Gray, 1),
        (ColorType::GrayAlpha, 2),
        (ColorType::Rgb, 3),
        (ColorType::Rgba, 4),
    ] {
        let (w, h) = (300usize, 5usize);
        let mut data: Vec<u8> = noise(w * h * channels, 255, 7).iter().map(|&v| v as u8).collect();
        for row in data.chunks_exact_mut(w * channels).skip(2).take(2) {
            row.fill(40);
        }
        let image = Image::from_u8(w as u32, h as u32, color, data).unwrap();
        let bytes = image.encode(Encode::UtahRle).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::UtahRle));
        assert_eq!(Decode::new(&bytes).run().unwrap(), image, "{color:?}");
        Decode::new(&bytes[..bytes.len() - 5]).run().unwrap_err();
    }
}

#[test]
fn utah_rle_reads_background_colour_map_and_comment() {
    let bytes: Vec<u8> = vec![
        0x52, 0xCC, 0, 0, 0, 0, 3, 0, 2, 0, 0x08, 1, 8, 3, 1, 0, 0, 0, 0, 0xFF, 0, 0, 0, 0x80, 0, 0, 0, 0x40, 3, 0,
        b'a', b'b', b'c', 0, 5, 2, 1, 0, 1, 0, 1, 1, 3, 1, 5, 0, 1, 0, 7, 0,
    ];
    assert_eq!(Format::detect(&bytes), Some(Format::UtahRle));
    let image = Decode::new(&bytes).run().unwrap();
    assert_eq!((image.width(), image.height(), image.color()), (3, 2, ColorType::Rgb));
    let lit = [255, 128, 64];
    let dark = [0, 0, 0];
    let expected: Vec<u8> = [dark, lit, dark, lit, dark, lit].concat();
    assert_eq!(image.as_u8().unwrap(), expected.as_slice());
}

#[test]
fn utah_rle_matches_imagemagick() {
    let data: Vec<u8> = noise(61 * 37 * 3, 255, 11)
        .iter()
        .map(|&v| (v / 16 * 16) as u8)
        .collect();
    let image = Image::from_u8(61, 37, ColorType::Rgb, data).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/utahrle");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("noise.rle");
    std::fs::write(&path, image.encode(Encode::UtahRle).unwrap()).unwrap();
    if let Ok(out) = crate::external::command("magick")
        .arg(&path)
        .args(["-depth", "8", "rgb:-"])
        .output()
        && out.status.success()
    {
        assert_eq!(out.stdout, image.as_u8().unwrap());
    }
}

#[test]
fn dr_halo_cut_round_trips() {
    let (w, h) = (200usize, 6usize);
    let mut data: Vec<u8> = noise(w * h, 255, 11).iter().map(|&v| v as u8).collect();
    data[w..2 * w].fill(9);
    data[2 * w + 10..2 * w + 150].fill(77);
    let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data).unwrap();
    let bytes = image.encode(Encode::Cut).unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Cut));
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    Decode::new(&bytes[..bytes.len() - 3]).run().unwrap_err();
    Image::from_u8(2, 2, ColorType::Rgb, vec![0; 12])
        .unwrap()
        .encode(Encode::Cut)
        .unwrap_err();
}

#[test]
fn dr_halo_cut_reads_hand_built_file() {
    let hand: Vec<u8> = vec![5, 0, 2, 0, 0, 0, 7, 0, 3, 1, 2, 3, 0x82, 7, 0, 3, 0, 0x85, 4, 0];
    assert_eq!(Format::detect(&hand), Some(Format::Cut));
    let image = Decode::new(&hand).run().unwrap();
    assert_eq!(image.as_u8().unwrap(), [1, 2, 3, 7, 7, 4, 4, 4, 4, 4]);
}

#[test]
fn xcursor_round_trips() {
    let (w, h) = (9usize, 5usize);
    let mut data = Vec::new();
    for i in 0..w * h {
        let alpha = [0u8, 255, 255, 255][i % 4];
        let (r, g, b) = if alpha == 0 {
            (0, 0, 0)
        } else {
            (i as u8 * 5, 200, 255 - i as u8)
        };
        data.extend_from_slice(&[r, g, b, alpha]);
    }
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgba, data).unwrap();
    let bytes = image.encode(Encode::Xcursor).unwrap();
    assert!(bytes.starts_with(b"Xcur"));
    assert_eq!(Format::detect(&bytes), Some(Format::Xcursor));
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();
    let rgb = Image::from_u8(2, 1, ColorType::Rgb, vec![1, 2, 3, 4, 5, 6]).unwrap();
    let decoded = Decode::new(&rgb.encode(Encode::Xcursor).unwrap()).run().unwrap();
    assert_eq!(decoded.as_u8().unwrap(), [1, 2, 3, 255, 4, 5, 6, 255]);
    Image::from_u8(2, 2, ColorType::Gray, vec![0; 4])
        .unwrap()
        .encode(Encode::Xcursor)
        .unwrap_err();
}

#[test]
fn xcursor_reads_hand_built_file_and_unpremultiplies() {
    let mut hand = b"Xcur".to_vec();
    for value in [16u32, 0x1_0000, 2, 0xFFFD_0001, 0, 100, 0xFFFD_0002, 24, 40] {
        hand.extend_from_slice(&value.to_le_bytes());
    }
    for value in [36u32, 0xFFFD_0002, 24, 1, 2, 1, 1, 1, 50] {
        hand.extend_from_slice(&value.to_le_bytes());
    }
    hand.extend_from_slice(&[50, 100, 25, 128, 0, 0, 0, 0]);
    let image = Decode::new(&hand).run().unwrap();
    assert_eq!(image.as_u8().unwrap(), [50, 199, 100, 128, 0, 0, 0, 0]);
}

#[test]
fn xcursor_animation_frames_round_trip() {
    let a = Image::from_u8(2, 1, ColorType::Rgba, vec![10, 20, 30, 255, 40, 50, 60, 255]).unwrap();
    let b = Image::from_u8(1, 3, ColorType::Rgb, vec![1, 2, 3, 4, 5, 6, 7, 8, 9]).unwrap();
    let frames = vec![
        Frame {
            image: a.clone(),
            delay_ms: 50,
        },
        Frame {
            image: b,
            delay_ms: 120,
        },
    ];
    let bytes = imagia::encode_frames(&frames, Encode::Xcursor, 0).unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Xcursor));
    assert_eq!(Decode::new(&bytes).run().unwrap(), a);
    let decoded = Decode::new(&bytes).frames().unwrap();
    assert_eq!(decoded.len(), 2);
    assert_eq!(decoded[0], frames[0]);
    assert_eq!(decoded[1].delay_ms, 120);
    assert_eq!((decoded[1].image.width(), decoded[1].image.height()), (1, 3));
    assert_eq!(
        decoded[1].image.as_u8().unwrap(),
        [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255]
    );
    imagia::encode_frames(&[], Encode::Xcursor, 0).unwrap_err();
}

#[test]
fn softimage_round_trips() {
    let (w, h) = (300usize, 4usize);
    let mut data = Vec::new();
    for i in 0..w * h {
        let flat = (i / 7) % 2 == 0;
        let v = if flat { 40 } else { (i * 13) as u8 };
        data.extend_from_slice(&[v, v ^ 0x55, 200, if flat { 255 } else { v }]);
    }
    let rgba = Image::from_u8(w as u32, h as u32, ColorType::Rgba, data.clone()).unwrap();
    let bytes = rgba.encode(Encode::Softimage).unwrap();
    assert!(bytes.starts_with(&[0x53, 0x80, 0xF6, 0x34]));
    assert_eq!(&bytes[88..92], b"PICT");
    assert_eq!(Format::detect(&bytes), Some(Format::Softimage));
    assert_eq!(Decode::new(&bytes).run().unwrap(), rgba);
    Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();

    let rgb_data: Vec<u8> = data.as_chunks::<4>().0.iter().flat_map(|p| p[..3].to_vec()).collect();
    let rgb = Image::from_u8(w as u32, h as u32, ColorType::Rgb, rgb_data).unwrap();
    let decoded = Decode::new(&rgb.encode(Encode::Softimage).unwrap()).run().unwrap();
    assert_eq!(decoded, rgb);
    Image::from_u8(2, 2, ColorType::Gray, vec![0; 4])
        .unwrap()
        .encode(Encode::Softimage)
        .unwrap_err();
}

#[test]
fn softimage_reads_hand_built_packets() {
    let mut hand = vec![0x53, 0x80, 0xF6, 0x34];
    hand.extend_from_slice(&3.71f32.to_be_bytes());
    hand.extend_from_slice(&[0; 80]);
    hand.extend_from_slice(b"PICT");
    hand.extend_from_slice(&[0, 3, 0, 2]);
    hand.extend_from_slice(&1.0f32.to_be_bytes());
    hand.extend_from_slice(&[0, 3, 0, 0]);
    hand.extend_from_slice(&[1, 8, 0, 0xE0, 0, 8, 1, 0x10]);
    for alpha in [9u8, 8] {
        hand.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9]);
        hand.extend_from_slice(&[3, alpha]);
    }
    let image = Decode::new(&hand).run().unwrap();
    assert_eq!((image.width(), image.height(), image.color()), (3, 2, ColorType::Rgba));
    assert_eq!(
        image.as_u8().unwrap(),
        [1, 2, 3, 9, 4, 5, 6, 9, 7, 8, 9, 9, 1, 2, 3, 8, 4, 5, 6, 8, 7, 8, 9, 8]
    );
}

#[test]
fn rla_round_trips() {
    let (w, h) = (300usize, 5usize);
    let mut data = Vec::new();
    for i in 0..w * h {
        let flat = (i / 9) % 2 == 0;
        let v = if flat { 90 } else { (i * 7) as u8 };
        data.extend_from_slice(&[v, v ^ 0x33, 17, if flat { 255 } else { v }]);
    }
    let rgba = Image::from_u8(w as u32, h as u32, ColorType::Rgba, data.clone()).unwrap();
    let bytes = rgba.encode(Encode::Rla).unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Rla));
    assert_eq!(Decode::new(&bytes).run().unwrap(), rgba);
    Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();

    let rgb_data: Vec<u8> = data.as_chunks::<4>().0.iter().flat_map(|p| p[..3].to_vec()).collect();
    let rgb = Image::from_u8(w as u32, h as u32, ColorType::Rgb, rgb_data).unwrap();
    assert_eq!(Decode::new(&rgb.encode(Encode::Rla).unwrap()).run().unwrap(), rgb);

    let gray_data: Vec<u8> = data.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
    let gray = Image::from_u8(w as u32, h as u32, ColorType::Gray, gray_data).unwrap();
    assert_eq!(Decode::new(&gray.encode(Encode::Rla).unwrap()).run().unwrap(), gray);

    let gray_alpha_data: Vec<u8> = data.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[3]]).collect();
    let gray_alpha = Image::from_u8(w as u32, h as u32, ColorType::GrayAlpha, gray_alpha_data).unwrap();
    assert_eq!(
        Decode::new(&gray_alpha.encode(Encode::Rla).unwrap()).run().unwrap(),
        gray_alpha
    );

    for bits in [10, 16] {
        let wide_data: Vec<u16> = data.iter().map(|&v| (u16::from(v) * 257) >> (16 - bits)).collect();
        let wide = Image::from_u16(w as u32, h as u32, bits, ColorType::Rgba, wide_data).unwrap();
        assert_eq!(
            Decode::new(&wide.encode(Encode::Rla).unwrap()).run().unwrap(),
            wide,
            "{bits}"
        );
    }
}

#[test]
fn rla_reads_hand_built_file_bottom_row_first() {
    let mut header = vec![0u8; 740];
    for (at, v) in [(2, 2u16), (6, 1), (10, 2), (14, 1), (20, 3), (26, 0xFFFE), (658, 8)] {
        header[at..at + 2].copy_from_slice(&v.to_be_bytes());
    }
    let table = 740 + 8;
    let mut body = Vec::new();
    let mut offsets = Vec::new();
    for (red, green, blue) in [([10u8, 20, 30], 5u8, 6u8), ([40, 50, 60], 7, 8)] {
        offsets.extend_from_slice(&((table + body.len()) as i32).to_be_bytes());
        body.extend_from_slice(&[0, 4, 0xFD, red[0], red[1], red[2]]);
        body.extend_from_slice(&[0, 2, 2, green]);
        body.extend_from_slice(&[0, 2, 2, blue]);
    }
    let mut file = header;
    file.extend_from_slice(&offsets);
    file.extend_from_slice(&body);
    assert_eq!(Format::detect(&file), Some(Format::Rla));
    let image = Decode::new(&file).run().unwrap();
    assert_eq!((image.width(), image.height(), image.color()), (3, 2, ColorType::Rgb));
    assert_eq!(
        image.as_u8().unwrap(),
        [40, 7, 8, 50, 7, 8, 60, 7, 8, 10, 5, 6, 20, 5, 6, 30, 5, 6]
    );
}

#[test]
fn msp_round_trips() {
    let (w, h) = (83usize, 6usize);
    let bits: Vec<u8> = (0..w * h)
        .map(|i| {
            if i / w < 3 {
                u8::from(i % 29 < 17)
            } else {
                u8::from((i * 7 + i / 5) % 3 == 0)
            }
        })
        .collect();
    let image = Image::new(w as u32, h as u32, 1, ColorType::Gray, Pixels::U8(bits)).unwrap();
    let bytes = image.encode(Encode::Msp).unwrap();
    assert_eq!(&bytes[..4], b"LinS");
    assert_eq!(Format::detect(&bytes), Some(Format::Msp));
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();

    let blank = Image::new(300, 2, 1, ColorType::Gray, Pixels::U8(vec![1; 600])).unwrap();
    let bytes = blank.encode(Encode::Msp).unwrap();
    assert!(bytes.len() < 32 + 4 + 2 * 8);
    assert_eq!(Decode::new(&bytes).run().unwrap(), blank);

    let eight = Image::from_u8(2, 2, ColorType::Gray, vec![0, 1, 2, 3]).unwrap();
    eight.encode(Encode::Msp).unwrap_err();
}

#[test]
fn msp_reads_hand_built_versions() {
    let header = |magic: &[u8; 4]| {
        let mut h = vec![0u8; 32];
        h[..4].copy_from_slice(magic);
        h[4..6].copy_from_slice(&10u16.to_le_bytes());
        h[6..8].copy_from_slice(&2u16.to_le_bytes());
        h
    };
    let mut v1 = header(b"DanM");
    v1.extend_from_slice(&[0b1010_1010, 0b1100_0000, 0b0000_0000, 0b0100_0000]);
    assert_eq!(Format::detect(&v1), Some(Format::Msp));
    let image = Decode::new(&v1).run().unwrap();
    assert_eq!((image.width(), image.height(), image.bits()), (10, 2, 1));
    assert_eq!(
        image.as_u8().unwrap(),
        [1, 0, 1, 0, 1, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]
    );

    let mut v2 = header(b"LinS");
    v2.extend_from_slice(&[3, 0, 3, 0]);
    v2.extend_from_slice(&[2, 0xAA, 0xC0]);
    v2.extend_from_slice(&[0, 2, 0x00]);
    let image = Decode::new(&v2).run().unwrap();
    assert_eq!(
        image.as_u8().unwrap(),
        [1, 0, 1, 0, 1, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn ktx_round_trips() {
    let rgb: Vec<u8> = (0..5 * 3 * 3).map(|i| (i * 11 % 256) as u8).collect();
    let image = Image::from_u8(5, 3, ColorType::Rgb, rgb).unwrap();
    let bytes = image.encode(Encode::Ktx).unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Ktx));
    assert_eq!(bytes.len(), 64 + 4 + 16 * 3);
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
    Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();

    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgba] {
        let n = 7 * 2 * color.channels();
        let narrow = Image::from_u8(7, 2, color, (0..n).map(|i| (i * 5) as u8).collect()).unwrap();
        let bytes = narrow.encode(Encode::Ktx).unwrap();
        assert_eq!(Decode::new(&bytes).run().unwrap(), narrow);
        let wide = Image::from_u16(7, 2, 16, color, (0..n).map(|i| (i * 2001) as u16).collect()).unwrap();
        let bytes = wide.encode(Encode::Ktx).unwrap();
        assert_eq!(Decode::new(&bytes).run().unwrap(), wide);
    }
}

#[test]
fn ktx_reads_hand_built_big_endian_file() {
    let mut file = vec![0xAB, b'K', b'T', b'X', b' ', b'1', b'1', 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];
    let fields: [u32; 13] = [0x0403_0201, 0x1401, 1, 0x1907, 0x8051, 0x1907, 2, 2, 0, 0, 1, 1, 4];
    for value in fields {
        file.extend_from_slice(&value.to_be_bytes());
    }
    file.extend_from_slice(&[1, 2, 3, 4]);
    file.extend_from_slice(&16u32.to_be_bytes());
    file.extend_from_slice(&[10, 11, 12, 20, 21, 22, 0, 0]);
    file.extend_from_slice(&[30, 31, 32, 40, 41, 42, 0, 0]);
    assert_eq!(Format::detect(&file), Some(Format::Ktx));
    let image = Decode::new(&file).run().unwrap();
    assert_eq!((image.width(), image.height(), image.bits()), (2, 2, 8));
    assert_eq!(image.as_u8().unwrap(), [10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 42]);
}

#[test]
fn neochrome_round_trips_all_resolutions() {
    for (w, h, colours) in [(320u32, 200u32, 16usize), (640, 200, 4), (640, 400, 2)] {
        let levels = [0u8, 36, 73, 109, 146, 182, 219, 255];
        let rgb: Vec<u8> = (0..(w * h) as usize)
            .flat_map(|i| {
                let c = (i / 3 + i / w as usize) % colours;
                [levels[c % 8], levels[(c * 3) % 8], levels[(c * 5) % 8]]
            })
            .collect();
        let img = Image::from_u8(w, h, ColorType::Rgb, rgb).unwrap();
        assert_eq!(round_trip(Encode::Neochrome, &img), img, "{w}x{h}");
        assert_eq!(img.encode(Encode::Neochrome).unwrap().len(), 32128);
    }
    image(320, 200, 8, ColorType::Rgb, 3)
        .encode(Encode::Neochrome)
        .unwrap_err();
    image(100, 100, 8, ColorType::Rgb, 3)
        .encode(Encode::Neochrome)
        .unwrap_err();
    assert_eq!(imagia::Format::from_extension("neo"), Some(imagia::Format::Neochrome));
}

#[test]
fn neochrome_reads_hand_built_ste_file() {
    let mut file = vec![0u8; 32128];
    file[3] = 2;
    file[4..6].copy_from_slice(&0x0000u16.to_be_bytes());
    file[6..8].copy_from_slice(&0x0F00u16.to_be_bytes());
    file[36..40].copy_from_slice(b"TEST");
    file[128] = 0x80;
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height()), (640, 400));
    let samples = img.as_u8().unwrap();
    assert_eq!(&samples[..3], &[255, 0, 0]);
    assert_eq!(&samples[3..6], &[0, 0, 0]);
    assert_eq!(imagia::Format::detect(&file), Some(imagia::Format::Neochrome));
}

#[test]
fn vtf_round_trips() {
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
        let n = 5 * 3 * color.channels();
        let image = Image::from_u8(5, 3, color, (0..n).map(|i| (i * 13 + 1) as u8).collect()).unwrap();
        let bytes = image.encode(Encode::Vtf).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Vtf));
        assert_eq!(bytes.len(), 80 + n);
        assert_eq!(Decode::new(&bytes).run().unwrap(), image);
        Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();
    }
}

#[test]
fn vtf_reads_hand_built_file_with_mips_and_thumbnail() {
    let mut file = Vec::new();
    file.extend_from_slice(b"VTF\0");
    for value in [7u32, 1, 64] {
        file.extend_from_slice(&value.to_le_bytes());
    }
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&0u16.to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&[0; 12]);
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&1.0f32.to_le_bytes());
    file.extend_from_slice(&3i32.to_le_bytes());
    file.push(2);
    file.extend_from_slice(&13i32.to_le_bytes());
    file.extend_from_slice(&[4, 4]);
    file.resize(64, 0);
    file.extend_from_slice(&[0xAA; 8]);
    file.extend_from_slice(&[9, 8, 7]);
    file.extend_from_slice(&[3, 2, 1, 6, 5, 4, 9, 8, 7, 12, 11, 10]);
    assert_eq!(Format::detect(&file), Some(Format::Vtf));
    let image = Decode::new(&file).run().unwrap();
    assert_eq!((image.width(), image.height(), image.color()), (2, 2, ColorType::Rgb));
    assert_eq!(image.as_u8().unwrap(), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
}

fn vtf_header_71(w: u16, h: u16, format: i32) -> Vec<u8> {
    let mut file = Vec::new();
    file.extend_from_slice(b"VTF\0");
    for value in [7u32, 1, 64] {
        file.extend_from_slice(&value.to_le_bytes());
    }
    file.extend_from_slice(&w.to_le_bytes());
    file.extend_from_slice(&h.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&0u16.to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&[0; 12]);
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&1.0f32.to_le_bytes());
    file.extend_from_slice(&format.to_le_bytes());
    file.push(1);
    file.extend_from_slice(&(-1i32).to_le_bytes());
    file.extend_from_slice(&[0, 0]);
    file.resize(64, 0);
    file
}

#[test]
fn vtf_decodes_dxt_formats() {
    let red_block = [0x00, 0xF8, 0x00, 0x00, 0, 0, 0, 0];

    let mut dxt1 = vtf_header_71(4, 4, 13);
    dxt1.extend_from_slice(&red_block);
    let image = Decode::new(&dxt1).run().unwrap();
    assert_eq!((image.width(), image.height(), image.color()), (4, 4, ColorType::Rgb));
    assert!(
        image
            .as_u8()
            .unwrap()
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0])
    );

    let mut dxt5 = vtf_header_71(4, 4, 15);
    dxt5.extend_from_slice(&[128, 0, 0, 0, 0, 0, 0, 0]);
    dxt5.extend_from_slice(&red_block);
    let image = Decode::new(&dxt5).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgba);
    assert!(
        image
            .as_u8()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0, 128])
    );

    let mut dxt3 = vtf_header_71(4, 4, 14);
    dxt3.extend_from_slice(&[0xFF; 8]);
    dxt3.extend_from_slice(&red_block);
    let image = Decode::new(&dxt3).run().unwrap();
    assert!(
        image
            .as_u8()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0, 255])
    );

    Decode::new(&dxt5[..dxt5.len() - 1]).run().unwrap_err();
}

#[test]
fn gimppat_round_trips_all_colour_types() {
    for (color, seed) in [
        (ColorType::Gray, 1),
        (ColorType::GrayAlpha, 2),
        (ColorType::Rgb, 3),
        (ColorType::Rgba, 4),
    ] {
        let img = image(13, 7, 8, color, seed);
        assert_eq!(round_trip(Encode::GimpPat, &img), img, "{color:?}");
    }
    image(4, 4, 16, ColorType::Rgb, 5).encode(Encode::GimpPat).unwrap_err();
    assert_eq!(Format::from_extension("pat"), Some(Format::GimpPat));
}

#[test]
fn gimppat_reads_hand_built_file_with_long_name() {
    let name = b"A long pattern name\0";
    let mut file = Vec::new();
    for value in [(24 + name.len()) as u32, 1, 2, 1, 3] {
        file.extend_from_slice(&value.to_be_bytes());
    }
    file.extend_from_slice(b"GPAT");
    file.extend_from_slice(name);
    file.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
    assert_eq!(Format::detect(&file), Some(Format::GimpPat));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (2, 1, ColorType::Rgb));
    assert_eq!(img.as_u8().unwrap(), [1, 2, 3, 4, 5, 6]);
    Decode::new(&file[..file.len() - 1]).run().unwrap_err();
}

#[test]
fn gimpbrush_round_trips_gray_and_rgba() {
    for (color, seed) in [(ColorType::Gray, 1), (ColorType::Rgba, 2)] {
        let img = image(9, 6, 8, color, seed);
        assert_eq!(round_trip(Encode::GimpBrush, &img), img, "{color:?}");
    }
    image(4, 4, 8, ColorType::Rgb, 3).encode(Encode::GimpBrush).unwrap_err();
    image(4, 4, 16, ColorType::Gray, 4)
        .encode(Encode::GimpBrush)
        .unwrap_err();
    assert_eq!(Format::from_extension("gbr"), Some(Format::GimpBrush));
}

#[test]
fn gimpbrush_reads_hand_built_file() {
    let name = b"Round brush\0";
    let mut file = Vec::new();
    for value in [(28 + name.len()) as u32, 2, 3, 1, 1] {
        file.extend_from_slice(&value.to_be_bytes());
    }
    file.extend_from_slice(b"GIMP");
    file.extend_from_slice(&25u32.to_be_bytes());
    file.extend_from_slice(name);
    file.extend_from_slice(&[10, 20, 30]);
    assert_eq!(Format::detect(&file), Some(Format::GimpBrush));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (3, 1, ColorType::Gray));
    assert_eq!(img.as_u8().unwrap(), [10, 20, 30]);
    Decode::new(&file[..file.len() - 1]).run().unwrap_err();
}

fn pkm_file(ext: (u16, u16), size: (u16, u16), blocks: &[[u8; 8]]) -> Vec<u8> {
    let mut file = b"PKM 10\0\0".to_vec();
    for value in [ext.0, ext.1, size.0, size.1] {
        file.extend_from_slice(&value.to_be_bytes());
    }
    for block in blocks {
        file.extend_from_slice(block);
    }
    file
}

#[test]
fn pkm_reads_individual_block() {
    let file = pkm_file((4, 4), (4, 4), &[[0x8F, 0x00, 0x44, 0x00, 0, 0, 0, 0]]);
    assert_eq!(Format::detect(&file), Some(Format::Pkm));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (4, 4, ColorType::Rgb));
    let pixels = img.as_u8().unwrap();
    assert_eq!(pixels[..3], [138, 2, 70]);
    assert_eq!(pixels[3 * 3..4 * 3], [255, 2, 70]);
    Decode::new(&file[..file.len() - 1]).run().unwrap_err();
}

#[test]
fn pkm_reads_differential_flipped_block_with_cropping() {
    let file = pkm_file(
        (4, 4),
        (3, 4),
        &[[(10 << 3) | 1, (31 << 3) | 4, 0x00, 0x03, 0, 0, 0, 8]],
    );
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height()), (3, 4));
    let pixels = img.as_u8().unwrap();
    assert_eq!(pixels[..3], [84, 255, 2]);
    let at = 9 * 3;
    assert_eq!(pixels[at..at + 3], [98, 230, 8]);
}

#[test]
fn pkm_round_trips_flat_image_within_tolerance() {
    let samples: Vec<u16> = (0..6 * 5).flat_map(|_| [100, 150, 200]).collect();
    let img = Image::from_samples(6, 5, 8, ColorType::Rgb, samples).unwrap();
    let back = round_trip(Encode::Pkm, &img);
    assert_eq!((back.width(), back.height(), back.color()), (6, 5, ColorType::Rgb));
    for (a, b) in img.as_u8().unwrap().iter().zip(back.as_u8().unwrap()) {
        assert!(a.abs_diff(*b) <= 8, "{a} vs {b}");
    }
    image(4, 4, 8, ColorType::Rgba, 5).encode(Encode::Pkm).unwrap_err();
    assert_eq!(Format::from_extension("pkm"), Some(Format::Pkm));
}

fn fli_file(magic: u16, w: u16, h: u16, chunks: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut frame = Vec::new();
    for (kind, data) in chunks {
        frame.extend_from_slice(&(data.len() as u32 + 6).to_le_bytes());
        frame.extend_from_slice(&kind.to_le_bytes());
        frame.extend_from_slice(data);
    }
    let mut file = vec![0u8; 128];
    file[4..6].copy_from_slice(&magic.to_le_bytes());
    file[6..8].copy_from_slice(&1u16.to_le_bytes());
    file[8..10].copy_from_slice(&w.to_le_bytes());
    file[10..12].copy_from_slice(&h.to_le_bytes());
    file[12..14].copy_from_slice(&8u16.to_le_bytes());
    file.extend_from_slice(&(16 + frame.len() as u32).to_le_bytes());
    file.extend_from_slice(&0xF1FAu16.to_le_bytes());
    file.extend_from_slice(&(chunks.len() as u16).to_le_bytes());
    file.extend_from_slice(&[0; 8]);
    file.extend_from_slice(&frame);
    let total = file.len() as u32;
    file[..4].copy_from_slice(&total.to_le_bytes());
    file
}

#[test]
fn fli_round_trips_palette_images() {
    let colours = [[0u8, 0, 0], [255, 0, 0], [0, 255, 0], [10, 20, 30], [200, 200, 50]];
    let rgb: Vec<u8> = (0..13 * 7)
        .flat_map(|i| colours[(i / 5 + i % 3) % colours.len()])
        .collect();
    let img = Image::from_u8(13, 7, ColorType::Rgb, rgb).unwrap();
    let bytes = img.encode(Encode::Fli).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize, bytes.len());
    assert_eq!(Format::detect(&bytes), Some(Format::Fli));
    assert_eq!(Decode::new(&bytes).run().unwrap(), img);
    Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();

    let flat = Image::from_u8(300, 2, ColorType::Gray, (0..600).map(|i| (i / 300) as u8).collect()).unwrap();
    let back = round_trip(Encode::Fli, &flat);
    assert_eq!((back.width(), back.height(), back.color()), (300, 2, ColorType::Rgb));
    assert_eq!(&back.as_u8().unwrap()[..3], &[0, 0, 0]);
    assert_eq!(&back.as_u8().unwrap()[300 * 3..300 * 3 + 3], &[1, 1, 1]);

    image(32, 32, 8, ColorType::Rgb, 9).encode(Encode::Fli).unwrap_err();
    assert_eq!(Format::from_extension("flc"), Some(Format::Fli));
}

#[test]
fn fli_reads_hand_built_files() {
    let mut palette = vec![1, 0, 1, 2];
    palette.extend_from_slice(&[63, 0, 0, 0, 63, 0]);
    let runs = vec![0, 3, 0, 0, 1, 0, 0xFE, 1, 2];
    let file = fli_file(0xAF11, 3, 2, &[(11, palette), (15, runs)]);
    assert_eq!(Format::detect(&file), Some(Format::Fli));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height()), (3, 2));
    let samples = img.as_u8().unwrap();
    assert_eq!(&samples[..9], &[0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(&samples[9..], &[0, 0, 0, 255, 0, 0, 0, 255, 0]);

    let mut palette = vec![1, 0, 1, 1];
    palette.extend_from_slice(&[18, 35, 1]);
    let mut runs = vec![0, 3, 0, 0, 1, 0, 0xFE, 1, 1];
    runs.push(0);
    let file = fli_file(0xAF11, 3, 2, &[(11, palette), (15, runs)]);
    let whole = Decode::new(&file[..]).run().unwrap();
    assert_eq!(
        &whole.as_u8().unwrap()[12..15],
        &[73, 142, 4],
        "6-bit entries by bit replication, as ffmpeg"
    );
    let cut = Decode::new(&file[..file.len() - 1]).run().unwrap();
    assert_eq!(cut, whole, "a chunk cut at the end of the file keeps the bytes present");

    let mut palette = vec![1, 0, 0, 2];
    palette.extend_from_slice(&[0, 0, 0, 7, 8, 9]);
    let file = fli_file(0xAF12, 2, 1, &[(4, palette), (16, vec![1, 0])]);
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!(img.as_u8().unwrap(), [7, 8, 9, 0, 0, 0]);
}

#[test]
fn nrrd_round_trips() {
    for (bits, color) in [
        (8, ColorType::Gray),
        (8, ColorType::GrayAlpha),
        (8, ColorType::Rgb),
        (8, ColorType::Rgba),
        (16, ColorType::Gray),
        (16, ColorType::Rgb),
    ] {
        let img = image(9, 5, bits, color, 21);
        let bytes = img.encode(Encode::Nrrd).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Nrrd));
        assert_eq!(round_trip(Encode::Nrrd, &img), img);
        Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();
    }
    assert_eq!(Format::from_extension("nrrd"), Some(Format::Nrrd));
}

#[test]
fn nrrd_reads_hand_built_files() {
    let mut file = b"NRRD0005\n# comment\ntype: unsigned short\ndimension: 2\nsizes: 2 1\nendian: big\nencoding: raw\nspace: left-posterior-superior\n\n".to_vec();
    file.extend_from_slice(&[0x01, 0x02, 0xAB, 0xCD]);
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!(
        (img.width(), img.height(), img.bits(), img.color()),
        (2, 1, 16, ColorType::Gray)
    );
    assert_eq!(img.as_u16().unwrap(), [0x0102, 0xABCD]);

    let mut file = b"NRRD0004\ntype: uchar\ndimension: 3\nsizes: 3 2 1\nencoding: raw\n\n".to_vec();
    file.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (2, 1, ColorType::Rgb));
    assert_eq!(img.as_u8().unwrap(), [1, 2, 3, 4, 5, 6]);

    let gzip = b"NRRD0004\ntype: uchar\ndimension: 2\nsizes: 2 1\nencoding: gzip\n\nxx".to_vec();
    Decode::new(&gzip[..]).run().unwrap_err();
}

#[test]
fn nrrd_reads_gzip_and_ascii() {
    let samples = [1u8, 2, 3, 4, 5, 6];
    let mut deflated = vec![1, 6, 0, 0xF9, 0xFF];
    deflated.extend_from_slice(&samples);
    let mut file = b"NRRD0004\ntype: uchar\ndimension: 3\nsizes: 3 2 1\nencoding: gzip\n\n".to_vec();
    file.extend_from_slice(&[0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3]);
    file.extend_from_slice(&deflated);
    file.extend_from_slice(&[0; 8]);
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (2, 1, ColorType::Rgb));
    assert_eq!(img.as_u8().unwrap(), samples);

    let file = b"NRRD0004\ntype: ushort\ndimension: 2\nsizes: 2 2\nencoding: ascii\n\n1 65535\n300 0\n".to_vec();
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.bits()), (2, 2, 16));
    assert_eq!(img.as_u16().unwrap(), [1, 65535, 300, 0]);

    let short = b"NRRD0004\ntype: uchar\ndimension: 2\nsizes: 2 2\nencoding: ascii\n\n1 2 3".to_vec();
    Decode::new(&short[..]).run().unwrap_err();
}

#[test]
fn biorad_round_trips_gray() {
    for bits in [8, 16] {
        let img = image(11, 7, bits, ColorType::Gray, 31);
        let bytes = img.encode(Encode::Biorad).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Biorad), "{bits}");
        assert_eq!(round_trip(Encode::Biorad, &img), img, "{bits}");
        Decode::new(&bytes[..bytes.len() - 1]).run().unwrap_err();
    }
    image(4, 4, 8, ColorType::Rgb, 32).encode(Encode::Biorad).unwrap_err();
}

#[test]
fn biorad_reads_first_image_of_stack() {
    let mut file = vec![0u8; 76];
    file[0..2].copy_from_slice(&3u16.to_le_bytes());
    file[2..4].copy_from_slice(&2u16.to_le_bytes());
    file[4..6].copy_from_slice(&2u16.to_le_bytes());
    file[14..16].copy_from_slice(&1u16.to_le_bytes());
    file[54..56].copy_from_slice(&12345u16.to_le_bytes());
    file.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
    file.extend_from_slice(&[9, 9, 9, 9, 9, 9]);
    assert_eq!(Format::detect(&file), Some(Format::Biorad));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (3, 2, ColorType::Gray));
    assert_eq!(img.as_u8().unwrap(), [1, 2, 3, 4, 5, 6]);
    file[14] = 2;
    Decode::new(&file[..]).run().unwrap_err();
}

#[test]
fn artstudio_round_trips_through_the_c64_palette() {
    let mut file = vec![0u8; 9009];
    file[1] = 0x20;
    for (i, b) in noise(8000, 255, 41).into_iter().enumerate() {
        file[2 + i] = b as u8;
    }
    for (i, b) in noise(1000, 255, 42).into_iter().enumerate() {
        file[8002 + i] = b as u8;
    }
    assert_eq!(Format::detect(&file), Some(Format::ArtStudio));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (320, 200, ColorType::Rgb));
    assert_eq!(round_trip(Encode::ArtStudio, &img), img);
    image(320, 200, 8, ColorType::Rgb, 2)
        .encode(Encode::ArtStudio)
        .unwrap_err();
    image(160, 200, 8, ColorType::Rgb, 2)
        .encode(Encode::ArtStudio)
        .unwrap_err();
}

#[test]
fn artstudio_reads_a_hand_built_cell_and_the_short_size() {
    let mut file = vec![0u8; 9002];
    file[1] = 0x20;
    file[2] = 0b1000_0001;
    file[8002] = 0x12;
    assert_eq!(Format::detect(&file), Some(Format::ArtStudio));
    let img = Decode::new(&file[..]).run().unwrap();
    let pixels = img.as_u8().unwrap();
    assert_eq!(pixels[..3], [0xFF, 0xFF, 0xFF]);
    assert_eq!(pixels[3..6], [0x68, 0x37, 0x2B]);
    assert_eq!(pixels[21..24], [0xFF, 0xFF, 0xFF]);
    file.truncate(9001);
    Decode::new(&file[..]).format(Format::ArtStudio).run().unwrap_err();
}

#[test]
fn doodle_round_trips_through_the_c64_palette() {
    let mut file = vec![0u8; 9218];
    file[1] = 0x5C;
    for (i, b) in noise(1000, 255, 51).into_iter().enumerate() {
        file[2 + i] = b as u8;
    }
    for (i, b) in noise(8000, 255, 52).into_iter().enumerate() {
        file[1026 + i] = b as u8;
    }
    assert_eq!(Format::detect(&file), Some(Format::Doodle));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (320, 200, ColorType::Rgb));
    assert_eq!(round_trip(Encode::Doodle, &img), img);
    image(320, 200, 8, ColorType::Rgb, 2)
        .encode(Encode::Doodle)
        .unwrap_err();
    image(160, 200, 8, ColorType::Rgb, 2)
        .encode(Encode::Doodle)
        .unwrap_err();
}

#[test]
fn doodle_reads_a_hand_built_cell() {
    let mut file = vec![0u8; 9218];
    file[1] = 0x5C;
    file[2] = 0x12;
    file[1026] = 0b1000_0001;
    let img = Decode::new(&file[..]).run().unwrap();
    let pixels = img.as_u8().unwrap();
    assert_eq!(pixels[..3], [0xFF, 0xFF, 0xFF]);
    assert_eq!(pixels[3..6], [0x68, 0x37, 0x2B]);
    assert_eq!(pixels[21..24], [0xFF, 0xFF, 0xFF]);
    file.truncate(9217);
    Decode::new(&file[..]).format(Format::Doodle).run().unwrap_err();
}

fn msx_file() -> Vec<u8> {
    let mut file = vec![0u8; 7 + 0x3800];
    file[..7].copy_from_slice(&[0xFE, 0x00, 0x00, 0xFF, 0x37, 0x00, 0x00]);
    file
}

#[test]
fn msx_round_trips_through_the_tms9918_palette() {
    let mut file = msx_file();
    for i in 0..768 {
        file[7 + 0x1800 + i] = (i % 256) as u8;
    }
    for (i, b) in noise(0x1800, 255, 61).into_iter().enumerate() {
        file[7 + i] = b as u8;
    }
    for (i, b) in noise(0x1800, 255, 62).into_iter().enumerate() {
        file[7 + 0x2000 + i] = b as u8;
    }
    assert_eq!(Format::detect(&file), Some(Format::Msx));
    let img = Decode::new(&file[..]).run().unwrap();
    assert_eq!((img.width(), img.height(), img.color()), (256, 192, ColorType::Rgb));
    assert_eq!(round_trip(Encode::Msx, &img), img);
    image(256, 192, 8, ColorType::Rgb, 2).encode(Encode::Msx).unwrap_err();
    image(320, 192, 8, ColorType::Rgb, 2).encode(Encode::Msx).unwrap_err();
}

#[test]
fn msx_reads_a_hand_built_row_and_the_name_table() {
    let mut file = msx_file();
    file[7 + 8] = 0b1000_0001;
    file[7 + 0x2000 + 8] = 0xF4;
    file[7 + 0x1800] = 1;
    let img = Decode::new(&file[..]).run().unwrap();
    let pixels = img.as_u8().unwrap();
    assert_eq!(pixels[..3], [0xFF, 0xFF, 0xFF]);
    assert_eq!(pixels[3..6], [0x54, 0x55, 0xED]);
    assert_eq!(pixels[21..24], [0xFF, 0xFF, 0xFF]);
    file.truncate(7 + 0x37FF);
    Decode::new(&file[..]).format(Format::Msx).run().unwrap_err();
}
