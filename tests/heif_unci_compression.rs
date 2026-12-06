//! Generically compressed uncompressed-HEIF (`unci`) items: deflate, zlib and brotli, with and without per-unit
//! tables (`icef`, and the older `icbr` draft box), plus the error paths. Compressed streams are hand-written
//! (stored blocks) so no compressor is needed.

#![cfg(feature = "unci-compression")]

#[path = "heif_common/mod.rs"]
mod common;

use common::{ItemSpec, build, bx, full};
use imgalifier::codecs::heif::{CodecBackend, Decoder, Error, FourCc, Limits, Result, RgbaImage, YuvImage};

struct NoCodec;

impl CodecBackend for NoCodec {
    fn handles(&self, _item_type: FourCc) -> bool {
        false
    }

    fn decode(&self, _config: &[u8], _payload: &[u8]) -> Result<YuvImage> {
        Err(Error::Unsupported("no codec"))
    }
}

const WIDTH: u32 = 4;
const HEIGHT: u32 = 2;

/// Pixel-interleaved 8-bit RGB: pixel i is (10 i, 10 i + 1, 10 i + 2).
fn raw_pixels() -> Vec<u8> {
    (0..WIDTH * HEIGHT)
        .flat_map(|i| [10 * i, 10 * i + 1, 10 * i + 2])
        .map(|v| v as u8)
        .collect()
}

fn expected_rgba() -> Vec<u8> {
    (0..WIDTH * HEIGHT)
        .flat_map(|i| [10 * i, 10 * i + 1, 10 * i + 2, 255])
        .map(|v| v as u8)
        .collect()
}

