//! `SvgTree`: parse once, draw many times, with a transform.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used, clippy::literal_string_with_formatting_args)]

use imagia::{Decode, Pixels, SvgFit, SvgOptions};

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20.5" height="10" viewBox="0 0 20.5 10"><rect width="10" height="10" fill="#f00"/></svg>"##;

fn rgba(image: &imagia::Image, x: u32, y: u32) -> [u8; 4] {
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    let at = ((y * image.width() + x) * 4) as usize;
    [data[at], data[at + 1], data[at + 2], data[at + 3]]
}

#[test]
fn size_is_not_rounded() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    assert_eq!(tree.size(), (20.5, 10.0));
    let image = tree.render().unwrap();
    assert_eq!((image.width(), image.height()), (21, 10));
}

#[test]
fn same_tree_draws_at_several_sizes() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    for width in [41, 82] {
        let image = tree.render_fit(width, 20, SvgFit::Stretch).unwrap();
        assert_eq!((image.width(), image.height()), (width, 20));
        assert_eq!(rgba(&image, 1, 1), [255, 0, 0, 255]);
        assert_eq!(rgba(&image, width - 2, 1)[3], 0);
    }
}

#[test]
fn transform_flips_and_moves() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    let image = tree.render_with(10, 10, [-1.0, 0.0, 0.0, 1.0, 10.0, 0.0]).unwrap();
    assert_eq!(rgba(&image, 8, 5), [255, 0, 0, 255]);
    let image = tree.render_with(30, 30, [1.0, 0.0, 0.0, 1.0, 15.0, 15.0]).unwrap();
    assert_eq!(rgba(&image, 5, 5)[3], 0);
    assert_eq!(rgba(&image, 20, 20), [255, 0, 0, 255]);
}

#[test]
fn bad_arguments_are_errors() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    tree.render_with(0, 5, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]).unwrap_err();
    tree.render_with(5, 5, [f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]).unwrap_err();
}

#[test]
fn fit_modes_place_the_document() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    let contain = tree.render_fit(40, 40, SvgFit::Contain).unwrap();
    assert_eq!((contain.width(), contain.height()), (40, 40));
    assert_eq!(rgba(&contain, 1, 5)[3], 0);
    assert_eq!(rgba(&contain, 5, 15), [255, 0, 0, 255]);
    let cover = tree.render_fit(40, 40, SvgFit::Cover).unwrap();
    assert_eq!(rgba(&cover, 1, 1), [255, 0, 0, 255]);
    let height = tree.render_fit(40, 40, SvgFit::Height).unwrap();
    assert_eq!(rgba(&height, 1, 39), [255, 0, 0, 255]);
    let zoom = tree.render_fit(60, 60, SvgFit::Zoom(2.0)).unwrap();
    assert_eq!(rgba(&zoom, 20, 30), [255, 0, 0, 255]);
    assert_eq!(rgba(&zoom, 1, 1)[3], 0);
}

const ELEMENTS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">
<g id="shift" transform="translate(40 10)"><rect id="red" width="10" height="10" fill="#f00" stroke="#00f" stroke-width="4"/></g>
<rect id="green" x="0" y="30" width="20" height="10" fill="#0f0"/>
<rect id="hidden" width="5" height="5" display="none"/>
<defs><rect id="def" width="5" height="5"/></defs>
</svg>"##;

#[test]
fn elements_have_boxes() {
    let tree = Decode::new(ELEMENTS.as_bytes()).svg_tree().unwrap();
    let ids: Vec<String> = tree.elements().into_iter().map(|e| e.id).collect();
    assert_eq!(ids, ["shift", "red", "green"]);
    let red = tree.element("red").unwrap();
    let bounds = red.bounds.unwrap();
    assert_eq!(
        (bounds.x, bounds.y, bounds.width, bounds.height),
        (40.0, 10.0, 10.0, 10.0)
    );
    let stroked = red.stroke_bounds.unwrap();
    assert!(stroked.width >= 14.0 && stroked.x <= 38.0);
    let own = red.object_box.unwrap();
    assert_eq!((own.x, own.y, own.width, own.height), (0.0, 0.0, 10.0, 10.0));
    let root = tree.object_bounds().unwrap();
    assert_eq!((root.x, root.width), (0.0, 50.0));
    assert!(tree.element("hidden").is_none());
    let area = tree.drawing_box().unwrap();
    assert!(area.x <= 0.0 && area.x + area.width >= 52.0);
}

