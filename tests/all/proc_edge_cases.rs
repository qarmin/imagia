//! Shapes, sizes and coordinates at the edge of what the functions of `imagia::proc` take.
#![cfg(feature = "proc")]
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Image, proc::*};

fn gray(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Image {
    let data = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| f(x, y));
    Image::from_u8(w, h, ColorType::Gray, data.collect()).unwrap()
}

fn half_opaque(size: u32, draw: impl Fn(&mut Canvas)) -> Vec<u8> {
    let mut canvas = Canvas::new(&gray(size, size, |_, _| 0));
    canvas.set_opacity(0.5);
    draw(&mut canvas);
    canvas.into_image().unwrap().as_u8().unwrap().to_vec()
}

#[test]
fn a_contour_goes_through_every_branch_that_starts_at_its_first_pixel() {
    let rows = ["..X..", ".X.X.", "X...X"];
    let image = gray(5, 3, |x, y| u8::from(rows[y as usize].as_bytes()[x as usize] == b'X'));
    let contours = find_contours(&image);
    assert_eq!(contours.len(), 1);
    assert_eq!(
        contours[0].points,
        [(2, 0), (3, 1), (4, 2), (3, 1), (2, 0), (1, 1), (0, 2), (1, 1)]
    );
    assert_eq!(contours[0].bounding_rect().unwrap(), Rect::new(0, 0, 5, 3));
}

#[test]
fn outlines_blend_every_pixel_once() {
    let shapes: [(&str, &dyn Fn(&mut Canvas)); 6] = [
        ("rect", &|c| c.rect(2, 3, 9, 7, &[200])),
        ("circle", &|c| c.circle((10, 10), 7, &[200])),
        ("ellipse", &|c| c.ellipse((10, 10), 8, 4, &[200])),
        ("polygon", &|c| c.polygon(&[(1, 1), (15, 4), (6, 17)], &[200])),
        ("cross", &|c| c.cross((9, 9), 4, &[200])),
        ("bezier", &|c| {
            c.cubic_bezier((1.0, 1.0), (4.0, 18.0), (15.0, 18.0), (18.0, 1.0), &[200]);
        }),
    ];
    for (name, draw) in shapes {
        let pixels = half_opaque(20, draw);
        assert!(pixels.contains(&100), "{name} draws nothing");
        assert!(pixels.iter().all(|&v| v == 0 || v == 100), "{name}: {pixels:?}");
    }
}

#[test]
fn filled_polygon_spans_that_meet_blend_once() {
    let notched = [(0, 20), (0, 0), (4, 0), (5, 19), (6, 0), (10, 0), (10, 20)];
    let pixels = half_opaque(24, |c| c.fill_polygon(&notched, &[200]));
    assert!(pixels.iter().all(|&v| v == 0 || v == 100), "{pixels:?}");
}

#[test]
fn shapes_far_outside_the_canvas_are_clipped() {
    let mut canvas = Canvas::new(&gray(8, 8, |_, _| 0));
    canvas.fill_rect(4, 4, i32::MAX, i32::MAX, &[50]);
    canvas.fill_ellipse((i32::MAX, 2), 3, 3, &[60]);
    canvas.circle((i32::MAX, i32::MAX), 5, &[60]);
    canvas.cross((i32::MAX, i32::MIN), 3, &[60]);
    canvas.rect(i32::MAX - 2, 1, 9, 2, &[60]);
    canvas.line_aa((1.0, f32::MAX), (3.0, f32::MAX), &[60]);
    canvas.fill_polygon(&[(0, i32::MIN), (1, i32::MAX), (0, i32::MAX)], &[70]);
    let pixels = canvas.into_image().unwrap().as_u8().unwrap().to_vec();
    assert_eq!((pixels[4 * 8 + 4], pixels[63], pixels[3 * 8 + 3]), (50, 50, 0));
    assert!(!pixels.contains(&60));

    let mut canvas = Canvas::new(&gray(8, 8, |_, _| 0));
    canvas.fill_circle((4, 4), i32::MAX, &[9]);
    assert!(canvas.into_image().unwrap().as_u8().unwrap().iter().all(|&v| v == 9));
}

#[test]
fn distances_are_exact_far_from_the_origin() {
    const WIDTH: u32 = 20_000;
    const HEIGHT: u32 = 61;
    let depth = |x: u32| x * 37 % HEIGHT;
    let map = squared_distance_transform(&gray(WIDTH, HEIGHT, |x, y| u8::from(y != depth(x))));
    for x in 0..WIDTH {
        let nearest = (x.saturating_sub(HEIGHT)..(x + HEIGHT).min(WIDTH))
            .map(|other| x.abs_diff(other).pow(2) + depth(other).pow(2))
            .min()
            .unwrap();
        assert_eq!(map.get(x as usize, 0), nearest as f32, "x {x}");
    }
}

#[test]
fn hashes_of_pictures_smaller_than_their_grid_match_the_enlarged_picture() {
    let small = gray(4, 4, |x, y| (x * 50 + y * 13) as u8);
    let large = gray(32, 32, |x, y| (x / 8 * 50 + y / 8 * 13) as u8);
    assert_eq!(average_hash(&small), average_hash(&large));
    assert_eq!(perceptual_hash(&small), perceptual_hash(&large));
    assert_eq!(average_hash(&gray(3, 3, |_, _| 90)), 0);
}

#[test]
fn kapur_level_of_a_16_bit_picture_splits_its_two_classes() {
    let samples = (0..4096u32).map(|i| if i % 2 == 0 { 1000 + i % 64 } else { 50_000 + i % 64 } as u16);
    let image = Image::from_u16(64, 64, 16, ColorType::Gray, samples.collect()).unwrap();
    assert!((1062..50_001).contains(&kapur_level(&image)));
}

#[test]
fn windows_of_any_radius_cover_the_whole_picture() {
    let image = gray(5, 4, |x, y| (x + y * 5) as u8);
    let peaks = local_maxima(&image, usize::MAX);
    assert_eq!(peaks.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), [(4, 3)]);
    let mask = adaptive_threshold(&image, usize::MAX, 0).unwrap();
    assert_eq!(mask.as_u8().unwrap().iter().filter(|&&v| v == 255).count(), 10);
    let integral = IntegralImage::new(&image);
    assert_eq!(integral.sum(1, 1, usize::MAX, usize::MAX), integral.sum(1, 1, 4, 3));
    assert_eq!(integral.mean(0, 0, usize::MAX, usize::MAX), 9.5);
}

#[test]
fn bilateral_filter_refuses_nan_sigmas() {
    let image = gray(3, 3, |x, _| x as u8);
    bilateral_filter(&image, 1, f32::NAN, 1.0).unwrap_err();
    bilateral_filter(&image, 1, 1.0, f32::NAN).unwrap_err();
}
