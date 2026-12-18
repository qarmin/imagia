#![cfg(feature = "png")]
#![allow(clippy::unwrap_used)]

#[cfg(feature = "jpeg")]
use imagia::Subsampling;
use imagia::{ColorType, Decode, Encode, Image, Verdict};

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
        .format(imagia::Format::Png)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    assert!(report.image.is_some() && report.error.is_some() && report.partial_error.is_none());

    let report = Decode::new(&bytes[..20]).format(imagia::Format::Png).run_report();
    assert_eq!(report.verdict, Verdict::Lost);
    assert!(report.image.is_none() && report.partial_error.is_some());
}

#[test]
fn cut_png_reports_the_rows_read() {
    let bytes = encoded();
    let report = Decode::new(&bytes[..bytes.len() / 2])
        .format(imagia::Format::Png)
        .run_report();
    let extent = report.extent.unwrap();
    assert_eq!(extent.total_rows, 64);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");

    assert!(Decode::new(&bytes).run_report().extent.is_none());
}

#[cfg(any(feature = "qoi", feature = "pnm", feature = "tga", feature = "dpx", feature = "hdr"))]
fn extent_of_cut(format: imagia::Format, encode: Encode, keep: impl Fn(usize) -> usize) -> imagia::Extent {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(encode)
        .unwrap();
    let report = Decode::new(&bytes[..keep(bytes.len())]).format(format).run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    report.extent.unwrap()
}

#[cfg(feature = "qoi")]
#[test]
fn cut_qoi_reports_the_rows_read() {
    let extent = extent_of_cut(imagia::Format::Qoi, Encode::Qoi, |n| n / 2);
    assert_eq!(extent.total_rows, 64);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");
}

#[cfg(feature = "pnm")]
#[test]
fn cut_pnm_reports_the_rows_read() {
    let extent = extent_of_cut(imagia::Format::Pnm, Encode::Pnm, |n| n - 64 * 3 * 10 - 5);
    assert_eq!(
        extent,
        imagia::Extent {
            valid_rows: 53,
            bottom_up: false,
            total_rows: 64
        }
    );
}

#[cfg(feature = "dpx")]
#[test]
fn cut_dpx_reports_the_rows_read() {
    let extent = extent_of_cut(imagia::Format::Dpx, Encode::Dpx, |n| n - 64 * 3 * 10 - 5);
    assert_eq!(
        extent,
        imagia::Extent {
            valid_rows: 53,
            bottom_up: false,
            total_rows: 64
        }
    );
}

#[cfg(feature = "hdr")]
#[test]
fn cut_hdr_reports_the_rows_read() {
    let extent = extent_of_cut(imagia::Format::Hdr, Encode::Hdr, |n| n / 2);
    assert_eq!(extent.total_rows, 64);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");
}

#[cfg(feature = "exr")]
#[test]
fn cut_exr_reports_the_rows_read() {
    let extent = extent_of_cut(imagia::Format::Exr, Encode::Exr, |n| n * 3 / 4);
    assert_eq!(extent.total_rows, 64);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");
}

#[cfg(feature = "tga")]
#[test]
fn cut_tga_reports_the_rows_read() {
    for encode in [Encode::Tga, Encode::TgaRle] {
        let extent = extent_of_cut(imagia::Format::Tga, encode, |n| 18 + (n - 18) / 2);
        assert_eq!(extent.total_rows, 64);
        assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");
    }
}

#[cfg(feature = "bmp")]
#[test]
fn cut_bottom_up_bmp_reports_the_last_rows_and_fills_the_first() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let source = Image::from_u8(64, 64, ColorType::Rgb, data).unwrap();
    let bytes = source.encode(Encode::Bmp).unwrap();
    let offset = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let mut report = Decode::new(&bytes[..offset + 64 * 3 * 20 + 7])
        .format(imagia::Format::Bmp)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    assert_eq!(
        report.extent.unwrap(),
        imagia::Extent {
            valid_rows: 20,
            bottom_up: true,
            total_rows: 64
        }
    );
    report.fill_unrecovered(imagia::FillMode::Gray);
    let row = 64 * 3;
    let (got, want) = (report.image.unwrap(), source.as_u8().unwrap().to_vec());
    let got = got.as_u8().unwrap();
    assert_eq!(got[44 * row..], want[44 * row..]);
    assert!(got[..44 * row].iter().all(|&v| v == 128));
}

