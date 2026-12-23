//! X pixmap (XPM version 3, and the plain-text XPM2 on decode): a C source with a palette of `c` colours (`#RGB` in 1 to 4 hex digits per channel, `None`
//! for transparent, a few X11 colour names) and one string per row. Decodes to 8-bit RGB, or RGBA when a colour is
//! `None`. Encodes 8-bit gray, gray-alpha, RGB and RGBA with at most 8464 colours and alpha of 0 or 255 only.

use std::{collections::HashMap, fmt::Write as _};

use imagia::{ColorType, Error, Image, Pixels, Result};

use crate::{
    Options,
    support::{check_size, unsupported},
};

const CODEC: &str = "xpm";
const ALPHABET: &[u8] = b" .XoO+@#$%&*=-;:>,<1234567890qwertyuipasdfghjklzxcvbnmMNBVCZASDFGHJKLPIUYTREWQ!~^/()_`'][{}|";

fn corrupt(m: &str) -> Error {
    crate::support::corrupt(CODEC, m)
}

/// The quoted strings of an XPM3 source, or the lines after the `! XPM2` marker (leading spaces are pixel keys).
fn strings(text: &str) -> Vec<&str> {
    if text.starts_with("! XPM2") {
        return text.lines().skip(1).filter(|l| !l.starts_with('!')).collect();
    }
    text.split('"').skip(1).step_by(2).collect()
}

