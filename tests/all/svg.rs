//! SVG decoding: detection, sizes, the supported subset on small pictures with known pixels, hostile input.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;

use imagia::{Decode, Error, Format, Image, Limits, Pixels, Scale};

fn render(svg: &str) -> Image {
    Decode::new(svg.as_bytes()).run().unwrap()
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    let at = ((y * image.width() + x) * 4) as usize;
    [data[at], data[at + 1], data[at + 2], data[at + 3]]
}

fn close(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
    a.iter().zip(&b).all(|(x, y)| x.abs_diff(*y) <= tolerance)
}

#[track_caller]
fn assert_pixel(image: &Image, x: u32, y: u32, expected: [u8; 4]) {
    let got = pixel(image, x, y);
    assert!(
        close(got, expected, 2),
        "pixel ({x},{y}) is {got:?}, expected {expected:?}"
    );
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 128, 0, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[test]
fn detection() {
    let plain = br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#;
    assert_eq!(Format::detect(plain), Some(Format::Svg));
    let prolog = b"\xEF\xBB\xBF<?xml version=\"1.0\"?>\n<!-- c -->\n<!DOCTYPE svg PUBLIC \"x\" \"y\" [ <!ENTITY a \"b\"> ]>\n<svg width=\"1\" height=\"1\"/>";
    assert_eq!(Format::detect(prolog), Some(Format::Svg));
    assert_ne!(Format::detect(b"<?xml version=\"1.0\"?><html/>"), Some(Format::Svg));
    assert_ne!(Format::detect(b"<svgfoo/>"), Some(Format::Svg));
}

#[test]
fn size_from_attributes_viewbox_and_units() {
    let image = render(r#"<svg xmlns="http://www.w3.org/2000/svg" width="7" height="5"/>"#);
    assert_eq!((image.width(), image.height()), (7, 5));
    let image = render(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 20"/>"#);
    assert_eq!((image.width(), image.height()), (30, 20));
    let image = render(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1in" height="2.5mm"/>"#);
    assert_eq!((image.width(), image.height()), (96, 10));
    let image = render(r#"<svg xmlns="http://www.w3.org/2000/svg" width="50%" viewBox="0 0 30 20"/>"#);
    assert_eq!((image.width(), image.height()), (15, 20));
}

#[test]
fn info_does_not_need_rendering() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="4"/>"#;
    let info = imagia::info(svg).unwrap();
    assert_eq!(
        (info.format, info.width, info.height, info.channels),
        (Format::Svg, 9, 4, 4)
    );
}

#[test]
fn info_matches_decode_for_every_size_source() {
    let files: [&[u8]; 5] = [
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="2em" height="1.5in"><rect width="3" height="3"/></svg>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="50%" viewBox="0 0 30 20"/>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 20"/>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="10"><rect width="30" height="7"/></svg>"#,
        br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="30" height="7"/></svg>"#,
    ];
    for svg in files {
        let info = imagia::info(svg).unwrap();
        let image = imagia::decode(svg).unwrap();
        assert_eq!(
            (info.width, info.height),
            (image.width(), image.height()),
            "{}",
            String::from_utf8_lossy(svg)
        );
    }
}

#[test]
fn rect_fill_stroke_and_transparency() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <rect x="2" y="2" width="6" height="6" fill="red" stroke="green" stroke-width="2"/></svg>"#,
    );
    assert_pixel(&image, 0, 0, CLEAR);
    assert_pixel(&image, 5, 5, RED);
    assert_pixel(&image, 2, 5, GREEN);
}

#[test]
fn css_structural_pseudo_classes_and_not() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10">
            <style>
                rect { fill: red }
                rect:nth-child(even) { fill: green }
                rect:last-child { fill: #00f }
                rect:not(.keep):first-child { fill: #ff0 }
                rect:nth-last-child(2):not(:nth-child(2n)) { stroke: none; opacity: 0.5 }
            </style>
            <g>
                <rect width="10" height="10"/><rect x="10" width="10" height="10"/>
                <rect x="20" width="10" height="10"/><rect x="30" width="10" height="10"/>
            </g></svg>"#,
    );
    assert_pixel(&image, 5, 5, [255, 255, 0, 255]);
    assert_pixel(&image, 15, 5, GREEN);
    assert_pixel(&image, 25, 5, [255, 0, 0, 128]);
    assert_pixel(&image, 35, 5, [0, 0, 255, 255]);
}

#[test]
fn css_substring_attribute_selectors() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10">
            <style>
                rect { fill: red }
                [data-k^="foo"] { fill: green }
                [data-k$="baz"] { fill: #00f }
                [data-k*="a"][data-k*="r"] { fill: #ff0 }
                [data-k^=""] { fill: #0ff }
            </style>
            <rect data-k="foobar" width="10" height="10"/><rect data-k="foobaz" x="10" width="10" height="10"/>
            <rect data-k="xyz" x="20" width="10" height="10"/><rect data-k="nope" x="30" width="10" height="10"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, [255, 255, 0, 255]);
    assert_pixel(&image, 15, 5, [0, 0, 255, 255]);
    assert_pixel(&image, 25, 5, RED);
    assert_pixel(&image, 35, 5, RED);
}

#[test]
fn css_attribute_case_flags() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="10">
            <style>
                rect { fill: red }
                [data-k="foobar" i] { fill: green }
                [data-k^="FOO" s] { fill: #00f }
            </style>
            <rect data-k="FooBar" width="10" height="10"/><rect data-k="foobar" x="10" width="10" height="10"/>
            <rect data-k="other" x="20" width="10" height="10"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, [0, 128, 0, 255]);
    assert_pixel(&image, 15, 5, [0, 128, 0, 255]);
    assert_pixel(&image, 25, 5, RED);
}

#[test]
fn css_has_selector() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10">
            <style>
                svg { fill: red }
                g:has(.x) { fill: green }
                g:has(> .y) { fill: #00f }
                rect:has(+ .z) { fill: #ff0 }
            </style>
            <g><g><rect class="x" width="10" height="10"/></g></g>
            <g><rect class="y" x="10" width="10" height="10"/></g>
            <rect x="20" width="10" height="10"/><rect class="z" x="30" width="10" height="10"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, [0, 128, 0, 255]);
    assert_pixel(&image, 15, 5, [0, 0, 255, 255]);
    assert_pixel(&image, 25, 5, [255, 255, 0, 255]);
    assert_pixel(&image, 35, 5, RED);
}

#[test]
fn css_nth_child_of_selector() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10">
            <style>
                rect { fill: red }
                :nth-child(2 of .a) { fill: green }
                :nth-last-child(1 of .a) { fill: #00f }
            </style>
            <rect class="a" width="10" height="10"/><rect x="10" width="10" height="10"/>
            <rect class="a" x="20" width="10" height="10"/><rect class="a" x="30" width="10" height="10"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, RED);
    assert_pixel(&image, 15, 5, RED);
    assert_pixel(&image, 25, 5, [0, 128, 0, 255]);
    assert_pixel(&image, 35, 5, [0, 0, 255, 255]);
}

#[test]
fn css_general_sibling_combinator() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="10">
            <style>
                rect { fill: red }
                .mark ~ rect { fill: green }
                [class~=mark]~rect:last-child { fill: #00f }
            </style>
            <rect width="10" height="10"/><rect class="mark" x="10" width="10" height="10"/>
            <rect x="20" width="10" height="10"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, [255, 0, 0, 255]);
    assert_pixel(&image, 15, 5, [255, 0, 0, 255]);
    assert_pixel(&image, 25, 5, [0, 0, 255, 255]);
}

