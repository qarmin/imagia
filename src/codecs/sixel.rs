//! DEC Sixel graphics: `ESC P p1;p2;p3 q`, optional raster attributes (`"Pan;Pad;Ph;Pv`), colour definitions
//! (`#n;2;r;g;b` in percent, or `#n;1;h;l;s` HLS), sixel data with `!` repeats, `$` and `-`, ended by `ESC \`.
//! With P2 = 1 the bits that are not drawn stay transparent (RGBA), otherwise they are black. Writes at most 256
//! colours: the exact palette when the image has that few, else a 6x6x6 cube; pixels with alpha 0 stay undrawn.

use std::collections::HashMap;

use super::DecodeOptions;
use crate::format::sixel_introducer;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "sixel";

/// The VT340 default colours (percent) used for colour numbers the file never defines.
const DEFAULT_COLOURS: [[u8; 3]; 16] = [
    [0, 0, 0],
    [20, 20, 80],
    [80, 13, 13],
    [20, 80, 20],
    [80, 20, 80],
    [20, 80, 80],
    [80, 80, 20],
    [53, 53, 53],
    [26, 26, 26],
    [33, 33, 60],
    [60, 26, 26],
    [33, 60, 33],
    [60, 33, 60],
    [33, 60, 60],
    [60, 60, 33],
    [80, 80, 80],
];

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn check(options: &DecodeOptions, w: usize, h: usize) -> Result<()> {
    let side = |v: usize| u32::try_from(v.max(1)).unwrap_or(u32::MAX);
    options.limits.check(side(w), side(h), 4, 1)
}

fn from_percent(v: u32) -> u8 {
    ((v.min(100) * 255 + 50) / 100) as u8
}

/// DEC hue 0 is blue, 120 red and 240 green; lightness and saturation are percentages.
fn hls_to_rgb(h: u32, l: u32, s: u32) -> [u8; 3] {
    let (h, l, s) = (
        f64::from((h + 240) % 360),
        f64::from(l.min(100)) / 100.0,
        f64::from(s.min(100)) / 100.0,
    );
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Numbers after a command character, up to the next character that is not a digit or `;`.
fn numbers(data: &[u8], at: &mut usize) -> Vec<u32> {
    let mut out = Vec::new();
    let mut current: Option<u32> = None;
    while let Some(&b) = data.get(*at) {
        match b {
            b'0'..=b'9' => {
                current = Some(
                    current
                        .unwrap_or(0)
                        .saturating_mul(10)
                        .saturating_add(u32::from(b - b'0')),
                );
            }
            b';' => out.push(current.take().unwrap_or(0)),
            _ => break,
        }
        *at += 1;
    }
    if let Some(v) = current {
        out.push(v);
    }
    out
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let start = sixel_introducer(bytes).ok_or_else(|| corrupt("missing introducer"))?;
    let params = bytes[..start - 1]
        .iter()
        .skip_while(|&&b| b != b'P' && b != 0x90)
        .skip(1)
        .copied()
        .collect::<Vec<u8>>();
    let transparent = params.split(|&b| b == b';').nth(1).is_some_and(|p| p == b"1");
    let data = &bytes[start..];

    let mut palette: Vec<Option<[u8; 3]>> = vec![None; 256];
    for (i, c) in DEFAULT_COLOURS.iter().enumerate() {
        palette[i] = Some(c.map(|v| from_percent(u32::from(v))));
    }
    let mut rows: Vec<Vec<u32>> = Vec::new();
    let (mut raster_w, mut raster_h) = (0usize, 0usize);
    let (mut x, mut band, mut colour) = (0usize, 0usize, 0usize);
    let mut drawn_rows = 0usize;
    let mut width = 0usize;
    let mut at = 0;
    while at < data.len() {
        let b = data[at];
        at += 1;
        match b {
            0x1B => break,
            b'"' => {
                let n = numbers(data, &mut at);
                if n.len() >= 4 {
                    (raster_w, raster_h) = (n[2] as usize, n[3] as usize);
                    check(options, raster_w, raster_h)?;
                }
            }
            b'#' => {
                let n = numbers(data, &mut at);
                let Some(&number) = n.first() else { continue };
                colour = (number as usize).min(255);
                if n.len() >= 5 {
                    palette[colour] = Some(match n[1] {
                        1 => hls_to_rgb(n[2], n[3], n[4]),
                        2 => [from_percent(n[2]), from_percent(n[3]), from_percent(n[4])],
                        _ => return Err(Error::unsupported(CODEC, "colour coordinate system")),
                    });
                }
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                band += 1;
            }
            b'!' | b'?'..=b'~' => {
                let (count, sixel) = if b == b'!' {
                    let n = numbers(data, &mut at);
                    let sixel = *data.get(at).ok_or_else(|| corrupt("repeat without data"))?;
                    at += 1;
                    (n.first().copied().unwrap_or(1) as usize, sixel)
                } else {
                    (1, b)
                };
                if !(b'?'..=b'~').contains(&sixel) {
                    return Err(corrupt("repeat of a non-sixel byte"));
                }
                let mask = sixel - b'?';
                if mask == 0 {
                    x = x.saturating_add(count);
                    continue;
                }
                let end = x.saturating_add(count);
                let rows_needed = band * 6 + 6;
                check(options, end.max(width), rows_needed.max(rows.len()))?;
                if rows.len() < rows_needed {
                    rows.resize(rows_needed, Vec::new());
                }
                let rgb = palette[colour].unwrap_or([0; 3]);
                let value = 0x0100_0000 | u32::from(rgb[0]) << 16 | u32::from(rgb[1]) << 8 | u32::from(rgb[2]);
                for bit in 0..6 {
                    if mask >> bit & 1 == 0 {
                        continue;
                    }
                    let row = &mut rows[band * 6 + bit];
                    if row.len() < end {
                        row.resize(end, 0);
                    }
                    row[x..end].fill(value);
                    drawn_rows = drawn_rows.max(band * 6 + bit + 1);
                }
                x = end;
                width = width.max(x);
            }
            _ => {}
        }
    }
    let (w, h) = (
        if raster_w > 0 { raster_w } else { width },
        if raster_h > 0 { raster_h } else { drawn_rows },
    );
    if w == 0 || h == 0 {
        return Err(corrupt("empty image"));
    }
    check(options, w, h)?;
    let mut out = Vec::with_capacity(w * h * if transparent { 4 } else { 3 });
    for y in 0..h {
        let row = rows.get(y).map_or(&[][..], Vec::as_slice);
        for x in 0..w {
            let v = row.get(x).copied().unwrap_or(0);
            out.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8]);
            if transparent {
                out.push(if v >> 24 == 1 { 255 } else { 0 });
            }
        }
    }
    let color = if transparent { ColorType::Rgba } else { ColorType::Rgb };
    Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))
}

