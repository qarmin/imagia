#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Decode, Encode, Image};

fn picture(w: u32, h: u32) -> Image {
    let data = (0..w * h)
        .map(|i| ((i % w) * 5 + (i / w) * 3 + (i * 7 % 11)) as u8)
        .collect();
    Image::from_u8(w, h, ColorType::Gray, data).unwrap()
}

fn crate_decode(bytes: &[u8]) -> Vec<u8> {
    let mut cs = htj2k::codestream::Codestream::new();
    cs.read_headers(bytes).map_err(|e| format!("{e:?}")).unwrap();
    let siz = cs.access_siz();
    let w = (siz.get_image_extent().x - siz.get_image_offset().x) as usize;
    cs.create().unwrap();
    let mut out = Vec::new();
    while let Some((_, line)) = cs.pull().unwrap() {
        out.extend(line.i32().iter().take(w).map(|&v| v as u8));
    }
    out
}

#[test]
fn own_stream_decodes_with_the_crate() {
    let img = picture(33, 21);
    let bytes = img
        .encode(Encode::Htj2k {
            decompositions: 3,
            rpcl: false,
        })
        .unwrap();
    assert_eq!(crate_decode(&bytes), img.as_u8().unwrap(), "crate decodes own stream");
}

#[test]
fn crate_stream_decodes_with_own() {
    let img = picture(33, 21);
    let mut enc = htj2k::codestream::Encoder::new();
    let siz = enc.access_siz_mut().unwrap();
    siz.set_image_extent(htj2k::types::Point::new(33, 21));
    siz.set_num_components(1);
    siz.set_component(0, htj2k::types::Point::new(1, 1), 8, false).unwrap();
    let cod = enc.access_cod_mut().unwrap();
    cod.set_reversible(true);
    cod.set_color_transform(false);
    cod.set_block_dims(64, 64).unwrap();
    cod.set_num_decomposition(3).unwrap();
    cod.set_progression_order("LRCP").unwrap();
    enc.set_planar(false).unwrap();
    enc.set_version_comment(None).unwrap();
    let mut out = Vec::new();
    enc.write_headers(&mut out, &[]).unwrap();
    let px = img.as_u8().unwrap();
    let mut row = 0;
    while let Some((_, line)) = enc.exchange().unwrap() {
        for (x, d) in line.iter_mut().enumerate().take(33) {
            *d = i32::from(px[row * 33 + x]);
        }
        row += 1;
    }
    enc.flush(&mut out).unwrap();
    let back = Decode::new(&out).run().unwrap();
    assert_eq!(back, img, "own decodes crate stream");
}

#[test]
fn own_block_round_trip() {
    for (w, h, seed) in [(8usize, 8usize, 1u32), (33, 21, 2), (64, 64, 3), (5, 3, 4)] {
        let mut s = seed;
        let block: Vec<i32> = (0..w * h)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                ((s >> 16) as i32 % 200) - 100
            })
            .collect();
        let (bytes, numbps) = imagia::fuzz_ht_encode_block(&block, w, h);
        let got = imagia::ht_decode_block_half(&[&bytes], w, h, 1, 1, false).expect("decodes");
        let back: Vec<i32> = got.iter().map(|&v| v / 2).collect();
        assert_eq!(back, block, "{w}x{h} numbps {numbps}");
    }
}