#[test]
fn css_is_where_and_not_lists() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10">
            <style>
                rect { fill: red }
                :is(.a, .b) { fill: green }
                :where(.b) { fill: #ff0 }
                rect:not(.a, .b, .c) { fill: #00f }
                .c:is(.c, [x="30"]) { fill: #0ff }
            </style>
            <rect class="a" width="10" height="10"/><rect class="b" x="10" width="10" height="10"/>
            <rect x="20" width="10" height="10"/><rect class="c" x="30" width="10" height="10"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, GREEN);
    assert_pixel(&image, 15, 5, GREEN);
    assert_pixel(&image, 25, 5, [0, 0, 255, 255]);
    assert_pixel(&image, 35, 5, [0, 255, 255, 255]);
}

#[test]
fn css_of_type_pseudo_classes() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10">
            <style>
                rect, circle { fill: red }
                rect:first-of-type { fill: green }
                rect:last-of-type { fill: #00f }
                circle:only-of-type { fill: #ff0 }
                rect:nth-of-type(2) { fill: #0ff }
            </style>
            <rect width="10" height="10"/><circle cx="15" cy="5" r="5"/>
            <rect x="20" width="10" height="10"/><rect x="30" width="10" height="10"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, GREEN);
    assert_pixel(&image, 15, 5, [255, 255, 0, 255]);
    assert_pixel(&image, 25, 5, [0, 255, 255, 255]);
    assert_pixel(&image, 35, 5, [0, 0, 255, 255]);
}

#[test]
fn viewbox_scales_and_centres() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 10 10">
            <rect width="10" height="10" fill="red"/></svg>"#,
    );
    assert_pixel(&image, 20, 10, RED);
    assert_pixel(&image, 2, 10, CLEAR);
    assert_pixel(&image, 37, 10, CLEAR);
    let stretched = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 10 10" preserveAspectRatio="none">
            <rect width="10" height="10" fill="red"/></svg>"#,
    );
    assert_pixel(&stretched, 2, 10, RED);
}

#[test]
fn scale_and_render_size() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/></svg>"#;
    let half = Decode::new(svg.as_bytes()).scale(Scale::Half).run().unwrap();
    assert_eq!((half.width(), half.height()), (20, 10));
    assert_pixel(&half, 19, 9, RED);
    let fitted = Decode::new(svg.as_bytes()).render_size(100, 100).run().unwrap();
    assert_eq!((fitted.width(), fitted.height()), (100, 50));
    let tall = Decode::new(svg.as_bytes()).render_size(10, 100).run().unwrap();
    assert_eq!((tall.width(), tall.height()), (10, 5));
    let fractional =
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10.5" height="7.2"><rect width="5" height="5"/></svg>"#;
    let wide = Decode::new(fractional.as_bytes()).render_size(100, 1000).run().unwrap();
    assert_eq!((wide.width(), wide.height()), (100, 64));
    let high = Decode::new(fractional.as_bytes()).render_size(1000, 30).run().unwrap();
    assert_eq!((high.width(), high.height()), (48, 30));
}

#[test]
fn css_style_attribute_and_inheritance() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="1">
            <style>.a { fill: red } #b { fill: green !important }</style>
            <g fill="blue"><rect class="a" width="1" height="1"/><rect id="b" x="1" width="1" height="1" style="fill:red"/>
            <rect x="2" width="1" height="1"/></g></svg>"#,
    );
    assert_pixel(&image, 0, 0, RED);
    assert_pixel(&image, 1, 0, GREEN);
    assert_pixel(&image, 2, 0, [0, 0, 255, 255]);
}