#[test]
fn one_element_is_drawn_alone() {
    let tree = Decode::new(ELEMENTS.as_bytes()).svg_tree().unwrap();
    let image = tree
        .render_element("green", 100, 50, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(rgba(&image, 5, 35), [0, 255, 0, 255]);
    assert_eq!(rgba(&image, 45, 15)[3], 0);
    let image = tree
        .render_element("red", 20, 20, [1.0, 0.0, 0.0, 1.0, -38.0, -8.0])
        .unwrap();
    assert_eq!(rgba(&image, 6, 6), [255, 0, 0, 255]);
    tree.render_element("nope", 5, 5, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
        .unwrap_err();
}

fn with(svg: &str, options: &SvgOptions) -> imagia::Image {
    Decode::new(svg.as_bytes()).svg_options(options).run().unwrap()
}

#[test]
fn stylesheet_recolours_by_class_and_wins_over_the_file() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><style>.a{fill:#00f}</style><rect class="a" width="10" height="10" fill="#f00"/></svg>"##;
    let options = SvgOptions {
        stylesheet: Some(".a{fill:#0f0}".into()),
        ..SvgOptions::default()
    };
    assert_eq!(rgba(&with(svg, &options), 5, 5), [0, 255, 0, 255]);
    assert_eq!(
        rgba(&Decode::new(svg.as_bytes()).run().unwrap(), 5, 5),
        [0, 0, 255, 255]
    );
}

#[test]
fn current_color_and_background() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="5" height="10" fill="currentColor"/></svg>"#;
    let options = SvgOptions {
        current_color: Some([0, 0, 255]),
        background: Some([255, 255, 0, 255]),
        ..SvgOptions::default()
    };
    let image = with(svg, &options);
    assert_eq!(rgba(&image, 2, 5), [0, 0, 255, 255]);
    assert_eq!(rgba(&image, 8, 5), [255, 255, 0, 255]);
}

#[test]
fn languages_choose_the_switch_branch() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><switch>
<rect systemLanguage="de-AT" width="10" height="10" fill="#f00"/>
<rect systemLanguage="en" width="10" height="10" fill="#00f"/></switch></svg>"##;
    let german = SvgOptions {
        languages: vec!["de".into()],
        ..SvgOptions::default()
    };
    assert_eq!(rgba(&with(svg, &german), 5, 5), [255, 0, 0, 255]);
    assert_eq!(rgba(&with(svg, &SvgOptions::default()), 5, 5), [0, 0, 255, 255]);
}

#[test]
fn aliasing_defaults_and_default_size() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle cx="5" cy="5" r="4" fill="#000"/></svg>"##;
    let aliased = SvgOptions {
        aliased_shapes: true,
        ..SvgOptions::default()
    };
    let image = with(svg, &aliased);
    for y in 0..10 {
        for x in 0..10 {
            assert!(matches!(rgba(&image, x, y)[3], 0 | 255));
        }
    }
    let smooth = with(svg, &SvgOptions::default());
    assert!((0..10).any(|x| !matches!(rgba(&smooth, x, 1)[3], 0 | 255)));
    let empty = r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#;
    assert_eq!(Decode::new(empty.as_bytes()).run().unwrap().width(), 100);
    let sized = SvgOptions {
        default_size: Some((16.0, 8.0)),
        ..SvgOptions::default()
    };
    let image = with(empty, &sized);
    assert_eq!((image.width(), image.height()), (16, 8));
}

