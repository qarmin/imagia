#![cfg(feature = "proc")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imagia::{ColorType, Image, proc::*};

fn gray(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Image {
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| f(x, y))
        .collect();
    Image::from_u8(w, h, ColorType::Gray, data).unwrap()
}

fn square(w: u32, h: u32, x0: u32, y0: u32, side: u32) -> Image {
    gray(w, h, |x, y| {
        if x >= x0 && x < x0 + side && y >= y0 && y < y0 + side {
            255
        } else {
            0
        }
    })
}

#[test]
fn erosion_shrinks_and_dilation_grows_a_square() {
    let img = square(20, 20, 5, 5, 6);
    let count = |i: &Image| i.as_u8().unwrap().iter().filter(|&&v| v > 0).count();
    assert_eq!(count(&erode(&img, Shape::Square, 1).unwrap()), 16);
    assert_eq!(count(&dilate(&img, Shape::Square, 1).unwrap()), 64);
    assert_eq!(count(&dilate(&img, Shape::Cross, 1).unwrap()), 36 + 24);
    assert_eq!(open(&img, Shape::Square, 1).unwrap(), img);
    assert_eq!(close(&img, Shape::Disk, 2).unwrap(), img);
    assert!(count(&morphological_gradient(&img, Shape::Square, 1).unwrap()) > 0);
}

#[test]
fn opening_removes_specks() {
    let mut img = square(20, 20, 5, 5, 8);
    img.as_u8_mut().unwrap()[2 * 20 + 15] = 255;
    let opened = open(&img, Shape::Square, 1).unwrap();
    assert_eq!(opened.as_u8().unwrap()[2 * 20 + 15], 0);
    assert_eq!(opened.as_u8().unwrap()[8 * 20 + 8], 255);
}

#[test]
fn components_and_contours() {
    let mut data = vec![0_u8; 30 * 10];
    for (x0, side) in [(2, 3), (10, 4)] {
        for y in 2..2 + side {
            for x in x0..x0 + side {
                data[y * 30 + x] = 255;
            }
        }
    }
    data[2 * 30 + 20] = 255;
    data[3 * 30 + 21] = 255;
    let img = Image::from_u8(30, 10, ColorType::Gray, data).unwrap();
    let eight = connected_components(&img, Connectivity::Eight);
    let four = connected_components(&img, Connectivity::Four);
    assert_eq!((eight.count, four.count), (3, 4));
    let stats = eight.stats();
    assert_eq!((stats[0].area, stats[0].x, stats[0].width), (9, 2, 3));
    assert_eq!(stats[1].centroid, (11.5, 3.5));
    let contours = find_contours(&img);
    assert_eq!(contours.len(), 3);
    assert_eq!(contours[0].points.len(), 8);
    assert_eq!(contours[1].points.len(), 12);
    assert_eq!(contours[2].points.len(), 2);
}

#[test]
fn distance_transform_of_a_square() {
    let img = square(11, 11, 2, 2, 7);
    let map = distance_transform(&img);
    assert_eq!(map.get(0, 0), 0.0);
    assert_eq!(map.get(2, 2), 1.0);
    assert_eq!(map.get(5, 5), 4.0);
    let diagonal = gray(5, 5, |x, y| if (x, y) == (0, 0) { 0 } else { 255 });
    assert!((distance_transform(&diagonal).get(3, 4) - 5.0).abs() < 1e-5);
    assert_eq!(distance_transform_parallel(&img, 3), map);
    assert_eq!(
        squared_distance_transform_parallel(&img, 3),
        squared_distance_transform(&img)
    );
}

#[test]
fn integral_image_sums() {
    let img = gray(6, 5, |x, y| (x + 10 * y) as u8);
    let integral = IntegralImage::new(&img);
    let brute: u64 = (1..4)
        .flat_map(|y| (2..5).map(move |x| u64::from((x + 10 * y) as u8)))
        .sum();
    assert_eq!(integral.sum(2, 1, 3, 3), brute);
    assert_eq!(
        integral.sum(4, 3, 10, 10),
        (4..6)
            .flat_map(|x| (3..5).map(move |y| u64::from((x + 10 * y) as u8)))
            .sum()
    );
}

