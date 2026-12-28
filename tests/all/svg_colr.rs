//! Colour glyphs (`COLR`) against the drawing of Skia: `tests/data/svg_colr`, written by `scripts/make_colr_fixtures.py`. The fonts have no PostScript name, like many subsets on the web.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used)]

use std::fmt::Write;

use imagia::{ColorType, Decode, Image};

const CELL: usize = 48;
const COLUMNS: usize = 8;
const FIRST_CODEPOINT: usize = 0xE000;

fn data(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/svg_colr");
    std::fs::read(path.join(name)).unwrap()
}

/// Every glyph in a cell of its own, which clips it.
fn grid(font: &str, glyphs: usize) -> Image {
    let url = data(font).iter().fold(String::new(), |mut url, byte| {
        let _ = write!(url, "%{byte:02X}");
        url
    });
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}"><style>@font-face {{ font-family: Test; src: url(data:font/ttf,{url}) }} text {{ font: 48px Test; fill: #208040 }}</style>"#,
        CELL * COLUMNS,
        CELL * glyphs.div_ceil(COLUMNS),
    );
    for i in 0..glyphs {
        let (x, y) = (i % COLUMNS * CELL, i / COLUMNS * CELL);
        let character = FIRST_CODEPOINT + i;
        let _ = write!(
            svg,
            r#"<svg x="{x}" y="{y}" width="{CELL}" height="{CELL}"><text y="38.4">&#{character};</text></svg>"#
        );
    }
    svg.push_str("</svg>");
    Decode::new(svg.as_bytes()).run().unwrap()
}

fn premultiplied(image: &Image) -> Vec<[i32; 4]> {
    let rgba = image.to_color(ColorType::Rgba);
    let pixels = rgba.as_u8().unwrap().as_chunks::<4>().0;
    pixels
        .iter()
        .map(|p| {
            let alpha = i32::from(p[3]);
            [0, 1, 2, 3].map(|c| if c == 3 { alpha } else { i32::from(p[c]) * alpha / 255 })
        })
        .collect()
}

/// Glyph by glyph: only edges differ, since Skia anti-aliases with four rows per pixel (half of a row covered to 40 % counts as 128 of 255, not 102).
fn check(name: &str, glyphs: usize) {
    const LEVELS: i32 = 6;
    const EDGE_LEVELS: i32 = 30;
    const EDGE_PIXELS: usize = 90;
    let own = grid(&format!("{name}.ttf"), glyphs);
    let reference = imagia::decode(&data(&format!("{name}.png"))).unwrap();
    assert_eq!((own.width(), own.height()), (reference.width(), reference.height()));
    let (own, reference) = (premultiplied(&own), premultiplied(&reference));
    let mut wrong = Vec::new();
    for glyph in 0..glyphs {
        let (x0, y0) = (glyph % COLUMNS * CELL, glyph / COLUMNS * CELL);
        let differences: Vec<i32> = (y0..y0 + CELL)
            .flat_map(|y| (x0..x0 + CELL).map(move |x| y * CELL * COLUMNS + x))
            .map(|at| (0..4).map(|c| (own[at][c] - reference[at][c]).abs()).max().unwrap())
            .collect();
        let count = differences.iter().filter(|&&d| d > LEVELS).count();
        let worst = differences.into_iter().max().unwrap();
        if count > EDGE_PIXELS || worst > EDGE_LEVELS {
            wrong.push((glyph, count, worst));
        }
    }
    assert!(
        wrong.is_empty(),
        "(glyph, differing pixels, worst difference): {wrong:?}"
    );
}

#[test]
fn layered_glyphs_of_version_0() {
    check("colr0", 2);
}

#[test]
fn paint_graphs_of_version_1() {
    check("colr1", 47);
}