#[cfg(feature = "tga")]
#[test]
fn cut_bottom_up_tga_reports_the_last_rows() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let mut bytes = Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Tga)
        .unwrap();
    bytes[17] &= !0x20;
    let report = Decode::new(&bytes[..bytes.len() - 64 * 3 * 10 - 5])
        .format(imagia::Format::Tga)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    let extent = report.extent.unwrap();
    assert!(
        extent.bottom_up && extent.total_rows == 64 && extent.valid_rows == 54,
        "{extent:?}"
    );
}

#[cfg(feature = "bmp")]
#[test]
fn cut_top_down_bmp_reports_the_rows_read() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let mut bytes = Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Bmp)
        .unwrap();
    bytes[22..26].copy_from_slice(&(-64_i32).to_le_bytes());
    let offset = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let report = Decode::new(&bytes[..offset + 64 * 3 * 20 + 7])
        .format(imagia::Format::Bmp)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    assert_eq!(
        report.extent.unwrap(),
        imagia::Extent {
            valid_rows: 20,
            bottom_up: false,
            total_rows: 64
        }
    );
    assert_eq!(report.recovered_fraction(), Some(20.0 / 64.0));
    assert!(report.is_repairable(0.3));
    assert!(!report.is_repairable(0.5));
}

#[cfg(feature = "bmp")]
#[test]
fn cut_rle_bmp_reports_the_rows_read() {
    let data: Vec<u8> = (0..64 * 64).map(|i| (i * 7 % 251) as u8).collect();
    let image = Image::new(64, 64, 8, ColorType::Gray, imagia::Pixels::U8(data)).unwrap();
    let mut bytes = image.encode(Encode::BmpRle).unwrap();
    bytes[22..26].copy_from_slice(&(-64_i32).to_le_bytes());
    let report = Decode::new(&bytes[..bytes.len() / 2])
        .format(imagia::Format::Bmp)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    let extent = report.extent.unwrap();
    assert_eq!(extent.total_rows, 64);
    assert!((20..44).contains(&extent.valid_rows), "{extent:?}");
}

#[cfg(feature = "jpeg")]
#[test]
fn damaged_jpeg_with_restarts_reports_the_leading_rows() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let image = Image::from_u8(64, 64, ColorType::Rgb, data).unwrap();
    {
        let interval = 4_u16;
        let mut bytes = image
            .encode(Encode::JpegRestart {
                quality: 90,
                subsampling: Subsampling::S420,
                interval,
                optimize: false,
            })
            .unwrap();
        let at = bytes.len() / 2;
        bytes[at..at + 8].fill(0xFF);
        let report = Decode::new(&bytes).format(imagia::Format::Jpeg).run_report();
        assert_eq!(report.verdict, Verdict::Partial);
        let extent = report.extent.unwrap();
        assert_eq!(extent.total_rows, 64);
        assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");
    }
}

#[cfg(feature = "tiff")]
#[test]
fn damaged_tiff_strip_reports_the_rows_before_it() {
    let data: Vec<u8> = (0..256 * 256 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let mut bytes = Image::from_u8(256, 256, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Tiff)
        .unwrap();
    let damaged = bytes.len() * 3 / 4;
    bytes[damaged..damaged + 400].fill(0xFF);
    let report = Decode::new(&bytes).format(imagia::Format::Tiff).run_report();
    assert_eq!(report.verdict, Verdict::Partial, "{:?}", report.partial_error);
    let extent = report.extent.unwrap();
    assert_eq!(extent.total_rows, 256);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 256, "{extent:?}");
}

