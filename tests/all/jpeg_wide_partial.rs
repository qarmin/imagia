//! `Decode::partial` of the JPEG streams that only the `wide` decoder reads: 12 bits per sample and arithmetic coding.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Image, Scale, Subsampling, Verdict};

const WIDTH: u32 = 120;
const HEIGHT: u32 = 168;
const QUALITY: u8 = 85;

fn sample(i: u32, channels: u32, max: u32) -> u32 {
    let (x, y, c) = (i / channels % WIDTH, i / channels / WIDTH, i % channels);
    ((x * 5 + y * 3 + c * 40) % 256 + ((x * 7) ^ (y * 11)) % 32) * max / 287
}

fn channels(color: ColorType) -> u32 {
    if color == ColorType::Gray { 1 } else { 3 }
}

fn deep(color: ColorType) -> Image {
    let n = channels(color);
    let samples = (0..WIDTH * HEIGHT * n).map(|i| sample(i, n, 4095) as u16).collect();
    Image::from_u16(WIDTH, HEIGHT, 12, color, samples).unwrap()
}

fn plain(color: ColorType) -> Image {
    let n = channels(color);
    let samples = (0..WIDTH * HEIGHT * n).map(|i| sample(i, n, 255) as u8).collect();
    Image::from_u8(WIDTH, HEIGHT, color, samples).unwrap()
}

fn sequential_files() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for color in [ColorType::Gray, ColorType::Rgb] {
        for subsampling in [Subsampling::S444, Subsampling::S420] {
            let (quality, name) = (QUALITY, format!("{color:?} {subsampling:?}"));
            let twelve = deep(color).encode(Encode::Jpeg12 { quality, subsampling }).unwrap();
            let arithmetic = plain(color)
                .encode(Encode::JpegArithmetic { quality, subsampling })
                .unwrap();
            files.push((format!("12-bit {name}"), twelve));
            files.push((format!("arithmetic {name}"), arithmetic));
        }
    }
    files
}

fn row(image: &Image, y: usize) -> Vec<u16> {
    let len = image.width() as usize * image.channels();
    image.samples_u16()[y * len..][..len].to_vec()
}

/// Position after the first start of scan segment.
fn scan_data(file: &[u8]) -> usize {
    let sos = file.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    sos + 2 + usize::from(u16::from_be_bytes([file[sos + 2], file[sos + 3]]))
}

#[test]
fn a_cut_file_keeps_the_rows_before_the_cut() {
    for (name, file) in sequential_files() {
        for scale in [Scale::Full, Scale::Half] {
            let whole = Decode::new(&file).scale(scale).run().unwrap();
            let mut last = 0;
            for percent in [40, 60, 80] {
                let cut = &file[..file.len() * percent / 100];
                assert!(Decode::new(cut).run().is_err(), "{name} {percent}%");
                let report = Decode::new(cut).scale(scale).run_report();
                assert_eq!(report.verdict, Verdict::Partial, "{name} {percent}%");
                let extent = report.extent.unwrap();
                let image = report.image.unwrap();
                assert_eq!((image.width(), image.height()), (whole.width(), whole.height()));
                assert_eq!(extent.total_rows, whole.height() as usize);
                assert!(
                    extent.valid_rows > last && extent.valid_rows < extent.total_rows,
                    "{name} {percent}%: {extent:?} after {last}"
                );
                last = extent.valid_rows;
                for y in 0..extent.valid_rows {
                    assert_eq!(row(&image, y), row(&whole, y), "{name} {percent}% row {y}");
                }
            }
            assert!(last > whole.height() as usize / 2, "{name}: only {last} rows");
        }
    }
}

#[test]
fn a_cut_progressive_arithmetic_file_keeps_its_scans() {
    let file = plain(ColorType::Rgb)
        .encode(Encode::JpegArithmeticProgressive {
            quality: QUALITY,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let whole = imagia::decode(&file).unwrap();
    let difference = |percent: usize| {
        let cut = &file[..file.len() * percent / 100];
        Decode::new(cut).run().unwrap_err();
        let image = Decode::new(cut).partial(true).run().unwrap();
        let (a, b) = (image.samples_u16(), whole.samples_u16());
        a.iter().zip(&b).map(|(&x, &y)| f64::from(x.abs_diff(y))).sum::<f64>() / a.len() as f64
    };
    let (half, most) = (difference(50), difference(90));
    assert!(most < half && most < 6.0, "{half} {most}");
}

#[test]
fn a_lost_restart_interval_leaves_the_others_in_place() {
    const MCUS_PER_ROW: u16 = (WIDTH / 8) as u16;
    let file = plain(ColorType::Gray)
        .encode(Encode::JpegArithmeticRestart {
            quality: QUALITY,
            subsampling: Subsampling::S444,
            interval: MCUS_PER_ROW,
            progressive: false,
        })
        .unwrap();
    let whole = imagia::decode(&file).unwrap();
    let start = scan_data(&file);
    let markers: Vec<usize> = (start..file.len() - 1)
        .filter(|&at| file[at] == 0xFF && (0xD0..=0xD7).contains(&file[at + 1]))
        .collect();
    assert_eq!(markers.len(), HEIGHT as usize / 8 - 1);
    let (lost, block_rows) = (5, markers.len() + 1);
    let mut damaged = file[..markers[lost - 1]].to_vec();
    damaged.extend_from_slice(&file[markers[lost]..]);

    let image = Decode::new(&damaged).partial(true).run().unwrap();
    for y in (0..block_rows * 8).filter(|y| y / 8 != lost) {
        assert_eq!(row(&image, y), row(&whole, y), "row {y}");
    }
    assert!(row(&image, lost * 8).iter().all(|&v| v == 128));
}

#[test]
fn a_bad_code_in_a_twelve_bit_scan_keeps_the_rows_before_it() {
    let mut file = deep(ColorType::Gray)
        .encode(Encode::Jpeg12 {
            quality: QUALITY,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let whole = imagia::decode(&file).unwrap();
    let start = scan_data(&file);
    let middle = start + (file.len() - start) / 2;
    // Stuffed FF bytes: a run of ones is no Huffman code.
    for pair in file[middle..middle + 8].as_chunks_mut::<2>().0 {
        *pair = [0xFF, 0x00];
    }
    imagia::decode(&file).unwrap_err();
    let report = Decode::new(&file).run_report();
    let (extent, image) = (report.extent.unwrap(), report.image.unwrap());
    assert!((40..HEIGHT as usize - 40).contains(&extent.valid_rows), "{extent:?}");
    for y in 0..extent.valid_rows {
        assert_eq!(row(&image, y), row(&whole, y), "row {y}");
    }
}
