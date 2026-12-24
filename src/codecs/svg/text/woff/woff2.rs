//! WOFF2: all tables in one Brotli stream, `glyf`, `loca` and `hmtx` in a form of their own.

use std::io::Read;

use super::{MAX_TABLES, SFNT_ENTRY, SFNT_HEADER, Table, Tag, align, be16, be32_len};
use crate::prelude::*;

const HEADER: usize = 48;
const COLLECTION: &[u8] = b"ttcf";
const GLYF: Tag = *b"glyf";
const LOCA: Tag = *b"loca";
const HMTX: Tag = *b"hmtx";
const HEAD: Tag = *b"head";
const HHEA: Tag = *b"hhea";
const MAXP: Tag = *b"maxp";

/// The tags that the directory names by number (section 4.1).
const KNOWN_TAGS: [&Tag; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm", b"glyf", b"loca",
    b"prep", b"CFF ", b"VORG", b"EBDT", b"EBLC", b"gasp", b"hdmx", b"kern", b"LTSH", b"PCLT", b"VDMX", b"vhea",
    b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC", b"JSTF", b"MATH", b"CBDT", b"CBLC", b"COLR", b"CPAL",
    b"SVG ", b"sbix", b"acnt", b"avar", b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar",
    b"gvar", b"hsty", b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat",
    b"Gloc", b"Feat", b"Sill",
];
/// The number in the directory that stands for a tag spelled out.
const OTHER_TAG: u8 = 63;
const GLYF_UNTRANSFORMED: u8 = 3;

/// A big-endian reader; every method gives `None` past the end.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(len)?;
        self.0 = tail;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn u16(&mut self) -> Option<u16> {
        be16(self.take(2)?, 0)
    }

    fn len32(&mut self) -> Option<usize> {
        be32_len(self.take(4)?, 0)
    }

    /// `UIntBase128`: seven bits a byte, no leading zeros.
    fn base128(&mut self) -> Option<usize> {
        const MAX_BYTES: usize = 5;
        let mut value = 0u32;
        for i in 0..MAX_BYTES {
            let byte = self.u8()?;
            if i == 0 && byte == 0x80 || value.leading_zeros() < 7 {
                return None;
            }
            value = value << 7 | u32::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return usize::try_from(value).ok();
            }
        }
        None
    }

    /// `255UInt16`: one byte up to 252, two up to 761, otherwise three.
    fn short(&mut self) -> Option<u16> {
        const LOWEST: u16 = 253;
        Some(match self.u8()? {
            253 => self.u16()?,
            254 => u16::from(self.u8()?) + 2 * LOWEST,
            255 => u16::from(self.u8()?) + LOWEST,
            value => u16::from(value),
        })
    }
}

struct Entry {
    tag: Tag,
    transformed: bool,
    data: core::ops::Range<usize>,
}

