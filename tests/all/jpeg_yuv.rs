//! YCbCr planes of JPEG in the file's sampling (`Decode::run_yuv`) and decoding into a reused buffer (`Decode::run_into`).
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, ErrorKind, Image, Scale, Subsampling, YuvImage};

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let n = color.channels();
    let data = (0..(w * h) as usize * n)
        .map(|i| {
            let (x, y, c) = (i / n % w as usize, i / n / w as usize, i % n);
            ((x * 255 / w as usize + y * 2 + c * 70) % 256) as u8
        })
        .collect();
    Image::from_u8(w, h, color, data).unwrap()
}

fn jpeg(image: &Image, subsampling: Subsampling) -> Vec<u8> {
    image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling,
        })
        .unwrap()
}

/// One chroma row upsampled 2x horizontally the way `jdsample.c` does: `sums` are already vertical sums when
/// `vertical` (weights 3:1, result scaled by 16), plain samples otherwise (scaled by 4).
fn fancy_row(sums: &[i32], vertical: bool, width: usize) -> Vec<u8> {
    let (shift, edge, round_even, round_odd) = if vertical { (4, 4, 8, 7) } else { (2, 4, 1, 2) };
    let n = sums.len();
    let mut out = Vec::with_capacity(2 * n);
    for (i, &s) in sums.iter().enumerate() {
        let prev = if i == 0 { None } else { Some(sums[i - 1]) };
        let next = sums.get(i + 1).copied();
        let even = prev.map_or(s * edge + round_even, |p| s * 3 + p + round_even);
        let odd = next.map_or(s * edge + round_odd, |q| s * 3 + q + round_odd);
        out.push((even >> shift) as u8);
        out.push((odd >> shift) as u8);
    }
    out.truncate(width);
    out
}

/// A chroma plane brought to the luma size like libjpeg-turbo's fancy upsampling.
fn upsample(plane: &[u8], (pw, ph): (usize, usize), (w, h): (usize, usize)) -> Vec<u8> {
    let row = |y: usize| &plane[y.min(ph - 1) * pw..][..pw];
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        if pw == w && ph == h {
            out.extend_from_slice(row(y));
        } else if ph == h {
            out.extend(fancy_row(
                &row(y).iter().map(|&v| i32::from(v)).collect::<Vec<_>>(),
                false,
                w,
            ));
        } else {
            let near = row(y / 2);
            let far = if y % 2 == 0 {
                row((y / 2).saturating_sub(1))
            } else {
                row(y / 2 + 1)
            };
            let sums: Vec<i32> = near
                .iter()
                .zip(far)
                .map(|(&a, &b)| 3 * i32::from(a) + i32::from(b))
                .collect();
            out.extend(fancy_row(&sums, true, w));
        }
    }
    out
}

/// RGB from the planes with libjpeg-turbo's upsampling and fixed-point `jdcolor.c` tables, so it equals `Decode::run`.
fn to_rgb(yuv: &YuvImage) -> Vec<u8> {
    const ONE_HALF: i32 = 1 << 15;
    let fix = |x: f64| (x * 65536.0 + 0.5) as i32;
    let (w, h) = (yuv.layout.width as usize, yuv.layout.height as usize);
    let [_, cb_plane, cr_plane] = yuv.layout.planes[..] else {
        panic!("three planes expected")
    };
    let size = (cb_plane.width as usize, cb_plane.height as usize);
    assert_eq!(size, (cr_plane.width as usize, cr_plane.height as usize));
    let luma = yuv.plane(0).unwrap();
    let cb = upsample(yuv.plane(1).unwrap(), size, (w, h));
    let cr = upsample(yuv.plane(2).unwrap(), size, (w, h));
    let mut out = Vec::with_capacity(w * h * 3);
    for i in 0..w * h {
        let (l, b, r) = (i32::from(luma[i]), i32::from(cb[i]) - 128, i32::from(cr[i]) - 128);
        let red = l + ((fix(1.402) * r + ONE_HALF) >> 16);
        let green = l + ((-fix(0.344_14) * b - fix(0.714_14) * r + ONE_HALF) >> 16);
        let blue = l + ((fix(1.772) * b + ONE_HALF) >> 16);
        out.extend([red, green, blue].map(|v| v.clamp(0, 255) as u8));
    }
    out
}

