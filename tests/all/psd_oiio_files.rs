//! PSD files decode to the samples OpenImageIO reads (unassociated alpha): Photoshop composites with transparency
//! un-matted from white, a transparent palette index and a bitmap (OpenImageIO's RGB taken from our 1-bit gray); for
//! ImageMagick files, which store straight colours with the transparency flag, ImageMagick's layer is the reference.
//! `expected.txt` holds `name width height channels fnv1a64` of the 8-bit reference (`tmp/scratch/python/oiio/psd_testdata.py`).
#![cfg(feature = "psd")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::Decode;

fn fnv1a(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn psd_files_match_openimageio() {
    let dir = format!("{}/tests/data/psd_oiio", env!("CARGO_MANIFEST_DIR"));
    let expected = std::fs::read_to_string(format!("{dir}/expected.txt")).unwrap();
    let mut checked = 0;
    for line in expected.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let name = fields[0];
        let Ok(bytes) = std::fs::read(format!("{dir}/{name}")) else {
            assert!(name.starts_with("psd_"), "{name}");
            continue;
        };
        let image = Decode::new(&bytes).run().unwrap();
        let samples = image.as_u8().unwrap();
        let (dims, hash) = if image.bits() == 1 {
            let rgb = samples.iter().flat_map(|&v| [v * 255; 3]);
            (format!("{} {} 3", image.width(), image.height()), fnv1a(rgb))
        } else {
            let dims = format!("{} {} {}", image.width(), image.height(), image.channels());
            (dims, fnv1a(samples.iter().copied()))
        };
        assert_eq!(dims, fields[1..4].join(" "), "{name}");
        assert_eq!(format!("{hash:016x}"), fields[4], "{name}");
        checked += 1;
    }
    assert!(checked >= 2);
}