/// The sfnt file of `woff2`, the first font of a collection; `None` when it is damaged or larger than `limit`.
pub(super) fn unpack(woff2: &[u8], limit: usize) -> Option<Vec<u8>> {
    let count = usize::from(be16(woff2, 12)?);
    let packed_len = be32_len(woff2, 20)?;
    let mut flavor = woff2.get(4..8)?;
    let mut rest = Reader(woff2.get(HEADER..)?);
    let mut entries = Vec::with_capacity(count.min(MAX_TABLES));
    let mut end = 0usize;
    for _ in 0..count {
        let entry = directory_entry(&mut rest, end)?;
        end = entry.data.end;
        entries.push(entry);
    }
    if flavor == COLLECTION {
        let _version = rest.take(4)?;
        let mut first = None;
        for _ in 0..rest.short()? {
            let tables = rest.short()?;
            let font_flavor = rest.take(4)?;
            let picked: Vec<usize> = (0..tables)
                .map(|_| rest.short().map(usize::from))
                .collect::<Option<_>>()?;
            first.get_or_insert((font_flavor, picked));
        }
        let (font_flavor, picked) = first?;
        flavor = font_flavor;
        let mut shared: Vec<Option<Entry>> = entries.into_iter().map(Some).collect();
        entries = picked
            .into_iter()
            .map(|i| shared.get_mut(i)?.take())
            .collect::<Option<_>>()?;
    }
    if entries.len() > MAX_TABLES || end > limit {
        return None;
    }
    let data = inflate(rest.take(packed_len)?, end)?;
    let body = |tag: Tag| {
        let entry = entries.iter().find(|e| e.tag == tag)?;
        Some((entry, data.get(entry.data.clone())?))
    };
    let mut outlines = match body(GLYF) {
        Some((entry, glyf)) if entry.transformed => Some(Outlines::rebuild(glyf, limit)?),
        _ => None,
    };
    let mut tables = Vec::with_capacity(entries.len());
    let mut total = SFNT_HEADER + entries.len() * SFNT_ENTRY;
    for entry in &entries {
        let stored = data.get(entry.data.clone())?;
        let bytes = match (entry.tag, &mut outlines) {
            (GLYF, Some(outlines)) => core::mem::take(&mut outlines.glyf),
            (LOCA, Some(outlines)) => core::mem::take(&mut outlines.loca),
            (HEAD, Some(_)) => with_long_offsets(stored)?,
            (HMTX, outlines) if entry.transformed => {
                let metrics = be16(body(HHEA)?.1, 34)?;
                let glyphs = be16(body(MAXP)?.1, 4)?;
                rebuild_hmtx(
                    stored,
                    usize::from(metrics),
                    usize::from(glyphs),
                    &outlines.as_ref()?.left,
                )?
            }
            _ if entry.transformed => return None,
            _ => stored.to_vec(),
        };
        total += align(bytes.len());
        if total > limit {
            return None;
        }
        tables.push(Table {
            tag: entry.tag,
            checksum: checksum(&bytes),
            body: bytes,
        });
    }
    tables.sort_by_key(|table| table.tag);
    Some(super::sfnt(flavor, &tables))
}

/// One entry of the table directory, whose data starts at `start` of the unpacked stream.
fn directory_entry(directory: &mut Reader, start: usize) -> Option<Entry> {
    let flags = directory.u8()?;
    let tag = match flags & OTHER_TAG {
        OTHER_TAG => directory.take(4)?.try_into().ok()?,
        known => **KNOWN_TAGS.get(usize::from(known))?,
    };
    let version = flags >> 6;
    let transformed = match (tag, version) {
        (GLYF | LOCA, 0) | (HMTX, 1) => true,
        (GLYF | LOCA, GLYF_UNTRANSFORMED) | (_, 0) => false,
        _ => return None,
    };
    let original = directory.base128()?;
    let stored = if transformed { directory.base128()? } else { original };
    if tag == LOCA && transformed && stored != 0 {
        return None;
    }
    Some(Entry {
        tag,
        transformed,
        data: start..start.checked_add(stored)?,
    })
}

/// Unpacks a Brotli stream that has to give exactly `len` bytes.
fn inflate(packed: &[u8], len: usize) -> Option<Vec<u8>> {
    const BUFFER: usize = 1 << 12;
    let mut out = Vec::new();
    let stream = brotli_decompressor::Decompressor::new(packed, BUFFER);
    std::io::Read::take(stream, len as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() == len).then_some(out)
}

fn checksum(table: &[u8]) -> u32 {
    table
        .chunks(4)
        .map(|word| {
            word.iter()
                .enumerate()
                .map(|(i, &b)| u32::from(b) << (24 - 8 * i))
                .sum::<u32>()
        })
        .fold(0, u32::wrapping_add)
}

/// The `head` table saying that `loca` holds 32-bit offsets, as [`Outlines::rebuild`] writes them.
fn with_long_offsets(head: &[u8]) -> Option<Vec<u8>> {
    const INDEX_TO_LOC_FORMAT: usize = 50;
    let mut head = head.to_vec();
    head.get_mut(INDEX_TO_LOC_FORMAT..INDEX_TO_LOC_FORMAT + 2)?
        .copy_from_slice(&1u16.to_be_bytes());
    Some(head)
}

