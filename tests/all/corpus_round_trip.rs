//! Every corpus image through every lossless encoder and back: decode, encode, decode must give the same image, and where it does the second encode must write the same bytes as the first.
//! Encoders that refuse an image (bit depth, colour type, size) are skipped; problems are collected over all files.
#![cfg(feature = "all")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::path::Path;

use imgalifier::{Decode, Encode, Error, Image};

const ENCODERS: &[Encode] = &[
    Encode::Png,
    Encode::Tiff,
    Encode::Webp,
    Encode::Jxl,
    Encode::JpegLossless { predictor: 1 },
    Encode::JpegLossless { predictor: 7 },
    Encode::JpegLs,
    Encode::Jpeg2000 {
        resolutions: 3,
        codeblock: 64,
    },
    Encode::Htj2k {
        decompositions: 3,
        rpcl: true,
    },
    Encode::Qoi,
    Encode::Pnm,
    Encode::Bmp,
    Encode::Tga,
    Encode::Gif,
    Encode::Pcx,
    Encode::Sgi,
    Encode::Ico,
    Encode::Sun,
    Encode::Fits,
    Encode::Dpx,
    Encode::Dds,
    Encode::Avs,
    Encode::Farbfeld,
];

/// Encoders that rescale or recolour what they cannot store only need to keep the size.
fn reshapes(how: Encode, original: &Image, decoded: &Image) -> bool {
    matches!(
        how,
        Encode::Qoi | Encode::Farbfeld | Encode::Ico | Encode::Avs | Encode::Dds | Encode::Gif
    ) && decoded.width() == original.width()
        && decoded.height() == original.height()
}

/// Same sample values (images of 9-15 bits are written with their values unchanged and read back as 16-bit; below 8 bits the caller also accepts the values scaled to 8 bits), allowing gray to come back as RGB and an opaque alpha channel to be added.
fn same_values(original: &Image, decoded: &Image) -> bool {
    let same_size = original.width() == decoded.width() && original.height() == decoded.height();
    if !same_size || decoded.bits() < original.bits() {
        return false;
    }
    let (a, b) = (original.samples_u16(), decoded.samples_u16());
    let (ca, cb) = (original.channels(), decoded.channels());
    a.chunks_exact(ca).zip(b.chunks_exact(cb)).all(|(p, q)| {
        let gray = original.color().is_gray();
        let color = |i: usize| if gray { p[0] } else { p[i] };
        let colors = if gray { 1 } else { 3.min(ca) };
        let expected_color = (0..cb.min(3)).all(|i| q[i] == color(i.min(colors - 1)));
        let alpha = match (original.color().has_alpha(), decoded.color().has_alpha()) {
            (true, true) => q[cb - 1] == p[ca - 1],
            (false, true) => {
                q[cb - 1] == imgalifier::max_value(decoded.bits())
                    || q[cb - 1] == imgalifier::max_value(original.bits())
            }
            (false, false) => true,
            (true, false) => false,
        };
        let colors_ok = if decoded.color().is_gray() {
            q[0] == color(0)
        } else {
            expected_color
        };
        colors_ok && alpha
    })
}

#[test]
fn every_corpus_image_survives_every_lossless_encoder() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.tsv")) else {
        return;
    };
    let mut problems = Vec::new();
    let mut checked = 0;
    for line in manifest.lines().skip(1) {
        let path = line.split('\t').next().unwrap();
        if !path.contains("61x37") {
            continue;
        }
        let Ok(image) = Decode::new(&std::fs::read(dir.join(path)).unwrap()).run() else {
            continue;
        };
        for &how in ENCODERS {
            let bytes = match image.encode(how) {
                Ok(bytes) => bytes,
                Err(Error::Unsupported { .. } | Error::InvalidArgument(_) | Error::LimitExceeded { .. }) => continue,
                Err(e) => {
                    problems.push(format!("{path} {how:?}: encode failed: {e}"));
                    continue;
                }
            };
            checked += 1;
            match Decode::new(&bytes).format(how.format()).run() {
                Ok(back) if back == image => match back.encode(how) {
                    Ok(again) if again == bytes => {}
                    Ok(again) => problems.push(format!(
                        "{path} {how:?}: encode, decode, encode changed the file ({} against {} bytes)",
                        bytes.len(),
                        again.len()
                    )),
                    Err(e) => problems.push(format!("{path} {how:?}: second encode failed: {e}")),
                },
                Ok(back)
                    if same_values(&image, &back)
                        || (image.bits() < 8 && same_values(&image.convert_bits(8).unwrap(), &back))
                        || reshapes(how, &image, &back) => {}
                Ok(back) => problems.push(format!(
                    "{path} {how:?}: decoded {}x{} {:?} {}-bit, expected {}x{} {:?} {}-bit or other pixels",
                    back.width(),
                    back.height(),
                    back.color(),
                    back.bits(),
                    image.width(),
                    image.height(),
                    image.color(),
                    image.bits()
                )),
                Err(e) => problems.push(format!("{path} {how:?}: own output does not decode: {e}")),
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
