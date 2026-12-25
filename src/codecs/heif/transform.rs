use crate::{
    codecs::heif::{
        container::{Clap, Property},
        error::{Error, Result},
        image::RgbaImage,
    },
    prelude::*,
};

/// Applies `clap`, `irot` and `imir` in association order (the order mandated by HEIF).
pub fn apply_transformative_properties<'a>(
    mut img: RgbaImage,
    props: impl Iterator<Item = &'a Property>,
) -> Result<RgbaImage> {
    for p in props {
        img = match p {
            Property::Clap(c) => crop(&img, c)?,
            Property::Irot(a) => rotate_ccw(&img, *a),
            Property::Imir(axis) => mirror(&img, *axis),
            _ => img,
        };
    }
    Ok(img)
}

/// Quarter turns of an `irot` property.
const HALF_TURN: u8 = 2;

/// The rows read of a picture of `width` pixels after its cropping and turning; `None` when they become columns.
pub fn transform_extent<'a>(
    mut extent: crate::Extent,
    mut width: u32,
    props: impl Iterator<Item = &'a Property>,
) -> Option<crate::Extent> {
    for p in props {
        match *p {
            Property::Clap(ref c) => {
                let (_, top, w, h) = clap_rect(width, extent.total_rows as u32, c).ok()?;
                extent = extent.cropped(top as usize, h as usize);
                width = w;
            }
            Property::Irot(steps) if steps & 1 == 1 => return None,
            Property::Irot(HALF_TURN) | Property::Imir(0) => extent = extent.upside_down(),
            _ => {}
        }
    }
    Some(extent)
}

fn ratio(n: u32, d: u32) -> Result<f64> {
    if d == 0 {
        return Err(Error::Invalid("clap with zero denominator"));
    }
    Ok(f64::from(n) / f64::from(d))
}

/// Width and height of the aperture of `c`.
pub fn clap_size(c: &Clap) -> Result<(u32, u32)> {
    let width = ratio(c.width.0, c.width.1)?.round() as u32;
    let height = ratio(c.height.0, c.height.1)?.round() as u32;
    Ok((width, height))
}

/// The aperture of `c` inside a `width` x `height` picture as (left, top, width, height).
pub fn clap_rect(width: u32, height: u32, c: &Clap) -> Result<(u32, u32, u32, u32)> {
    let (cw, ch) = clap_size(c)?;
    if !(1..=width).contains(&cw) || !(1..=height).contains(&ch) {
        return Err(Error::Invalid("clap outside of the image"));
    }
    let h_off = f64::from(c.h_off.0) / f64::from(c.h_off.1.max(1));
    let v_off = f64::from(c.v_off.0) / f64::from(c.v_off.1.max(1));
    // The spec leaves half-pixel apertures open; libheif truncates the left edge but rounds the top edge half up.
    let left = (h_off + f64::from(width - 1) / 2.0 - f64::from(cw - 1) / 2.0).trunc();
    let top = (v_off + f64::from(height - 1) / 2.0 - f64::from(ch - 1) / 2.0 + 0.5).floor();
    if !(0.0..=f64::from(width - cw)).contains(&left) || !(0.0..=f64::from(height - ch)).contains(&top) {
        return Err(Error::Invalid("clap outside of the image"));
    }
    Ok((left as u32, top as u32, cw, ch))
}

fn crop(img: &RgbaImage, c: &Clap) -> Result<RgbaImage> {
    let (left, top, cw, ch) = clap_rect(img.width, img.height, c)?;
    let mut data = Vec::with_capacity(cw as usize * ch as usize * 4);
    for y in top..top + ch {
        let start = (y as usize * img.width as usize + left as usize) * 4;
        data.extend_from_slice(
            img.data
                .get(start..start + cw as usize * 4)
                .ok_or(Error::Invalid("crop"))?,
        );
    }
    Ok(RgbaImage {
        width: cw,
        height: ch,
        data,
    })
}