/// `hmtx` with the side bearings the transform left out: those that are the left edge of the glyph (section 5.4).
fn rebuild_hmtx(stored: &[u8], metrics: usize, glyphs: usize, left: &[i16]) -> Option<Vec<u8>> {
    const NO_PROPORTIONAL: u8 = 1;
    const NO_MONOSPACE: u8 = 2;
    if metrics == 0 || metrics > glyphs || left.len() != glyphs {
        return None;
    }
    let mut stored = Reader(stored);
    let flags = stored.u8()?;
    let mut advances = Reader(stored.take(metrics * 2)?);
    let mut out = Vec::with_capacity(metrics * 4 + (glyphs - metrics) * 2);
    for (glyph, &left) in left.iter().enumerate() {
        let proportional = glyph < metrics;
        if proportional {
            out.extend_from_slice(advances.take(2)?);
        }
        let omitted = flags & if proportional { NO_PROPORTIONAL } else { NO_MONOSPACE } != 0;
        let bearing = if omitted {
            left.to_be_bytes()
        } else {
            stored.take(2)?.try_into().ok()?
        };
        out.extend_from_slice(&bearing);
    }
    Some(out)
}

/// Rebuilt `glyf` and `loca` (32-bit offsets) tables, and the left edge of every glyph.
struct Outlines {
    glyf: Vec<u8>,
    loca: Vec<u8>,
    left: Vec<i16>,
}

/// The parts of a transformed `glyf` table (section 5.1).
struct Streams<'a> {
    contours: Reader<'a>,
    points: Reader<'a>,
    flags: Reader<'a>,
    glyphs: Reader<'a>,
    composites: Reader<'a>,
    boxes: Reader<'a>,
    instructions: Reader<'a>,
}

impl Outlines {
    fn rebuild(table: &[u8], limit: usize) -> Option<Self> {
        const COMPOSITE: u16 = u16::MAX;
        const HAS_OVERLAP_BITMAP: u16 = 1;
        let mut table = Reader(table);
        let _reserved = table.u16()?;
        let options = table.u16()?;
        let count = usize::from(table.u16()?);
        let _index_format = table.u16()?;
        let mut lengths = [0; 7];
        for length in &mut lengths {
            *length = table.len32()?;
        }
        let mut stream = |i: usize| table.take(lengths[i]).map(Reader);
        let mut streams = Streams {
            contours: stream(0)?,
            points: stream(1)?,
            flags: stream(2)?,
            glyphs: stream(3)?,
            composites: stream(4)?,
            boxes: stream(5)?,
            instructions: stream(6)?,
        };
        let has_box = streams.boxes.take(count.div_ceil(32) * 4)?;
        let overlaps = if options & HAS_OVERLAP_BITMAP == 0 {
            &[]
        } else {
            table.take(count.div_ceil(8))?
        };
        let bit = |map: &[u8], i: usize| map.get(i / 8).is_some_and(|byte| byte >> (7 - i % 8) & 1 == 1);

        let mut out = Self {
            glyf: Vec::new(),
            loca: Vec::with_capacity((count + 1) * 4),
            left: Vec::with_capacity(count),
        };
        for glyph in 0..count {
            out.loca.extend_from_slice(&(out.glyf.len() as u32).to_be_bytes());
            let start = out.glyf.len();
            let contours = streams.contours.u16()?;
            let stored_box: Option<[u8; 8]> = if bit(has_box, glyph) {
                Some(streams.boxes.take(8)?.try_into().ok()?)
            } else {
                None
            };
            match (contours, stored_box) {
                (0, None) => {}
                (0, Some(_)) | (COMPOSITE, None) => return None,
                (COMPOSITE, Some(edges)) => {
                    out.glyf.extend_from_slice(&COMPOSITE.to_be_bytes());
                    out.glyf.extend_from_slice(&edges);
                    streams.composite_glyph(&mut out.glyf)?;
                }
                (contours, edges) if i16::try_from(contours).is_ok() => {
                    streams.simple_glyph(contours, edges, bit(overlaps, glyph), &mut out.glyf)?;
                }
                _ => return None,
            }
            out.left.push(be16(&out.glyf, start + 2).map_or(0, u16::cast_signed));
            out.glyf.resize(align(out.glyf.len()), 0);
            if out.glyf.len() > limit {
                return None;
            }
        }
        out.loca.extend_from_slice(&(out.glyf.len() as u32).to_be_bytes());
        Some(out)
    }
}

