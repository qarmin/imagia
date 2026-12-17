//! JPEG 2000 precincts of `Encode::Jpeg2000Precincts`: our decoder and `OpenJPEG` read them, every progression order.
#![cfg(feature = "jpeg2000")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imagia::{ColorType, Encode, Image, decode};

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let mut state = 4321_u32;
    let samples: Vec<u16> = (0..w * h * color.channels() as u32)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / 7 % 200) + (state >> 29)) as u16
        })
        .collect();
    Image::from_samples(w, h, 8, color, samples).unwrap()
}

fn precincts(precinct: u8, tile: u32, layers: u8, order: u8, quality: Option<u8>) -> Encode {
    Encode::Jpeg2000Precincts {
        resolutions: 4,
        codeblock: 32,
        precinct,
        tile,
        layers,
        order,
        quality,
    }
}

#[test]
fn lossless_precincts_round_trip_in_every_order() {
    for color in [ColorType::Gray, ColorType::Rgb] {
        let image = picture(150, 93, color);
        for precinct in [1_u8, 3, 5, 6, 7, 9, 15] {
            for order in 0..5 {
                for (tile, layers) in [(0, 1), (64, 1), (0, 3), (50, 2)] {
                    let stream = image.encode(precincts(precinct, tile, layers, order, None)).unwrap();
                    assert_eq!(
                        decode(&stream).unwrap(),
                        image,
                        "{color:?} precinct {precinct} order {order} tile {tile} layers {layers}"
                    );
                }
            }
        }
    }
}

#[test]
fn lossy_precincts_decode_like_the_same_stream_without() {
    let image = picture(150, 93, ColorType::Rgb);
    let plain = decode(
        &image
            .encode(Encode::Jpeg2000Lossy {
                quality: 60,
                resolutions: 4,
                codeblock: 32,
            })
            .unwrap(),
    )
    .unwrap();
    for precinct in [2_u8, 5, 7] {
        for order in [0, 2, 3, 4] {
            let stream = image.encode(precincts(precinct, 0, 1, order, Some(60))).unwrap();
            assert_eq!(decode(&stream).unwrap(), plain, "precinct {precinct} order {order}");
        }
    }
}

#[test]
fn bad_precinct_exponent_is_refused() {
    picture(8, 8, ColorType::Gray)
        .encode(precincts(16, 0, 1, 0, None))
        .unwrap_err();
}

#[test]
fn openjpeg_reads_the_precincts() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_precincts");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(150, 93, ColorType::Rgb);
    let expected = image.as_u8().unwrap();
    for (precinct, order, tile, layers) in [
        (4_u8, 0_u8, 0_u32, 1_u8),
        (5, 1, 64, 2),
        (6, 2, 0, 1),
        (5, 3, 0, 3),
        (7, 4, 50, 1),
    ] {
        let path = dir.join(format!("p{precinct}_o{order}_t{tile}.j2k"));
        let out = dir.join(format!("p{precinct}_o{order}_t{tile}.ppm"));
        std::fs::write(
            &path,
            image.encode(precincts(precinct, tile, layers, order, None)).unwrap(),
        )
        .unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
            .arg("-i")
            .arg(&path)
            .arg("-o")
            .arg(&out)
            .output()
        else {
            eprintln!("opj_decompress not installed, skipped");
            return;
        };
        assert!(
            run.status.success(),
            "precinct {precinct} order {order}: {}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let ppm = std::fs::read(&out).unwrap();
        assert_eq!(
            &ppm[ppm.len() - expected.len()..],
            expected,
            "precinct {precinct} order {order} tile {tile}"
        );
    }
}