fn named(name: &str) -> Option<[u8; 3]> {
    let lower: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if let Some(level) = lower.strip_prefix("gray").or_else(|| lower.strip_prefix("grey")) {
        if level.is_empty() {
            return Some([190; 3]);
        }
        let n: u32 = level.parse().ok().filter(|&n| n <= 100)?;
        let v = (n * 255 + 50) / 100;
        return Some([v as u8; 3]);
    }
    Some(match lower.as_str() {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "cyan" | "aqua" => [0, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255],
        "orange" => [255, 165, 0],
        "purple" => [160, 32, 240],
        "brown" => [165, 42, 42],
        "pink" => [255, 192, 203],
        "maroon" => [176, 48, 96],
        "lightgray" | "lightgrey" => [211; 3],
        "darkgray" | "darkgrey" => [169; 3],
        "aliceblue" => [240, 248, 255],
        "antiquewhite" => [250, 235, 215],
        "aquamarine" => [127, 255, 212],
        "azure" => [240, 255, 255],
        "beige" => [245, 245, 220],
        "bisque" => [255, 228, 196],
        "blanchedalmond" => [255, 235, 205],
        "blueviolet" => [138, 43, 226],
        "burlywood" => [222, 184, 135],
        "cadetblue" => [95, 158, 160],
        "chartreuse" => [127, 255, 0],
        "chocolate" => [210, 105, 30],
        "coral" => [255, 127, 80],
        "cornflowerblue" => [100, 149, 237],
        "cornsilk" => [255, 248, 220],
        "darkblue" => [0, 0, 139],
        "darkcyan" => [0, 139, 139],
        "darkgoldenrod" => [184, 134, 11],
        "darkgreen" => [0, 100, 0],
        "darkkhaki" => [189, 183, 107],
        "darkmagenta" => [139, 0, 139],
        "darkolivegreen" => [85, 107, 47],
        "darkorange" => [255, 140, 0],
        "darkorchid" => [153, 50, 204],
        "darkred" => [139, 0, 0],
        "darksalmon" => [233, 150, 122],
        "darkseagreen" => [143, 188, 143],
        "darkslateblue" => [72, 61, 139],
        "darkslategray" | "darkslategrey" => [47, 79, 79],
        "darkturquoise" => [0, 206, 209],
        "darkviolet" => [148, 0, 211],
        "deeppink" => [255, 20, 147],
        "deepskyblue" => [0, 191, 255],
        "dimgray" | "dimgrey" => [105, 105, 105],
        "dodgerblue" => [30, 144, 255],
        "firebrick" => [178, 34, 34],
        "floralwhite" => [255, 250, 240],
        "forestgreen" => [34, 139, 34],
        "gainsboro" => [220, 220, 220],
        "ghostwhite" => [248, 248, 255],
        "gold" => [255, 215, 0],
        "goldenrod" => [218, 165, 32],
        "greenyellow" => [173, 255, 47],
        "honeydew" => [240, 255, 240],
        "hotpink" => [255, 105, 180],
        "indianred" => [205, 92, 92],
        "ivory" => [255, 255, 240],
        "khaki" => [240, 230, 140],
        "lavender" => [230, 230, 250],
        "lavenderblush" => [255, 240, 245],
        "lawngreen" => [124, 252, 0],
        "lemonchiffon" => [255, 250, 205],
        "lightblue" => [173, 216, 230],
        "lightcoral" => [240, 128, 128],
        "lightcyan" => [224, 255, 255],
        "lightgoldenrod" => [238, 221, 130],
        "lightgoldenrodyellow" => [250, 250, 210],
        "lightgreen" => [144, 238, 144],
        "lightpink" => [255, 182, 193],
        "lightsalmon" => [255, 160, 122],
        "lightseagreen" => [32, 178, 170],
        "lightskyblue" => [135, 206, 250],
        "lightslateblue" => [132, 112, 255],
        "lightslategray" | "lightslategrey" => [119, 136, 153],
        "lightsteelblue" => [176, 196, 222],
        "lightyellow" => [255, 255, 224],
        "limegreen" => [50, 205, 50],
        "linen" => [250, 240, 230],
        "mediumaquamarine" => [102, 205, 170],
        "mediumblue" => [0, 0, 205],
        "mediumorchid" => [186, 85, 211],
        "mediumpurple" => [147, 112, 219],
        "mediumseagreen" => [60, 179, 113],
        "mediumslateblue" => [123, 104, 238],
        "mediumspringgreen" => [0, 250, 154],
        "mediumturquoise" => [72, 209, 204],
        "mediumvioletred" => [199, 21, 133],
        "midnightblue" => [25, 25, 112],
        "mintcream" => [245, 255, 250],
        "mistyrose" => [255, 228, 225],
        "moccasin" => [255, 228, 181],
        "navajowhite" => [255, 222, 173],
        "navy" | "navyblue" => [0, 0, 128],
        "oldlace" => [253, 245, 230],
        "olivedrab" => [107, 142, 35],
        "orangered" => [255, 69, 0],
        "orchid" => [218, 112, 214],
        "palegoldenrod" => [238, 232, 170],
        "palegreen" => [152, 251, 152],
        "paleturquoise" => [175, 238, 238],
        "palevioletred" => [219, 112, 147],
        "papayawhip" => [255, 239, 213],
        "peachpuff" => [255, 218, 185],
        "peru" => [205, 133, 63],
        "plum" => [221, 160, 221],
        "powderblue" => [176, 224, 230],
        "rosybrown" => [188, 143, 143],
        "royalblue" => [65, 105, 225],
        "saddlebrown" => [139, 69, 19],
        "salmon" => [250, 128, 114],
        "sandybrown" => [244, 164, 96],
        "seagreen" => [46, 139, 87],
        "seashell" => [255, 245, 238],
        "sienna" => [160, 82, 45],
        "skyblue" => [135, 206, 235],
        "slateblue" => [106, 90, 205],
        "slategray" | "slategrey" => [112, 128, 144],
        "snow" => [255, 250, 250],
        "springgreen" => [0, 255, 127],
        "steelblue" => [70, 130, 180],
        "tan" => [210, 180, 140],
        "thistle" => [216, 191, 216],
        "tomato" => [255, 99, 71],
        "turquoise" => [64, 224, 208],
        "violet" => [238, 130, 238],
        "violetred" => [208, 32, 144],
        "wheat" => [245, 222, 179],
        "whitesmoke" => [245, 245, 245],
        "yellowgreen" => [154, 205, 50],
        _ => return None,
    })
}