#[test]
fn otsu_splits_two_levels() {
    let img = gray(10, 10, |x, _| if x < 5 { 40 } else { 200 });
    let level = otsu_level(&img);
    assert!((40..200).contains(&level));
    let mask = threshold_otsu(&img).unwrap();
    assert_eq!(mask.as_u8().unwrap()[0], 0);
    assert_eq!(mask.as_u8().unwrap()[9], 255);
    assert_eq!(threshold_otsu_parallel(&img, 3).unwrap(), mask);
    assert_eq!(
        threshold_value_parallel(&img, 100, 2).unwrap(),
        threshold_value(&img, 100).unwrap()
    );
    let gradient = gray(16, 16, |x, _| (x * 8) as u8);
    let local = adaptive_threshold(&gradient, 3, 0).unwrap();
    assert_eq!(local.as_u8().unwrap().len(), 256);
    assert_eq!(adaptive_threshold_parallel(&gradient, 3, 0, 3).unwrap(), local);
}

#[test]
fn warp_translation_and_rotation() {
    let img = square(20, 20, 4, 4, 4);
    let moved = warp(
        &img,
        &Projection::translation(5.0, 3.0),
        Interpolation::Nearest,
        (20, 20),
        &[0],
    )
    .unwrap();
    assert_eq!(moved, square(20, 20, 9, 7, 4));
    let turned = warp(
        &img,
        &Projection::rotation_about(std::f64::consts::PI, 10.0, 10.0),
        Interpolation::Nearest,
        (20, 20),
        &[0],
    )
    .unwrap();
    assert_eq!(turned, square(20, 20, 12, 12, 4));
    let same = warp(&img, &Projection::IDENTITY, Interpolation::Bilinear, (20, 20), &[]).unwrap();
    assert_eq!(same, img);
}

#[test]
fn projection_from_points_maps_the_corners() {
    let from = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    let to = [(1.0, 2.0), (12.0, 1.0), (9.0, 11.0), (-1.0, 8.0)];
    let p = Projection::from_points(from, to).unwrap();
    for (f, t) in from.iter().zip(&to) {
        let (x, y) = p.apply(f.0, f.1);
        assert!((x - t.0).abs() < 1e-6 && (y - t.1).abs() < 1e-6);
    }
    let back = p.inverse().unwrap().apply(to[2].0, to[2].1);
    assert!((back.0 - 10.0).abs() < 1e-6 && (back.1 - 10.0).abs() < 1e-6);
}

#[test]
fn canvas_draws_and_clips() {
    let base = gray(20, 20, |_, _| 0);
    let mut canvas = Canvas::new(&base);
    canvas.line((2, 3), (15, 3), &[255]);
    canvas.fill_rect(5, 8, 4, 4, &[100]);
    canvas.fill_circle((14, 14), 3, &[200]);
    canvas.put(-5, 40, &[255]);
    canvas.fill_polygon(&[(1, 15), (6, 15), (3, 19)], &[50]);
    let out = canvas.into_image().unwrap();
    let px = out.as_u8().unwrap();
    assert!((2..=15).all(|x| px[3 * 20 + x] == 255));
    assert_eq!(px[3 * 20 + 16], 0);
    assert_eq!(px[9 * 20 + 6], 100);
    assert_eq!(px[14 * 20 + 14], 200);
    assert_eq!(px[16 * 20 + 3], 50);
}

#[test]
fn canny_finds_the_edge_of_a_square() {
    let img = square(40, 40, 10, 10, 20);
    let edges = canny(&img, 100.0, 300.0, 1.0).unwrap();
    let px = edges.as_u8().unwrap();
    assert!(px[20 * 40 + 9..20 * 40 + 12].contains(&255));
    assert_eq!(px[20 * 40 + 20], 0);
    assert_eq!(px[2 * 40 + 2], 0);
}

#[test]
fn parallel_canny_matches_serial() {
    let img = square(60, 50, 10, 10, 30);
    let serial = canny(&img, 100.0, 300.0, 1.0).unwrap();
    let threaded = canny_parallel(&img, 100.0, 300.0, 1.0, 4).unwrap();
    assert_eq!(serial.as_u8().unwrap(), threaded.as_u8().unwrap());
}

#[test]
fn corners_of_a_square() {
    let img = square(40, 40, 10, 10, 20);
    for corners in [
        harris_corners(&img, 0.04, 2, 0.2),
        fast_corners(&img, 50, true).unwrap(),
        fast_corners_parallel(&img, 50, true, 4).unwrap(),
    ] {
        assert!(!corners.is_empty());
        for c in &corners {
            let near = |v: u32, edge: u32| v.abs_diff(edge) <= 3;
            assert!(
                (near(c.x, 10) || near(c.x, 29)) && (near(c.y, 10) || near(c.y, 29)),
                "{c:?}"
            );
        }
    }
    assert_eq!(
        fast_corners(&img, 50, false).unwrap(),
        fast_corners_parallel(&img, 50, false, 3).unwrap()
    );
    assert!(fast_corners(&gray(40, 40, |_, _| 90), 20, true).unwrap().is_empty());
    assert_eq!(
        harris_corners_parallel(&img, 0.04, 2, 0.2, 3),
        harris_corners(&img, 0.04, 2, 0.2)
    );
}

