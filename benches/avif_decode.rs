//! Throughput of the AVIF path: the encoded test fixtures, a large grid of AV1 tiles and the container work around
//! them. Point `IMGALIFIER_BENCH_DIR` at a directory with real `.avif` files to time them as well.
//!
//! `cargo bench -p imgalifier-avif` (optionally `-- <name filter>`); it is heavy, run it on an idle machine.

#![expect(clippy::print_stdout, reason = "benchmark output")]

#[path = "../tests/avif_common/mod.rs"]
mod common;

mod harness;

use common::{ItemSpec, build, bx, grid_payload, ispe, single_item};
use harness::Bench;
use imgalifier::codecs::avif::{Av1Backend, Decoder, Limits, avif_info, decode_avif};

macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!("../tests/avif_fixtures/encoded/", $name, ".avif")) as &[u8]
    };
}

/// A square `n` x `n` grid whose tiles are all the 16x16 `tile0` fixture.
fn grid(n: u16) -> Vec<u8> {
    let tile = single_item(fixture!("tile0"));
    let props = vec![
        bx(*b"av1C", &tile.config),
        ispe(16, 16),
        ispe(u32::from(n) * 16, u32::from(n) * 16),
    ];
    let mut items = vec![ItemSpec {
        id: 1,
        kind: b"grid",
        payload: grid_payload(n as u8, n as u8, n * 16, n * 16),
        props: vec![3],
    }];
    for i in 0..u32::from(n) * u32::from(n) {
        items.push(ItemSpec {
            id: i as u16 + 2,
            kind: b"av01",
            payload: tile.payload.clone(),
            props: vec![1, 2],
        });
    }
    let targets: Vec<u16> = (2..2 + n * n).collect();
    build(&items, &props, &[(b"dimg", 1, targets)], 1)
}

fn bench_fixtures(b: &Bench) {
    let cases = [
        ("4:2:0 8-bit", fixture!("blocks_420_8bit_full")),
        ("4:2:0 10-bit", fixture!("blocks_420_10bit")),
        ("4:4:4 12-bit", fixture!("blocks_444_12bit")),
        ("4:4:4 8-bit GBR", fixture!("blocks_gbr_8bit")),
        ("monochrome", fixture!("blocks_mono_8bit")),
        ("4:2:0 with alpha", fixture!("blocks_420_alpha")),
    ];
    for (name, data) in cases {
        b.run(&format!("fixture {name} 32x32"), 32.0 * 32.0 / 1e6, || {
            decode_avif(data)
        });
    }
    b.run("fixture info (parse only)", 0.0, || {
        avif_info(fixture!("blocks_420_alpha"))
    });
}

fn bench_grids(b: &Bench) {
    for (n, threads) in [(8u16, 1usize), (32, 1), (32, 0)]
        .into_iter()
        .filter(|&(_, t)| t == 1 || cfg!(feature = "threads"))
    {
        let file = grid(n);
        let side = f64::from(n) * 16.0;
        let label = if threads == 1 { "1 thread" } else { "all threads" };
        b.run(
            &format!("grid {n}x{n} tiles of 16x16 {label}"),
            side * side / 1e6,
            || {
                let limits = Limits {
                    max_threads: threads,
                    ..Limits::default()
                };
                Decoder::new(&file, Av1Backend::default(), limits)
                    .expect("parse")
                    .decode_primary()
                    .expect("decode")
            },
        );
    }
}

fn bench_real_files(b: &Bench) {
    let Some(dir) = std::env::var_os("IMGALIFIER_BENCH_DIR") else {
        println!("(set IMGALIFIER_BENCH_DIR to a directory with .avif files to time real files)");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "avif"))
        .collect();
    files.sort();
    for path in files {
        let Ok(data) = std::fs::read(&path) else { continue };
        let Ok(info) = avif_info(&data) else { continue };
        let mp = f64::from(info.width) * f64::from(info.height) / 1e6;
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        b.run(&format!("file {name}"), mp, || decode_avif(&data));
    }
}

fn main() {
    let b = Bench::from_env();
    bench_fixtures(&b);
    bench_grids(&b);
    bench_real_files(&b);
}
