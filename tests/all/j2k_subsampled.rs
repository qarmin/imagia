//! Three components with subsampled chroma are read as sYCC, as `opj_decompress` does (the references are its output).
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{ColorType, Decode, Encode, Image, Scale, decode};

fn check(name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let image =
        decode(&std::fs::read(root.join(format!("corpus/jpeg2000/src00-64x48-opj-subsampled-{name}.j2k"))).unwrap())
            .unwrap();
    let expected = std::fs::read(root.join(format!("data/j2k_subsampled/{name}-64x48.rgb"))).unwrap();
    assert_eq!(image.as_u8().unwrap(), expected.as_slice());
}

#[test]
fn subsampled_420_is_sycc() {
    check("420");
}

#[test]
fn subsampled_422_is_sycc() {
    check("422");
}

/// All components on a grid twice as fine: `opj_decompress` and Kakadu write them at their own size.
#[test]
fn components_that_share_their_subsampling_are_not_enlarged() {
    const SIZ: [u8; 2] = [0xFF, 0x51];
    const SIZES_AT: usize = 6;
    const COMPONENTS_AT: usize = 40;
    let (w, h) = (24u32, 17u32);
    for color in [ColorType::Gray, ColorType::Rgb] {
        let samples = (0..(w * h) as usize * color.channels())
            .map(|i| (i * 29 % 251) as u8)
            .collect();
        let image = Image::from_u8(w, h, color, samples).unwrap();
        let mut file = image.encode(Encode::JPEG2000_DEFAULT).unwrap();
        let siz = file.windows(2).position(|b| b == SIZ).unwrap();
        for (at, value) in [(0, 2 * w - 1), (4, 2 * h - 1), (16, 2 * w), (20, 2 * h)] {
            file[siz + SIZES_AT + at..][..4].copy_from_slice(&value.to_be_bytes());
        }
        for component in file[siz + COMPONENTS_AT..][..3 * color.channels()]
            .as_chunks_mut::<3>()
            .0
        {
            component[1..].fill(2);
        }
        assert_eq!(decode(&file).unwrap(), image, "{color:?}");
        let info = imagia::info(&file).unwrap();
        assert_eq!((info.width, info.height), (w, h));
        let half = Decode::new(&file).scale(Scale::Half).run().unwrap();
        assert_eq!((half.width(), half.height()), (w / 2, h.div_ceil(2)));
    }
}
