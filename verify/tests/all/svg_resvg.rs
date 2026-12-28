//! The own SVG renderer against resvg on the resvg test suite (clone of the resvg repository in `tmp/resvg-src`, or
//! the directory in `IMAGIA_RESVG_TESTS`): every file of the supported subset is rendered by both and compared in
//! premultiplied RGBA. A per-file table goes to `tmp/test_out/svg_resvg.tsv`.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use imagia::Decode;

const SUITE_DIR: &str = "tmp/resvg-src/crates/resvg/tests/tests";
const ENV_DIR: &str = "IMAGIA_RESVG_TESTS";
/// Markup of features the own renderer does not implement (yet); such files are not compared.
/// `clip-path` with a CSS shape (resvg ignores it), `mask-mode`, `font-feature-settings`, `font-variant-numeric`, CSS4 colours with a percentage alpha and geometry properties set by CSS (resvg draws neither, browsers do) are newer than the 0.51 crate; they were compared
/// against the reference images and a resvg built from the repository (see `docs/TODO.md`). resvg ignores `direction`
/// and `unicode-bidi`.
const UNSUPPORTED: &[&str] = &[
    "<foreignObject",
    "transform-box",
    "mask-mode",
    "clip-path=\"circle(",
    "font-feature-settings",
    "font-variant-numeric",
    "rgba(0, 127, 0, 50%)",
    "Non-presentational attribute",
    "unicode-bidi",
    "direction=\"rtl\"",
    "direction:rtl",
];
const FONTS_DIR: &str = "tmp/resvg-src/crates/resvg/tests/fonts";
const FONT_EXTENSIONS: &[&str] = &["ttf", "ttc", "otf", "otc"];
const GENERIC_FAMILIES: [&str; 5] = ["Noto Serif", "Noto Sans", "Yellowtail", "Sedgwick Ave Display", "Noto Mono"];
/// resvg 0.51 (crates.io) differs from its own reference images here: it makes an overlap of a clipped child and
/// an earlier child of a clip path a hole, the reference image of the repository shows the union.
const RESVG_CRATE_BUGS: &[&str] = &[
    "masking/clipPath/clip-path-on-overlapping-child.svg",
    // 0.51 renders nothing for an embedded SVGZ
    "structure/image/embedded-svgz.svg",
    // tiny-skia's `clip_color` tests the largest channel for negative values, not the smallest
    "painting/mix-blend-mode/color.svg",
    "painting/mix-blend-mode/saturation.svg",
    // 0.51 hides an element whose filter url points nowhere and puts markers into the filter region; the reference
    // images of the repository (and browsers, librsvg) draw it unfiltered and take the region from the geometry
    "filters/filter/FuncIRI-to-a-non-filter-element.svg",
    "filters/filter/invalid-FuncIRI.svg",
    "filters/filter-functions/one-invalid-url-in-list.svg",
    "painting/marker/with-filter.svg",
    // 0.51 counts the marker reference of a display none element as a cycle
    "painting/marker/recursive-reference-via-display-none-element.svg",
    // resvg puts marker-mid at the joints of the curves an arc is split into, we only at path vertices
    "painting/marker/on-ArcTo.svg",
    // resvg does not know these units of SVG 2 and leaves the rectangle out, also in the reference images
    "shapes/rect/ch-values.svg",
    "shapes/rect/q-values.svg",
    "shapes/rect/rem-values.svg",
    "shapes/rect/vmin-and-vmax-values.svg",
    "shapes/rect/vw-and-vh-values.svg",
];
/// Marked undefined behaviour by the suite itself.
const UNDEFINED: &[&str] = &["paint-servers/radialGradient/fr=0.5.svg"];
/// Differences up to this are rounding of the rasteriser.
const TOLERANCE: u8 = 8;
/// tiny-skia draws strokes of about one pixel as hairlines (full coverage on one pixel), we cover the exact area.
const MAX_BAD_FRACTION_CLOSE: f64 = 0.01;
/// tiny-skia snaps horizontal edges to quarter pixels; a repeated tile sampled with a bicubic filter multiplies
/// that difference over every edge of the picture.
const QUANTISED_EDGES: &[&str] = &[
    "paint-servers/pattern/invalid-patternUnits-and-patternContentUnits.svg",
    "paint-servers/pattern/tiny-pattern-upscaled.svg",
];
const MAX_BAD_FRACTION_QUANTISED: f64 = 0.06;

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().is_some_and(|e| e == "svg") {
            out.push(p);
        }
    }
}

