//! Median time of the parallel paths with the threads of this build (scoped std threads, or rayon with the feature):
//! `cargo run --release --example thread_backend_bench -- <threads>`. Without the feature `<threads>` is the bound
//! passed to every call; with it the pool size is set by `RAYON_NUM_THREADS=<threads>` and the calls ask for 0.
//! Generates its own pictures, writes nothing. `scripts/bench_thread_backends.sh` runs both builds and prints a table.
#![allow(clippy::print_stderr, clippy::print_stdout, clippy::unwrap_used)]

use std::time::Instant;

use imagia::{Batch, BlockFormat, ColorType, Decode, Encode, Image};

const RUNS: usize = 3;

fn picture(w: u32, h: u32) -> Image {
    let mut state = 0x9E37_79B9u32;
    let data = (0..(w * h * 3) as usize)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let (x, y) = ((i / 3) % w as usize, (i / 3) / w as usize);
            ((x / 3 + y / 5 + i % 3 * 40) as u32 + (state >> 29)) as u8
        })
        .collect();
    Image::from_u8(w, h, ColorType::Rgb, data).unwrap()
}

fn median_ms(name: &str, mut work: impl FnMut()) -> f64 {
    eprintln!("running {name}");
    work();
    let mut times: Vec<f64> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            work();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[RUNS / 2]
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1);
    let threads = if cfg!(feature = "rayon") {
        usize::from(n == 1)
    } else {
        n
    };
    let backend = if cfg!(feature = "rayon") { "rayon" } else { "std" };
    let big = picture(3000, 2000);
    let medium = picture(1500, 1000);
    let bc7_source = picture(528, 512);
    let png = big.encode(Encode::Png).unwrap();
    let j2k = medium.encode(Encode::JPEG2000_DEFAULT).unwrap();
    let jxl = medium.encode(Encode::Jxl).unwrap();
    let small: Vec<Vec<u8>> = (0..48)
        .map(|i| picture(320 + i, 240).encode(Encode::Png).unwrap())
        .collect();
    let small_refs: Vec<&[u8]> = small.iter().map(Vec::as_slice).collect();
    let wide: Vec<Vec<u8>> = (0..6)
        .map(|_| picture(1500, 1000).encode(Encode::Png).unwrap())
        .collect();
    let wide_refs: Vec<&[u8]> = wide.iter().map(Vec::as_slice).collect();

    let rows: Vec<(&str, f64)> = vec![
        (
            "png decode 3000x2000",
            median_ms("png decode 3000x2000", || {
                drop(Decode::new(&png).threads(threads).run().unwrap());
            }),
        ),
        (
            "png encode 3000x2000",
            median_ms("png encode 3000x2000", || {
                drop(big.encode_threaded(Encode::Png, threads).unwrap());
            }),
        ),
        (
            "jpeg2000 decode 1500x1000",
            median_ms("jpeg2000 decode 1500x1000", || {
                drop(Decode::new(&j2k).threads(threads).run().unwrap());
            }),
        ),
        (
            "jpeg2000 encode 1500x1000",
            median_ms("jpeg2000 encode 1500x1000", || {
                drop(medium.encode_threaded(Encode::JPEG2000_DEFAULT, threads).unwrap());
            }),
        ),
        (
            "jxl decode 1500x1000",
            median_ms("jxl decode 1500x1000", || {
                drop(Decode::new(&jxl).threads(threads).run().unwrap());
            }),
        ),
        (
            "bc7 encode 528x512",
            median_ms("bc7 encode 528x512", || {
                drop(
                    bc7_source
                        .encode_threaded(
                            Encode::DdsBlock {
                                format: BlockFormat::Bc7,
                            },
                            threads,
                        )
                        .unwrap(),
                );
            }),
        ),
        (
            "batch 48 small png",
            median_ms("batch 48 small png", || {
                drop(Batch::new().threads(threads).decode(&small_refs, |d| d));
            }),
        ),
        (
            "batch 6 medium png",
            median_ms("batch 6 medium png", || {
                drop(Batch::new().threads(threads).decode(&wide_refs, |d| d));
            }),
        ),
    ];
    for (name, ms) in rows {
        println!("{backend}\t{n}\t{name}\t{ms:.1}");
    }
}
