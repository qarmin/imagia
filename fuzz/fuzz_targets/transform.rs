#![no_main]

use imgalifier::codecs::heif::{apply_transformative_properties, Clap, Property, RgbaImage};

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let mut it = data.iter().copied();
    let mut next = move || it.next().unwrap_or(0);
    let (w, h) = (u32::from(next() % 48) + 1, u32::from(next() % 48) + 1);
    let img = RgbaImage { width: w, height: h, data: vec![7; (w * h * 4) as usize] };
    let mut props = Vec::new();
    for _ in 0..(next() % 6) {
        props.push(match next() % 3 {
            0 => Property::Clap(Clap {
                width: (u32::from(next()), u32::from(next())),
                height: (u32::from(next()), u32::from(next())),
                h_off: (i32::from(next()) - 128, u32::from(next())),
                v_off: (i32::from(next()) - 128, u32::from(next())),
            }),
            1 => Property::Irot(next()),
            _ => Property::Imir(next()),
        });
    }
    if let Ok(out) = apply_transformative_properties(img, props.iter()) {
        assert_eq!(out.data.len(), (out.width as usize) * (out.height as usize) * 4);
    }
});
