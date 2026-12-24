//! AVIF files written by `Encode::Avif` and `Encode::AvifWith` (vendored rav1e) read back through the AVIF decoder.

#![cfg(feature = "avif-encode")]
#![allow(clippy::unwrap_used)]

use imagia::{AvifAlpha, ColorType, Encode, Format, Image, Subsampling, encode_avif_grid};

fn gradient(width: u32, height: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            for c in 0..channels {
                let v = match c {
                    0 => x * 255 / width,
                    1 => y * 255 / height,
                    2 => 128 + (x + y) % 32,
                    _ => 255 - (x * 255 / width) / 2,
                };
                data.push(v as u8);
            }
        }
    }
    Image::from_u8(width, height, color, data).unwrap()
}

fn avif(quality: u8, bits: u8) -> Encode {
    Encode::Avif {
        quality,
        speed: 10,
        alpha_quality: 90,
        bits,
    }
}

fn avif_with(quality: u8, bits: u8, subsampling: Subsampling, alpha: AvifAlpha) -> Encode {
    Encode::AvifWith {
        quality,
        speed: 8,
        alpha_quality: 95,
        bits,
        subsampling,
        alpha,
    }
}

/// Smooth colours under a round alpha edge, noise where nothing is visible.
fn sticker(size: u32) -> Image {
    let centre = size as f32 / 2.0;
    let mut noise = 7u32;
    let mut data = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let distance = (x as f32 + 0.5 - centre).hypot(y as f32 + 0.5 - centre);
            let alpha = ((centre * 0.7 - distance) * 32.0).clamp(0.0, 255.0) as u8;
            if alpha == 0 {
                noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12345);
                data.extend([(noise >> 16) as u8, (noise >> 20) as u8, (noise >> 24) as u8, 0]);
            } else {
                data.extend([(x * 200 / size) as u8, 60, (y * 200 / size) as u8, alpha]);
            }
        }
    }
    Image::from_u8(size, size, ColorType::Rgba, data).unwrap()
}

/// Mean difference of the pictures drawn over black, 0 to 255.
fn visible_error(a: &Image, b: &Image) -> f64 {
    let shown = |image: &Image| -> Vec<f64> {
        let image = image.to_color(ColorType::Rgba).convert_bits(8).unwrap();
        let (pixels, _) = image.as_u8().unwrap().as_chunks::<4>();
        pixels
            .iter()
            .flat_map(|px| [px[0], px[1], px[2]].map(|v| f64::from(v) * f64::from(px[3]) / 255.0))
            .collect()
    };
    let (a, b) = (shown(a), shown(b));
    a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
}

fn mean_abs_error(a: &Image, b: &Image) -> f64 {
    let normalised = |image: &Image| -> Vec<f64> {
        let max = f64::from(image.max_value());
        image
            .samples_u16()
            .iter()
            .map(|&v| f64::from(v) / max * 255.0)
            .collect()
    };
    let (a, b) = (normalised(a), normalised(b));
    a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
}

#[test]
fn round_trips_every_colour_type() {
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
        for bits in [8, 10, 12] {
            let image = gradient(64, 48, color);
            let bytes = image.encode(avif(95, bits)).unwrap();
            assert_eq!(Format::detect(&bytes), Some(Format::Avif));
            let back = imagia::decode(&bytes).unwrap();
            assert_eq!((back.width(), back.height()), (64, 48), "{color:?} {bits}");
            assert_eq!(back.color(), color, "{color:?} {bits}");
            let error = mean_abs_error(&image, &back);
            assert!(error < 4.0, "{color:?} {bits}: mean error {error}");
        }
    }
}

#[test]
fn odd_sizes_work() {
    let image = gradient(37, 23, ColorType::Rgb);
    let back = imagia::decode(&image.encode(avif(90, 8)).unwrap()).unwrap();
    assert_eq!((back.width(), back.height()), (37, 23));
}

#[test]
fn opaque_alpha_is_left_out() {
    let mut image = gradient(32, 32, ColorType::Rgba);
    for px in image.as_u8_mut().unwrap().as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    let with = image.encode(avif(80, 8)).unwrap();
    let rgb = image.to_color(ColorType::Rgb).encode(avif(80, 8)).unwrap();
    assert_eq!(with.len(), rgb.len());
}

