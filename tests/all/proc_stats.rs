#![cfg(feature = "proc")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Image, proc::*};

fn gray(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Image {
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| f(x, y))
        .collect();
    Image::from_u8(w, h, ColorType::Gray, data).unwrap()
}

#[test]
fn gradients_of_a_vertical_step() {
    let step = gray(6, 4, |x, _| if x < 3 { 0 } else { 100 });
    let sobel = gradients(&step, GradientKernel::Sobel);
    let scharr = gradients(&step, GradientKernel::Scharr);
    let prewitt = gradients(&step, GradientKernel::Prewitt);
    let at = |p: &Plane, x: usize, y: usize| p.data[y * 6 + x];
    assert_eq!(at(&sobel.gx, 3, 1), 400.0);
    assert_eq!(at(&scharr.gx, 3, 1), 1600.0);
    assert_eq!(at(&prewitt.gx, 3, 1), 300.0);
    assert_eq!(at(&sobel.gx, 0, 1), 0.0);
    assert!(sobel.gy.data.iter().all(|&v| v == 0.0));
    assert_eq!(at(&sobel.magnitude(), 2, 2), 400.0);
    let image = sobel.magnitude().abs_to_image(8).unwrap();
    assert_eq!(image.as_u8().unwrap()[3], 255);
}

#[test]
fn laplacian_sharpen_and_translate() {
    let flat = gray(5, 5, |_, _| 77);
    assert!(laplacian_filter(&flat).data.iter().all(|&v| v == 0.0));
    assert_eq!(sharpen3x3(&flat).unwrap(), flat);
    let dot = gray(5, 5, |x, y| if (x, y) == (2, 2) { 10 } else { 0 });
    let lap = laplacian_filter(&dot);
    assert_eq!(lap.data[2 * 5 + 2], -40.0);
    assert_eq!(lap.data[2 * 5 + 1], 10.0);
    let moved = translate(&dot, 1, -1).unwrap();
    assert_eq!(moved.as_u8().unwrap()[5 + 3], 10);
    assert_eq!(moved.as_u8().unwrap().iter().filter(|&&v| v != 0).count(), 1);
    assert_eq!(
        translate(&dot, 9, 0)
            .unwrap()
            .as_u8()
            .unwrap()
            .iter()
            .filter(|&&v| v != 0)
            .count(),
        0
    );
}

#[test]
fn histograms_percentiles_and_stretching() {
    let ramp = gray(10, 10, |x, _| (x * 10 + 50) as u8);
    let cumulative = cumulative_histogram(&ramp);
    assert_eq!(cumulative[0][49], 0);
    assert_eq!(cumulative[0][50], 10);
    assert_eq!(cumulative[0][255], 100);
    assert_eq!(percentile(&ramp, 0.0).unwrap(), 0);
    assert_eq!(percentile(&ramp, 50.0).unwrap(), 90);
    assert_eq!(percentile(&ramp, 100.0).unwrap(), 140);
    percentile(&ramp, 101.0).unwrap_err();
    let stretched = stretch_contrast(&ramp, 50, 140).unwrap();
    let values = stretched.as_u8().unwrap();
    assert_eq!((values[0], values[9]), (0, 255));
    stretch_contrast(&ramp, 10, 10).unwrap_err();
    assert_eq!(stretch_contrast_parallel(&ramp, 50, 140, 3).unwrap(), stretched);
    let dot = gray(7, 6, |x, y| (x * 10 + y) as u8);
    for (dx, dy) in [(1, -1), (-3, 2), (9, 0)] {
        assert_eq!(
            translate_parallel(&dot, dx, dy, 3).unwrap(),
            translate(&dot, dx, dy).unwrap()
        );
    }
}

