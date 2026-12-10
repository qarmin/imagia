#![cfg(feature = "proc")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::proc::*;
use imgalifier::{ColorType, Image};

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
    let gradient = gray(16, 16, |x, _| (x * 8) as u8);
    let local = adaptive_threshold(&gradient, 3, 0).unwrap();
    assert_eq!(local.as_u8().unwrap().len(), 256);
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
fn corners_of_a_square() {
    let img = square(40, 40, 10, 10, 20);
    for corners in [
        harris_corners(&img, 0.04, 2, 0.2),
        fast_corners(&img, 50, true).unwrap(),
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
    assert!(fast_corners(&gray(40, 40, |_, _| 90), 20, true).unwrap().is_empty());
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
    }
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
