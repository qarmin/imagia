//! JPEG 2000 Part 2 array-based multiple component transforms: streams of our encoders rewritten to name an inverse
//! transform through MCT, MCC and MCO segments, with the DC level shift as the MCT offset.
#![cfg(feature = "jpeg2000")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image};

fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, marker];
    out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(body);
    out
}

fn with_cod_mct(stream: &[u8], part1: u8) -> (Vec<u8>, usize) {
    let cod = stream.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
    let sot = stream.windows(2).position(|w| w == [0xFF, 0x90]).unwrap();
    let mut out = stream[..sot].to_vec();
    assert_eq!(out[cod + 8], part1, "Part 1 transform");
    out[cod + 8] = 2;
    (out, sot)
}

fn as_part2(stream: &[u8], shift: f32) -> Vec<u8> {
    let (mut out, sot) = with_cod_mct(stream, 1);
    let mut matrix = vec![0, 0, 0x09, 0x01, 0, 0];
    for v in [1.0_f32, 0.0, 1.402, 1.0, -0.344_13, -0.714_14, 1.0, 1.772, 0.0] {
        matrix.extend_from_slice(&v.to_be_bytes());
    }
    out.extend(segment(0x74, &matrix));
    let mut offset = vec![0, 0, 0x0A, 0x02, 0, 0];
    for _ in 0..3 {
        offset.extend_from_slice(&shift.to_be_bytes());
    }
    out.extend(segment(0x74, &offset));
    out.extend(segment(
        0x75,
        &[0, 0, 3, 0, 0, 0, 1, 1, 0, 3, 0, 1, 2, 0, 3, 0, 1, 2, 0, 2, 1],
    ));
    out.extend(segment(0x77, &[1, 3]));
    out.extend_from_slice(&stream[sot..]);
    out
}

#[test]
fn array_transform_decodes_like_the_part1_ict() {
    for bits in [8_u8, 12] {
        let max = (1_u32 << bits) - 1;
        let samples = (0..40 * 24 * 3_u32)
            .map(|i| ((i * 37 + (i / 120) * 11) % (max + 1)) as u16)
            .collect();
        let image = Image::from_samples(40, 24, bits, ColorType::Rgb, samples).unwrap();
        let how = Encode::Jpeg2000Lossy {
            quality: 80,
            resolutions: 4,
            codeblock: 32,
        };
        let stream = image.encode(how).unwrap();
        let part1 = Decode::new(&stream).run().unwrap();
        let part2 = Decode::new(&as_part2(&stream, (1 << (bits - 1)) as f32)).run().unwrap();
        let worst = part1
            .samples_u16()
            .iter()
            .zip(part2.samples_u16())
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(worst <= 1, "{bits} bits: {worst}");
    }
}

/// Reversible dependency transform with rows `[1 | 2]`: the alpha channel of a gray-alpha stream holds
/// `a - floor((g + 1) / 2)` in the DC shifted domain and the inverse adds the prediction back exactly.
#[test]
fn reversible_dependency_transform_is_lossless() {
    let shifted = |v: u16| i32::from(v) - 128;
    let source: Vec<u16> = (0..32 * 16_u32)
        .flat_map(|i| [(64 + i % 128) as u16, (64 + (i * 7) % 128) as u16])
        .collect();
    let coded: Vec<u16> = source
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|p| [p[0], (shifted(p[1]) - (shifted(p[0]) + 1).div_euclid(2) + 128) as u16])
        .collect();
    let image = Image::from_samples(32, 16, 8, ColorType::GrayAlpha, coded).unwrap();
    let stream = image.encode(Encode::JPEG2000_DEFAULT).unwrap();
    let (mut out, sot) = with_cod_mct(&stream, 0);
    out.extend(segment(0x74, &[0, 0, 0x00, 0x01, 0, 0, 0, 1, 0, 2]));
    out.extend(segment(0x74, &[0, 0, 0x02, 0x02, 0, 0, 0, 128, 0, 128]));
    out.extend(segment(
        0x75,
        &[0, 0, 4, 0, 0, 0, 1, 0, 0, 2, 0, 1, 0, 2, 0, 1, 1, 2, 1],
    ));
    out.extend(segment(0x77, &[1, 4]));
    out.extend_from_slice(&stream[sot..]);
    let decoded = Decode::new(&out).run().unwrap();
    assert_eq!(decoded.samples_u16(), source);
}