#[test]
fn hough_finds_a_horizontal_and_a_vertical_line() {
    let img = gray(50, 50, |x, y| if y == 20 || x == 35 { 255 } else { 0 });
    let lines = hough_lines(&img, 180, 40).unwrap();
    assert!(lines.iter().any(|l| l.theta.abs() < 0.02 && (l.rho - 35.0).abs() < 1.5));
    assert!(
        lines
            .iter()
            .any(|l| (l.theta - std::f32::consts::FRAC_PI_2).abs() < 0.02 && (l.rho - 20.0).abs() < 1.5)
    );
}

#[test]
fn template_matching_locates_the_patch() {
    let img = gray(40, 30, |x, y| ((x * 37 + y * 91 + x * y * 7) % 251) as u8);
    let mut data = Vec::new();
    for y in 12..20 {
        for x in 22..30 {
            data.push(((x * 37 + y * 91 + x * y * 7) % 251) as u8);
        }
    }
    let template = Image::from_u8(8, 8, ColorType::Gray, data).unwrap();
    for method in [
        TemplateMethod::SumSquaredDiff,
        TemplateMethod::NormalizedCrossCorrelation,
    ] {
        let map = match_template(&img, &template, method).unwrap();
        assert_eq!((map.width, map.height), (33, 23));
        let (x, y, _) = map.best();
        assert_eq!((x, y), (22, 12), "{method:?}");
        let parallel = match_template_parallel(&img, &template, method, 4).unwrap();
        assert_eq!(parallel, map);
    }
}

#[test]
fn fft_template_matching_agrees_with_brute_force() {
    let img = gray(45, 33, |x, y| ((x * 37 + y * 91 + x * y * 7) % 251) as u8);
    let template = gray(9, 7, |x, y| ((x * 37 + y * 91 + x * y * 7 + 5) % 251) as u8);
    for method in [
        TemplateMethod::SumSquaredDiff,
        TemplateMethod::NormalizedCrossCorrelation,
    ] {
        let brute = match_template(&img, &template, method).unwrap();
        let fast = match_template_fft(&img, &template, method).unwrap();
        assert_eq!((fast.width, fast.height), (brute.width, brute.height));
        let scale = brute.data.iter().fold(1.0_f32, |m, v| m.max(v.abs()));
        for (a, b) in fast.data.iter().zip(&brute.data) {
            assert!((a - b).abs() <= scale * 1e-4, "{method:?}: {a} vs {b}");
        }
    }
    match_template_fft(&template, &img, TemplateMethod::SumSquaredDiff).unwrap_err();
}

#[test]
fn convex_hull_and_simplified_contour() {
    let img = square(20, 20, 3, 4, 9);
    let contour = &find_contours(&img)[0];
    let hull = contour.convex_hull();
    assert_eq!(hull.len(), 4);
    for corner in [(3, 4), (11, 4), (11, 12), (3, 12)] {
        assert!(hull.contains(&corner));
    }
    assert_eq!(hull[0], (3, 4));
    assert_eq!(hull[1], (11, 4));
    assert_eq!(contour.simplify(0.5).len(), 4);
    assert_eq!(convex_hull(&[(1, 1), (1, 1)]), vec![(1, 1)]);
    assert_eq!(convex_hull(&[(0, 0), (2, 0), (1, 1), (1, 0)]).len(), 3);
}

#[test]
fn warp_with_closure_matches_translation() {
    let img = square(20, 20, 4, 4, 4);
    let moved = warp_with(&img, |x, y| (x - 5.0, y - 3.0), Interpolation::Nearest, (20, 20), &[0]).unwrap();
    assert_eq!(moved, square(20, 20, 9, 7, 4));
}