#[test]
fn css_custom_properties_inherit_and_fall_back() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="1">
            <style>:root { --c: red; --d: var(--c) } rect { fill: var(--d) } .f { fill: var(--none, green) }
            .o { --c: blue }</style>
            <rect width="1" height="1"/><rect class="f" x="1" width="1" height="1"/>
            <g class="o"><rect x="2" width="1" height="1"/></g>
            <rect x="3" width="1" height="1" style="fill: var(--missing)"/></svg>"#,
    );
    assert_pixel(&image, 0, 0, RED);
    assert_pixel(&image, 1, 0, GREEN);
    assert_pixel(&image, 2, 0, RED);
    assert_pixel(&image, 3, 0, [0, 0, 0, 255]);
}

#[test]
fn css_media_blocks_apply_for_screens_only() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="1">
            <style>rect { fill: blue } @media screen { .a { fill: red } } @media print { .b { fill: red } }
            @media (min-width: 1px) { .c { fill: red } } .c { stroke: none }</style>
            <rect class="a" width="1" height="1"/><rect class="b" x="1" width="1" height="1"/>
            <rect class="c" x="2" width="1" height="1"/></svg>"#,
    );
    assert_pixel(&image, 0, 0, RED);
    assert_pixel(&image, 1, 0, [0, 0, 255, 255]);
    assert_pixel(&image, 2, 0, [0, 0, 255, 255]);
}

#[test]
fn shapes_and_path_data() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">
            <circle cx="5" cy="5" r="4" fill="red"/>
            <path d="M12 2 h6 v6 h-6 z" fill="green"/>
            <polygon points="2,12 8,12 5,18" fill="red"/>
            <ellipse cx="15" cy="15" rx="4" ry="2" fill="green"/></svg>"#,
    );
    assert_pixel(&image, 5, 5, RED);
    assert_pixel(&image, 0, 0, CLEAR);
    assert_pixel(&image, 15, 5, GREEN);
    assert_pixel(&image, 5, 14, RED);
    assert_pixel(&image, 15, 15, GREEN);
}

#[test]
fn gradients() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="1">
            <linearGradient id="g"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>
            <rect width="100" height="1" fill="url(#g)"/></svg>"#,
    );
    assert_pixel(&image, 0, 0, [253, 0, 2, 255]);
    assert_pixel(&image, 99, 0, [2, 0, 253, 255]);
    assert_pixel(&image, 50, 0, [127, 0, 127, 255]);
    let radial = render(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="21" height="21">
            <radialGradient id="g" href="#base"/><radialGradient id="base"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="red" stop-opacity="0"/></radialGradient>
            <rect width="21" height="21" fill="url(#g)"/></svg>"##,
    );
    assert_pixel(&radial, 10, 10, RED);
    assert!(pixel(&radial, 0, 0)[3] < 40);
}

#[test]
fn opacity_clip_and_mask() {
    let svg = |inner: &str| {
        render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <clipPath id="c"><rect width="5" height="10"/></clipPath>
            <mask id="m"><rect width="10" height="10" fill="white"/><rect width="10" height="5" fill="black"/></mask>{inner}</svg>"#
        ))
    };
    let half = svg(r#"<rect width="10" height="10" fill="red" opacity="0.5"/>"#);
    assert_pixel(&half, 5, 5, [255, 0, 0, 128]);
    let clipped = svg(r#"<rect width="10" height="10" fill="red" clip-path="url(#c)"/>"#);
    assert_pixel(&clipped, 2, 5, RED);
    assert_pixel(&clipped, 7, 5, CLEAR);
    let masked = svg(r#"<rect width="10" height="10" fill="red" mask="url(#m)"/>"#);
    assert_pixel(&masked, 5, 2, CLEAR);
    assert_pixel(&masked, 5, 8, RED);
}

#[test]
fn use_symbol_and_nested_svg() {
    let image = render(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="30" height="10">
            <defs><rect id="r" width="5" height="5" fill="red"/>
            <symbol id="s" viewBox="0 0 1 1"><rect width="1" height="1" fill="green"/></symbol></defs>
            <use xlink:href="#r" x="2" y="2"/><use href="#s" x="10" width="10" height="10"/>
            <svg x="20" width="10" height="10"><rect width="100" height="100" fill="red"/></svg></svg>"##,
    );
    assert_pixel(&image, 3, 3, RED);
    assert_pixel(&image, 0, 0, CLEAR);
    assert_pixel(&image, 15, 5, GREEN);
    assert_pixel(&image, 25, 5, RED);
    assert_pixel(&image, 29, 9, RED);
}

#[test]
fn hostile_input_stays_bounded() {
    let bomb = {
        let mut s = String::from(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><defs><rect id="l0" width="1" height="1"/>"#,
        );
        for i in 1..30 {
            let previous = i - 1;
            write!(
                s,
                r##"<g id="l{i}"><use href="#l{previous}"/><use href="#l{previous}"/></g>"##
            )
            .unwrap();
        }
        s.push_str(r##"</defs><use href="#l29"/></svg>"##);
        s
    };
    assert!(matches!(
        Decode::new(bomb.as_bytes()).run(),
        Err(Error::LimitExceeded { .. })
    ));
    let selfref =
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><g id="a"><use href="#a"/></g></svg>"##;
    render(selfref);
    let huge = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100000"/>"#;
    assert!(matches!(
        Decode::new(huge.as_bytes()).run(),
        Err(Error::LimitExceeded { .. })
    ));
    let limited =
        Decode::new(br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"/>"#).limits(Limits {
            max_side: 50,
            ..Limits::default()
        });
    limited.run().unwrap_err();
    for broken in [
        "<svg",
        "<svg xmlns='http://www.w3.org/2000/svg'><g></svg>",
        "<html xmlns='http://www.w3.org/2000/svg'/>",
        "<svg xmlns='x' width='1' height='1'/>",
    ] {
        assert!(
            Decode::new(broken.as_bytes()).format(Format::Svg).run().is_err(),
            "{broken}"
        );
    }
}

#[test]
fn invalid_gradient_transform_is_ignored() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="1">
            <linearGradient id="g" gradientTransform="matrix(0 0 0 0 0 0)"><stop offset="0" stop-color="white"/><stop offset="1" stop-color="green"/></linearGradient>
            <rect width="100" height="1" fill="url(#g)"/></svg>"#,
    );
    assert_pixel(&image, 1, 0, [253, 254, 253, 255]);
    assert_pixel(&image, 98, 0, [2, 128, 2, 255]);
}