#[test]
fn hit_testing_finds_the_element_under_a_point() {
    let tree = Decode::new(ELEMENTS.as_bytes()).svg_tree().unwrap();
    assert_eq!(tree.element_at(45.0, 15.0).unwrap().id, "red");
    assert_eq!(tree.element_at(39.0, 15.0).unwrap().id, "red");
    assert_eq!(tree.element_at(5.0, 35.0).unwrap().id, "green");
    assert!(tree.element_at(80.0, 45.0).is_none());
}

#[test]
#[cfg(feature = "png")]
fn resolver_serves_image_files() {
    let png = {
        let image = imagia::Image::new(1, 1, 8, imagia::ColorType::Rgba, Pixels::U8(vec![0, 255, 0, 255])).unwrap();
        image.encode(imagia::Encode::Png).unwrap()
    };
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image href="logo.png" width="4" height="4"/></svg>"#;
    assert_eq!(rgba(&Decode::new(svg.as_bytes()).run().unwrap(), 2, 2)[3], 0);
    let options = SvgOptions {
        image_resolver: Some(imagia::SvgResolver::new(move |href| {
            (href == "logo.png").then(|| png.clone())
        })),
        ..SvgOptions::default()
    };
    assert_eq!(rgba(&with(svg, &options), 2, 2), [0, 255, 0, 255]);
}

#[test]
fn shapes_list_geometry_in_user_space() {
    let tree = Decode::new(ELEMENTS.as_bytes()).svg_tree().unwrap();
    let shapes = tree.shapes();
    assert_eq!(shapes.len(), 2);
    assert_eq!(shapes[0].id.as_deref(), Some("red"));
    assert_eq!(shapes[0].fill, Some(imagia::SvgPaint::Color([255, 0, 0, 255])));
    assert_eq!(shapes[0].stroke, Some(imagia::SvgPaint::Color([0, 0, 255, 255])));
    assert_eq!(shapes[0].stroke_width, 4.0);
    assert!(shapes[0].path_data().starts_with("M 40 10 L 50 10"));
}

#[test]
fn render_onto_places_tiles_on_a_sheet() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    let mut sheet = imagia::Image::from_u8(30, 10, imagia::ColorType::Rgba, vec![0; 30 * 10 * 4]).unwrap();
    let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    tree.render_onto(&mut sheet, 0, 0, 10, 10, identity).unwrap();
    tree.render_onto(&mut sheet, 15, 0, 10, 10, identity).unwrap();
    tree.render_onto(&mut sheet, 25, -3, 10, 10, identity).unwrap();
    assert_eq!(rgba(&sheet, 5, 5), [255, 0, 0, 255]);
    assert_eq!(rgba(&sheet, 12, 5), [0, 0, 0, 0]);
    assert_eq!(rgba(&sheet, 20, 5), [255, 0, 0, 255]);
    assert_eq!(rgba(&sheet, 29, 2), [255, 0, 0, 255]);
    assert_eq!(rgba(&sheet, 29, 8), [0, 0, 0, 0]);
    let mut rgb = imagia::Image::from_u8(2, 2, imagia::ColorType::Rgb, vec![0; 12]).unwrap();
    assert!(tree.render_onto(&mut rgb, 0, 0, 2, 2, identity).is_err());
}

#[test]
fn colors_are_listed_and_mapped() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><defs><linearGradient id="g"><stop offset="0" stop-color="#00f"/><stop offset="1" stop-color="#0f0"/></linearGradient></defs><rect width="5" height="10" fill="#f00" stroke="#f00"/><rect x="5" width="5" height="10" fill="url(#g)"/></svg>"##;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    assert_eq!(
        tree.colors(),
        vec![[255, 0, 0, 255], [0, 0, 255, 255], [0, 255, 0, 255]]
    );
    let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let image = tree
        .render_recoloured(10, 10, identity, |[r, g, b, a]| [b, g, r, a])
        .unwrap();
    assert_eq!(rgba(&image, 2, 5), [0, 0, 255, 255]);
    let plain = tree.render_with(10, 10, identity).unwrap();
    assert_eq!(rgba(&plain, 2, 5), [255, 0, 0, 255]);
}

