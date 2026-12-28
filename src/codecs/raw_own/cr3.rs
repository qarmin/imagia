//! Canon CR3 container (ISO base media file format with Canon boxes, after Laurent Clévy's description in
//! `canon_cr3.md`). Tracks are walked through `moov/trak/mdia/minf/stbl`, each track's first sample is located by
//! `co64` (or `stco`) and `stsz`; the `PRVW` box of the preview `uuid` holds a smaller JPEG; `CMT1` in the Canon `uuid`
//! of `moov` is a TIFF with the first EXIF directory (make, model, orientation) and `CMT3` the maker note (sensor
//! borders, colour data). The sensor track's sample entry has a `CMP1` box (image and tile size, bit depth, plane count,
//! CFA layout, wavelet levels, header length); its sample starts with tile (`FF01`/`FF11`), plane (`FF02`/`FF12`) and
//! subband (`FF03`/`FF13`) headers giving each part's length, followed by the coded planes (see `crx.rs`).

use super::{
    RawMosaic,
    bayer::{self, BLUE, Bayer, GREEN, Pattern, RED},
    canon::COLOR_DATA,
    corrupt,
    crx_wavelet::{Geometry, QpTable, Quant, Subband},
    tiff::{Tiff, first_uint},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const CANON_UUID: [u8; 16] = [
    0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x6A, 0x48,
];
const PREVIEW_UUID: [u8; 16] = [
    0xEA, 0xF4, 0x2B, 0x5E, 0x1C, 0x98, 0x4B, 0x88, 0xB9, 0xFB, 0xB7, 0xDC, 0x40, 0x6E, 0x4D, 0x16,
];

/// The boxes directly inside `data` as (type, body) pairs; stops at the first malformed header.
fn boxes(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0_usize;
    while let Some(head) = data.get(at..at + 8) {
        let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = [head[4], head[5], head[6], head[7]];
        let (size, header) = match size32 {
            0 => (data.len() - at, 8),
            1 => match data.get(at + 8..at + 16) {
                Some(b) => (
                    usize::try_from(u64::from_be_bytes(b.try_into().unwrap_or([0; 8]))).unwrap_or(0),
                    16,
                ),
                None => break,
            },
            s => (s, 8),
        };
        if size < header {
            break;
        }
        let Some(body) = at.checked_add(size).and_then(|end| data.get(at + header..end)) else {
            break;
        };
        out.push((kind, body));
        at += size;
    }
    out
}

fn child(data: &[u8], kind: [u8; 4]) -> Option<&[u8]> {
    boxes(data).into_iter().find(|(k, _)| *k == kind).map(|(_, b)| b)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(crate::slices::part(b, at, 4)?.try_into().ok()?))
}

/// Offset and size of the first sample of a track.
fn first_sample(trak: &[u8]) -> Option<(usize, usize)> {
    let stbl = [*b"mdia", *b"minf", *b"stbl"].into_iter().try_fold(trak, child)?;
    let stsz = child(stbl, *b"stsz")?;
    let size = match be32(stsz, 4)? {
        0 => be32(stsz, 12)?,
        s => s,
    } as usize;
    let offset = if let Some(co64) = child(stbl, *b"co64") {
        usize::try_from(u64::from_be_bytes(co64.get(8..16)?.try_into().ok()?)).ok()?
    } else {
        be32(child(stbl, *b"stco")?, 8)? as usize
    };
    Some((offset, size))
}

/// The `CMP1` header of a CRX track.
struct Cmp1 {
    width: usize,
    height: usize,
    tile_width: usize,
    tile_height: usize,
    bits: u8,
    planes: u8,
    cfa: u8,
    encoding: u8,
    levels: u8,
    header_len: usize,
}