#[test]
fn extreme_geometry_is_bounded() {
    let started = std::time::Instant::now();
    let cases = [
        r#"<path d="M -1e30 -1e30 L 1e30 1e30 L 5 1e30 Z" fill="red"/>"#,
        r#"<path d="M 0 0 C 1e30 0 0 1e30 10 10" fill="none" stroke="red" stroke-width="3"/>"#,
        r#"<path d="M 0 0 L 100000 100000" stroke="red" stroke-width="2" stroke-dasharray="0.0001 0.0001"/>"#,
        r#"<path d="M 0 0 L 8 8 L 0 8 L 8 0" stroke="red" stroke-width="1e9" stroke-linejoin="round" stroke-linecap="round"/>"#,
        r#"<circle cx="5" cy="5" r="1e15" fill="red" stroke="blue" stroke-width="1e12"/>"#,
        r#"<path d="M 0 0 L 1 1" stroke="red" stroke-width="0.0000001" stroke-dasharray="0 0.00001" stroke-linecap="round"/>"#,
    ];
    for shape in cases {
        let image = render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">{shape}</svg>"#
        ));
        assert_eq!((image.width(), image.height()), (8, 8));
    }
    assert!(started.elapsed().as_secs() < 60, "took {:?}", started.elapsed());
}

#[test]
fn stroke_corners_and_half_pixel_edges_are_exact() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <rect x="2.5" y="2.5" width="5" height="5" fill="red"/></svg>"#,
    );
    assert_pixel(&image, 2, 5, [255, 0, 0, 128]);
    assert_pixel(&image, 2, 2, [255, 0, 0, 64]);
    let ring = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <rect x="2" y="2" width="6" height="6" fill="none" stroke="red" stroke-width="1"/></svg>"#,
    );
    assert_pixel(&ring, 1, 1, [255, 0, 0, 64]);
    assert_pixel(&ring, 2, 2, [255, 0, 0, 192]);
    assert_pixel(&ring, 4, 4, CLEAR);
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3];
    out.extend(miniz_oxide::deflate::compress_to_vec(data, 6));
    out.extend([0; 8]);
    out
}

#[test]
fn svgz_is_detected_and_rendered() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#f00"/></svg>"##;
    let packed = gzip(svg);
    assert_eq!(Format::detect(&packed), Some(Format::Svg));
    assert!(Format::Svg.extensions().contains(&"svgz"));
    let image = Decode::new(&packed).run().unwrap();
    assert_eq!((image.width(), image.height()), (4, 4));
    assert_pixel(&image, 1, 1, RED);
    assert_ne!(Format::detect(&gzip(b"hello world, not an image")), Some(Format::Svg));
}

#[test]
fn svgz_inflate_is_bounded() {
    let mut bomb = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><!--"#.to_vec();
    bomb.resize(bomb.len() + (1 << 28), b'a');
    bomb.extend(b"--></svg>");
    let packed = gzip(&bomb);
    assert!(packed.len() < 1 << 20);
    Decode::new(&packed).run().unwrap_err();
    let nested = gzip(&gzip(b"<svg width=\"1\" height=\"1\"/>"));
    Decode::new(&nested).run().unwrap_err();
}

#[test]
fn paint_order_draws_the_stroke_first() {
    let svg = |order: &str| {
        render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <rect x="2" y="2" width="6" height="6" fill="blue" stroke="red" stroke-width="4" paint-order="{order}"/></svg>"#
        ))
    };
    assert_pixel(&svg("normal"), 2, 2, [255, 0, 0, 255]);
    assert_pixel(&svg("stroke"), 2, 2, [0, 0, 255, 255]);
    assert_pixel(&svg("stroke fill"), 2, 2, [0, 0, 255, 255]);
    assert_pixel(&svg("fill stroke"), 2, 2, [255, 0, 0, 255]);
    assert_pixel(&svg("markers stroke"), 2, 2, [0, 0, 255, 255]);
}

#[test]
fn transform_origin_moves_the_transform_centre() {
    let svg = |origin: &str| {
        render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">
            <rect x="8" y="8" width="2" height="2" fill="blue" transform="scale(2)" transform-origin="{origin}"/></svg>"#
        ))
    };
    let at_ten = svg("10px 10px");
    assert_pixel(&at_ten, 6, 6, [0, 0, 255, 255]);
    assert_pixel(&at_ten, 5, 5, [0, 0, 0, 0]);
    let keywords = svg("left top");
    assert_pixel(&keywords, 17, 17, [0, 0, 255, 255]);
    assert_pixel(&keywords, 9, 9, [0, 0, 0, 0]);
    let percent = svg("50% 50%");
    assert_pixel(&percent, 6, 6, [0, 0, 255, 255]);
}