#[test]
fn hit_testing_honours_clip_and_pointer_events() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
<clipPath id="c"><rect width="10" height="20"/></clipPath>
<rect id="clipped" width="40" height="20" fill="#00f" clip-path="url(#c)"/>
<rect id="none" x="20" width="10" height="10" fill="#f00" pointer-events="none"/>
<rect id="all" x="30" width="10" height="10" fill="none" pointer-events="all"/>
<rect id="plain" x="30" y="10" width="10" height="10" fill="none"/>
</svg>"##;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    assert_eq!(tree.element_at(5.0, 5.0).unwrap().id, "clipped");
    assert!(tree.element_at(15.0, 5.0).is_none());
    assert!(tree.element_at(25.0, 5.0).is_none());
    assert_eq!(tree.element_at(35.0, 5.0).unwrap().id, "all");
    assert!(tree.element_at(35.0, 15.0).is_none());
    assert_eq!(tree.elements_at(5.0, 5.0).len(), 1);
}

#[test]
fn pointer_events_separate_fill_and_stroke() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="20">
<rect id="stroke" x="2" y="2" width="16" height="16" fill="#f00" stroke-width="4" pointer-events="stroke"/>
<rect id="fill" x="22" y="2" width="16" height="16" fill="none" stroke="#00f" stroke-width="4" pointer-events="fill"/>
<rect id="hidden" x="42" y="2" width="16" height="16" fill="#f00" visibility="hidden" pointer-events="visiblePainted"/>
</svg>"##;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    assert!(tree.element_at(10.0, 10.0).is_none());
    assert_eq!(tree.element_at(2.0, 10.0).unwrap().id, "stroke");
    assert_eq!(tree.element_at(30.0, 10.0).unwrap().id, "fill");
    assert!(tree.element_at(22.0, 10.0).is_none() || tree.element_at(22.0, 10.0).unwrap().id == "fill");
    assert!(tree.element_at(50.0, 10.0).is_none());
}

#[test]
fn element_and_text_limits_can_be_lowered() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="1" height="1"/><rect width="1" height="1"/><rect width="1" height="1"/></svg>"#;
    Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let strict = SvgOptions {
        max_elements: Some(2),
        ..SvgOptions::default()
    };
    let err = Decode::new(svg.as_bytes()).svg_options(&strict).svg_tree().unwrap_err();
    assert!(matches!(err, imagia::Error::LimitExceeded { limit: 2, .. }), "{err:?}");
    let text = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text>abcdef</text></svg>"#;
    let strict = SvgOptions {
        max_text_chars: Some(3),
        ..SvgOptions::default()
    };
    Decode::new(text.as_bytes())
        .svg_options(&strict)
        .svg_tree()
        .unwrap_err();
}

fn clipped_by(shape: &str) -> imagia::Image {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="20" fill="#f00" style="clip-path: {shape}"/></svg>"##
    );
    Decode::new(svg.as_bytes()).svg_tree().unwrap().render().unwrap()
}

