//! SMIL animation evaluated at a moment (`SvgOptions::time`).
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used, clippy::literal_string_with_formatting_args)]

use imagia::{Decode, Pixels};

fn rgba(svg: &str, time: Option<f64>, x: u32, y: u32) -> [u8; 4] {
    let decode = Decode::new(svg.as_bytes());
    let decode = time.map_or(decode.clone(), |t| decode.svg_time(t));
    let image = decode.run().unwrap();
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    let at = ((y * image.width() + x) * 4) as usize;
    [data[at], data[at + 1], data[at + 2], data[at + 3]]
}

fn close(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2)
}

const WIDTH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="10"><rect id="r" width="2" height="10" fill="#f00"><animate attributeName="width" from="2" to="20" dur="10s" begin="2s" fill="freeze"/></rect></svg>"##;

#[test]
fn attributes_interpolate_over_the_duration() {
    assert_eq!(rgba(WIDTH, None, 10, 5)[3], 0);
    assert_eq!(rgba(WIDTH, Some(0.0), 10, 5)[3], 0);
    assert_eq!(rgba(WIDTH, Some(2.0), 10, 5)[3], 0);
    assert_eq!(rgba(WIDTH, Some(7.0), 10, 5)[3], 255);
    assert_eq!(rgba(WIDTH, Some(7.0), 15, 5)[3], 0);
    assert_eq!(rgba(WIDTH, Some(100.0), 19, 5)[3], 255);
}

#[test]
fn set_and_style_properties_override_css() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><style>rect{fill:#00f}</style><rect width="4" height="4"><set attributeName="fill" to="#0f0" begin="1s" dur="2s"/></rect></svg>"##;
    assert_eq!(rgba(svg, Some(0.5), 1, 1), [0, 0, 255, 255]);
    assert_eq!(rgba(svg, Some(2.0), 1, 1), [0, 255, 0, 255]);
    assert_eq!(rgba(svg, Some(3.5), 1, 1), [0, 0, 255, 255]);
}

#[test]
fn colours_and_values_lists() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#000"><animate attributeName="fill" values="#ff0000;#0000ff;#00ff00" dur="4s" repeatCount="indefinite"/></rect></svg>"##;
    assert!(close(rgba(svg, Some(0.0), 1, 1), [255, 0, 0, 255]));
    assert!(close(rgba(svg, Some(1.0), 1, 1), [128, 0, 128, 255]));
    assert!(close(rgba(svg, Some(2.0), 1, 1), [0, 0, 255, 255]));
    assert!(close(rgba(svg, Some(5.0), 1, 1), [128, 0, 128, 255]));
}

#[test]
fn animate_transform_rotates() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect x="10" width="10" height="4" fill="#f00"><animateTransform attributeName="transform" type="translate" from="0 0" to="0 10" dur="2s" fill="freeze"/></rect></svg>"##;
    assert_eq!(rgba(svg, Some(0.0), 15, 2)[3], 255);
    assert_eq!(rgba(svg, Some(2.0), 15, 2)[3], 0);
    assert_eq!(rgba(svg, Some(2.0), 15, 12)[3], 255);
}

#[test]
fn sync_begin_follows_another_animation() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#f00"><set id="a" attributeName="fill" to="#0f0" begin="1s" dur="1s"/><set attributeName="fill" to="#00f" begin="a.end" dur="1s"/></rect></svg>"##;
    assert_eq!(rgba(svg, Some(1.5), 1, 1), [0, 255, 0, 255]);
    assert_eq!(rgba(svg, Some(2.5), 1, 1), [0, 0, 255, 255]);
    assert_eq!(rgba(svg, Some(3.5), 1, 1), [255, 0, 0, 255]);
}

#[test]
fn animation_duration_is_reported() {
    let tree = Decode::new(WIDTH.as_bytes()).svg_tree().unwrap();
    assert_eq!(tree.animation_duration(), Some(12.0));
    let still = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#;
    assert_eq!(
        Decode::new(still.as_bytes()).svg_tree().unwrap().animation_duration(),
        None
    );
    let endless = WIDTH.replace("fill=\"freeze\"", "repeatCount=\"indefinite\"");
    assert_eq!(
        Decode::new(endless.as_bytes()).svg_tree().unwrap().animation_duration(),
        Some(f64::INFINITY)
    );
}