#[test]
fn error_metrics_and_noise() {
    let a = gray(8, 8, |x, y| (x * y) as u8);
    assert_eq!(rmse(&a, &a).unwrap(), 0.0);
    assert!(psnr(&a, &a).unwrap().is_infinite());
    let shifted = gray(8, 8, |x, y| (x * y) as u8 + 2);
    assert!((rmse(&a, &shifted).unwrap() - 2.0).abs() < 1e-9);
    let expected = 10.0 * (255.0f64 * 255.0 / 4.0).log10();
    assert!((psnr(&a, &shifted).unwrap() - expected).abs() < 1e-9);
    rmse(&a, &gray(4, 4, |_, _| 0)).unwrap_err();

    let flat = gray(64, 64, |_, _| 128);
    let noisy = gaussian_noise(&flat, 0.0, 10.0, 7).unwrap();
    assert_eq!(noisy, gaussian_noise(&flat, 0.0, 10.0, 7).unwrap());
    assert_ne!(noisy, gaussian_noise(&flat, 0.0, 10.0, 8).unwrap());
    let measured = rmse(&flat, &noisy).unwrap();
    assert!((measured - 10.0).abs() < 1.0, "{measured}");
    let spots = salt_and_pepper_noise(&flat, 0.1, 3).unwrap();
    let changed = spots.as_u8().unwrap().iter().filter(|&&v| v != 128).count();
    assert!((300..520).contains(&changed), "{changed}");
    assert!(spots.as_u8().unwrap().iter().all(|&v| matches!(v, 0 | 128 | 255)));
    salt_and_pepper_noise(&flat, 2.0, 3).unwrap_err();
}

#[test]
fn threshold_types() {
    let ramp = gray(4, 1, |x, _| (x * 60) as u8);
    let run = |kind| threshold(&ramp, 100, kind).unwrap().as_u8().unwrap().to_vec();
    assert_eq!(run(ThresholdType::Binary), [0, 0, 255, 255]);
    assert_eq!(run(ThresholdType::BinaryInverse), [255, 255, 0, 0]);
    assert_eq!(run(ThresholdType::Truncate), [0, 60, 100, 100]);
    assert_eq!(run(ThresholdType::ToZero), [0, 0, 120, 180]);
    assert_eq!(run(ThresholdType::ToZeroInverse), [0, 60, 0, 0]);
}

#[test]
fn kapur_splits_two_populations() {
    let two = gray(10, 10, |x, _| if x < 5 { 40 } else { 200 });
    let level = kapur_level(&two);
    assert!((40..200).contains(&level), "{level}");
}

#[test]
fn match_histogram_to_itself_and_to_a_bright_target() {
    let ramp = gray(16, 16, |x, y| (x * 16 + y) as u8);
    assert_eq!(match_histogram(&ramp, &ramp).unwrap(), ramp);
    let bright = gray(16, 16, |x, y| 128 + u32::midpoint(x * 16, y) as u8);
    let matched = match_histogram(&ramp, &bright).unwrap();
    assert!(matched.as_u8().unwrap().iter().all(|&v| v >= 127));
    assert_eq!(match_histogram_parallel(&ramp, &bright, 3).unwrap(), matched);
}

#[test]
fn integral_variance_matches_direct() {
    let image = gray(7, 5, |x, y| (x * 31 + y * 17) as u8 % 50);
    let integral = IntegralImage::new(&image);
    let values: Vec<f64> = (1..4)
        .flat_map(|y| (2..6).map(move |x| (x, y)))
        .map(|(x, y)| f64::from(image.as_u8().unwrap()[(y * 7 + x) as usize]))
        .collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
    assert!((integral.variance(2, 1, 4, 3) - variance).abs() < 1e-9);
    assert_eq!(
        integral.sum_squares(2, 1, 4, 3) as f64,
        values.iter().map(|v| v * v).sum::<f64>()
    );
}

