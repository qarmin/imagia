//! Photoshop files built here: ZIP data of one or several streams, transparent CMYK composites.
#![cfg(feature = "psd")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode};

const GRAY: u8 = 1;
const RGB: u8 = 3;
const CMYK: u8 = 4;
const RAW: u8 = 0;
const ZIP: u8 = 2;
/// Layer sections: a layer count of -1 says that the first extra channel is the transparency of the composite.
const TRANSPARENT: [u8; 8] = [0, 0, 0, 2, 0xFF, 0xFF, 0, 0];

/// One row of 8-bit samples.
fn psd(mode: u8, channels: u8, width: u8, layers: &[u8], compression: u8, data: &[u8]) -> Vec<u8> {
    let mut file = b"8BPS\0\x01\0\0\0\0\0\0\0".to_vec();
    file.extend_from_slice(&[channels, 0, 0, 0, 1, 0, 0, 0, width, 0, 8, 0, mode]);
    file.extend_from_slice(&[0; 8]);
    file.extend_from_slice(&(layers.len() as u32).to_be_bytes());
    file.extend_from_slice(layers);
    file.extend_from_slice(&[0, compression]);
    file.extend_from_slice(data);
    file
}

/// A zlib stream of one stored block.
fn zlib(data: &[u8]) -> Vec<u8> {
    let len = data.len() as u16;
    let mut out = vec![0x78, 0x01, 1];
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(data);
    let (a, b) = data.iter().fold((1u32, 0u32), |(a, b), &v| {
        let a = (a + u32::from(v)) % 65521;
        (a, (b + a) % 65521)
    });
    out.extend_from_slice(&(b << 16 | a).to_be_bytes());
    out
}

#[test]
fn zip_data_is_one_stream_or_one_per_channel() {
    let planes = [[1u8, 2], [3, 4], [5, 6]];
    let whole = zlib(planes.as_flattened());
    let split: Vec<u8> = planes.iter().flat_map(|p| zlib(p)).collect();
    for (name, data) in [("one", &whole), ("three", &split)] {
        let image = Decode::new(&psd(RGB, 3, 2, &[], ZIP, data)).run().unwrap();
        assert_eq!(image.samples_u16(), [1, 3, 5, 2, 4, 6], "{name}");
    }
    let missing = &split[..zlib(&planes[0]).len() * 2];
    Decode::new(&psd(RGB, 3, 2, &[], ZIP, missing)).run().unwrap_err();
    let partial = Decode::new(&psd(RGB, 3, 2, &[], ZIP, missing))
        .partial(true)
        .run()
        .unwrap();
    assert_eq!(partial.samples_u16(), [1, 3, 0, 2, 4, 0]);
}

#[test]
fn a_transparent_cmyk_composite_keeps_its_alpha() {
    // 255 is no ink; half transparent cyan blended with white, opaque black, nothing
    let planes = [
        [127u8, 255, 255],
        [255, 255, 255],
        [255, 255, 255],
        [255, 0, 255],
        [128, 255, 0],
    ];
    let file = psd(CMYK, 5, 3, &TRANSPARENT, RAW, planes.as_flattened());
    let image = Decode::new(&file).run().unwrap();
    assert_eq!(image.color(), ColorType::Rgba);
    assert_eq!(image.samples_u16(), [0, 255, 255, 128, 0, 0, 0, 255, 0, 0, 0, 0]);
    assert_eq!(imagia::info(&file).unwrap().channels, 4);
}

#[test]
fn a_fifth_cmyk_channel_without_the_flag_is_a_spot_colour() {
    let planes = [[0u8], [255], [255], [255], [9]];
    let file = psd(CMYK, 5, 1, &[], RAW, planes.as_flattened());
    let image = Decode::new(&file).run().unwrap();
    assert_eq!(
        (image.color(), image.samples_u16()),
        (ColorType::Rgb, vec![0, 255, 255])
    );
    let gray = Decode::new(&psd(GRAY, 2, 1, &[], RAW, &[7, 9])).run().unwrap();
    assert_eq!((gray.color(), gray.samples_u16()), (ColorType::GrayAlpha, vec![7, 9]));
}