#[test]
fn lower_quality_is_smaller() {
    let image = gradient(96, 96, ColorType::Rgb);
    let high = image.encode(avif(95, 8)).unwrap().len();
    let low = image.encode(avif(20, 8)).unwrap().len();
    assert!(low < high, "{low} >= {high}");
}

#[test]
fn threads_do_not_change_the_picture_size() {
    let image = gradient(64, 64, ColorType::Rgb);
    let one = imagia::decode(&image.encode_threaded(avif(80, 8), 1).unwrap()).unwrap();
    let many = imagia::decode(&image.encode_threaded(avif(80, 8), 4).unwrap()).unwrap();
    assert_eq!((one.width(), one.height()), (many.width(), many.height()));
}

#[test]
fn bad_settings_are_refused() {
    let image = gradient(8, 8, ColorType::Rgb);
    for how in [avif(0, 8), avif(101, 8), avif(80, 9), avif(80, 16)] {
        image.encode(how).unwrap_err();
    }
    let slow = Encode::Avif {
        quality: 80,
        speed: 0,
        alpha_quality: 80,
        bits: 8,
    };
    image.encode(slow).unwrap_err();
}

#[test]
fn chroma_sampling_and_depth_are_written_and_kept() {
    let image = gradient(61, 37, ColorType::Rgb);
    // AV1 7.4: Main (0) is 4:2:0 at 8 and 10 bits, High (1) is 4:4:4, Professional (2) has 4:2:2 and 12 bits
    for (subsampling, bits, profile, flags) in [
        (Subsampling::S420, 8, 0, 0x0c),
        (Subsampling::S420, 10, 0, 0x4c),
        (Subsampling::S420, 12, 2, 0x6c),
        (Subsampling::S422, 8, 2, 0x08),
        (Subsampling::S422, 10, 2, 0x48),
        (Subsampling::S422, 12, 2, 0x68),
        (Subsampling::S444, 8, 1, 0x00),
        (Subsampling::S444, 12, 2, 0x60),
    ] {
        let bytes = image
            .encode(avif_with(95, bits, subsampling, AvifAlpha::Straight))
            .unwrap();
        let config = bytes.windows(4).position(|w| w == b"av1C").unwrap() + 4;
        assert_eq!(
            (bytes[config + 1] >> 5, bytes[config + 2]),
            (profile, flags),
            "{subsampling:?} {bits}"
        );
        let back = imagia::decode(&bytes).unwrap();
        assert_eq!((back.width(), back.height()), (61, 37), "{subsampling:?} {bits}");
        let error = mean_abs_error(&image, &back);
        assert!(error < 4.0, "{subsampling:?} {bits}: mean error {error}");
    }
}

#[test]
fn tiny_pictures_with_subsampled_chroma() {
    for (width, height) in [(1, 1), (1, 9), (9, 1), (2, 3)] {
        for subsampling in [Subsampling::S420, Subsampling::S422] {
            let image = Image::from_u8(
                width,
                height,
                ColorType::Rgb,
                [200, 60, 30].repeat((width * height) as usize),
            )
            .unwrap();
            let bytes = image
                .encode(avif_with(95, 8, subsampling, AvifAlpha::Straight))
                .unwrap();
            let back = imagia::decode(&bytes).unwrap();
            assert_eq!((back.width(), back.height()), (width, height));
            let error = mean_abs_error(&image, &back);
            assert!(error < 3.0, "{width}x{height} {subsampling:?}: {error}");
        }
    }
}

#[test]
fn hidden_colours_cost_nothing_when_cleaned_or_premultiplied() {
    let image = sticker(96);
    let encode = |alpha| image.encode(avif_with(80, 8, Subsampling::S444, alpha)).unwrap();
    let straight = encode(AvifAlpha::Straight).len();
    for alpha in [AvifAlpha::Cleaned, AvifAlpha::Premultiplied] {
        let bytes = encode(alpha);
        assert!(bytes.len() * 2 < straight, "{alpha:?}: {} of {straight}", bytes.len());
        let error = visible_error(&image, &imagia::decode(&bytes).unwrap());
        assert!(error < 2.0, "{alpha:?}: {error}");
        assert_eq!(
            bytes.windows(4).any(|w| w == b"prem"),
            alpha == AvifAlpha::Premultiplied,
            "{alpha:?}"
        );
    }
}

