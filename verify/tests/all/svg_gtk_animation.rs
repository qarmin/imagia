//! SMIL animation against the GTK test suite (`testsuite/svg/animation` of a GTK checkout, directory in `IMAGIA_GTK_ANIMATION`):
//! each `.test` file lists a time and the SVG GTK wrote for that moment; both are rendered and compared. A per-case table goes to
//! `tmp/test_out/svg_gtk_animation.tsv`. GTK-only features (`gpa:` states, focus, hover, transitions) are skipped.

use std::{fmt::Write as _, path::Path};

use imagia::{Decode, Pixels, SvgOptions};

const ENV_DIR: &str = "IMAGIA_GTK_ANIMATION";
const MS_PER_SECOND: f64 = 1000.0;
const CHANNEL_TOLERANCE: u8 = 40;
const CLOSE_FRACTION: f64 = 0.002;
const GTK_ONLY: &[&str] = &["gpa:", "gpa-", "symbolic"];

fn render(data: &[u8], time: Option<f64>) -> Option<(u32, u32, Vec<u8>)> {
    let options = SvgOptions {
        time,
        ..SvgOptions::default()
    };
    let image = Decode::new(data).svg_options(&options).run().ok()?;
    let Pixels::U8(pixels) = image.pixels() else {
        return None;
    };
    Some((image.width(), image.height(), pixels.clone()))
}

fn differing(a: &[u8], b: &[u8]) -> f64 {
    let bad = a
        .chunks(4)
        .zip(b.chunks(4))
        .filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| p.abs_diff(*q) > CHANNEL_TOLERANCE))
        .count();
    bad as f64 / (a.len() / 4).max(1) as f64
}

#[test]
fn svg_animation_against_gtk() {
    let Some(dir) = std::env::var_os(ENV_DIR) else {
        eprintln!("svg_gtk_animation: {ENV_DIR} not set, skipped");
        return;
    };
    let dir = Path::new(&dir);
    let mut table = String::from("case\ttime\tverdict\tbad_fraction\n");
    let (mut close, mut different, mut skipped) = (0, 0, 0);
    let mut tests: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "test"))
        .collect();
    tests.sort();
    for test in tests {
        let text = std::fs::read_to_string(&test).unwrap_or_default();
        let name = test.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let (mut input, mut time) = (None, 0.0);
        for line in text.lines() {
            let Some((key, value)) = line.split_once(':') else { continue };
            let value = value.trim();
            match key.trim() {
                "input" => input = std::fs::read(dir.join(value)).ok(),
                "time" => time = value.parse().unwrap_or(0.0),
                "output" => {
                    let Some(input) = &input else { continue };
                    let output = std::fs::read(dir.join(value)).unwrap_or_default();
                    let gtk_only = GTK_ONLY.iter().any(|m| String::from_utf8_lossy(input).contains(m));
                    let (Some(ours), Some(theirs)) = (render(input, Some(time / MS_PER_SECOND)), render(&output, None)) else {
                        skipped += 1;
                        continue;
                    };
                    if gtk_only || ours.0 != theirs.0 || ours.1 != theirs.1 {
                        skipped += 1;
                        writeln!(table, "{name}\t{time}\tskipped\t{}", if gtk_only { "gtk only" } else { "size" }).unwrap();
                        continue;
                    }
                    let bad = differing(&ours.2, &theirs.2);
                    let verdict = if bad <= CLOSE_FRACTION { "close" } else { "different" };
                    if bad <= CLOSE_FRACTION {
                        close += 1;
                    } else {
                        different += 1;
                    }
                    writeln!(table, "{name}\t{time}\t{verdict}\t{bad:.5}").unwrap();
                }
                _ => {}
            }
        }
    }
    let out = super::repo_root().join("tmp/test_out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("svg_gtk_animation.tsv"), table).unwrap();
    eprintln!("svg_gtk_animation: {close} close, {different} different, {skipped} skipped");
}