fn font_paths() -> Vec<PathBuf> {
    let mut paths: Vec<_> = std::fs::read_dir(super::repo_root().join(FONTS_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| FONT_EXTENSIONS.contains(&e)))
        .collect();
    paths.sort();
    paths
}

fn resvg_fonts() -> &'static resvg::usvg::FontdbResolver {
    static FONTS: std::sync::OnceLock<resvg::usvg::FontdbResolver> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        for path in font_paths() {
            let _ = db.load_font_file(path);
        }
        let [serif, sans, cursive, fantasy, mono] = GENERIC_FAMILIES;
        db.set_serif_family(serif);
        db.set_sans_serif_family(sans);
        db.set_cursive_family(cursive);
        db.set_fantasy_family(fantasy);
        db.set_monospace_family(mono);
        resvg::usvg::FontdbResolver::new(move || db)
    })
}

fn our_fonts() -> imagia::SvgFonts {
    static FONTS: std::sync::OnceLock<imagia::SvgFonts> = std::sync::OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut fonts = imagia::SvgFonts::empty();
            for path in font_paths() {
                fonts = fonts.with_file(path);
            }
            let [serif, sans, cursive, fantasy, mono] = GENERIC_FAMILIES;
            fonts.with_generic_families(serif, sans, cursive, fantasy, mono)
        })
        .clone()
}

fn resvg_render(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let resolvers = resvg::usvg::Resolvers {
        font: resvg_fonts(),
        ..resvg::usvg::Resolvers::default()
    };
    let tree = resvg::usvg::Tree::from_data(data, &resvg::usvg::Options::default(), &resolvers).ok()?;
    let (width, height) = ((tree.size().width().ceil() as u32).max(1), (tree.size().height().ceil() as u32).max(1));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pixmap.as_mut());
    Some((width, height, pixmap.take()))
}

fn premultiplied(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let a = u32::from(p[3]);
            let m = |c: u8| ((u32::from(c) * a + 127) / 255) as u8;
            [m(p[0]), m(p[1]), m(p[2]), p[3]]
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    Exact,
    Close,
    Different,
    SizeMismatch,
    OursFailed,
    ReferenceFailed,
}

const DUMP_ENV: &str = "IMAGIA_SVG_DUMP";

fn write_png(path: &Path, width: u32, height: u32, premultiplied_rgba: &[u8]) {
    let straight: Vec<u8> = premultiplied_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let a = u32::from(p[3]).max(1);
            let m = |c: u8| (u32::from(c) * 255 / a).min(255) as u8;
            [m(p[0]), m(p[1]), m(p[2]), p[3]]
        })
        .collect();
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&straight).unwrap();
}

fn dump(name: &str, width: u32, height: u32, ours: &[u8], reference: &[u8]) {
    let Ok(dir) = std::env::var(DUMP_ENV) else { return };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let stem = name.replace('/', "__");
    write_png(&dir.join(format!("{stem}.ours.png")), width, height, ours);
    write_png(&dir.join(format!("{stem}.resvg.png")), width, height, reference);
}

