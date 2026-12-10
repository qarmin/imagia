#![cfg(feature = "webp")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn picture(color: ColorType, channels: usize) -> Image {
    let data: Vec<u8> = (0..48 * 32 * channels).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(48, 32, color, data).unwrap()
}

fn chunk(kind: [u8; 4], body: &[u8], size: u32) -> Vec<u8> {
    let mut out = kind.to_vec();
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn with_chunk_after_header(bytes: &[u8], extra: &[u8]) -> Vec<u8> {
    let mut out = bytes[..12].to_vec();
    out.extend_from_slice(extra);
    out.extend_from_slice(&bytes[12..]);
    let riff = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff.to_le_bytes());
    out
}

#[test]
fn damaged_chunk_size_is_resynchronised() {
    for (encode, color, channels) in [
        (Encode::Webp, ColorType::Rgb, 3),
        (Encode::WebpLossy { quality: 80 }, ColorType::Rgb, 3),
    ] {
        let image = picture(color, channels);
        let bytes = image.encode(encode).unwrap();
        let expected = Decode::new(&bytes).run().unwrap();
        for size in [0x7FFF_FFF0u32, 3, 0xFFFF_FFFF] {
            let damaged = with_chunk_after_header(&bytes, &chunk(*b"ICCP", b"profile bytes", size));
            let got = Decode::new(&damaged).partial(true).run().unwrap();
            assert_eq!(got.samples_u16(), expected.samples_u16(), "size {size}");
        }
    }
}

#[test]
fn garbage_between_chunks_is_skipped() {
    let image = picture(ColorType::Rgb, 3);
    let bytes = image.encode(Encode::Webp).unwrap();
    let expected = Decode::new(&bytes).run().unwrap();
    let damaged = with_chunk_after_header(&bytes, &[0xFF, 0x80, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08]);
    Decode::new(&damaged).run().unwrap_err();
    let got = Decode::new(&damaged).partial(true).run().unwrap();
    assert_eq!(got.samples_u16(), expected.samples_u16());
}

#[test]
fn damaged_alpha_chunk_leaves_the_picture_opaque() {
    let image = picture(ColorType::Rgba, 4);
    let bytes = image.encode(Encode::WebpLossy { quality: 80 }).unwrap();
    let at = bytes.windows(4).position(|w| w == b"ALPH").unwrap();
    let mut damaged = bytes.clone();
    damaged[at + 8] = 3;
    Decode::new(&damaged).run().unwrap_err();
    let got = Decode::new(&damaged).partial(true).run().unwrap();
    let expected = Decode::new(&bytes).run().unwrap();
    assert_eq!((got.width(), got.height()), (48, 32));
    let (g, e) = (got.samples_u16(), expected.samples_u16());
    let colour_equal = g.chunks(4).zip(e.chunks(4)).all(|(a, b)| a[..3] == b[..3]);
    assert!(colour_equal);
}

fn animation() -> Vec<u8> {
    let frames: Vec<imgalifier::Frame> = (0..3u8)
        .map(|k| {
            let data: Vec<u8> = (0..48 * 32 * 3).map(|i| (i * 7 % 251) as u8 ^ (k * 40)).collect();
            imgalifier::Frame {
                image: Image::from_u8(48, 32, ColorType::Rgb, data).unwrap(),
                delay_ms: 100,
            }
        })
        .collect();
    imgalifier::encode_frames(&frames, Encode::Webp, 0).unwrap()
}

fn partial_frames(bytes: &[u8]) -> Vec<Vec<u16>> {
    let frames = Decode::new(bytes).partial(true).frames().unwrap();
    frames.iter().map(|f| f.image.samples_u16()).collect()
}

#[test]
fn damaged_vp8x_header_of_an_animation_is_recovered() {
    let bytes = animation();
    let expected = partial_frames(&bytes);
    assert_eq!(expected.len(), 3);
    let at = bytes.windows(4).position(|w| w == b"VP8X").unwrap();

    let mut no_flag = bytes.clone();
    no_flag[at + 8] &= !2;
    assert_eq!(partial_frames(&no_flag), expected);

    let mut small_canvas = bytes.clone();
    small_canvas[at + 12..at + 18].fill(0);
    Decode::new(&small_canvas).frames().unwrap_err();
    assert_eq!(partial_frames(&small_canvas), expected);

    let mut no_header = bytes;
    no_header[at..at + 4].copy_from_slice(b"JUNK");
    assert_eq!(partial_frames(&no_header), expected);
}

#[test]
fn damaged_animation_frame_is_skipped() {
    let bytes = animation();
    let expected = partial_frames(&bytes);
    let second = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == b"ANMF")
        .nth(1)
        .unwrap()
        .0;
    let mut damaged = bytes;
    damaged[second + 8 + 6..second + 8 + 9].copy_from_slice(&[0xFF, 0xFF, 0xFF]);
    Decode::new(&damaged).frames().unwrap_err();
    let got = partial_frames(&damaged);
    assert_eq!(got.len(), 3);
    assert_eq!(got[0], expected[0]);
}
