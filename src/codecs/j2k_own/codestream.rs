//! JPEG 2000 codestream markers (T.800 annex A): SIZ, COD/COC, QCD/QCC and the tile-parts, collected per tile.

use crate::{Error, Result, prelude::*};

const CODEC: &str = "jpeg2000";

pub(super) fn corrupt(m: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

pub(super) fn unsupported(m: impl core::fmt::Display) -> Error {
    Error::unsupported(CODEC, m)
}

#[derive(Clone, Debug)]
pub(super) struct ComponentInfo {
    pub precision: u32,
    pub signed: bool,
    pub dx: usize,
    pub dy: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Siz {
    pub x1: usize,
    pub y1: usize,
    pub x0: usize,
    pub y0: usize,
    pub tile_w: usize,
    pub tile_h: usize,
    pub tile_x0: usize,
    pub tile_y0: usize,
    pub comps: Vec<ComponentInfo>,
}

impl Siz {
    pub(super) fn tiles_across(&self) -> usize {
        (self.x1 - self.tile_x0).div_ceil(self.tile_w)
    }

    pub(super) fn tiles_down(&self) -> usize {
        (self.y1 - self.tile_y0).div_ceil(self.tile_h)
    }
}

/// Coding style of one component.
#[derive(Clone, Debug)]
pub(super) struct Coding {
    pub levels: usize,
    pub cb_w_exp: usize,
    pub cb_h_exp: usize,
    pub style: u8,
    pub reversible: bool,
    /// Precinct size exponents (x, y) of every resolution.
    pub precincts: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub(super) struct Quant {
    pub style: u8,
    pub guard: u32,
    /// (exponent, mantissa) per band (one for `style` 1).
    pub steps: Vec<(u32, u32)>,
}

/// One progression volume: resolutions `res0..res1`, components `comp0..comp1` and layers `0..layer1` in `progression` order.
#[derive(Clone, Debug)]
pub(super) struct ProgressionChange {
    pub res0: usize,
    pub comp0: usize,
    pub layer1: usize,
    pub res1: usize,
    pub comp1: usize,
    pub progression: u8,
}

/// The component transform named by COD: Part 1 RCT/ICT on the first three components, or the Part 2 array
/// transform of the MCT, MCC and MCO segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mct {
    None,
    Part1,
    Array,
}

/// Parameters shared by all components of a tile.
#[derive(Clone, Debug)]
pub(super) struct Global {
    pub progression: u8,
    /// Progression order changes (POC): packets are emitted volume by volume, skipping the ones already sent.
    pub poc: Vec<ProgressionChange>,
    /// A POC of a tile-part header was already read (the first replaces the main header ones, later ones add to them).
    pub poc_in_tile: bool,
    pub layers: usize,
    pub mct: Mct,
    pub sop: bool,
    pub eph: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Params {
    pub global: Global,
    pub coding: Vec<Coding>,
    pub quant: Vec<Quant>,
    /// Region-of-interest shift (RGN, max-shift method) per component.
    pub roi: Vec<u32>,
    pub multi: super::mct::Markers,
}

pub(super) struct Tile {
    pub params: Params,
    pub data: Vec<u8>,
    /// Packet headers moved out of the tile data by PPM or PPT markers.
    pub packed: Option<Vec<u8>>,
    ppt: Vec<(u8, Vec<u8>)>,
    /// The file ends inside a tile-part: the packets that are complete are decoded and the rest is dropped.
    pub truncated: bool,
}

pub(super) struct Codestream {
    pub siz: Siz,
    pub tiles: Vec<Option<Tile>>,
}

struct Reader<'a> {
    d: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Result<u8> {
        let v = *self
            .d
            .get(self.at)
            .ok_or_else(|| corrupt("truncated marker segment").with_kind(crate::ErrorKind::Truncated))?;
        self.at += 1;
        Ok(v)
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes([self.u8()?, self.u8()?]))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }

    fn left(&self) -> usize {
        self.d.len() - self.at
    }
}

fn parse_siz(body: &[u8]) -> Result<Siz> {
    let mut r = Reader { d: body, at: 0 };
    r.u16()?;
    let (x1, y1, x0, y0) = (
        r.u32()? as usize,
        r.u32()? as usize,
        r.u32()? as usize,
        r.u32()? as usize,
    );
    let (tile_w, tile_h, tile_x0, tile_y0) = (
        r.u32()? as usize,
        r.u32()? as usize,
        r.u32()? as usize,
        r.u32()? as usize,
    );
    let count = usize::from(r.u16()?);
    if count == 0 || count > 16384 || x1 <= x0 || y1 <= y0 || tile_w == 0 || tile_h == 0 {
        return Err(corrupt("bad SIZ"));
    }
    if tile_x0 > x0 || tile_y0 > y0 || tile_x0 + tile_w <= x0 || tile_y0 + tile_h <= y0 {
        return Err(corrupt("tile grid does not cover the image origin"));
    }
    let mut comps = Vec::with_capacity(count);
    for _ in 0..count {
        let depth = r.u8()?;
        let (dx, dy) = (usize::from(r.u8()?), usize::from(r.u8()?));
        if dx == 0 || dy == 0 {
            return Err(corrupt("zero component subsampling"));
        }
        comps.push(ComponentInfo {
            precision: u32::from(depth & 0x7F) + 1,
            signed: depth & 0x80 != 0,
            dx,
            dy,
        });
    }
    Ok(Siz {
        x1,
        y1,
        x0,
        y0,
        tile_w,
        tile_h,
        tile_x0,
        tile_y0,
        comps,
    })
}

/// `SPcod` / `SPcoc`: levels, code-block size, style, transform and the precinct sizes.
fn parse_coding(r: &mut Reader<'_>, precincts_defined: bool) -> Result<Coding> {
    let levels = usize::from(r.u8()?);
    let (cw, ch) = (usize::from(r.u8()? & 15) + 2, usize::from(r.u8()? & 15) + 2);
    let style = r.u8()?;
    let transform = r.u8()?;
    if levels > 32 || cw > 10 || ch > 10 || cw + ch > 12 {
        return Err(corrupt("bad code-block or decomposition parameters"));
    }
    if style & !0x7F != 0 {
        return Err(unsupported("unknown code-block style"));
    }
    if style & 0x40 != 0 && style & !0x48 != 0 {
        return Err(unsupported("high-throughput code-blocks with other code-block styles"));
    }
    if transform > 1 {
        return Err(unsupported("wavelet transforms other than 5/3 and 9/7"));
    }
    let mut precincts = Vec::with_capacity(levels + 1);
    for _ in 0..=levels {
        if precincts_defined {
            let b = r.u8()?;
            precincts.push((usize::from(b & 15), usize::from(b >> 4)));
        } else {
            precincts.push((15, 15));
        }
    }
    Ok(Coding {
        levels,
        cb_w_exp: cw,
        cb_h_exp: ch,
        style,
        reversible: transform == 1,
        precincts,
    })
}

fn parse_quant(r: &mut Reader<'_>) -> Result<Quant> {
    let s = r.u8()?;
    let (style, guard) = (s & 0x1F, u32::from(s >> 5));
    let mut steps = Vec::new();
    match style {
        0 => {
            while r.left() > 0 {
                steps.push((u32::from(r.u8()? >> 3), 0));
            }
        }
        1 | 2 => {
            while r.left() >= 2 {
                let v = u32::from(r.u16()?);
                steps.push((v >> 11, v & 0x7FF));
            }
        }
        _ => return Err(corrupt("unknown quantisation style")),
    }
    if steps.is_empty() {
        return Err(corrupt("no quantisation steps"));
    }
    Ok(Quant { style, guard, steps })
}

fn component_index(r: &mut Reader<'_>, count: usize) -> Result<usize> {
    let c = if count < 257 {
        usize::from(r.u8()?)
    } else {
        usize::from(r.u16()?)
    };
    if c >= count {
        return Err(corrupt("component index outside SIZ"));
    }
    Ok(c)
}

/// Applies one COD, COC, QCD or QCC segment to `params`; other markers are skipped by the caller.
fn apply(params: &mut Params, marker: u8, body: &[u8], components: usize, in_tile: bool) -> Result<()> {
    let mut r = Reader { d: body, at: 0 };
    match marker {
        0x52 => {
            let scod = r.u8()?;
            let (progression, layers, mct) = (r.u8()?, usize::from(r.u16()?), r.u8()?);
            if progression > 4 || layers == 0 {
                return Err(corrupt("bad COD"));
            }
            let coding = parse_coding(&mut r, scod & 1 != 0)?;
            params.global = Global {
                progression,
                poc: core::mem::take(&mut params.global.poc),
                poc_in_tile: params.global.poc_in_tile,
                layers,
                mct: match mct {
                    0 => Mct::None,
                    1 => Mct::Part1,
                    2 => Mct::Array,
                    _ => return Err(corrupt("COD component transform")),
                },
                sop: scod & 2 != 0,
                eph: scod & 4 != 0,
            };
            params.coding = vec![coding; components];
        }
        0x53 => {
            let c = component_index(&mut r, components)?;
            if params.coding.len() != components {
                return Err(corrupt("COC before COD"));
            }
            let scoc = r.u8()?;
            params.coding[c] = parse_coding(&mut r, scoc & 1 != 0)?;
        }
        0x5C => {
            let q = parse_quant(&mut r)?;
            params.quant = vec![q; components];
        }
        0x5D => {
            let c = component_index(&mut r, components)?;
            if params.quant.len() != components {
                return Err(corrupt("QCC before QCD"));
            }
            params.quant[c] = parse_quant(&mut r)?;
        }
        0x5F => {
            let wide = components >= 257;
            let entry = if wide { 9 } else { 7 };
            if body.is_empty() || !body.len().is_multiple_of(entry) {
                return Err(corrupt("bad POC"));
            }
            if in_tile && !params.global.poc_in_tile {
                params.global.poc.clear();
            }
            params.global.poc_in_tile |= in_tile;
            while r.left() >= entry {
                let res0 = usize::from(r.u8()?);
                let comp0 = if wide {
                    usize::from(r.u16()?)
                } else {
                    usize::from(r.u8()?)
                };
                let layer1 = usize::from(r.u16()?);
                let res1 = usize::from(r.u8()?);
                let mut comp1 = if wide {
                    usize::from(r.u16()?)
                } else {
                    usize::from(r.u8()?)
                };
                if comp1 == 0 {
                    comp1 = if wide { 16384 } else { 256 };
                }
                let progression = r.u8()?;
                if progression > 4 {
                    return Err(corrupt("bad POC progression order"));
                }
                params.global.poc.push(ProgressionChange {
                    res0,
                    comp0,
                    layer1,
                    res1,
                    comp1,
                    progression,
                });
            }
        }
        0x74 | 0x75 | 0x77 => params.multi.read(marker, body)?,
        0x5E => {
            let c = component_index(&mut r, components)?;
            if r.u8()? != 0 {
                return Err(unsupported("region of interest methods other than max-shift"));
            }
            let shift = u32::from(r.u8()?);
            if shift > 37 {
                return Err(corrupt("region of interest shift out of range"));
            }
            params.roi[c] = shift;
        }
        _ => {}
    }
    Ok(())
}

/// Markers 0xFF30 to 0xFF3F are reserved and have no length field (T.800 table A.2).
const RESERVED_WITHOUT_SEGMENT: core::ops::RangeInclusive<u8> = 0x30..=0x3F;

/// With `partial`, a damaged marker segment or tile-part after the main header ends the walk and keeps the tiles read so far.
/// The image and tile sizes, which T.800 puts right behind the SOC marker; `None` when something else is there.
pub(super) fn leading_siz(data: &[u8]) -> Option<Siz> {
    let [0xFF, 0x4F, 0xFF, 0x51, a, b, ..] = *data else {
        return None;
    };
    parse_siz(data.get(6..4 + usize::from(u16::from_be_bytes([a, b])))?).ok()
}

pub(super) fn parse(data: &[u8], partial: bool) -> Result<Codestream> {
    if !data.starts_with(&[0xFF, 0x4F]) {
        return Err(corrupt("no SOC marker"));
    }
    let mut at = 2;
    let mut siz: Option<Siz> = None;
    let mut main: Option<Params> = None;
    let mut tiles: Vec<Option<Tile>> = Vec::new();
    let mut ppm: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut part_tiles: Vec<usize> = Vec::new();
    let walked: Result<()> = (|| {
        while let (Some(&0xFF), Some(&marker)) = (data.get(at), data.get(at + 1)) {
            if marker == 0xD9 {
                break;
            }
            if RESERVED_WITHOUT_SEGMENT.contains(&marker) {
                at += 2;
                continue;
            }
            let len = data
                .get(at + 2..at + 4)
                .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
                .ok_or_else(|| corrupt("truncated marker").with_kind(crate::ErrorKind::Truncated))?;
            let body = data
                .get(at + 4..at + 2 + len)
                .ok_or_else(|| corrupt("marker segment past the end").with_kind(crate::ErrorKind::Truncated))?;
            match marker {
                0x51 => {
                    let s = parse_siz(body)?;
                    let count = s
                        .tiles_across()
                        .checked_mul(s.tiles_down())
                        .ok_or_else(|| corrupt("tile count"))?;
                    if count > 65535 {
                        return Err(corrupt("more than 65535 tiles"));
                    }
                    tiles = (0..count).map(|_| None).collect();
                    main = Some(Params {
                        global: Global {
                            progression: 0,
                            poc: Vec::new(),
                            poc_in_tile: false,
                            layers: 1,
                            mct: Mct::None,
                            sop: false,
                            eph: false,
                        },
                        coding: Vec::new(),
                        quant: Vec::new(),
                        roi: vec![0; s.comps.len()],
                        multi: super::mct::Markers::default(),
                    });
                    siz = Some(s);
                }
                0x90 => {
                    let s = siz.as_ref().ok_or_else(|| corrupt("tile-part before SIZ"))?;
                    let params = main.clone().ok_or_else(|| corrupt("tile-part before SIZ"))?;
                    if params.coding.is_empty() || params.quant.is_empty() {
                        return Err(corrupt("tile-part before COD and QCD"));
                    }
                    let mut r = Reader { d: body, at: 0 };
                    let (index, psot, _part, _parts) = (usize::from(r.u16()?), r.u32()? as usize, r.u8()?, r.u8()?);
                    if index >= tiles.len() {
                        return Err(corrupt("tile index outside the grid"));
                    }
                    let declared = if psot == 0 {
                        data.len()
                    } else {
                        at.checked_add(psot).ok_or_else(|| corrupt("tile-part length"))?
                    };
                    let end = declared.min(data.len());
                    if end < at + 2 + len {
                        return Err(corrupt("tile-part length"));
                    }
                    part_tiles.push(index);
                    let cut_short = declared > data.len();
                    let slot = tiles[index].get_or_insert(Tile {
                        params,
                        data: Vec::new(),
                        packed: None,
                        ppt: Vec::new(),
                        truncated: false,
                    });
                    slot.truncated |= cut_short;
                    let mut pos = at + 2 + len;
                    loop {
                        if psot != 0 && pos >= end {
                            break;
                        }
                        let (Some(&0xFF), Some(&m)) = (data.get(pos), data.get(pos + 1)) else {
                            return Err(corrupt("tile-part header without SOD").with_kind(crate::ErrorKind::BadHeader));
                        };
                        if m == 0x93 {
                            pos += 2;
                            break;
                        }
                        if RESERVED_WITHOUT_SEGMENT.contains(&m) {
                            pos += 2;
                            continue;
                        }
                        let l = data
                            .get(pos + 2..pos + 4)
                            .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
                            .ok_or_else(|| {
                                corrupt("truncated tile-part header").with_kind(crate::ErrorKind::Truncated)
                            })?;
                        let b = data.get(pos + 4..pos + 2 + l).ok_or_else(|| {
                            corrupt("tile-part header past the end").with_kind(crate::ErrorKind::Truncated)
                        })?;
                        if m == 0x61 {
                            let (&index, rest) = b.split_first().ok_or_else(|| corrupt("empty PPT"))?;
                            slot.ppt.push((index, rest.to_vec()));
                        } else {
                            apply(&mut slot.params, m, b, s.comps.len(), true)?;
                        }
                        pos += 2 + l;
                    }
                    let stop = if psot == 0 && data.ends_with(&[0xFF, 0xD9]) {
                        end - 2
                    } else {
                        end
                    };
                    slot.data
                        .extend_from_slice(data.get(pos..stop).ok_or_else(|| corrupt("tile-part data"))?);
                    at = end;
                    continue;
                }
                0x60 => {
                    let (&index, rest) = body.split_first().ok_or_else(|| corrupt("empty PPM"))?;
                    ppm.push((index, rest.to_vec()));
                }
                _ => {
                    if let (Some(s), Some(p)) = (siz.as_ref(), main.as_mut()) {
                        apply(p, marker, body, s.comps.len(), false)?;
                    }
                }
            }
            at += 2 + len;
        }
        Ok(())
    })();
    if let Err(e) = walked
        && (!partial || siz.is_none() || tiles.iter().all(Option::is_none))
    {
        return Err(e);
    }
    if let Err(e) = collect_packed_headers(&mut tiles, ppm, &part_tiles)
        && !partial
    {
        return Err(e);
    }
    Ok(Codestream {
        siz: siz.ok_or_else(|| corrupt("no SIZ"))?,
        tiles,
    })
}

/// Moves the PPT (per tile) and PPM (main header, one run of headers per tile-part in codestream order) packet headers
/// into `Tile::packed`.
fn collect_packed_headers(tiles: &mut [Option<Tile>], mut ppm: Vec<(u8, Vec<u8>)>, part_tiles: &[usize]) -> Result<()> {
    for tile in tiles.iter_mut().flatten() {
        if !tile.ppt.is_empty() {
            tile.ppt.sort_by_key(|(index, _)| *index);
            tile.packed = Some(tile.ppt.drain(..).flat_map(|(_, d)| d).collect());
        }
    }
    if ppm.is_empty() {
        return Ok(());
    }
    ppm.sort_by_key(|(index, _)| *index);
    let stream: Vec<u8> = ppm.into_iter().flat_map(|(_, d)| d).collect();
    let mut at = 0;
    for &index in part_tiles {
        let length = stream
            .get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| corrupt("PPM runs out before the last tile-part"))?;
        let run = stream
            .get(at + 4..at + 4 + length)
            .ok_or_else(|| corrupt("PPM run past the end").with_kind(crate::ErrorKind::Truncated))?;
        at += 4 + length;
        if let Some(tile) = tiles[index].as_mut() {
            tile.packed.get_or_insert_with(Vec::new).extend_from_slice(run);
        }
    }
    Ok(())
}