#[test]
fn path_length_rescales_dashes() {
    let svg = |extra: &str| {
        render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <path d="M 0 5 H 20" stroke="blue" stroke-width="10" stroke-dasharray="2 2" {extra}/></svg>"#
        ))
    };
    let plain = svg("");
    assert_pixel(&plain, 1, 5, [0, 0, 255, 255]);
    assert_pixel(&plain, 3, 5, [0, 0, 0, 0]);
    let scaled = svg(r#"pathLength="10""#);
    assert_pixel(&scaled, 3, 5, [0, 0, 255, 255]);
    assert_pixel(&scaled, 5, 5, [0, 0, 0, 0]);
}

const BLEND_BACKDROP: &str =
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#808080"/>"##;

#[test]
fn mix_blend_mode_blends_with_the_backdrop() {
    let multiply = render(&format!(
        r##"{BLEND_BACKDROP}<rect width="4" height="4" fill="#808080" style="mix-blend-mode:multiply"/></svg>"##
    ));
    assert_pixel(&multiply, 1, 1, [64, 64, 64, 255]);
    let screen = render(&format!(
        r##"{BLEND_BACKDROP}<rect width="4" height="4" fill="#808080" style="mix-blend-mode:screen"/></svg>"##
    ));
    assert_pixel(&screen, 1, 1, [192, 192, 192, 255]);
    let difference = render(&format!(
        r#"{BLEND_BACKDROP}<rect width="4" height="4" fill="white" style="mix-blend-mode:difference"/></svg>"#
    ));
    assert_pixel(&difference, 1, 1, [127, 127, 127, 255]);
    let luminosity = render(&format!(
        r#"{BLEND_BACKDROP}<rect width="4" height="4" fill="white" style="mix-blend-mode:luminosity"/></svg>"#
    ));
    assert_pixel(&luminosity, 1, 1, [255, 255, 255, 255]);
    let plus = render(&format!(
        r##"{BLEND_BACKDROP}<rect width="4" height="4" fill="#808080" style="mix-blend-mode:plus-lighter"/></svg>"##
    ));
    assert_pixel(&plus, 1, 1, [255, 255, 255, 255]);
}

#[test]
fn mix_blend_mode_is_css_only_and_isolation_contains_it() {
    let attribute = render(&format!(
        r##"{BLEND_BACKDROP}<rect width="4" height="4" fill="#808080" mix-blend-mode="multiply"/></svg>"##
    ));
    assert_pixel(&attribute, 1, 1, [128, 128, 128, 255]);
    let isolated = render(&format!(
        r##"{BLEND_BACKDROP}<g style="isolation:isolate"><rect width="4" height="4" fill="#808080" style="mix-blend-mode:multiply"/></g></svg>"##
    ));
    assert_pixel(&isolated, 1, 1, [128, 128, 128, 255]);
}

#[test]
fn mask_type_alpha_ignores_the_colour() {
    let svg = |kind: &str| {
        render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><mask id="m" mask-type="{kind}"><rect width="4" height="4" fill="black"/></mask><rect width="4" height="4" fill="red" mask="url(#m)"/></svg>"#
        ))
    };
    assert_pixel(&svg("alpha"), 1, 1, [255, 0, 0, 255]);
    assert_eq!(pixel(&svg("luminance"), 1, 1)[3], 0);
}

#[test]
fn pattern_repeats_its_tile() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><pattern id="p" patternUnits="userSpaceOnUse" width="4" height="4"><rect width="2" height="2" fill="red"/></pattern><rect width="8" height="8" fill="url(#p)"/></svg>"#,
    );
    assert_pixel(&image, 1, 1, [255, 0, 0, 255]);
    assert_pixel(&image, 5, 1, [255, 0, 0, 255]);
    assert_pixel(&image, 5, 5, [255, 0, 0, 255]);
    assert_pixel(&image, 3, 3, [0, 0, 0, 0]);
    assert_pixel(&image, 7, 3, [0, 0, 0, 0]);
}

#[test]
fn pattern_units_view_box_and_href() {
    let image = render(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><pattern id="base" width="0.5" height="0.5" viewBox="0 0 1 1"><rect width="1" height="1" fill="blue"/></pattern><pattern id="p" href="#base" width="0.25" height="0.25"/><rect width="8" height="8" fill="url(#p)"/></svg>"##,
    );
    assert_pixel(&image, 0, 0, [0, 0, 255, 255]);
    assert_pixel(&image, 7, 7, [0, 0, 255, 255]);
}

#[test]
fn recursive_patterns_do_not_loop() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><pattern id="a" patternUnits="userSpaceOnUse" width="4" height="4"><rect width="4" height="4" fill="url(#b)"/></pattern><pattern id="b" patternUnits="userSpaceOnUse" width="4" height="4"><rect width="2" height="2" fill="url(#a)" stroke="green"/></pattern><rect width="8" height="8" fill="url(#a)"/><rect width="8" height="8" fill="url(#a)" stroke="url(#a)"/></svg>"#,
    );
    assert_eq!((image.width(), image.height()), (8, 8));
}

const MARKER_DEFS: &str = r#"<marker id="m" markerWidth="4" markerHeight="4" refX="2" refY="2" markerUnits="userSpaceOnUse" orient="auto"><rect width="4" height="2" fill="red"/></marker>"#;

