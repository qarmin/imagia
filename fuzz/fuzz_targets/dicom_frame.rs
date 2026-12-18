#![no_main]

use imagia::ColorType;
use imagia::dicom::{FrameShape, Photometric, RetiredJpeg, TransferSyntax, decode_frame};

const PHOTOMETRIC: [Photometric; 6] = [
    Photometric::Monochrome2,
    Photometric::Rgb,
    Photometric::YbrFull,
    Photometric::YbrFull422,
    Photometric::YbrRct,
    Photometric::Other,
];

// Header bytes: transfer syntax, width, height, bits stored, samples per pixel and photometric; the rest is the frame.
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let [ts, w, h, bits, spp, pi, frame @ ..] = data else {
        return;
    };
    let all: Vec<TransferSyntax> = TransferSyntax::ALL
        .into_iter()
        .chain(RetiredJpeg::ALL.map(TransferSyntax::JpegRetired))
        .collect();
    let color = if spp % 2 == 0 { ColorType::Gray } else { ColorType::Rgb };
    let shape = FrameShape {
        width: u32::from(*w % 64) + 1,
        height: u32::from(*h % 64) + 1,
        bits_stored: bits % 17,
        color,
        photometric: PHOTOMETRIC[usize::from(*pi) % PHOTOMETRIC.len()],
        planar: spp % 3 == 0,
    };
    let _ = decode_frame(all[usize::from(*ts) % all.len()], frame, shape);
});
