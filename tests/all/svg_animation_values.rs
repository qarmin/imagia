//! What an animation interpolates between: missing ends, lists written differently, transforms of different shape.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used)]

use imagia::{Decode, Pixels};

fn alpha(body: &str, time: f64, x: usize, y: usize) -> u8 {
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">{body}</svg>"#);
    let image = Decode::new(svg.as_bytes()).svg_time(time).run().unwrap();
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    data[(y * 20 + x) * 4 + 3]
}

fn animated_rect(animation: &str) -> String {
    format!(r#"<rect width="4" height="4">{animation}</rect>"#)
}

/// A bar from the middle to the right edge, turned about the middle by the `spin` animation.
fn spinner(keyframes: &str) -> String {
    format!(
        "<style>@keyframes spin {{ {keyframes} }} rect {{ transform-origin: 10px 10px; animation: spin 4s linear infinite }}</style>\
         <rect x=\"10\" y=\"9\" width=\"10\" height=\"2\"/>"
    )
}

fn assert_turned_by_a_quarter(keyframes: &str) {
    let svg = spinner(keyframes);
    assert_eq!(alpha(&svg, 0.0, 15, 9), 255, "start: {keyframes}");
    assert_eq!(alpha(&svg, 1.0, 9, 15), 255, "quarter: {keyframes}");
    assert_eq!(alpha(&svg, 1.0, 15, 9), 0, "quarter: {keyframes}");
    assert_eq!(alpha(&svg, 2.0, 4, 9), 255, "half: {keyframes}");
}

#[test]
fn keyframes_without_a_start_begin_at_the_value_of_the_element() {
    assert_turned_by_a_quarter("to { transform: rotate(360deg) }");
    assert_turned_by_a_quarter("100% { transform: rotate(1turn) }");
    let fade = "<style>@keyframes f { to { opacity: 0 } } rect { animation: f 2s linear both }</style><rect width=\"4\" height=\"4\"/>";
    assert_eq!(alpha(fade, 0.0, 1, 1), 255);
    assert!(alpha(fade, 1.0, 1, 1).abs_diff(128) <= 1);
    assert_eq!(alpha(fade, 2.0, 1, 1), 0);
    let appear = "<style>@keyframes f { from { opacity: 0 } } rect { animation: f 2s linear }</style><rect width=\"4\" height=\"4\"/>";
    assert_eq!(alpha(appear, 0.0, 1, 1), 0);
    assert!(alpha(appear, 1.0, 1, 1).abs_diff(128) <= 1);
}

#[test]
fn transforms_with_other_units_and_lengths_interpolate() {
    assert_turned_by_a_quarter("from { transform: rotate(0) } to { transform: rotate(360deg) }");
    assert_turned_by_a_quarter("from { transform: rotate(0deg) } to { transform: rotate(1turn) }");
    assert_turned_by_a_quarter("from { transform: none } to { transform: rotate(360deg) }");
    assert_turned_by_a_quarter("from { transform: rotate(0) scale(1) } to { transform: rotate(360deg) }");
    let shift = "<style>@keyframes m { to { transform: translate(10px, 0) } } rect { animation: m 2s linear both }</style><rect width=\"4\" height=\"4\"/>";
    assert_eq!(alpha(shift, 1.0, 2, 1), 0);
    assert_eq!(alpha(shift, 1.0, 7, 1), 255);
}

#[test]
fn a_frozen_repeat_stops_at_its_end() {
    for (begin, dur, count) in [
        ("0.3", "0.1", "1"),
        ("0", "0.1", "3"),
        ("1.1", "0.7", "2"),
        ("0.7", "0.1", "1"),
    ] {
        let svg = animated_rect(&format!(
            r#"<animate attributeName="width" from="4" to="20" begin="{begin}s" dur="{dur}s" repeatCount="{count}" fill="freeze"/>"#
        ));
        assert_eq!(alpha(&svg, 30.0, 18, 1), 255, "{begin} + {count} x {dur}");
    }
}

#[test]
fn lists_may_end_with_a_semicolon() {
    let svg = animated_rect(
        r#"<animate attributeName="width" values="4;20;4;" keyTimes="0;0.5;1;" calcMode="spline" keySplines="0 0 1 1;0 0 1 1;" dur="2s"/>"#,
    );
    assert_eq!(alpha(&svg, 1.0, 18, 1), 255);
    assert_eq!(alpha(&svg, 0.5, 10, 1), 255);
    assert_eq!(alpha(&svg, 0.5, 14, 1), 0);
}

#[test]
fn paced_animations_ignore_key_times() {
    let svg = animated_rect(
        r#"<animate attributeName="width" values="0;4;20" keyTimes="0;0.9;1" calcMode="paced" dur="2s"/>"#,
    );
    assert_eq!(alpha(&svg, 1.0, 8, 1), 255);
    assert_eq!(alpha(&svg, 1.0, 12, 1), 0);
}

#[test]
fn an_animation_with_only_a_target_starts_at_the_underlying_value() {
    let to_zero = r#"<animate attributeName="opacity" to="0" dur="2s"/>"#;
    assert!(alpha(&animated_rect(to_zero), 1.0, 1, 1).abs_diff(128) <= 1);
    let styled = format!(r#"<rect width="4" height="4" style="opacity:0.5">{to_zero}</rect>"#);
    assert!(alpha(&styled, 1.0, 1, 1).abs_diff(64) <= 1);
    let moved = animated_rect(r#"<animate attributeName="x" to="10" dur="2s"/>"#);
    assert_eq!(alpha(&moved, 1.0, 2, 1), 0);
    assert_eq!(alpha(&moved, 1.0, 7, 1), 255);
    let widened = r#"<g stroke-width="2" stroke="red"><path d="M0 10H20"><animate attributeName="stroke-width" to="10" dur="2s"/></path></g>"#;
    assert_eq!(alpha(widened, 1.0, 10, 7), 255);
    assert_eq!(alpha(widened, 1.0, 10, 6), 0);
}

#[test]
fn number_lists_interpolate_whatever_separates_them() {
    for (from, to) in [
        ("M0 0H4V4H0z", "M16 0H20V4H16z"),
        ("M0 0L4 0 4 4 0 4z", "M16,0L20,0,20,4,16,4z"),
        ("M10-5L14-5 14-1 10-1z", "M6 5L10 5 10 9 6 9z"),
    ] {
        let svg = format!(r#"<path><animate attributeName="d" from="{from}" to="{to}" dur="2s"/></path>"#);
        assert_eq!(alpha(&svg, 1.0, 9, 1), 255, "{from} {to}");
        assert_eq!(alpha(&svg, 1.0, 5, 1), 0, "{from} {to}");
        assert_eq!(alpha(&svg, 1.0, 13, 1), 0, "{from} {to}");
    }
}

#[test]
fn animated_transforms_fill_in_missing_numbers() {
    let bar = |animation: &str| format!(r#"<rect x="10" y="9" width="10" height="2">{animation}</rect>"#);
    for (from, to) in [("0", "360 10 10"), ("0,10,10", "360 10 10"), ("0 10 10", "360, 10, 10")] {
        let svg = bar(&format!(
            r#"<animateTransform attributeName="transform" type="rotate" from="{from}" to="{to}" dur="4s"/>"#
        ));
        if from != "0" {
            assert_eq!(alpha(&svg, 1.0, 9, 15), 255, "{from} {to}");
        }
        assert_eq!(alpha(&svg, 1.0, 15, 9), 0, "{from} {to}");
    }
    let grown =
        animated_rect(r#"<animateTransform attributeName="transform" type="scale" from="1" to="5 1" dur="2s"/>"#);
    assert_eq!(alpha(&grown, 1.0, 10, 1), 255);
    assert_eq!(alpha(&grown, 1.0, 14, 1), 0);
    assert_eq!(alpha(&grown, 1.0, 1, 5), 0);
}

#[test]
fn additive_animations_of_a_gradient_transform_keep_the_base() {
    let svg = r#"<linearGradient id="g" gradientUnits="userSpaceOnUse" x2="1" y2="0" gradientTransform="translate(5 0)"><stop offset="0" stop-opacity="0"/><stop offset="1"/><animateTransform attributeName="gradientTransform" type="translate" from="0" to="10" additive="sum" dur="2s"/></linearGradient><rect width="20" height="4" fill="url(#g)"/>"#;
    assert_eq!(alpha(svg, 1.0, 8, 1), 0);
    assert_eq!(alpha(svg, 1.0, 12, 1), 255);
}

#[test]
fn a_motion_path_moves_the_transformed_element() {
    let svg = animated_rect(r#"<animateMotion path="M0 0H10" dur="1s" fill="freeze"/>"#)
        .replace("<rect", r#"<rect transform="scale(2)""#);
    assert_eq!(alpha(&svg, 5.0, 11, 7), 255);
    assert_eq!(alpha(&svg, 5.0, 17, 7), 255);
    assert_eq!(alpha(&svg, 5.0, 9, 7), 0);
    let turned = animated_rect(
        r#"<animateMotion path="M0 0H10" dur="1s" fill="freeze"/><animateTransform attributeName="transform" type="scale" from="1" to="2" dur="1s" fill="freeze"/>"#,
    );
    assert_eq!(alpha(&turned, 5.0, 17, 7), 255);
    assert_eq!(alpha(&turned, 5.0, 9, 7), 0);
}

#[test]
fn geometry_that_is_no_css_property_of_the_element_is_animated() {
    let svg = r#"<pattern id="p" patternUnits="userSpaceOnUse" width="20" height="20"><rect width="4" height="4"/><animate attributeName="x" from="0" to="20" dur="2s"/></pattern><rect width="20" height="20" fill="url(#p)"/>"#;
    assert_eq!(alpha(svg, 1.0, 12, 1), 255);
    assert_eq!(alpha(svg, 1.0, 2, 1), 0);
}

#[test]
fn three_dimensional_transforms_keep_their_flat_part() {
    let moved = r#"<style>rect { transform: translate3d(10px, 0, 5px) translateZ(0) rotateZ(0deg) scale3d(2, 1, 1) }</style><rect width="4" height="4"/>"#;
    assert_eq!(alpha(moved, 0.0, 17, 1), 255);
    assert_eq!(alpha(moved, 0.0, 9, 1), 0);
}

#[test]
fn smil_restart_and_the_limits_of_the_active_duration() {
    let grown = |attributes: &str, time: f64| {
        let svg = animated_rect(&format!(
            r#"<animate attributeName="width" from="4" to="20" dur="4s" {attributes}/>"#
        ));
        (0..20).filter(|x| alpha(&svg, time, *x, 1) == 255).count()
    };
    let begins = |restart: &str| format!(r#"begin="0;2s;5s" {restart}"#);
    // 3 s: 1 s after the second begin, or 3 s after the first
    assert_eq!(grown(&begins(""), 3.0), 8);
    assert_eq!(grown(&begins(r#"restart="whenNotActive""#), 3.0), 16);
    assert_eq!(grown(&begins(r#"restart="never""#), 3.0), 16);
    // the third begin comes when the first interval is over
    assert_eq!(grown(&begins(r#"restart="whenNotActive""#), 6.0), 8);
    assert_eq!(grown(&begins(r#"restart="never""#), 6.0), 4);
    assert_eq!(grown(r#"max="2s" fill="freeze""#, 3.0), 12);
    assert_eq!(grown(r#"max="2s""#, 3.0), 4);
    // a longer minimum holds the end only with `freeze`, and an `end` cannot cut it short
    assert_eq!(grown(r#"min="6s""#, 5.0), 4);
    assert_eq!(grown(r#"min="3s" end="1s""#, 2.0), 12);
    assert_eq!(
        grown(r#"min="3s" max="2s""#, 3.0),
        16,
        "contradicting limits are ignored"
    );
}

#[test]
fn a_paused_animation_stays_at_its_delay() {
    let bar = |animation: &str| {
        let svg = format!(
            "<style>@keyframes w {{ from {{ width: 0 }} to {{ width: 20px }} }} rect {{ {animation} }}</style><rect width=\"4\" height=\"4\"/>"
        );
        (0..20).filter(|x| alpha(&svg, 3.0, *x, 1) == 255).count()
    };
    assert_eq!(bar("animation: w 4s linear"), 15);
    assert_eq!(bar("animation: w 4s linear -1s paused"), 5);
    assert_eq!(bar("animation: w 4s linear -2s; animation-play-state: paused"), 10);
    assert_eq!(bar("animation: w 4s linear 1s paused"), 4, "not started yet");
    assert_eq!(bar("animation: w 4s linear paused; animation-play-state: running"), 15);
}
