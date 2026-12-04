#![no_main]

use imgalifier::codecs::heif::hevc::HevcBackend;
use imgalifier::codecs::heif::{Decoder, Limits};

const LIMITS: Limits = Limits { max_items: 64, max_item_bytes: 4 << 20, max_pixels: 1 << 16, max_grid_tiles: 16, max_threads: 1 };

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((&brand, body)) = data.split_first() else { return };
    let minor: &[u8; 4] = if brand & 1 == 0 { b"heic" } else { b"avif" };
    let mut file = bx(b"ftyp", &[b"mif3".as_slice(), minor, b"mif3"].concat());
    file.extend(bx(b"mini", body));
    if let Ok(d) = Decoder::new(&file, HevcBackend::default(), LIMITS) {
        let _ = d.info();
        let _ = d.decode_primary();
    }
});
