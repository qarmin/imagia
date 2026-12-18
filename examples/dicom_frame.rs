//! Decodes one encapsulated DICOM frame with `imagia::dicom::decode_frame` and writes its samples as little-endian
//! u16: `dicom_frame <transfer syntax uid> <columns> <rows> <bits stored> <samples per pixel> <photometric> <frame>
//! <out.raw> [planar configuration 1]`.
#![allow(clippy::unwrap_used)]
use imagia::{
    ColorType,
    dicom::{FrameShape, Photometric, TransferSyntax, decode_frame},
};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let ts = TransferSyntax::from_uid(&a[1]).unwrap_or_else(|| panic!("unknown transfer syntax {}", a[1]));
    let shape = FrameShape {
        width: a[2].parse().unwrap(),
        height: a[3].parse().unwrap(),
        bits_stored: a[4].parse().unwrap(),
        color: if a[5] == "3" { ColorType::Rgb } else { ColorType::Gray },
        photometric: Photometric::from_dicom(&a[6]),
        planar: a.get(9).is_some_and(|p| p == "1"),
    };
    let image = decode_frame(ts, &std::fs::read(&a[7]).unwrap(), shape).unwrap();
    let bytes: Vec<u8> = image.samples_u16().into_iter().flat_map(u16::to_le_bytes).collect();
    std::fs::write(&a[8], bytes).unwrap();
}
