//! `Encode::HeifUncompressed` files read by libheif (`heif-dec`); skipped when the tool is not installed.
#![cfg(all(feature = "heif", feature = "png"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;
use std::process::Command;

use imgalifier::{ColorType, Encode, Image, decode};

#[test]
fn libheif_reads_uncompressed_heif_exactly() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/heif_unci");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, color) in [
        ("gray", ColorType::Gray),
        ("rgb", ColorType::Rgb),
        ("rgba", ColorType::Rgba),
    ] {
        let (w, h) = (37u32, 23u32);
        let samples = (0..w * h * color.channels() as u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 11) as u8)
            .collect();
        let image = Image::from_u8(w, h, color, samples).unwrap();
        let heic = dir.join(format!("{name}.heic"));
        let png = dir.join(format!("{name}.png"));
        std::fs::write(&heic, image.encode(Encode::HeifUncompressed).unwrap()).unwrap();
        let Ok(run) = Command::new("heif-dec").arg(&heic).arg(&png).output() else {
            eprintln!("heif-dec not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
        let theirs = decode(&std::fs::read(&png).unwrap()).unwrap();
        let theirs = if color == ColorType::Gray {
            theirs.to_color(ColorType::Gray)
        } else {
            theirs
        };
        assert_eq!(theirs.samples_u16(), image.samples_u16(), "{name}");
    }
}
