//! 12-bit extended sequential JPEG (made by libjpeg-turbo 3.x `cjpeg -precision 12` from the 8-bit photo masters) must
//! be close to the 8-bit master it came from: a wrong upsampling, scan or table handling shows up as a large error.
#![cfg(all(feature = "jpeg", feature = "png"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use imgalifier::Decode;

fn mean_error(jpeg: &str, master: &str) -> Option<f64> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let jpeg = std::fs::read(dir.join(jpeg)).ok()?;
    let master = std::fs::read(dir.join(master)).ok()?;
    let wide = Decode::new(&jpeg).run().unwrap();
    let master = Decode::new(&master).run().unwrap();
    assert_eq!(wide.bits(), 12);
    assert_eq!(
        (wide.width(), wide.height(), wide.channels()),
        (master.width(), master.height(), master.channels())
    );
    let (a, b) = (wide.samples_u16(), master.samples_u16());
    let total: u64 = a.iter().zip(&b).map(|(&w, &m)| u64::from((w >> 4).abs_diff(m))).sum();
    Some(total as f64 / a.len() as f64)
}

#[test]
fn twelve_bit_jpeg_matches_its_master() {
    for (jpeg, master) in [
        ("jpeg/src00-61x37-cjpeg-12bit.jpg", "png/src00-61x37-rgb.png"),
        ("jpeg/src00-61x37-cjpeg-12bit-422.jpg", "png/src00-61x37-rgb.png"),
        ("jpeg/src00-61x37-cjpeg-12bit-restart.jpg", "png/src00-61x37-rgb.png"),
        ("jpeg/src00-64x48-cjpeg-12bit.jpg", "png/src00-64x48-rgb.png"),
        ("jpeg/src00-61x37-cjpeg-12bit-gray.jpg", "png/src00-61x37-gray.png"),
    ] {
        if let Some(error) = mean_error(jpeg, master) {
            assert!(error < 6.0, "{jpeg}: mean error {error:.2} of 255 against its master");
        }
    }
}

#[cfg(feature = "dicom")]
#[test]
fn dicom_jpeg_extended_12_bit_frame() {
    use imgalifier::ColorType;
    use imgalifier::dicom::{FrameShape, TransferSyntax, decode_frame};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg/src00-61x37-cjpeg-12bit-gray.jpg");
    let Ok(frame) = std::fs::read(path) else {
        return;
    };
    let shape = FrameShape {
        width: 61,
        height: 37,
        bits_stored: 12,
        color: ColorType::Gray,
    };
    let image = decode_frame(TransferSyntax::JpegExtended, &frame, shape).unwrap();
    assert_eq!((image.bits(), image.width(), image.height()), (12, 61, 37));
}
