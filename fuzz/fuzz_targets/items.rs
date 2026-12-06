#![no_main]
#![allow(dead_code, clippy::all)]

use imgalifier::codecs::heif::hevc::HevcBackend;
use imgalifier::codecs::heif::{Decoder, Limits};

#[path = "../../tests/heif_common/mod.rs"]
mod common;
use common::{bx, build, clap, full, grid_payload, ispe, nclx, ItemSpec};

const LIMITS: Limits = Limits { max_items: 64, max_item_bytes: 4 << 20, max_pixels: 1 << 16, max_grid_tiles: 16, max_threads: 1 };

struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn byte(&mut self) -> u8 {
        let (&b, rest) = self.0.split_first().unwrap_or((&0, &[]));
        self.0 = rest;
        b
    }

    fn blob(&mut self, unit: usize, modulo: usize) -> Vec<u8> {
        let n = (usize::from(self.byte()) % modulo) * unit;
        self.take(n)
    }

    fn take(&mut self, n: usize) -> Vec<u8> {
        let n = n.min(self.0.len());
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        head.to_vec()
    }
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let mut inp = Input(data);
    let kinds: [&[u8; 4]; 5] = [b"jpeg", b"unci", b"hvc1", b"grid", b"iovl"];
    let kind = *kinds[usize::from(inp.byte()) % kinds.len()];
    let (w, h) = (u32::from(inp.byte() % 40) + 1, u32::from(inp.byte() % 40) + 1);
    let transforms = inp.byte();
    let hvcc = inp.blob(1, 64);
    let unc = inp.blob(1, 64);
    let cmpd = inp.blob(1, 32);
    let compression = [*b"defl", *b"zlib", *b"brot", *b"xxxx"][usize::from(inp.byte() % 4)];

    // property indices (1-based): 1 ispe, 2 hvcC, 3 uncC, 4 cmpd, 5 cmpC, 6 clap, 7 irot, 8 imir, 9 nclx
    let properties = vec![
        ispe(w, h),
        bx(*b"hvcC", &hvcc),
        full(*b"uncC", 0, &unc),
        full(*b"cmpd", 0, &cmpd),
        full(*b"cmpC", 0, &compression),
        clap(u32::from(inp.byte() % 40) + 1, u32::from(inp.byte() % 40) + 1, i32::from(inp.byte()) - 128, i32::from(inp.byte()) - 128),
        bx(*b"irot", &[inp.byte() % 4]),
        bx(*b"imir", &[inp.byte() % 2]),
        nclx(u16::from(inp.byte() % 24), 2, u16::from(inp.byte() % 24), inp.byte() & 1 == 0),
    ];
    let mut props = vec![1u8];
    match &kind {
        b"hvc1" => props.push(2),
        b"unci" => props.extend([3, 4, 5].into_iter().take(3 - usize::from(transforms & 1))),
        _ => {}
    }
    for (bit, index) in [(2, 6u8), (4, 7), (8, 8), (16, 9)] {
        if transforms & bit != 0 {
            props.push(index);
        }
    }

    let tile_count = u16::from(inp.byte() % 4) + 1;
    let primary_payload = match &kind {
        b"grid" => {
            let mut p = grid_payload(inp.byte() % 3 + 1, inp.byte() % 3 + 1, (w * 2) as u16, (h * 2) as u16);
            p.extend(inp.blob(1, 8));
            p
        }
        b"iovl" => inp.blob(1, 48),
        _ => inp.blob(8, 256),
    };
    let mut items = vec![ItemSpec { id: 1, kind: kinds_static(&kind), payload: primary_payload, props }];
    let mut refs = Vec::new();
    if matches!(&kind, b"grid" | b"iovl") {
        let mut tiles = Vec::new();
        for id in 2..2 + tile_count {
            let tile_kind: &'static [u8; 4] = if inp.byte() & 1 == 0 { b"hvc1" } else { b"jpeg" };
            let payload = inp.blob(4, 256);
            let props = if tile_kind == b"hvc1" { vec![1, 2] } else { vec![1] };
            items.push(ItemSpec { id, kind: tile_kind, payload, props });
            tiles.push(id);
        }
        refs.push((if &kind == b"grid" { b"dimg" } else { b"dimg" }, 1u16, tiles));
    }
    let file = build(&items, &properties, &refs, 1);
    if let Ok(d) = Decoder::new(&file, HevcBackend::default(), LIMITS) {
        let _ = d.info();
        let _ = d.decode_primary();
    }
});

fn kinds_static(kind: &[u8; 4]) -> &'static [u8; 4] {
    match kind {
        b"jpeg" => b"jpeg",
        b"unci" => b"unci",
        b"hvc1" => b"hvc1",
        b"grid" => b"grid",
        _ => b"iovl",
    }
}
