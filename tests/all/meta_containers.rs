//! Metadata edits have to leave the other parts of the container consistent: sizes, flags, offsets and other blocks.
#![cfg(all(
    feature = "metadata",
    feature = "jpeg",
    feature = "png",
    feature = "webp",
    feature = "gif",
    feature = "jxl",
    feature = "heif"
))]

use std::{fmt::Write, path::Path};

use imagia::{
    ColorType, Encode, Image, Metadata, MetadataKinds, decode, edit_exif, edit_xmp, embed_metadata, inspect,
    meta::{Exif, Kind, Xmp},
    metadata, read_exif, read_xmp, strip_metadata,
};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)).unwrap()
}

fn picture() -> Image {
    let data = (0..24 * 16 * 3).map(|i| (i * 13 % 251) as u8).collect();
    Image::from_u8(24, 16, ColorType::Rgb, data).unwrap()
}

fn exif() -> Exif {
    let mut exif = Exif::empty();
    exif.set("Make", "A maker with a long name").unwrap();
    exif.set("Orientation", 6_u16).unwrap();
    exif
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn riff_size(file: &[u8]) -> usize {
    u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize
}

#[test]
fn embedding_exif_into_webp_keeps_the_icc_profile() {
    let file = fixture("tagged.webp");
    let icc = metadata(&file).unwrap().icc;
    assert!(icc.is_some());
    let meta = Metadata {
        exif: Some(exif().into_bytes()),
        ..Metadata::default()
    };
    let out = embed_metadata(&file, &meta).unwrap();
    let back = metadata(&out).unwrap();
    assert_eq!(back.icc, icc);
    assert_eq!(back.exif, meta.exif);
}

#[test]
fn bytes_behind_the_riff_data_are_not_chunks() {
    let mut file = fixture("tagged.webp");
    let end = file.len();
    let tail = b"\x01\x02 appended by some other program";
    file.extend_from_slice(tail);
    let kinds = MetadataKinds::EXIF | MetadataKinds::XMP | MetadataKinds::ORIENTATION;
    assert_eq!(inspect(&file).unwrap(), inspect(&file[..end]).unwrap());
    let stripped = strip_metadata(&file, kinds).unwrap();
    let clean = strip_metadata(&file[..end], kinds).unwrap();
    assert_eq!(stripped.strip_suffix(tail), Some(&clean[..]));
    assert_eq!(riff_size(&stripped), clean.len() - 8);
    let edited = edit_exif(&stripped, |e| e.set("Make", "added again")).unwrap();
    assert!(edited.ends_with(tail));
    assert_eq!(riff_size(&edited), edited.len() - tail.len() - 8);
    let embedded = embed_metadata(&file, &metadata(&file).unwrap()).unwrap();
    assert!(embedded.ends_with(tail));
    assert_eq!(riff_size(&embedded), embedded.len() - tail.len() - 8);
    assert_eq!(decode(&edited).unwrap(), decode(&file).unwrap());
}

/// The picture in a container whose codestream box has the size 0: it runs to the end of the file.
fn open_ended_jxl() -> Vec<u8> {
    let bare = strip_metadata(
        &fixture("tagged.jxl"),
        MetadataKinds::privacy() | MetadataKinds::ORIENTATION,
    )
    .unwrap()
    .into_owned();
    let at = find(&bare, b"jxlc").unwrap() - 4;
    let size = u32::from_be_bytes(bare[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(at + size, bare.len());
    let mut file = bare;
    file[at..at + 4].fill(0);
    file
}

#[test]
fn boxes_go_before_an_open_ended_jxl_codestream() {
    let file = open_ended_jxl();
    let edited = edit_exif(&file, |e| e.set("Make", "someone")).unwrap();
    let edited = edit_xmp(&edited, |x| x.set("dc:title", "a title")).unwrap();
    assert_eq!(read_exif(&edited).unwrap().unwrap().make().as_deref(), Some("someone"));
    assert!(read_xmp(&edited).unwrap().unwrap().get("dc:title").is_some());
    assert_eq!(decode(&edited).unwrap(), decode(&file).unwrap());
}

/// A Brotli stream of uncompressed blocks.
fn brotli_stored(data: &[u8]) -> Vec<u8> {
    let header = (data.len() - 1) as u32;
    let mut out = vec![(header << 4) as u8, (header >> 4) as u8, (header >> 12) as u8 | 1 << 4];
    out.extend_from_slice(data);
    out.push(0x03);
    out
}

fn with_brob(file: &[u8], kind: [u8; 4], content: &[u8]) -> Vec<u8> {
    let packed = brotli_stored(content);
    let mut out = file.to_vec();
    out.extend_from_slice(&((packed.len() + 12) as u32).to_be_bytes());
    out.extend_from_slice(b"brob");
    out.extend_from_slice(&kind);
    out.extend_from_slice(&packed);
    out
}

#[test]
fn compressed_jxl_boxes_are_read_and_replaced() {
    let mut xmp = Xmp::new();
    xmp.set("dc:title", "packed").unwrap();
    let mut exif_box = vec![0; 4];
    exif_box.extend_from_slice(exif().as_bytes());
    let bare = strip_metadata(
        &fixture("tagged.jxl"),
        MetadataKinds::privacy() | MetadataKinds::ORIENTATION,
    )
    .unwrap()
    .into_owned();
    let file = with_brob(&with_brob(&bare, *b"Exif", &exif_box), *b"xml ", xmp.as_bytes());

    assert_eq!(metadata(&file).unwrap().xmp.as_deref(), Some(xmp.as_bytes()));
    assert_eq!(read_xmp(&file).unwrap(), Some(xmp.clone()));
    assert_eq!(read_exif(&file).unwrap(), Some(exif()));

    let edited = edit_exif(&file, |e| e.set("Model", "new model")).unwrap();
    let edited = edit_xmp(&edited, |x| x.set("xmp:CreatorTool", "tool")).unwrap();
    let report = inspect(&edited).unwrap();
    assert_eq!(report.segments_of(Kind::Exif).count(), 1);
    assert_eq!(report.segments_of(Kind::Xmp).count(), 1);
    let block = read_exif(&edited).unwrap().unwrap();
    assert_eq!(block.make(), exif().make());
    assert_eq!(block.model().as_deref(), Some("new model"));
    assert_eq!(read_xmp(&edited).unwrap().unwrap().properties().len(), 2);

    let replaced = embed_metadata(&file, &metadata(&file).unwrap()).unwrap();
    assert_eq!(inspect(&replaced).unwrap().segments.len(), 2);
}

fn png_chunk(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    let mut crc = u32::MAX;
    for &byte in &out[4..] {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { crc >> 1 ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
    out
}

fn raw_profile(name: &str, data: &[u8]) -> Vec<u8> {
    let hex = data.iter().fold(String::new(), |mut hex, b| {
        write!(hex, "{b:02x}").unwrap();
        hex
    });
    format!("Raw profile type {name}\0\n{name}\n{:8}\n{hex}\n", data.len()).into_bytes()
}

#[test]
fn png_metadata_behind_the_pixels_and_in_text_chunks_is_read_and_replaced() {
    let mut xmp = Xmp::new();
    xmp.set("dc:title", "text").unwrap();
    let plain = picture().encode(Encode::Png).unwrap();
    let mut file = plain[..plain.len() - 12].to_vec();
    file.extend(png_chunk(*b"tEXt", &raw_profile("exif", exif().as_bytes())));
    file.extend(png_chunk(*b"tEXt", &raw_profile("xmp", xmp.as_bytes())));
    file.extend(png_chunk(*b"tEXt", b"Comment\0at the end"));
    file.extend_from_slice(&plain[plain.len() - 12..]);

    let meta = metadata(&file).unwrap();
    assert_eq!(meta.exif.as_deref(), Some(exif().as_bytes()));
    assert_eq!(meta.xmp.as_deref(), Some(xmp.as_bytes()));
    assert_eq!(meta.comments, ["at the end"]);
    assert_eq!(read_exif(&file).unwrap(), Some(exif()));
    assert_eq!(read_xmp(&file).unwrap(), Some(xmp));

    let edited = edit_exif(&file, |e| e.set("Artist", "someone else")).unwrap();
    let report = inspect(&edited).unwrap();
    let blocks: Vec<_> = report.segments_of(Kind::Exif).map(|s| s.label).collect();
    assert_eq!(blocks, ["eXIf"]);
    assert_eq!(read_exif(&edited).unwrap().unwrap().make(), exif().make());
    assert_eq!(decode(&edited).unwrap(), picture());
}

fn gif_blocks(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in data.chunks(255) {
        out.push(part.len() as u8);
        out.extend_from_slice(part);
    }
    out.push(0);
    out
}

#[test]
fn gif_metadata_behind_the_xmp_block_is_read() {
    let mut file = picture().encode(Encode::Gif).unwrap();
    file[3..6].copy_from_slice(b"87a");
    let profile: Vec<u8> = (0..700_u32).map(|i| (i % 253) as u8).collect();
    let edited = edit_xmp(&file, |x| x.set("dc:title", "gif")).unwrap().into_owned();
    assert_eq!(&edited[..6], b"GIF89a", "extensions need version 89a");
    let end = edited.len() - 1;
    let mut file = edited[..end].to_vec();
    file.extend_from_slice(b"\x21\xff\x0bICCRGBG1012");
    file.extend(gif_blocks(&profile));
    file.extend_from_slice(b"\x21\xfe");
    file.extend(gif_blocks(b"last words"));
    file.push(0x3B);
    let meta = metadata(&file).unwrap();
    assert!(meta.xmp.is_some());
    assert_eq!(meta.icc, Some(profile));
    assert_eq!(meta.comments, ["last words"]);
}

#[test]
fn replaced_heif_items_leave_nothing_behind_and_an_open_last_box_is_closed() {
    let mut file = fixture("tagged.heic");
    let secret = metadata(&file).unwrap().exif.unwrap();
    let mdat = find(&file, b"mdat").unwrap() - 4;
    let size = u32::from_be_bytes(file[mdat..mdat + 4].try_into().unwrap()) as usize;
    assert_eq!(mdat + size, file.len(), "mdat is the last box");
    file[mdat..mdat + 4].fill(0);
    let meta = Metadata {
        exif: Some(exif().into_bytes()),
        ..Metadata::default()
    };
    let out = embed_metadata(&file, &meta).unwrap();
    assert_eq!(metadata(&out).unwrap().exif, meta.exif);
    assert_eq!(metadata(&out).unwrap().xmp, metadata(&file).unwrap().xmp);
    assert_eq!(find(&out, &secret), None);
    assert_eq!(decode(&out).unwrap(), decode(&file).unwrap());
}

/// Size of the first picture and absolute position of the second one according to the MPF index.
fn mpf_pictures(file: &[u8]) -> (usize, usize) {
    let base = find(file, b"MPF\0").unwrap() + 4;
    let entries = find(&file[base..], &[0xB0, 0x02]).unwrap() + base;
    let field = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let records = base + field(entries + 8);
    (field(records + 4), base + field(records + 16 + 8))
}

#[test]
fn the_multi_picture_index_follows_edits_on_both_sides_of_it() {
    let hdr = imagia::FloatImage::new(16, 16, ColorType::Rgb, vec![2.0; 16 * 16 * 3]).unwrap();
    let plain = imagia::encode_ultra_hdr(&hdr, 90).unwrap();
    let mpf = find(&plain, b"MPF\0").unwrap() - 4;
    let comment = [&[0xFF, 0xFE, 0, 102][..], &[b'x'; 100]].concat();
    let check = |file: &[u8], what: &str| {
        let (first, second) = mpf_pictures(file);
        assert_eq!(first, second, "{what}: the second picture follows the first");
        assert_eq!(file[second..second + 3], [0xFF, 0xD8, 0xFF], "{what}");
    };
    check(&plain, "as written");
    let with_exif = edit_exif(&plain, |e| e.set("Make", "in front of the index")).unwrap();
    check(&with_exif, "exif in front");

    // a comment behind the index, put in by hand together with a matching index
    let behind = mpf + 90;
    let mut file = [&plain[..behind], &comment, &plain[behind..]].concat();
    let base = mpf + 8;
    let records = base + 50;
    for at in [records + 4, records + 16 + 8] {
        let value = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) + comment.len() as u32;
        file[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    check(&file, "comment behind");
    let stripped = strip_metadata(&file, MetadataKinds::COMMENTS).unwrap();
    assert_eq!(&stripped[..], &plain[..]);
}
