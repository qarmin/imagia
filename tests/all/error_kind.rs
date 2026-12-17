#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, ErrorKind, Image};

fn png() -> Vec<u8> {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Png)
        .unwrap()
}

fn kind(bytes: &[u8]) -> ErrorKind {
    Decode::new(bytes).strict(true).run().unwrap_err().kind()
}

#[test]
fn damage_is_classified() {
    let intact = png();
    assert_eq!(kind(b"not an image at all"), ErrorKind::UnknownFormat);
    assert_eq!(kind(&intact[..intact.len() - 20]), ErrorKind::Truncated);
    let mut bad_crc = intact;
    let pos = bad_crc.len() - 20;
    bad_crc[pos] ^= 0xFF;
    assert_eq!(kind(&bad_crc), ErrorKind::BadChecksum);
}

#[test]
fn cut_files_of_many_formats_are_truncated() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let image = Image::from_u8(64, 64, ColorType::Rgb, data).unwrap();
    let encoders = [
        Encode::Png,
        Encode::Jpeg {
            quality: 80,
            subsampling: imagia::Subsampling::S420,
        },
        Encode::Gif,
        Encode::Webp,
        Encode::Tiff,
        Encode::Bmp,
        Encode::Qoi,
        Encode::Pnm,
        Encode::Dds,
        Encode::Psd,
        Encode::Jxl,
        Encode::JpegLs,
    ];
    for encoder in encoders {
        let Ok(bytes) = image.encode(encoder) else { continue };
        let cut = &bytes[..bytes.len() * 60 / 100];
        assert_eq!(kind(cut), ErrorKind::Truncated, "{encoder:?}");
    }
}