fn stored_deflate(data: &[u8]) -> Vec<u8> {
    let len = data.len() as u16;
    let mut v = vec![0x01];
    v.extend_from_slice(&len.to_le_bytes());
    v.extend_from_slice(&(!len).to_le_bytes());
    v.extend_from_slice(data);
    v
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn stored_zlib(data: &[u8]) -> Vec<u8> {
    let mut v = vec![0x78, 0x01];
    v.extend(stored_deflate(data));
    v.extend_from_slice(&adler32(data).to_be_bytes());
    v
}

/// Brotli stream with one uncompressed meta-block followed by the empty last meta-block.
fn stored_brotli(data: &[u8]) -> Vec<u8> {
    let m = (data.len() - 1) as u32;
    let mut v = vec![
        ((m & 0xF) << 4) as u8,
        ((m >> 4) & 0xFF) as u8,
        (((m >> 12) & 0xF) | 0x10) as u8,
    ];
    v.extend_from_slice(data);
    v.push(0x03);
    v
}

fn ispe() -> Vec<u8> {
    let mut body = WIDTH.to_be_bytes().to_vec();
    body.extend_from_slice(&HEIGHT.to_be_bytes());
    full(*b"ispe", 0, &body)
}

fn cmpd() -> Vec<u8> {
    let mut body = 3u32.to_be_bytes().to_vec();
    for kind in [4u16, 5, 6] {
        body.extend_from_slice(&kind.to_be_bytes());
    }
    bx(*b"cmpd", &body)
}

fn unc_c() -> Vec<u8> {
    let mut body = vec![0, 0, 0, 0]; // version and flags
    body.extend_from_slice(&0u32.to_be_bytes()); // profile
    body.extend_from_slice(&3u32.to_be_bytes());
    for index in 0u16..3 {
        body.extend_from_slice(&index.to_be_bytes());
        body.extend_from_slice(&[7, 0, 0]); // 8 bits, unsigned integer, no alignment
    }
    body.extend_from_slice(&[0, 1, 0, 0]); // no subsampling, pixel interleave, no blocks, no flags
    body.extend_from_slice(&[0; 12]); // pixel size, row alignment, tile alignment
    body.extend_from_slice(&[0; 8]); // one tile
    bx(*b"uncC", &body)
}

fn cmp_c(kind: [u8; 4]) -> Vec<u8> {
    let mut body = vec![0, 0, 0, 0];
    body.extend_from_slice(&kind);
    body.push(0);
    bx(*b"cmpC", &body)
}

/// `icef` with 2-byte offsets and 2-byte sizes, or implied offsets when `offsets` is `None`.
fn icef(units: &[(u16, u16)], explicit_offsets: bool) -> Vec<u8> {
    let codes = if explicit_offsets { 0b0010_0100 } else { 0b0000_0100 };
    let mut body = vec![0, 0, 0, 0, codes];
    body.extend_from_slice(&(units.len() as u32).to_be_bytes());
    for &(offset, size) in units {
        if explicit_offsets {
            body.extend_from_slice(&offset.to_be_bytes());
        }
        body.extend_from_slice(&size.to_be_bytes());
    }
    bx(*b"icef", &body)
}

fn icbr(units: &[(u32, u32)]) -> Vec<u8> {
    let mut body = vec![0, 0, 0, 0];
    body.extend_from_slice(&(units.len() as u32).to_be_bytes());
    for &(offset, size) in units {
        body.extend_from_slice(&offset.to_be_bytes());
        body.extend_from_slice(&size.to_be_bytes());
    }
    bx(*b"icbr", &body)
}

/// A container holding one `unci` item whose payload is `payload`; `extra` are properties after ispe, cmpd, uncC.
fn file(payload: Vec<u8>, extra: Vec<Vec<u8>>) -> Vec<u8> {
    let mut props = vec![ispe(), cmpd(), unc_c()];
    props.extend(extra);
    let assoc: Vec<u8> = (1..=props.len() as u8).collect();
    build(
        &[ItemSpec {
            id: 1,
            kind: b"unci",
            payload,
            props: assoc,
        }],
        &props,
        &[],
        1,
    )
}

fn decode_with(data: &[u8], limits: Limits) -> Result<RgbaImage> {
    Decoder::new(data, NoCodec, limits)?.decode_primary()
}

fn decode(data: &[u8]) -> Result<RgbaImage> {
    decode_with(data, Limits::default())
}

fn assert_picture(img: &RgbaImage) {
    assert_eq!((img.width, img.height), (WIDTH, HEIGHT));
    assert_eq!(img.data, expected_rgba());
}

#[test]
fn uncompressed_reference_decodes() {
    assert_picture(&decode(&file(raw_pixels(), vec![])).unwrap());
}

#[test]
fn whole_item_deflate_zlib_and_brotli() {
    let raw = raw_pixels();
    assert_picture(&decode(&file(stored_deflate(&raw), vec![cmp_c(*b"defl")])).unwrap());
    assert_picture(&decode(&file(stored_zlib(&raw), vec![cmp_c(*b"zlib")])).unwrap());
    assert_picture(&decode(&file(stored_brotli(&raw), vec![cmp_c(*b"brot")])).unwrap());
}

#[test]
fn concatenated_streams_without_a_unit_table_are_joined() {
    let raw = raw_pixels();
    let (first, second) = raw.split_at(12);
    let zlib: Vec<u8> = [stored_zlib(first), stored_zlib(second)].concat();
    assert_picture(&decode(&file(zlib, vec![cmp_c(*b"zlib")])).unwrap());
}

#[test]
fn icef_units_with_explicit_offsets() {
    let raw = raw_pixels();
    let rows: Vec<Vec<u8>> = raw.chunks(12).map(stored_zlib).collect();
    let (a, b) = (rows[0].len() as u16, rows[1].len() as u16);
    // stored out of order with a gap in between: only the table decides what is decompressed
    let mut payload = rows[1].clone();
    payload.extend_from_slice(&[0xEE; 3]);
    payload.extend_from_slice(&rows[0]);
    let table = icef(&[(b + 3, a), (0, b)], true);
    let img = decode(&file(payload, vec![cmp_c(*b"zlib"), table])).unwrap();
    // stored as row 1, gap, row 0 but listed as row 0, row 1: the table order is the picture order
    assert_picture(&img);
}

#[test]
fn icef_units_with_implied_offsets() {
    let raw = raw_pixels();
    let rows: Vec<Vec<u8>> = raw.chunks(12).map(stored_deflate).collect();
    let sizes: Vec<(u16, u16)> = rows.iter().map(|r| (0, r.len() as u16)).collect();
    let img = decode(&file(rows.concat(), vec![cmp_c(*b"defl"), icef(&sizes, false)])).unwrap();
    assert_picture(&img);
}

#[test]
fn empty_unit_tables_mean_one_unit_for_the_whole_item() {
    let payload = stored_zlib(&raw_pixels());
    assert_picture(&decode(&file(payload.clone(), vec![cmp_c(*b"zlib"), icbr(&[])])).unwrap());
    assert_picture(&decode(&file(payload, vec![cmp_c(*b"zlib"), icef(&[], false)])).unwrap());
}

#[test]
fn legacy_icbr_offsets_may_be_item_relative() {
    let raw = raw_pixels();
    let rows: Vec<Vec<u8>> = raw.chunks(12).map(stored_deflate).collect();
    let units = [(0, rows[0].len() as u32), (rows[0].len() as u32, rows[1].len() as u32)];
    let img = decode(&file(rows.concat(), vec![cmp_c(*b"defl"), icbr(&units)])).unwrap();
    assert_picture(&img);
}

#[test]
fn units_outside_the_item_are_rejected() {
    let payload = stored_zlib(&raw_pixels());
    let table = icef(&[(0, payload.len() as u16 + 50)], true);
    decode(&file(payload, vec![cmp_c(*b"zlib"), table])).expect_err("must fail");
}

#[test]
fn too_little_decompressed_data_is_rejected() {
    let raw = raw_pixels();
    decode(&file(stored_zlib(&raw[..10]), vec![cmp_c(*b"zlib")])).expect_err("must fail");
}

#[test]
fn corrupt_streams_and_unknown_compression_are_errors() {
    let mut zlib = stored_zlib(&raw_pixels());
    let last = zlib.len() - 1;
    zlib[last] ^= 0xFF; // adler32
    decode(&file(zlib, vec![cmp_c(*b"zlib")])).expect_err("must fail");
    decode(&file(vec![1, 2, 3], vec![cmp_c(*b"defl")])).expect_err("must fail");
    decode(&file(vec![1, 2, 3], vec![cmp_c(*b"brot")])).expect_err("must fail");
    decode(&file(raw_pixels(), vec![cmp_c(*b"zstd")])).expect_err("must fail");
}

#[test]
fn decompressed_size_is_limited() {
    let limits = Limits {
        max_item_bytes: 8,
        ..Limits::default()
    };
    let err = decode_with(&file(stored_zlib(&raw_pixels()), vec![cmp_c(*b"zlib")]), limits).unwrap_err();
    assert!(matches!(err, Error::LimitExceeded(_)), "{err:?}");
}