#[test]
fn markers_follow_the_path_direction() {
    let image = render(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">{MARKER_DEFS}<path d="M 4 10 L 16 10" stroke="none" fill="none" marker-start="url(#m)" marker-end="url(#m)"/></svg>"#
    ));
    assert_pixel(&image, 4, 9, [255, 0, 0, 255]);
    assert_pixel(&image, 4, 11, [0, 0, 0, 0]);
    assert_pixel(&image, 15, 9, [255, 0, 0, 255]);
    assert_pixel(&image, 10, 9, [0, 0, 0, 0]);
    let turned = render(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">{MARKER_DEFS}<path d="M 10 4 L 10 16" stroke="none" fill="none" marker-start="url(#m)"/></svg>"#
    ));
    assert_pixel(&turned, 10, 4, [255, 0, 0, 255]);
    assert_pixel(&turned, 11, 4, [255, 0, 0, 255]);
    assert_pixel(&turned, 8, 4, [0, 0, 0, 0]);
}

#[test]
fn marker_mid_skips_the_curves_an_arc_is_split_into() {
    let arc = render(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">{MARKER_DEFS}<path d="M 2 10 A 8 8 0 0 1 18 10" fill="none" marker-mid="url(#m)" marker-end="url(#m)"/></svg>"#
    ));
    assert_pixel(&arc, 10, 1, [0, 0, 0, 0]);
    let polyline = render(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">{MARKER_DEFS}<path d="M 2 10 A 8 8 0 0 1 10 2 L 18 10" fill="none" marker-mid="url(#m)"/></svg>"#
    ));
    assert_pixel(&polyline, 10, 1, [255, 0, 0, 255]);
}

#[test]
fn markers_only_on_set_properties_and_recursion_is_cut() {
    let none = render(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">{MARKER_DEFS}<path d="M 4 10 L 16 10" marker="url(#m)"/></svg>"#
    ));
    assert_pixel(&none, 4, 9, [0, 0, 0, 0]);
    let css = render(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><style>path {{ marker: url(#m) }}</style>{MARKER_DEFS}<path d="M 4 10 L 16 10" fill="none"/></svg>"#
    ));
    assert_pixel(&css, 4, 9, [255, 0, 0, 255]);
    let recursive = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><marker id="r" markerWidth="4" markerHeight="4" markerUnits="userSpaceOnUse"><path d="M 0 1 L 4 1" stroke="blue" marker-start="url(#r)" marker-mid="url(#r)" marker-end="url(#r)"/></marker><path d="M 4 10 L 16 10 L 16 16" marker-start="url(#r)"/></svg>"#,
    );
    assert_eq!((recursive.width(), recursive.height()), (20, 20));
}

#[test]
fn linear_rgb_interpolation_is_lighter_at_the_middle() {
    let gradient = |interpolation: &str| {
        render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="101" height="1"><linearGradient id="g" color-interpolation="{interpolation}"><stop offset="0" stop-color="black"/><stop offset="1" stop-color="white"/></linearGradient><rect width="101" height="1" fill="url(#g)"/></svg>"#
        ))
    };
    let srgb = pixel(&gradient("sRGB"), 50, 0)[0];
    let linear = pixel(&gradient("linearRGB"), 50, 0)[0];
    assert!((i32::from(srgb) - 127).abs() <= 2, "{srgb}");
    assert!((i32::from(linear) - 188).abs() <= 4, "{linear}");
}

#[test]
fn attribute_grammar_colours_lengths_and_transforms() {
    let fill = |paint: &str| {
        pixel(
            &render(&format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="{paint}"/></svg>"#
            )),
            0,
            0,
        )
    };
    assert_eq!(fill("ReD"), [255, 0, 0, 255]);
    assert_eq!(fill("#0f08"), [0, 255, 0, 136]);
    assert_eq!(fill("rgb(0, 0, 255)"), [0, 0, 255, 255]);
    assert_eq!(fill("rgb(100%, 0%, 0%)"), [255, 0, 0, 255]);
    assert_eq!(fill("hsl(120, 100%, 50%)"), [0, 255, 0, 255]);
    assert_eq!(fill("url(#missing) #123456"), [0x12, 0x34, 0x56, 255]);
    assert_eq!(fill("transparent")[3], 0);
    assert_eq!(
        fill("nonsense")[3],
        255,
        "an invalid paint keeps the inherited black fill"
    );
    let moved = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="2" height="2" transform="translate(3,4) rotate(90 1 1) scale(1) skewX(0)"/></svg>"#,
    );
    assert_eq!(pixel(&moved, 4, 5)[3], 255);
    assert_eq!(pixel(&moved, 0, 0)[3], 0);
    let sized = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1in" height="12pt" viewBox="0 0 1 1" preserveAspectRatio="xMinYMin slice"/>"#,
    );
    assert_eq!((sized.width(), sized.height()), (96, 16));
}

#[test]
fn context_paint_reaches_use_and_marker_content() {
    let used = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><defs><rect id="r" x="2" y="2" width="16" height="16" fill="context-stroke" stroke="context-fill" stroke-width="2"/></defs><use href="&#35;r" fill="blue" stroke="rgb(255,0,0)"/></svg>"#,
    );
    assert_pixel(&used, 10, 10, [255, 0, 0, 255]);
    assert_pixel(&used, 2, 10, [0, 0, 255, 255]);
    let marked = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><marker id="m" markerWidth="8" markerHeight="8" refX="4" refY="4" markerUnits="userSpaceOnUse"><rect width="8" height="8" fill="context-fill"/></marker><path d="M 10 10 L 12 10" stroke="none" fill="lime" marker-start="url(#m)"/></svg>"#,
    );
    assert_pixel(&marked, 8, 8, [0, 255, 0, 255]);
    let none = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="context-fill"/></svg>"#,
    );
    assert_pixel(&none, 2, 2, [0, 0, 0, 0]);
}

