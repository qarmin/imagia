#![cfg(all(feature = "png", feature = "tiff"))]
#![allow(clippy::unwrap_used)]

use imgalifier::{Batch, ColorType, Decode, Encode, Image};

fn picture(w: u32, h: u32, seed: u32) -> Image {
    let data: Vec<u8> = (0..w as usize * h as usize * 3)
        .map(|i| {
            (i as u32)
                .wrapping_mul(2_654_435_761)
                .wrapping_add(seed.wrapping_mul(97)) as u8
                ^ (i / 3 % w as usize) as u8
        })
        .collect();
    Image::from_u8(w, h, ColorType::Rgb, data).unwrap()
}

#[test]
fn batch_encode_with_mixed_encoders_equals_single_threaded_encodes() {
    let images: Vec<Image> = (0..6).map(|n| picture(40 + n * 13, 30 + n * 7, n)).collect();
    let refs: Vec<&Image> = images.iter().collect();
    let pick = |image: &Image| {
        if image.width().is_multiple_of(2) {
            Encode::Png
        } else {
            Encode::Tiff
        }
    };
    let want: Vec<Vec<u8>> = images
        .iter()
        .map(|image| image.encode_threaded(pick(image), 1).unwrap())
        .collect();
    for batch in [
        Batch::new().threads(1),
        Batch::new().threads(4),
        Batch::new().threads(9).per_image(3),
    ] {
        let got = batch.encode(&refs, pick);
        assert_eq!(got.len(), want.len());
        for (got, want) in got.iter().zip(&want) {
            assert_eq!(got.as_ref().unwrap(), want);
        }
    }
}

#[test]
fn batch_run_returns_results_in_input_order_and_shares_are_positive() {
    let items: Vec<usize> = (0..50).collect();
    for batch in [
        Batch::new().threads(1),
        Batch::new().threads(6),
        Batch::new().threads(0),
    ] {
        let out = batch.run(&items, |&n, inner| (n * 3, inner));
        assert_eq!(out.len(), items.len());
        for (n, (value, inner)) in out.iter().enumerate() {
            assert_eq!(*value, n * 3);
            assert!(*inner >= 1);
        }
    }
}

#[test]
fn batch_single_thread_budget_gives_every_image_one_thread() {
    let items = [1usize, 2, 3];
    let out = Batch::new().threads(1).run(&items, |_, inner| inner);
    assert_eq!(out, vec![1, 1, 1]);
}

#[test]
fn batch_decode_applies_the_configure_closure() {
    let image = picture(64, 48, 1);
    let file = image.encode(Encode::Png).unwrap();
    let plain = Decode::new(&file).threads(1).run().unwrap();
    let out = Batch::new()
        .threads(2)
        .decode(&[file.as_slice(), file.as_slice()], |d| d.threads(7));
    for got in out {
        assert_eq!(got.unwrap(), plain);
    }
}

#[test]
fn batch_decode_keeps_failures_local_to_their_image() {
    let image = picture(48, 32, 2);
    let good = image.encode(Encode::Png).unwrap();
    let bad = vec![0x13u8; 40];
    let truncated = good[..good.len() / 2].to_vec();
    let inputs = [
        good.as_slice(),
        bad.as_slice(),
        good.as_slice(),
        truncated.as_slice(),
        good.as_slice(),
    ];
    let plain = Decode::new(&good).threads(1).run().unwrap();
    for batch in [
        Batch::new().threads(1),
        Batch::new().threads(4),
        Batch::new().threads(3).per_image(2),
    ] {
        let out = batch.decode(&inputs, |d| d);
        assert_eq!(out.len(), inputs.len());
        for index in [0, 2, 4] {
            assert_eq!(out[index].as_ref().unwrap(), &plain);
        }
        out[1].as_ref().unwrap_err();
        out[3].as_ref().unwrap_err();
    }
}
