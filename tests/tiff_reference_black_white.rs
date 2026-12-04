//! ReferenceBlackWhite (tag 532) of gray and CMYK images, written by hand.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::{ColorType, Decode};

struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    data: Vec<u8>,
}

fn short(tag: u16, value: u16) -> Entry {
    Entry {
        tag,
        kind: 3,
        count: 1,
        data: value.to_le_bytes().to_vec(),
    }
}

fn long(tag: u16, value: u32) -> Entry {
    Entry {
        tag,
        kind: 4,
        count: 1,
        data: value.to_le_bytes().to_vec(),
    }
}

fn shorts(tag: u16, values: &[u16]) -> Entry {
    Entry {
        tag,
        kind: 3,
        count: values.len() as u32,
        data: values.iter().flat_map(|v| v.to_le_bytes()).collect(),
    }
}

fn reference(values: &[u32]) -> Entry {
    Entry {
        tag: 532,
        kind: 5,
        count: values.len() as u32 / 2,
        data: values.iter().flat_map(|v| v.to_le_bytes()).collect(),
    }
}

fn file(mut entries: Vec<Entry>, strip: &[u8]) -> Vec<u8> {
    entries.push(long(273, 0));
    entries.push(long(279, strip.len() as u32));
    entries.sort_by_key(|e| e.tag);
    let ifd_len = 2 + entries.len() * 12 + 4;
    let strip_at = 8 + ifd_len;
    let mut extra_at = strip_at + strip.len();
    let mut table = Vec::new();
    let mut extra = Vec::new();
    for e in &entries {
        table.extend_from_slice(&e.tag.to_le_bytes());
        table.extend_from_slice(&e.kind.to_le_bytes());
        let count = e.count;
        table.extend_from_slice(&count.to_le_bytes());
        if e.tag == 273 {
            table.extend_from_slice(&(strip_at as u32).to_le_bytes());
        } else if e.data.len() <= 4 {
            let mut inline = e.data.clone();
            inline.resize(4, 0);
            table.extend_from_slice(&inline);
        } else {
            table.extend_from_slice(&(extra_at as u32).to_le_bytes());
            extra.extend_from_slice(&e.data);
            extra_at += e.data.len();
        }
    }
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(strip);
    out.extend_from_slice(&extra);
    out
}

fn gray_entries(width: u32, refs: Option<&[u32]>) -> Vec<Entry> {
    let mut e = vec![
        long(256, width),
        long(257, 1),
        short(258, 8),
        short(259, 1),
        short(262, 1),
        short(277, 1),
        long(278, 1),
    ];
    if let Some(r) = refs {
        e.push(reference(r));
    }
    e
}

fn cmyk_entries(refs: Option<&[u32]>) -> Vec<Entry> {
    let mut e = vec![
        long(256, 1),
        long(257, 1),
        shorts(258, &[8, 8, 8, 8]),
        short(259, 1),
        short(262, 5),
        short(277, 4),
        long(278, 1),
    ];
    if let Some(r) = refs {
        e.push(reference(r));
    }
    e
}

#[test]
fn gray_reference_range_is_stretched() {
    let strip = [0, 16, 125, 235, 255];
    let img = Decode::new(&file(gray_entries(5, Some(&[16, 1, 235, 1])), &strip))
        .run()
        .unwrap();
    assert_eq!(img.color(), ColorType::Gray);
    assert_eq!(img.as_u8().unwrap(), &[0, 0, 127, 255, 255][..]);
}

#[test]
fn default_reference_changes_nothing() {
    let strip = [0, 16, 125, 235, 255];
    let img = Decode::new(&file(gray_entries(5, Some(&[0, 1, 255, 1])), &strip))
        .run()
        .unwrap();
    assert_eq!(img.as_u8().unwrap(), &strip[..]);
    let img = Decode::new(&file(gray_entries(5, None), &strip)).run().unwrap();
    assert_eq!(img.as_u8().unwrap(), &strip[..]);
}

#[test]
fn cmyk_reference_range_is_stretched() {
    let plain = Decode::new(&file(cmyk_entries(None), &[0, 0, 0, 0])).run().unwrap();
    assert_eq!(plain.as_u8().unwrap(), &[255, 255, 255][..]);
    // Cyan 128 with range 0..255 stays, with a 0..128 range it becomes full ink
    let strip = [128, 0, 0, 0];
    let neutral = Decode::new(&file(
        cmyk_entries(Some(&[0, 1, 255, 1, 0, 1, 255, 1, 0, 1, 255, 1, 0, 1, 255, 1])),
        &strip,
    ))
    .run()
    .unwrap();
    assert_eq!(neutral.as_u8().unwrap(), &[127, 255, 255][..]);
    let stretched = Decode::new(&file(
        cmyk_entries(Some(&[0, 1, 128, 1, 0, 1, 255, 1, 0, 1, 255, 1, 0, 1, 255, 1])),
        &strip,
    ))
    .run()
    .unwrap();
    assert_eq!(stretched.as_u8().unwrap(), &[0, 255, 255][..]);
}
