use std::{fmt::Write as _, time::Instant};

use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image as FirImage};
use imagia::{ColorType, Image, ops::Filter};
use pic_scale_safe::{ImageSize, ResamplingFunction};

use crate::error::{BenchError, Result, bail};

const SCALES: [(u32, u32); 3] = [(1, 2), (1, 4), (3, 2)];

#[derive(Debug, Clone, Copy)]
struct Kernel {
    label: &'static str,
    ours: Filter,
    fir: FilterType,
    pic: ResamplingFunction,
}

const KERNELS: [Kernel; 4] = [
    Kernel {
        label: "lanczos3",
        ours: Filter::Lanczos3,
        fir: FilterType::Lanczos3,
        pic: ResamplingFunction::Lanczos3,
    },
    Kernel {
        label: "catmull-rom",
        ours: Filter::CatmullRom,
        fir: FilterType::CatmullRom,
        pic: ResamplingFunction::CatmullRom,
    },
    Kernel {
        label: "box",
        ours: Filter::Box,
        fir: FilterType::Box,
        pic: ResamplingFunction::Box,
    },
    Kernel {
        label: "bilinear",
        ours: Filter::Bilinear,
        fir: FilterType::Bilinear,
        pic: ResamplingFunction::Bilinear,
    },
];

#[derive(Debug, Clone, Copy)]
enum Imp {
    Imagia,
    FastImageResize,
    PicScaleSafe,
}

impl Imp {
    const ALL: [Self; 3] = [Self::Imagia, Self::FastImageResize, Self::PicScaleSafe];

    fn label(self) -> &'static str {
        match self {
            Self::Imagia => "imagia",
            Self::FastImageResize => "fast_image_resize",
            Self::PicScaleSafe => "pic-scale-safe",
        }
    }
}

struct Plain<'a> {
    width: usize,
    height: usize,
    channels: usize,
    data: &'a [u8],
}

fn plain(image: &Image) -> Option<Plain<'_>> {
    let channels = match image.color() {
        ColorType::Gray => 1,
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        ColorType::GrayAlpha | ColorType::Cmyk => return None,
    };
    if image.bits() != 8 {
        return None;
    }
    Some(Plain {
        width: image.width() as usize,
        height: image.height() as usize,
        channels,
        data: image.as_u8()?,
    })
}

fn fir_resize(p: &Plain<'_>, w: usize, h: usize, k: Kernel) -> Result<Vec<u8>> {
    let pixel_type = match p.channels {
        1 => PixelType::U8,
        3 => PixelType::U8x3,
        _ => PixelType::U8x4,
    };
    let src = FirImage::from_vec_u8(p.width as u32, p.height as u32, p.data.to_vec(), pixel_type)?;
    let mut dst = FirImage::new(w as u32, h as u32, pixel_type);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(k.fir));
    Resizer::new().resize(&src, &mut dst, &options)?;
    Ok(dst.into_vec())
}

fn pic_scale_resize(p: &Plain<'_>, w: usize, h: usize, k: Kernel) -> Result<Vec<u8>> {
    let from = ImageSize::new(p.width, p.height);
    let to = ImageSize::new(w, h);
    let function = k.pic;
    let out = match p.channels {
        1 => pic_scale_safe::resize_plane8(p.data, from, to, function),
        3 => pic_scale_safe::resize_rgb8(p.data, from, to, function),
        _ => pic_scale_safe::resize_rgba8(p.data, from, to, function),
    };
    out.map_err(BenchError::Invalid)
}

fn run(imp: Imp, image: &Image, p: &Plain<'_>, w: usize, h: usize, k: Kernel) -> Result<Vec<u8>> {
    match imp {
        Imp::Imagia => {
            let out = image.resize(w as u32, h as u32, k.ours)?;
            out.as_u8()
                .map(<[u8]>::to_vec)
                .ok_or(BenchError::Missing("resize output is not 8 bit"))
        }
        Imp::FastImageResize => fir_resize(p, w, h, k),
        Imp::PicScaleSafe => pic_scale_resize(p, w, h, k),
    }
}

fn psnr(a: &[u8], b: &[u8]) -> Option<f64> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    let mse = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    Some(if mse == 0.0 {
        99.0
    } else {
        10.0 * (65025.0 / mse).log10()
    })
}

fn best_of<T>(runs: usize, mut f: impl FnMut() -> Result<T>) -> Result<(T, f64)> {
    let mut best = f64::INFINITY;
    let mut last = None;
    for _ in 0..runs.max(1) {
        let start = Instant::now();
        let value = f()?;
        best = best.min(start.elapsed().as_secs_f64());
        last = Some(value);
    }
    Ok((last.ok_or(BenchError::Missing("no run"))?, best))
}

/// Markdown table: time per implementation and PSNR against imagia (the reference column), for three filters.
pub fn bench(sources: &[(String, Image)], runs: usize) -> Result<String> {
    let mut table = String::from(
        "| image | size | target | filter | implementation | time ms | PSNR vs imagia dB |\n|---|---|---|---|---|---|---|\n",
    );
    let mut rows = 0;
    for (id, image) in sources {
        let Some(p) = plain(image) else { continue };
        for (num, den) in SCALES {
            let w = (p.width * num as usize / den as usize).max(1);
            let h = (p.height * num as usize / den as usize).max(1);
            for kernel in KERNELS {
                let mut reference: Option<Vec<u8>> = None;
                for imp in Imp::ALL {
                    let (out, seconds) = match best_of(runs, || run(imp, image, &p, w, h, kernel)) {
                        Ok(v) => v,
                        Err(e) => {
                            eprintln!("{id} {} {} {w}x{h}: {e:#}", kernel.label, imp.label());
                            continue;
                        }
                    };
                    let quality = match &reference {
                        None => None,
                        Some(r) => psnr(r, &out),
                    };
                    if reference.is_none() {
                        reference = Some(out);
                    }
                    let quality = quality.map_or_else(|| "-".to_owned(), |q| format!("{q:.2}"));
                    writeln!(
                        table,
                        "| {id} | {}x{} | {w}x{h} | {} | {} | {:.2} | {quality} |",
                        p.width,
                        p.height,
                        kernel.label,
                        imp.label(),
                        seconds * 1000.0
                    )?;
                    rows += 1;
                }
            }
        }
    }
    if rows == 0 {
        bail!("no 8-bit gray, RGB or RGBA inputs in the manifest");
    }
    Ok(table)
}
