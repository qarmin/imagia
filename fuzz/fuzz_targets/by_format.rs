#![no_main]

use imgalifier::{Decode, Format, Limits};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

const FORMATS: [Format; 12] = [
    Format::Jpeg,
    Format::JpegLossless,
    Format::JpegLs,
    Format::Png,
    Format::Tiff,
    Format::Webp,
    Format::Jpeg2000,
    Format::Htj2k,
    Format::Jxl,
    Format::Exr,
    Format::Gif,
    Format::Bmp,
];

// The first byte picks the decoder so that the codec runs even when the signature is damaged.
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((&selector, body)) = data.split_first() else {
        return;
    };
    let format = FORMATS[selector as usize % FORMATS.len()];
    let _ = Decode::new(body).format(format).limits(LIMITS).run();
    let _ = Decode::new(body).format(format).limits(LIMITS).partial(true).threads(2).run();
});