fn cmp1(trak: &[u8]) -> Option<Cmp1> {
    let at = trak.windows(4).position(|w| w == b"CMP1")? + 4;
    let c = trak.get(at..at + 32)?;
    let int = |i: usize| be32(c, i).map(|v| v as usize);
    Some(Cmp1 {
        width: int(8)?,
        height: int(12)?,
        tile_width: int(16)?,
        tile_height: int(20)?,
        bits: c[24],
        planes: c[25] >> 4,
        cfa: c[25] & 15,
        encoding: c[26] >> 4,
        levels: c[26] & 15,
        header_len: int(28)?,
    })
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(
        crate::slices::part(b, at, 2)?.try_into().ok()?,
    )))
}

/// One part listed in the sample header with its data length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// A tile; `FF11` tiles may start with a quantisation table of `qp_len` bytes followed by `qp_pad` bytes.
    Tile {
        qp_len: usize,
        qp_pad: usize,
    },
    Plane(u8),
    Subband {
        pad: usize,
        quant: Quant,
    },
}

fn parts(header: &[u8]) -> Result<Vec<(Part, usize)>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&[0xFF, kind, hi, lo]) = header.get(at..at + 4) {
        let size = usize::from(u16::from_be_bytes([hi, lo]));
        let h = header
            .get(at..at + 4 + size)
            .ok_or_else(|| corrupt("CR3 sample header").with_kind(crate::ErrorKind::BadHeader))?;
        let len =
            be32(h, 4).ok_or_else(|| corrupt("CR3 sample header").with_kind(crate::ErrorKind::BadHeader))? as usize;
        let field = |f: Option<usize>| {
            f.ok_or_else(|| corrupt("CR3 sample header field").with_kind(crate::ErrorKind::BadHeader))
        };
        let part = match kind {
            0x01 => Part::Tile { qp_len: 0, qp_pad: 0 },
            0x11 => Part::Tile {
                qp_len: field(be32(h, 12).map(|v| v as usize))?,
                qp_pad: field(be16(h, 16))?,
            },
            0x02 | 0x12 => Part::Plane(h.get(8).map_or(0, |b| b >> 4)),
            0x03 => {
                let bits = field(be32(h, 8).map(|v| v as usize))?;
                if bits & 0x0800_0000 != 0 {
                    return Err(unsupported("CR3 compact raw with quantisation changing per line"));
                }
                Part::Subband {
                    pad: bits & 0x7FFFF,
                    quant: Quant::Fixed(((bits >> 19) & 0xFF) as i32),
                }
            }
            0x13 => Part::Subband {
                pad: field(be16(h, 16))?,
                quant: Quant::Table {
                    base: field(be32(h, 12).map(|v| v as usize))? as i32,
                    mult: field(be16(h, 10))? as i32,
                },
            },
            _ => break,
        };
        out.push((part, len));
        at += 4 + size;
    }
    Ok(out)
}

/// One plane of one tile and where its data is.
struct PlaneJob<'a> {
    x0: usize,
    y0: usize,
    width: usize,
    height: usize,
    index: u8,
    tile: usize,
    data: &'a [u8],
    subbands: Vec<Subband<'a>>,
}

fn cfa_pattern(code: u8) -> Option<Pattern> {
    Some(match code {
        0 => [RED, GREEN, GREEN, BLUE],
        1 => [GREEN, RED, BLUE, GREEN],
        2 => [GREEN, BLUE, RED, GREEN],
        3 => [BLUE, GREEN, GREEN, RED],
        _ => return None,
    })
}

fn canon_box(moov: &[u8], kind: [u8; 4]) -> Option<&[u8]> {
    let canon = boxes(moov)
        .into_iter()
        .find(|(k, b)| k == b"uuid" && b.get(..16) == Some(&CANON_UUID[..]))
        .map(|(_, b)| &b[16..])?;
    child(canon, kind)
}

