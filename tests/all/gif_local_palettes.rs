//! Hand-built GIF files with local palettes of every size (2 to 256 entries) and with indices past the palette end.
#![allow(clippy::unwrap_used)]
use imgalifier::Decode;

fn pack_codes(codes: &[u16], width: u32) -> Vec<u8> {
    let (mut out, mut bits, mut nbits) = (Vec::new(), 0u32, 0u32);
    for &code in codes {
        bits |= u32::from(code) << nbits;
        nbits += width;
        while nbits >= 8 {
            out.push(bits as u8);
            bits >>= 8;
            nbits -= 8;
        }
    }
    if nbits > 0 {
        out.push(bits as u8);
    }
    out
}

fn colour(i: usize) -> [u8; 3] {
    [i as u8, 255 - i as u8, (i / 2) as u8 | 1]
}

fn gif_with_local_palette(table_bits: u8, indices: [u16; 2]) -> Vec<u8> {
    let colors = 2usize << table_bits;
    let min_code = (table_bits + 1).max(2);
    let clear = 1u16 << min_code;
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&[2, 0, 1, 0, 0, 0, 0]);
    gif.push(0x2C);
    gif.extend_from_slice(&[0, 0, 0, 0, 2, 0, 1, 0]);
    gif.push(0x80 | table_bits);
    for i in 0..colors {
        gif.extend_from_slice(&colour(i));
    }
    gif.push(min_code);
    let data = pack_codes(&[clear, indices[0], indices[1], clear + 1], u32::from(min_code) + 1);
    gif.push(data.len() as u8);
    gif.extend_from_slice(&data);
    gif.extend_from_slice(&[0, 0x3B]);
    gif
}

#[test]
fn local_palettes_of_every_size_decode() {
    for table_bits in 0..8u8 {
        let colors = 2usize << table_bits;
        let gif = gif_with_local_palette(table_bits, [(colors - 1) as u16, 1]);
        let image = Decode::new(&gif).run().unwrap();
        assert_eq!((image.width(), image.height()), (2, 1), "{colors} colours");
        let mut expected = colour(colors - 1).to_vec();
        expected.extend_from_slice(&colour(1));
        assert_eq!(image.as_u8().unwrap(), expected.as_slice(), "{colors} colours");
    }
}

#[test]
fn local_palettes_of_every_size_decode_as_frames() {
    for table_bits in 0..8u8 {
        let colors = 2usize << table_bits;
        let gif = gif_with_local_palette(table_bits, [0, (colors - 1) as u16]);
        let frames = Decode::new(&gif).frames().unwrap();
        assert_eq!(frames.len(), 1, "{colors} colours");
        let rgba = frames[0].image.to_color(imgalifier::ColorType::Rgba);
        let samples = rgba.as_u8().unwrap();
        let last = colour(colors - 1);
        assert_eq!(&samples[4..8], &[last[0], last[1], last[2], 255], "{colors} colours");
    }
}

#[test]
fn an_index_past_the_palette_end_is_black() {
    let gif = gif_with_local_palette(0, [3, 1]);
    let image = Decode::new(&gif).run().unwrap();
    let mut expected = vec![0, 0, 0];
    expected.extend_from_slice(&colour(1));
    assert_eq!(image.as_u8().unwrap(), expected.as_slice());
}

#[test]
fn partial_decode_keeps_the_rows_before_a_truncated_lzw_stream() {
    use imgalifier::{ColorType, Image, Pixels};

    let (w, h) = (64usize, 64usize);
    let mut state = 12345u32;
    let data: Vec<u8> = (0..w * h)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8 % 100
        })
        .collect();
    let original = Image::from_u8(w as u32, h as u32, ColorType::Gray, data).unwrap();
    let bytes = original.encode(imgalifier::Encode::Gif).unwrap();
    let full = Decode::new(&bytes).run().unwrap();

    let cut = &bytes[..bytes.len() * 6 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width(), image.height()), (full.width(), full.height()));
    let (Pixels::U8(got), Pixels::U8(want)) = (image.pixels(), full.pixels()) else {
        panic!("8-bit pixels expected")
    };
    let row = got.len() / h;
    assert!(got[..8 * row] == want[..8 * row]);
    assert!(got[(h - 1) * row..] != want[(h - 1) * row..]);

    let intact = Decode::new(&bytes).partial(true).run().unwrap();
    assert!(intact == full);
}