#[test]
fn animate_motion_follows_a_path() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="10"><rect width="4" height="4" fill="#f00"><animateMotion path="M0 0 H20" dur="2s" fill="freeze"/></rect></svg>"##;
    assert_eq!(rgba(svg, Some(0.0), 1, 1)[3], 255);
    assert_eq!(rgba(svg, Some(1.0), 11, 1)[3], 255);
    assert_eq!(rgba(svg, Some(1.0), 1, 1)[3], 0);
    assert_eq!(rgba(svg, Some(5.0), 21, 1)[3], 255);
    let turning = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="8" height="2" fill="#f00"><animateMotion path="M5 0 V10" rotate="auto" dur="1s" fill="freeze"/></rect></svg>"##;
    assert_eq!(rgba(turning, Some(1.0), 4, 14)[3], 255);
    assert_eq!(rgba(turning, Some(1.0), 4, 19)[3], 0);
    assert_eq!(rgba(turning, Some(1.0), 8, 11)[3], 0);
}

#[test]
fn hostile_animations_stay_bounded() {
    let mut svg =
        String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="4" height="4">"#);
    for _ in 0..20_000 {
        svg.push_str(r#"<animateTransform attributeName="transform" type="translate" from="0" to="1e308" dur="1e-9s" repeatCount="1e308" additive="sum"/>"#);
    }
    svg.push_str("</rect></svg>");
    let started = std::time::Instant::now();
    let _ = Decode::new(svg.as_bytes()).svg_time(1.0).run();
    assert!(started.elapsed().as_secs() < 20);
}

const SPINNER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><style>
@keyframes spin { from { transform: rotate(0deg) } to { transform: rotate(360deg) } }
@keyframes grow { 0% { opacity: 0 } 50% { opacity: 1 } 100% { opacity: 0.5 } }
.bar { transform-origin: 10px 10px; animation: spin 4s linear infinite }
.dot { animation: grow 2s linear 1s both }
</style>
<rect class="bar" x="10" y="9" width="10" height="2" fill="#f00"/>
<rect class="dot" x="0" y="0" width="4" height="4" fill="#00f"/></svg>"##;

#[test]
fn css_animations_rotate_and_fade() {
    assert_eq!(rgba(SPINNER, Some(0.0), 15, 10)[3], 255);
    assert_eq!(rgba(SPINNER, Some(1.0), 10, 15)[3], 255);
    assert_eq!(rgba(SPINNER, Some(1.0), 15, 10)[3], 0);
    assert_eq!(rgba(SPINNER, Some(4.0), 15, 10)[3], 255);
    assert_eq!(rgba(SPINNER, Some(0.5), 1, 1)[3], 0);
    let half = rgba(SPINNER, Some(1.5), 1, 1)[3];
    assert!((127..=129).contains(&half), "{half}");
    assert_eq!(rgba(SPINNER, Some(2.0), 1, 1)[3], 255);
    assert!(close(rgba(SPINNER, Some(10.0), 1, 1), [0, 0, 255, 128]));
    assert_eq!(rgba(SPINNER, None, 15, 10)[3], 255);
    assert_eq!(rgba(SPINNER, None, 1, 1)[3], 255);
}

#[test]
fn css_animation_duration_is_reported() {
    let tree = Decode::new(SPINNER.as_bytes()).svg_tree().unwrap();
    assert_eq!(tree.animation_duration(), Some(f64::INFINITY));
    let finite = SPINNER.replace(" infinite", " 2");
    assert_eq!(
        Decode::new(finite.as_bytes()).svg_tree().unwrap().animation_duration(),
        Some(8.0)
    );
}

#[test]
fn svg_frames_follow_the_animation() {
    let frames = Decode::new(WIDTH.as_bytes()).svg_frames(2.0, 100.0).unwrap();
    assert_eq!(frames.len(), 24);
    assert!(frames.iter().all(|f| f.delay_ms == 500));
    let alpha = |i: usize, x: usize| {
        let imagia::Pixels::U8(data) = frames[i].image.pixels() else {
            panic!()
        };
        data[(5 * frames[i].image.width() as usize + x) * 4 + 3]
    };
    assert_eq!(alpha(0, 10), 0);
    assert_eq!(alpha(23, 15), 255);
    let still = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#;
    assert_eq!(Decode::new(still.as_bytes()).svg_frames(10.0, 5.0).unwrap().len(), 1);
    Decode::new(WIDTH.as_bytes()).svg_frames(0.0, 5.0).unwrap_err();
    Decode::new(WIDTH.as_bytes()).svg_frames(1000.0, 100.0).unwrap_err();
}

#[test]
fn individual_transform_properties_apply_before_transform() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="2" height="2" fill="#f00" style="translate: 4px 2px; scale: 2; transform: translate(10px, 0)"/></svg>"##;
    assert_eq!(rgba(svg, None, 5, 3)[3], 0);
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="2" height="2" fill="#f00" style="translate: 4px 2px; scale: 2"/></svg>"##;
    assert_eq!(rgba(svg, None, 5, 3), [255, 0, 0, 255]);
    assert_eq!(rgba(svg, None, 8, 3)[3], 0);
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="2" height="2" fill="#f00" style="rotate: 90deg; translate: 10px 0"/></svg>"##;
    assert_eq!(rgba(svg, None, 9, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(svg, None, 3, 1)[3], 0);
}

#[test]
fn accumulate_sums_repeats_and_paced_keeps_a_constant_speed() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="4"><rect width="2" height="4" fill="#f00"><animate attributeName="x" from="0" to="10" dur="2s" repeatCount="3" accumulate="sum" additive="sum"/></rect></svg>"##;
    assert_eq!(rgba(svg, Some(1.0), 6, 1), [255, 0, 0, 255]);
    // second repeat starts at 10, third at 20
    assert_eq!(rgba(svg, Some(2.0), 11, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(svg, Some(2.0), 5, 1)[3], 0);
    assert_eq!(rgba(svg, Some(4.0), 21, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(svg, Some(4.0), 11, 1)[3], 0);
    // 0 -> 10 -> 40 paced: the middle value is reached at 10/40 of the time, not at half
    let paced = r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="4"><rect width="2" height="4" fill="#f00"><animate attributeName="x" values="0;10;40" dur="4s" calcMode="paced" fill="freeze"/></rect></svg>"##;
    assert_eq!(rgba(paced, Some(1.0), 11, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(paced, Some(1.0), 5, 1)[3], 0);
    assert_eq!(rgba(paced, Some(2.0), 21, 1), [255, 0, 0, 255]);
}

#[test]
fn animate_motion_key_points_remap_the_progress() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="4"><rect width="2" height="4" fill="#f00"><animateMotion path="M0 0 L20 0" dur="4s" keyPoints="0;1;0" keyTimes="0;0.5;1" fill="freeze"/></rect></svg>"##;
    assert_eq!(rgba(svg, Some(1.0), 11, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(svg, Some(2.0), 21, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(svg, Some(3.0), 11, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(svg, Some(3.0), 21, 1)[3], 0);
}

#[test]
fn keyframe_timing_function_eases_its_own_segment() {
    let svg = |frame: &str| {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><style>@keyframes f {{ 0% {{ opacity: 0; {frame} }} 100% {{ opacity: 1 }} }} rect {{ animation: f 4s linear forwards }}</style><rect width="4" height="4" fill="#000"/></svg>"##
        )
    };
    let linear = rgba(&svg(""), Some(1.0), 1, 1)[3];
    let stepped = rgba(&svg("animation-timing-function: steps(2, jump-end)"), Some(1.0), 1, 1)[3];
    assert!(linear.abs_diff(64) <= 1, "{linear}");
    assert_eq!(stepped, 0);
    assert!(rgba(&svg("animation-timing-function: steps(2, jump-end)"), Some(3.0), 1, 1)[3].abs_diff(128) <= 1);
}

#[test]
fn css_motion_path_places_the_element_along_the_path() {
    let svg = |style: &str| {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="4"><style>@keyframes go {{ from {{ offset-distance: 0% }} to {{ offset-distance: 100% }} }}</style><rect width="2" height="4" fill="#f00" style="{style}"/></svg>"##
        )
    };
    let fixed = svg("offset-path: path('M0 0 L20 0'); offset-distance: 10px; offset-rotate: 0deg");
    assert_eq!(rgba(&fixed, None, 11, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(&fixed, None, 1, 1)[3], 0);
    let half = svg("offset-path: path('M0 0 L20 0'); offset-distance: 50%; offset-rotate: 0deg");
    assert_eq!(rgba(&half, None, 11, 1), [255, 0, 0, 255]);
    let animated = svg("offset-path: path('M0 0 L20 0'); offset-rotate: 0deg; animation: go 4s linear forwards");
    assert_eq!(rgba(&animated, Some(2.0), 11, 1), [255, 0, 0, 255]);
    assert_eq!(rgba(&animated, Some(4.0), 21, 1), [255, 0, 0, 255]);
    let rotated = svg("offset-path: path('M0 0 L0 20'); offset-distance: 0px");
    // auto rotation points the x axis along the path: down
    assert_eq!(rgba(&rotated, None, 1, 1)[3], 0);
}

#[test]
fn frame_iterator_renders_lazily_and_matches_the_list() {
    let iter = Decode::new(WIDTH.as_bytes()).svg_frame_iter(2.0, 100.0).unwrap();
    assert_eq!(iter.len(), 24);
    let lazy: Vec<_> = iter.map(Result::unwrap).collect();
    let list = Decode::new(WIDTH.as_bytes()).svg_frames(2.0, 100.0).unwrap();
    assert_eq!(lazy.len(), list.len());
    assert!(
        lazy.iter()
            .zip(&list)
            .all(|(a, b)| a.delay_ms == b.delay_ms && a.image == b.image)
    );
    Decode::new(WIDTH.as_bytes()).svg_frame_iter(0.0, 1.0).unwrap_err();
    let mut iter = Decode::new(WIDTH.as_bytes()).svg_frame_iter(2.0, 1.0).unwrap();
    assert_eq!(iter.size_hint(), (2, Some(2)));
    iter.next();
    assert_eq!(iter.len(), 1);
}

#[test]
fn css_geometry_properties_replace_attributes_and_animate() {
    let circle = |style: &str| {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><style>@keyframes grow {{ from {{ r: 2px }} to {{ r: 18px }} }} {style}</style><circle cx="20" cy="20" r="2" fill="#f00"/></svg>"##
        )
    };
    let fixed = circle("circle { r: 10px }");
    assert_eq!(rgba(&fixed, None, 20, 12), [255, 0, 0, 255]);
    assert_eq!(rgba(&fixed, None, 20, 5)[3], 0);
    let plain = circle("");
    assert_eq!(rgba(&plain, None, 20, 12)[3], 0);
    let animated = circle("circle { animation: grow 2s linear forwards }");
    assert_eq!(rgba(&animated, Some(1.0), 20, 12), [255, 0, 0, 255]);
    assert_eq!(rgba(&animated, Some(1.0), 20, 5)[3], 0);
    assert_eq!(rgba(&animated, Some(2.0), 20, 4), [255, 0, 0, 255]);
    let path = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><path d="M0 0 H2 V2 H0 Z" style="d: path('M0 0 H30 V30 H0 Z')" fill="#f00"/></svg>"##;
    assert_eq!(rgba(path, None, 20, 20), [255, 0, 0, 255]);
    let rect = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="2" height="2" style="width: 30px; height: calc(10px * 2); x: 5px" fill="#f00"/></svg>"##;
    assert_eq!(rgba(rect, None, 30, 15), [255, 0, 0, 255]);
    assert_eq!(rgba(rect, None, 2, 15)[3], 0);
}