fn compare(name: &str, data: &[u8]) -> (Verdict, u8, f64) {
    let Some((rw, rh, reference)) = resvg_render(data) else {
        return (Verdict::ReferenceFailed, 0, 0.0);
    };
    let Ok(ours) = Decode::new(data).svg_fonts(our_fonts()).run() else {
        return (Verdict::OursFailed, 0, 0.0);
    };
    if (ours.width(), ours.height()) != (rw, rh) {
        return (Verdict::SizeMismatch, 0, 0.0);
    }
    let rgba = ours.to_color(imagia::ColorType::Rgba);
    let imagia::Pixels::U8(rgba) = rgba.pixels() else {
        return (Verdict::OursFailed, 0, 0.0);
    };
    let ours = premultiplied(rgba);
    let diffs = ours.iter().zip(&reference).map(|(a, b)| a.abs_diff(*b));
    let max = diffs.clone().max().unwrap_or(0);
    let bad = diffs.filter(|d| *d > TOLERANCE).count() as f64 / ours.len() as f64;
    if max > 2 {
        dump(name, rw, rh, &ours, &reference);
    }
    let verdict = if max <= 2 {
        Verdict::Exact
    } else if bad <= MAX_BAD_FRACTION_CLOSE || (QUANTISED_EDGES.contains(&name) && bad <= MAX_BAD_FRACTION_QUANTISED) {
        Verdict::Close
    } else {
        Verdict::Different
    };
    (verdict, max, bad)
}

#[test]
fn svg_against_resvg_suite() {
    let root = std::env::var(ENV_DIR)
        .map(PathBuf::from)
        .unwrap_or_else(|_| super::repo_root().join(SUITE_DIR));
    if !root.is_dir() {
        eprintln!(
            "svg_resvg: {} missing, skipped (git clone https://github.com/linebender/resvg tmp/resvg-src)",
            root.display()
        );
        return;
    }
    let mut all = Vec::new();
    files(&root, &mut all);
    let mut table = String::from("file\tverdict\tmax_diff\tbad_fraction\n");
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    let mut skipped = 0;
    for path in &all {
        let Ok(data) = std::fs::read(path) else { continue };
        let text = String::from_utf8_lossy(&data);
        let name = path.strip_prefix(&root).unwrap_or(path).display().to_string();
        if UNSUPPORTED.iter().any(|m| text.contains(m))
            || RESVG_CRATE_BUGS.contains(&name.as_str())
            || UNDEFINED.contains(&name.as_str())
        {
            skipped += 1;
            continue;
        }
        let (verdict, max, bad) =
            std::panic::catch_unwind(|| compare(&name, &data)).unwrap_or((Verdict::OursFailed, 0, 0.0));
        *counts.entry(format!("{verdict:?}")).or_default() += 1;
        writeln!(table, "{name}\t{verdict:?}\t{max}\t{bad:.5}").unwrap();
    }
    let out = super::repo_root().join("tmp/test_out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("svg_resvg.tsv"), &table).unwrap();
    eprintln!(
        "svg_resvg: {} files, {skipped} skipped as unsupported, {counts:?}",
        all.len()
    );
}

/// Numbers that make renderers allocate or loop for a long time.
const HOSTILE_NUMBERS: &[&str] = &[
    "1e30",
    "-1e30",
    "999999999",
    "-999999999",
    "0.00001",
    "1e-30",
    "65536",
    "0",
    "-1",
    "nan",
];
const MUTATIONS_PER_FILE: usize = 6;
const MAX_CASE_SECONDS: f64 = 2.0;

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(text: &str, rng: &mut XorShift) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    let numbers: Vec<(usize, usize)> = {
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_digit() {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                out.push((start, i));
            } else {
                i += 1;
            }
        }
        out
    };
    for _ in 0..1 + rng.below(3) {
        match rng.below(3) {
            0 if !numbers.is_empty() => {
                let (a, b) = numbers[rng.below(numbers.len())];
                if b <= bytes.len() && a < b {
                    let replacement = HOSTILE_NUMBERS[rng.below(HOSTILE_NUMBERS.len())];
                    bytes.splice(a..b, replacement.bytes());
                }
            }
            1 if !bytes.is_empty() => {
                let at = rng.below(bytes.len());
                bytes[at] ^= 1 << rng.below(8);
            }
            _ if bytes.len() > 4 => {
                let at = rng.below(bytes.len());
                let len = rng.below(16).min(bytes.len() - at);
                bytes.drain(at..at + len);
            }
            _ => {}
        }
    }
    bytes
}