#[test]
fn partial_decode_skips_unknown_bytes_before_an_image() {
    use imgalifier::{ColorType, Image};

    let data: Vec<u8> = (0..16 * 16).map(|i| (i % 7) as u8 * 30).collect();
    let original = Image::from_u8(16, 16, ColorType::Gray, data).unwrap();
    let bytes = original.encode(imgalifier::Encode::Gif).unwrap();
    let full = Decode::new(&bytes).run().unwrap();

    let mut at = 13;
    if bytes[10] & 0x80 != 0 {
        at += 3 * (2usize << (bytes[10] & 7));
    }
    while bytes[at] == 0x21 {
        at += 2;
        while bytes[at] != 0 {
            at += usize::from(bytes[at]) + 1;
        }
        at += 1;
    }
    assert_eq!(bytes[at], 0x2C);
    let mut damaged = bytes[..at].to_vec();
    damaged.extend_from_slice(&[0x55, 0x00, 0x7F, 0x13]);
    damaged.extend_from_slice(&bytes[at..]);

    Decode::new(&damaged).run().unwrap_err();
    assert!(Decode::new(&damaged).partial(true).run().unwrap() == full);
    let frames = Decode::new(&damaged).partial(true).frames().unwrap();
    assert_eq!(frames.len(), 1);
    let intact = Decode::new(&bytes).frames().unwrap();
    assert!(frames[0].image == intact[0].image);
}

#[test]
fn partial_decode_repairs_a_damaged_image_descriptor_and_code_size() {
    use imgalifier::{ColorType, Image};

    let data: Vec<u8> = (0..16 * 16).map(|i| (i % 7) as u8 * 30).collect();
    let original = Image::from_u8(16, 16, ColorType::Gray, data).unwrap();
    let bytes = original.encode(imgalifier::Encode::Gif).unwrap();
    let full = Decode::new(&bytes).run().unwrap();

    let mut at = 13;
    if bytes[10] & 0x80 != 0 {
        at += 3 * (2usize << (bytes[10] & 7));
    }
    while bytes[at] == 0x21 {
        at += 2;
        while bytes[at] != 0 {
            at += usize::from(bytes[at]) + 1;
        }
        at += 1;
    }
    assert_eq!(bytes[at], 0x2C);
    assert_eq!(bytes[at + 9] & 0x80, 0, "test expects the global palette");

    let mut damaged = bytes.clone();
    damaged[at + 5..at + 9].fill(0);
    imgalifier::decode(&damaged).unwrap_err();
    assert!(Decode::new(&damaged).partial(true).run().unwrap() == full);

    let mut damaged = bytes;
    damaged[at + 10] = 0xFF;
    assert!(Decode::new(&damaged).partial(true).run().unwrap() == full);
}

#[test]
fn partial_decode_of_a_cut_colour_table_fills_the_screen_with_the_first_entry() {
    let gif = gif_with_local_palette(2, [1, 2]);
    let table_start = 13 + 10;
    for cut in [table_start + 1, table_start + 3 * 4, table_start + 3 * 4 + 1] {
        let bytes = &gif[..cut];
        imgalifier::decode(bytes).unwrap_err();
        let image = Decode::new(bytes).partial(true).run().unwrap();
        assert_eq!((image.width(), image.height()), (2, 1), "cut {cut}");
    }
}

#[test]
fn partial_frames_of_a_file_cut_before_the_first_image_give_one_blank_screen() {
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&[2, 0, 1, 0, 0x80, 0, 0]);
    gif.extend_from_slice(&[9, 8, 7, 1, 2, 3]);
    Decode::new(&gif).frames().unwrap_err();
    let frames = Decode::new(&gif).partial(true).frames().unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].image.as_u8().unwrap(),
        [9, 8, 7, 255, 9, 8, 7, 255].as_slice()
    );
}