#[cfg(feature = "tiff")]
#[test]
fn tiff_anomalies_list_every_out_of_file_part() {
    let data: Vec<u8> = (0..256 * 256 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = Image::from_u8(256, 256, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Tiff)
        .unwrap();
    assert!(Decode::new(&bytes).anomalies().unwrap().is_empty());
    let cut = &bytes[..bytes.len() / 2];
    let messages: Vec<String> = Decode::new(cut)
        .anomalies()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(!messages.is_empty(), "{messages:?}");
    Decode::new(cut).strict(true).run().unwrap_err();
}

#[test]
#[cfg(feature = "webp")]
fn cut_lossy_webp_reports_the_rows_read() {
    let data: Vec<u8> = (0..128 * 128 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = Image::from_u8(128, 128, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::WebpLossy { quality: 80 })
        .unwrap();
    let report = Decode::new(&bytes[..bytes.len() * 2 / 3])
        .format(imagia::Format::Webp)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial, "{:?}", report.partial_error);
    let extent = report.extent.unwrap();
    assert_eq!(extent.total_rows, 128);
    assert!(extent.valid_rows < 128, "{extent:?}");
}

#[test]
#[cfg(feature = "webp")]
fn cut_lossless_webp_reports_the_rows_read() {
    let data: Vec<u8> = (0..128 * 128 * 3)
        .map(|i| (i as u32).wrapping_mul(2654435761).rotate_left(7) as u8)
        .collect();
    let bytes = Image::from_u8(128, 128, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Webp)
        .unwrap();
    let report = Decode::new(&bytes[..bytes.len() * 2 / 3])
        .format(imagia::Format::Webp)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial, "{:?}", report.partial_error);
    let extent = report.extent.unwrap();
    assert_eq!(extent.total_rows, 128);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 128, "{extent:?}");
}

#[test]
#[cfg(feature = "jpeg2000")]
fn damaged_tile_part_reports_the_tile_rows_before_it() {
    let data: Vec<u8> = (0..256 * 256 * 3)
        .map(|i| (i as u32).wrapping_mul(2654435761).rotate_left(7) as u8)
        .collect();
    let mut bytes = Image::from_u8(256, 256, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Jpeg2000With {
            resolutions: 3,
            codeblock: 32,
            style: 0,
            tile: 64,
            layers: 1,
            order: 0,
        })
        .unwrap();
    let sots: Vec<usize> = bytes
        .windows(2)
        .enumerate()
        .filter(|(_, w)| *w == [0xFF, 0x90])
        .map(|(i, _)| i)
        .collect();
    let at = sots[8];
    bytes[at + 1] = 0x00;
    bytes[at + 2..at + 6].fill(0);
    let report = Decode::new(&bytes).run_report();
    assert_eq!(report.verdict, Verdict::Partial, "{:?}", report.partial_error);
    let extent = report.extent.unwrap();
    assert_eq!((extent.valid_rows, extent.total_rows), (128, 256));
}

#[cfg(feature = "bmp")]
#[test]
fn fill_unrecovered_rows_by_mode() {
    use imagia::FillMode;
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let mut bytes = Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Bmp)
        .unwrap();
    bytes[22..26].copy_from_slice(&(-64_i32).to_le_bytes());
    let offset = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let cut = &bytes[..offset + 64 * 3 * 20 + 7];
    let row = 64 * 3;
    let fill = |mode| {
        let mut report = Decode::new(cut).format(imagia::Format::Bmp).run_report();
        let before = report.image.clone().unwrap();
        report.fill_unrecovered(mode);
        (before, report.image.unwrap())
    };
    let (before, zeros) = fill(FillMode::Zeros);
    let (b, z) = (before.as_u8().unwrap(), zeros.as_u8().unwrap());
    assert_eq!(b[..20 * row], z[..20 * row]);
    assert!(z[20 * row..].iter().all(|&s| s == 0));
    let (_, gray) = fill(FillMode::Gray);
    assert!(gray.as_u8().unwrap()[20 * row..].iter().all(|&s| s == 128));
    let (_, prev) = fill(FillMode::PreviousRow);
    let p = prev.as_u8().unwrap();
    assert_eq!(p[63 * row..], b[19 * row..20 * row]);
    let (_, transparent) = fill(FillMode::Transparent);
    assert!(transparent.as_u8().unwrap()[20 * row..].iter().all(|&s| s == 0));
}