fn read_by_tool(tool: &str, args: &[&str], name: &str, bytes: &[u8]) -> Option<Image> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/avif_external");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, output) = (dir.join(format!("{name}.avif")), dir.join(format!("{name}.{tool}.png")));
    std::fs::write(&input, bytes).unwrap();
    let Ok(run) = crate::external::command(tool)
        .args(args)
        .arg(&input)
        .arg(&output)
        .output()
    else {
        return None;
    };
    assert!(
        run.status.success(),
        "{name}: {tool}: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    Some(imagia::decode(&std::fs::read(output).unwrap()).unwrap())
}

#[test]
fn libavif_and_libheif_read_the_files() {
    for (color, bits) in [
        (ColorType::Rgb, 8),
        (ColorType::Rgb, 10),
        (ColorType::Rgba, 10),
        (ColorType::Gray, 8),
        (ColorType::Gray, 10),
    ] {
        let bytes = gradient(96, 64, color).encode(avif(90, bits)).unwrap();
        let ours = imagia::decode(&bytes).unwrap();
        let name = format!("{color:?}{bits}");
        let readers: [(&str, &[&str]); 2] = [("avifdec", &["-d", "16"]), ("heif-dec", &[])];
        for (tool, args) in readers {
            let Some(theirs) = read_by_tool(tool, args, &name, &bytes) else {
                continue;
            };
            assert_eq!((theirs.width(), theirs.height()), (96, 64), "{name} {tool}");
            let error = mean_abs_error(&ours, &theirs.to_color(ours.color()));
            assert!(error < 1.0, "{name} {tool}: mean difference {error} of 255");
        }
    }
}

#[test]
fn libavif_and_libheif_read_subsampled_and_premultiplied_files() {
    let image = sticker(95);
    let mut cases = Vec::new();
    for subsampling in [Subsampling::S444, Subsampling::S422, Subsampling::S420] {
        for bits in [8, 10, 12] {
            cases.push((subsampling, bits, AvifAlpha::Cleaned));
        }
        cases.push((subsampling, 10, AvifAlpha::Premultiplied));
    }
    for (subsampling, bits, alpha) in cases {
        let bytes = image.encode(avif_with(90, bits, subsampling, alpha)).unwrap();
        let ours = imagia::decode(&bytes).unwrap();
        let name = format!("sticker_{subsampling:?}_{bits}_{alpha:?}");
        let readers: [(&str, &[&str]); 2] = [("avifdec", &["-d", "16", "-u", "nearest"]), ("heif-dec", &[])];
        for (tool, args) in readers {
            // heif-dec writes the premultiplied samples as they are
            if tool == "heif-dec" && alpha == AvifAlpha::Premultiplied {
                continue;
            }
            let Some(theirs) = read_by_tool(tool, args, &name, &bytes) else {
                continue;
            };
            let error = visible_error(&ours, &theirs);
            assert!(error < 0.6, "{name} {tool}: mean difference {error} of 255");
        }
    }
}

/// Six 64x66 cells of different colours, the last one with a transparent half when `alpha`.
fn grid_cells(alpha: bool) -> Vec<Image> {
    (0..6u8)
        .map(|n| {
            let color = if alpha && n == 5 {
                ColorType::Rgba
            } else {
                ColorType::Rgb
            };
            let mut data = Vec::new();
            for y in 0..66u8 {
                for x in 0..64u8 {
                    data.extend([40 * n, 2 * x, 3 * y]);
                    if color == ColorType::Rgba {
                        data.push(if x < 32 { 0 } else { 255 });
                    }
                }
            }
            Image::from_u8(64, 66, color, data).unwrap()
        })
        .collect()
}

/// The cells next to each other, `columns` per row.
fn sheet(cells: &[Image], columns: u32) -> Image {
    let (width, height) = (cells[0].width(), cells[0].height());
    let cells: Vec<Image> = cells.iter().map(|cell| cell.to_color(ColorType::Rgba)).collect();
    let rows = cells.len() as u32 / columns;
    let mut data = Vec::new();
    for y in 0..rows * height {
        for column in 0..columns {
            let cell = &cells[(y / height * columns + column) as usize];
            let start = ((y % height) * width * 4) as usize;
            data.extend_from_slice(&cell.as_u8().unwrap()[start..][..width as usize * 4]);
        }
    }
    Image::from_u8(width * columns, height * rows, ColorType::Rgba, data).unwrap()
}

