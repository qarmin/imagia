//! Header corner cases of the simple raster formats: channel masks, comments, odd bit widths, sizes that overflow.
#![cfg(all(feature = "bmp", feature = "dds", feature = "psd", feature = "pnm", feature = "gif"))]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Image, Limits};

fn samples(bytes: &[u8]) -> (ColorType, u8, Vec<u16>) {
    let image = Decode::new(bytes).run().unwrap();
    (image.color(), image.bits(), image.samples_u16())
}

fn bitfields_bmp(bpp: u16, masks: [u32; 4], pixel: &[u8]) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    out.extend_from_slice(&[0; 8]);
    for v in [14 + 56u32, 56, 1, 1] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&bpp.to_le_bytes());
    out.extend_from_slice(&3u32.to_le_bytes());
    out.extend_from_slice(&[0; 20]);
    out.extend(masks.iter().flat_map(|m| m.to_le_bytes()));
    out.extend_from_slice(pixel);
    out.resize(out.len().next_multiple_of(4) + 2, 0);
    out
}

#[test]
fn bmp_channels_without_a_mask_are_black_and_24_bits_have_no_alpha() {
    let no_green = bitfields_bmp(16, [0xF800, 0, 0x001F, 0], &[0xFF, 0xFF]);
    assert_eq!(samples(&no_green), (ColorType::Rgb, 8, vec![255, 0, 255]));
    let masks = [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000];
    let deep = bitfields_bmp(24, masks, &[3, 2, 1]);
    assert_eq!(samples(&deep), (ColorType::Rgb, 8, vec![1, 2, 3]));
    assert_eq!(imagia::info(&deep).unwrap().channels, 3);
    let with_alpha = bitfields_bmp(32, masks, &[3, 2, 1, 4]);
    assert_eq!(samples(&with_alpha), (ColorType::Rgba, 8, vec![1, 2, 3, 4]));
}

#[test]
fn psd_bitmaps_of_any_width_keep_every_row_in_place() {
    for width in [1u32, 7, 8, 9, 13] {
        let row = width.div_ceil(8) as usize;
        let data: Vec<u8> = (0..row * 3).map(|i| (i as u8).wrapping_mul(0x5D) ^ 0xA6).collect();
        let mut file = b"8BPS\0\x01\0\0\0\0\0\0\0\x01".to_vec();
        for v in [3, width] {
            file.extend_from_slice(&v.to_be_bytes());
        }
        file.extend_from_slice(&[0, 1, 0, 0]);
        file.extend_from_slice(&[0; 14]);
        file.extend_from_slice(&data);
        // in a bitmap 1 is black
        let expected: Vec<u16> = (0..3)
            .flat_map(|y| (0..width as usize).map(move |x| (y, x)))
            .map(|(y, x)| u16::from(data[y * row + x / 8] & (0x80 >> (x % 8)) == 0))
            .collect();
        assert_eq!(samples(&file), (ColorType::Gray, 1, expected), "width {width}");
    }
}

#[test]
fn dds_gray_with_alpha_keeps_its_eight_bits() {
    let image = Image::from_u8(3, 1, ColorType::GrayAlpha, vec![0, 255, 7, 8, 200, 100]).unwrap();
    assert_eq!(Decode::new(&image.encode(Encode::Dds).unwrap()).run().unwrap(), image);
}

#[test]
fn dds_sizes_that_overflow_are_refused() {
    let image = Image::from_u8(4, 4, ColorType::Rgba, vec![1; 64]).unwrap();
    let format = imagia::BlockFormat::Bc7;
    for how in [Encode::Dds, Encode::DdsBlock { format }] {
        let mut bytes = image.encode(how).unwrap();
        bytes[12..20].fill(0xFF);
        for strict in [false, true] {
            Decode::new(&bytes).strict(strict).run().unwrap_err();
            Decode::new(&bytes)
                .strict(strict)
                .limits(Limits::none())
                .run()
                .unwrap_err();
        }
    }
}

