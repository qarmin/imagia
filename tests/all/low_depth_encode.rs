//! Gray images below 8 bits through the lossless encoders: each must come back at its own depth with the same values or scaled to the full range of a wider depth, never as small raw values in 8 bits.
#![cfg(feature = "all")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use imgalifier::{ColorType, Decode, Encode, Image};

const ENCODERS: &[Encode] = &[
    Encode::Png,
    Encode::PngInterlaced,
    Encode::Tiff,
    Encode::Webp,
    Encode::Jxl,
    Encode::JpegLossless { predictor: 1 },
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
    Encode::PnmAscii,
    Encode::Bmp,
    Encode::BmpPalette,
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
    Encode::Psd,
    Encode::Xwd,
    Encode::Miff,
    Encode::Pgx,
    Encode::Viff,
    Encode::Palm,
    Encode::Mat,
    Encode::Nrrd,
    Encode::Rla,
    Encode::Softimage,
    Encode::Biorad,
    Encode::Cineon,
    Encode::Ktx,
    Encode::Vtf,
    Encode::GimpPat,
    Encode::GimpBrush,
    Encode::Xpm,
    Encode::Ilbm,
    Encode::Mtv,
    Encode::Cut,
    Encode::Pix,
    Encode::UtahRle,
    Encode::Xcursor,
    Encode::Exr,
    Encode::HeifUncompressed,
    Encode::Wbmp,
    Encode::Xbm,
    Encode::Otb,
    Encode::Msp,
    Encode::MacPaint,
    Encode::Gem,
];

fn low_depth_gray(bits: u8) -> Image {
    let (w, h) = (24u32, 16u32);
    let max = (1u16 << bits) - 1;
    let samples = (0..w * h).map(|i| ((i * 7 + i / w) as u16) % (max + 1)).collect();
    Image::from_samples(w, h, bits, ColorType::Gray, samples).unwrap()
}

#[test]
fn low_depth_gray_comes_back_at_its_depth_or_scaled_to_8_bits() {
    let mut problems = Vec::new();
    for bits in [1u8, 2, 4] {
        let image = low_depth_gray(bits);
        for &how in ENCODERS {
            let Ok(bytes) = image.encode(how) else { continue };
            let back = match Decode::new(&bytes).format(how.format()).run() {
                Ok(back) => back.to_color(ColorType::Gray),
                Err(e) => {
                    problems.push(format!("{bits}-bit {how:?}: own output does not decode: {e}"));
                    continue;
                }
            };
            let expected = image.convert_bits(back.bits()).unwrap();
            if back.bits() < bits || back.samples_u16() != expected.samples_u16() {
                let first: Vec<u16> = back.samples_u16().into_iter().take(8).collect();
                problems.push(format!("{bits}-bit {how:?}: decoded {}-bit {first:?}", back.bits()));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn png_writes_1_2_and_4_bit_gray_at_that_depth() {
    for bits in [1u8, 2, 4] {
        let png = low_depth_gray(bits).encode(Encode::Png).unwrap();
        assert_eq!(png[24], bits, "IHDR bit depth");
        assert_eq!(png[25], 0, "IHDR colour type gray");
    }
}

#[test]
fn eight_bit_only_lossy_encoders_take_low_depth_images() {
    let image = low_depth_gray(1);
    let jpeg = image.encode(Encode::Jpeg {
        quality: 90,
        subsampling: imgalifier::Subsampling::S420,
    });
    let back = Decode::new(&jpeg.unwrap()).run().unwrap();
    let expected = image.convert_bits(8).unwrap().samples_u16();
    let worst = back
        .samples_u16()
        .iter()
        .zip(&expected)
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap();
    assert!(worst < 64, "largest difference {worst}");
    image.encode(Encode::WebpLossy { quality: 90 }).unwrap();
}
