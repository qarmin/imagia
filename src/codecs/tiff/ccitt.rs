//! CCITT Group 3 (1D and 2D), Group 4 and the byte-aligned Modified Huffman variant, as used by TIFF.

use crate::{Error, Result, collections::HashMap, prelude::*, sync::OnceLock};

fn bad(m: &str) -> Error {
    Error::corrupt("tiff", format!("CCITT: {m}"))
}

const WHITE: &[(u16, &str)] = &[
    (0, "00110101"),
    (1, "000111"),
    (2, "0111"),
    (3, "1000"),
    (4, "1011"),
    (5, "1100"),
    (6, "1110"),
    (7, "1111"),
    (8, "10011"),
    (9, "10100"),
    (10, "00111"),
    (11, "01000"),
    (12, "001000"),
    (13, "000011"),
    (14, "110100"),
    (15, "110101"),
    (16, "101010"),
    (17, "101011"),
    (18, "0100111"),
    (19, "0001100"),
    (20, "0001000"),
    (21, "0010111"),
    (22, "0000011"),
    (23, "0000100"),
    (24, "0101000"),
    (25, "0101011"),
    (26, "0010011"),
    (27, "0100100"),
    (28, "0011000"),
    (29, "00000010"),
    (30, "00000011"),
    (31, "00011010"),
    (32, "00011011"),
    (33, "00010010"),
    (34, "00010011"),
    (35, "00010100"),
    (36, "00010101"),
    (37, "00010110"),
    (38, "00010111"),
    (39, "00101000"),
    (40, "00101001"),
    (41, "00101010"),
    (42, "00101011"),
    (43, "00101100"),
    (44, "00101101"),
    (45, "00000100"),
    (46, "00000101"),
    (47, "00001010"),
    (48, "00001011"),
    (49, "01010010"),
    (50, "01010011"),
    (51, "01010100"),
    (52, "01010101"),
    (53, "00100100"),
    (54, "00100101"),
    (55, "01011000"),
    (56, "01011001"),
    (57, "01011010"),
    (58, "01011011"),
    (59, "01001010"),
    (60, "01001011"),
    (61, "00110010"),
    (62, "00110011"),
    (63, "00110100"),
    (64, "11011"),
    (128, "10010"),
    (192, "010111"),
    (256, "0110111"),
    (320, "00110110"),
    (384, "00110111"),
    (448, "01100100"),
    (512, "01100101"),
    (576, "01101000"),
    (640, "01100111"),
    (704, "011001100"),
    (768, "011001101"),
    (832, "011010010"),
    (896, "011010011"),
    (960, "011010100"),
    (1024, "011010101"),
    (1088, "011010110"),
    (1152, "011010111"),
    (1216, "011011000"),
    (1280, "011011001"),
    (1344, "011011010"),
    (1408, "011011011"),
    (1472, "010011000"),
    (1536, "010011001"),
    (1600, "010011010"),
    (1664, "011000"),
    (1728, "010011011"),
];
const BLACK: &[(u16, &str)] = &[
    (0, "0000110111"),
    (1, "010"),
    (2, "11"),
    (3, "10"),
    (4, "011"),
    (5, "0011"),
    (6, "0010"),
    (7, "00011"),
    (8, "000101"),
    (9, "000100"),
    (10, "0000100"),
    (11, "0000101"),
    (12, "0000111"),
    (13, "00000100"),
    (14, "00000111"),
    (15, "000011000"),
    (16, "0000010111"),
    (17, "0000011000"),
    (18, "0000001000"),
    (19, "00001100111"),
    (20, "00001101000"),
    (21, "00001101100"),
    (22, "00000110111"),
    (23, "00000101000"),
    (24, "00000010111"),
    (25, "00000011000"),
    (26, "000011001010"),
    (27, "000011001011"),
    (28, "000011001100"),
    (29, "000011001101"),
    (30, "000001101000"),
    (31, "000001101001"),
    (32, "000001101010"),
    (33, "000001101011"),
    (34, "000011010010"),
    (35, "000011010011"),
    (36, "000011010100"),
    (37, "000011010101"),
    (38, "000011010110"),
    (39, "000011010111"),
    (40, "000001101100"),
    (41, "000001101101"),
    (42, "000011011010"),
    (43, "000011011011"),
    (44, "000001010100"),
    (45, "000001010101"),
    (46, "000001010110"),
    (47, "000001010111"),
    (48, "000001100100"),
    (49, "000001100101"),
    (50, "000001010010"),
    (51, "000001010011"),
    (52, "000000100100"),
    (53, "000000110111"),
    (54, "000000111000"),
    (55, "000000100111"),
    (56, "000000101000"),
    (57, "000001011000"),
    (58, "000001011001"),
    (59, "000000101011"),
    (60, "000000101100"),
    (61, "000001011010"),
    (62, "000001100110"),
    (63, "000001100111"),
    (64, "0000001111"),
    (128, "000011001000"),
    (192, "000011001001"),
    (256, "000001011011"),
    (320, "000000110011"),
    (384, "000000110100"),
    (448, "000000110101"),
    (512, "0000001101100"),
    (576, "0000001101101"),
    (640, "0000001001010"),
    (704, "0000001001011"),
    (768, "0000001001100"),
    (832, "0000001001101"),
    (896, "0000001110010"),
    (960, "0000001110011"),
    (1024, "0000001110100"),
    (1088, "0000001110101"),
    (1152, "0000001110110"),
    (1216, "0000001110111"),
    (1280, "0000001010010"),
    (1344, "0000001010011"),
    (1408, "0000001010100"),
    (1472, "0000001010101"),
    (1536, "0000001011010"),
    (1600, "0000001011011"),
    (1664, "0000001100100"),
    (1728, "0000001100101"),
];
const EXTENDED: &[(u16, &str)] = &[
    (1792, "00000001000"),
    (1856, "00000001100"),
    (1920, "00000001101"),
    (1984, "000000010010"),
    (2048, "000000010011"),
    (2112, "000000010100"),
    (2176, "000000010101"),
    (2240, "000000010110"),
    (2304, "000000010111"),
    (2368, "000000011100"),
    (2432, "000000011101"),
    (2496, "000000011110"),
    (2560, "000000011111"),
];

