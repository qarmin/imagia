#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use imgalifier::{ColorType, Decode, Encode, Image, Subsampling};

fn picture(w: u32, h: u32) -> Image {
    let data: Vec<u8> = (0..w as usize * h as usize * 3)
        .map(|i| {
            ((i / 3 % w as usize) * 3 + (i / 3 / w as usize) * 2) as u8
                ^ ((i as u32).wrapping_mul(2_654_435_761) >> 29) as u8
        })
        .collect();
    Image::from_u8(w, h, ColorType::Rgb, data).unwrap()
}

fn marker_offsets(bytes: &[u8]) -> Vec<usize> {
    (0..bytes.len() - 1)
        .filter(|&i| bytes[i] == 0xFF && (0xD0..=0xD7).contains(&bytes[i + 1]))
        .collect()
}

#[test]
fn damaged_restart_interval_is_skipped() {
    let image = picture(64, 64);
    let encode = Encode::JpegRestart {
        quality: 85,
        subsampling: Subsampling::S444,
        interval: 4,
        optimize: false,
    };
    let bytes = image.encode(encode).unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    let markers = marker_offsets(&bytes);
    assert_eq!(markers.len(), 15);
    let (from, to) = (markers[4] + 2, markers[5]);
    for fill in [[0xFF, 0x00], [0x00, 0x00], [0xAA, 0x55]] {
        let mut copy = bytes.clone();
        for (k, byte) in copy[from..to].iter_mut().enumerate() {
            *byte = fill[k % 2];
        }
        let got = Decode::new(&copy).partial(true).run().unwrap();
        assert_eq!((got.width(), got.height()), (64, 64));
        let stride = 64 * 3;
        let (a, b) = (whole.samples_u16(), got.samples_u16());
        assert_eq!(a[24 * stride..], b[24 * stride..], "fill {fill:?}");
    }
}

fn with_comment(bytes: &[u8], segment: &[u8]) -> Vec<u8> {
    let mut out = bytes[..2].to_vec();
    out.extend_from_slice(segment);
    out.extend_from_slice(&bytes[2..]);
    out
}

#[test]
fn damaged_app_and_comment_segments_are_skipped() {
    let image = picture(32, 32);
    let bytes = image
        .encode(Encode::Jpeg {
            quality: 85,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    let past_the_end = [0xFF, 0xFE, 0xFF, 0xF0, b'a', b'b', b'c'];
    let wrong_length = [0xFF, 0xE1, 0x00, 0x03, b'a', b'b', b'c', b'd', b'e', b'f'];
    for segment in [&past_the_end[..], &wrong_length[..]] {
        let damaged = with_comment(&bytes, segment);
        Decode::new(&damaged).run().unwrap_err();
        let got = Decode::new(&damaged).partial(true).run().unwrap();
        assert_eq!(got.samples_u16(), whole.samples_u16());
    }
}

#[test]
fn cut_progressive_file_keeps_the_decoded_scans() {
    let image = picture(64, 64);
    let bytes = image
        .encode(Encode::JpegProgressive {
            quality: 85,
            subsampling: Subsampling::S420,
        })
        .unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    let sos: Vec<usize> = (0..bytes.len() - 1)
        .filter(|&i| bytes[i] == 0xFF && bytes[i + 1] == 0xDA)
        .collect();
    assert!(sos.len() > 3);
    let error = |cut: usize| -> f64 {
        let got = Decode::new(&bytes[..cut]).partial(true).run().unwrap();
        let sum: u64 = whole
            .samples_u16()
            .iter()
            .zip(got.samples_u16())
            .map(|(a, b)| (i64::from(*a) - i64::from(b)).unsigned_abs().pow(2))
            .sum();
        sum as f64
    };
    Decode::new(&bytes[..bytes.len() - 20]).strict(true).run().unwrap_err();
    let mid_first = usize::midpoint(sos[0], sos[1]);
    let mid_last = usize::midpoint(sos[sos.len() - 1], bytes.len());
    let (first, last) = (error(mid_first), error(mid_last));
    assert!(last < first, "later cut {last} not better than earlier cut {first}");
    assert!(error(sos[sos.len() - 1] + 10) <= first);
}

#[test]
fn damaged_progressive_scan_header_does_not_stop_the_later_scans() {
    let image = picture(64, 64);
    let bytes = image
        .encode(Encode::JpegProgressive {
            quality: 85,
            subsampling: Subsampling::S420,
        })
        .unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    let sos: Vec<usize> = (0..bytes.len() - 1)
        .filter(|&i| bytes[i] == 0xFF && bytes[i + 1] == 0xDA)
        .collect();
    let error = |data: &[u8]| -> u64 {
        let got = Decode::new(data).partial(true).run().unwrap();
        whole
            .samples_u16()
            .iter()
            .zip(got.samples_u16())
            .map(|(a, b)| (i64::from(*a) - i64::from(b)).unsigned_abs().pow(2))
            .sum()
    };
    let mut better_than_cut = false;
    for k in 1..sos.len() - 1 {
        let mut damaged = bytes.clone();
        damaged[sos[k] + 4] = 0;
        Decode::new(&damaged).run().unwrap_err();
        let kept = error(&damaged);
        let removed = error(&[&bytes[..sos[k]], &bytes[sos[k + 1]..]].concat());
        assert!(kept <= removed, "scan {k}: {kept} against {removed}");
        better_than_cut |= kept < error(&bytes[..sos[k]]);
    }
    assert!(better_than_cut);
}

fn without_segments(bytes: &[u8], marker: u8) -> Vec<u8> {
    let mut out = bytes[..2].to_vec();
    let mut at = 2;
    while bytes[at] == 0xFF && bytes[at + 1] != 0xDA {
        let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if bytes[at + 1] != marker {
            out.extend_from_slice(&bytes[at..at + 2 + len]);
        }
        at += 2 + len;
    }
    out.extend_from_slice(&bytes[at..]);
    out
}

#[test]
fn missing_soi_and_quantisation_tables_fall_back_to_the_defaults() {
    let image = picture(48, 40);
    let bytes = image
        .encode(Encode::Jpeg {
            quality: 50,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let whole = Decode::new(&bytes).run().unwrap();

    let no_soi = &bytes[2..];
    Decode::new(no_soi).format(imgalifier::Format::Jpeg).run().unwrap_err();
    let got = Decode::new(no_soi)
        .format(imgalifier::Format::Jpeg)
        .partial(true)
        .run()
        .unwrap();
    assert_eq!(got.samples_u16(), whole.samples_u16());

    let no_dqt = without_segments(&bytes, 0xDB);
    assert!(no_dqt.len() < bytes.len());
    let got = Decode::new(&no_dqt).partial(true).run().unwrap();
    assert_eq!(got.samples_u16(), whole.samples_u16());
}
