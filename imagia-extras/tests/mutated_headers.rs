//! Header fields that once overflowed or sized a buffer on their own: an error, whatever the build's overflow checks.
#![cfg(all(feature = "ktx", feature = "vtf", feature = "xwd", feature = "pcx", feature = "nrrd"))]
#![allow(clippy::unwrap_used)]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::Arc,
};

use imagia::{ColorType, Decode, Error, Image, Limits, Result};
use imagia_extras::Extras;

const MIB: usize = 1 << 20;

thread_local!(static LARGEST: Cell<usize> = const { Cell::new(0) });

/// Remembers the largest single request of the thread; every decode here runs on the calling thread.
struct Recording;

#[allow(unsafe_code)]
// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Recording {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = LARGEST.try_with(|largest| largest.set(largest.get().max(layout.size())));
        // SAFETY: the caller's guarantees are passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` comes from `alloc` above.
        unsafe { System.dealloc(ptr, layout) };
    }
}

#[global_allocator]
static ALLOCATOR: Recording = Recording;

fn corpus(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/corpus/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn decode(bytes: &[u8]) -> Decode<'_> {
    Decode::new(bytes).decoder(Arc::new(Extras)).threads(1).limits(Limits {
        max_bytes: 16 * MIB as u64,
        ..Limits::default()
    })
}

fn put(bytes: &mut [u8], at: usize, value: u32, little: bool) {
    let raw = if little {
        value.to_le_bytes()
    } else {
        value.to_be_bytes()
    };
    bytes[at..at + 4].copy_from_slice(&raw);
}

/// Every entry point that reads pixels, with and without `partial`.
fn assert_refused(bytes: &[u8], what: &str) {
    let refused = |result: Result<usize>| {
        assert!(
            matches!(
                result,
                Err(Error::Corrupt { .. } | Error::Unsupported { .. } | Error::LimitExceeded { .. })
            ),
            "{what}: {result:?}"
        );
    };
    refused(decode(bytes).frames().map(|f| f.len()));
    refused(decode(bytes).partial(true).frames().map(|f| f.len()));
    assert!(LARGEST.get() < 32 * MIB, "{what}: {} bytes requested", LARGEST.get());
}

#[test]
fn ktx_image_counts_are_bounded_by_the_limits() {
    // KTX 1: array elements, faces and depth; KTX 2: layers, faces and depth
    for (name, fields, little) in [
        ("ktx/bc1_be.ktx", [48, 52, 44], false),
        ("ktx/r11_zlib.ktx2", [32, 36, 28], true),
        ("ktx/etc2_stored.ktx2", [32, 36, 28], true),
    ] {
        let original = corpus(name);
        decode(&original).frames().unwrap();
        for value in [0x10_0000, u32::MAX] {
            for fields in [&fields[..1], &fields[1..2], &fields[..2], &fields[..]] {
                let mut bytes = original.clone();
                for &at in fields {
                    put(&mut bytes, at, value, little);
                }
                assert_refused(&bytes, name);
            }
        }
    }
}

#[test]
fn ktx2_levels_are_not_inflated_beyond_the_limits() {
    let mut bytes = corpus("ktx/r11_zlib.ktx2");
    // uncompressed length of level 0 in the level index
    bytes[96..104].copy_from_slice(&(1u64 << 40).to_le_bytes());
    assert!(matches!(decode(&bytes).run(), Err(Error::LimitExceeded { .. })));
}

#[test]
fn vtf_with_more_mip_levels_than_bits_is_an_error() {
    let mut bytes = corpus("vtf/srctools_argb8888.vtf");
    decode(&bytes).run().unwrap();
    bytes[56] = 255;
    decode(&bytes).run().unwrap_err();
}

/// 1x1 XWD dump of one 32-bit little-endian pixel.
fn xwd(masks: [u32; 3], bits_per_pixel: u32, pixel: [u8; 4]) -> Vec<u8> {
    let mut words = [0u32; 25];
    for (at, v) in [
        (0, 100),
        (1, 7),
        (2, 2),
        (3, 24),
        (4, 1),
        (5, 1),
        (8, 32),
        (10, 32),
        (11, bits_per_pixel),
        (12, 4),
        (13, 4),
    ] {
        words[at] = v;
    }
    words[14..17].copy_from_slice(&masks);
    let mut out: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    out.extend_from_slice(&pixel);
    out
}

#[test]
fn xwd_masks_of_any_width_and_place_are_read() {
    // a full 32-bit channel scales like any other: 0x80000000 is the middle
    let wide = xwd([u32::MAX, 0xFF00, 0xFF], 32, [0, 0, 0, 0x80]);
    assert_eq!(decode(&wide).run().unwrap().as_u8().unwrap(), [128, 0, 0]);
    // a mask above the 24 bits of the pixel selects nothing
    let outside = xwd([0xFF00_0000, 0xFF00, 0xFF], 24, [3, 2, 1, 9]);
    assert_eq!(decode(&outside).run().unwrap().as_u8().unwrap(), [0, 2, 3]);
}

#[test]
fn pcx_line_length_alone_does_not_size_the_buffer() {
    let image = Image::from_u8(1, 1, ColorType::Gray, vec![7]).unwrap();
    let mut bytes = imagia_extras::pcx::encode(&image).unwrap();
    // 60000 lines of 65534 bytes in a file of a few hundred bytes
    bytes[10..12].copy_from_slice(&59_999u16.to_le_bytes());
    bytes[66..68].copy_from_slice(&65_534u16.to_le_bytes());
    decode(&bytes).run().unwrap_err();
    assert!(LARGEST.get() < MIB, "{} bytes requested", LARGEST.get());
}

#[test]
fn nrrd_byte_skip_of_a_compressed_file_is_limited() {
    let header = "NRRD0004\ntype: uint8\ndimension: 2\nsizes: 2 2\nencoding: gzip\nbyte skip: 4611686018427387904\n\n";
    let bytes = [header.as_bytes(), &[0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 0]].concat();
    assert!(matches!(decode(&bytes).run(), Err(Error::LimitExceeded { .. })));
}