#[test]
fn rotate_no_crop_grows_the_canvas() {
    let img = square(20, 10, 0, 0, 10);
    let quarter = rotate_about_center_no_crop(&img, std::f64::consts::FRAC_PI_2, Interpolation::Nearest, &[0]).unwrap();
    assert_eq!((quarter.width(), quarter.height()), (10, 20));
    let count = |i: &Image| i.as_u8().unwrap().iter().filter(|&&v| v > 0).count();
    assert_eq!(count(&quarter), 100);
    let diagonal =
        rotate_about_center_no_crop(&img, std::f64::consts::FRAC_PI_4, Interpolation::Bilinear, &[0]).unwrap();
    assert_eq!((diagonal.width(), diagonal.height()), (22, 22));
    let parallel =
        rotate_about_center_no_crop_parallel(&img, std::f64::consts::FRAC_PI_4, Interpolation::Bilinear, &[0], 3)
            .unwrap();
    assert_eq!(parallel, diagonal);
}

#[test]
fn map_helpers_and_separable_filter() {
    let img = gray(6, 4, |x, y| (x * 10 + y) as u8);
    let inverted = map_samples(&img, |v| 255 - v).unwrap();
    assert_eq!(inverted.as_u8().unwrap()[0], 255);
    let coords = map_pixels(&img, |x, y, _, out| out[0] = (x + y) as u16).unwrap();
    assert_eq!(coords.as_u8().unwrap()[6 + 2], 3);
    let parallel = map_pixels_parallel(&img, 3, |x, y, _, out| out[0] = (x + y) as u16).unwrap();
    assert_eq!(parallel, coords);
    assert_eq!(map_samples_parallel(&img, 3, |v| 255 - v).unwrap(), inverted);
    let sum = zip_samples(&img, &inverted, |a, b| a + b).unwrap();
    assert_eq!(zip_samples_parallel(&img, &inverted, 3, |a, b| a + b).unwrap(), sum);
    assert!(sum.as_u8().unwrap().iter().all(|&v| v == 255));
    let same = separable_filter(&img, &[0.0, 1.0, 0.0], &[1.0]).unwrap();
    assert_eq!(same, img);
    let flat = gray(8, 8, |_, _| 90);
    let blurred = separable_filter(&flat, &[0.25, 0.5, 0.25], &[0.25, 0.5, 0.25]).unwrap();
    assert_eq!(blurred, flat);
    separable_filter(&img, &[0.5, 0.5], &[1.0]).unwrap_err();
    let (k, v) = ([0.1, 0.2, 0.4, 0.2, 0.1], [0.25, 0.5, 0.25]);
    assert_eq!(
        separable_filter_parallel(&img, &k, &v, 3).unwrap(),
        separable_filter(&img, &k, &v).unwrap()
    );
}

#[test]
fn masked_template_ignores_masked_out_pixels() {
    let value = |x: u32, y: u32| ((x * x * 31 + y * y * 17 + x * y * 5) % 251) as u8;
    let image = gray(30, 30, value);
    let mask = gray(6, 6, |x, _| if x < 3 { 255 } else { 0 });
    let (px, py) = (9_u32, 11_u32);
    let cut = gray(6, 6, |x, y| if x < 3 { value(x + px, y + py) } else { 250 });
    let map = match_template_with_mask(&image, &cut, &mask, TemplateMethod::SumSquaredDiff).unwrap();
    let (bx, by, score) = map.best();
    assert_eq!((bx, by), (px as usize, py as usize));
    assert_eq!(score, 0.0);
    match_template_with_mask(&image, &cut, &gray(5, 5, |_, _| 0), TemplateMethod::SumSquaredDiff).unwrap_err();
}

#[test]
fn canvas_opacity_blends() {
    let base = gray(4, 4, |_, _| 100);
    let mut canvas = Canvas::new(&base);
    canvas.set_opacity(0.5);
    canvas.put(1, 1, &[200]);
    canvas.fill_rect(2, 2, 1, 1, &[0]);
    let out = canvas.into_image().unwrap();
    let px = out.as_u8().unwrap();
    assert_eq!(px[4 + 1], 150);
    assert_eq!(px[2 * 4 + 2], 50);
    assert_eq!(px[0], 100);
}

