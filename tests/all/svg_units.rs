//! Lengths of CSS that need the place they are used in (`calc()` over several units, `rem`, `vw`) and what is built from them: every case is drawn a second time with the numbers worked out by hand from the CSS specifications.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used)]

use imagia::Decode;

/// A 200x100 picture; percentages refer to the view box of 100x50.
fn document(css: &str, body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 100 50" font-size="10"><style>{css}</style>{body}</svg>"#
    )
}

fn assert_same(case: &str, wanted: &str) {
    assert_same_at(case, wanted, None);
}

fn assert_same_at(case: &str, wanted: &str, time: Option<f64>) {
    let draw = |svg: &str| {
        let mut decode = Decode::new(svg.as_bytes());
        if let Some(time) = time {
            decode = decode.svg_time(time);
        }
        decode.run().unwrap()
    };
    let (image, expected) = (draw(case), draw(wanted));
    let empty = draw(&document("", ""));
    assert_ne!(expected.pixels(), empty.pixels(), "nothing is drawn: {wanted}");
    assert!(
        image.pixels() == expected.pixels(),
        "{case}\nis not drawn like\n{wanted}"
    );
}

#[test]
fn lengths_with_several_units() {
    let rect = |width: &str| {
        document(
            "",
            &format!(r#"<g font-size="4"><rect style="width:{width}" height="20"/></g>"#),
        )
    };
    // view box 100 wide, picture 200x100, root font size 10, font size 4
    for (width, wanted) in [
        ("calc(50% - 10px)", "40"),
        ("calc(100% - 2em)", "92"),
        ("calc((100% - 1rem) / 3)", "30"),
        ("max(10%, 12px)", "12"),
        ("min(10%, 12px)", "10"),
        ("clamp(1em, 50%, 3rem)", "30"),
        ("calc(-1 * (2px - 10%))", "8"),
        ("3rem", "30"),
        ("10vw", "20"),
        ("10vh", "10"),
        ("10vmin", "10"),
        ("10vmax", "20"),
        ("calc(5vw + 5vh)", "15"),
        ("40Q", "37.79527559"),
        ("5ch", "10"),
    ] {
        assert_same(&rect(width), &rect(wanted));
    }
}

#[test]
fn root_units_inside_the_root_element() {
    let svg = |size: &str, attributes: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" {size} {attributes}><rect width="1em" height="1rem"/></svg>"#
        )
    };
    let size = r#"width="80" height="40""#;
    // the rem of the root's own font size is the initial size, 12 in this library
    assert_same(&svg(size, r#"font-size="2rem""#), &svg(size, r#"font-size="24""#));
    assert_same(&svg(size, r#"font-size="25vw""#), &svg(size, r#"font-size="20""#));
    assert_same(
        &svg(
            r#"viewBox="0 0 80 40" width="calc(100% - 20px)" height="2rem""#,
            r#"font-size="10""#,
        ),
        &svg(r#"viewBox="0 0 80 40" width="60" height="20""#, r#"font-size="10""#),
    );
}

#[test]
fn lengths_of_strokes_and_text() {
    let line = |style: &str| {
        document(
            "",
            &format!(r#"<path d="M0 25H100" stroke="red" style="stroke-width:5;{style}"/>"#),
        )
    };
    let diagonal = (f64::midpoint(100.0 * 100.0, 50.0 * 50.0)).sqrt();
    assert_same(
        &line("stroke-width: calc(10% - 1px)"),
        &line(&format!("stroke-width: {}", diagonal / 10.0 - 1.0)),
    );
    assert_same(
        &line("stroke-dasharray: calc(1rem - 2px), 1em calc(1em / 2)"),
        &line("stroke-dasharray: 8 10 5"),
    );
    // percentages of a font size are of the parent's font size
    let nested = |size: &str| {
        document(
            "",
            &format!(r#"<g font-size="8"><g style="font-size:{size}"><rect width="2em" height="9"/></g></g>"#),
        )
    };
    assert_same(&nested("calc(100% + 2px)"), &nested("10"));
    assert_same(&nested("calc(1rem + 1em)"), &nested("18"));
}

#[test]
fn lengths_in_filter_functions() {
    let rect = |filter: &str| {
        document(
            "",
            &format!(r#"<rect x="20" y="10" width="20" height="10" style="filter:{filter}"/>"#),
        )
    };
    assert_same(&rect("blur(calc(0.1em + 1px))"), &rect("blur(2px)"));
    assert_same(
        &rect("drop-shadow(red 1vw calc(1em - 5px) 0.1rem)"),
        &rect("drop-shadow(red 2px 5px 1px)"),
    );
}

#[test]
fn transforms_with_percentages_and_units() {
    let rect = |style: &str| {
        document(
            "",
            &format!(r#"<rect x="20" y="10" width="20" height="10" style="{style}"/>"#),
        )
    };
    for (style, wanted) in [
        ("transform: translate(10%, 20%)", "transform: translate(10px, 10px)"),
        (
            "transform: translate(calc(10% - 1em), 1rem)",
            "transform: translate(0, 10px)",
        ),
        (
            "transform: translateY(-10%) scale(50%)",
            "transform: translate(0, -5px) scale(0.5)",
        ),
        ("translate: 10% calc(1em + 1px)", "transform: translate(10px, 11px)"),
        ("translate: 10px 5px 7px", "transform: translate(10px, 5px)"),
        ("rotate: z 30deg", "transform: rotate(30deg)"),
        ("rotate: 0 0 -1 30deg", "transform: rotate(-30deg)"),
        ("rotate: calc(2 * 15deg)", "transform: rotate(30deg)"),
        ("scale: 150% 50%", "transform: scale(1.5, 0.5)"),
        (
            "transform-box: fill-box; transform: translate(100%, -100%)",
            "transform: translate(20px, -10px)",
        ),
        (
            "transform: rotate(90deg); transform-origin: calc(20% + 10px) calc(50% - 10px)",
            "transform: translate(30px, 15px) rotate(90deg) translate(-30px, -15px)",
        ),
        // without an origin the corner of the box is the fixed point
        (
            "transform-box: fill-box; transform: rotate(45deg)",
            "transform: translate(20px, 10px) rotate(45deg) translate(-20px, -10px)",
        ),
    ] {
        assert_same(&rect(style), &rect(wanted));
    }
    // a rotation about an axis in the plane is not one of the plane
    assert_same(&rect("rotate: x 45deg"), &rect(""));
}

#[test]
fn css_shapes_of_clip_paths() {
    // the box is 80x40 at (10, 5)
    let clipped = |shape: &str| {
        document(
            "",
            &format!(r#"<rect x="10" y="5" width="80" height="40" style="clip-path:{shape}"/>"#),
        )
    };
    for (shape, wanted) in [
        ("circle(10px at right 20px bottom 25%)", "circle(10px at 60px 30px)"),
        ("circle(10px at bottom 10px left 10%)", "circle(10px at 8px 30px)"),
        (
            "circle(calc(5px + 1rem) at calc(50% + 4px) 50%)",
            "circle(15px at 44px 20px)",
        ),
        ("fill-box circle(10px)", "circle(10px) fill-box"),
        ("inset(10% calc(10% + 2px))", "inset(4px 10px)"),
        ("rect(5px 60px 90% 10px)", "inset(5px 20px 4px 10px)"),
        ("rect(auto 60px auto 10px round 4px)", "inset(0 20px 0 10px round 4px)"),
        ("inset(4px round 5px 6px/3px)", "inset(4px round 5px 6px / 3px 3px)"),
        ("xywh(10px 25% 50% 20px)", "inset(10px 30px 10px 10px)"),
        (
            "polygon(0 0, min(50%, 30px) 0, 100% calc(100% - 4px))",
            "polygon(0 0, 30px 0, 80px 36px)",
        ),
    ] {
        assert_same(&clipped(shape), &clipped(wanted));
    }
    // the vertical radii are a percentage of the box, not of the inset rectangle; compared with the shape element
    assert_same(
        &document(
            "",
            r#"<rect width="100" height="50" style="clip-path:inset(5px 10px round 20px / 40%)"/>"#,
        ),
        &document(
            "",
            r#"<clipPath id="c"><rect x="10" y="5" width="80" height="40" rx="20" ry="20"/></clipPath><rect width="100" height="50" clip-path="url(#c)"/>"#,
        ),
    );
}

#[test]
fn an_empty_shape_clips_everything_and_a_bad_one_nothing() {
    let painted = |shape: &str| {
        let svg = document(
            "",
            &format!(r#"<rect width="100" height="50" fill="red" style="clip-path:{shape}"/>"#),
        );
        let image = Decode::new(svg.as_bytes()).run().unwrap();
        let imagia::Pixels::U8(data) = image.pixels() else {
            panic!("not 8-bit")
        };
        data.as_chunks::<4>().0.iter().filter(|p| p[3] != 0).count()
    };
    for empty in ["inset(60%)", "circle(0)", "xywh(0 0 0 10px)", "rect(20px 10px 10px 0)"] {
        assert_eq!(painted(empty), 0, "{empty}");
    }
    for invalid in [
        "circle(-1px)",
        "xywh(0 0 -1px 10px)",
        "rect(1px 2px)",
        "circle(5px at left top 3px)",
    ] {
        assert_eq!(painted(invalid), 200 * 100, "{invalid}");
    }
}

#[test]
fn animations_between_units() {
    let at = Some(0.25);
    let animated = |keyframes: &str, extra: &str| {
        document(
            &format!("@keyframes k {{ {keyframes} }} rect {{ animation: k 1s linear {extra} }}"),
            r#"<rect x="20" y="10" width="20" height="10"/>"#,
        )
    };
    let still = |style: &str| {
        document(
            "",
            &format!(r#"<rect x="20" y="10" width="20" height="10" style="{style}"/>"#),
        )
    };
    for (keyframes, wanted) in [
        (
            "from { transform: translate(40%) } to { transform: translate(20px, 1em) }",
            "transform: translate(35px, 2.5px)",
        ),
        (
            "from { transform: translateX(-20%) } to { transform: none }",
            "transform: translate(-15px)",
        ),
        (
            "from { translate: calc(10% + 2px) } to { translate: 0 }",
            "transform: translate(9px)",
        ),
        ("from { width: 40% } to { width: 20px }", "width: 35px"),
        ("from { width: 2em } to { width: calc(10% + 2em) }", "width: 22.5px"),
    ] {
        assert_same_at(&animated(keyframes, ""), &still(wanted), at);
    }
    let staggered = "from { width: 0 } to { width: 80px }";
    assert_same_at(&animated(staggered, "calc(-1 * 0.25s)"), &still("width: 40px"), at);
    let smil = document(
        "",
        r#"<rect y="10" width="1em" height="10"><animate attributeName="width" from="40%" to="20px" dur="1s"/></rect>"#,
    );
    let wanted = document("", r#"<rect y="10" width="35" height="10"/>"#);
    assert_same_at(&smil, &wanted, at);
}
