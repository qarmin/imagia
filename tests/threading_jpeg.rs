use imgalifier::{ColorType, Decode, Encode, Image, Subsampling};

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let data: Vec<u8> = (0..w as usize * h as usize * channels)
        .map(|i| {
            let (x, y) = ((i / channels) as u32 % w, (i / channels) as u32 / w);
            ((x * 3 + y * 5 + (i % channels) as u32 * 40) % 256) as u8 ^ ((i as u32).wrapping_mul(2_654_435_761) >> 29) as u8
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
        let bytes = image.encode(Encode::JpegProgressive { quality: 85, subsampling }).unwrap();
        let single = Decode::new(&bytes).threads(1).run().unwrap();
        for threads in [2, 3, 8] {
            let banded = Decode::new(&bytes).threads(threads).run().unwrap();
            assert_eq!(single, banded, "{color:?} {subsampling:?} {threads} threads");
        }
    }
}
