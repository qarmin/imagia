use super::{
    CODEC,
    coder::{BitReader, J, Params, Preset, Stats},
    corrupt,
};
use crate::{ColorType, Error, Image, Result, codecs::DecodeOptions, prelude::*};

struct Frame {
    bits: u8,
    width: usize,
    height: usize,
    ids: Vec<u8>,
}

struct Decoder<'a> {
    params: Params,
    stats: Stats,
    r: BitReader<'a>,
    run_index: Vec<usize>,
}

impl Decoder<'_> {
    fn run_length(&mut self, comp: usize, remaining: usize) -> Result<usize> {
        let mut index = 0;
        while self.r.bit() {
            let block = 1usize << J[self.run_index[comp]];
            let count = block.min(remaining - index);
            index += count;
            if count == block {
                self.run_index[comp] = (self.run_index[comp] + 1).min(31);
            }
            if index == remaining {
                break;
            }
            if self.r.overrun() {
                return Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
            }
        }
        if index != remaining {
            index += self.r.read(J[self.run_index[comp]]) as usize;
            if index > remaining {
                return Err(corrupt("run longer than the line"));
            }
        }
        Ok(index)
    }

    fn interruption_error(&mut self, comp: usize, ri: usize) -> Result<i32> {
        let p = &self.params;
        let k = self.stats.run_k(ri);
        let limit = p.limit - J[self.run_index[comp]] - 1;
        let mapped = self.r.golomb(k, limit, p.qbpp)? as i32;
        let temp = mapped + ri as i32;
        let map = temp & 1 == 1;
        let abs = (temp + 1) >> 1;
        let half_ok = 2 * self.stats.nn[ri] >= self.stats.run_n(ri);
        let err = if (k != 0 || half_ok) == map { -abs } else { abs };
        self.stats.update_run(ri, err, mapped, &self.params);
        Ok(err)
    }

    fn interruption(&mut self, comp: usize, ra: i32, rb: i32) -> Result<i32> {
        let ri = usize::from(self.params.is_near(ra, rb));
        let err = self.interruption_error(comp, ri)?;
        let rx = if ri == 0 {
            self.params.reconstruct(rb, err * if rb < ra { -1 } else { 1 })
        } else {
            self.params.reconstruct(ra, err)
        };
        if self.run_index[comp] > 0 {
            self.run_index[comp] -= 1;
        }
        Ok(rx)
    }

    /// `q` is the signed context: the sign of the first non-zero gradient decides the sign of the correction.
    #[inline(always)]
    fn regular<const LL: bool>(&mut self, q: i32, ra: i32, rb: i32, rc: i32) -> Result<i32> {
        let p = &self.params;
        let sign = q >> 31;
        let ctx = ((q ^ sign) - sign) as usize;
        let c = self.stats.regular[ctx].c;
        let px = (Params::med(ra, rb, rc) + ((c ^ sign) - sign)).clamp(0, p.maxval);
        let k = self.stats.golomb_k(ctx);
        let mapped = self.r.golomb(k, p.limit, p.qbpp)? as i32;
        let reg = &self.stats.regular[ctx];
        let special = i32::from((LL || p.near == 0) && k == 0 && 2 * reg.b <= -reg.n);
        let err = ((mapped >> 1) ^ -(mapped & 1)) ^ -special;
        self.stats.update::<LL>(ctx, err, &self.params);
        let delta = (err ^ sign) - sign;
        Ok(if LL {
            (px + delta) & self.params.mask()
        } else {
            self.params.reconstruct(px, delta)
        })
    }

    fn line<const LL: bool>(&mut self, comp: usize, prev: &[i32], cur: &mut [i32]) -> Result<()> {
        let width = cur.len() - 2;
        cur[0] = prev[1];
        let mut x = 0;
        while x < width {
            let mut ra = cur[x];
            let mut rb = prev[x + 1];
            let mut rc = prev[x];
            let mut q2 = self.params.q(rb - rc);
            loop {
                let rd = prev[x + 2];
                let q1 = self.params.q(rd - rb);
                let q = 81 * q1 + 9 * q2 + self.params.q(rc - ra);
                if q == 0 {
                    break;
                }
                let sample = self.regular::<LL>(q, ra, rb, rc)?;
                cur[x + 1] = sample;
                (ra, rc, rb, q2) = (sample, rb, rd, q1);
                x += 1;
                if x == width {
                    return Ok(());
                }
            }
            let run = self.run_length(comp, width - x)?;
            cur[x + 1..x + 1 + run].fill(ra);
            x += run;
            if x < width {
                cur[x + 1] = self.interruption(comp, ra, prev[x + 1])?;
                x += 1;
            }
            if self.r.overrun() {
                return Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
            }
        }
        Ok(())
    }

    fn row(&mut self, prev: &mut [Vec<i32>], cur: &mut [Vec<i32>], ilv: u8, w: usize) -> Result<()> {
        if ilv == 2 {
            for p in prev.iter_mut() {
                p[w + 1] = p[w];
            }
            if self.params.lossless() {
                self.triplet_line::<true>(prev, cur)
            } else {
                self.triplet_line::<false>(prev, cur)
            }
        } else {
            for (i, p) in prev.iter_mut().enumerate() {
                p[w + 1] = p[w];
                if self.params.lossless() {
                    self.line::<true>(i, p, &mut cur[i])?;
                } else {
                    self.line::<false>(i, p, &mut cur[i])?;
                }
            }
            Ok(())
        }
    }

    /// Sample-interleaved scan of three components sharing run mode.
    fn triplet_line<const LL: bool>(&mut self, prev: &[Vec<i32>], cur: &mut [Vec<i32>]) -> Result<()> {
        let width = cur[0].len() - 2;
        for c in 0..3 {
            cur[c][0] = prev[c][1];
        }
        let mut x = 0;
        while x < width {
            let mut qs = [0i32; 3];
            for c in 0..3 {
                let (ra, rb, rc, rd) = (cur[c][x], prev[c][x + 1], prev[c][x], prev[c][x + 2]);
                qs[c] = 81 * self.params.q(rd - rb) + 9 * self.params.q(rb - rc) + self.params.q(rc - ra);
            }
            if qs.iter().any(|&q| q != 0) {
                for c in 0..3 {
                    let (ra, rb, rc) = (cur[c][x], prev[c][x + 1], prev[c][x]);
                    cur[c][x + 1] = self.regular::<LL>(qs[c], ra, rb, rc)?;
                }
                x += 1;
                continue;
            }
            let ra = [cur[0][x], cur[1][x], cur[2][x]];
            let run = self.run_length(0, width - x)?;
            for c in 0..3 {
                cur[c][x + 1..x + 1 + run].fill(ra[c]);
            }
            x += run;
            if x < width {
                for c in 0..3 {
                    let rb = prev[c][x + 1];
                    let err = self.interruption_error(0, 0)?;
                    cur[c][x + 1] = self.params.reconstruct(rb, err * if rb < ra[c] { -1 } else { 1 });
                }
                if self.run_index[0] > 0 {
                    self.run_index[0] -= 1;
                }
                x += 1;
            }
            if self.r.overrun() {
                return Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
            }
        }
        Ok(())
    }
}