#[test]
fn css_shapes_clip() {
    let circle = clipped_by("circle(50%)");
    assert_eq!(rgba(&circle, 10, 10)[3], 255);
    assert_eq!(rgba(&circle, 1, 1)[3], 0);
    let inset = clipped_by("inset(5px 10px 0 0)");
    assert_eq!(rgba(&inset, 4, 7)[3], 255);
    assert_eq!(rgba(&inset, 4, 3)[3], 0);
    assert_eq!(rgba(&inset, 15, 10)[3], 0);
    let rounded = clipped_by("inset(0 round 8px)");
    assert_eq!(rgba(&rounded, 10, 10)[3], 255);
    assert_eq!(rgba(&rounded, 0, 0)[3], 0);
    let polygon = clipped_by("polygon(0 0, 100% 0, 0 100%)");
    assert_eq!(rgba(&polygon, 3, 3)[3], 255);
    assert_eq!(rgba(&polygon, 17, 17)[3], 0);
    let ellipse = clipped_by("ellipse(10px 5px at 50% 50%)");
    assert_eq!(rgba(&ellipse, 10, 10)[3], 255);
    assert_eq!(rgba(&ellipse, 10, 2)[3], 0);
    let path = clipped_by("path('M0 0 H10 V10 H0 Z')");
    assert_eq!(rgba(&path, 5, 5)[3], 255);
    assert_eq!(rgba(&path, 15, 15)[3], 0);
    let invalid = clipped_by("nonsense(3)");
    assert_eq!(rgba(&invalid, 1, 1)[3], 255);
}

#[test]
fn element_in_context_keeps_ancestor_effects() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><g opacity="0.5"><rect id="a" width="10" height="10" fill="#f00"/><rect id="b" x="10" width="10" height="10" fill="#00f"/></g></svg>"##;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let alone = tree.render_element("a", 20, 10, identity).unwrap();
    assert_eq!(rgba(&alone, 5, 5), [255, 0, 0, 255]);
    let in_context = tree.render_element_in_context("a", 20, 10, identity).unwrap();
    let [r, g, b, a] = rgba(&in_context, 5, 5);
    assert!(
        r == 255 && g == 0 && b == 0 && (127..=129).contains(&a),
        "{r} {g} {b} {a}"
    );
    assert_eq!(rgba(&in_context, 15, 5)[3], 0);
    tree.render_element_in_context("nope", 5, 5, identity).unwrap_err();
}

#[test]
fn forced_rendering_overrides_the_document() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle cx="5" cy="5" r="4" fill="#000" shape-rendering="crispEdges"/></svg>"##;
    let partial = |options: &SvgOptions| {
        let image = with(svg, options);
        let Pixels::U8(data) = image.pixels() else { panic!() };
        data.chunks(4).any(|p| p[3] != 0 && p[3] != 255)
    };
    assert!(!partial(&SvgOptions::default()));
    let forced = SvgOptions {
        force_shape_antialias: Some(true),
        ..SvgOptions::default()
    };
    assert!(partial(&forced));
}

#[test]
fn required_extensions_follow_the_options() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><switch><rect width="4" height="4" fill="#0f0" requiredExtensions="urn:x-test"/><rect width="4" height="4" fill="#f00"/></switch></svg>"##;
    assert_eq!(rgba(&with(svg, &SvgOptions::default()), 1, 1), [255, 0, 0, 255]);
    let known = SvgOptions {
        extensions: vec!["urn:x-test".into()],
        ..SvgOptions::default()
    };
    assert_eq!(rgba(&with(svg, &known), 1, 1), [0, 255, 0, 255]);
}

#[test]
fn filter_colours_are_listed_and_mapped() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="#00f"/></filter><rect width="10" height="10" fill="#f00" filter="url(#f)"/></svg>"##;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let colors = tree.colors();
    assert!(colors.contains(&[0, 0, 255, 255]) && colors.contains(&[255, 0, 0, 255]));
    let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let image = tree
        .render_recoloured(10, 10, identity, |[r, g, b, a]| [b, g, r, a])
        .unwrap();
    assert_eq!(rgba(&image, 5, 5), [255, 0, 0, 255]);
    assert_eq!(
        rgba(&tree.render_with(10, 10, identity).unwrap(), 5, 5),
        [0, 0, 255, 255]
    );
}

#[test]
fn tree_can_move_between_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<imagia::SvgTree>();
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    let size = std::thread::scope(|s| s.spawn(|| tree.render().unwrap().width()).join().unwrap());
    assert_eq!(size, 21);
}

