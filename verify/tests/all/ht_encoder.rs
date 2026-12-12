//! The own HT cleanup encoder against the htj2k crate (a port of OpenJPH): byte-identical codeword segments.
#![allow(clippy::unwrap_used, clippy::expect_used)]

fn lcg(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*state >> 33) as u32
}

fn reference(coefficients: &[i32], w: usize, h: usize, k_max: u32) -> Vec<u8> {
    let shift = 31 - k_max;
    let buf: Vec<u32> = coefficients
        .iter()
        .map(|&c| (u32::from(c < 0) << 31) | (c.unsigned_abs() << shift))
        .collect();
    let mut coded = Vec::new();
    htj2k::coding::encode_codeblock32(&buf, k_max - 1, 1, w as u32, h as u32, w as u32, &mut coded).unwrap();
    coded
}

fn check(coefficients: &[i32], w: usize, h: usize, what: &str) {
    let (own, numbps) = imagia::fuzz_ht_encode_block(coefficients, w, h);
    let largest = coefficients.iter().map(|c| c.unsigned_abs()).max().unwrap();
    if largest == 0 {
        assert!(own.is_empty() && numbps == 0, "{what}: all zero");
        return;
    }
    assert_eq!(numbps, 32 - largest.leading_zeros(), "{what}: numbps");
    for k_max in [numbps, numbps + 1, numbps + 3, 30] {
        if (numbps..=30).contains(&k_max) {
            assert_eq!(
                own,
                reference(coefficients, w, h, k_max),
                "{what} {w}x{h} k_max {k_max}"
            );
        }
    }
}

fn block(w: usize, h: usize, state: &mut u64, density: u32, bits: u32) -> Vec<i32> {
    (0..w * h)
        .map(|_| {
            if lcg(state) % 100 >= density {
                return 0;
            }
            let magnitude = (lcg(state) >> (32 - bits)) as i32;
            if lcg(state) & 1 == 0 { magnitude } else { -magnitude }
        })
        .collect()
}

#[test]
fn random_blocks_match_the_reference() {
    let mut state = 0x1234_5678_9abc_def0;
    let sizes = [4, 5, 7, 8, 12, 16, 17, 31, 32, 33, 64];
    for &w in &sizes {
        for &h in &sizes {
            if w * h > 4096 {
                continue;
            }
            for (density, bits) in [(100, 8), (100, 30), (30, 10), (5, 16), (60, 1), (100, 2), (15, 29)] {
                let data = block(w, h, &mut state, density, bits);
                if data.iter().any(|&c| c != 0) {
                    check(&data, w, h, &format!("density {density} bits {bits}"));
                }
            }
        }
    }
}

#[test]
fn degenerate_blocks_match_the_reference() {
    let mut state = 99;
    check(&[0; 64], 8, 8, "zeros");
    for (w, h) in [(1, 1), (1, 7), (9, 1), (3, 3), (2, 5)] {
        let data = block(w, h, &mut state, 100, 12);
        if data.iter().any(|&c| c != 0) {
            check(&data, w, h, "tiny");
        }
    }
    for (w, h) in [(4, 4), (64, 64), (32, 128), (128, 32), (16, 7)] {
        for at in [0, w * h / 2, w * h - 1] {
            for value in [1, -1, 2, 77, (1 << 30) - 1, -((1 << 30) - 1)] {
                let mut data = vec![0; w * h];
                data[at] = value;
                check(&data, w, h, "single sample");
            }
        }
        check(&vec![(1 << 30) - 1; w * h], w, h, "maximum");
        check(&vec![-((1 << 30) - 1); w * h], w, h, "minimum");
        check(&vec![1; w * h], w, h, "ones");
    }
}