enum Entry {
    Color([u8; 3]),
    Transparent,
}

fn parse_color(value: &str) -> Result<Entry> {
    if value.eq_ignore_ascii_case("none") {
        return Ok(Entry::Transparent);
    }
    if let Some(hex) = value.strip_prefix('#') {
        let digits = match hex.len() {
            3 => 1,
            6 => 2,
            9 => 3,
            12 => 4,
            _ => return Err(corrupt("bad hex colour")),
        };
        let mut rgb = [0u8; 3];
        for (i, out) in rgb.iter_mut().enumerate() {
            let v = hex
                .get(i * digits..(i + 1) * digits)
                .and_then(|d| u32::from_str_radix(d, 16).ok())
                .ok_or_else(|| corrupt("bad hex colour"))?;
            let max = (1u32 << (4 * digits)) - 1;
            *out = ((v * 255 + max / 2) / max) as u8;
        }
        return Ok(Entry::Color(rgb));
    }
    named(value)
        .map(Entry::Color)
        .ok_or_else(|| unsupported(CODEC, format!("colour name {value}")))
}

fn pack_key(key: &[u8]) -> u64 {
    key.iter().fold(0, |acc, &b| acc << 8 | u64::from(b))
}

/// Open-addressing lookup of the pixel keys; the RGBA of a transparent entry is all zero.
struct KeyTable {
    slots: Vec<Option<(u64, [u8; 4])>>,
}

impl KeyTable {
    fn new(palette: &HashMap<u64, Entry>) -> Self {
        let mut table = Self {
            slots: vec![None; (palette.len() * 2).next_power_of_two().max(2)],
        };
        for (&key, entry) in palette {
            let rgba = match entry {
                Entry::Color([r, g, b]) => [*r, *g, *b, 255],
                Entry::Transparent => [0; 4],
            };
            let mask = table.slots.len() - 1;
            let mut i = Self::hash(key) & mask;
            while table.slots[i].is_some() {
                i = (i + 1) & mask;
            }
            table.slots[i] = Some((key, rgba));
        }
        table
    }