#[test]
fn use_instances_are_listed_and_hit() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><defs><rect id="r" width="10" height="10" fill="red"/></defs><use id="u1" href="#r" x="5"/><use id="u2" href="#r" x="25"/></svg>"##;
    let tree = Decode::new(svg.as_bytes()).svg_tree().unwrap();
    let ids: Vec<String> = tree.elements().into_iter().map(|e| e.id).collect();
    assert!(ids.contains(&"u1".to_owned()) && ids.contains(&"u2".to_owned()));
    assert_eq!(tree.element_at(30.0, 5.0).map(|e| e.id).as_deref(), Some("u2"));
    assert_eq!(tree.element_at(10.0, 5.0).map(|e| e.id).as_deref(), Some("u1"));
}

#[test]
fn root_blend_mode_applies_over_the_background() {
    let svg = |style: &str| {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4" style="{style}"><rect width="4" height="4" fill="#ff8000"/></svg>"##
        )
    };
    let options = SvgOptions {
        background: Some([128, 192, 255, 255]),
        ..SvgOptions::default()
    };
    let multiplied = rgba(&with(&svg("mix-blend-mode:multiply"), &options), 1, 1);
    assert!(multiplied[0].abs_diff(128) <= 1 && multiplied[1].abs_diff(96) <= 1 && multiplied[2] == 0);
    assert_eq!(rgba(&with(&svg(""), &options), 1, 1), [255, 128, 0, 255]);
    let tree = Decode::new(svg("mix-blend-mode:multiply").as_bytes())
        .svg_options(&options)
        .svg_tree()
        .unwrap();
    let tiled = tree.render_with(4, 4, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]).unwrap();
    assert_eq!(rgba(&tiled, 1, 1), multiplied);
}

#[test]
fn css_color_4_notations_resolve_to_srgb() {
    let pixel = |fill: &str| {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" style="fill:{fill}"/></svg>"#
        );
        rgba(&Decode::new(svg.as_bytes()).run().unwrap(), 0, 0)
    };
    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2);
    assert!(near(pixel("rgb(255 0 0 / 50%)"), [255, 0, 0, 128]));
    assert!(near(pixel("rgb(100% 0% 0% / 0.5)"), [255, 0, 0, 128]));
    assert!(near(pixel("rebeccapurple"), [102, 51, 153, 255]));
    assert!(near(pixel("oklab(1 0 0)"), [255, 255, 255, 255]));
    assert!(near(pixel("oklch(0.628 0.2577 29.23)"), [255, 0, 0, 255]));
    assert!(near(pixel("lab(54.29% 80.8 69.89)"), [255, 0, 0, 255]));
    assert!(near(pixel("lch(54.29 106.84 40.85)"), [255, 0, 0, 255]));
    assert!(near(pixel("color(srgb 0 1 0 / 0.5)"), [0, 255, 0, 128]));
    assert!(near(pixel("color(display-p3 1 1 1)"), [255, 255, 255, 255]));
    assert!(near(pixel("color-mix(in srgb, red, blue)"), [128, 0, 128, 255]));
    assert!(near(pixel("color-mix(in srgb, red 25%, blue)"), [64, 0, 191, 255]));
    assert!(near(pixel("color-mix(in oklab, white, black)"), [99, 99, 99, 255]));
    assert!(near(pixel("light-dark(#0f0, #00f)"), [0, 255, 0, 255]));
    assert!(near(pixel("color-mix(in oklch, red, red)"), [255, 0, 0, 255]));
    assert!(near(pixel("nonsense(1 2 3)"), [0, 0, 0, 255]));
}

#[test]
fn math_functions_in_properties_are_folded() {
    let svg = |width: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><line x1="0" y1="20" x2="40" y2="20" style="--a:5px;stroke:#f00;stroke-width:{width}"/></svg>"#
        )
    };
    for width in [
        "calc(2px*5)",
        "min(10px, 50px)",
        "clamp(1px, 10px, 20px)",
        "calc(var(--a) * 2)",
    ] {
        let image = Decode::new(svg(width).as_bytes()).run().unwrap();
        assert_eq!(rgba(&image, 20, 16), [255, 0, 0, 255], "{width}");
        assert_eq!(rgba(&image, 20, 26)[3], 0, "{width}");
    }
}

