use imgalifier::{ColorType, Decode, Encode, Image};

#[test]
fn jxl_output_does_not_depend_on_threads() {
    for (w, h, color) in [
        (900u32, 700u32, ColorType::Rgb),
        (600, 600, ColorType::Rgba),
        (800, 520, ColorType::Gray),
    ] {
        let channels = color.channels();
        let data: Vec<u8> = (0..w as usize * h as usize * channels)
            .map(|i| (i / channels % 251) as u8 ^ ((i as u32).wrapping_mul(2_654_435_761) >> 28) as u8)
            .collect();
        let image = Image::from_u8(w, h, color, data).unwrap();
        let single = image.encode_threaded(Encode::Jxl, 1).unwrap();
        let multi = image.encode_threaded(Encode::Jxl, 4).unwrap();
        assert_eq!(single, multi, "{w}x{h} {color:?}");
        assert_eq!(Decode::new(&multi).run().unwrap(), image);
    }
}
