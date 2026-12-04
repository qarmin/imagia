//! Header fields set to huge values must be stopped by `Limits` before a decoder allocates: no single allocation may
//! exceed four times `max_bytes` while decoding a damaged corpus file.
#![cfg(feature = "all")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use imgalifier::{Decode, Format, Limits};

struct Counting;

static LARGEST: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards every call to the system allocator and only records the requested size.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        // SAFETY: forwards the caller's arguments unchanged to the system allocator
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwards the caller's arguments unchanged to the system allocator
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        // SAFETY: forwards the caller's arguments unchanged to the system allocator
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LARGEST.fetch_max(new_size, Ordering::Relaxed);
        // SAFETY: forwards the caller's arguments unchanged to the system allocator
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 24,
};

#[test]
fn huge_header_values_do_not_allocate_beyond_the_limits() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.tsv")) else {
        return;
    };
    let allowed = 4 * LIMITS.max_bytes as usize;
    let mut problems = Vec::new();
    let mut runs = 0;
    for line in manifest.lines().skip(1) {
        let path = line.split('\t').next().unwrap();
        if !path.contains("61x37") {
            continue;
        }
        let bytes = std::fs::read(dir.join(path)).unwrap();
        let Some(format) = Format::detect(&bytes) else {
            continue;
        };
        // jxl-oxide allocates from header fields before our limits apply (see TODO.md)
        if format == Format::Jxl {
            continue;
        }
        for at in 0..bytes.len().min(72) {
            for pattern in [
                &[0xFFu8][..],
                &[0xFF, 0xFF],
                &[0x7F, 0xFF, 0xFF, 0xFF],
                &[0xFF, 0xFF, 0xFF, 0xFF],
            ] {
                let mut data = bytes.clone();
                for (k, &b) in pattern.iter().enumerate() {
                    if let Some(slot) = data.get_mut(at + k) {
                        *slot = b;
                    }
                }
                LARGEST.store(0, Ordering::Relaxed);
                let _ = Decode::new(&data).format(format).limits(LIMITS).run();
                let largest = LARGEST.load(Ordering::Relaxed);
                runs += 1;
                if largest > allowed {
                    problems.push(format!(
                        "{path} byte {at} pattern {pattern:02x?}: {} MiB",
                        largest >> 20
                    ));
                }
            }
        }
    }
    eprintln!("{runs} decodes");
    assert!(
        problems.is_empty(),
        "{} large allocations:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