fn remap(img: &RgbaImage, new_w: u32, new_h: u32, f: impl Fn(u32, u32) -> (u32, u32)) -> RgbaImage {
    const BLOCK: u32 = 32;
    let mut data = vec![0; img.data.len()];
    let (w, h) = (img.width, img.height);
    for block_y in (0..h).step_by(BLOCK as usize) {
        for block_x in (0..w).step_by(BLOCK as usize) {
            for y in block_y..(block_y + BLOCK).min(h) {
                for x in block_x..(block_x + BLOCK).min(w) {
                    let (nx, ny) = f(x, y);
                    let src = (y as usize * w as usize + x as usize) * 4;
                    let dst = (ny as usize * new_w as usize + nx as usize) * 4;
                    if let (Some(from), Some(to)) = (img.data.get(src..src + 4), data.get_mut(dst..dst + 4)) {
                        to.copy_from_slice(from);
                    }
                }
            }
        }
    }
    RgbaImage {
        width: new_w,
        height: new_h,
        data,
    }
}

fn rotate_ccw(img: &RgbaImage, steps: u8) -> RgbaImage {
    let (w, h) = (img.width, img.height);
    match steps & 3 {
        1 => remap(img, h, w, |x, y| (y, w - 1 - x)),
        2 => remap(img, w, h, |x, y| (w - 1 - x, h - 1 - y)),
        3 => remap(img, h, w, |x, y| (h - 1 - y, x)),
        _ => img.clone(),
    }
}

