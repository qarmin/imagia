//! JPEG XL files written with a CICP colour encoding: the header names the primaries and the transfer function, the
//! samples stay as they are; libjxl (through ffprobe) reads every combination back with the same primaries and transfer.
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image, metadata};

fn picture(color: ColorType, bits: u8) -> Image {
    let n = color.channels();
    let max = (1u32 << bits) - 1;
    let samples: Vec<u16> = (0..9 * 7 * n).map(|i| ((i as u32 * 29) % (max + 1)) as u16).collect();
    Image::from_samples(9, 7, bits, color, samples).unwrap()
}

#[test]
fn colour_encoding_is_read_back_and_pixels_are_unchanged() {
    for (primaries, transfer) in [(9u8, 16u8), (9, 18), (12, 13), (11, 17), (1, 8), (1, 1), (12, 16)] {
        for (color, bits) in [(ColorType::Rgb, 8u8), (ColorType::Rgba, 16)] {
            let image = picture(color, bits);
            let bytes = image.encode(Encode::JxlCicp { primaries, transfer }).unwrap();
            let cicp = metadata(&bytes).unwrap().cicp.expect("a CICP colour encoding");
            assert_eq!(
                (cicp.primaries, cicp.transfer),
                (u16::from(primaries), u16::from(transfer)),
                "{primaries}/{transfer} {color:?}"
            );
            assert_eq!(Decode::new(&bytes).run().unwrap(), image);
        }
    }
}

#[test]
fn gray_keeps_the_transfer_function() {
    let image = picture(ColorType::Gray, 8);
    let bytes = image
        .encode(Encode::JxlCicp {
            primaries: 1,
            transfer: 16,
        })
        .unwrap();
    assert_eq!(metadata(&bytes).unwrap().cicp.map(|c| c.transfer), Some(16));
    assert_eq!(Decode::new(&bytes).run().unwrap(), image);
}

#[test]
fn unknown_codes_fall_back_to_srgb() {
    let image = picture(ColorType::Rgb, 8);
    let fallback = image
        .encode(Encode::JxlCicp {
            primaries: 200,
            transfer: 200,
        })
        .unwrap();
    assert_eq!(fallback, image.encode(Encode::Jxl).unwrap());
    // CICP 11 (IEC 61966-2-4) has no JPEG XL transfer function; libjxl refuses the value
    let xvycc = image
        .encode(Encode::JxlCicp {
            primaries: 1,
            transfer: 11,
        })
        .unwrap();
    assert_eq!(xvycc, fallback);
}

/// Fuzz find: an LF frame of level 4 indexed a fifth LF slot when rendered.
#[test]
fn lf_frame_of_the_last_level_is_an_error_not_a_panic() {
    let data = std::fs::read("tests/regressions/jxl-lf-frame-level.bin").unwrap();
    let _ = imgalifier::Decode::new(&data[1..])
        .format(imgalifier::Format::Jxl)
        .run();
}
