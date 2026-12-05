//! `Limits::max_bytes` bounds the total of all frames or pages, not only each one.
#![allow(clippy::unwrap_used)]
use imgalifier::{ColorType, Decode, Encode, Error, Frame, Image, Limits, encode_frames};

const SIDE: u32 = 16;
const FRAMES: usize = 6;

fn frame(n: usize, color: ColorType) -> Frame {
    let channels = color.channels();
    let mut data = Vec::new();
    for _y in 0..SIDE {
        for x in 0..SIDE {
            let shade = ((x as usize / 4 + n) * 40) as u8;
            for c in 0..channels {
                data.push(if c == 3 { 255 } else { shade.wrapping_add(c as u8 * 17) });
            }
        }
    }
    Frame { image: Image::from_u8(SIDE, SIDE, color, data).unwrap(), delay_ms: 20 }
}

fn limits_for_three_frames() -> Limits {
    Limits { max_bytes: u64::from(SIDE * SIDE) * 4 * 3, ..Limits::default() }
}

fn check(how: Encode, color: ColorType) {
    let frames: Vec<Frame> = (0..FRAMES).map(|n| frame(n, color)).collect();
    let bytes = encode_frames(&frames, how, 0).unwrap();
    let all = Decode::new(&bytes).frames().unwrap();
    assert_eq!(all.len(), FRAMES, "{how:?}: default limits keep every frame");
    let err = Decode::new(&bytes).limits(limits_for_three_frames()).frames();
    assert!(matches!(err, Err(Error::LimitExceeded { .. })), "{how:?}: six frames must exceed a three frame budget");
    let first = encode_frames(&frames[..1], how, 0).unwrap();
    assert!(Decode::new(&first).limits(limits_for_three_frames()).frames().is_ok(), "{how:?}: one frame fits");
}

#[test]
fn gif_total_is_limited() {
    check(Encode::Gif, ColorType::Rgb);
}

#[test]
fn apng_total_is_limited() {
    check(Encode::Png, ColorType::Rgba);
}

#[test]
fn tiff_pages_total_is_limited() {
    check(Encode::Tiff, ColorType::Rgb);
}

#[test]
fn dcx_pages_total_is_limited() {
    check(Encode::Dcx, ColorType::Rgb);
}

#[test]
fn frame_iter_total_is_limited() {
    let frames: Vec<Frame> = (0..FRAMES).map(|n| frame(n, ColorType::Rgba)).collect();
    let bytes = encode_frames(&frames, Encode::Png, 0).unwrap();
    let iter = Decode::new(&bytes).limits(limits_for_three_frames()).frame_iter();
    let failed = match iter {
        Err(_) => true,
        Ok(iter) => iter.into_iter().any(|f| f.is_err()),
    };
    assert!(failed, "the iterator must stop with an error before the sixth frame");
}