#[test]
fn canvas_antialiased_lines_and_bezier() {
    let base = gray(30, 30, |_, _| 0);
    let mut canvas = Canvas::new(&base);
    canvas.line_aa((2.0, 3.0), (20.0, 3.0), &[200]);
    canvas.line_aa((2.0, 10.0), (20.0, 15.5), &[200]);
    canvas.line_aa((25.0, 2.0), (25.0, 20.0), &[200]);
    canvas.cubic_bezier_aa((2.0, 28.0), (8.0, 18.0), (20.0, 18.0), (28.0, 28.0), &[255]);
    canvas.cubic_bezier((2.0, 28.0), (8.0, 20.0), (20.0, 20.0), (28.0, 28.0), &[100]);
    let px = canvas.into_image().unwrap().as_u8().unwrap().to_vec();
    assert!((5..18).all(|x| px[3 * 30 + x] == 200 && px[2 * 30 + x] == 0 && px[4 * 30 + x] == 0));
    assert!((5..18).all(|x| {
        let column = (9..17).map(|y| u32::from(px[y * 30 + x])).sum::<u32>();
        (180..=220).contains(&column)
    }));
    assert!((6..18).all(|y| px[y * 30 + 25] == 200));
    assert!(px[3 * 30 + 2] > 0 && px[3 * 30 + 2] < 200);
    assert_eq!(px[28 * 30 + 2], 100);
}

#[test]
fn canvas_fill_polygon_aa_covers_fractional_edges() {
    let base = gray(20, 20, |_, _| 0);
    let mut canvas = Canvas::new(&base);
    canvas.fill_polygon_aa(&[(2.0, 2.0), (10.5, 2.0), (10.5, 10.0), (2.0, 10.0)], &[200]);
    let px = canvas.into_image().unwrap().as_u8().unwrap().to_vec();
    assert_eq!(px[5 * 20 + 5], 200);
    assert_eq!(px[5 * 20 + 10], 100);
    assert_eq!(px[5 * 20 + 11], 0);
    assert_eq!(px[10 * 20 + 5], 0);
}

#[test]
fn local_binary_patterns_of_gradient_and_flat_image() {
    let flat = gray(5, 5, |_, _| 7);
    assert!(
        local_binary_patterns(&flat)
            .unwrap()
            .as_u8()
            .unwrap()
            .iter()
            .all(|&v| v == 255)
    );
    let ramp = gray(5, 5, |x, _| (x * 40) as u8);
    let codes = local_binary_patterns(&ramp).unwrap();
    let center = codes.as_u8().unwrap()[2 * 5 + 2];
    assert_eq!(center, 0b0011_1110);
    let hist = lbp_histogram(&ramp);
    assert_eq!(hist.len(), 256);
    assert_eq!(hist.iter().sum::<u32>(), 25);
    assert_eq!(hist[usize::from(center)], 20);
}

#[test]
fn hog_descriptor_length_and_orientation() {
    let options = HogOptions::default();
    let horizontal_edge = gray(32, 32, |_, y| if y < 16 { 0 } else { 255 });
    let desc = hog(&horizontal_edge, &options).unwrap();
    assert_eq!(desc.len(), 3 * 3 * 2 * 2 * 9);
    let mut totals = [0.0_f32; 9];
    for (i, v) in desc.iter().enumerate() {
        totals[i % 9] += v;
    }
    let strongest = totals.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
    assert_eq!(strongest, 4);
    let flat = hog(&gray(32, 32, |_, _| 9), &options).unwrap();
    assert!(flat.iter().all(|&v| v == 0.0));
    hog(&gray(8, 8, |_, _| 0), &options).unwrap_err();
}

#[test]
fn haar_features_on_known_patterns() {
    let img = gray(6, 6, |x, y| (if x < 3 { 10 } else { 0 }) + u8::from(y < 3));
    let integral = IntegralImage::new(&img);
    assert_eq!(haar_feature(&integral, HaarKind::TwoHorizontal, 0, 0, 6, 6), 9 * 10 * 2);
    assert_eq!(haar_feature(&integral, HaarKind::TwoVertical, 0, 0, 6, 6), 18);
    let bars = gray(6, 6, |x, _| if (x / 2) % 2 == 1 { 0 } else { 5 });
    let integral = IntegralImage::new(&bars);
    assert_eq!(
        haar_feature(&integral, HaarKind::ThreeHorizontal, 0, 0, 6, 6),
        5 * 12 + 5 * 12
    );
    let checker = gray(4, 4, |x, y| u8::from((x < 2) == (y < 2)));
    let integral = IntegralImage::new(&checker);
    assert_eq!(haar_feature(&integral, HaarKind::Four, 0, 0, 4, 4), 8);
}