#[test]
fn grid_places_the_cells_row_by_row() {
    for (alpha, handling) in [
        (false, AvifAlpha::Straight),
        (true, AvifAlpha::Cleaned),
        (true, AvifAlpha::Premultiplied),
    ] {
        let cells = grid_cells(alpha);
        let how = avif_with(90, 10, Subsampling::S420, handling);
        let bytes = encode_avif_grid(&cells, 3, how, 2).unwrap();
        assert_eq!(bytes, encode_avif_grid(&cells, 3, how, 1).unwrap(), "threads");
        let expected = sheet(&cells, 3);
        let ours = imagia::decode(&bytes).unwrap();
        assert_eq!((ours.width(), ours.height()), (192, 132));
        assert_eq!(ours.color() == ColorType::Rgba, alpha);
        let error = visible_error(&expected, &ours);
        assert!(error < 2.0, "{handling:?}: {error}");

        let name = format!("grid_{alpha}_{handling:?}");
        let readers: [(&str, &[&str]); 2] = [("avifdec", &["-d", "16", "-u", "nearest"]), ("heif-dec", &[])];
        for (tool, args) in readers {
            if let Some(theirs) = read_by_tool(tool, args, &name, &bytes) {
                let error = visible_error(&ours, &theirs);
                assert!(error < 0.6, "{name} {tool}: mean difference {error} of 255");
            }
        }
    }
}

#[test]
fn grid_mixes_gray_and_colour_cells() {
    let gray = gradient(64, 64, ColorType::Gray);
    let color = gradient(64, 64, ColorType::Rgb);
    let how = avif(95, 8);
    let decoded = |cells: &[Image]| imagia::decode(&encode_avif_grid(cells, 1, how, 1).unwrap()).unwrap();
    assert_eq!(decoded(&[gray.clone(), gray.clone()]).color(), ColorType::Gray);
    let mixed = decoded(&[gray.clone(), color.clone()]);
    assert!(mean_abs_error(&sheet(&[gray.clone(), color], 1).to_color(ColorType::Rgb), &mixed) < 4.0);
    assert_eq!(
        encode_avif_grid(std::slice::from_ref(&gray), 1, how, 1).unwrap(),
        gray.encode(how).unwrap()
    );
}

#[test]
fn grid_refuses_cells_readers_would_not_take() {
    let cell = |width, height| gradient(width, height, ColorType::Rgb);
    let subsampled = avif_with(80, 8, Subsampling::S420, AvifAlpha::Straight);
    for (cells, columns, how) in [
        (vec![], 1, subsampled),
        (vec![cell(64, 64), cell(64, 64)], 0, subsampled),
        (vec![cell(64, 64), cell(64, 64), cell(64, 64)], 2, subsampled),
        (vec![cell(64, 64), cell(66, 64)], 2, subsampled),
        (vec![cell(48, 64), cell(48, 64)], 2, subsampled),
        (vec![cell(65, 64), cell(65, 64)], 2, subsampled),
        (vec![cell(64, 64), cell(64, 64)], 2, Encode::Png),
    ] {
        encode_avif_grid(&cells, columns, how, 1).unwrap_err();
    }
}

#[test]
fn metadata_can_be_embedded_into_a_grid() {
    let cells = grid_cells(true);
    let how = avif_with(80, 8, Subsampling::S420, AvifAlpha::Premultiplied);
    let bytes = encode_avif_grid(&cells, 2, how, 0).unwrap();
    let xmp = b"<x:xmpmeta xmlns:x='adobe:ns:meta/'/>".to_vec();
    let meta = imagia::Metadata {
        xmp: Some(xmp.clone()),
        ..imagia::Metadata::default()
    };
    let with = imagia::embed_metadata(&bytes, &meta).unwrap();
    assert_eq!(imagia::metadata(&with).unwrap().xmp, Some(xmp));
    assert_eq!(imagia::decode(&with).unwrap(), imagia::decode(&bytes).unwrap());
}