type CodeTable = HashMap<(u8, u16), u16>;

fn build(tables: &[&[(u16, &str)]]) -> CodeTable {
    let mut map = HashMap::new();
    for table in tables {
        for &(run, bits) in *table {
            map.insert((bits.len() as u8, u16::from_str_radix(bits, 2).unwrap_or(0)), run);
        }
    }
    map
}

fn codes() -> &'static [CodeTable; 2] {
    static CODES: OnceLock<[CodeTable; 2]> = OnceLock::new();
    CODES.get_or_init(|| [build(&[WHITE, EXTENDED]), build(&[BLACK, EXTENDED])])
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Compression 2: 1D runs, every row starts on a byte.
    ModifiedHuffman,
    /// Compression 3 with `T4Options` bit 0 clear.
    Group3OneD,
    /// Compression 3 with `T4Options` bit 0 set: a tag bit after every EOL picks 1D or 2D.
    Group3TwoD,
    Group4,
}

impl Mode {
    fn is_group3(self) -> bool {
        matches!(self, Self::Group3OneD | Self::Group3TwoD)
    }
}

/// An end of line is at least this many zeros and a one.
const EOL_ZEROS: usize = 11;

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<u16> {
        let byte = *self.data.get(self.pos >> 3)?;
        let b = (byte >> (7 - (self.pos & 7))) & 1;
        self.pos += 1;
        Some(u16::from(b))
    }

    fn at_end(&self) -> bool {
        self.pos >= self.data.len() * 8
    }

    fn align(&mut self) {
        self.pos = self.pos.next_multiple_of(8);
    }

    /// Consumes fill zeros and an EOL (000000000001) when one comes next.
    fn eol(&mut self) -> bool {
        let start = self.pos;
        let mut zeros = 0;
        while let Some(b) = self.bit() {
            if b == 1 {
                if zeros >= EOL_ZEROS {
                    return true;
                }
                break;
            }
            zeros += 1;
        }
        self.pos = start;
        false
    }

    /// Moves to the end of line before the next row that needs no other row and gives the number of rows passed over;
    /// `None` when the data has no such row.
    fn skip_to_row(&mut self, mode: Mode) -> Option<usize> {
        if !mode.is_group3() {
            return None;
        }
        let (mut zeros, mut passed) = (0, 0);
        while let Some(b) = self.bit() {
            if b == 0 {
                zeros += 1;
                continue;
            }
            if zeros >= EOL_ZEROS {
                let after = self.pos;
                if mode == Mode::Group3OneD || self.bit() == Some(1) {
                    self.pos = after - 1 - EOL_ZEROS;
                    return Some(passed);
                }
                passed += 1;
            }
            zeros = 0;
        }
        None
    }

    fn run(&mut self, black: bool) -> Result<usize> {
        let table = &codes()[usize::from(black)];
        let mut total = 0usize;
        loop {
            let (mut code, mut len) = (0u16, 0u8);
            let run = loop {
                code = (code << 1)
                    | self
                        .bit()
                        .ok_or_else(|| bad("truncated data").with_kind(crate::ErrorKind::Truncated))?;
                len += 1;
                if let Some(&run) = table.get(&(len, code)) {
                    break run;
                }
                if len >= 13 {
                    return Err(bad("invalid code"));
                }
            };
            total += usize::from(run);
            if run < 64 {
                return Ok(total);
            }
        }
    }
}