#[test]
fn brief_descriptors_are_deterministic_and_comparable() {
    let textured = |dx: u32| {
        gray(80, 80, move |x, y| {
            let (x, y) = (x + dx, y);
            ((x * 37 + y * 91 + (x * y) % 17 * 13) % 256) as u8
        })
    };
    let (a, b) = (textured(0), textured(0));
    let points = [(40, 40), (3, 40), (50, 30)];
    let options = BriefOptions::default();
    let da = brief_descriptors(&a, &points, &options).unwrap();
    assert!(da[1].is_none());
    let db = brief_descriptors(&b, &points, &options).unwrap();
    assert_eq!(da, db);
    let first = da[0].clone().unwrap();
    assert_eq!(first.len(), 32);
    assert_eq!(descriptor_distance(&first, &first), 0);
    let other = da[2].clone().unwrap();
    assert!(descriptor_distance(&first, &other) > 30);
    let matches = match_descriptors(std::slice::from_ref(&first), &[other, first.clone()], 10);
    assert_eq!(matches, vec![Some((1, 0))]);
}

#[test]
fn oriented_brief_survives_rotation() {
    let size = 90_u32;
    let texture = |x: u32, y: u32| ((x * 37 + y * 91 + (x * y) % 17 * 13 + x / 7 * 29) % 256) as u8;
    let original = gray(size, size, texture);
    let rotated = gray(size, size, |x, y| texture(y, size - 1 - x));
    let (kx, ky) = (40, 50);
    let options = BriefOptions::default();
    let a = oriented_brief_descriptors(&original, &[(kx, ky)], &options).unwrap()[0]
        .clone()
        .unwrap();
    let b = oriented_brief_descriptors(&rotated, &[(size - 1 - ky, kx)], &options).unwrap()[0]
        .clone()
        .unwrap();
    assert!(
        descriptor_distance(&a.bits, &b.bits) < 16,
        "{}",
        descriptor_distance(&a.bits, &b.bits)
    );
    let plain = brief_descriptors(&rotated, &[(size - 1 - ky, kx)], &options).unwrap()[0]
        .clone()
        .unwrap();
    assert!(descriptor_distance(&a.bits, &plain) > 60);
    assert!(oriented_brief_descriptors(&original, &[(5, 5)], &options).unwrap()[0].is_none());
}

#[test]
fn parallel_morphology_matches_serial() {
    let img = square(40, 33, 5, 5, 9);
    for threads in [1, 3, 0] {
        assert_eq!(
            dilate_parallel(&img, Shape::Disk, 2, threads).unwrap(),
            dilate(&img, Shape::Disk, 2).unwrap()
        );
        assert_eq!(
            erode_parallel(&img, Shape::Square, 1, threads).unwrap(),
            erode(&img, Shape::Square, 1).unwrap()
        );
        assert_eq!(
            open_parallel(&img, Shape::Disk, 1, threads).unwrap(),
            open(&img, Shape::Disk, 1).unwrap()
        );
        assert_eq!(
            close_parallel(&img, Shape::Disk, 1, threads).unwrap(),
            close(&img, Shape::Disk, 1).unwrap()
        );
        assert_eq!(
            morphological_gradient_parallel(&img, Shape::Square, 1, threads).unwrap(),
            morphological_gradient(&img, Shape::Square, 1).unwrap()
        );
        assert_eq!(
            top_hat_parallel(&img, Shape::Disk, 1, threads).unwrap(),
            top_hat(&img, Shape::Disk, 1).unwrap()
        );
        assert_eq!(
            black_hat_parallel(&img, Shape::Disk, 1, threads).unwrap(),
            black_hat(&img, Shape::Disk, 1).unwrap()
        );
    }
}

#[test]
fn parallel_hog_and_lbp_match_serial() {
    let image = gray(40, 40, |x, y| ((x * 7 + y * 13) % 256) as u8);
    let options = HogOptions::default();
    assert_eq!(
        hog(&image, &options).unwrap(),
        hog_parallel(&image, &options, 4).unwrap()
    );
    assert_eq!(lbp_histogram(&image), lbp_histogram_parallel(&image, 4));
    assert_eq!(
        local_binary_patterns(&image).unwrap().as_u8().unwrap(),
        local_binary_patterns_parallel(&image, 4).unwrap().as_u8().unwrap()
    );
}

#[test]
fn warp_parallel_matches_serial() {
    let img = square(30, 20, 4, 4, 8);
    let transform = Projection::rotation(0.3);
    for interpolation in [Interpolation::Nearest, Interpolation::Bilinear] {
        let serial = warp(&img, &transform, interpolation, (30, 20), &[7]).unwrap();
        let parallel = warp_parallel(&img, &transform, interpolation, (30, 20), &[7], 3).unwrap();
        assert_eq!(serial, parallel);
    }
}