#[cfg(feature = "dds")]
#[test]
fn cut_dds_reports_the_rows_read() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Dds)
        .unwrap();
    let report = Decode::new(&bytes[..=(128 + (bytes.len() - 128) / 2)])
        .format(imagia::Format::Dds)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    let extent = report.extent.unwrap();
    assert_eq!(extent.total_rows, 64);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");
}

#[cfg(feature = "psd")]
#[test]
fn cut_psd_reports_the_rows_of_the_last_plane() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::Psd)
        .unwrap();
    let report = Decode::new(&bytes[..bytes.len() * 9 / 10])
        .format(imagia::Format::Psd)
        .run_report();
    assert_eq!(report.verdict, Verdict::Partial);
    let extent = report.extent.unwrap();
    assert_eq!(extent.total_rows, 64);
    assert!(extent.valid_rows > 0 && extent.valid_rows < 64, "{extent:?}");
}

#[test]
fn anomalies_lists_every_bad_crc_and_trailing_data() {
    let mut bytes = encoded();
    assert!(Decode::new(&bytes).anomalies().unwrap().is_empty());
    bytes[29] ^= 0xFF;
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    bytes.extend_from_slice(b"junk");
    let found = Decode::new(&bytes).anomalies().unwrap();
    let messages: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert_eq!(
        messages.iter().filter(|m| m.contains("bad CRC")).count(),
        2,
        "{messages:?}"
    );
    assert!(messages.iter().any(|m| m.contains("data after IEND")), "{messages:?}");
}

#[cfg(feature = "jpeg")]
#[test]
fn jpeg_anomalies_list_restart_mismatch_and_trailing_data() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let image = Image::from_u8(64, 64, ColorType::Rgb, data).unwrap();
    let mut bytes = image
        .encode(Encode::JpegRestart {
            quality: 90,
            subsampling: Subsampling::S420,
            interval: 4,
            optimize: false,
        })
        .unwrap();
    assert!(Decode::new(&bytes).anomalies().unwrap().is_empty());
    let dri = bytes.windows(4).position(|w| w == [0xFF, 0xDD, 0x00, 0x04]).unwrap();
    bytes[dri + 5] = 2;
    bytes.extend_from_slice(b"junk");
    let messages: Vec<String> = Decode::new(&bytes)
        .anomalies()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("restart marker count")),
        "{messages:?}"
    );
    assert!(messages.iter().any(|m| m.contains("data after EOI")), "{messages:?}");
}

#[test]
fn check_accepts_intact_files_and_names_the_damage() {
    let bytes = encoded();
    Decode::new(&bytes).check().unwrap();
    let cut = &bytes[..bytes.len() - 20];
    let error = Decode::new(cut).check().unwrap_err();
    assert!(error.kind() != imagia::ErrorKind::Io, "{error}");
    let mut flipped = bytes.clone();
    flipped[29] ^= 0xFF;
    assert_eq!(
        Decode::new(&flipped).check().unwrap_err().kind(),
        imagia::ErrorKind::BadChecksum
    );
    assert!(Decode::new(b"not an image").check().is_err());
}

#[cfg(feature = "jpeg")]
#[test]
fn check_of_a_jpeg_reads_the_scan_at_eighth_size() {
    let data: Vec<u8> = (0..64 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = Image::from_u8(64, 64, ColorType::Rgb, data)
        .unwrap()
        .encode(Encode::JPEG_DEFAULT)
        .unwrap();
    Decode::new(&bytes).check().unwrap();
    assert!(Decode::new(&bytes[..bytes.len() * 2 / 3]).check().is_err());
}
