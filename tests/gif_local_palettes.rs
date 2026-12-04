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
