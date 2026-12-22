#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Image, Subsampling};

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let data: Vec<u8> = (0..w as usize * h as usize * channels)
        .map(|i| {
            let (x, y) = ((i / channels) as u32 % w, (i / channels) as u32 / w);
            ((x * 3 + y * 5 + (i % channels) as u32 * 40) % 256) as u8
                ^ ((i as u32).wrapping_mul(2_654_435_761) >> 29) as u8
        })
        .collect();
    Image::from_u8(w, h, color, data).unwrap()
}

#[test]
fn progressive_jpeg_decode_bands_match_the_serial_decode() {
    for (color, subsampling) in [
        (ColorType::Rgb, Subsampling::S420),
        (ColorType::Rgb, Subsampling::S422),
        (ColorType::Rgb, Subsampling::S444),
        (ColorType::Gray, Subsampling::S420),
    ] {
        let image = picture(1203, 907, color);
        let bytes = image
            .encode(Encode::JpegProgressive {
                quality: 85,
                subsampling,
            })
            .unwrap();
        let single = Decode::new(&bytes).threads(1).run().unwrap();
        for threads in [2, 3, 8] {
            let banded = Decode::new(&bytes).threads(threads).run().unwrap();
            assert_eq!(single, banded, "{color:?} {subsampling:?} {threads} threads");
        }
    }
}

#[test]
fn restart_jpeg_decode_bands_match_the_serial_decode() {
    for (color, subsampling) in [
        (ColorType::Rgb, Subsampling::S420),
        (ColorType::Rgb, Subsampling::S444),
        (ColorType::Gray, Subsampling::S420),
    ] {
        let image = picture(1203, 907, color);
        // 1203 pixels are 76 MCUs wide at 4:2:0 and 151 at 4:4:4, so 76 and 151 restart a row, 4 and 5 cut rows unevenly
        for interval in [76u16, 151, 152, 4, 5, 1] {
            let bytes = image
                .encode(Encode::JpegRestart {
                    quality: 80,
                    subsampling,
                    interval,
                    optimize: false,
                })
                .unwrap();
            let single = Decode::new(&bytes).threads(1).run().unwrap();
            for threads in [2, 4, 7] {
                let banded = Decode::new(&bytes).threads(threads).run().unwrap();
                assert_eq!(
                    single, banded,
                    "{color:?} {subsampling:?} interval {interval} {threads} threads"
                );
            }
        }
    }
}

/// A scaled decode is banded by the size of the source (the entropy decoding of every coefficient is most of its
/// work), so the bands of a small output must match the serial decode too.
#[test]
fn scaled_restart_jpeg_decode_bands_match_the_serial_decode() {
    use imagia::Scale;
    for subsampling in [Subsampling::S420, Subsampling::S422, Subsampling::S444] {
        let bytes = picture(1203, 907, ColorType::Rgb)
            .encode(Encode::JpegRestart {
                quality: 80,
                subsampling,
                interval: 1,
                optimize: false,
            })
            .unwrap();
        for scale in [Scale::Half, Scale::ThreeEighths, Scale::Quarter, Scale::Eighth] {
            let single = Decode::new(&bytes).scale(scale).threads(1).run().unwrap();
            for threads in [2, 5] {
                let banded = Decode::new(&bytes).scale(scale).threads(threads).run().unwrap();
                assert_eq!(single, banded, "{subsampling:?} {scale:?} {threads} threads");
            }
        }
    }
}