impl Streams<'_> {
    /// The components as they are, followed by the instructions from their own stream.
    fn composite_glyph(&mut self, out: &mut Vec<u8>) -> Option<()> {
        const WORD_ARGUMENTS: u16 = 1;
        const SCALE: u16 = 1 << 3;
        const MORE_COMPONENTS: u16 = 1 << 5;
        const TWO_SCALES: u16 = 1 << 6;
        const MATRIX: u16 = 1 << 7;
        const INSTRUCTIONS: u16 = 1 << 8;
        let mut has_instructions = false;
        loop {
            let flags = self.composites.u16()?;
            let arguments = if flags & WORD_ARGUMENTS == 0 { 2 } else { 4 };
            let scales = match flags {
                f if f & SCALE != 0 => 2,
                f if f & TWO_SCALES != 0 => 4,
                f if f & MATRIX != 0 => 8,
                _ => 0,
            };
            out.extend_from_slice(&flags.to_be_bytes());
            out.extend_from_slice(self.composites.take(2 + arguments + scales)?);
            has_instructions |= flags & INSTRUCTIONS != 0;
            if flags & MORE_COMPONENTS == 0 {
                break;
            }
        }
        if has_instructions {
            self.instructions(out)?;
        }
        Some(())
    }

    fn instructions(&mut self, out: &mut Vec<u8>) -> Option<()> {
        let length = self.glyphs.short()?;
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(self.instructions.take(usize::from(length))?);
        Some(())
    }

    /// Writes one flag byte and two 16-bit deltas per point: larger than the short forms of `glyf`, but as valid.
    fn simple_glyph(&mut self, contours: u16, edges: Option<[u8; 8]>, overlap: bool, out: &mut Vec<u8>) -> Option<()> {
        const ON_CURVE: u8 = 1;
        const OVERLAP_SIMPLE: u8 = 1 << 6;
        const OFF_CURVE_BIT: u8 = 1 << 7;
        out.extend_from_slice(&contours.to_be_bytes());
        let edges_at = out.len();
        out.extend_from_slice(&edges.unwrap_or_default());
        let mut count = 0u16;
        for _ in 0..contours {
            count = count.checked_add(self.points.short()?)?;
            out.extend_from_slice(&count.checked_sub(1)?.to_be_bytes());
        }
        let count = usize::from(count);
        let flags = self.flags.take(count)?;
        let deltas: Vec<(i16, i16)> = flags
            .iter()
            .map(|&flag| self.delta(flag & !OFF_CURVE_BIT))
            .collect::<Option<_>>()?;
        self.instructions(out)?;
        out.extend(
            flags
                .iter()
                .map(|flag| if flag & OFF_CURVE_BIT == 0 { ON_CURVE } else { 0 }),
        );
        if overlap && let Some(first) = out.len().checked_sub(count).and_then(|at| out.get_mut(at)) {
            *first |= OVERLAP_SIMPLE;
        }
        out.extend(deltas.iter().flat_map(|d| d.0.to_be_bytes()));
        out.extend(deltas.iter().flat_map(|d| d.1.to_be_bytes()));
        if edges.is_none() {
            let edges = bounds(&deltas).map(i16::to_be_bytes);
            out.get_mut(edges_at..edges_at + 8)?
                .copy_from_slice(edges.as_flattened());
        }
        Some(())
    }

    /// The step to the next point; `flag` tells how its bits are spread over the bytes of the glyph stream (section 5.2).
    fn delta(&mut self, flag: u8) -> Option<(i16, i16)> {
        let signed = |bit: u8, value: u16| {
            let value = value.cast_signed();
            if flag >> bit & 1 == 1 {
                value
            } else {
                value.wrapping_neg()
            }
        };
        let wide = u16::from(flag);
        let mut next = || self.glyphs.u8().map(u16::from);
        Some(match flag {
            0..10 => (0, signed(0, ((wide & 0x0E) << 7) + next()?)),
            10..20 => (signed(0, (((wide - 10) & 0x0E) << 7) + next()?), 0),
            20..84 => {
                let (high, low) = (wide - 20, next()?);
                (
                    signed(0, 1 + (high & 0x30) + (low >> 4)),
                    signed(1, 1 + ((high & 0x0C) << 2) + (low & 0x0F)),
                )
            }
            84..120 => {
                let high = wide - 84;
                let (x, y) = (next()?, next()?);
                (
                    signed(0, 1 + ((high / 12) << 8) + x),
                    signed(1, 1 + (((high % 12) >> 2) << 8) + y),
                )
            }
            120..124 => {
                let (x, middle, y) = (next()?, next()?, next()?);
                (
                    signed(0, (x << 4) + (middle >> 4)),
                    signed(1, ((middle & 0x0F) << 8) + y),
                )
            }
            _ => {
                let (x, y) = ((next()? << 8) + next()?, (next()? << 8) + next()?);
                (signed(0, x), signed(1, y))
            }
        })
    }
}

