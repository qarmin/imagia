//! Parsed EXIF: typed values from hand-built TIFF structures in both byte orders.
#![allow(clippy::unwrap_used)]
use imgalifier::{Exif, ExifValue, Ifd};

struct Builder {
    little: bool,
    buf: Vec<u8>,
}

type Entry = (u16, u16, u32, Vec<u8>);

impl Builder {
    fn new(little: bool) -> Self {
        let mut buf = if little { b"II*\0".to_vec() } else { b"MM\0*".to_vec() };
        buf.extend_from_slice(&[0; 4]);
        Self { little, buf }
    }

    fn u16(&self, v: u16) -> [u8; 2] {
        if self.little { v.to_le_bytes() } else { v.to_be_bytes() }
    }

    fn u32(&self, v: u32) -> [u8; 4] {
        if self.little { v.to_le_bytes() } else { v.to_be_bytes() }
    }

    fn rational(&self, n: u32, d: u32) -> Vec<u8> {
        [self.u32(n), self.u32(d)].concat()
    }

    fn ascii(text: &str) -> Entry {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        (0, 2, bytes.len() as u32, bytes)
    }

    fn short(&self, v: u16) -> Entry {
        (0, 3, 1, self.u16(v).to_vec())
    }

    /// Appends an IFD and returns its offset; values over four bytes follow it, `entries` carry `(tag, type, count, bytes)`.
    fn ifd(&mut self, entries: &[Entry], next: u32) -> u32 {
        let start = self.buf.len() as u32;
        let mut data_at = start + 2 + 12 * entries.len() as u32 + 4;
        let mut table = self.u16(entries.len() as u16).to_vec();
        let mut data = Vec::new();
        for (tag, kind, count, bytes) in entries {
            table.extend_from_slice(&self.u16(*tag));
            table.extend_from_slice(&self.u16(*kind));
            table.extend_from_slice(&self.u32(*count));
            if bytes.len() <= 4 {
                let mut field = bytes.clone();
                field.resize(4, 0);
                table.extend_from_slice(&field);
            } else {
                table.extend_from_slice(&self.u32(data_at));
                data.extend_from_slice(bytes);
                data_at += bytes.len() as u32;
            }
        }
        table.extend_from_slice(&self.u32(next));
        self.buf.extend_from_slice(&table);
        self.buf.extend_from_slice(&data);
        start
    }

    fn finish(mut self, first: u32) -> Vec<u8> {
        let offset = self.u32(first);
        self.buf[4..8].copy_from_slice(&offset);
        self.buf
    }
}

fn sample(little: bool) -> Vec<u8> {
    let mut b = Builder::new(little);
    let exposure = (0x829A, 5, 1, b.rational(1, 250));
    let iso = {
        let mut e = b.short(200);
        e.0 = 0x8827;
        e
    };
    let mut taken = Builder::ascii("2024:05:06 07:08:09");
    taken.0 = 0x9003;
    let exif_ifd = b.ifd(&[exposure, iso, taken], 0);
    let mut lat_ref = Builder::ascii("S");
    lat_ref.0 = 1;
    let lat = (
        2,
        5,
        3,
        [b.rational(52, 1), b.rational(30, 1), b.rational(0, 1)].concat(),
    );
    let mut lon_ref = Builder::ascii("W");
    lon_ref.0 = 3;
    let lon = (
        4,
        5,
        3,
        [b.rational(13, 1), b.rational(15, 1), b.rational(36, 1)].concat(),
    );
    let gps_ifd = b.ifd(&[lat_ref, lat, lon_ref, lon], 0);
    let mut make = Builder::ascii("Acme");
    make.0 = 0x010F;
    let mut model = Builder::ascii("Pixel Maker 3000");
    model.0 = 0x0110;
    let mut orientation = b.short(6);
    orientation.0 = 0x0112;
    let exif_pointer = (0x8769, 4, 1, b.u32(exif_ifd).to_vec());
    let gps_pointer = (0x8825, 4, 1, b.u32(gps_ifd).to_vec());
    let primary = b.ifd(&[make, model, orientation, exif_pointer, gps_pointer], 0);
    b.finish(primary)
}

#[test]
fn both_byte_orders_give_the_same_entries() {
    for little in [true, false] {
        let exif = Exif::parse(&sample(little)).unwrap();
        assert_eq!(exif.make(), Some("Acme"), "little {little}");
        assert_eq!(exif.model(), Some("Pixel Maker 3000"));
        assert_eq!(exif.get(Ifd::Primary, 0x0112), Some(&ExifValue::Short(vec![6])));
        assert_eq!(exif.exposure_time(), Some(1.0 / 250.0));
        assert_eq!(exif.iso(), Some(200));
        assert_eq!(exif.date_time_original(), Some("2024:05:06 07:08:09"));
        let (lat, lon) = exif.gps_position().unwrap();
        assert!((lat + 52.5).abs() < 1e-9 && (lon + 13.26).abs() < 1e-9, "{lat} {lon}");
        assert!(exif.get(Ifd::Exif, 0x8769).is_none());
    }
}

#[test]
fn the_app1_prefix_is_skipped_and_damage_is_not_fatal() {
    let mut prefixed = b"Exif\0\0".to_vec();
    prefixed.extend_from_slice(&sample(true));
    assert_eq!(Exif::parse(&prefixed).unwrap(), Exif::parse(&sample(true)).unwrap());
    Exif::parse(b"not exif").unwrap_err();
    Exif::parse(b"II*\0").unwrap_err();
    let mut loops = sample(true);
    let truncated = loops.len() / 2;
    loops.truncate(truncated);
    let partial = Exif::parse(&loops).unwrap();
    assert!(partial.entries.len() < Exif::parse(&sample(true)).unwrap().entries.len());
    let mut cyclic = Builder::new(true);
    let first = cyclic.buf.len() as u32;
    let entry = (0x0112, 3, 1, vec![1, 0]);
    let ifd = cyclic.ifd(&[entry], first);
    let cyclic = cyclic.finish(ifd);
    assert_eq!(Exif::parse(&cyclic).unwrap().entries.len(), 1);
}

#[test]
fn serialising_and_parsing_again_keeps_every_entry() {
    let original = Exif::parse(&sample(false)).unwrap();
    let bytes = original.to_bytes();
    assert!(bytes.starts_with(b"II*\0"));
    assert_eq!(Exif::parse(&bytes).unwrap(), original);
    let mut extended = original.clone();
    extended.entries.push(imgalifier::ExifEntry {
        ifd: Ifd::Interoperability,
        tag: 1,
        value: ExifValue::Ascii("R98".into()),
    });
    extended.entries.push(imgalifier::ExifEntry {
        ifd: Ifd::Primary,
        tag: 0xC000,
        value: ExifValue::Double(vec![1.5, -2.25]),
    });
    let reparsed = Exif::parse(&extended.to_bytes()).unwrap();
    assert_eq!(
        reparsed.get(Ifd::Interoperability, 1),
        Some(&ExifValue::Ascii("R98".into()))
    );
    assert_eq!(
        reparsed.get(Ifd::Primary, 0xC000),
        Some(&ExifValue::Double(vec![1.5, -2.25]))
    );
    assert_eq!(reparsed.make(), Some("Acme"));
    assert_eq!(Exif::default().to_bytes().len(), 8 + 2 + 4);
    assert!(Exif::parse(&Exif::default().to_bytes()).unwrap().entries.is_empty());
}