#[test]
fn dds_cube_map_without_face_flags_has_one_face() {
    let mut bytes = Image::from_u8(2, 1, ColorType::Gray, vec![5, 6])
        .unwrap()
        .encode(Encode::Dds)
        .unwrap();
    bytes[112..116].copy_from_slice(&0x200u32.to_le_bytes());
    let frames = Decode::new(&bytes).strict(true).frames().unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].image.samples_u16(), [5, 6]);
}

#[test]
fn pnm_comments_may_follow_a_number_directly() {
    let binary = b"P5#magic\n2#width\n1\n255#maxval\n\x07\x08";
    let plain = b"P2 2 1 9#maxval\n3#three\n9 # nine\n";
    let bitmap = b"P1\n3 2\n10#first row\n1\n# whole line 1\n0 1 0\n";
    for strict in [false, true] {
        let run = |bytes: &[u8]| Decode::new(bytes).strict(strict).run().unwrap();
        assert_eq!(run(binary).samples_u16(), [7, 8]);
        // maximum 9 is scaled to 4 bits
        assert_eq!(run(plain).samples_u16(), [5, 15]);
        assert_eq!(run(bitmap).samples_u16(), [0, 1, 0, 1, 0, 1]);
    }
}

#[test]
fn pnm_sizes_that_overflow_are_refused() {
    for header in [
        "P6\n4294967295 4294967295\n65535\n",
        "P3\n4294967295 4294967295\n255\n1 2 3\n",
        "PF\n4294967295 4294967295\n-1.0\n",
        "P7\nWIDTH 4294967295\nHEIGHT 4294967295\nDEPTH 4\nMAXVAL 65535\nENDHDR\n",
        "P5\n99999999999999999999 1\n255\n",
    ] {
        for strict in [false, true] {
            Decode::new(header.as_bytes()).strict(strict).run().unwrap_err();
        }
    }
}

#[test]
fn cut_ascii_and_float_pnm_report_the_rows_they_hold() {
    let extent = |bytes: &[u8]| {
        let extent = Decode::new(bytes).run_report().extent.unwrap();
        (extent.valid_rows, extent.total_rows, extent.bottom_up)
    };
    assert_eq!(extent(b"P2\n2 3\n9\n1 2\n3 4\n5"), (2, 3, false));
    assert_eq!(extent(b"P3\n1 3\n9\n1 2 3\n4 10 6\n7 8 9\n"), (1, 3, false));
    assert_eq!(extent(b"P1\n4 3\n0101\n10x1\n0000\n"), (1, 3, false));
    let mut float = b"Pf\n2 3\n-1.0\n".to_vec();
    float.extend([0.25f32; 3].iter().flat_map(|v| v.to_le_bytes()));
    assert_eq!(extent(&float), (1, 3, true));
}

/// Two frames on a logical screen of 0x0, which viewers size by the first frame.
#[test]
fn gif_animation_with_an_empty_screen_takes_the_size_of_its_first_frame() {
    let frame = |v: u8| imagia::Frame {
        image: Image::from_u8(5, 3, ColorType::Rgba, [v, v, v, 255].repeat(15)).unwrap(),
        delay_ms: 20,
    };
    let frames = [frame(10), frame(200)];
    let mut bytes = imagia::encode_frames(&frames, Encode::Gif, 0).unwrap();
    bytes[6..10].fill(0);
    let decoded = Decode::new(&bytes).frames().unwrap();
    assert_eq!(decoded.len(), 2);
    for (a, b) in decoded.iter().zip(&frames) {
        assert_eq!(a.image, b.image);
    }
}

#[test]
fn strict_psd_sizes_that_overflow_are_refused() {
    let gray = Image::from_u8(2, 2, ColorType::Gray, vec![1; 4]).unwrap();
    let mut file = gray.encode(Encode::Psd).unwrap();
    // channels, height, width and depth, then raw instead of run-length data
    file[12..24].fill(0xFF);
    file[38..40].fill(0);
    Decode::new(&file).strict(true).run().unwrap_err();
}