enum TwoD {
    Pass,
    Horizontal,
    Vertical(i64),
}

fn two_d_mode(bits: &mut Bits) -> Result<TwoD> {
    let mut code = 0u32;
    for len in 1..=7 {
        code = (code << 1)
            | u32::from(
                bits.bit()
                    .ok_or_else(|| bad("truncated data").with_kind(crate::ErrorKind::Truncated))?,
            );
        match (len, code) {
            (1, 1) => return Ok(TwoD::Vertical(0)),
            (3, 0b011) => return Ok(TwoD::Vertical(1)),
            (3, 0b010) => return Ok(TwoD::Vertical(-1)),
            (3, 0b001) => return Ok(TwoD::Horizontal),
            (4, 0b0001) => return Ok(TwoD::Pass),
            (6, 0b000011) => return Ok(TwoD::Vertical(2)),
            (6, 0b000010) => return Ok(TwoD::Vertical(-2)),
            (7, 0b0000011) => return Ok(TwoD::Vertical(3)),
            (7, 0b0000010) => return Ok(TwoD::Vertical(-3)),
            _ => {}
        }
    }
    Err(bad("invalid 2D mode"))
}

/// Positions where the colour changes along a row, starting with white; a final entry at `width` is implied.
fn row_1d(bits: &mut Bits, width: usize) -> Result<Vec<usize>> {
    let mut changes = Vec::new();
    let (mut x, mut black) = (0usize, false);
    while x < width {
        x = (x + bits.run(black)?).min(width);
        changes.push(x);
        black = !black;
    }
    Ok(changes)
}

fn row_2d(bits: &mut Bits, width: usize, reference: &[usize]) -> Result<Vec<usize>> {
    let mut changes: Vec<usize> = Vec::new();
    let mut a0: i64 = -1;
    let mut black = false;
    let w = width as i64;
    while a0 < w {
        let mut i = usize::from(black);
        while i < reference.len() && (reference[i] as i64) <= a0 {
            i += 2;
        }
        let b1 = reference.get(i).map_or(w, |&v| v as i64);
        let b2 = reference.get(i + 1).map_or(w, |&v| v as i64);
        match two_d_mode(bits)? {
            TwoD::Pass => a0 = b2,
            TwoD::Horizontal => {
                let start = a0.max(0) as usize;
                let first = bits.run(black)?;
                let second = bits.run(!black)?;
                let a1 = (start + first).min(width);
                let a2 = (a1 + second).min(width);
                changes.push(a1);
                changes.push(a2);
                a0 = a2 as i64;
            }
            TwoD::Vertical(d) => {
                let a1 = (b1 + d).clamp(a0.max(0), w);
                changes.push(a1 as usize);
                a0 = a1;
                black = !black;
            }
        }
    }
    Ok(changes)
}

fn paint(changes: &[usize], width: usize, out: &mut [u8]) {
    let mut black = false;
    let mut x = 0;
    for &c in changes.iter().chain(core::iter::once(&width)) {
        let c = c.min(width);
        if black {
            for p in x..c {
                out[p >> 3] |= 0x80 >> (p & 7);
            }
        }
        x = x.max(c);
        black = !black;
    }
}

/// Packed rows of `width` bits, 1 = black, each row starting on a byte. Missing rows and rows of another length are an
/// error only when `strict`.
pub(super) fn decode(data: &[u8], width: usize, rows: usize, mode: Mode, strict: bool) -> Result<Vec<u8>> {
    match decode_partial(data, width, rows, mode) {
        (_, valid, None) if strict && valid < rows => Err(bad("missing rows or rows of another length")),
        (out, _, None) => Ok(out),
        (_, _, Some(damage)) => Err(damage),
    }
}

