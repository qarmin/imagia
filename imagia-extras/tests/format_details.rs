//! Format details checked on hand-built files and encoder outputs: PGX byte orders and signed samples, XWD masks and colour maps, MIFF compressions it must refuse, XPM names and transparency, PCX and SGI runs.
#![cfg(all(
    feature = "pgx",
    feature = "xwd",
    feature = "miff",
    feature = "xpm",
    feature = "pcx",
    feature = "sgi"
))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::try_decode;
use imagia::{ColorType, Image, Pixels};
use imagia_extras::{pcx, sgi, xpm, xwd};

fn noise_image(width: u32, height: u32, color: ColorType, seed: u32) -> Image {
    let mut state = seed | 1;
    let samples = (0..width as usize * height as usize * color.channels())
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state % 256) as u8
        })
        .collect();
    Image::from_u8(width, height, color, samples).unwrap()
}

fn reread(bytes: &[u8]) -> Image {
    try_decode(bytes).unwrap()
}

#[test]
fn pgx_reads_both_byte_orders_and_shifts_signed_samples() {
    let big = try_decode(b"PG ML + 12 2 1\n\x0f\xff\x01\x02").unwrap();
    assert_eq!(
        (big.bits(), big.pixels()),
        (12, &imagia::Pixels::U16(vec![0x0fff, 0x0102]))
    );
    let little = try_decode(b"PG LM + 16 1 1\r\n\x02\x01").unwrap();
    assert_eq!(little.pixels(), &imagia::Pixels::U16(vec![0x0102]));
    let signed = try_decode(b"PG ML - 8 3 1\n\x80\x00\x7f").unwrap();
    assert_eq!(signed.pixels(), &imagia::Pixels::U8(vec![0, 128, 255]));
    let signed12 = try_decode(b"PG LM - 12 2 1\n\x00\xf8\xff\x07").unwrap();
    assert_eq!(signed12.pixels(), &imagia::Pixels::U16(vec![0, 4095]));
    assert!(matches!(
        try_decode(b"PG ML - 12 1 1\n\x10\x00"),
        Err(imagia::Error::Corrupt { .. })
    ));
    assert!(matches!(
        try_decode(b"PG ML + 12 1 1\n\x20\x00"),
        Err(imagia::Error::Corrupt { .. })
    ));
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
    assert_eq!(try_decode(&rgb565).unwrap().as_u8().unwrap(), [0, 0, 255, 0, 255, 0]);
    let palette = dump(3, 8, 3, [0; 3], &[[0, 0, 0], [65535, 0, 0], [0, 0, 65535]], &[2, 1, 0]);
    assert_eq!(
        try_decode(&palette).unwrap().as_u8().unwrap(),
        [0, 0, 255, 255, 0, 0, 0, 0, 0]
    );
    let gray = dump(2, 8, 3, [0; 3], &[[0, 0, 0], [65535, 65535, 65535]], &[1, 0]);
    let decoded = try_decode(&gray).unwrap();
    assert_eq!((decoded.channels(), decoded.as_u8().unwrap()), (1, &[255u8, 0][..]));
}

#[test]
fn xwd_pixels_are_opaque_for_readers_that_take_the_unused_byte_for_alpha() {
    let image = Image::from_u8(2, 1, ColorType::Rgb, vec![1, 2, 3, 40, 50, 60]).unwrap();
    let file = xwd::encode(&image).unwrap();
    assert!(file.ends_with(&[0xFF, 1, 2, 3, 0xFF, 40, 50, 60]));
    assert_eq!(try_decode(&file).unwrap(), image);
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
    let image = try_decode(&file("", &[0x12, 0x34, 0xFF, 0xFF])).unwrap();
    assert_eq!((image.width(), image.bits(), image.channels()), (2, 16, 1));
    assert_eq!(image.pixels(), &imagia::Pixels::U16(vec![0x1234, 0xFFFF]));
    assert!(matches!(
        try_decode(&file("compression=BZip", &[0; 4])),
        Err(imagia::Error::Corrupt { .. })
    ));
    assert!(matches!(
        try_decode(&file("compression=LZMA", &[0; 4])),
        Err(imagia::Error::Corrupt { .. })
    ));
    assert!(matches!(
        try_decode(&file("compression=JPEG", &[0; 4])),
        Err(imagia::Error::Unsupported { .. })
    ));
    assert!(matches!(
        try_decode(&file("", &[0; 3])),
        Err(imagia::Error::Corrupt { .. })
    ));
}

#[test]
fn flat_images_use_sgi_and_pcx_runs() {
    let flat = Image::from_u8(300, 4, ColorType::Gray, vec![7; 1200]).unwrap();
    assert_eq!(reread(&sgi::encode(&flat).unwrap()), flat);
    assert_eq!(reread(&pcx::encode(&flat).unwrap()), flat);
}

#[test]
fn pcx_writes_bilevel_and_rgba() {
    let bits: Vec<u8> = (0..21 * 3).map(|i| u8::from(i % 3 == 0)).collect();
    let bilevel = Image::new(21, 3, 1, ColorType::Gray, Pixels::U8(bits)).unwrap();
    assert_eq!(reread(&pcx::encode(&bilevel).unwrap()), bilevel);
    let rgba = noise_image(9, 5, ColorType::Rgba, 3);
    assert_eq!(reread(&pcx::encode(&rgba).unwrap()), rgba);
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
    assert_eq!(reread(&xpm::encode(&img).unwrap()).as_u8().unwrap(), expected);
    let many = noise_image(90, 80, ColorType::Rgb, 5);
    assert_eq!(reread(&xpm::encode(&many).unwrap()), many, "two characters per pixel");
    xpm::encode(&noise_image(4, 4, ColorType::Rgba, 3)).unwrap_err();
    let text =
        b"/* XPM */\nstatic char *x[] = {\n\"2 1 2 1\",\n\"a c black\",\n\"b c #FFFF00000000 s sym\",\n\"ab\"\n};\n";
    assert_eq!(reread(text).as_u8().unwrap(), [0, 0, 0, 255, 0, 0]);
    try_decode(b"/* XPM */\n\"2 1 1 1\",\n\"a c nosuchcolour\",\n\"aa\"").unwrap_err();
}
