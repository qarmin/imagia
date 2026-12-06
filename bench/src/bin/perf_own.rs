//! Times one decoder of ours or an in-process reference on one file: `perf_own <kind> <file> <threads> <reps>`.
//! Prints the median and best wall time in milliseconds of `reps` decodes, after one warm-up.

use std::time::Instant;

use anyhow::{Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, kind, file, threads, reps] = args.as_slice() else {
        bail!("usage: perf_own <kind> <file> <threads> <reps>");
    };
    let bytes = std::fs::read(file)?;
    let threads: usize = threads.parse()?;
    let reps: usize = reps.parse()?;
    let run: Box<dyn Fn() -> Result<usize>> = match kind.as_str() {
        "jxl-own" => Box::new(|| Ok(imgalifier::Decode::new(&bytes).threads(threads).run()?.width() as usize)),
        "jxl-oxide" => Box::new(|| {
            let pool = if threads == 1 {
                jxl_oxide::JxlThreadPool::none()
            } else {
                jxl_oxide::JxlThreadPool::rayon(Some(threads))
            };
            let image = jxl_oxide::JxlImage::builder()
                .pool(pool)
                .read(std::io::Cursor::new(&bytes))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let render = image.render_frame(0).map_err(|e| anyhow::anyhow!("{e}"))?;
            let planes = render.image_all_channels();
            Ok(planes.buf().iter().map(|v| v.to_bits() as usize & 1).sum::<usize>() + planes.width())
        }),
        "j2k-own" => Box::new(|| Ok(imgalifier::Decode::new(&bytes).threads(threads).run()?.width() as usize)),
        "jpeg-own" => Box::new(|| Ok(imgalifier::Decode::new(&bytes).threads(threads).run()?.width() as usize)),
        "jpeg-zune" => Box::new(|| {
            let mut decoder = zune_jpeg::JpegDecoder::new(zune_core::bytestream::ZCursor::new(&bytes));
            Ok(decoder.decode()?.len())
        }),
        "jpeg-decoder" => Box::new(|| {
            let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(&bytes));
            Ok(decoder.decode()?.len())
        }),
        other => bail!("unknown kind {other}"),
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