/// Decodes the full-size sensor track (lossless CRX only).
pub(super) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<RawMosaic> {
    let top = boxes(bytes);
    let moov = top
        .iter()
        .find(|(k, _)| k == b"moov")
        .map(|(_, b)| *b)
        .ok_or_else(|| corrupt("Canon CR3 without a moov box"))?;
    let (header, (offset, size)) = boxes(moov)
        .into_iter()
        .filter(|(k, _)| k == b"trak")
        .filter_map(|(_, trak)| Some((cmp1(trak)?, first_sample(trak)?)))
        .max_by_key(|(c, _)| c.width * c.height)
        .ok_or_else(|| corrupt("Canon CR3 without a CRX track"))?;
    if header.encoding != 0 || header.planes != 4 || header.bits != 14 || header.levels > 3 {
        return Err(unsupported(format!(
            "CR3 CRX encoding {} with {} planes of {} bits, {} wavelet levels",
            header.encoding, header.planes, header.bits, header.levels
        )));
    }
    let (width, height) = (header.width, header.height);
    let (tw, th) = (header.tile_width, header.tile_height);
    if width == 0
        || height == 0
        || tw == 0
        || th == 0
        || width % 2 != 0
        || height % 2 != 0
        || tw % 2 != 0
        || th % 2 != 0
    {
        return Err(corrupt("CR3 image or tile size"));
    }
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let end = offset.saturating_add(size);
    let end = if options.partial { end.min(bytes.len()) } else { end };
    let sample = bytes
        .get(offset..end)
        .ok_or_else(|| corrupt("CR3 sensor data outside the file").with_kind(crate::ErrorKind::Truncated))?;
    let head = sample
        .get(..header.header_len)
        .ok_or_else(|| corrupt("CR3 sample header").with_kind(crate::ErrorKind::BadHeader))?;
    let (tiles_x, tiles_y) = (width.div_ceil(tw), height.div_ceil(th));
    let levels = usize::from(header.levels);
    if levels > 0 && tiles_y > 1 {
        return Err(unsupported("CR3 compact raw with more than one row of tiles"));
    }
    let mut jobs: Vec<PlaneJob> = Vec::new();
    let mut tables: Vec<Option<QpTable>> = Vec::new();
    let mut data_at = header.header_len;
    let take = |at: usize, len: usize| -> Result<&[u8]> {
        let end = at.saturating_add(len);
        match sample.get(at..end) {
            Some(data) => Ok(data),
            None if options.partial => Ok(sample.get(at.min(sample.len())..).unwrap_or_default()),
            None => Err(corrupt("CR3 plane outside the sample")),
        }
    };
    for (part, len) in parts(head)? {
        match part {
            Part::Tile { qp_len, qp_pad } => {
                let t = tables.len();
                let (tile_w, tile_h) = (
                    tw.min(width - (t % tiles_x) * tw),
                    th.min(height.saturating_sub((t / tiles_x) * th)),
                );
                let table = if levels > 0 && qp_len > 0 {
                    let qw = (tile_w / 2).div_ceil(8);
                    let qh = (tile_h / 2).div_ceil(2);
                    Some(
                        super::crx_wavelet::decode_qp_table(take(data_at, qp_len)?, qw, qh)
                            .ok_or_else(|| corrupt("CR3 quantisation table"))?,
                    )
                } else {
                    None
                };
                tables.push(table);
                data_at = data_at.saturating_add(qp_len).saturating_add(qp_pad);
            }
            Part::Plane(index) => {
                let t = tables
                    .len()
                    .checked_sub(1)
                    .ok_or_else(|| corrupt("CR3 plane before its tile"))?;
                let (x0, y0) = ((t % tiles_x) * tw, (t / tiles_x) * th);
                if y0 >= height || index > 3 {
                    return Err(corrupt("CR3 tile or plane index"));
                }
                let (w, h) = (tw.min(width - x0), th.min(height - y0));
                jobs.push(PlaneJob {
                    x0,
                    y0,
                    width: w,
                    height: h,
                    index,
                    tile: t,
                    data: take(data_at, len)?,
                    subbands: Vec::new(),
                });
                if levels == 0 {
                    data_at = data_at.saturating_add(len);
                }
            }
            Part::Subband { pad, quant } if levels > 0 => {
                let job = jobs.last_mut().ok_or_else(|| corrupt("CR3 subband before its plane"))?;
                let data = take(data_at, len)?;
                job.subbands.push(Subband {
                    data: &data[..data.len().saturating_sub(pad)],
                    quant,
                });
                data_at = data_at.saturating_add(len);
            }
            Part::Subband { .. } => {}
        }
    }
    if jobs.len() != tiles_x * tiles_y * 4 {
        return Err(corrupt("CR3 tile and plane count"));
    }
    let geometry = |job: &PlaneJob| {
        let column = job.x0 / tw;
        Geometry {
            width: job.width / 2,
            height: job.height / 2,
            levels,
            left: column > 0,
            right: column + 1 < tiles_x,
        }
    };
    let decoded: Vec<core::result::Result<Vec<u16>, Vec<u16>>> = if levels == 0 {
        crate::threading::map_parallel(&jobs, options.threads, |job| {
            super::crx::decode_plane(job.data, job.width / 2, job.height / 2, header.bits)
        })
    } else {
        let mut band_jobs: Vec<(usize, usize)> = jobs
            .iter()
            .enumerate()
            .flat_map(|(j, job)| (0..job.subbands.len()).map(move |b| (j, b)))
            .collect();
        band_jobs.sort_by_key(|&(j, b)| core::cmp::Reverse(jobs[j].subbands[b].data.len()));
        let bands = crate::threading::map_parallel(&band_jobs, options.threads, |&(j, b)| {
            let job = &jobs[j];
            let table = tables.get(job.tile).and_then(Option::as_ref);
            super::crx_wavelet::decode_subband(b, &job.subbands[b], geometry(job), table)
        });
        let mut per_plane: Vec<Vec<Option<super::crx_wavelet::Band>>> = jobs
            .iter()
            .map(|job| job.subbands.iter().map(|_| None).collect())
            .collect();
        for (&(j, b), band) in band_jobs.iter().zip(bands) {
            per_plane[j][b] = band;
        }
        let per_plane: Vec<Option<Vec<super::crx_wavelet::Band>>> =
            per_plane.into_iter().map(|bands| bands.into_iter().collect()).collect();
        let planes: Vec<_> = jobs.iter().zip(&per_plane).collect();
        crate::threading::map_parallel(&planes, options.threads, |&(job, bands)| {
            let g = geometry(job);
            bands
                .as_deref()
                .and_then(|b| super::crx_wavelet::synthesise(b, g, header.bits))
                .ok_or_else(|| vec![0; g.width * g.height])
        })
    };
    let damaged = decoded.iter().any(core::result::Result::is_err);
    let planes: Vec<&[u16]> = decoded
        .iter()
        .map(|p| p.as_deref().unwrap_or_else(|partial| partial))
        .collect();
    let mut samples = vec![0_u16; width * height];
    crate::threading::for_each_chunk_mut(&mut samples, width, options.threads, |y, line| {
        for (job, plane) in jobs.iter().zip(&planes) {
            let (x0, y0, w, h, index) = (job.x0, job.y0, job.width, job.height, job.index);
            let (dy, dx) = (usize::from(index) / 2, usize::from(index) % 2);
            if y < y0 || y >= y0 + h || (y - y0) % 2 != dy {
                continue;
            }
            let row = &plane[(y - y0) / 2 * (w / 2)..][..w / 2];
            for (out, &v) in line[x0 + dx..x0 + w].iter_mut().step_by(2).zip(row) {
                *out = v;
            }
        }
    });
    if damaged && !options.partial {
        return Err(corrupt("CR3 sensor data ends early").with_kind(crate::ErrorKind::Truncated));
    }
    let identity = canon_box(moov, *b"CMT1").and_then(|cmt1| {
        let tiff = Tiff::parse(cmt1).ok()?;
        Some(bayer::identity(&tiff, &tiff.first_ifd().ok()?))
    });
    let (make, model, orientation) = identity.unwrap_or_else(|| ("Canon".into(), String::new(), 1));
    let note = canon_box(moov, *b"CMT3").and_then(|cmt3| Tiff::parse(cmt3).ok());
    let note_ifd = note.as_ref().and_then(|t| t.first_ifd().ok());
    let colour = timed_maker_notes(bytes, moov).into_iter().find_map(|note| {
        let tiff = Tiff::parse(note).ok()?;
        let ifd = tiff.first_ifd().ok()?;
        ifd.get(COLOR_DATA).is_some().then_some((tiff, ifd))
    });
    let finish = super::canon::finish(
        note.as_ref().zip(note_ifd.as_ref()),
        colour.as_ref().map(|(t, i)| (t, i)),
        &samples,
        width,
        height,
        header.bits,
        cfa_pattern(header.cfa),
    );
    Bayer {
        make,
        model,
        width,
        height,
        bits: header.bits,
        samples,
        pattern: finish.pattern,
        active: finish.active,
        crop: None,
        black: finish.black,
        white: finish.white,
        wb: finish.wb,
        orientation,
    }
    .into_mosaic()
}

