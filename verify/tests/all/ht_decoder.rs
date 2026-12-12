//! The own HT block decoder against the htj2k crate (port of OpenJPH): cleanup passes encoded by the crate, refinement
//! segments of random bytes (both decoders must read them the same way), and fully random segments.

use htj2k::coding::{decode_codeblock32, encode_codeblock32};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

const STRIDE_PAD: usize = 8;

fn reference(
    cleanup: &[u8],
    refinement: &[u8],
    w: usize,
    h: usize,
    mm: u32,
    passes: u32,
    causal: bool,
) -> Option<Vec<i32>> {
    let stride = w + STRIDE_PAD;
    let mut out = vec![0u32; stride * (h + 5) + 8];
    let mut coded = cleanup.to_vec();
    coded.extend_from_slice(refinement);
    let ok = decode_codeblock32(
        &coded,
        &mut out,
        mm,
        passes,
        cleanup.len() as u32,
        refinement.len() as u32,
        w as u32,
        h as u32,
        stride as u32,
        causal,
    );
    ok.then(|| {
        let mut v = Vec::new();
        for y in 0..h {
            for &s in &out[y * stride..y * stride + w] {
                let m = ((s & 0x7FFF_FFFF) >> 1) as i32;
                v.push(if s >> 31 != 0 { -m } else { m });
            }
        }
        v
    })
}

fn encode(rng: &mut Rng, w: usize, h: usize, mm: u32) -> Option<Vec<u8>> {
    let p = 30 - mm;
    let density = rng.next() % 4;
    let buf: Vec<u32> = (0..w * h)
        .map(|_| {
            if rng.next() % 4 < density {
                return 0;
            }
            let bits = rng.next() % (31 - p + 1);
            let mag = if bits == 0 {
                0
            } else {
                rng.next() & ((1u32 << bits) - 1)
            };
            ((rng.next() & 1) << 31) | (mag << p)
        })
        .collect();
    if buf.iter().all(|&v| v & 0x7FFF_FFFF == 0) {
        return None;
    }
    let mut coded = Vec::new();
    encode_codeblock32(&buf, mm, 1, w as u32, h as u32, w as u32, &mut coded).ok()?;
    Some(coded)
}

#[allow(clippy::too_many_arguments, reason = "one flat call per fixture")]
fn compare(cleanup: &[u8], refinement: &[u8], w: usize, h: usize, mm: u32, passes: u32, causal: bool, what: &str) {
    let numbps = 29 - mm;
    let segments: [&[u8]; 2] = [cleanup, refinement];
    let own = imagia::ht_decode_block_half(&segments, w, h, numbps, passes, causal);
    let want = reference(cleanup, refinement, w, h, mm, passes, causal);
    assert_eq!(own, want, "{what}: {w}x{h} mm {mm} passes {passes} causal {causal}");
}

fn block_size(rng: &mut Rng) -> (usize, usize) {
    let (w, h) = ((rng.next() % 64 + 1) as usize, (rng.next() % 64 + 1) as usize);
    if w * h > 4096 { (w, 4096 / w) } else { (w, h) }
}

#[test]
fn cleanup_matches_crate() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut done = 0;
    for _ in 0..4000 {
        let (w, h) = block_size(&mut rng);
        let mm = rng.next() % 29;
        if let Some(coded) = encode(&mut rng, w, h, mm) {
            compare(&coded, &[], w, h, mm, 1, false, "cleanup");
            done += 1;
        }
    }
    assert!(done > 3000);
}

#[test]
fn refinement_passes_match_crate() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    for _ in 0..4000 {
        let (w, h) = block_size(&mut rng);
        let mm = rng.next() % 29;
        let Some(coded) = encode(&mut rng, w, h, mm) else {
            continue;
        };
        let len = (rng.next() % 600 + 1) as usize;
        let mut refinement: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if rng.next().is_multiple_of(2) {
            for b in &mut refinement {
                *b &= 0x7F;
            }
        }
        let passes = 2 + rng.next() % 2;
        compare(
            &coded,
            &refinement,
            w,
            h,
            mm,
            passes,
            rng.next().is_multiple_of(2),
            "refinement",
        );
    }
}

#[test]
fn random_segments_agree_with_crate() {
    let mut rng = Rng(0xDEAD_BEEF_CAFE_F00D);
    for _ in 0..20000 {
        let (w, h) = ((rng.next() % 40 + 1) as usize, (rng.next() % 40 + 1) as usize);
        let len = (rng.next() % 300 + 2) as usize;
        let mut cleanup: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let scup = (rng.next() as usize % len).max(2).min(len);
        cleanup[len - 1] = (scup >> 4) as u8;
        cleanup[len - 2] = (cleanup[len - 2] & 0xF0) | (scup & 0xF) as u8;
        let refinement: Vec<u8> = (0..rng.next() % 100).map(|_| rng.next() as u8).collect();
        let mm = rng.next() % 29;
        let passes = 1 + rng.next() % 3;
        compare(
            &cleanup,
            &refinement,
            w,
            h,
            mm,
            passes,
            rng.next().is_multiple_of(2),
            "random",
        );
    }
}