/// Palette index per pixel (`None` for transparent ones) and the palette in percent.
fn indexed(image: &Image) -> (Vec<Option<u8>>, Vec<[u8; 3]>) {
    let rgba = image.to_color(ColorType::Rgba);
    let samples = rgba.as_u8().unwrap_or_default();
    let pixels: Vec<[u8; 4]> = samples.as_chunks::<4>().0.to_vec();
    let mut exact: HashMap<[u8; 3], u8> = HashMap::new();
    let mut colours: Vec<[u8; 3]> = Vec::new();
    let mut fits = true;
    for p in pixels.iter().filter(|p| p[3] != 0) {
        let key = [p[0], p[1], p[2]];
        if let std::collections::hash_map::Entry::Vacant(e) = exact.entry(key) {
            if colours.len() == 256 {
                fits = false;
                break;
            }
            e.insert(colours.len() as u8);
            colours.push(key);
        }
    }
    if fits {
        let map = pixels
            .iter()
            .map(|p| (p[3] != 0).then(|| exact[&[p[0], p[1], p[2]]]))
            .collect();
        return (map, colours);
    }
    let level = |v: u8| (u32::from(v) * 5 + 127) / 255;
    let cube: Vec<[u8; 3]> = (0..216u32)
        .map(|i| [i / 36, i / 6 % 6, i % 6].map(|l| (l * 255 / 5) as u8))
        .collect();
    let map = pixels
        .iter()
        .map(|p| (p[3] != 0).then(|| (level(p[0]) * 36 + level(p[1]) * 6 + level(p[2])) as u8))
        .collect();
    (map, cube)
}

fn push_run(out: &mut Vec<u8>, sixel: u8, count: usize) {
    if count >= 4 {
        out.extend_from_slice(format!("!{count}").as_bytes());
        out.push(sixel);
    } else {
        out.extend(std::iter::repeat_n(sixel, count));
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(_) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (map, colours) = indexed(image);
    let transparent = map.iter().any(Option::is_none);
    let mut out = format!("\x1bP0;{};0q\"1;1;{w};{h}", u8::from(transparent)).into_bytes();
    for (i, c) in colours.iter().enumerate() {
        let [r, g, b] = c.map(|v| (u32::from(v) * 100 + 127) / 255);
        out.extend_from_slice(format!("#{i};2;{r};{g};{b}").as_bytes());
    }
    for band in 0..h.div_ceil(6) {
        let rows = band * 6..(band * 6 + 6).min(h);
        let mut used = vec![false; colours.len()];
        for y in rows.clone() {
            for index in map[y * w..(y + 1) * w].iter().flatten() {
                used[usize::from(*index)] = true;
            }
        }
        let mut first = true;
        for colour in (0..colours.len()).filter(|&c| used[c]) {
            if !first {
                out.push(b'$');
            }
            first = false;
            out.extend_from_slice(format!("#{colour}").as_bytes());
            let chars: Vec<u8> = (0..w)
                .map(|x| {
                    let mask = rows
                        .clone()
                        .enumerate()
                        .filter(|&(_, y)| map[y * w + x] == Some(colour as u8))
                        .fold(0u8, |acc, (bit, _)| acc | 1 << bit);
                    b'?' + mask
                })
                .collect();
            let end = chars.iter().rposition(|&c| c != b'?').map_or(0, |p| p + 1);
            let mut i = 0;
            while i < end {
                let run = chars[i..end].iter().take_while(|&&c| c == chars[i]).count();
                push_run(&mut out, chars[i], run);
                i += run;
            }
        }
        if band + 1 < h.div_ceil(6) {
            out.push(b'-');
        }
    }
    out.extend_from_slice(b"\x1b\\");
    Ok(out)
}