#[test]
fn svg_mutations_stay_bounded() {
    let root = std::env::var(ENV_DIR)
        .map(PathBuf::from)
        .unwrap_or_else(|_| super::repo_root().join(SUITE_DIR));
    if !root.is_dir() {
        return;
    }
    let mut all = Vec::new();
    files(&root, &mut all);
    let limits = imagia::Limits {
        max_side: 2048,
        max_pixels: 1 << 22,
        max_bytes: 1 << 26,
    };
    let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
    let mut slowest = (0.0f64, String::new());
    let mut cases = 0;
    for path in &all {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        if UNSUPPORTED.iter().any(|m| text.contains(m)) {
            continue;
        }
        for _ in 0..MUTATIONS_PER_FILE {
            let data = mutate(&text, &mut rng);
            let started = std::time::Instant::now();
            let result = std::panic::catch_unwind(|| {
                let _ = Decode::new(&data).format(imagia::Format::Svg).limits(limits).run();
            });
            let seconds = started.elapsed().as_secs_f64();
            if result.is_err() || seconds > MAX_CASE_SECONDS {
                let dir = super::repo_root().join("tmp/test_out/svg_fuzz");
                std::fs::create_dir_all(&dir).unwrap();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                std::fs::write(dir.join(format!("{cases}-{name}")), &data).unwrap();
                panic!("{} ({} s, panicked: {})", path.display(), seconds, result.is_err());
            }
            if seconds > slowest.0 {
                slowest = (seconds, path.display().to_string());
            }
            cases += 1;
        }
    }
    eprintln!(
        "svg_mutations: {cases} cases, slowest {:.2} s ({})",
        slowest.0, slowest.1
    );
}

fn generated_cases() -> Vec<(String, String)> {
    let mut cases = Vec::new();
    let mut paths = String::new();
    let mut rng = XorShift(0x1234_5678_9ABC_DEF1);
    for _ in 0..20_000 {
        let (x, y, w, h) = (rng.below(1900), rng.below(1900), 5 + rng.below(80), 5 + rng.below(80));
        let colour = rng.below(0x00ff_ffff);
        write!(
            paths,
            "<path d='M{x} {y} l{w} 0 l0 {h} l-{w} 0 z' fill='#{colour:06x}' stroke='#000' stroke-width='1.5' opacity='0.8'/>"
        )
        .unwrap();
    }
    cases.push((
        "20k_paths_2000px".into(),
        format!("<svg xmlns='http://www.w3.org/2000/svg' width='2000' height='2000'>{paths}</svg>"),
    ));
    let mut curves = String::new();
    for _ in 0..2_000 {
        let (x, y) = (rng.below(1900), rng.below(1900));
        write!(
            curves,
            "<path d='M{x} {y} c60 -80 120 80 180 0 s60 90 40 140 q-90 60 -170 10 z' fill='none' stroke='#36c' stroke-width='6' \
             stroke-dasharray='9 4' stroke-linejoin='round'/>"
        )
        .unwrap();
    }
    cases.push((
        "2k_dashed_curves_2000px".into(),
        format!("<svg xmlns='http://www.w3.org/2000/svg' width='2000' height='2000'>{curves}</svg>"),
    ));
    cases.push((
        "gradients_4096px".into(),
        "<svg xmlns='http://www.w3.org/2000/svg' width='4096' height='4096'><defs>\
         <linearGradient id='l'><stop offset='0' stop-color='red'/><stop offset='.5' stop-color='#0f0'/><stop offset='1' stop-color='blue'/></linearGradient>\
         <radialGradient id='r'><stop offset='0' stop-color='#fff' stop-opacity='0'/><stop offset='1' stop-color='#000'/></radialGradient></defs>\
         <rect width='4096' height='4096' fill='url(#l)'/><rect width='4096' height='4096' fill='url(#r)'/></svg>"
            .into(),
    ));
    let mut layers = String::new();
    for i in 0..200 {
        write!(
            layers,
            "<g opacity='0.5' clip-path='url(#c)' mask='url(#m)'><circle cx='{}' cy='{}' r='300' fill='#c33'/></g>",
            200 + i * 8,
            200 + i * 8
        )
        .unwrap();
    }
    cases.push((
        "200_clip_mask_groups_2000px".into(),
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='2000' height='2000'><defs>\
             <clipPath id='c'><circle cx='1000' cy='1000' r='900'/></clipPath>\
             <mask id='m'><rect width='2000' height='2000' fill='#fff' fill-opacity='.7'/></mask></defs>{layers}</svg>"
        ),
    ));
    cases
}

