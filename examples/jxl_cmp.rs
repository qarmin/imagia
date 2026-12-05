//! Scratch: compares the own JPEG XL decoder with `decode` on one file and prints the first differences.
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use imgalifier::{Image, decode, decode_jxl_own};

fn samples(image: &Image) -> Vec<i32> {
    match (image.as_u8(), image.as_u16()) {
        (Some(v), _) => v.iter().map(|&x| i32::from(x)).collect(),
        (_, Some(v)) => v.iter().map(|&x| i32::from(x)).collect(),
        _ => Vec::new(),
    }
}

fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).expect("file")).unwrap();
    let reference = decode(&bytes);
    let own = decode_jxl_own(&bytes, 1);
    match (&reference, &own) {
        (Ok(r), Ok(o)) => {
            println!("ref {}x{} bits {} {:?}; own {}x{} bits {} {:?}", r.width(), r.height(), r.bits(), r.color(), o.width(), o.height(), o.bits(), o.color());
            let (a, b) = (samples(r), samples(o));
            let diffs: Vec<_> = a.iter().zip(&b).enumerate().filter(|(_, (x, y))| x != y).take(12).collect();
            println!("first differences (index, ref, own): {:?}", diffs.iter().map(|(i, (x, y))| (*i, **x, **y)).collect::<Vec<_>>());
            if let Some(third) = std::env::args().nth(2).and_then(|p| decode(&std::fs::read(p).unwrap()).ok()) {
                let t = samples(&third);
                let worst = |x: &[i32]| x.iter().zip(&t).map(|(p, q)| (p - q).abs()).max().unwrap_or(-1);
                let count = |x: &[i32]| x.iter().zip(&t).filter(|(p, q)| p != q).count();
                println!("against the third file: ref worst {} ({} differ), own worst {} ({} differ)", worst(&a), count(&a), worst(&b), count(&b));
            }
            println!("first samples ref {:?} own {:?}", &a[..12.min(a.len())], &b[..12.min(b.len())]);
        }
        _ => println!("ref {:?}\nown {:?}", reference.map(|_| ()), own.map(|_| ())),
    }
}