/// The maker note TIFFs of the timed metadata track: its sample is a list of records (little-endian length and type);
/// types 7 to 9 hold Exif blocks (length, tag, TIFF), those tagged `0x927C` are maker notes (type 8 has `ColorData`).
fn timed_maker_notes<'a>(bytes: &'a [u8], moov: &[u8]) -> Vec<&'a [u8]> {
    let mut notes = Vec::new();
    let Some(sample) = timed_sample(bytes, moov) else {
        return notes;
    };
    let mut at = 0;
    while let Some(record) = le32(sample, at)
        .filter(|&l| l >= 12)
        .and_then(|len| sample.get(at..at.checked_add(len)?))
    {
        if matches!(record[4], 7..=9) {
            let mut inner = 12;
            while let Some(block) = le32(record, inner)
                .filter(|&n| n >= 8)
                .and_then(|n| record.get(inner..inner.checked_add(n)?))
            {
                if le32(block, 4) == Some(0x927C) {
                    notes.push(&block[8..]);
                }
                inner += block.len();
            }
        }
        at += record.len();
    }
    notes
}

fn timed_sample<'a>(bytes: &'a [u8], moov: &[u8]) -> Option<&'a [u8]> {
    let (offset, size) = boxes(moov)
        .into_iter()
        .filter(|(k, _)| k == b"trak")
        .find(|(_, trak)| trak.windows(4).any(|w| w == b"CTMD"))
        .and_then(|(_, trak)| first_sample(trak))?;
    bytes.get(offset..offset.checked_add(size)?)
}

