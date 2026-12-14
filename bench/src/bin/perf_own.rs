//! Times one decoder of ours or an in-process reference on one file: `perf_own <kind> <file> <threads> <reps>`.
//! Prints the median and best wall time in milliseconds of `reps` decodes, after one warm-up.

use std::time::Instant;

#[path = "../error.rs"]
#[expect(dead_code, unused_imports, unused_macros, reason = "shared with the other binaries")]
mod error;

use error::{BenchError, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, kind, file, threads, reps] = args.as_slice() else {
        return Err(BenchError::Usage("perf_own <kind> <file> <threads> <reps>"));
    };
    let bytes = std::fs::read(file)?;
    let threads: usize = threads.parse()?;
    let reps: usize = reps.parse()?;
    let run: Box<dyn Fn() -> Result<usize>> = match kind.as_str() {
        "jxl-own" => Box::new(|| Ok(imagia::Decode::new(&bytes).threads(threads).run()?.width() as usize)),
        "jxl-oxide" => Box::new(|| {
            let pool = if threads == 1 {
                jxl_oxide::JxlThreadPool::none()
            } else {
                jxl_oxide::JxlThreadPool::rayon(Some(threads))
            };
            let image = jxl_oxide::JxlImage::builder()
                .pool(pool)
                .read(std::io::Cursor::new(&bytes))
                .map_err(|e| BenchError::decoder(&e))?;
            let render = image.render_frame(0).map_err(|e| BenchError::decoder(&e))?;
            let planes = render.image_all_channels();
            Ok(planes.buf().iter().map(|v| v.to_bits() as usize & 1).sum::<usize>() + planes.width())
        }),
        "j2k-own" => Box::new(|| Ok(imagia::Decode::new(&bytes).threads(threads).run()?.width() as usize)),
        "jpeg-own" => Box::new(|| Ok(imagia::Decode::new(&bytes).threads(threads).run()?.width() as usize)),
        "jpeg-zune" => Box::new(|| {
            let mut decoder = zune_jpeg::JpegDecoder::new(zune_core::bytestream::ZCursor::new(&bytes));
            Ok(decoder.decode()?.len())
        }),
        "jpeg-decoder" => Box::new(|| {
            let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(&bytes));
            Ok(decoder.decode()?.len())
        }),
        "png-own" | "tiff-own" | "webp-own" => {
            Box::new(|| Ok(imagia::Decode::new(&bytes).threads(threads).run()?.width() as usize))
        }
        "png-crate" => Box::new(|| {
            let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info()?;
            let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
            Ok(reader.next_frame(&mut buf)?.buffer_size())
        }),
        "tiff-crate" => Box::new(|| {
            let mut decoder = tiff::decoder::Decoder::new(std::io::Cursor::new(&bytes))?;
            let _ = decoder.read_image()?;
            Ok(1)
        }),
        "webp-image" => Box::new(|| {
            let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(&bytes))?;
            let mut buf = vec![0; decoder.output_buffer_size().unwrap_or(0)];
            decoder.read_image(&mut buf)?;
            Ok(buf.len())
        }),
        "webpfast-enc" | "webp-image-enc" | "tiff-deflate-enc" | "tiff-crate-enc" => {
            let image = imagia::decode(&bytes)?;
            let (w, h) = (image.width(), image.height());
            let rgb = image.to_color(imagia::ColorType::Rgb);
            let raw: Vec<u8> = rgb.as_u8().unwrap().to_vec();
            let kind = kind.clone();
            Box::new(move || match kind.as_str() {
                "webpfast-enc" => Ok(image.encode_threaded(imagia::Encode::WebpFast, threads)?.len()),
                "tiff-deflate-enc" => Ok(image.encode_threaded(imagia::Encode::Tiff, threads)?.len()),
                "webp-image-enc" => {
                    let mut out = Vec::new();
                    image_webp::WebPEncoder::new(&mut out).encode(&raw, w, h, image_webp::ColorType::Rgb8)?;
                    Ok(out.len())
                }
                _ => {
                    let mut out = std::io::Cursor::new(Vec::new());
                    use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype};
                    let mut enc =
                        TiffEncoder::new(&mut out)?.with_compression(Compression::Deflate(DeflateLevel::default()));
                    enc.write_image::<colortype::RGB8>(w, h, &raw)?;
                    Ok(out.get_ref().len())
                }
            })
        }
        other => {
            return Err(BenchError::Unknown {
                kind: "kind",
                name: other.to_string(),
            });
        }
    };
    run()?;
    let mut times: Vec<f64> = (0..reps)
        .map(|_| {
            let start = Instant::now();
            run().map(|_| start.elapsed().as_secs_f64() * 1000.0)
        })
        .collect::<Result<_>>()?;
    times.sort_by(f64::total_cmp);
    println!("{:.1} {:.1}", times[times.len() / 2], times[0]);
    Ok(())
}
