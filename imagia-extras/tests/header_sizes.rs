//! Text headers with sizes beyond `u32`: refused as over the limits instead of being cut to their low 32 bits.
#![cfg(all(feature = "fits", feature = "xbm", feature = "xpm"))]
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use imagia::{Decode, Error, Limits};
use imagia_extras::Extras;

fn fits(cards: &[(&str, &str)], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (key, value) in cards {
        out.extend_from_slice(format!("{:<80}", format!("{key:<8}= {value:>20}")).as_bytes());
    }
    out.extend_from_slice(format!("{:<80}", "END").as_bytes());
    out.resize(2880, b' ');
    out.extend_from_slice(data);
    out
}

#[test]
fn sides_beyond_u32_are_over_every_limit() {
    let big = "4294967296";
    let xbm = format!("#define a_width {big}\n#define a_height {big}\nstatic char a_bits[] = {{ 0x00 }};\n");
    let xpm =
        "/* XPM */\nstatic char *a[] = {\n\"2305843009213693953 1 1 8\",\n\"aaaaaaaa c #000000\",\n\"aaaaaaaa\"};\n";
    let file = |bitpix| {
        fits(
            &[
                ("SIMPLE", "T"),
                ("BITPIX", bitpix),
                ("NAXIS", "2"),
                ("NAXIS1", big),
                ("NAXIS2", big),
            ],
            &[0; 2880],
        )
    };
    for bytes in [
        xbm.into_bytes(),
        xpm.as_bytes().to_vec(),
        file("8"),
        file("32"),
        file("-32"),
    ] {
        for limits in [Limits::default(), Limits::none()] {
            let result = Decode::new(&bytes).decoder(Arc::new(Extras)).limits(limits).run();
            assert!(
                matches!(result, Err(Error::LimitExceeded { .. })),
                "{:?}: {result:?}",
                String::from_utf8_lossy(&bytes[..20.min(bytes.len())])
            );
        }
    }
}

#[test]
fn fits_axes_of_length_one_are_ignored() {
    let decode = |axes: &[&str]| {
        let count = axes.len().to_string();
        let names: Vec<String> = (1..=axes.len()).map(|i| format!("NAXIS{i}")).collect();
        let mut cards = vec![("SIMPLE", "T"), ("BITPIX", "8"), ("NAXIS", &count)];
        cards.extend(names.iter().map(String::as_str).zip(axes.iter().copied()));
        let file = fits(&cards, &[1, 2, 3, 4, 5, 6]);
        Decode::new(&file).decoder(Arc::new(Extras)).run()
    };
    // the first row of a FITS image is the bottom one
    let gray = [5, 6, 3, 4, 1, 2];
    for axes in [&["2", "3"][..], &["2", "3", "1"], &["2", "3", "1", "1"]] {
        assert_eq!(decode(axes).unwrap().as_u8().unwrap(), gray, "{axes:?}");
    }
    for axes in [&["2", "1", "3"][..], &["2", "1", "3", "1"]] {
        assert_eq!(decode(axes).unwrap().as_u8().unwrap(), [1, 3, 5, 2, 4, 6], "{axes:?}");
    }
    for axes in [&["6"][..], &["1", "3", "2"], &["1", "1", "3", "2"]] {
        assert!(matches!(decode(axes), Err(Error::Unsupported { .. })), "{axes:?}");
    }
}

#[test]
fn fits_numbers_may_use_the_fortran_exponent() {
    let data = 1.5f32.to_be_bytes();
    let file = fits(
        &[
            ("SIMPLE", "T"),
            ("BITPIX", "-32"),
            ("NAXIS", "2"),
            ("NAXIS1", "1"),
            ("NAXIS2", "1"),
            ("BSCALE", "2.5D-1"),
            ("BZERO", "1.0D+00"),
        ],
        &data,
    );
    let image = Decode::new(&file).decoder(Arc::new(Extras)).run_float().unwrap();
    assert!((image.data()[0] - 1.375).abs() < 1e-6);
}
