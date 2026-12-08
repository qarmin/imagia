//! Hand-built HEIF containers shared by the integration tests; every test binary uses only part of it.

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
    let ftyp = bx(*b"ftyp", b"mif1\0\0\0\0mif1");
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

pub fn pack_bits(fields: &[(u32, usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    for &(value, bits) in fields {
        for i in (0..bits).rev() {
            if pos.is_multiple_of(8) {
                out.push(0);
            }
            if let Some(last) = out.last_mut() {
                *last |= (((value >> i) & 1) as u8) << (7 - pos % 8);
            }
            pos += 1;
        }
    }
    out
}

/// Everything the `mini` box can carry that the decoder understands; unset options are left out of the bit stream.
pub struct MiniSpec {
    pub minor_brand: [u8; 4],
    pub version: u32,
    pub float: bool,
    pub full_range: bool,
    pub explicit_cicp: Option<(u32, u32, u32)>,
    pub explicit_codec_types: bool,
    pub icc: Option<Vec<u8>>,
    pub clli: Option<(u16, u16)>,
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
    pub subsampling: u32,
    pub orientation: u32,
    pub large_dims: bool,
    pub width: u32,
    pub height: u32,
    pub bit_depth: u32,
    pub large_config: bool,
    pub large_data: bool,
    pub main_config: Vec<u8>,
    pub main_data: Vec<u8>,
    /// Alpha item data and its own codec configuration (empty: the main one is reused).
    pub alpha: Option<(Vec<u8>, Vec<u8>)>,
}

impl Default for MiniSpec {
    fn default() -> Self {
        Self {
            minor_brand: *b"avif",
            version: 0,
            float: false,
            full_range: true,
            explicit_cicp: None,
            explicit_codec_types: false,
            icc: None,
            clli: None,
            exif: None,
            xmp: None,
            subsampling: 0,
            orientation: 1,
            large_dims: false,
            width: 4,
            height: 2,
            bit_depth: 8,
            large_config: false,
            large_data: false,
            main_config: vec![9, 8],
            main_data: vec![0],
            alpha: None,
        }
    }
}

impl MiniSpec {
    pub fn file(&self) -> Vec<u8> {
        let mut ftyp = b"mif3".to_vec();
        ftyp.extend_from_slice(&self.minor_brand);
        ftyp.extend_from_slice(b"mif3");
        [bx(*b"ftyp", &ftyp), bx(*b"mini", &self.body())].concat()
    }

    pub fn body(&self) -> Vec<u8> {
        let dim_bits = if self.large_dims { 15 } else { 7 };
        let config_bits = if self.large_config { 12 } else { 3 };
        let data_bits = if self.large_data { 28 } else { 15 };
        let hdr = self.clli.is_some();
        let metadata = self.icc.is_some() || self.exif.is_some() || self.xmp.is_some();
        let flag = |b: bool| (u32::from(b), 1);
        let mut f = vec![
            (self.version, 2),
            flag(self.explicit_codec_types),
            flag(self.float),
            flag(self.full_range),
            flag(self.alpha.is_some()),
            flag(self.explicit_cicp.is_some()),
            flag(hdr),
            flag(self.icc.is_some()),
            flag(self.exif.is_some()),
            flag(self.xmp.is_some()),
            (self.subsampling, 2),
            (self.orientation - 1, 3),
            flag(self.large_dims),
            (self.width - 1, dim_bits),
            (self.height - 1, dim_bits),
        ];
        if self.subsampling == 1 || self.subsampling == 2 {
            f.push((1, 1));
        }
        if self.subsampling == 1 {
            f.push((0, 1));
        }
        if self.bit_depth > 8 {
            f.extend([(1, 1), (self.bit_depth - 9, 3)]);
        } else {
            f.push((0, 1));
        }
        if self.alpha.is_some() {
            f.push((0, 1));
        }
        if let Some((p, t, m)) = self.explicit_cicp {
            f.extend([(p, 8), (t, 8), (m, 8)]);
        }
        if self.explicit_codec_types {
            f.extend([(u32::from_be_bytes(*b"av01"), 32), (u32::from_be_bytes(*b"av1C"), 32)]);
        }
        if let Some((cll, fall)) = self.clli {
            f.extend([(0, 1), (1, 1), (0, 5), (u32::from(cll), 16), (u32::from(fall), 16)]);
        }
        if metadata {
            f.push((0, 1));
        }
        f.extend([flag(self.large_config), flag(self.large_data)]);
        let meta_bits = 10;
        if let Some(icc) = &self.icc {
            f.push((icc.len() as u32 - 1, meta_bits));
        }
        f.push((self.main_config.len() as u32, config_bits));
        f.push((self.main_data.len() as u32 - 1, data_bits));
        if let Some((data, config)) = &self.alpha {
            f.push((data.len() as u32, data_bits));
            if !data.is_empty() {
                f.push((config.len() as u32, config_bits));
            }
        }
        if self.exif.is_some() || self.xmp.is_some() {
            f.push((0, 1));
        }
        if let Some(e) = &self.exif {
            f.push((e.len() as u32 - 1, meta_bits));
        }
        if let Some(x) = &self.xmp {
            f.push((x.len() as u32 - 1, meta_bits));
        }
        let mut body = pack_bits(&f);
        body.extend_from_slice(&self.main_config);
        if let Some((data, config)) = &self.alpha
            && !data.is_empty()
        {
            body.extend_from_slice(config);
        }
        if let Some(icc) = &self.icc {
            body.extend_from_slice(icc);
        }
        if let Some((data, _)) = &self.alpha {
            body.extend_from_slice(data);
        }
        body.extend_from_slice(&self.main_data);
        for tail in [&self.exif, &self.xmp].into_iter().flatten() {
            body.extend_from_slice(tail);
        }
        body
    }
}

/// The codec configuration body and the sample of a one-frame MP4 (`hvcC` and the sole `mdat`).
pub struct CodedItem {
    pub config: Vec<u8>,
    pub payload: Vec<u8>,
}

pub fn coded_item(mp4: &[u8], config_box: [u8; 4]) -> CodedItem {
    let at = mp4.windows(4).position(|w| w == config_box).expect("config box");
    let size = u32::from_be_bytes(mp4[at - 4..at].try_into().unwrap()) as usize;
    let mdat = mp4.windows(4).position(|w| w == b"mdat").expect("mdat box");
    let mdat_size = u32::from_be_bytes(mp4[mdat - 4..mdat].try_into().unwrap()) as usize;
    CodedItem {
        config: mp4[at + 4..at - 4 + size].to_vec(),
        payload: mp4[mdat + 4..mdat - 4 + mdat_size].to_vec(),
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
