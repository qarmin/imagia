//! SVG documents that are small but ask a renderer for a lot: time and memory must stay bounded for each.
#![cfg(feature = "svg")]

use std::{fmt::Write as _, time::Instant};

use imagia::{Decode, Error, Format, Limits};

const SVG_OPEN: &str =
    r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="256" height="256">"#;
const DEPTH: usize = 120;
/// Catches runaway work, not slowness: CI runs many tests at once on shared machines with debug assertions.
const MAX_SECONDS: f64 = 60.0;
const LIMITS: Limits = Limits {
    max_side: 2048,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

#[track_caller]
fn bounded(name: &str, body: &str) {
    let svg = format!("{SVG_OPEN}{body}</svg>");
    let (started, cpu_started) = (Instant::now(), thread_cpu_seconds());
    let _ = Decode::new(svg.as_bytes())
        .format(Format::Svg)
        .limits(LIMITS)
        .threads(1)
        .run();
    // CPU time of this thread where the system tells it: a loaded machine stretches the wall clock, not the work
    let seconds = match (cpu_started, thread_cpu_seconds()) {
        (Some(before), Some(after)) => after - before,
        _ => started.elapsed().as_secs_f64(),
    };
    assert!(seconds < MAX_SECONDS, "{name} took {seconds:.1} s");
}

/// User plus system time of the calling thread from `/proc/thread-self/stat` (Linux).
fn thread_cpu_seconds() -> Option<f64> {
    // USER_HZ, which Linux fixes at 100 for every architecture it reports these fields on
    const TICKS_PER_SECOND: f64 = 100.0;
    let stat = std::fs::read_to_string("/proc/thread-self/stat").ok()?;
    // the fields after the parenthesised name start at the third one: utime and stime are the 14th and 15th
    let mut fields = stat.get(stat.rfind(')')? + 2..)?.split_whitespace().skip(11);
    let mut ticks = || fields.next()?.parse::<f64>().ok();
    Some((ticks()? + ticks()?) / TICKS_PER_SECOND)
}

fn repeat(open: &str, inner: &str, close: &str, times: usize) -> String {
    let mut s = String::with_capacity((open.len() + close.len()) * times + inner.len());
    for _ in 0..times {
        s.push_str(open);
    }
    s.push_str(inner);
    for _ in 0..times {
        s.push_str(close);
    }
    s
}

#[test]
fn deep_nesting_of_effects() {
    let rect = r#"<rect width="200" height="200" fill="red"/>"#;
    bounded("too deep", &repeat("<g>", "", "</g>", 900));
    bounded("deep groups", &repeat("<g>", rect, "</g>", DEPTH));
    bounded("deep opacity", &repeat(r#"<g opacity="0.99">"#, rect, "</g>", DEPTH));
    bounded(
        "deep clip",
        &format!(
            r#"<clipPath id="c"><rect width="200" height="200"/></clipPath>{}"#,
            repeat(r#"<g clip-path="url(#c)">"#, rect, "</g>", DEPTH)
        ),
    );
    bounded(
        "deep mask",
        &format!(
            r#"<mask id="m"><rect width="200" height="200" fill="white"/></mask>{}"#,
            repeat(r#"<g mask="url(#m)">"#, rect, "</g>", DEPTH)
        ),
    );
    bounded(
        "deep transforms",
        &repeat(r#"<g transform="scale(1.01) rotate(1)">"#, rect, "</g>", DEPTH),
    );
}

#[test]
fn use_fan_out() {
    let mut body = String::from(r#"<defs><g id="a">"#);
    for i in 0..2000 {
        write!(
            body,
            r#"<rect x="{}" y="{}" width="3" height="3" opacity="0.5"/>"#,
            i % 250,
            i % 200
        )
        .unwrap();
    }
    body.push_str("</g></defs>");
    for i in 0..2000 {
        write!(body, r##"<use xlink:href="#a" x="{}" opacity="0.9"/>"##, i % 7).unwrap();
    }
    bounded("use fan-out", &body);
}

#[test]
fn nested_use_chain_and_cycles() {
    let mut body = String::from(r#"<defs><g id="u0"><rect width="9" height="9"/></g>"#);
    for i in 1..DEPTH {
        write!(body, r##"<g id="u{i}" opacity="0.9"><use href="#u{}"/></g>"##, i - 1).unwrap();
    }
    body.push_str(
        r##"<g id="x"><use href="#y"/></g><g id="y"><use href="#x"/></g></defs><use href="#u119"/><use href="#x"/>"##,
    );
    bounded("use chain", &body);
}

#[test]
fn many_gradients_and_stops() {
    let mut stops = String::new();
    for i in 0..50_000 {
        write!(
            stops,
            r##"<stop offset="{}" stop-color="#{:06x}"/>"##,
            f64::from(i) / 50_000.0,
            i * 97 % 0xff_ffff
        )
        .unwrap();
    }
    bounded(
        "many stops",
        &format!(r#"<linearGradient id="g">{stops}</linearGradient><rect width="256" height="256" fill="url(#g)"/>"#),
    );
    bounded(
        "many stops in linear light",
        &format!(
            r#"<linearGradient id="g" color-interpolation="linearRGB">{stops}</linearGradient><rect width="256" height="256" fill="url(#g)"/>"#
        ),
    );
    let mut body = String::new();
    for i in 0..3000 {
        write!(
            body,
            r#"<radialGradient id="g{i}" gradientTransform="rotate({i})"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></radialGradient><rect x="{}" width="40" height="256" fill="url(#g{i})"/>"#,
            i % 200
        )
        .unwrap();
    }
    bounded("many gradients", &body);
    let mut chain = String::from(r#"<linearGradient id="h0"><stop offset="0" stop-color="red"/></linearGradient>"#);
    for i in 1..2000 {
        write!(chain, r##"<linearGradient id="h{i}" href="#h{}"/>"##, i - 1).unwrap();
    }
    chain.push_str(r##"<linearGradient id="loop" href="#loop2"/><linearGradient id="loop2" href="#loop"/><rect width="9" height="9" fill="url(#h1999)"/><rect width="9" height="9" fill="url(#loop)"/>"##);
    bounded("gradient chains", &chain);
}

#[test]
fn recursive_references() {
    bounded(
        "mask in mask",
        r#"<mask id="a" mask="url(#b)"><rect width="99" height="99" fill="white"/></mask><mask id="b" mask="url(#a)"><rect width="99" height="99" fill="white" mask="url(#a)"/></mask><rect width="99" height="99" mask="url(#a)"/>"#,
    );
    bounded(
        "clip in clip",
        r#"<clipPath id="a" clip-path="url(#b)"><rect width="99" height="99"/></clipPath><clipPath id="b" clip-path="url(#a)"><rect width="99" height="99"/></clipPath><rect width="99" height="99" clip-path="url(#a)"/>"#,
    );
    bounded(
        "paint server self use",
        r##"<linearGradient id="g" href="#g"><stop offset="0" stop-color="red"/></linearGradient><rect width="9" height="9" fill="url(#g)" stroke="url(#g)"/>"##,
    );
}

#[test]
fn heavy_geometry() {
    let mut path = String::from("M0 0");
    for i in 0..200_000 {
        write!(path, "L{} {}", (i * 37) % 256, (i * 91) % 256).unwrap();
    }
    bounded(
        "long path stroked and dashed",
        &format!(
            r#"<path d="{path}" fill="none" stroke="black" stroke-width="3" stroke-dasharray="0.01 0.02" stroke-linejoin="round"/>"#
        ),
    );
    bounded(
        "tiny dashes on a big circle",
        r#"<circle cx="128" cy="128" r="1e6" fill="none" stroke="black" stroke-dasharray="0.001" stroke-width="1e5"/>"#,
    );
    bounded(
        "huge stroke and miter",
        r#"<path d="M0 0 L1e9 1 L0 2" stroke="black" stroke-width="1e9" stroke-miterlimit="1e9" fill="none"/>"#,
    );
    bounded(
        "many arcs",
        &format!(
            r#"<path d="{}" stroke="red" fill="blue"/>"#,
            "M0 0A1e-9 1e9 45 1 1 1e9 1e-9".repeat(20_000)
        ),
    );
}

#[test]
fn pattern_fan_out_and_nesting() {
    let mut body = String::from(
        r#"<pattern id="p" patternUnits="userSpaceOnUse" width="300" height="300" patternTransform="scale(3)"><circle cx="150" cy="150" r="100" fill="red"/></pattern>"#,
    );
    for i in 0..20_000 {
        write!(
            body,
            r#"<rect x="{}" y="{}" width="9" height="9" fill="url(#p)"/>"#,
            i % 250,
            (i / 250) % 250
        )
        .unwrap();
    }
    bounded("one pattern on 20k shapes", &body);
    let mut nested = String::from(
        r#"<pattern id="n0" patternUnits="userSpaceOnUse" width="8" height="8"><rect width="4" height="4"/></pattern>"#,
    );
    for i in 1..150 {
        write!(
            nested,
            r#"<pattern id="n{i}" patternUnits="userSpaceOnUse" width="{}" height="{}"><rect width="{}" height="{}" fill="url(#n{})"/></pattern>"#,
            200 - i,
            200 - i,
            150 - i,
            150 - i,
            i - 1
        )
        .unwrap();
    }
    nested.push_str(r#"<rect width="256" height="256" fill="url(#n149)"/>"#);
    bounded("nested patterns", &nested);
    bounded(
        "giant tile",
        r#"<pattern id="g" patternUnits="userSpaceOnUse" width="1e7" height="1e7"><rect width="9" height="9"/></pattern><rect width="256" height="256" fill="url(#g)"/>"#,
    );
    bounded(
        "tiny tile with huge scale",
        r#"<pattern id="t" patternUnits="userSpaceOnUse" width="1e-5" height="1e-5" patternTransform="scale(1e5)"><rect width="1" height="1"/></pattern><rect width="256" height="256" fill="url(#t)"/>"#,
    );
    let mut chain = String::from(r#"<pattern id="c0" width="1" height="1"><rect width="1" height="1"/></pattern>"#);
    for i in 1..500 {
        write!(chain, r##"<pattern id="c{i}" href="#c{}"/>"##, i - 1).unwrap();
    }
    chain.push_str(r##"<pattern id="loop" href="#loop2"/><pattern id="loop2" href="#loop"/><rect width="9" height="9" fill="url(#c499)"/><rect width="9" height="9" fill="url(#loop)"/>"##);
    bounded("pattern href chains", &chain);
}

#[test]
fn marker_fan_out_and_recursion() {
    let mut path = String::from("M0 0");
    for i in 0..20_000 {
        write!(path, "L{} {}", (i * 37) % 256, (i * 91) % 256).unwrap();
    }
    let mut content = String::new();
    for i in 0..20 {
        write!(content, r#"<rect x="{i}" width="3" height="3"/>"#).unwrap();
    }
    bounded(
        "markers on every vertex",
        &format!(
            r#"<marker id="m" markerWidth="10" markerHeight="10" markerUnits="userSpaceOnUse">{content}</marker><path d="{path}" fill="none" stroke="black" marker-mid="url(#m)" marker-start="url(#m)" marker-end="url(#m)"/>"#
        ),
    );
    bounded(
        "marker cycles",
        r#"<marker id="a"><path d="M0 0L9 9" marker-mid="url(#b)" marker-end="url(#b)" stroke="red"/></marker><marker id="b"><path d="M0 0L9 9" marker-start="url(#a)" marker-end="url(#a)" stroke="red"/></marker><path d="M0 0L90 90L0 90" stroke="black" marker-start="url(#a)" marker-mid="url(#b)" marker-end="url(#a)"/>"#,
    );
    bounded(
        "huge markers",
        r#"<marker id="h" markerWidth="1e9" markerHeight="1e9" refX="-1e9" viewBox="0 0 1e-9 1e9"><rect width="1e9" height="1e9"/></marker><path d="M0 0L90 90L0 90" stroke="black" stroke-width="1e6" marker-start="url(#h)" marker-mid="url(#h)" marker-end="url(#h)"/>"#,
    );
}

#[test]
fn long_attribute_values() {
    let digits = "9".repeat(1 << 20);
    let transforms = "translate(1,2) ".repeat(50_000);
    let list = "1,".repeat(300_000);
    let colour_calls = "rgb(".repeat(100_000);
    bounded(
        "long number",
        &format!(r#"<rect width="{digits}" height="5" x="{digits}e{digits}"/>"#),
    );
    bounded(
        "long transform list",
        &format!(r#"<rect width="5" height="5" transform="{transforms}"/>"#),
    );
    bounded(
        "long dash list",
        &format!(r#"<path d="M0 0L90 90" stroke="red" stroke-dasharray="{list}"/>"#),
    );
    bounded("long points", &format!(r#"<polyline points="{list}" stroke="red"/>"#));
    bounded(
        "unterminated colours",
        &format!(r##"<rect width="5" height="5" fill="{colour_calls}" stroke="#{digits}"/>"##),
    );
    bounded(
        "long viewBox and aspect",
        &format!(r#"<svg viewBox="{list}" preserveAspectRatio="{digits}" width="9" height="9"/>"#),
    );
    bounded(
        "non-ascii values",
        r#"<rect width="5" height="5" fill="url(#é) é" transform="é(1)" stroke-dasharray="é,é" transform-origin="éé"/>"#,
    );
}

#[test]
fn text_fan_out() {
    let long = "Wide text ".repeat(20_000);
    bounded(
        "long text",
        &format!(r#"<text x="0" y="50" font-size="12">{long}</text>"#),
    );
    bounded(
        "many tspans",
        &format!(r#"<text y="50">{}</text>"#, "<tspan dx=\"1\">ab</tspan>".repeat(20_000)),
    );
    bounded(
        "deep tspans",
        &format!(r#"<text y="50">{}</text>"#, repeat("<tspan>x", "y", "</tspan>", DEPTH)),
    );
    bounded(
        "huge font size",
        r#"<text y="50" font-size="1e9" stroke="black" stroke-dasharray="1 1">Hi</text>"#,
    );
    bounded(
        "text length",
        r#"<text y="50" textLength="1e9" lengthAdjust="spacingAndGlyphs">Some text</text>"#,
    );
    bounded(
        "spacing",
        r#"<text y="50" letter-spacing="1e9" word-spacing="-1e9">Some text here</text>"#,
    );
    bounded(
        "text path",
        &format!(
            r##"<path id="p" d="M 0 0 C 1e9 0 -1e9 100 100 100 {}"/><text><textPath href="#p">{}</textPath></text>"##,
            "L 10 10 ".repeat(5_000),
            "Text ".repeat(5_000)
        ),
    );
    bounded(
        "text in use",
        &format!(
            r#"<defs><text id="t" font-size="20">Some text</text></defs>{}"#,
            r##"<use href="#t" y="20"/>"##.repeat(5_000)
        ),
    );
    bounded(
        "clip of text",
        &format!(
            r#"<clipPath id="c"><text font-size="30">Clip {}</text></clipPath><rect width="256" height="256" clip-path="url(#c)"/>"#,
            "x".repeat(10_000)
        ),
    );
}

/// The kernel is a one followed by zeros, which the filter skips, so that the test itself stays fast.
fn convolution(order: &str, values: usize, shapes: usize) -> String {
    format!(
        r#"<filter id="f" x="0" y="0" width="1" height="1"><feConvolveMatrix order="{order}" kernelMatrix="1 {}"/></filter>{}"#,
        "0 ".repeat(values - 1),
        r#"<rect width="256" height="256" filter="url(#f)"/>"#.repeat(shapes)
    )
}

#[test]
fn convolutions_with_large_kernels() {
    let refused = |name: &str, body: &str| {
        bounded(name, body);
        let svg = format!("{SVG_OPEN}{body}</svg>");
        let error = Decode::new(svg.as_bytes()).limits(LIMITS).run().unwrap_err();
        assert!(matches!(error, Error::LimitExceeded { .. }), "{name}: {error}");
    };
    refused("a kernel larger than the picture", &convolution("600", 600 * 600, 1));
    refused("a kernel used by many shapes", &convolution("64", 64 * 64, 100));
    refused("margins larger than the budget", &convolution("20000 1", 20_000, 1));

    let svg = format!("{SVG_OPEN}{}</svg>", convolution("15", 15 * 15, 4));
    Decode::new(svg.as_bytes()).limits(LIMITS).run().unwrap();
}

/// A gray picture of `side` x `side` pixels as an `image` element, 4 `side`^2 bytes when decoded for drawing.
fn picture(id: &str, side: u32) -> String {
    let gray = imagia::Image::from_u8(side, side, imagia::ColorType::Gray, vec![7; (side * side) as usize]).unwrap();
    let png = gray.encode(imagia::Encode::Png).unwrap();
    let url = png.iter().fold(String::new(), |mut url, byte| {
        let _ = write!(url, "%{byte:02X}");
        url
    });
    format!(r#"<image id="{id}" width="9" height="9" href="data:image/png,{url}"/>"#)
}

fn run_within(max_bytes: u64, body: &str) -> Result<imagia::Image, Error> {
    let limits = Limits { max_bytes, ..LIMITS };
    Decode::new(format!("{SVG_OPEN}{body}</svg>").as_bytes())
        .format(Format::Svg)
        .limits(limits)
        .run()
}

#[test]
fn embedded_pictures_share_the_byte_limit() {
    const SIDE: u32 = 600;
    let one_and_a_half = u64::from(SIDE * SIDE) * 4 * 3 / 2;
    let first = picture("a", SIDE);
    let uses = r##"<use href="#a" x="1"/>"##.repeat(50);
    run_within(one_and_a_half, &format!("{first}{uses}")).unwrap();
    let refused = |body: &str| {
        let result = run_within(one_and_a_half, body);
        assert!(matches!(result, Err(Error::LimitExceeded { .. })), "{result:?}");
    };
    let second = picture("b", SIDE);
    refused(&format!("{first}{second}"));
    refused(&picture("large", SIDE * 2));
    let nested = format!("{SVG_OPEN}{second}</svg>")
        .replace('%', "%25")
        .replace('"', "'")
        .replace('<', "&lt;");
    let embedded = format!(r#"<image width="9" height="9" href="data:image/svg+xml,{nested}"/>"#);
    run_within(one_and_a_half, &embedded).unwrap();
    refused(&format!("{first}{embedded}"));
}