fn be16(b: &[u8], at: usize) -> Result<usize> {
    b.get(at..at + 2)
        .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
        .ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))
}

fn next_marker(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    while at + 1 < bytes.len() {
        if bytes[at] == 0xFF && bytes[at + 1] >= 0x80 {
            return at;
        }
        at += 1;
    }
    bytes.len()
}

/// Decodes one scan and returns where its last restart interval starts (the caller looks for the next marker from there).
fn decode_scan(
    bytes: &[u8],
    start: usize,
    frame: &Frame,
    scan: &[usize],
    near: i32,
    ilv: u8,
    shift: u8,
    preset: Option<Preset>,
    restart_rows: usize,
    partial: bool,
    planes: &mut [Vec<u16>],
) -> Result<ScanEnd> {
    let maxval = (1i32 << (frame.bits - shift)) - 1;
    let preset = preset.unwrap_or_else(|| Preset::default_for(maxval, near));
    let params = Params::new(preset, near)?;
    let (w, h) = (frame.width, frame.height);
    let mut dec = Decoder {
        stats: Stats::new(params.range),
        params,
        r: BitReader::new(&bytes[start..]),
        run_index: vec![0; scan.len()],
    };
    let mut prev = vec![vec![0i32; w + 2]; scan.len()];
    let mut cur = vec![vec![0i32; w + 2]; scan.len()];
    let mut interval_start = start;
    let mut first_failed_row = None;
    let mut y = 0;
    let end = |position: usize, first_failed_row: Option<usize>| ScanEnd {
        position,
        valid_rows: first_failed_row.unwrap_or(h),
    };
    while y < h {
        if restart_rows != 0 && y > 0 && y % restart_rows == 0 {
            let marker = next_marker(bytes, interval_start);
            let marked = matches!(bytes.get(marker..marker + 2), Some([0xFF, 0xD0..=0xD7]));
            if !marked || (dec.r.overrun() && !partial) {
                if partial {
                    return Ok(end(interval_start, first_failed_row.or(Some(y))));
                }
                return Err(corrupt(if marked {
                    "restart interval ended early"
                } else {
                    "missing restart marker"
                }));
            }
            interval_start = marker + 2;
            dec.r = BitReader::new(&bytes[interval_start..]);
            dec.stats = Stats::new(dec.params.range);
            dec.run_index.fill(0);
            for p in &mut prev {
                p.fill(0);
            }
        }
        let row = dec.row(&mut prev, &mut cur, ilv, w);
        if row.is_err() || dec.r.overrun() {
            if !partial {
                return Err(row.err().unwrap_or_else(|| corrupt("scan ended early")));
            }
            first_failed_row.get_or_insert(y);
            if restart_rows == 0 {
                return Ok(end(interval_start, first_failed_row));
            }
            y = (y / restart_rows + 1) * restart_rows;
            continue;
        }
        for (i, &comp) in scan.iter().enumerate() {
            for (dst, &v) in planes[comp][y * w..(y + 1) * w].iter_mut().zip(&cur[i][1..=w]) {
                *dst = (v as u16) << shift;
            }
        }
        core::mem::swap(&mut prev, &mut cur);
        y += 1;
    }
    if dec.r.overrun() && !partial {
        return Err(corrupt("scan ended early"));
    }
    Ok(end(interval_start, first_failed_row))
}