#[test]
fn local_maxima_and_suppression() {
    let image = gray(6, 4, |x, y| match (x, y) {
        (1, 1) => 90,
        (4 | 5, 2) => 70,
        _ => 10,
    });
    let peaks = local_maxima(&image, 1);
    assert_eq!(
        peaks,
        vec![Peak { x: 1, y: 1, value: 90 }, Peak { x: 4, y: 2, value: 70 }]
    );
    let suppressed = suppress_non_maximum(&image, 1).unwrap();
    let data = suppressed.as_u8().unwrap();
    assert_eq!(data[6 + 1], 90);
    assert_eq!(data[2 * 6 + 4], 70);
    assert_eq!(data[2 * 6 + 5], 0);
    assert_eq!(data.iter().filter(|&&v| v != 0).count(), 2);
}

#[test]
fn flood_fill_stops_at_a_wall() {
    let img = gray(6, 4, |x, _| if x == 3 { 200 } else { 10 });
    let filled = flood_fill(&img, 0, 0, &[77], 0).unwrap();
    let px = filled.as_u8().unwrap();
    assert_eq!(px[0], 77);
    assert_eq!(px[2], 77);
    assert_eq!(px[3], 200);
    assert_eq!(px[4], 10);
    let tolerant = flood_fill(&img, 0, 0, &[77], 255).unwrap();
    assert!(tolerant.as_u8().unwrap().iter().all(|&v| v == 77));
    flood_fill(&img, 9, 0, &[1], 0).unwrap_err();
    flood_fill(&img, 0, 0, &[1, 2], 0).unwrap_err();
}

#[test]
fn bilateral_filter_keeps_edges_and_smooths_noise() {
    let img = gray(16, 8, |x, y| {
        let base = if x < 8 { 40 } else { 200 };
        base + ((x + y) % 2) as u8 * 6
    });
    let out = bilateral_filter(&img, 2, 20.0, 2.0).unwrap();
    let px = out.as_u8().unwrap();
    let at = |x: usize, y: usize| i32::from(px[y * 16 + x]);
    assert!((at(3, 3) - at(4, 3)).abs() <= 1);
    assert!(at(6, 3) < 50);
    assert!(at(9, 3) > 195);
    bilateral_filter(&img, 2, 0.0, 2.0).unwrap_err();
    let threaded = bilateral_filter_parallel(&img, 2, 20.0, 2.0, 3).unwrap();
    assert_eq!(threaded.as_u8().unwrap(), px);
}

#[test]
fn squared_distance_is_exact() {
    let img = gray(5, 1, |x, _| if x == 0 { 0 } else { 255 });
    let sq = squared_distance_transform(&img);
    assert_eq!(sq.data, vec![0.0, 1.0, 4.0, 9.0, 16.0]);
}

#[test]
fn image_hashes_are_stable_under_brightness_and_scale() {
    let pattern = |x: u32, y: u32| (((x / 8) * 37 + (y / 8) * 91) % 200) as u8 + 20;
    let base = gray(64, 64, pattern);
    let brighter = gray(64, 64, |x, y| pattern(x, y).saturating_add(15));
    let larger = gray(128, 128, |x, y| pattern(x / 2, y / 2));
    let inverted = gray(64, 64, |x, y| 255 - pattern(x, y));
    let other = gray(64, 64, |x, y| (x * 4 + y) as u8);
    for hash in [average_hash, difference_hash, perceptual_hash] {
        let h = hash(&base);
        assert!(hash_distance(h, hash(&brighter)) <= 4);
        assert!(hash_distance(h, hash(&larger)) <= 4);
        assert!(hash_distance(h, hash(&other)) > 8);
        assert!(hash_distance(h, hash(&inverted)) > 8);
    }
}

