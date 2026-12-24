//! Style sheets of SVG documents: error recovery, the cascade and selectors, checked by the colour of a painted square.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used, clippy::literal_string_with_formatting_args)]

use std::{
    fmt::Write,
    time::{Duration, Instant},
};

use imagia::{Decode, Pixels};

const RED: [u8; 4] = [255, 0, 0, 255];
const LIME: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
/// Far above what the slowest build needs for the hostile documents, far below what exponential work takes.
const HOSTILE_LIMIT: Duration = Duration::from_secs(20);

fn first_pixel(svg: &str) -> [u8; 4] {
    let image = Decode::new(svg.as_bytes()).run().unwrap();
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    [data[0], data[1], data[2], data[3]]
}

/// The colour of `<rect id="r" class="a b" {attributes}/>` in a document with the style sheet `css`.
fn painted(css: &str, attributes: &str) -> [u8; 4] {
    first_pixel(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style><![CDATA[{css}]]></style><g><rect id="r" class="a b" width="2" height="2" {attributes}/></g></svg>"#
    ))
}

#[test]
fn a_bad_declaration_does_not_drop_the_following_ones() {
    assert_eq!(painted("rect { font: 12px/1.5 Arial; fill: red }", ""), RED);
    assert_eq!(painted("rect { aspect-ratio: 1 / 2; fill: red }", ""), RED);
    assert_eq!(
        painted(
            "rect { filter: progid:Microsoft.gradient(a='#1', b='#2'); fill: red }",
            ""
        ),
        RED
    );
    assert_eq!(painted("rect { nonsense; fill: red }", ""), RED);
    assert_eq!(painted("rect { @foo; fill: red } rect { stroke: none }", ""), RED);
    assert_eq!(
        painted("rect { fill: lime; &:hover { fill: lime; } fill: red }", ""),
        RED
    );
    assert_eq!(painted("rect { fill: ; } rect { fill: red }", ""), RED);
    assert_eq!(painted("rect { a:\"x;}\" / b; fill: red }", ""), RED);
    assert_eq!(painted("", r#"style="font:12px/1.5 Arial;fill:red""#), RED);
    assert_eq!(painted("", r#"style="nonsense;fill:red""#), RED);
}

#[test]
fn a_bad_declaration_in_keyframes_ends_with_its_frame() {
    assert_eq!(painted("@keyframes k{0%{bad}}rect{fill:red}", ""), RED);
}

#[test]
fn braces_and_at_rules_in_comments_and_strings_are_text() {
    assert_eq!(painted("/* @media print { */ rect { fill: red } /* } */", ""), RED);
    assert_eq!(
        painted("@media print { /* } */ rect { fill: lime } } #r { fill: red }", ""),
        RED
    );
    assert_eq!(
        painted("@media print { a { b: \"}\" } rect { fill: lime } }", ""),
        BLACK
    );
    assert_eq!(
        painted("rect { fill: red } /* @media screen { rect { fill: lime } } */", ""),
        RED
    );
}

#[test]
fn media_queries_apply_not_and_reduced_motion() {
    assert_eq!(painted("@media not print { rect { fill: red } }", ""), RED);
    assert_eq!(painted("@media not all { rect { fill: red } }", ""), BLACK);
    assert_eq!(
        painted(
            "@media not screen and (prefers-color-scheme: dark) { rect { fill: red } }",
            ""
        ),
        RED
    );
    assert_eq!(
        painted(
            "@media (prefers-reduced-motion: no-preference) { rect { fill: red } }",
            ""
        ),
        RED
    );
    assert_eq!(
        painted("@media (prefers-reduced-motion: reduce) { rect { fill: red } }", ""),
        BLACK
    );
}

#[test]
fn a_style_element_can_be_for_another_medium() {
    let sheets = |media: &str| {
        first_pixel(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style media="{media}">rect {{ fill: red }}</style><rect width="2" height="2"/></svg>"#
        ))
    };
    assert_eq!(sheets("print"), BLACK);
    assert_eq!(sheets("screen"), RED);
    assert_eq!(sheets(""), RED);
}

#[test]
fn important_declarations_of_the_style_attribute_win() {
    assert_eq!(painted("rect { fill: red !important }", r#"style="fill:lime""#), RED);
    assert_eq!(
        painted("rect { fill: red !important }", r#"style="fill:lime !important""#),
        LIME
    );
    assert_eq!(painted("rect { fill: red !IMPORTANT }", r#"style="fill:lime""#), RED);
}

#[test]
fn an_attribute_selector_of_the_id_counts_as_an_attribute() {
    assert_eq!(painted(".a.b { fill: lime } [id=r] { fill: red }", ""), LIME);
    assert_eq!(painted(".a.b { fill: lime } #r { fill: red }", ""), RED);
}

#[test]
fn names_may_hold_any_letter_and_escapes() {
    let named = |css: &str, class: &str| {
        first_pixel(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style>{css}</style><rect class="{class}" width="2" height="2"/></svg>"#
        ))
    };
    assert_eq!(named(".é { fill: red }", "é"), RED);
    assert_eq!(named(".tło { fill: red }", "tło"), RED);
    assert_eq!(named(".größe { fill: red }", "größe"), RED);
    assert_eq!(named(r".w-1\/2 { fill: red }", "w-1/2"), RED);
    assert_eq!(named(r".\31 23 { fill: red }", "123"), RED);
    assert_eq!(named(r".a\:b { fill: red }", "a:b"), RED);
}

fn quick(svg: &str, what: &str) {
    let started = Instant::now();
    let _ = Decode::new(svg.as_bytes()).run();
    let took = started.elapsed();
    assert!(took < HOSTILE_LIMIT, "{what} took {took:?}");
}

#[test]
fn chains_of_combinators_take_linear_time() {
    let nested = |css: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style>{css}</style>{}<rect width="2" height="2"/>{}</svg>"#,
            "<g>".repeat(200),
            "</g>".repeat(200)
        )
    };
    quick(
        &nested(&format!("y {}rect {{ fill: red }}", "g ".repeat(12))),
        "descendants",
    );
    let siblings = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style>y ~ {}rect {{ fill: red }}</style>{}<rect width="2" height="2"/></svg>"#,
        "g ~ ".repeat(12),
        "<g/>".repeat(200)
    );
    quick(&siblings, "siblings");
    let mixed = format!(
        "y > {}rect {{ fill: lime }} g g > g g rect {{ fill: red }}",
        "g g > ".repeat(8)
    );
    assert_eq!(first_pixel(&nested(&mixed)), RED);
    quick(&nested(&mixed), "mixed");
}

#[test]
fn custom_properties_do_not_multiply() {
    let mut css = String::from("rect { fill: var(--p0);");
    for level in 0..8 {
        let _ = write!(css, "--p{level}: {};", format!("var(--p{}) ", level + 1).repeat(12));
    }
    css.push_str("--p8: red }");
    let started = Instant::now();
    assert_eq!(painted(&css, ""), BLACK);
    assert!(started.elapsed() < HOSTILE_LIMIT);
    assert_eq!(
        painted("svg { --a: var(--b); --b: blue } rect { fill: var(--a) }", ""),
        BLUE
    );
}

#[test]
fn nested_selector_functions_are_bounded() {
    let deep = format!(
        "rect{}{} {{ fill: lime }}",
        ":not(".repeat(100_000),
        ")".repeat(100_000)
    );
    quick(
        &format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style>{deep}</style><rect width="2" height="2"/></svg>"#
        ),
        "nested :not()",
    );
    assert_eq!(painted("rect:not(:not(:not(.c))) { fill: red }", ""), RED);
    assert_eq!(painted("g:has(rect:nth-child(1)) rect { fill: red }", ""), RED);
}

#[test]
fn deep_documents_do_not_overflow_the_stack() {
    let deep = 100_000;
    for css in ["g:has(y) { fill: red }", "rect { width: 4px }"] {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style>{css}</style><rect width="2" height="2"/>{}{}</svg>"#,
            "<g>".repeat(deep),
            "</g>".repeat(deep)
        );
        let _ = Decode::new(svg.as_bytes()).run();
    }
}

#[test]
fn rules_about_siblings_take_linear_time() {
    let rects = "<rect/>".repeat(60_000);
    for selector in [
        "rect:nth-child(odd)",
        "rect:nth-last-of-type(odd)",
        "rect:nth-child(odd of rect)",
        "circle ~ rect",
        "rect:has(~ circle)",
    ] {
        quick(
            &format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><style>{selector} {{ fill: lime }}</style>{rects}</svg>"#
            ),
            selector,
        );
    }
}
