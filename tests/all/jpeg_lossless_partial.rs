#![cfg(feature = "jpeg-lossless")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Format, Image};

const WIDTH: usize = 40;
const HEIGHT: usize = 48;
const RESTART_ROWS: usize = 8;

fn picture() -> Image {
    let data = (0..WIDTH * HEIGHT)
        .map(|i| ((i % WIDTH) * 3 + (i / WIDTH) * 2 + (i * 7 % 5)) as u8)
        .collect();
    Image::from_u8(WIDTH as u32, HEIGHT as u32, ColorType::Gray, data).unwrap()
}

fn partial(bytes: &[u8]) -> Image {
    Decode::new(bytes)
        .format(Format::JpegLossless)
        .partial(true)
        .run()
        .unwrap()
}

fn rows_equal(a: &Image, b: &Image, rows: std::ops::Range<usize>) -> bool {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    rows.into_iter()
        .all(|y| a[y * WIDTH..(y + 1) * WIDTH] == b[y * WIDTH..(y + 1) * WIDTH])
}

struct Bits {
    out: Vec<u8>,
    acc: u32,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, length: u32) {
        self.acc = (self.acc << length) | (value & ((1 << length) - 1));
        self.count += length;
        while self.count >= 8 {
            self.count -= 8;
            let byte = (self.acc >> self.count) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
        }
    }

    fn flush(&mut self) {
        if self.count > 0 {
            self.put(0xFF, 8 - self.count);
        }
    }
}

/// Predictor 1 gray stream with a flat 4-bit code for the categories 0 to 8 and a restart marker every `RESTART_ROWS` rows.
fn restart_stream(image: &Image) -> Vec<u8> {
    let samples = image.samples_u16();
    let mut out = vec![
        0xFF,
        0xD8,
        0xFF,
        0xC3,
        0,
        11,
        8,
        0,
        HEIGHT as u8,
        0,
        WIDTH as u8,
        1,
        1,
        0x11,
        0,
    ];
    out.extend_from_slice(&[0xFF, 0xC4, 0, 2 + 17 + 9, 0]);
    out.extend_from_slice(&[0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    out.extend(0..9);
    out.extend_from_slice(&[0xFF, 0xDD, 0, 4]);
    out.extend_from_slice(&((WIDTH * RESTART_ROWS) as u16).to_be_bytes());
    out.extend_from_slice(&[0xFF, 0xDA, 0, 8, 1, 1, 0, 1, 0, 0]);
    let mut bits = Bits { out, acc: 0, count: 0 };
    for y in 0..HEIGHT {
        if y != 0 && y % RESTART_ROWS == 0 {
            bits.flush();
            bits.out
                .extend_from_slice(&[0xFF, 0xD0 + ((y / RESTART_ROWS - 1) % 8) as u8]);
        }
        let first_row = y % RESTART_ROWS == 0;
        for x in 0..WIDTH {
            let sample = i32::from(samples[y * WIDTH + x]);
            let prediction = match (x, first_row) {
                (0, true) => 128,
                (0, false) => i32::from(samples[(y - 1) * WIDTH]),
                _ => i32::from(samples[y * WIDTH + x - 1]),
            };
            let diff = sample - prediction;
            let category = 32 - diff.unsigned_abs().leading_zeros();
            bits.put(category, 4);
            if category > 0 {
                let extra = if diff < 0 { diff + (1 << category) - 1 } else { diff };
                bits.put(extra as u32, category);
            }
        }
    }
    bits.flush();
    let mut out = bits.out;
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

#[test]
fn hand_built_restart_stream_decodes() {
    let image = picture();
    let bytes = restart_stream(&image);
    let got = Decode::new(&bytes).format(Format::JpegLossless).run().unwrap();
    assert_eq!(got, image);
}

#[test]
fn cut_file_keeps_the_rows_read() {
    let image = picture();
    let bytes = image.encode(Encode::JpegLossless { predictor: 1 }).unwrap();
    let cut = &bytes[..bytes.len() * 2 / 3];
    Decode::new(cut).format(Format::JpegLossless).run().unwrap_err();
    let got = partial(cut);
    assert_eq!((got.width() as usize, got.height() as usize), (WIDTH, HEIGHT));
    assert!(rows_equal(&image, &got, 0..HEIGHT / 3));
    assert!(got.samples_u16()[(HEIGHT - 1) * WIDTH..].iter().all(|&v| v == 0));
}

#[test]
fn damaged_interval_is_skipped_at_the_next_restart_marker() {
    let image = picture();
    let bytes = restart_stream(&image);
    let markers: Vec<usize> = (0..bytes.len() - 1)
        .filter(|&i| bytes[i] == 0xFF && (0xD0..=0xD7).contains(&bytes[i + 1]))
        .collect();
    assert_eq!(markers.len(), HEIGHT / RESTART_ROWS - 1);
    let mut damaged = bytes;
    damaged[markers[1] + 2..markers[2]].fill(0xFF);
    damaged[markers[1] + 2..markers[2]]
        .iter_mut()
        .step_by(2)
        .for_each(|b| *b = 0xAA);
    Decode::new(&damaged).format(Format::JpegLossless).run().unwrap_err();
    let got = partial(&damaged);
    assert!(rows_equal(&image, &got, 0..2 * RESTART_ROWS));
    assert!(rows_equal(&image, &got, 3 * RESTART_ROWS..HEIGHT));
}

#[test]
fn intact_file_is_unchanged() {
    let image = picture();
    let bytes = image.encode(Encode::JpegLossless { predictor: 4 }).unwrap();
    assert_eq!(partial(&bytes), image);
}
