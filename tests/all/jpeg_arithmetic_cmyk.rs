//! Arithmetic coded CMYK and YCCK streams (made with `jpegtran -arithmetic` from the Huffman ones) decode to the same pixels.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{Decode, Scale};

#[test]
fn arithmetic_cmyk_equals_huffman_cmyk() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg");
    for size in ["61x37", "64x48"] {
        for name in ["cmyk", "magick-ycck", "pillow-cmyk-adobe"] {
            let huffman = std::fs::read(dir.join(format!("src00-{size}-{name}.jpg"))).unwrap();
            let arithmetic = std::fs::read(dir.join(format!("src00-{size}-jpegtran-arithmetic-{name}.jpg"))).unwrap();
            for scale in [Scale::Full, Scale::Half, Scale::ThreeEighths] {
                let expected = Decode::new(&huffman).scale(scale).run().unwrap();
                let actual = Decode::new(&arithmetic).scale(scale).run().unwrap();
                assert_eq!(actual, expected, "{size} {name} {scale:?}");
            }
            assert_eq!(
                imagia::decode_jpeg_cmyk(&arithmetic).unwrap(),
                imagia::decode_jpeg_cmyk(&huffman).unwrap(),
                "{size} {name} inks"
            );
        }
    }
}
