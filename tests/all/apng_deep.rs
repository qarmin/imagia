//! APNG with 16 bits per sample: written and composed without losing the low byte.
#![allow(clippy::unwrap_used)]

use imagia::{
    BlendMode, ColorType, Decode, DisposeMode, Encode, Frame, Image, PlacedFrame, encode_frames, encode_placed_frames,
};

const WIDTH: u32 = 41;
const HEIGHT: u32 = 19;
/// IHDR starts after the signature, a length and a type; the depth follows the two sides.
const DEPTH_OFFSET: usize = 8 + 8 + 8;

/// Neighbouring frames differ in the low byte only, on the right half of the picture.
fn deep(index: u16, translucent: bool) -> Image {
    let mut data = Vec::new();
    for y in 0..HEIGHT as u16 {
        for x in 0..WIDTH as u16 {
            let step = if x > 20 { index } else { 0 };
            let alpha = if translucent && (x + y + index).is_multiple_of(4) {
                0x8001
            } else {
                u16::MAX
            };
            data.extend([x * 1500 + step, y * 3000 + step * 3, 0x1234 + step, alpha]);
        }
    }
    Image::from_u16(WIDTH, HEIGHT, 16, ColorType::Rgba, data).unwrap()
}

fn animation(translucent: bool) -> Vec<Frame> {
    (0..5)
        .map(|index| Frame {
            image: deep(index, translucent),
            delay_ms: 20 + 10 * u32::from(index),
        })
        .collect()
}

#[test]
fn deep_frames_come_back_exactly() {
    for translucent in [false, true] {
        let source = animation(translucent);
        let bytes = encode_frames(&source, Encode::Png, 0).unwrap();
        assert_eq!(bytes[DEPTH_OFFSET], 16);
        assert_eq!(
            Decode::new(&bytes).frames().unwrap(),
            source,
            "translucent: {translucent}"
        );
    }
}

#[test]
fn an_eight_bit_frame_among_deep_ones_is_scaled_up() {
    let mut source = animation(false);
    source[1].image = Image::from_u8(
        WIDTH,
        HEIGHT,
        ColorType::Rgb,
        [0, 128, 255].repeat((WIDTH * HEIGHT) as usize),
    )
    .unwrap();
    let back = Decode::new(&encode_frames(&source, Encode::Png, 0).unwrap())
        .frames()
        .unwrap();
    assert_eq!(back[1].image.samples_u16()[..4], [0, 0x8080, 0xFFFF, 0xFFFF]);
    assert_eq!(back[2], source[2]);
}

#[test]
fn eight_bit_frames_stay_eight_bit() {
    let frame = Frame {
        image: deep(0, true).convert_bits(8).unwrap(),
        delay_ms: 10,
    };
    let bytes = encode_frames(&vec![frame.clone(); 2], Encode::Png, 0).unwrap();
    assert_eq!(bytes[DEPTH_OFFSET], 8);
    assert_eq!(Decode::new(&bytes).frames().unwrap()[1], frame);
}

#[test]
fn deep_frames_blend_with_all_their_bits() {
    let solid = |width: u32, rgba: [u16; 4]| {
        Image::from_u16(width, 1, 16, ColorType::Rgba, rgba.repeat(width as usize)).unwrap()
    };
    let placed = |image, x, dispose, blend| PlacedFrame {
        image,
        x,
        y: 0,
        delay_ms: 10,
        dispose,
        blend,
    };
    let below = Image::from_u16(
        3,
        1,
        16,
        ColorType::Rgba,
        [[0, 1000, 65535, 65535], [0, 1000, 65535, 30000], [9, 9, 9, 9]].concat(),
    )
    .unwrap();
    let frames = [
        placed(below, 0, DisposeMode::None, BlendMode::Source),
        placed(
            solid(2, [65535, 300, 7, 20000]),
            0,
            DisposeMode::Background,
            BlendMode::Over,
        ),
        placed(solid(1, [1, 2, 3, 4]), 2, DisposeMode::None, BlendMode::Source),
    ];
    let bytes = encode_placed_frames((3, 1), &frames, Encode::Png, 0).unwrap();
    let back = Decode::new(&bytes).frames().unwrap();

    let over = |src: [f64; 4], dst: [f64; 4]| -> Vec<u16> {
        let (above, below) = (src[3] / 65535.0, dst[3] / 65535.0);
        let alpha = above + below * (1.0 - above);
        let mut out: Vec<u16> = (0..3)
            .map(|c| ((src[c] * above + dst[c] * below * (1.0 - above)) / alpha).round() as u16)
            .collect();
        out.push((alpha * 65535.0).round() as u16);
        out
    };
    let source = [65535.0, 300.0, 7.0, 20000.0];
    let mut expected = over(source, [0.0, 1000.0, 65535.0, 65535.0]);
    expected.extend(over(source, [0.0, 1000.0, 65535.0, 30000.0]));
    expected.extend([9, 9, 9, 9]);
    assert_eq!(back[1].image.samples_u16(), expected);
    assert_eq!(back[2].image.samples_u16()[..], [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4]);
}

#[test]
fn ffmpeg_reads_and_writes_the_same_deep_frames() {
    use crate::external::{command, enabled, run_ok};

    if !enabled() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/apng_deep");
    std::fs::create_dir_all(&dir).unwrap();
    let source = animation(false);
    let samples: Vec<u8> = source
        .iter()
        .flat_map(|frame| frame.image.to_color(ColorType::Rgb).samples_u16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let (ours, theirs, raw) = (dir.join("ours.png"), dir.join("theirs.png"), dir.join("frames.raw"));

    std::fs::write(&ours, encode_frames(&source, Encode::Png, 0).unwrap()).unwrap();
    let raw_format = ["-f", "rawvideo", "-pix_fmt", "rgb48le"];
    run_ok(
        command("ffmpeg")
            .args(["-v", "error", "-y", "-f", "apng", "-i"])
            .arg(&ours)
            .args(["-fps_mode", "passthrough"])
            .args(raw_format)
            .arg(&raw),
    );
    assert_eq!(std::fs::read(&raw).unwrap(), samples);

    run_ok(
        command("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(raw_format)
            .args(["-s", &format!("{WIDTH}x{HEIGHT}"), "-i"])
            .arg(&raw)
            .args(["-f", "apng", "-pix_fmt", "rgb48be"])
            .arg(&theirs),
    );
    let read: Vec<u8> = Decode::new(&std::fs::read(&theirs).unwrap())
        .frames()
        .unwrap()
        .iter()
        .flat_map(|frame| frame.image.to_color(ColorType::Rgb).samples_u16())
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(read, samples);
}
