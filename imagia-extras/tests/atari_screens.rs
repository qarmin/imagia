//! Atari ST screen formats on files assembled from the hardware description.
#![cfg(all(feature = "degas", feature = "neochrome"))]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Image};
use imagia_extras::{Format, default_options};

const TOS_DEFAULTS: [u16; 4] = [0x777, 0x700, 0x070, 0x770];

/// The same screen as PI1-PI3, PC1-PC3 (literal runs only) and NEO.
fn files(resolution: u16, registers: [u16; 4], planes: usize, line: usize, screen: &[u8]) -> [(Format, Vec<u8>); 3] {
    let mut palette = [0u8; 32];
    for (at, word) in palette.as_chunks_mut::<2>().0.iter_mut().zip(registers) {
        *at = word.to_be_bytes();
    }
    let plain = [&resolution.to_be_bytes()[..], &palette, screen].concat();
    let mut packed = [&(resolution | 0x8000).to_be_bytes()[..], &palette].concat();
    for row in screen.chunks_exact(line * planes) {
        for plane in 0..planes {
            packed.push(line as u8 - 1);
            for words in row.chunks_exact(2 * planes) {
                packed.extend_from_slice(&words[2 * plane..2 * plane + 2]);
            }
        }
    }
    let mut neo = [&[0, 0][..], &resolution.to_be_bytes(), &palette].concat();
    neo.resize(128, 0);
    neo.extend_from_slice(screen);
    [
        (Format::Degas, plain),
        (Format::Degas, packed),
        (Format::Neochrome, neo),
    ]
}

fn first_pixels(format: Format, file: &[u8], count: usize) -> Vec<[u8; 3]> {
    let image = format.decode(file, &default_options()).unwrap();
    image.as_u8().unwrap().as_chunks::<3>().0[..count].to_vec()
}

#[test]
fn the_monochrome_screen_ignores_the_colour_registers() {
    const WHITE: [u8; 3] = [255; 3];
    const BLACK: [u8; 3] = [0; 3];
    let mut screen = vec![0u8; 32000];
    screen[0] = 0b0110_0000;
    for (register, clear, set) in [(0x777, WHITE, BLACK), (0x001, WHITE, BLACK), (0x700, BLACK, WHITE)] {
        let registers = [register, TOS_DEFAULTS[1], TOS_DEFAULTS[2], TOS_DEFAULTS[3]];
        for (format, file) in files(2, registers, 1, 80, &screen) {
            assert_eq!(
                first_pixels(format, &file, 4),
                [clear, set, set, clear],
                "{format:?}, register {register:03x}"
            );
        }
    }
}

#[test]
fn colour_screens_take_a_word_of_every_plane_in_turn() {
    let mut screen = vec![0u8; 32000];
    screen[0] = 0b0101_0000;
    screen[2] = 0b0011_0000;
    let colours = [[255, 255, 255], [255, 0, 0], [0, 255, 0], [255, 255, 0]];
    for (resolution, planes, line) in [(0, 4, 40), (1, 2, 80)] {
        for (format, file) in files(resolution, TOS_DEFAULTS, planes, line, &screen) {
            assert_eq!(
                first_pixels(format, &file, 4),
                colours,
                "{format:?}, resolution {resolution}"
            );
        }
    }
}

#[test]
fn the_monochrome_screen_is_written_in_black_and_white_only() {
    let checks = |light: [u8; 3], dark: [u8; 3]| {
        let samples = (0..640 * 400)
            .flat_map(|i| if i % 3 == 0 { light } else { dark })
            .collect();
        Image::from_u8(640, 400, ColorType::Rgb, samples).unwrap()
    };
    for format in [Format::Degas, Format::Neochrome] {
        for picture in [checks([255; 3], [0; 3]), checks([0; 3], [255; 3])] {
            let file = format.encode(&picture).unwrap();
            assert_eq!(format.decode(&file, &default_options()).unwrap(), picture);
        }
        format.encode(&checks([255, 0, 0], [0; 3])).unwrap_err();
    }
}