fn le32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(crate::slices::part(b, at, 4)?.try_into().ok()?) as usize)
}

/// Every embedded JPEG: the first sample of each track and the `PRVW` box.
pub(super) fn jpegs(bytes: &[u8]) -> Vec<&[u8]> {
    let top = boxes(bytes);
    let tracks = top
        .iter()
        .filter(|(k, _)| k == b"moov")
        .flat_map(|(_, moov)| boxes(moov))
        .filter(|(k, _)| k == b"trak")
        .filter_map(|(_, trak)| {
            let (offset, size) = first_sample(trak)?;
            bytes.get(offset..offset.checked_add(size)?)
        });
    let previews = top
        .iter()
        .filter(|(kind, body)| kind == b"uuid" && body.get(..16) == Some(&PREVIEW_UUID[..]))
        .filter_map(|(_, body)| {
            let inner = body.get(16..)?;
            let at = inner.windows(4).take(64).position(|w| w == b"PRVW")?;
            let prvw = &inner[at + 4..];
            let len = be32(prvw, 12)? as usize;
            crate::slices::part(prvw, 16, len)
        });
    tracks.chain(previews).filter(|j| jpeg_area(j).is_some()).collect()
}

fn jpeg_area(jpeg: &[u8]) -> Option<usize> {
    let (marker, w, h, _) = super::samples::frame_header(jpeg)?;
    (jpeg.starts_with(&[0xFF, 0xD8]) && marker != 0xC3).then_some(w * h)
}

