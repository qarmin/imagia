//! Hand-built AVIF containers around real AV1 payloads, shared by the integration tests.

#![allow(clippy::unwrap_used, reason = "test helpers on known-size buffers")]
#![expect(
    dead_code,
    reason = "shared by several test binaries and benches, each uses part of it"
)]

/// Never called: keeps the `dead_code` expectation above fulfilled in binaries that happen to use everything else.
pub fn unused_in_every_binary() {}

pub fn bx(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(&kind);
    v.extend_from_slice(body);
    v
}

pub fn full(kind: [u8; 4], version: u8, body: &[u8]) -> Vec<u8> {
    let mut b = vec![version, 0, 0, 0];
    b.extend_from_slice(body);
    bx(kind, &b)
}

pub struct ItemSpec {
    pub id: u16,
    pub kind: &'static [u8; 4],
    pub payload: Vec<u8>,
    pub props: Vec<u8>,
}

/// Builds `ftyp + meta + mdat`; `refs` are (type, from, to-list) entries of `iref`.
pub fn build(items: &[ItemSpec], properties: &[Vec<u8>], refs: &[(&[u8; 4], u16, Vec<u16>)], primary: u16) -> Vec<u8> {
    let ftyp = bx(*b"ftyp", b"avif\0\0\0\0avifmif1");
    let meta = |base: u32| {
        let mut m = Vec::new();
        m.extend(full(*b"pitm", 0, &primary.to_be_bytes()));
        let mut iinf = (items.len() as u16).to_be_bytes().to_vec();
        for it in items {
            let mut infe = it.id.to_be_bytes().to_vec();
            infe.extend_from_slice(&[0, 0]);
            infe.extend_from_slice(it.kind);
            infe.push(0);
            iinf.extend(full(*b"infe", 2, &infe));
        }
        m.extend(full(*b"iinf", 0, &iinf));
        let mut iloc = vec![0x44, 0x00];
        iloc.extend_from_slice(&(items.len() as u16).to_be_bytes());
        let mut off = base;
        for it in items {
            iloc.extend_from_slice(&it.id.to_be_bytes());
            iloc.extend_from_slice(&[0, 0, 0, 1]);
            iloc.extend_from_slice(&off.to_be_bytes());
            iloc.extend_from_slice(&(it.payload.len() as u32).to_be_bytes());
            off += it.payload.len() as u32;
        }
        m.extend(full(*b"iloc", 0, &iloc));
        if !refs.is_empty() {
            let mut iref = Vec::new();
            for (kind, from, to) in refs {
                let mut r = from.to_be_bytes().to_vec();
                r.extend_from_slice(&(to.len() as u16).to_be_bytes());
                for t in to {
                    r.extend_from_slice(&t.to_be_bytes());
                }
                iref.extend(bx(**kind, &r));
            }
            m.extend(full(*b"iref", 0, &iref));
        }
        let ipco = bx(*b"ipco", &properties.concat());
        let mut ipma = (items.len() as u32).to_be_bytes().to_vec();
        for it in items {
            ipma.extend_from_slice(&it.id.to_be_bytes());
            ipma.push((it.props.len()) as u8);
            ipma.extend_from_slice(&it.props);
        }
        m.extend(bx(*b"iprp", &[ipco, full(*b"ipma", 0, &ipma)].concat()));
        full(*b"meta", 0, &m)
    };
    let mdat_payload: Vec<u8> = items.iter().flat_map(|i| i.payload.clone()).collect();
    let base = (ftyp.len() + meta(0).len() + 8) as u32;
    [ftyp, meta(base), bx(*b"mdat", &mdat_payload)].concat()
}

/// The AV1 item of an AVIF file written by ffmpeg: its `av1C` body and the data of the primary item.
pub struct Av1Item {
    pub config: Vec<u8>,
    pub payload: Vec<u8>,
}

/// Finds `av1C` and the sole `mdat` of a single-item AVIF file (the fixtures without alpha).
pub fn single_item(avif: &[u8]) -> Av1Item {
    let at = avif.windows(4).position(|w| w == b"av1C").expect("av1C box");
    let size = u32::from_be_bytes(avif[at - 4..at].try_into().unwrap()) as usize;
    let config = avif[at + 4..at - 4 + size].to_vec();
    let mdat = avif.windows(4).position(|w| w == b"mdat").expect("mdat box");
    let mdat_size = u32::from_be_bytes(avif[mdat - 4..mdat].try_into().unwrap()) as usize;
    Av1Item {
        config,
        payload: avif[mdat + 4..mdat - 4 + mdat_size].to_vec(),
    }
}

pub fn ispe(w: u32, h: u32) -> Vec<u8> {
    let mut body = w.to_be_bytes().to_vec();
    body.extend_from_slice(&h.to_be_bytes());
    full(*b"ispe", 0, &body)
}

pub fn nclx(primaries: u16, transfer: u16, matrix: u16, full_range: bool) -> Vec<u8> {
    let mut body = b"nclx".to_vec();
    for v in [primaries, transfer, matrix] {
        body.extend_from_slice(&v.to_be_bytes());
    }
    body.push(if full_range { 0x80 } else { 0 });
    bx(*b"colr", &body)
}

pub fn clap(width: u32, height: u32, h_off: i32, v_off: i32) -> Vec<u8> {
    let mut body = Vec::new();
    for (n, d) in [(width, 1u32), (height, 1)] {
        body.extend_from_slice(&n.to_be_bytes());
        body.extend_from_slice(&d.to_be_bytes());
    }
    for (n, d) in [(h_off, 1u32), (v_off, 1)] {
        body.extend_from_slice(&n.to_be_bytes());
        body.extend_from_slice(&d.to_be_bytes());
    }
    bx(*b"clap", &body)
}

pub fn grid_payload(rows: u8, columns: u8, width: u16, height: u16) -> Vec<u8> {
    let mut v = vec![0, 0, rows - 1, columns - 1];
    v.extend_from_slice(&width.to_be_bytes());
    v.extend_from_slice(&height.to_be_bytes());
    v
}
