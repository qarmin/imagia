//! Writes the decoded pixels as an 8 or 16-bit PNG with the samples scaled to the full range of the container: `dump_png <input> <output.png>`.
#![allow(clippy::unwrap_used)]
use imgalifier::{Decode, Image, Pixels};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let image = Decode::new(&std::fs::read(&args[1]).unwrap()).run().unwrap();
    let bits = image.bits();
    let png = if bits == 8 || bits == 16 {
        image.to_png().unwrap()
    } else {
        let max = u32::from(image.max_value());
        let wide = bits > 8;
        let top = if wide { 65535 } else { 255 };
        let scaled: Vec<u16> = image
            .samples_u16()
            .iter()
            .map(|&v| ((u32::from(v) * top + max / 2) / max) as u16)
            .collect();
        let out = if wide {
            Image::from_u16(image.width(), image.height(), 16, image.color(), scaled)
        } else {
            Image::from_u8(
                image.width(),
                image.height(),
                image.color(),
                scaled.iter().map(|&v| v as u8).collect(),
            )
        };
        out.unwrap().to_png().unwrap()
    };
    let _ = Pixels::U8(Vec::new());
    std::fs::write(&args[2], png).unwrap();
}
