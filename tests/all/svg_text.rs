//! SVG text properties that need a font: they compare two renderings instead of pixel positions.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used, reason = "test helpers on known-size buffers")]

use imagia::{Decode, Image, Pixels};

fn render(text_attrs: &str, content: &str) -> Image {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><text x="5" y="30" font-size="28" font-kerning="none" font-family="sans-serif" {text_attrs}>{content}</text></svg>"#
    );
    Decode::new(svg.as_bytes()).run().unwrap()
}

fn bytes(image: &Image) -> &[u8] {
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    data
}

#[test]
fn bidi_override_with_rtl_direction_reverses_the_text() {
    let forced = render(r#"direction="rtl" style="unicode-bidi:bidi-override""#, "Ixo");
    let reversed = render(r#"text-anchor="end""#, "oxI");
    let plain = render(r#"text-anchor="end""#, "Ixo");
    assert!(bytes(&forced) == bytes(&reversed));
    assert!(bytes(&forced) != bytes(&plain));
}

#[test]
fn rtl_direction_alone_keeps_latin_text_in_order() {
    let rtl = render(r#"direction="rtl""#, "Ixo");
    let plain = render(r#"text-anchor="end""#, "Ixo");
    assert!(bytes(&rtl) == bytes(&plain));
}

#[test]
fn rtl_direction_flips_the_start_and_end_anchors() {
    let start_rtl = render(r#"direction="rtl""#, "Ixo");
    let end_ltr = render(r#"text-anchor="end""#, "Ixo");
    assert!(bytes(&start_rtl) == bytes(&end_ltr));
    let end_rtl = render(r#"direction="rtl" text-anchor="end""#, "Ixo");
    assert!(bytes(&end_rtl) == bytes(&render("", "Ixo")));
}

#[test]
fn text_transform_changes_case_per_character() {
    let upper = render(r#"style="text-transform:uppercase""#, "Ixo ab");
    assert!(bytes(&upper) == bytes(&render("", "IXO AB")));
    let lower = render(r#"style="text-transform:lowercase""#, "IXo");
    assert!(bytes(&lower) == bytes(&render("", "ixo")));
    let capitalized = render(r#"style="text-transform:capitalize""#, "ab cd");
    assert!(bytes(&capitalized) == bytes(&render("", "Ab Cd")));
    assert!(bytes(&upper) != bytes(&render("", "Ixo ab")));
}

#[test]
fn text_decoration_style_changes_the_line_shape() {
    let underline = |style: &str| render(&format!(r#"style="text-decoration:underline{style}""#), "Ixo ab");
    let solid = underline("");
    assert!(bytes(&solid) == bytes(&underline(" solid")));
    for style in [" double", " dotted", " dashed", " wavy", ";text-decoration-style:wavy"] {
        assert!(bytes(&solid) != bytes(&underline(style)), "{style}");
    }
    assert!(bytes(&underline(" wavy")) == bytes(&underline(";text-decoration-style:wavy")));
}

#[test]
fn decoration_thickness_and_underline_offset_change_the_line() {
    let underline = |extra: &str| render(&format!(r#"style="text-decoration:underline;{extra}""#), "Ixo ab");
    let plain = underline("");
    assert!(bytes(&plain) == bytes(&underline("text-decoration-thickness:auto;text-underline-offset:auto")));
    assert!(bytes(&plain) != bytes(&underline("text-decoration-thickness:4px")));
    assert!(bytes(&plain) != bytes(&underline("text-underline-offset:5px")));
    assert!(bytes(&underline("text-underline-offset:0.25em")) == bytes(&underline("text-underline-offset:25%")));
    assert!(
        bytes(&underline("text-decoration-thickness:3px"))
            == bytes(&underline("text-decoration-thickness:3px;text-decoration-style:solid"))
    );
}

#[test]
fn white_space_property_acts_like_xml_space() {
    let spaced = |attrs: &str| render(attrs, "I    x");
    let collapsed = spaced("");
    let preserved = render(r#"xml:space="preserve""#, "I    x");
    assert!(bytes(&collapsed) != bytes(&preserved));
    assert!(bytes(&spaced(r#"style="white-space:pre""#)) == bytes(&preserved));
    assert!(bytes(&spaced(r#"style="white-space:normal""#)) == bytes(&collapsed));
    assert!(bytes(&spaced(r#"xml:space="preserve" style="white-space:normal""#)) == bytes(&collapsed));
}

#[test]
fn text_layout_lists_character_cells() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><text id="t" x="5" y="30" font-size="20" font-family="sans-serif">Ixo</text><rect id="r" width="1" height="1"/></svg>"#;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let cells = tree.text_layout("t").unwrap();
    assert_eq!(cells.iter().map(|c| c.ch).collect::<String>(), "Ixo");
    assert!((cells[0].transform[4] - 5.0).abs() < 1e-3 && (cells[0].transform[5] - 30.0).abs() < 1e-3);
    assert!(cells.windows(2).all(|w| w[1].transform[4] > w[0].transform[4]));
    assert!((cells[1].transform[4] - cells[0].transform[4] - cells[0].advance).abs() < 1e-3);
    assert!(cells.iter().all(|c| c.ascent > 0.0 && c.bounds.height > 0.0));
    assert_eq!(cells.iter().map(|c| c.index).collect::<Vec<_>>(), [0, 1, 2]);
    let middle = &cells[1];
    let (x, y) = (
        middle.bounds.x + middle.bounds.width / 2.0,
        middle.bounds.y + middle.bounds.height / 2.0,
    );
    assert_eq!(tree.text_index_at("t", x, y), Some(1));
    assert_eq!(tree.text_index_at("t", 500.0, 500.0), None);
    assert_eq!(tree.text_range("t", 1..3).unwrap().len(), 2);
    assert!(tree.text_layout("r").unwrap().is_empty());
    assert!(tree.text_layout("missing").is_none());
}

#[test]
fn text_caret_goes_before_or_after_the_nearest_cell() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><text id="t" x="5" y="30" font-size="20" font-family="sans-serif">Ixo</text></svg>"#;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let cells = tree.text_layout("t").unwrap();
    let first = &cells[0];
    let left = first.transform[4];
    assert_eq!(tree.text_caret_at("t", left - 10.0, 25.0), Some(0));
    assert_eq!(tree.text_caret_at("t", left + 1.0, 25.0), Some(0));
    assert_eq!(tree.text_caret_at("t", left + first.advance - 1.0, 25.0), Some(1));
    let last = cells.last().unwrap();
    assert_eq!(
        tree.text_caret_at("t", last.transform[4] + last.advance + 30.0, 25.0),
        Some(3)
    );
    assert_eq!(tree.text_caret_at("nothing", 0.0, 0.0), None);
}

#[test]
fn a_cluster_of_several_characters_gets_a_cell_per_character() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"120\" height=\"40\"><text id=\"t\" x=\"5\" y=\"30\" font-size=\"20\" font-family=\"sans-serif\">e\u{301}x</text></svg>";
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let cells = tree.text_layout("t").unwrap();
    assert_eq!(cells.iter().map(|c| c.index).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(cells.iter().map(|c| c.ch).collect::<String>(), "e\u{301}x");
    assert!((cells[0].advance - cells[1].advance).abs() < 1e-4);
    assert!((cells[1].transform[4] - cells[0].transform[4] - cells[0].advance).abs() < 1e-3);
    assert!((cells[2].transform[4] - cells[1].transform[4] - cells[1].advance).abs() < 1e-3);
}

fn percent_encoded(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "%{b:02X}");
        out
    })
}

fn woff_of(sfnt: &[u8]) -> Vec<u8> {
    let tables = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
    let mut head = Vec::new();
    head.extend_from_slice(b"wOFF");
    head.extend_from_slice(&sfnt[..4]);
    head.extend_from_slice(&[0; 4]);
    head.extend_from_slice(&(tables as u16).to_be_bytes());
    head.extend_from_slice(&[0; 2]);
    head.extend_from_slice(&(sfnt.len() as u32).to_be_bytes());
    head.resize(44, 0);
    let mut directory = Vec::new();
    let mut body = Vec::new();
    let base = 44 + tables * 20;
    for i in 0..tables {
        let entry = 12 + i * 16;
        let length = u32::from_be_bytes(sfnt[entry + 12..entry + 16].try_into().unwrap()) as usize;
        let offset = u32::from_be_bytes(sfnt[entry + 8..entry + 12].try_into().unwrap()) as usize;
        let data = &sfnt[offset..offset + length];
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(data, 6);
        let stored = if packed.len() < length { packed } else { data.to_vec() };
        directory.extend_from_slice(&sfnt[entry..entry + 4]);
        directory.extend_from_slice(&((base + body.len()) as u32).to_be_bytes());
        directory.extend_from_slice(&(stored.len() as u32).to_be_bytes());
        directory.extend_from_slice(&(length as u32).to_be_bytes());
        directory.extend_from_slice(&sfnt[entry + 4..entry + 8]);
        body.extend_from_slice(&stored);
        body.resize(body.len().div_ceil(4) * 4, 0);
    }
    [head, directory, body].concat()
}

#[test]
fn font_face_with_a_data_url_supplies_the_family() {
    let font = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/svg_fonts/LastResortTest.ttf"
    ))
    .unwrap();
    let document = |src: &str, family: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><style>@font-face {{ font-family: 'Embedded'; src: url('{src}') format('truetype'); }}</style><text x="5" y="30" font-size="28" font-family="{family}">Ixo</text></svg>"#
        )
    };
    let render = |svg: String| Decode::new(svg.as_bytes()).run().unwrap();
    let url = format!("data:font/ttf;charset=utf-8,{}", percent_encoded(&font));
    let embedded = render(document(&url, "Embedded"));
    let other = render(document(&url, "sans-serif"));
    assert!(bytes(&embedded) != bytes(&other));
    let woff_url = format!("data:font/woff;charset=utf-8,{}", percent_encoded(&woff_of(&font)));
    assert!(bytes(&render(document(&woff_url, "Embedded"))) == bytes(&embedded));
    let broken = render(document("data:font/ttf;charset=utf-8,%00%01", "Embedded"));
    assert!(bytes(&broken) != bytes(&embedded));
}

/// The font of `scripts/make_woff2_fixtures.py` as it is and packed by fontTools: steps of every size between points,
/// curves, a glyph of scaled and turned components, and side bearings that are left out.
#[test]
fn a_woff2_font_draws_like_the_font_it_was_packed_from() {
    let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/svg_fonts/");
    let render = |file: &str| {
        let font = std::fs::read(format!("{directory}{file}")).unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="520" height="130"><style>@font-face {{ font-family: Shapes; src: url(data:font/x,{}) }}</style><text x="5" y="100" font-size="100" font-family="Shapes">AB CDEA</text></svg>"#,
            percent_encoded(&font)
        );
        Decode::new(svg.as_bytes()).run().unwrap()
    };
    let plain = render("shapes.ttf");
    let inked = |x: u32| (0..plain.height()).any(|y| plain.pixel8(x, y).unwrap()[3] != 0);
    let columns = (0..plain.width()).filter(|&x| inked(x)).count();
    assert!(columns > 250, "{columns} columns with ink");
    assert!(bytes(&render("shapes.woff2")) == bytes(&plain));
}

/// CSS Fonts 4, 5.2: a face whose range holds the wanted weight wins over any other face of the family.
#[test]
fn font_face_weight_ranges_choose_the_face() {
    let url = |file: &str| {
        let path = format!("{}/tests/data/svg_fonts/{file}", env!("CARGO_MANIFEST_DIR"));
        format!("data:font/ttf,{}", percent_encoded(&std::fs::read(path).unwrap()))
    };
    let (ranged, fixed) = (url("shapes.ttf"), url("LastResortTest.ttf"));
    let render = |weight: u16, family: &str| {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="60"><style>
            @font-face {{ font-family: Both; font-weight: 100 600; src: url({ranged}) }}
            @font-face {{ font-family: Both; font-weight: 700; src: url({fixed}) }}
            @font-face {{ font-family: Ranged; src: url({ranged}) }}
            @font-face {{ font-family: Fixed; src: url({fixed}) }}
            </style><text x="5" y="45" font-size="40" font-weight="{weight}" font-family="{family}">ABC</text></svg>"#
        );
        Decode::new(svg.as_bytes()).run().unwrap()
    };
    for (weight, expected) in [
        (100, "Ranged"),
        (550, "Ranged"),
        (600, "Ranged"),
        (700, "Fixed"),
        (900, "Fixed"),
    ] {
        assert!(
            bytes(&render(weight, "Both")) == bytes(&render(weight, expected)),
            "{weight}"
        );
    }
    assert!(bytes(&render(600, "Ranged")) != bytes(&render(600, "Fixed")));
}

#[test]
fn a_woff_font_with_more_tables_than_an_sfnt_can_list_is_ignored() {
    const TABLES: u16 = 4096;
    let mut font = b"wOFF\0\x01\0\0\0\0\0\0".to_vec();
    font.extend(TABLES.to_be_bytes());
    font.resize(44 + 20 * usize::from(TABLES), 0);
    let url = format!("data:font/woff,{}", percent_encoded(&font));
    let document = |family: &str| {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><style>@font-face {{ font-family: Many; src: url({url}) }}</style><text x="5" y="30" font-size="28" font-family="{family}">Ixo</text></svg>"#
        );
        Decode::new(svg.as_bytes()).run().unwrap()
    };
    assert!(bytes(&document("Many, sans-serif")) == bytes(&document("sans-serif")));
}

#[test]
fn text_lines_group_cells_by_baseline() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><text id="t" x="5" y="20" font-size="16" font-family="sans-serif">Ix<tspan x="5" y="45">oa</tspan></text></svg>"#;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let lines = tree.text_lines("t").unwrap();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].y > lines[0].y + 10.0);
    let cells = tree.text_layout("t").unwrap();
    assert!(cells[..2].iter().all(
        |c| c.bounds.y >= lines[0].y - 0.01 && c.bounds.y + c.bounds.height <= lines[0].y + lines[0].height + 0.01
    ));
    assert!(tree.text_lines("none").is_none());
}

#[test]
fn text_decoration_line_longhand_and_shorthand_reset() {
    let render_with = |style: &str| render(&format!(r#"style="{style}""#), "Ixo ab");
    let underline = render_with("text-decoration: underline");
    assert!(bytes(&underline) == bytes(&render_with("text-decoration-line: underline")));
    assert!(bytes(&underline) != bytes(&render_with("text-decoration-line: line-through")));
    assert!(bytes(&underline) != bytes(&render_with("text-decoration-line: underline line-through")));
    assert!(bytes(&render_with("text-decoration-line: underline; text-decoration: none")) == bytes(&render_with("")));
    assert!(bytes(&render_with("text-decoration: none; text-decoration-line: underline")) == bytes(&underline));
}

/// The filter fills its region, so the picture shows the box an element has whether or not it paints anything.
#[test]
fn hidden_text_and_images_keep_their_filter_region() {
    let flooded = |element: &str| {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="40"><filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="red"/></filter>{element}</svg>"#
        );
        Decode::new(svg.as_bytes()).run().unwrap()
    };
    let text = |how: &str| {
        flooded(&format!(
            r#"<text x="5" y="30" font-size="28" font-family="sans-serif" {how} filter="url(#f)">Ixo</text>"#
        ))
    };
    let shown = text("");
    assert!(bytes(&shown).iter().any(|b| *b != 0));
    assert!(bytes(&text(r#"visibility="hidden""#)) == bytes(&shown));
    assert!(bytes(&text(r#"fill="none""#)) == bytes(&shown));
    let picture = |how: &str| {
        flooded(&format!(
            r#"<image x="5" y="5" width="20" height="10" preserveAspectRatio="none" {how} filter="url(#f)" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='4' height='4'%3E%3Crect width='4' height='4'/%3E%3C/svg%3E"/>"#
        ))
    };
    let shown = picture("");
    assert_eq!(bytes(&shown).iter().filter(|b| **b != 0).count(), 2 * 20 * 10);
    assert!(bytes(&picture(r#"visibility="hidden""#)) == bytes(&shown));
}