#[test]
fn polygon_area_length_and_min_rect() {
    let square = [(0, 0), (10, 0), (10, 10), (0, 10)];
    assert_eq!(contour_area(&square), 100.0);
    assert_eq!(arc_length(&square, true), 40.0);
    assert_eq!(arc_length(&square, false), 30.0);
    let rect = min_area_rect(&square).unwrap();
    assert!((rect.area() - 100.0).abs() < 1e-9);
    assert!((rect.center.0 - 5.0).abs() < 1e-9 && (rect.center.1 - 5.0).abs() < 1e-9);
    let diamond = [(10, 0), (20, 10), (10, 20), (0, 10), (10, 10), (10, 5)];
    let rect = min_area_rect(&diamond).unwrap();
    assert!((rect.area() - 200.0).abs() < 1e-6, "{rect:?}");
    let corners = rect.corners();
    assert!(corners.iter().all(|c| (c.0 - 10.0).hypot(c.1 - 10.0) > 9.9));
    assert!(min_area_rect(&[]).is_none());
}

#[test]
fn morphology_with_norms_and_masks() {
    let dot = gray(9, 9, |x, y| if (x, y) == (4, 4) { 200 } else { 0 });
    let lit = |img: &Image| img.samples_u16().iter().filter(|&&v| v > 0).count();
    assert_eq!(lit(&dilate_with(&dot, &Element::from_norm(Norm::L1, 2)).unwrap()), 13);
    assert_eq!(lit(&dilate_with(&dot, &Element::from_norm(Norm::LInf, 2)).unwrap()), 25);
    assert_eq!(lit(&dilate_with(&dot, &Element::from_norm(Norm::L2, 2)).unwrap()), 13);
    let horizontal = Element::from_mask(3, 1, &[true; 3]).unwrap();
    assert_eq!(lit(&dilate_with(&dot, &horizontal).unwrap()), 3);
    let eroded = erode_with(&dilate_with(&dot, &horizontal).unwrap(), &horizontal).unwrap();
    assert_eq!(lit(&eroded), 1);
    Element::from_mask(2, 2, &[true]).unwrap_err();
    let rgba = Image::from_u8(2, 1, ColorType::Rgba, vec![10, 20, 30, 255, 0, 0, 0, 0]).unwrap();
    let out = dilate_with(&rgba, &Element::from_norm(Norm::LInf, 1)).unwrap();
    assert_eq!(out.samples_u16(), vec![10, 20, 30, 255, 10, 20, 30, 255]);
}

fn textured_with_flat_band(w: u32, h: u32) -> Image {
    gray(w, h, |x, y| {
        if (3..6).contains(&x) {
            0
        } else {
            ((x * 53 + y * 97) % 200 + 20) as u8
        }
    })
}

#[test]
fn seam_goes_through_the_flat_band() {
    let image = textured_with_flat_band(9, 6);
    assert!(find_vertical_seam(&image).unwrap().iter().all(|&x| x == 4));
    let narrower = remove_vertical_seam(&image, &find_vertical_seam(&image).unwrap()).unwrap();
    assert_eq!((narrower.width(), narrower.height()), (8, 6));
    let flat = textured_with_flat_band(9, 6);
    let transposed = gray(6, 9, |x, y| flat.as_u8().unwrap()[(x * 9 + y) as usize]);
    assert!(find_horizontal_seam(&transposed).unwrap().iter().all(|&y| y == 4));
}

#[test]
fn seam_carve_shrinks_and_rejects_enlarging() {
    let image = textured_with_flat_band(12, 8);
    let carved = seam_carve(&image, 8, 6).unwrap();
    assert_eq!((carved.width(), carved.height()), (8, 6));
    seam_carve(&image, 13, 8).unwrap_err();
    remove_vertical_seam(&image, &[0, 1]).unwrap_err();
}