/// `xMin`, `yMin`, `xMax` and `yMax` of the points the steps lead to.
fn bounds(deltas: &[(i16, i16)]) -> [i16; 4] {
    let mut at = (0i16, 0i16);
    let mut points = deltas.iter().map(|d| {
        at = (at.0.wrapping_add(d.0), at.1.wrapping_add(d.1));
        at
    });
    let Some((x, y)) = points.next() else {
        return [0; 4];
    };
    points.fold([x, y, x, y], |b, (x, y)| {
        [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKED: &[u8] = include_bytes!("../../../../../tests/data/svg_fonts/shapes.woff2");
    const LIMIT: usize = 1 << 20;

    #[test]
    fn numbers_of_variable_length() {
        // the examples of sections 4.1 and 4.2
        let base128 = |bytes: &[u8]| Reader(bytes).base128();
        assert_eq!(base128(&[0x3F]), Some(63));
        assert_eq!(base128(&[0x8F, 0xFF, 0xFF, 0xFF, 0x7F]), Some(u32::MAX as usize));
        for refused in [&[0x80, 1][..], &[0x9F, 0xFF, 0xFF, 0xFF, 0x7F], &[0x81; 6], &[0x81]] {
            assert_eq!(base128(refused), None, "{refused:x?}");
        }
        for (bytes, value) in [
            (&[252][..], 252),
            (&[255, 253], 506),
            (&[254, 0], 506),
            (&[253, 1, 250], 506),
        ] {
            assert_eq!(Reader(bytes).short(), Some(value));
        }
    }

    #[test]
    fn a_cut_font_or_one_above_the_limit_is_refused() {
        let font = unpack(PACKED, LIMIT).unwrap();
        assert!(font.starts_with(b"\0\x01\0\0"));
        assert!(unpack(PACKED, font.len()).is_some());
        assert!(unpack(PACKED, font.len() - 1).is_none());
        let stream_end = HEADER.max(PACKED.len() - TABLE_PADDING);
        assert!((0..stream_end).all(|len| unpack(&PACKED[..len], LIMIT).is_none()));
    }

    /// The end of the file is padded to four bytes.
    const TABLE_PADDING: usize = 4;

    #[test]
    fn damaged_tables_do_not_panic() {
        let entries = usize::from(be16(PACKED, 12).unwrap());
        let mut directory = Reader(&PACKED[HEADER..]);
        let mut glyf = 0..0;
        let mut end = 0;
        for _ in 0..entries {
            let entry = directory_entry(&mut directory, end).unwrap();
            end = entry.data.end;
            if entry.tag == GLYF {
                glyf = entry.data;
            }
        }
        let table = inflate(directory.take(be32_len(PACKED, 20).unwrap()).unwrap(), end).unwrap()[glyf].to_vec();
        assert!(Outlines::rebuild(&table, LIMIT).is_some());
        for at in 0..table.len() {
            for value in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut damaged = table.clone();
                damaged[at] = value;
                let _ = Outlines::rebuild(&damaged, LIMIT);
            }
            assert!(Outlines::rebuild(&table[..at], LIMIT).is_none());
        }
    }
}