fn max_difference(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

#[test]
fn planes_have_the_file_sampling_and_match_the_rgb_decode() {
    let (w, h) = (101_u32, 77_u32);
    let image = picture(w, h, ColorType::Rgb);
    for (subsampling, chroma) in [
        (Subsampling::S444, (w, h)),
        (Subsampling::S422, (w.div_ceil(2), h)),
        (Subsampling::S420, (w.div_ceil(2), h.div_ceil(2))),
    ] {
        let bytes = jpeg(&image, subsampling);
        let yuv = Decode::new(&bytes).run_yuv().unwrap();
        let layout = &yuv.layout;
        assert_eq!((layout.width, layout.height), (w, h));
        assert_eq!(layout.subsampling, Some(subsampling));
        let sizes: Vec<_> = layout.planes.iter().map(|p| (p.width, p.height)).collect();
        assert_eq!(sizes, [(w, h), chroma, chroma], "{subsampling:?}");
        assert_eq!(layout.planes[1].offset, (w * h) as usize);
        assert_eq!(yuv.data.len(), layout.data_len());

        let rgb = imagia::decode(&bytes).unwrap();
        let max = max_difference(&to_rgb(&yuv), rgb.as_u8().unwrap());
        assert_eq!(max, 0, "{subsampling:?}");
    }
}

#[test]
fn gray_jpeg_gives_only_the_luma_plane() {
    let image = picture(40, 30, ColorType::Gray);
    let bytes = jpeg(&image, Subsampling::S420);
    let yuv = Decode::new(&bytes).run_yuv().unwrap();
    assert_eq!(yuv.layout.subsampling, None);
    assert_eq!(yuv.layout.planes.len(), 1);
    assert_eq!(yuv.data, imagia::decode(&bytes).unwrap().as_u8().unwrap());
}

#[test]
fn scaled_planes_follow_the_dct_scaling() {
    let image = picture(64, 48, ColorType::Rgb);
    let bytes = jpeg(&image, Subsampling::S420);
    let yuv = Decode::new(&bytes).scale(Scale::Half).run_yuv().unwrap();
    assert_eq!((yuv.layout.width, yuv.layout.height), (32, 24));
    // at 1/2 the chroma of 4:2:0 gets a full 8x8 IDCT and needs no upsampling, as in libjpeg-turbo
    assert_eq!(yuv.layout.subsampling, Some(Subsampling::S444));
    let quarter = Decode::new(&bytes).scale(Scale::Quarter).run_yuv().unwrap();
    assert_eq!((quarter.layout.width, quarter.layout.height), (16, 12));
}

#[test]
fn threads_give_the_same_planes() {
    let image = picture(720, 600, ColorType::Rgb);
    let encodings = [
        Encode::JpegRestart {
            quality: 85,
            subsampling: Subsampling::S420,
            interval: 4,
            optimize: false,
        },
        Encode::JpegProgressive {
            quality: 85,
            subsampling: Subsampling::S422,
        },
        Encode::JpegArithmeticRestart {
            quality: 85,
            subsampling: Subsampling::S420,
            interval: 8,
            progressive: false,
        },
    ];
    for how in encodings {
        let bytes = image.encode(how).unwrap();
        let one = Decode::new(&bytes).threads(1).run_yuv().unwrap();
        let many = Decode::new(&bytes).threads(8).run_yuv().unwrap();
        assert_eq!(one, many, "{how:?}");
        let rgb = Decode::new(&bytes).threads(1).run().unwrap();
        assert_eq!(max_difference(&to_rgb(&one), rgb.as_u8().unwrap()), 0, "{how:?}");
    }
}

#[test]
fn run_into_reuses_the_buffer() {
    let image = picture(120, 90, ColorType::Rgb);
    let bytes = image
        .encode(Encode::JpegProgressive {
            quality: 85,
            subsampling: Subsampling::S420,
        })
        .unwrap();
    let expected = imagia::decode(&bytes).unwrap();
    let mut buffer = Vec::with_capacity(120 * 90 * 3);
    let address = buffer.as_ptr();
    let info = Decode::new(&bytes).run_into(&mut buffer).unwrap();
    assert_eq!((info.width, info.height, info.channels, info.bits), (120, 90, 3, 8));
    assert_eq!(buffer, expected.as_u8().unwrap());
    assert_eq!(buffer.as_ptr(), address);

    let threaded = Decode::new(&bytes).threads(4).run_into(&mut buffer).unwrap();
    assert_eq!(threaded, info);
    assert_eq!(buffer.as_ptr(), address);

    let mut planes = Vec::with_capacity(120 * 90 * 2);
    let address = planes.as_ptr();
    let layout = Decode::new(&bytes).run_yuv_into(&mut planes).unwrap();
    assert_eq!(planes.len(), layout.data_len());
    assert_eq!(planes.as_ptr(), address);
}

#[cfg(feature = "png")]
#[test]
fn run_into_copies_other_formats() {
    let image = picture(30, 20, ColorType::Rgb);
    let bytes = image.encode(Encode::Png).unwrap();
    let mut buffer = vec![7; 5];
    let info = Decode::new(&bytes).run_into(&mut buffer).unwrap();
    assert_eq!(info.format, imagia::Format::Png);
    assert_eq!(buffer, image.as_u8().unwrap());
    assert_eq!(
        Decode::new(&bytes).run_yuv().unwrap_err().kind(),
        ErrorKind::Unsupported
    );
}

#[test]
fn orientation_is_refused_for_planes() {
    let bytes = jpeg(&picture(16, 16, ColorType::Rgb), Subsampling::S420);
    let error = Decode::new(&bytes).orient(true).run_yuv().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidArgument);
}