/// Axis 0 flips top-bottom, axis 1 flips left-right (matches libheif; verify against conformance files).
fn mirror(img: &RgbaImage, axis: u8) -> RgbaImage {
    let (w, h) = (img.width, img.height);
    if axis == 0 {
        remap(img, w, h, |x, y| (x, h - 1 - y))
    } else {
        remap(img, w, h, |x, y| (w - 1 - x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img_2x1() -> RgbaImage {
        RgbaImage {
            width: 2,
            height: 1,
            data: vec![1, 1, 1, 255, 2, 2, 2, 255],
        }
    }

    #[test]
    fn rotate_90_ccw_moves_right_pixel_to_top() {
        let r = rotate_ccw(&img_2x1(), 1);
        assert_eq!((r.width, r.height), (1, 2));
        assert_eq!(r.data, vec![2, 2, 2, 255, 1, 1, 1, 255]);
    }

    #[test]
    fn mirror_left_right() {
        assert_eq!(mirror(&img_2x1(), 1).data, vec![2, 2, 2, 255, 1, 1, 1, 255]);
    }

    #[test]
    fn an_aperture_wider_than_the_picture_is_refused_however_far_it_is_moved() {
        let c = Clap {
            width: (u32::MAX, 1),
            height: (1, 1),
            h_off: (i32::MAX, 1),
            v_off: (0, 1),
        };
        clap_rect(1000, 1000, &c).unwrap_err();
        clap_rect(0, 0, &c).unwrap_err();
    }

    #[test]
    fn crop_centered_single_pixel() {
        let c = Clap {
            width: (1, 1),
            height: (1, 1),
            h_off: (0, 1),
            v_off: (0, 1),
        };
        let r = crop(
            &RgbaImage {
                width: 3,
                height: 1,
                data: vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3],
            },
            &c,
        )
        .unwrap();
        assert_eq!(r.data, vec![2, 2, 2, 2]);
    }

    /// 6x6 picture whose red channel is `x + 10 y`.
    fn grid_6x6() -> RgbaImage {
        let data = (0..36u32)
            .flat_map(|i| [(i % 6 + 10 * (i / 6)) as u8, 0, 0, 255])
            .collect();
        RgbaImage {
            width: 6,
            height: 6,
            data,
        }
    }

    fn clap(width: u32, height: u32, h_off: (i32, u32), v_off: (i32, u32)) -> Clap {
        Clap {
            width: (width, 1),
            height: (height, 1),
            h_off,
            v_off,
        }
    }

    fn reds(img: &RgbaImage) -> Vec<u8> {
        img.data.as_chunks::<4>().0.iter().map(|p| p[0]).collect()
    }

    #[test]
    fn centred_crop_of_an_even_image_has_a_half_pixel_origin_and_truncates_left_but_rounds_top_up() {
        // 6 wide, 3 wide aperture: left = 2.5 - 1 = 1.5 -> 1 (truncated); 6 high, 3 high: top = 1.5 -> 2 (rounded up)
        let r = crop(&grid_6x6(), &clap(3, 3, (0, 1), (0, 1))).unwrap();
        assert_eq!((r.width, r.height), (3, 3));
        assert_eq!(reds(&r), vec![21, 22, 23, 31, 32, 33, 41, 42, 43]);
    }

    #[test]
    fn crop_offsets_move_the_aperture_in_whole_and_fractional_pixels() {
        // h_off +1: left = 2.5 + 1 - 1 = 2.5 -> 2; v_off -1.5 (-3/2): top = 2.5 - 1.5 - 1 = 0
        let r = crop(&grid_6x6(), &clap(3, 3, (1, 1), (-3, 2))).unwrap();
        assert_eq!(reds(&r), vec![2, 3, 4, 12, 13, 14, 22, 23, 24]);
    }

    #[test]
    fn crop_with_the_full_size_is_the_identity() {
        let img = grid_6x6();
        assert_eq!(crop(&img, &clap(6, 6, (0, 1), (0, 1))).unwrap().data, img.data);
    }

    #[test]
    fn invalid_apertures_are_errors() {
        let img = grid_6x6();
        crop(&img, &clap(7, 3, (0, 1), (0, 1))).expect_err("wider than the image");
        crop(&img, &clap(3, 3, (-5, 1), (0, 1))).expect_err("left of the image");
        crop(&img, &clap(3, 3, (0, 1), (5, 1))).expect_err("below the image");
        crop(&img, &clap(0, 3, (0, 1), (0, 1))).expect_err("empty");
        let zero_den = Clap {
            width: (3, 0),
            ..clap(3, 3, (0, 1), (0, 1))
        };
        crop(&img, &zero_den).expect_err("zero denominator");
    }

    #[test]
    fn rotations_and_mirrors_of_a_3x2_picture() {
        // rows: 1 2 3 / 4 5 6
        let img = RgbaImage {
            width: 3,
            height: 2,
            data: (1..=6u8).flat_map(|v| [v, 0, 0, 255]).collect(),
        };
        let r = |a: u8| {
            let o = rotate_ccw(&img, a);
            (o.width, o.height, reds(&o))
        };
        assert_eq!(r(0), (3, 2, vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(r(1), (2, 3, vec![3, 6, 2, 5, 1, 4]));
        assert_eq!(r(2), (3, 2, vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(r(3), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(r(4), r(0), "only the two low bits count");
        assert_eq!(
            reds(&mirror(&img, 0)),
            vec![4, 5, 6, 1, 2, 3],
            "axis 0 flips top-bottom"
        );
        assert_eq!(
            reds(&mirror(&img, 1)),
            vec![3, 2, 1, 6, 5, 4],
            "axis 1 flips left-right"
        );
    }

    #[test]
    fn transformative_properties_apply_in_association_order() {
        let img = grid_6x6();
        let crop_then_rotate = [Property::Clap(clap(2, 4, (0, 1), (0, 1))), Property::Irot(1)];
        let a = apply_transformative_properties(img.clone(), crop_then_rotate.iter()).unwrap();
        assert_eq!((a.width, a.height), (4, 2));
        let rotate_then_crop = [Property::Irot(1), Property::Clap(clap(2, 4, (0, 1), (0, 1)))];
        let b = apply_transformative_properties(img, rotate_then_crop.iter()).unwrap();
        assert_eq!((b.width, b.height), (2, 4));
    }

    #[test]
    fn rows_read_follow_the_picture_when_it_is_cropped_or_turned() {
        let read = crate::Extent {
            valid_rows: 3,
            total_rows: 10,
            bottom_up: false,
        };
        let after = |props: &[Property]| transform_extent(read, 8, props.iter());
        // rows 2 to 7 are kept, of which row 2 was read
        let crop = || Property::Clap(clap(8, 6, (0, 1), (0, 1)));
        let extent = |valid_rows, total_rows, bottom_up| {
            Some(crate::Extent {
                valid_rows,
                total_rows,
                bottom_up,
            })
        };
        assert_eq!(after(&[crop()]), extent(1, 6, false));
        assert_eq!(after(&[Property::Irot(2)]), extent(3, 10, true));
        assert_eq!(after(&[Property::Imir(0)]), extent(3, 10, true));
        assert_eq!(after(&[Property::Imir(1)]), extent(3, 10, false));
        assert_eq!(after(&[Property::Irot(2), crop()]), extent(1, 6, true));
        assert_eq!(after(&[Property::Irot(1)]), None);
    }
}