const ARROW: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="2" fill="#00f"/></svg>"##;

#[test]
fn turned_drawing_turns_about_the_middle() {
    let tree = Decode::new(ARROW.as_bytes()).svg_tree().unwrap();
    let flat = tree.render_turned(20, 20, SvgFit::Contain, 0.0).unwrap();
    assert_eq!(
        flat.pixels(),
        tree.render_fit(20, 20, SvgFit::Contain).unwrap().pixels()
    );
    assert_eq!(rgba(&flat, 10, 1), [0, 0, 255, 255]);
    let quarter = tree.render_turned(20, 20, SvgFit::Contain, 90.0).unwrap();
    assert_eq!(rgba(&quarter, 18, 10), [0, 0, 255, 255]);
    assert_eq!(rgba(&quarter, 10, 1)[3], 0);
    let back = tree.render_turned(20, 20, SvgFit::Contain, -270.0).unwrap();
    assert_eq!(back.pixels(), quarter.pixels());
    let full = tree.render_turned(20, 20, SvgFit::Contain, 360.0).unwrap();
    assert_eq!(full.pixels(), flat.pixels());
}

#[test]
fn turned_size_holds_the_box() {
    use imagia::SvgTree;
    assert_eq!(SvgTree::turned_size(20, 10, 0.0), (20, 10));
    assert_eq!(SvgTree::turned_size(20, 10, 90.0), (20, 20));
    assert_eq!(SvgTree::turned_size(20, 10, 180.0), (20, 10));
    assert_eq!(SvgTree::turned_size(20, 10, 270.0), (20, 20));
    assert_eq!(SvgTree::turned_size(10, 10, 45.0), (16, 16));
    assert_eq!(SvgTree::turned_size(10, 10, -45.0), (16, 16));
}

#[test]
fn whole_turn_keeps_the_corners() {
    let tree = Decode::new(ARROW.as_bytes()).svg_tree().unwrap();
    let cut = tree.render_turned(20, 20, SvgFit::Stretch, 45.0).unwrap();
    let whole = tree.render_turned_whole(20, 20, SvgFit::Stretch, 45.0).unwrap();
    assert_eq!((cut.width(), cut.height()), (20, 20));
    assert_eq!((whole.width(), whole.height()), (30, 30));
    let alpha = |image: &imagia::Image| -> u32 {
        (0..image.height())
            .flat_map(|y| (0..image.width()).map(move |x| (x, y)))
            .map(|(x, y)| u32::from(rgba(image, x, y)[3]))
            .sum()
    };
    assert!(alpha(&whole) > alpha(&cut));
}

#[test]
fn fit_transform_is_what_render_fit_draws_with() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    let transform = tree.fit_transform(41, 40, SvgFit::Contain);
    assert_eq!(transform, [2.0, 0.0, 0.0, 2.0, 0.0, 10.0]);
    assert_eq!(
        tree.render_with(41, 40, transform).unwrap().pixels(),
        tree.render_fit(41, 40, SvgFit::Contain).unwrap().pixels()
    );
}

#[test]
fn half_turn_is_the_picture_upside_down() {
    let tree = Decode::new(SVG.as_bytes()).svg_tree().unwrap();
    let flat = tree.render_turned(41, 20, SvgFit::Contain, 0.0).unwrap();
    let half = tree.render_turned(41, 20, SvgFit::Contain, 180.0).unwrap();
    let Pixels::U8(flat) = flat.pixels() else {
        panic!("not 8-bit")
    };
    let Pixels::U8(half) = half.pixels() else {
        panic!("not 8-bit")
    };
    let reversed: Vec<u8> = flat.chunks(4).rev().flatten().copied().collect();
    assert_eq!(half, &reversed);
}
