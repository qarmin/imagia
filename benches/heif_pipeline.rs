//! Throughput of the shared pipeline and the HEVC decoder. Everything is synthetic or taken from the test fixtures, so
//! it runs anywhere; point `IMGALIFIER_BENCH_DIR` at a directory with real `.heic` files to time them as well.
//!
//! `cargo bench -p imgalifier-heif` (optionally `-- <name filter>`); it is heavy, run it on an idle machine.

#![expect(clippy::print_stdout, reason = "benchmark output")]

#[path = "../tests/heif_common/mod.rs"]
mod common;

mod harness;

use common::{ItemSpec, build, bx, coded_item, grid_payload, ispe};
use harness::Bench;
use imgalifier::codecs::heif::{
    ChromaFormat, Clap, ColorInfo, Decoder, Limits, Property, RgbaImage, YuvImage, apply_transformative_properties,
    yuv_to_rgba_threaded,
};

const SIDE: u32 = 4096;

fn yuv(chroma: ChromaFormat, depth: u8, matrix: u16, full_range: bool) -> YuvImage {
    let mut y = YuvImage::new(SIDE, SIDE, depth, chroma).expect("picture");
    y.color = ColorInfo {
        matrix,
        full_range,
        ..ColorInfo::default()
    };
    let max = (1u32 << depth) - 1;
    for (p, plane) in y.planes.iter_mut().enumerate() {
        for (i, v) in plane.iter_mut().enumerate() {
            *v = ((i as u32).wrapping_mul(2_654_435_761).wrapping_add(p as u32 * 977) >> 7) as u16 & max as u16;
        }
    }
    y
}

fn rgba() -> RgbaImage {
    RgbaImage {
        width: SIDE,
        height: SIDE,
        data: (0..SIDE * SIDE * 4).map(|i| (i.wrapping_mul(31) >> 3) as u8).collect(),
    }
}

fn available_threads() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

fn bench_conversion(b: &Bench) {
    let mp = f64::from(SIDE) * f64::from(SIDE) / 1e6;
    let cases = [
        ("420 8-bit BT.709 full", ChromaFormat::Yuv420, 8, 1, true),
        ("420 8-bit BT.601 limited", ChromaFormat::Yuv420, 8, 6, false),
        ("420 10-bit BT.2020 limited", ChromaFormat::Yuv420, 10, 9, false),
        ("422 8-bit BT.709 full", ChromaFormat::Yuv422, 8, 1, true),
        ("444 12-bit BT.709 full", ChromaFormat::Yuv444, 12, 1, true),
        ("444 8-bit GBR identity", ChromaFormat::Yuv444, 8, 0, true),
        ("monochrome 8-bit", ChromaFormat::Monochrome, 8, 6, true),
    ];
    for (name, chroma, depth, matrix, full_range) in cases {
        if !b.wants(&format!("yuv_to_rgba {name}")) {
            continue;
        }
        let image = yuv(chroma, depth, matrix, full_range);
        for threads in [1, available_threads()]
            .into_iter()
            .filter(|&t| t == 1 || cfg!(feature = "threads"))
        {
            let label = if threads == 1 { "1 thread" } else { "all threads" };
            b.run(&format!("yuv_to_rgba {name} {SIDE}x{SIDE} {label}"), mp, || {
                yuv_to_rgba_threaded(&image, None, threads)
            });
        }
    }
}

fn bench_transforms(b: &Bench) {
    let img = rgba();
    let mp = f64::from(SIDE) * f64::from(SIDE) / 1e6;
    let clap = Clap {
        width: (SIDE / 2, 1),
        height: (SIDE / 2, 1),
        h_off: (0, 1),
        v_off: (0, 1),
    };
    let cases: [(&str, Vec<Property>); 5] = [
        ("rotate 90", vec![Property::Irot(1)]),
        ("rotate 180", vec![Property::Irot(2)]),
        ("mirror", vec![Property::Imir(1)]),
        ("crop half", vec![Property::Clap(clap)]),
        (
            "crop, rotate and mirror",
            vec![Property::Clap(clap), Property::Irot(3), Property::Imir(0)],
        ),
    ];
    for (name, props) in cases {
        b.run(&format!("transform {name} {SIDE}x{SIDE}"), mp, || {
            apply_transformative_properties(img.clone(), props.iter()).expect("transform")
        });
    }
}

/// A square `n` x `n` grid whose tiles are all the 32x32 `tile0` fixture (items share one payload copy per item).
#[cfg(feature = "hevc")]
fn hevc_grid(n: u16) -> Vec<u8> {
    let tile = coded_item(include_bytes!("../tests/heif_fixtures/hevc/tile0.mp4"), *b"hvcC");
    let props = vec![
        bx(*b"hvcC", &tile.config),
        ispe(32, 32),
        ispe(u32::from(n) * 32, u32::from(n) * 32),
    ];
    let mut items = vec![ItemSpec {
        id: 1,
        kind: b"grid",
        payload: grid_payload(n as u8, n as u8, n * 32, n * 32),
        props: vec![3],
    }];
    for i in 0..u32::from(n) * u32::from(n) {
        items.push(ItemSpec {
            id: i as u16 + 2,
            kind: b"hvc1",
            payload: tile.payload.clone(),
            props: vec![1, 2],
        });
    }
    let targets: Vec<u16> = (2..2 + n * n).collect();
    build(&items, &props, &[(b"dimg", 1, targets)], 1)
}

#[cfg(feature = "hevc")]
fn bench_hevc(b: &Bench) {
    use imgalifier::codecs::heif::hevc::HevcBackend;
    for (n, threads) in [(1u16, 1usize), (16, 1), (16, 0)]
        .into_iter()
        .filter(|&(_, t)| t == 1 || cfg!(feature = "threads"))
    {
        let file = hevc_grid(n);
        let side = f64::from(n) * 32.0;
        let label = if threads == 1 { "1 thread" } else { "all threads" };
        b.run(
            &format!("hevc grid {n}x{n} tiles of 32x32 {label}"),
            side * side / 1e6,
            || {
                let limits = Limits {
                    max_threads: threads,
                    ..Limits::default()
                };
                Decoder::new(&file, HevcBackend::default(), limits)
                    .expect("parse")
                    .decode_primary()
                    .expect("decode")
            },
        );
    }
    let file = hevc_grid(16);
    b.run("hevc container parse + info, 256 items", 0.0, || {
        Decoder::new(&file, HevcBackend::default(), Limits::default())
            .expect("parse")
            .info()
            .expect("info")
    });
}

#[cfg(feature = "hevc")]
fn bench_real_files(b: &Bench) {
    let Some(dir) = std::env::var_os("IMGALIFIER_BENCH_DIR") else {
        println!("(set IMGALIFIER_BENCH_DIR to a directory with .heic files to time real files)");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| matches!(e.to_str(), Some("heic" | "heif" | "hif")))
        })
        .collect();
    files.sort();
    for path in files {
        let Ok(data) = std::fs::read(&path) else { continue };
        let Ok(info) = imgalifier::codecs::heif::heic_info(&data) else {
            continue;
        };
        let mp = f64::from(info.width) * f64::from(info.height) / 1e6;
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        b.run(&format!("file {name}"), mp, || {
            imgalifier::codecs::heif::decode_heic(&data)
        });
    }
}

fn main() {
    let b = Bench::from_env();
    bench_conversion(&b);
    bench_transforms(&b);
    #[cfg(feature = "hevc")]
    {
        bench_hevc(&b);
        bench_real_files(&b);
    }
}
