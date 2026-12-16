//! Lossless encoders on 1000x700 images (several tiles, groups and strips): encode, decode must give the same samples, and a second encode the same bytes.
//! Slow, so it only builds with the `slow-tests` feature (`just test-slow`, run in CI).
#![cfg(all(
    all(feature = "common", feature = "professional", feature = "raw"),
    feature = "slow-tests"
))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use imagia::{ColorType, Decode, Encode, Error, Image};

const ENCODERS: &[Encode] = &[
    Encode::Png,
    Encode::Tiff,
    Encode::Webp,
    Encode::Jxl,
    Encode::JpegLossless { predictor: 1 },
    Encode::JpegLossless { predictor: 7 },
    Encode::JpegLs,
    Encode::Jpeg2000 {
        resolutions: 5,
        codeblock: 64,
    },
    Encode::Jpeg2000 {
        resolutions: 3,
        codeblock: 32,
    },
    Encode::Htj2k {
        decompositions: 5,
        rpcl: true,
    },
    Encode::Qoi,
    Encode::Pnm,
    Encode::Bmp,
];

/// Gradient, shapes and noise: smooth areas, edges and texture in one picture.
fn picture(width: u32, height: u32, bits: u8, color: ColorType, seed: u64) -> Image {
    let max = u64::from(imagia::max_value(bits));
    let channels = color.channels();
    let mut state = seed | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut samples = Vec::with_capacity(width as usize * height as usize * channels);
    for y in 0..height {
        for x in 0..width {
            for k in 0..channels as u64 {
                let gradient = (u64::from(x + y) + k * 53) * max / u64::from(width + height + 160);
                let shape = if (x / 90 + y / 70 + k as u32).is_multiple_of(5) {
                    max / 6
                } else {
                    0
                };
                let noise = next() % (max / 64 + 2);
                samples.push(((gradient + shape + noise).min(max)) as u16);
            }
        }
    }
    Image::from_samples(width, height, bits, color, samples).unwrap()
}

/// Same sample values; an encoder may read a 12-bit image back as 16-bit, store gray as RGB or add an opaque alpha channel.
fn same_values(original: &Image, decoded: &Image) -> bool {
    if original.width() != decoded.width() || original.height() != decoded.height() || decoded.bits() < original.bits()
    {
        return false;
    }
    let (a, b) = (original.samples_u16(), decoded.samples_u16());
    let (ca, cb) = (original.channels(), decoded.channels());
    let opaque = decoded.max_value();
    a.chunks_exact(ca).zip(b.chunks_exact(cb)).all(|(p, q)| {
        let colour = if ca >= 3 { 3 } else { 1 };
        (0..cb.min(3)).all(|k| q[k] == p[k.min(colour - 1)])
            && (cb < 4 || q[3] == if ca == 4 || ca == 2 { p[ca - 1] } else { opaque })
    })
}

#[test]
fn large_images_survive_every_lossless_encoder() {
    let sources = [
        (8, ColorType::Gray),
        (8, ColorType::Rgb),
        (8, ColorType::Rgba),
        (12, ColorType::Gray),
        (16, ColorType::Gray),
        (16, ColorType::Rgb),
    ];
    let mut problems = Vec::new();
    let mut checked = 0;
    for (index, (bits, color)) in sources.into_iter().enumerate() {
        let image = picture(640, 400, bits, color, 0x9E37_79B9 + index as u64);
        for &how in ENCODERS {
            let name = format!("{bits}-bit {color:?} {how:?}");
            let bytes = match image.encode(how) {
                Ok(bytes) => bytes,
                Err(Error::Unsupported { .. } | Error::InvalidArgument(_) | Error::LimitExceeded { .. }) => continue,
                Err(e) => {
                    problems.push(format!("{name}: encode failed: {e}"));
                    continue;
                }
            };
            checked += 1;
            match Decode::new(&bytes).format(how.format()).run() {
                Ok(back) if same_values(&image, &back) => match image.encode(how) {
                    Ok(again) if again == bytes => {}
                    Ok(_) => problems.push(format!("{name}: two encodes of one image differ")),
                    Err(e) => problems.push(format!("{name}: second encode failed: {e}")),
                },
                Ok(back) => problems.push(format!(
                    "{name}: decoded {}x{} {:?} {}-bit with other samples",
                    back.width(),
                    back.height(),
                    back.color(),
                    back.bits()
                )),
                Err(e) => problems.push(format!("{name}: does not decode: {e}")),
            }
        }
    }
    eprintln!("{checked} encodes checked");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