/// The largest embedded JPEG and the EXIF orientation of a CR3 file.
pub(super) fn preview(bytes: &[u8]) -> Option<(&[u8], u16)> {
    let moov = boxes(bytes).into_iter().find(|(k, _)| k == b"moov").map(|(_, b)| b)?;
    let jpeg = jpegs(bytes).into_iter().max_by_key(|j| jpeg_area(j).unwrap_or(0))?;
    Some((jpeg, orientation(moov).unwrap_or(1)))
}

fn orientation(moov: &[u8]) -> Option<u16> {
    let tiff = Tiff::parse(canon_box(moov, *b"CMT1")?).ok()?;
    let ifd0 = tiff.first_ifd().ok()?;
    first_uint(&tiff, &ifd0, 274)
        .and_then(|o| u16::try_from(o).ok())
        .filter(|o| (1..=8).contains(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    }

    /// A CR3 with one CRX track of `test_plane` data in tiles side by side: lossless, or with `levels` wavelet levels
    /// (single tile, quantisation step 1).
    fn synthetic_cr3(width: usize, height: usize, tile_width: usize, levels: u8) -> (Vec<u8>, Vec<u16>) {
        let tiles: Vec<(usize, usize)> = (0..width.div_ceil(tile_width))
            .map(|t| (t * tile_width, tile_width.min(width - t * tile_width)))
            .collect();
        assert!(levels == 0 || tiles.len() == 1);
        let mut mosaic = vec![0_u16; width * height];
        let mut header = Vec::new();
        let mut payload = Vec::new();
        for (t, &(x0, w)) in tiles.iter().enumerate() {
            let planes: Vec<Vec<Vec<u8>>> = (0..4)
                .map(|p| {
                    let plane = super::super::crx::tests::test_plane(w / 2, height / 2, (t * 4 + p) as u32 + 7);
                    for (i, &v) in plane.iter().enumerate() {
                        let (px, py) = (i % (w / 2), i / (w / 2));
                        mosaic[(2 * py + p / 2) * width + x0 + 2 * px + p % 2] = v;
                    }
                    if levels == 0 {
                        vec![super::super::crx::tests::encode_plane(&plane, w / 2, height / 2, 14)]
                    } else {
                        super::super::crx_wavelet::tests::encode_wavelet_plane(
                            &plane,
                            w / 2,
                            height / 2,
                            usize::from(levels),
                        )
                    }
                })
                .collect();
            let total: usize = planes.iter().flatten().map(Vec::len).sum();
            header.extend([0xFF, 0x01, 0, 8]);
            header.extend((total as u32).to_be_bytes());
            header.extend([0, (t as u8) << 4, 0, 0]);
            for (p, streams) in planes.iter().enumerate() {
                header.extend([0xFF, 0x02, 0, 8]);
                header.extend((streams.iter().map(Vec::len).sum::<usize>() as u32).to_be_bytes());
                header.extend([(p as u8) << 4, 0, 0, 0]);
                for (i, data) in streams.iter().enumerate() {
                    header.extend([0xFF, 0x03, 0, 8]);
                    header.extend((data.len() as u32).to_be_bytes());
                    header.extend((((i as u32) << 28) | (4 << 19)).to_be_bytes());
                    payload.extend(data);
                }
            }
        }
        header.extend([0; 4]);
        let mut cmp1 = vec![0xFF, 0, 0, 0x30, 1, 0, 0, 0];
        for v in [width, height, tile_width, height] {
            cmp1.extend((v as u32).to_be_bytes());
        }
        cmp1.extend([14, 0x40, levels, 0]);
        cmp1.extend((header.len() as u32).to_be_bytes());
        let stsd = boxed(
            *b"stsd",
            &[
                &[0; 8][..],
                &boxed(*b"CRAW", &[&[0; 0x52][..], &boxed(*b"CMP1", &cmp1)].concat()),
            ]
            .concat(),
        );
        let sample_len = header.len() + payload.len();
        let stsz = boxed(
            *b"stsz",
            &[&[0; 4][..], &(sample_len as u32).to_be_bytes(), &1_u32.to_be_bytes()].concat(),
        );
        let ftyp = boxed(*b"ftyp", b"crx \0\0\0\x01crx isom");
        let build = |offset: u64| {
            let co64 = boxed(
                *b"co64",
                &[&[0; 4][..], &1_u32.to_be_bytes(), &offset.to_be_bytes()].concat(),
            );
            let stbl = boxed(*b"stbl", &[stsd.clone(), stsz.clone(), co64].concat());
            let trak = boxed(*b"trak", &boxed(*b"mdia", &boxed(*b"minf", &stbl)));
            [ftyp.clone(), boxed(*b"moov", &trak)].concat()
        };
        let head_len = build(0).len() + 8;
        let mut file = build(head_len as u64);
        file.extend(boxed(*b"mdat", &[header, payload].concat()));
        (file, mosaic)
    }

    #[test]
    fn lossless_crx_tracks_decode() {
        let (file, mosaic) = synthetic_cr3(204, 30, 104, 0);
        assert_eq!(super::super::detect(&file), Some(super::super::Maker::CanonCr3));
        let decoded = decode(&file, &DecodeOptions::default()).expect("synthetic CR3");
        assert_eq!((decoded.width, decoded.height), (204, 30));
        assert_eq!(decoded.samples, mosaic);
        assert_eq!(decoded.cfa.map(|c| c.pattern), Some(vec![0, 1, 1, 2]));
        if std::env::var_os("IMAGIA_SAVE_SEEDS").is_some() {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/raw_own_seeds");
            std::fs::create_dir_all(&dir).expect("seed folder");
            std::fs::write(dir.join("crx_lossless.cr3"), &file).expect("seed");
        }
        let cut = &file[..file.len() - 200];
        decode(cut, &DecodeOptions::default()).unwrap_err();
        let partial = decode(
            cut,
            &DecodeOptions {
                partial: true,
                ..DecodeOptions::default()
            },
        )
        .expect("partial");
        assert_eq!(partial.samples[..204 * 4], mosaic[..204 * 4]);
    }

    #[test]
    fn compact_crx_tracks_decode() {
        let (file, mosaic) = synthetic_cr3(102, 46, 102, 3);
        let decoded = decode(&file, &DecodeOptions::default()).expect("synthetic compact CR3");
        assert_eq!(decoded.samples, mosaic);
        if std::env::var_os("IMAGIA_SAVE_SEEDS").is_some() {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/raw_own_seeds");
            std::fs::create_dir_all(&dir).expect("seed folder");
            std::fs::write(dir.join("crx_compact.cr3"), &file).expect("seed");
        }
        decode(&file[..file.len() - 100], &DecodeOptions::default()).unwrap_err();
        let (mut compact, _) = synthetic_cr3(204, 30, 104, 0);
        let at = compact.windows(4).position(|w| w == b"CMP1").expect("CMP1") + 4 + 26;
        compact[at] = 3;
        decode(&compact, &DecodeOptions::default()).unwrap_err();
    }

    #[test]
    fn nested_boxes_are_walked_and_bad_sizes_stop_the_walk() {
        let inner = boxed(*b"stsz", &[0; 12]);
        let outer = boxed(*b"stbl", &inner);
        let list = boxes(&outer);
        assert_eq!(list.len(), 1);
        assert_eq!(child(list[0].1, *b"stsz").map(<[u8]>::len), Some(12));
        assert!(boxes(&[0, 0, 0, 4, b'b', b'a', b'd', b'!']).is_empty());
        assert!(boxes(&[0, 0, 0, 200, b'b', b'i', b'g', b'!']).is_empty());
    }
}
