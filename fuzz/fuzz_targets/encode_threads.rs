#![no_main]

use imgalifier::{ColorType, Encode, Image, Subsampling};

const CODECS: [Encode; 8] = [
    Encode::Png,
    Encode::PngInterlaced,
    Encode::Tiff,
    Encode::Webp,
    Encode::Jxl,
    Encode::Jpeg { quality: 80, subsampling: Subsampling::S420 },
    Encode::JpegRestart { quality: 80, subsampling: Subsampling::S420, interval: 3, optimize: false },
    Encode::Dds,
];

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let [codec, color, w0, w1, h0, h1, rest @ ..] = data else { return };
    if rest.is_empty() {
        return;
    }
    let w = u32::from(u16::from_le_bytes([*w0, *w1]) % 600) + 1;
    let h = u32::from(u16::from_le_bytes([*h0, *h1]) % 600) + 1;
    if w * h > 1 << 18 {
        return;
    }
    let color = [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba][usize::from(*color % 4)];
    let samples: Vec<u8> = (0..w as usize * h as usize * color.channels()).map(|i| rest[i % rest.len()]).collect();
    let Ok(image) = Image::from_u8(w, h, color, samples) else { return };
    let how = CODECS[usize::from(*codec) % CODECS.len()];
    let serial = image.encode_threaded(how, 1);
    let threaded = image.encode_threaded(how, 4);
    match (serial, threaded) {
        (Ok(a), Ok(b)) => assert!(a == b, "{how:?} {w}x{h} {color:?}: threaded output differs from the serial one"),
        (Err(_), Err(_)) => {}
        (a, b) => panic!("{how:?} {w}x{h} {color:?}: only one run failed: {:?} / {:?}", a.err(), b.err()),
    }
});