#[test]
fn smooth_cubic_after_arc_starts_at_the_current_point() {
    let with_arc = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><path d="M2 2 A8 8 0 0 1 10 10 S2 18 2 18 z" fill="red"/></svg>"#,
    );
    let with_line = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><path d="M2 2 A8 8 0 0 1 10 10 C10 10 2 18 2 18 z" fill="red"/></svg>"#,
    );
    assert_eq!(with_arc.pixels(), with_line.pixels());
}

#[test]
fn document_without_namespace_is_rendered() {
    let image = render(r#"<svg width="4" height="4"><rect width="4" height="4" fill="red"/></svg>"#);
    assert_pixel(&image, 1, 1, RED);
}

#[test]
fn fractional_size_is_not_stretched() {
    let image = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4.5" height="2"><rect width="2" height="2" fill="red"/></svg>"#,
    );
    assert_eq!((image.width(), image.height()), (5, 2));
    assert_pixel(&image, 1, 1, RED);
    assert_pixel(&image, 2, 1, CLEAR);
}

#[test]
fn text_on_a_path_of_astronomical_length_does_not_panic() {
    let image = render(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 200 200"><path id="p" d="M 160 100 A 60 60 0 0 1 100 160 60 60 0 0 1 40 101111111111111111111111110 60 60 0 0 1 100 40"/><text font-size="24"><textPath xlink:href="#p">Some very long text</textPath></text></svg>"##,
    );
    assert_eq!((image.width(), image.height()), (200, 200));
}

#[test]
fn non_scaling_stroke_keeps_its_width_in_pixels() {
    let line = |effect: &str| {
        render(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><g transform="scale(4)"><path d="M0 5 H10" stroke="red" stroke-width="2" {effect}/></g></svg>"#
        ))
    };
    let scaled = line("");
    assert_pixel(&scaled, 5, 16, RED);
    assert_pixel(&scaled, 5, 23, RED);
    let fixed = line(r#"vector-effect="non-scaling-stroke""#);
    assert_pixel(&fixed, 5, 20, RED);
    assert_pixel(&fixed, 5, 16, CLEAR);
    assert_pixel(&fixed, 5, 23, CLEAR);
}

#[cfg(feature = "bmp")]
fn red_bmp() -> Vec<u8> {
    const SIZE: u32 = 2;
    const ROW_BYTES: u32 = 8;
    let data_len = SIZE * ROW_BYTES;
    let mut bmp = b"BM".to_vec();
    for v in [54 + data_len, 0, 54, 40, SIZE, SIZE] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend(1u16.to_le_bytes());
    bmp.extend(24u16.to_le_bytes());
    for v in [0, data_len, 2835, 2835, 0, 0] {
        bmp.extend(u32::to_le_bytes(v));
    }
    for _ in 0..SIZE {
        bmp.extend([0, 0, 255, 0, 0, 255, 0, 0]);
    }
    bmp
}

#[cfg(feature = "bmp")]
#[test]
fn image_files_are_read_from_the_base_directory_only() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/svg_base_dir");
    let inner = root.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("red one.bmp"), red_bmp()).unwrap();
    std::fs::write(root.join("outside.bmp"), red_bmp()).unwrap();
    let svg = |href: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image href="{href}" width="4" height="4"/></svg>"#
        )
    };
    let decode = |href: &str, dir: Option<&std::path::Path>| {
        let svg = svg(href);
        let decoder = Decode::new(svg.as_bytes());
        match dir {
            Some(dir) => decoder.svg_base_dir(dir).run().unwrap(),
            None => decoder.run().unwrap(),
        }
    };
    assert_pixel(&decode("red%20one.bmp", Some(&inner)), 2, 2, RED);
    assert_pixel(&decode("red%20one.bmp", None), 2, 2, CLEAR);
    assert_pixel(&decode("../outside.bmp", Some(&inner)), 2, 2, CLEAR);
    assert_pixel(
        &decode(&root.join("outside.bmp").display().to_string(), Some(&inner)),
        2,
        2,
        CLEAR,
    );
}

#[test]
fn dpi_and_default_font_size() {
    let svg =
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1in" height="1em"><rect width="1in" height="1em"/></svg>"#;
    let default = Decode::new(svg.as_bytes()).run().unwrap();
    assert_eq!((default.width(), default.height()), (96, 12));
    let custom = Decode::new(svg.as_bytes())
        .svg_dpi(48.0)
        .svg_font_size(20.0)
        .run()
        .unwrap();
    assert_eq!((custom.width(), custom.height()), (48, 20));
    let ignored = Decode::new(svg.as_bytes())
        .svg_dpi(-1.0)
        .svg_font_size(f64::NAN)
        .run()
        .unwrap();
    assert_eq!((ignored.width(), ignored.height()), (96, 12));
}

