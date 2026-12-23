//! Ends, joins and dashes of SVG strokes at the edges of their definition.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used)]

use imagia::{Decode, Image, Pixels};

const OPAQUE: u8 = 255;
/// Curves are drawn within a tenth of a pixel.
const FLATNESS_ALPHA: u8 = 26;

fn stroked(d: &str, attributes: &str) -> Image {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="20"><path d="{d}" fill="none" stroke="black" stroke-width="10" {attributes}/></svg>"#
    );
    Decode::new(svg.as_bytes()).run().unwrap()
}

fn alpha(image: &Image, x: u32, y: u32) -> u8 {
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    data[((y * image.width() + x) * 4 + 3) as usize]
}

#[test]
fn a_round_join_covers_the_outside_of_a_turn_straight_back() {
    for d in ["M20 10H40H20", "M20 10H40Z", "M20 10V10H40V10H20"] {
        let image = stroked(d, r#"stroke-linejoin="round""#);
        assert_eq!(alpha(&image, 42, 10), OPAQUE, "{d}");
        assert_eq!(alpha(&image, 46, 10), 0, "{d}");
    }
    let closed = stroked("M20 10H40Z", r#"stroke-linejoin="round""#);
    assert_eq!(alpha(&closed, 17, 10), OPAQUE);
    let bevel = stroked("M20 10H40H20", r#"stroke-linejoin="bevel""#);
    assert_eq!(alpha(&bevel, 42, 10), 0);
}

#[test]
fn a_move_without_a_line_is_not_a_dot() {
    let image = stroked("M10 10H20M45 10", r#"stroke-linecap="round""#);
    assert_eq!(alpha(&image, 15, 10), OPAQUE);
    assert_eq!(alpha(&image, 45, 10), 0);
    for d in ["M45 10H45", "M45 10Z"] {
        assert_eq!(alpha(&stroked(d, r#"stroke-linecap="round""#), 45, 10), OPAQUE, "{d}");
    }
}

#[test]
fn no_dash_starts_where_the_line_ends() {
    let dots = stroked("M10 10H50", r#"stroke-linecap="round" stroke-dasharray="0 20""#);
    assert_eq!(alpha(&dots, 10, 10), OPAQUE);
    assert_eq!(alpha(&dots, 30, 10), OPAQUE);
    assert_eq!(alpha(&dots, 50, 10), 0);
    let squares = stroked("M5 10H45", r#"stroke-linecap="square" stroke-dasharray="4 16""#);
    assert_eq!(alpha(&squares, 27, 10), OPAQUE);
    assert_eq!(alpha(&squares, 47, 10), 0);
}

#[test]
fn a_dot_does_not_cut_a_hole_into_the_line_it_touches() {
    let image = stroked("M20 10ZH40", r#"stroke-linecap="round""#);
    for x in [16, 20, 23, 35] {
        assert_eq!(alpha(&image, x, 10), OPAQUE, "{x}");
    }
}

#[test]
fn a_stroke_wider_than_the_shape_leaves_no_hole() {
    // the inner offsets of a triangle whose incircle is smaller than half the stroke width turn around
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><polygon points="7,83 47.3,70 32,54.8" fill="none" stroke="black" stroke-width="19" stroke-linejoin="bevel"/></svg>"#;
    let image = Decode::new(svg.as_bytes()).run().unwrap();
    for (x, y) in [(30, 68), (32, 69), (34, 66), (28, 71)] {
        assert_eq!(alpha(&image, x, y), OPAQUE, "({x},{y})");
    }
}

#[test]
fn a_sharply_curved_stroke_has_no_spikes() {
    // no point of the outline is further than half the stroke width from the ellipse
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="80"><ellipse cx="28" cy="40" rx="1" ry="18" fill="none" stroke="black" stroke-width="20" stroke-miterlimit="10"/></svg>"#;
    let image = Decode::new(svg.as_bytes()).run().unwrap();
    assert_eq!(alpha(&image, 28, 13), OPAQUE);
    assert!(alpha(&image, 28, 11) < FLATNESS_ALPHA);
    assert!(alpha(&image, 28, 68) < FLATNESS_ALPHA);
}

#[test]
fn caps_and_joins_are_square_to_the_ends_of_a_curve() {
    // starts straight to the right and ends straight down, so both caps lie on the pixel grid
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><path d="M10 25C40 25 55 40 55 70" fill="none" stroke="black" stroke-width="40"/></svg>"#;
    let image = Decode::new(svg.as_bytes()).run().unwrap();
    for (x, y) in [(10, 6), (10, 43), (36, 69), (73, 69)] {
        assert!(
            alpha(&image, x, y) > OPAQUE - FLATNESS_ALPHA,
            "({x},{y}) {}",
            alpha(&image, x, y)
        );
    }
    for (x, y) in [(9, 6), (9, 43), (36, 70), (73, 70)] {
        assert!(
            alpha(&image, x, y) < FLATNESS_ALPHA,
            "({x},{y}) {}",
            alpha(&image, x, y)
        );
    }
}
