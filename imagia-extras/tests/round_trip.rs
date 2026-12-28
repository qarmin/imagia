//! Every format encodes some picture and reads it back with the same size.
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Image, Pixels};
use imagia_extras::{Format, default_options};

const FIXED_SIDES: [(u32, u32); 8] = [
    (61, 37),
    (64, 48),
    (256, 240),
    (160, 200),
    (256, 192),
    (320, 200),
    (640, 200),
    (576, 720),
];

fn picture(width: u32, height: u32, color: ColorType, bits: u8, flat: bool) -> Image {
    let channels = color.channels();
    let top = (1u32 << bits) - 1;
    let samples = (0..width * height * channels as u32)
        .map(|i| {
            if flat {
                u8::from(bits == 1)
            } else {
                ((i * 7 + i / width * 3) % (top + 1)) as u8
            }
        })
        .collect();
    Image::new(width, height, bits, color, Pixels::U8(samples)).unwrap()
}

#[test]
fn every_format_round_trips_some_picture() {
    let mut failures = Vec::new();
    for &format in Format::ALL {
        let mut worked = false;
        'tries: for (width, height) in FIXED_SIDES {
            for (color, bits, flat) in [
                (ColorType::Rgb, 8, false),
                (ColorType::Gray, 8, false),
                (ColorType::Gray, 1, false),
                (ColorType::Rgba, 8, false),
                (ColorType::Gray, 8, true),
                (ColorType::Gray, 1, true),
            ] {
                let image = picture(width, height, color, bits, flat);
                let Ok(bytes) = format.encode(&image) else { continue };
                match format.decode(&bytes, &default_options()) {
                    Ok(back) if back.width() == width && back.height() == height => {
                        worked = true;
                        break 'tries;
                    }
                    other => failures.push(format!(
                        "{format:?} {width}x{height} {color:?}: {:?}",
                        other.map(|i| (i.width(), i.height()))
                    )),
                }
            }
        }
        if !worked {
            failures.push(format!("{format:?}: nothing encoded and decoded"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Formats whose encoder loses samples by design: block compression (ASTC, PKM), 6-bit samples (HRZ), 5-6-5 colour (Palm), a fixed palette (Sixel) and premultiplied alpha (Xcursor).
const LOSSY: [Format; 6] = [
    Format::Astc,
    Format::Pkm,
    Format::Hrz,
    Format::Palm,
    Format::Sixel,
    Format::Xcursor,
];

const COMPARED_SIDES: [(u32, u32); 4] = [(61, 37), (256, 192), (320, 200), (576, 720)];

#[test]
fn lossless_formats_return_the_same_samples() {
    let mut differences = Vec::new();
    let mut compared = 0;
    for &format in Format::ALL.iter().filter(|f| !LOSSY.contains(f)) {
        for (width, height) in COMPARED_SIDES {
            for (color, bits) in [
                (ColorType::Rgb, 8),
                (ColorType::Gray, 8),
                (ColorType::Gray, 1),
                (ColorType::Rgba, 8),
            ] {
                let image = picture(width, height, color, bits, false);
                let Ok(bytes) = format.encode(&image) else { continue };
                let Ok(back) = format.decode(&bytes, &default_options()) else {
                    continue;
                };
                if back.color() == color && back.bits() == bits && back.width() == width && back.height() == height {
                    compared += 1;
                    if back != image {
                        differences.push(format!("{format:?} {width}x{height} {color:?} {bits} bit"));
                    }
                }
            }
        }
    }
    assert!(compared > 100, "{compared} comparisons");
    assert!(differences.is_empty(), "{differences:#?}");
}

const THIN_SIDES: [(u32, u32); 5] = [(1, 1), (1, 40), (40, 1), (2, 2), (3, 5)];

#[test]
fn every_depth_of_a_thin_picture_is_read_back() {
    let mut failures = Vec::new();
    let mut compared = 0;
    for &format in Format::ALL {
        for (width, height) in THIN_SIDES {
            for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
                for bits in [1, 2, 4, 8, 10, 12, 16] {
                    let count = (width * height) as usize * color.channels();
                    let top = (1u32 << bits) - 1;
                    let samples = (0..count as u32).map(|i| ((i * 37 + 5) % (top + 1)) as u16).collect();
                    let image = Image::from_samples(width, height, bits, color, samples).unwrap();
                    let Ok(bytes) = format.encode(&image) else { continue };
                    let name = format!("{format:?} {width}x{height} {color:?} {bits} bit");
                    match format.decode(&bytes, &default_options()) {
                        Ok(back) if (back.width(), back.height()) != (width, height) => {
                            failures.push(format!("{name}: {}x{}", back.width(), back.height()));
                        }
                        Ok(back) if back.color() == color && back.bits() == bits && !LOSSY.contains(&format) => {
                            compared += 1;
                            if back != image {
                                failures.push(format!("{name}: other samples"));
                            }
                        }
                        Ok(_) => {}
                        Err(e) => failures.push(format!("{name}: {e}")),
                    }
                }
            }
        }
    }
    assert!(compared > 100, "{compared} comparisons");
    assert!(failures.is_empty(), "{failures:#?}");
}