struct ScanEnd {
    /// Where the entropy-coded data of the last restart interval starts.
    position: usize,
    /// Rows above the first damaged one.
    valid_rows: usize,
}

/// A mapping table (LSE type 2): `width` is 1 or 2 bytes per entry.
struct MapTable {
    width: u8,
    entries: Vec<u16>,
}

fn apply_tables(planes: &mut [Vec<u16>], maps: &[Option<usize>], tables: &[Option<MapTable>], bits: u8) -> Result<u8> {
    if maps.iter().all(Option::is_none) {
        return Ok(bits);
    }
    let mut out_bits = 8;
    for id in maps.iter().flatten() {
        let table = tables[*id]
            .as_ref()
            .ok_or_else(|| corrupt("scan refers to a missing mapping table"))?;
        if table.width == 2 {
            out_bits = 16;
        }
    }
    if maps.iter().any(Option::is_none) && bits > out_bits {
        return Err(Error::unsupported(
            CODEC,
            "mapped and unmapped components of different depths",
        ));
    }
    for (plane, map) in planes.iter_mut().zip(maps) {
        let Some(id) = map else { continue };
        let table = tables[*id]
            .as_ref()
            .ok_or_else(|| corrupt("scan refers to a missing mapping table"))?;
        for v in plane.iter_mut() {
            *v = *table
                .entries
                .get(usize::from(*v))
                .ok_or_else(|| corrupt("sample outside the mapping table"))?;
        }
    }
    Ok(out_bits)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt("no SOI marker"));
    }
    let (mut at, mut frame, mut preset) = (2, None::<Frame>, None::<Preset>);
    let mut planes: Vec<Vec<u16>> = Vec::new();
    let mut done: Vec<bool> = Vec::new();
    let mut valid_rows: Vec<usize> = Vec::new();
    let mut restart_rows = 0usize;
    let mut hp_transform = 0u8;
    let mut tables: Vec<Option<MapTable>> = (0..256).map(|_| None).collect();
    let mut maps: Vec<Option<usize>> = Vec::new();
    loop {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if bytes.get(at) != Some(&0xFF) {
            break;
        }
        let Some(&code) = bytes.get(at + 1) else { break };
        at += 2;
        if code == 0xD9 {
            break;
        }
        let len = be16(bytes, at)?;
        let Some(body) = bytes.get(at + 2..at + len.max(2)) else {
            if options.partial && !planes.is_empty() {
                break;
            }
            return Err(corrupt("truncated segment").with_kind(crate::ErrorKind::Truncated));
        };
        let segment_end = at + len;
        match code {
            0xF7 => {
                if body.len() < 6 || frame.is_some() {
                    return Err(corrupt("bad frame header").with_kind(crate::ErrorKind::BadHeader));
                }
                let (bits, height, width, nc) = (body[0], be16(body, 1)?, be16(body, 3)?, usize::from(body[5]));
                if !(2..=16).contains(&bits) || !(1..=4).contains(&nc) || body.len() < 6 + 3 * nc {
                    return Err(Error::unsupported(CODEC, "frame parameters"));
                }
                let mut ids = Vec::new();
                for c in 0..nc {
                    let comp = &body[6 + 3 * c..9 + 3 * c];
                    if comp[1] != 0x11 {
                        return Err(Error::unsupported(CODEC, "subsampled components"));
                    }
                    ids.push(comp[0]);
                }
                done = vec![false; nc];
                valid_rows = vec![0; nc];
                maps = vec![None; nc];
                frame = Some(Frame {
                    bits,
                    width,
                    height,
                    ids,
                });
            }
            0xF8 => match body.first() {
                Some(1) if body.len() >= 11 => {
                    preset = Some(Preset {
                        maxval: be16(body, 1)? as i32,
                        t1: be16(body, 3)? as i32,
                        t2: be16(body, 5)? as i32,
                        t3: be16(body, 7)? as i32,
                        reset: be16(body, 9)? as i32,
                    });
                }
                Some(1) => return Err(corrupt("short preset segment").with_kind(crate::ErrorKind::Truncated)),
                // Type 3 continues the table of type 2 with the same id (T.87 C.2.4.1.3).
                Some(&kind @ (2 | 3)) if body.len() >= 3 => {
                    let (id, width) = (usize::from(body[1]), body[2]);
                    if id == 0 || !(1..=2).contains(&width) {
                        return Err(corrupt("bad mapping table header").with_kind(crate::ErrorKind::BadHeader));
                    }
                    let entries = body[3..]
                        .chunks_exact(usize::from(width))
                        .map(|e| e.iter().fold(0u16, |acc, &b| (acc << 8) | u16::from(b)));
                    match (kind, &mut tables[id]) {
                        (2, table) => {
                            *table = Some(MapTable {
                                width,
                                entries: entries.collect(),
                            });
                        }
                        (_, Some(table)) if table.width == width => table.entries.extend(entries),
                        _ => return Err(corrupt("mapping table continuation without a matching table")),
                    }
                }
                Some(2 | 3) => {
                    return Err(corrupt("short mapping table segment").with_kind(crate::ErrorKind::Truncated));
                }
                // Oversize image dimension (T.87 C.2.4.1.4): the frame header holds zeros when a side exceeds 65535.
                Some(4) => {
                    let f = frame.as_mut().ok_or_else(|| {
                        corrupt("image dimension segment before the frame header")
                            .with_kind(crate::ErrorKind::BadHeader)
                    })?;
                    let wxy = usize::from(*body.get(1).ok_or_else(|| {
                        corrupt("short image dimension segment").with_kind(crate::ErrorKind::Truncated)
                    })?);
                    let field = |i: usize| -> Result<usize> {
                        let b = body.get(2 + i * wxy..2 + (i + 1) * wxy).ok_or_else(|| {
                            corrupt("short image dimension segment").with_kind(crate::ErrorKind::Truncated)
                        })?;
                        Ok(b.iter().fold(0, |v, &x| (v << 8) | usize::from(x)))
                    };
                    if !(2..=4).contains(&wxy) || !planes.is_empty() {
                        return Err(corrupt("bad image dimension segment"));
                    }
                    (f.height, f.width) = (field(0)?, field(1)?);
                }
                _ => return Err(Error::unsupported(CODEC, "preset segment type")),
            },
            0xDD => restart_rows = be16(body, 0)?,
            0xE8 if body.starts_with(b"mrfx") && body.len() >= 5 => hp_transform = body[4],
            0xDA => {
                let f = frame
                    .as_ref()
                    .ok_or_else(|| corrupt("scan before the frame header").with_kind(crate::ErrorKind::BadHeader))?;
                if planes.is_empty() {
                    if f.width == 0 || f.height == 0 {
                        return Err(corrupt("image size missing"));
                    }
                    let (w, h) = (
                        u32::try_from(f.width).map_err(|_| corrupt("image width"))?,
                        u32::try_from(f.height).map_err(|_| corrupt("image height"))?,
                    );
                    options.limits.check(w, h, f.ids.len(), 2)?;
                    planes = vec![vec![0u16; f.width * f.height]; f.ids.len()];
                }
                let ns = usize::from(
                    *body
                        .first()
                        .ok_or_else(|| corrupt("short scan header").with_kind(crate::ErrorKind::BadHeader))?,
                );
                if ns == 0 || ns > f.ids.len() || body.len() < 1 + 2 * ns + 3 {
                    return Err(corrupt("bad scan header").with_kind(crate::ErrorKind::BadHeader));
                }
                let mut scan = Vec::new();
                for i in 0..ns {
                    let id = body[1 + 2 * i];
                    let comp = f
                        .ids
                        .iter()
                        .position(|&c| c == id)
                        .ok_or_else(|| corrupt("unknown component in scan"))?;
                    if done[comp] {
                        return Err(corrupt("component coded twice"));
                    }
                    scan.push(comp);
                    let table = usize::from(body[2 + 2 * i]);
                    maps[comp] = (table != 0).then_some(table);
                }
                let (near, ilv, shift) = (i32::from(body[1 + 2 * ns]), body[2 + 2 * ns], body[3 + 2 * ns]);
                if shift >= f.bits - 1
                    || (shift != 0 && (hp_transform != 0 || scan.iter().any(|&c| maps[c].is_some())))
                    || ilv > 2
                    || (ilv == 2 && ns != 3)
                    || (ilv == 0 && ns != 1)
                {
                    return Err(Error::unsupported(CODEC, "scan parameters"));
                }
                let last = decode_scan(
                    bytes,
                    segment_end,
                    f,
                    &scan,
                    near,
                    ilv,
                    shift,
                    preset,
                    restart_rows,
                    options.partial,
                    &mut planes,
                );
                let last = match last {
                    Ok(last) => last,
                    Err(_) if options.partial => break,
                    Err(e) => return Err(e),
                };
                for &c in &scan {
                    done[c] = true;
                    valid_rows[c] = last.valid_rows;
                }
                at = next_marker(bytes, last.position);
                continue;
            }
            _ => {}
        }
        at = segment_end;
    }
    let frame = frame.ok_or_else(|| corrupt("no frame header").with_kind(crate::ErrorKind::BadHeader))?;
    if planes.is_empty() || (!options.partial && done.iter().any(|d| !d)) {
        return Err(corrupt("missing scan"));
    }
    if options.partial {
        crate::report::record_rows(valid_rows.into_iter().min().unwrap_or(0), frame.height);
    }
    let nc = planes.len();
    if hp_transform != 0 {
        if hp_transform > 3 || nc != 3 || maps.iter().any(Option::is_some) {
            return Err(Error::unsupported(CODEC, "HP colour transform of this image"));
        }
        let m = 1i32 << frame.bits;
        for i in 0..frame.width * frame.height {
            let [r, g, b] = super::hp_inverse(
                i32::from(planes[0][i]),
                i32::from(planes[1][i]),
                i32::from(planes[2][i]),
                m,
                hp_transform,
            );
            (planes[0][i], planes[1][i], planes[2][i]) = (r as u16, g as u16, b as u16);
        }
    }
    let bits = apply_tables(&mut planes, &maps, &tables, frame.bits)?;
    let color = match nc {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    let (w32, h32) = (frame.width as u32, frame.height as u32);
    if bits <= 8 {
        let mut narrow = vec![0u8; frame.width * frame.height * nc];
        let mut seen = 0u16;
        for (c, plane) in planes.iter().enumerate() {
            if nc == 1 {
                for (dst, &v) in narrow.iter_mut().zip(plane) {
                    *dst = v as u8;
                    seen |= v;
                }
            } else {
                for (px, &v) in narrow.chunks_exact_mut(nc).zip(plane) {
                    px[c] = v as u8;
                    seen |= v;
                }
            }
        }
        if seen > 255 {
            return Err(Error::InvalidArgument(format!("sample above {bits} bits")));
        }
        return Image::new(w32, h32, bits, color, crate::Pixels::U8(narrow));
    }
    let mut samples = vec![0u16; frame.width * frame.height * nc];
    for (c, plane) in planes.iter().enumerate() {
        for (dst, &v) in samples.iter_mut().skip(c).step_by(nc).zip(plane) {
            *dst = v;
        }
    }
    Image::from_samples(w32, h32, bits, color, samples)
}
