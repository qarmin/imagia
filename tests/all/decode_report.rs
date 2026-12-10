#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image, Verdict};

fn encoded() -> Vec<u8> {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Png)
        .unwrap()
}

#[test]
fn intact_file() {
    let report = Decode::new(&encoded()).run_report();
    assert_eq!(report.verdict, Verdict::Intact);
    assert!(report.image.is_some() && report.strict_error.is_none());
}

#[test]
fn trailing_data_is_tolerated() {
    let mut bytes = encoded();
    bytes.extend_from_slice(b"junk");
    let report = Decode::new(&bytes).run_report();
    assert_eq!(report.verdict, Verdict::Tolerated);
    assert!(report.image.is_some() && report.strict_error.is_some() && report.error.is_none());
}

#[test]
fn cut_file_is_partial_and_garbage_is_lost() {
    let bytes = encoded();
    let report = Decode::new(&bytes[..bytes.len() / 2])
        .format(imgalifier::Format::Png)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    assert!(report.image.is_some() && report.error.is_some() && report.partial_error.is_none());

    let report = Decode::new(&bytes[..20]).format(imgalifier::Format::Png).run_report();
    assert_eq!(report.verdict, Verdict::Lost);
    assert!(report.image.is_none() && report.partial_error.is_some());
}