#[test]
fn rect_set_operations_and_crop() {
    let a = Rect::new(2, 3, 4, 4);
    let b = Rect::new(4, 1, 5, 3);
    assert_eq!(a.intersect(&b), Some(Rect::new(4, 3, 2, 1)));
    assert_eq!(a.intersect(&Rect::new(6, 3, 2, 2)), None);
    assert_eq!(a.union(&b), Rect::new(2, 1, 7, 6));
    assert_eq!(a.area(), 16);
    assert!(a.contains(Point::new(5, 6)) && !a.contains(Point::new(6, 6)));
    assert_eq!(Rect::new(-2, -2, 5, 5).clip_to(10, 10), Some(Rect::new(0, 0, 3, 3)));

    let img = gray(10, 10, |x, y| (x + y * 10) as u8);
    let part = img.crop_rect(Rect::new(8, 8, 5, 5)).unwrap();
    assert_eq!((part.width(), part.height()), (2, 2));
    img.crop_rect(Rect::new(20, 0, 2, 2)).unwrap_err();
}

#[test]
fn bounding_rect_of_contour_matches_component_stats() {
    let img = gray(12, 9, |x, y| {
        if (3..8).contains(&x) && (2..6).contains(&y) {
            255
        } else {
            0
        }
    });
    let comps = connected_components(&img, Connectivity::Eight);
    let stats = comps.stats();
    assert_eq!(stats[0].rect(), Rect::new(3, 2, 5, 4));
    let contours = find_contours(&img);
    assert_eq!(contours[0].bounding_rect(), Some(stats[0].rect()));
}

#[test]
fn parallel_gradients_and_laplacian_match_serial() {
    let img = gray(13, 9, |x, y| ((x * 37 + y * 11) % 251) as u8);
    for kernel in [GradientKernel::Sobel, GradientKernel::Scharr, GradientKernel::Prewitt] {
        assert_eq!(gradients(&img, kernel), gradients_parallel(&img, kernel, 3));
    }
    assert_eq!(laplacian_filter(&img), laplacian_filter_parallel(&img, 4));
}

#[test]
fn parallel_threshold_and_sharpen_match_serial() {
    let img = gray(13, 9, |x, y| ((x * 37 + y * 11) % 251) as u8);
    for kind in [
        ThresholdType::Binary,
        ThresholdType::BinaryInverse,
        ThresholdType::Truncate,
        ThresholdType::ToZero,
        ThresholdType::ToZeroInverse,
    ] {
        assert_eq!(
            threshold(&img, 100, kind).unwrap(),
            threshold_parallel(&img, 100, kind, 3).unwrap()
        );
    }
    assert_eq!(sharpen3x3(&img).unwrap(), sharpen3x3_parallel(&img, 4).unwrap());
}

#[test]
fn hole_contours_trace_enclosed_background_only() {
    let img = gray(14, 8, |x, y| {
        let ring = (1..=6).contains(&x) && (1..=6).contains(&y) && !((3..=4).contains(&x) && (3..=4).contains(&y));
        let open_c = (8..=12).contains(&x) && (1..=6).contains(&y) && !((9..=12).contains(&x) && (2..=5).contains(&y));
        if ring || open_c { 255 } else { 0 }
    });
    let holes = find_hole_contours(&img).unwrap();
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0].label, 1);
    assert_eq!(holes[0].bounding_rect(), Some(Rect::new(3, 3, 2, 2)));
    assert_eq!(holes[0].points.len(), 4);
    let solid = gray(6, 6, |_, _| 255);
    assert!(find_hole_contours(&solid).unwrap().is_empty());
}

#[test]
fn pixel_diffs_lists_the_changed_pixels() {
    let a = gray(3, 2, |_, _| 5);
    let b = gray(3, 2, |x, y| if (x, y) == (2, 1) { 9 } else { 5 });
    let diffs = pixel_diffs(&a, &b).unwrap();
    assert_eq!(diffs.len(), 1);
    assert_eq!((diffs[0].x, diffs[0].y), (2, 1));
    assert_eq!(
        (diffs[0].left.as_slice(), diffs[0].right.as_slice()),
        (&[5][..], &[9][..])
    );
    assert!(pixel_diffs(&a, &a).unwrap().is_empty());
    pixel_diffs(&a, &gray(2, 2, |_, _| 5)).unwrap_err();
}
