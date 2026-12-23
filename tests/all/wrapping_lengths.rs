//! Chunk and box lengths near `u32::MAX`: `position + length` wraps there on 32-bit targets (`just test-armv7`), which
//! must neither panic nor lead back into the file and loop.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::{Decode, FillMode, Limits, MetadataKinds};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 20,
    max_bytes: 1 << 24,
};
/// Header bytes of a file in which every offset gets a length.
const HEADER_BYTES: usize = 100;

struct Container {
    directory: &'static str,
    little_endian: bool,
}

const CONTAINERS: [Container; 15] = [
    Container {
        directory: "png",
        little_endian: false,
    },
    Container {
        directory: "webp",
        little_endian: true,
    },
    Container {
        directory: "icns",
        little_endian: false,
    },
    Container {
        directory: "ico",
        little_endian: true,
    },
    Container {
        directory: "psd",
        little_endian: false,
    },
    Container {
        directory: "bmp",
        little_endian: true,
    },
    Container {
        directory: "avif",
        little_endian: false,
    },
    Container {
        directory: "tiff",
        little_endian: true,
    },
    Container {
        directory: "heif",
        little_endian: false,
    },
    Container {
        directory: "jxl",
        little_endian: false,
    },
    Container {
        directory: "jpeg2000",
        little_endian: false,
    },
    Container {
        directory: "dds",
        little_endian: true,
    },
    Container {
        directory: "tga",
        little_endian: true,
    },
    Container {
        directory: "dpx",
        little_endian: false,
    },
    Container {
        directory: "exr",
        little_endian: true,
    },
];

fn smallest_file(directory: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus")
        .join(directory);
    let mut files: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .collect();
    files.sort_by_key(|path| (path.metadata().unwrap().len(), path.clone()));
    std::fs::read(&files[0]).unwrap()
}

fn read_everything(bytes: &[u8]) {
    let decode = || Decode::new(bytes).limits(LIMITS);
    let _ = decode().run();
    let _ = decode().strict(true).run();
    let _ = decode().partial(true).run();
    let _ = decode().repair(FillMode::Gray);
    let _ = imagia::info(bytes);
    let _ = imagia::frame_count(bytes);
    let _ = imagia::metadata(bytes);
    let _ = imagia::inspect(bytes);
    let _ = imagia::strip_metadata(bytes, MetadataKinds::privacy());
}

#[test]
fn lengths_near_the_largest_neither_panic_nor_loop() {
    for Container {
        directory,
        little_endian,
    } in CONTAINERS
    {
        let whole = smallest_file(directory);
        for at in 0..HEADER_BYTES.min(whole.len() - 4) {
            // the header sizes that a reader adds to a length: these sums are 0, a step back or just below the limit
            for below in [1, 8, 12, 12 + at as u32] {
                let length = u32::MAX - below + 1;
                let mut bytes = whole.clone();
                bytes[at..at + 4].copy_from_slice(&if little_endian {
                    length.to_le_bytes()
                } else {
                    length.to_be_bytes()
                });
                read_everything(&bytes);
            }
        }
    }
}