#[test]
fn transform_box_moves_the_origin_to_the_element_box() {
    let svg = |attrs: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="10" fill="red" transform="rotate(90)" transform-origin="50% 50%" {attrs}/></svg>"#
        )
    };
    let view = render(&svg(""));
    assert_pixel(&view, 17, 5, RED);
    assert_pixel(&view, 2, 5, CLEAR);
    let fill = render(&svg(r#"transform-box="fill-box""#));
    assert_pixel(&fill, 10, 12, RED);
    assert_pixel(&fill, 10, 2, RED);
    assert_pixel(&fill, 2, 12, CLEAR);
    assert_pixel(&fill, 17, 5, CLEAR);
}

#[test]
fn transform_box_applies_to_clip_path_elements() {
    let svg = |attrs: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><clipPath id="c" transform="rotate(90)" transform-origin="50% 50%" {attrs}><rect width="20" height="10"/></clipPath><rect width="20" height="20" fill="red" clip-path="url(#c)"/></svg>"#
        )
    };
    let view = render(&svg(""));
    assert_pixel(&view, 17, 5, RED);
    assert_pixel(&view, 2, 5, CLEAR);
    let fill = render(&svg(r#"transform-box="fill-box""#));
    assert_pixel(&fill, 10, 12, RED);
    assert_pixel(&fill, 2, 12, CLEAR);
    assert_pixel(&fill, 17, 5, CLEAR);
}

#[test]
fn transform_box_applies_to_the_root_element() {
    let svg = |attrs: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" transform="rotate(90)" transform-origin="50% 50%" {attrs}><rect width="20" height="10" fill="red"/></svg>"#
        )
    };
    let view = render(&svg(""));
    assert_pixel(&view, 17, 5, RED);
    assert_pixel(&view, 2, 5, CLEAR);
    let fill = render(&svg(r#"transform-box="fill-box""#));
    assert_pixel(&fill, 10, 12, RED);
    assert_pixel(&fill, 10, 2, RED);
    assert_pixel(&fill, 2, 12, CLEAR);
    assert_pixel(&fill, 17, 5, CLEAR);
}

#[test]
fn filter_url_to_nothing_draws_the_element_unfiltered() {
    let image = render(
        r#"<svg viewBox="0 0 20 20" xmlns="http://www.w3.org/2000/svg"><rect width="20" height="20" fill="red" filter="url(#missing)"/></svg>"#,
    );
    assert_pixel(&image, 10, 10, RED);
}

#[test]
fn markers_are_not_part_of_the_filter_region() {
    let image = render(
        r#"<svg viewBox="0 0 100 100" xmlns="http://www.w3.org/2000/svg">
<marker id="m" markerUnits="userSpaceOnUse" markerWidth="40" markerHeight="40" refX="40" refY="40" overflow="visible"><rect width="40" height="40"/></marker>
<filter id="f"><feFlood flood-color="red"/></filter>
<path d="M 40 40 L 60 40 L 60 60 L 40 60 Z" fill="none" marker-start="url(#m)" filter="url(#f)"/></svg>"#,
    );
    assert_pixel(&image, 50, 50, RED);
    assert_pixel(&image, 20, 20, CLEAR);
}

#[test]
fn hidden_element_does_not_close_a_marker_cycle() {
    let image = render(
        r#"<svg viewBox="0 0 100 100" xmlns="http://www.w3.org/2000/svg">
<marker id="a" refX="10" refY="10" markerUnits="userSpaceOnUse" overflow="visible"><circle cx="10" cy="10" r="15" fill="red"/><path d="M 0 0 L 10 10" display="none" marker-start="url(#b)"/></marker>
<marker id="b" refX="20" refY="20" markerUnits="userSpaceOnUse" overflow="visible"><path d="M 0 20 L 40 20" stroke="black" marker-start="url(#a)"/></marker>
<path d="M 20 50 L 80 50" stroke="black" marker-start="url(#b)"/></svg>"#,
    );
    assert_pixel(&image, 5, 40, RED);
}

#[test]
fn mask_mode_is_css_only_and_takes_the_first_item() {
    let svg = |extra: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <mask id="m"><rect width="10" height="10" fill="black"/></mask>
            <rect width="10" height="10" fill="green" mask="url(#m)" {extra}/></svg>"#
        )
    };
    assert_pixel(&render(&svg("style=\"mask-mode:alpha, luminance\"")), 5, 5, GREEN);
    assert_pixel(&render(&svg("style=\"mask-mode:match-source\"")), 5, 5, [0, 0, 0, 0]);
    assert_pixel(&render(&svg("style=\"mask-mode:alpha, bogus\"")), 5, 5, [0, 0, 0, 0]);
    assert_pixel(&render(&svg("mask-mode=\"alpha\"")), 5, 5, [0, 0, 0, 0]);
}

#[test]
fn a_shape_without_paint_counts_for_the_bounding_box() {
    let filtered = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="red"/></filter><rect x="10" y="10" width="20" height="20" fill="none" filter="url(#f)"/></svg>"#,
    );
    assert_pixel(&filtered, 20, 20, RED);
    assert_pixel(&filtered, 5, 20, CLEAR);
    let clipped = render(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><clipPath id="c" clipPathUnits="objectBoundingBox"><rect width="0.5" height="1"/></clipPath><g clip-path="url(#c)"><rect width="10" height="40" fill="red"/><rect width="40" height="40" fill="none"/></g></svg>"#,
    );
    assert_pixel(&clipped, 8, 20, RED);
    let tree = Decode::new(br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path id="frame" d="M0 0h24v24H0z" fill="none"/><path d="M4 4h8v8H4z"/></svg>"#)
        .svg_tree()
        .unwrap();
    let drawn = tree.drawing_box().unwrap();
    assert_eq!((drawn.x, drawn.y, drawn.width, drawn.height), (4.0, 4.0, 8.0, 8.0));
    assert!(tree.elements().is_empty());
}

#[test]
fn effects_of_a_use_move_with_its_position() {
    let image = render(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><clipPath id="c"><rect width="10" height="10"/></clipPath><mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="10" height="10"><rect width="40" height="40" fill="white"/></mask><rect id="r" width="20" height="20" fill="red"/><use href="#r" x="20" y="0" clip-path="url(#c)"/><use href="#r" x="0" y="20" mask="url(#m)"/></svg>"##,
    );
    assert_pixel(&image, 25, 5, RED);
    assert_pixel(&image, 35, 5, CLEAR);
    assert_pixel(&image, 5, 25, RED);
    assert_pixel(&image, 5, 35, CLEAR);
}
