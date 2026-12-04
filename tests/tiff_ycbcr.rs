//! Uncompressed YCbCr TIFF (photometric 6 without JPEG) is converted to RGB; subsampled data (2x2, 2x1 units) is upsampled by replication.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used)]

fn file(subsampling: [u16; 2]) -> Vec<u8> {
    let entries: [(u16, u16, u32, u32); 11] = [
        (256, 3, 1, 2),
        (257, 3, 1, 1),
        (258, 3, 3, 0),
        (259, 3, 1, 1),
        (262, 3, 1, 6),
        (273, 4, 1, 0),
        (277, 3, 1, 3),
        (278, 3, 1, 1),
        (279, 4, 1, 6),
        (530, 3, 2, u32::from(subsampling[0]) | u32::from(subsampling[1]) << 16),
        (284, 3, 1, 1),
    ];
    let ifd_len = 2 + entries.len() * 12 + 4;
    let bits_at = 8 + ifd_len;
    let data_at = bits_at + 6;
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut sorted = entries;
    sorted.sort_by_key(|e| e.0);
    for (tag, kind, count, value) in sorted {
        let value = match tag {
            258 => bits_at as u32,
            273 => data_at as u32,
            _ => value,
        };
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[0; 4]);
    for _ in 0..3 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    out.extend_from_slice(&[100, 128, 128, 50, 128, 200]);
    out
}

#[test]
fn unsubsampled_ycbcr_is_converted() {
    let image = imgalifier::decode(&file([1, 1])).unwrap();
    assert_eq!(image.as_u8().unwrap(), &[100, 100, 100, 151, 0, 50]);
}

#[test]
fn subsampled_ycbcr_replicates_the_chroma() {
    let image = imgalifier::decode(&file([2, 2])).unwrap();
    let samples = image.as_u8().unwrap();
    assert_eq!(samples.len(), 6);
    for (got, want) in samples.iter().zip([201u8, 49, 100, 229, 77, 128]) {
        assert!(got.abs_diff(want) <= 1, "{samples:?}");
    }
}

#[test]
fn odd_subsampling_factors_are_refused() {
    imgalifier::decode(&file([3, 1])).unwrap_err();
}