/// [`decode`] that keeps the readable rows: the picture, the rows before the first missing or bad one and the error, if
/// one was found. Group 3 data continues at the next end of line that starts a row coded on its own (libtiff does the
/// same when a row ends early or late), the bad rows stay white.
pub(super) fn decode_partial(data: &[u8], width: usize, rows: usize, mode: Mode) -> (Vec<u8>, usize, Option<Error>) {
    let stride = width.div_ceil(8);
    let mut out = vec![0u8; stride * rows];
    let mut bits = Bits { data, pos: 0 };
    let mut reference: Vec<usize> = Vec::new();
    let mut valid = None;
    let mut damage = None;
    let mut rows_end_with_eol = false;
    let mut row = 0;
    while row < rows && !bits.at_end() {
        if mode.is_group3() {
            let mut found = bits.eol();
            if !found && rows_end_with_eol {
                valid.get_or_insert(row.saturating_sub(1));
                let Some(passed) = bits.skip_to_row(mode) else {
                    damage.get_or_insert_with(|| bad("truncated data").with_kind(crate::ErrorKind::Truncated));
                    break;
                };
                row += passed;
                if row >= rows {
                    break;
                }
                found = bits.eol();
            }
            rows_end_with_eol |= found;
            while mode == Mode::Group3OneD && found {
                found = bits.eol();
            }
        }
        let changes = match mode {
            Mode::Group4 => row_2d(&mut bits, width, &reference),
            Mode::ModifiedHuffman => {
                bits.align();
                row_1d(&mut bits, width)
            }
            Mode::Group3TwoD if bits.bit() != Some(1) => row_2d(&mut bits, width, &reference),
            Mode::Group3OneD | Mode::Group3TwoD => row_1d(&mut bits, width),
        };
        match changes {
            Ok(changes) => {
                paint(&changes, width, &mut out[row * stride..(row + 1) * stride]);
                reference = changes;
            }
            Err(error) => {
                valid.get_or_insert(row);
                damage.get_or_insert(error);
                match bits.skip_to_row(mode) {
                    Some(passed) => row += passed,
                    None => break,
                }
            }
        }
        row += 1;
    }
    (out, valid.unwrap_or(row).min(rows), damage)
}

struct BitWriter {
    out: Vec<u8>,
    used: u8,
}

impl BitWriter {
    fn bit(&mut self, one: bool) {
        if self.used == 0 {
            self.out.push(0);
        }
        if one && let Some(last) = self.out.last_mut() {
            *last |= 0x80 >> self.used;
        }
        self.used = (self.used + 1) % 8;
    }

    fn code(&mut self, bits: &str) {
        for c in bits.bytes() {
            self.bit(c == b'1');
        }
    }

    /// A run of `length` pixels: make-up codes for the multiples of 64, then the terminating code.
    fn run(&mut self, black: bool, mut length: usize) {
        let table = if black { BLACK } else { WHITE };
        let find = |n: usize| {
            table
                .iter()
                .chain(EXTENDED)
                .find(|(run, _)| usize::from(*run) == n)
                .map(|(_, bits)| *bits)
        };
        while length >= 2560 {
            if let Some(bits) = find(2560) {
                self.code(bits);
            }
            length -= 2560;
        }
        if length >= 64 {
            let makeup = length / 64 * 64;
            if let Some(bits) = find(makeup) {
                self.code(bits);
            }
            length -= makeup;
        }
        if let Some(bits) = find(length) {
            self.code(bits);
        }
    }
}

/// Positions where the colour changes along a packed row (1 = black), starting from white.
fn row_changes(row: &[u8], width: usize) -> Vec<usize> {
    let mut changes = Vec::new();
    let mut black = false;
    for x in 0..width {
        let pixel = row[x >> 3] >> (7 - (x & 7)) & 1 == 1;
        if pixel != black {
            changes.push(x);
            black = pixel;
        }
    }
    changes
}

fn encode_row_2d(w: &mut BitWriter, coding: &[usize], reference: &[usize], width: usize) {
    let at = |changes: &[usize], i: usize| changes.get(i).copied().unwrap_or(width);
    let mut a0: isize = -1;
    let mut ci = 0usize;
    while a0 < width as isize {
        let a1 = at(coding, ci);
        let mut j = ci % 2;
        while j < reference.len() && (reference[j] as isize) <= a0 {
            j += 2;
        }
        let (b1, b2) = (at(reference, j), at(reference, j + 1));
        if b2 < a1 {
            w.code("0001");
            a0 = b2 as isize;
            continue;
        }
        let diff = a1 as isize - b1 as isize;
        if diff.abs() <= 3 {
            w.code(match diff {
                0 => "1",
                1 => "011",
                2 => "000011",
                3 => "0000011",
                -1 => "010",
                -2 => "000010",
                _ => "0000010",
            });
            a0 = a1 as isize;
            ci += 1;
        } else {
            let a2 = at(coding, ci + 1);
            w.code("001");
            w.run(ci % 2 == 1, a1 - a0.max(0) as usize);
            w.run(ci.is_multiple_of(2), a2 - a1);
            a0 = a2 as isize;
            ci += 2;
        }
    }
}

/// Group 4 data for packed rows of `width` bits (1 = black, each row on a byte), ended by EOFB; the first row is coded
/// against an all-white reference line.
pub(super) fn encode_g4(data: &[u8], width: usize, rows: usize) -> Vec<u8> {
    let stride = width.div_ceil(8);
    let mut w = BitWriter {
        out: Vec::new(),
        used: 0,
    };
    let mut reference: Vec<usize> = Vec::new();
    for row in data.chunks_exact(stride).take(rows) {
        let coding = row_changes(row, width);
        encode_row_2d(&mut w, &coding, &reference, width);
        reference = coding;
    }
    w.code("000000000001000000000001");
    w.out
}