fn time_best<T>(mut run: impl FnMut() -> T) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..3 {
        let started = std::time::Instant::now();
        std::hint::black_box(run());
        best = best.min(started.elapsed().as_secs_f64());
    }
    best
}

fn ours_render(data: &[u8]) -> Option<()> {
    Decode::new(data)
        .format(imagia::Format::Svg)
        .svg_fonts(our_fonts())
        .run()
        .ok()
        .map(|_| ())
}

/// `cargo test --release svg_benchmark -- --ignored --nocapture`: times of both renderers on the suite and on
/// generated large files, table in `tmp/test_out/svg_bench.tsv`.
#[test]
#[ignore]
fn svg_benchmark_against_resvg() {
    let root = std::env::var(ENV_DIR)
        .map(PathBuf::from)
        .unwrap_or_else(|_| super::repo_root().join(SUITE_DIR));
    let mut inputs: Vec<(String, Vec<u8>)> = generated_cases()
        .into_iter()
        .map(|(n, s)| (n, s.into_bytes()))
        .collect();
    let mut all = Vec::new();
    files(&root, &mut all);
    let (mut suite_ours, mut suite_resvg, mut suite_files) = (0.0, 0.0, 0);
    let mut table = String::from("case\tours_ms\tresvg_ms\tratio\n");
    let mut suite = Vec::new();
    for path in &all {
        let Ok(data) = std::fs::read(path) else { continue };
        let text = String::from_utf8_lossy(&data);
        if UNSUPPORTED.iter().any(|m| text.contains(m)) {
            continue;
        }
        suite.push((path.strip_prefix(&root).unwrap_or(path).display().to_string(), data));
    }
    for (name, data) in &suite {
        if resvg_render(data).is_none() || ours_render(data).is_none() {
            continue;
        }
        let ours = time_best(|| ours_render(data));
        let theirs = time_best(|| resvg_render(data));
        suite_ours += ours;
        suite_resvg += theirs;
        suite_files += 1;
        writeln!(
            table,
            "suite/{name}\t{:.3}\t{:.3}\t{:.2}",
            ours * 1e3,
            theirs * 1e3,
            ours / theirs
        )
        .unwrap();
    }
    for (name, data) in inputs.drain(..) {
        let ours = time_best(|| ours_render(&data));
        let theirs = time_best(|| resvg_render(&data));
        eprintln!(
            "{name}: ours {:.1} ms, resvg {:.1} ms, ratio {:.2}",
            ours * 1e3,
            theirs * 1e3,
            ours / theirs
        );
        writeln!(
            table,
            "{name}\t{:.3}\t{:.3}\t{:.2}",
            ours * 1e3,
            theirs * 1e3,
            ours / theirs
        )
        .unwrap();
    }
    eprintln!(
        "suite: {suite_files} files, ours {:.0} ms total, resvg {:.0} ms total, ratio {:.2}",
        suite_ours * 1e3,
        suite_resvg * 1e3,
        suite_ours / suite_resvg
    );
    let out = super::repo_root().join("tmp/test_out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("svg_bench.tsv"), table).unwrap();
}