    fn hash(key: u64) -> usize {
        (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as usize
    }

    fn get(&self, key: u64) -> Option<[u8; 4]> {
        let mask = self.slots.len() - 1;
        let mut i = Self::hash(key) & mask;
        while let Some((k, rgba)) = self.slots[i] {
            if k == key {
                return Some(rgba);
            }
            i = (i + 1) & mask;
        }
        None
    }
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let text = std::str::from_utf8(bytes).map_err(|_| corrupt("not text"))?;
    let lines = strings(text);
    let header: Vec<usize> = lines
        .first()
        .ok_or_else(|| corrupt("no header"))?
        .split_whitespace()
        .map_while(|t| t.parse().ok())
        .collect();
    let [w, h, colors, cpp, ..] = header[..] else {
        return Err(corrupt("bad header"));
    };
    if w == 0 || h == 0 || colors == 0 || !(1..=8).contains(&cpp) || colors > 1 << 20 {
        return Err(corrupt("bad header values"));
    }
    check_size(options, w, h, 4, 1)?;
    let palette_lines = lines.get(1..1 + colors).ok_or_else(|| corrupt("truncated palette"))?;
    let rows = lines
        .get(1 + colors..1 + colors + h)
        .ok_or_else(|| corrupt("truncated pixels"))?;
    let mut palette: HashMap<u64, Entry> = HashMap::new();
    let mut transparent = false;
    for line in palette_lines {
        let key = line
            .as_bytes()
            .get(..cpp)
            .ok_or_else(|| corrupt("short palette line"))?;
        let rest = line.get(cpp..).ok_or_else(|| corrupt("bad palette line"))?;
        let mut tokens = rest.split_whitespace();
        let mut value = None;
        while let Some(kind) = tokens.next() {
            let v: Vec<&str> = tokens.clone().collect();
            if kind == "c" {
                let joined = v.join(" ");
                let end = ["m ", "g ", "g4 ", "s "]
                    .iter()
                    .filter_map(|k| joined.find(&format!(" {k}")))
                    .min()
                    .unwrap_or(joined.len());
                value = joined.get(..end).map(str::to_string);
                break;
            }
        }
        let value = value.ok_or_else(|| corrupt("palette line without a colour"))?;
        let entry = parse_color(&value)?;
        transparent |= matches!(entry, Entry::Transparent);
        palette.insert(pack_key(key), entry);
    }
    let channels = if transparent { 4 } else { 3 };
    let table = KeyTable::new(&palette);
    let mut out = Vec::with_capacity(w * h * channels);
    for row in rows {
        let row = row.as_bytes();
        if row.len() < w * cpp {
            return Err(corrupt("short pixel row"));
        }
        let mut last = (u64::MAX, [0u8; 4]);
        for key in row[..w * cpp].chunks_exact(cpp) {
            let key = pack_key(key);
            if key != last.0 {
                last = (key, table.get(key).ok_or_else(|| corrupt("unknown pixel key"))?);
            }
            out.extend_from_slice(&last.1[..channels]);
        }
    }
    let color = if transparent { ColorType::Rgba } else { ColorType::Rgb };
    Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let (Pixels::U8(samples), 8) = (image.pixels(), image.bits()) else {
        return Err(unsupported(CODEC, "only 8-bit images"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let channels = image.channels();
    let mut index: HashMap<Option<[u8; 3]>, usize> = HashMap::new();
    let mut order: Vec<Option<[u8; 3]>> = Vec::new();
    let mut pixels = Vec::with_capacity(w * h);
    for px in samples.chunks_exact(channels) {
        let (rgb, alpha) = match image.color() {
            ColorType::Gray => ([px[0]; 3], 255),
            ColorType::GrayAlpha => ([px[0]; 3], px[1]),
            ColorType::Rgb => ([px[0], px[1], px[2]], 255),
            ColorType::Rgba => ([px[0], px[1], px[2]], px[3]),
            ColorType::Cmyk => return Err(unsupported(CODEC, "CMYK images")),
        };
        let key = match alpha {
            255 => Some(rgb),
            0 => None,
            _ => return Err(unsupported(CODEC, "partial transparency")),
        };
        let next = order.len();
        let id = *index.entry(key).or_insert_with(|| {
            order.push(key);
            next
        });
        pixels.push(id);
    }
    let cpp = if order.len() <= ALPHABET.len() { 1 } else { 2 };
    if order.len() > ALPHABET.len() * ALPHABET.len() {
        return Err(unsupported(CODEC, "more than 8464 colours"));
    }
    let key = |i: usize| -> String {
        if cpp == 1 {
            char::from(ALPHABET[i]).to_string()
        } else {
            format!(
                "{}{}",
                char::from(ALPHABET[i / ALPHABET.len()]),
                char::from(ALPHABET[i % ALPHABET.len()])
            )
        }
    };
    let mut text = format!(
        "/* XPM */\nstatic char *image[] = {{\n\"{w} {h} {} {cpp}\",\n",
        order.len()
    );
    for (i, color) in order.iter().enumerate() {
        match color {
            Some([r, g, b]) => {
                let _ = writeln!(text, "\"{} c #{r:02X}{g:02X}{b:02X}\",", key(i));
            }
            None => {
                let _ = writeln!(text, "\"{} c None\",", key(i));
            }
        }
    }
    for (y, row) in pixels.chunks_exact(w).enumerate() {
        text.push('"');
        for &id in row {
            text.push_str(&key(id));
        }
        text.push_str(if y + 1 == h { "\"\n" } else { "\",\n" });
    }
    text.push_str("};\n");
    Ok(text.into_bytes())
}
