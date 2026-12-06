//! Prints the PSNR in dB between two images of the same size: `psnr <a> <b>`.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use imgalifier::Decode;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let load = |path: &str| Decode::new(&std::fs::read(path).unwrap()).run().unwrap();
    let (a, b) = (load(&args[1]), load(&args[2]));
    let (a, b) = (
        a.to_color(imgalifier::ColorType::Rgb),
        b.to_color(imgalifier::ColorType::Rgb),
    );
    let (x, y) = (a.as_u8().unwrap(), b.as_u8().unwrap());
    let mse = x
        .iter()
        .zip(y)
        .map(|(&p, &q)| (f64::from(p) - f64::from(q)).powi(2))
        .sum::<f64>()
        / x.len() as f64;
    println!("{:.2}", 10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10());
}
