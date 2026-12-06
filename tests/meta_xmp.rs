//! XMP packets: reading, setting and removing properties in packets and files.
#![cfg(all(
    feature = "jpeg",
    feature = "png",
    feature = "webp",
    feature = "jxl",
    feature = "gif",
    feature = "metadata"
))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::{Path, PathBuf};
use std::process::Command;

use imgalifier::meta::{Xmp, XmpValue};
use imgalifier::{
    ColorType, Encode, Image, Kind, Metadata, Subsampling, decode, edit_xmp, edit_xmp_file, embed_metadata, inspect,
    read_xmp,
};

const PACKET: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmp:CreatorTool="Editor &amp; Co" photoshop:City="Warsaw">
   <dc:creator><rdf:Seq><rdf:li>Ann</rdf:li><rdf:li>Bob</rdf:li></rdf:Seq></dc:creator>
   <dc:title><rdf:Alt><rdf:li xml:lang="x-default">A &lt;title&gt;</rdf:li></rdf:Alt></dc:title>
   <dc:subject><rdf:Bag><rdf:li>one</rdf:li><rdf:li>two</rdf:li></rdf:Bag></dc:subject>
   <photoshop:Source>plain element</photoshop:Source>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;

fn image() -> Image {
    let data: Vec<u8> = (0..40 * 24 * 3).map(|i| (i * 11 % 251) as u8).collect();
    Image::from_u8(40, 24, ColorType::Rgb, data).unwrap()
}

#[test]
fn properties_are_listed() {
    let xmp = Xmp::parse(PACKET.as_bytes()).unwrap();
    assert_eq!(xmp.get("xmp:CreatorTool"), Some(XmpValue::Simple("Editor & Co".into())));
    assert_eq!(xmp.get("photoshop:City").unwrap().as_text(), Some("Warsaw"));
    assert_eq!(xmp.get("photoshop:Source").unwrap().as_text(), Some("plain element"));
    assert_eq!(
        xmp.get("dc:creator"),
        Some(XmpValue::List(vec!["Ann".into(), "Bob".into()]))
    );
    assert_eq!(xmp.get("dc:title").unwrap().as_text(), Some("A <title>"));
    assert_eq!(
        xmp.get("dc:subject"),
        Some(XmpValue::List(vec!["one".into(), "two".into()]))
    );
    assert_eq!(xmp.properties().len(), 6);
    assert_eq!(xmp.get("dc:nothing"), None);
    Xmp::parse(b"not xml at all").unwrap_err();
}

#[test]
fn properties_are_set_and_removed() {
    let mut xmp = Xmp::parse(PACKET.as_bytes()).unwrap();
    xmp.set("xmp:CreatorTool", "Other <tool>").unwrap();
    xmp.set("photoshop:City", ["Kraków"].as_slice()).unwrap();
    xmp.set("photoshop:Source", "changed").unwrap();
    xmp.set("dc:subject", ["a", "b", "c"].as_slice()).unwrap();
    xmp.set("dc:rights", "(c) me").unwrap();
    xmp.set("Iptc4xmpCore:Location", "Hall").unwrap();
    assert!(xmp.remove("dc:creator"));
    assert!(!xmp.remove("dc:creator"));
    assert!(xmp.remove("dc:title"));
    xmp.set("nonsense:Thing", "x").unwrap_err();
    xmp.set("nocolon", "x").unwrap_err();
    let back = Xmp::parse(xmp.as_bytes()).unwrap();
    assert_eq!(back.get("xmp:CreatorTool").unwrap().as_text(), Some("Other <tool>"));
    assert_eq!(back.get("photoshop:City"), Some(XmpValue::List(vec!["Kraków".into()])));
    assert_eq!(back.get("photoshop:Source").unwrap().as_text(), Some("changed"));
    assert_eq!(
        back.get("dc:subject"),
        Some(XmpValue::List(vec!["a".into(), "b".into(), "c".into()]))
    );
    assert_eq!(back.get("dc:rights").unwrap().as_text(), Some("(c) me"));
    assert_eq!(back.get("Iptc4xmpCore:Location").unwrap().as_text(), Some("Hall"));
    assert!(back.get("dc:creator").is_none() && back.get("dc:title").is_none());
    assert!(!String::from_utf8_lossy(back.as_bytes()).contains("Ann"));
}

#[test]
fn a_new_packet_takes_properties() {
    let mut xmp = Xmp::new();
    assert!(xmp.properties().is_empty());
    xmp.set("dc:creator", ["Me"].as_slice()).unwrap();
    xmp.set("xmp:Rating", "5").unwrap();
    let back = Xmp::parse(xmp.as_bytes()).unwrap();
    assert_eq!(back.get("dc:creator"), Some(XmpValue::List(vec!["Me".into()])));
    assert_eq!(back.get("xmp:Rating").unwrap().as_text(), Some("5"));
}

fn with_xmp(file: &[u8]) -> Vec<u8> {
    let meta = Metadata {
        xmp: Some(PACKET.as_bytes().to_vec()),
        ..Metadata::default()
    };
    embed_metadata(file, &meta).unwrap()
}

fn files() -> Vec<(&'static str, Vec<u8>)> {
    let image = image();
    let jpeg = Encode::Jpeg {
        quality: 90,
        subsampling: Subsampling::S444,
    };
    vec![
        ("jpg", image.encode(jpeg).unwrap()),
        ("png", image.encode(Encode::Png).unwrap()),
        ("webp", with_xmp(&image.encode(Encode::Webp).unwrap())),
        ("jxl", with_xmp(&image.encode(Encode::Jxl).unwrap())),
        ("gif", image.encode(Encode::Gif).unwrap()),
    ]
}

#[test]
fn files_are_edited_without_touching_pixels() {
    for (name, file) in files() {
        let pixels = decode(&file).unwrap();
        let edited = edit_xmp(&file, |xmp| {
            xmp.set("xmp:CreatorTool", "imgalifier")?;
            xmp.set("dc:creator", ["Somebody"].as_slice())
        })
        .unwrap();
        let xmp = read_xmp(&edited).unwrap().unwrap();
        assert_eq!(
            xmp.get("xmp:CreatorTool").unwrap().as_text(),
            Some("imgalifier"),
            "{name}"
        );
        assert_eq!(
            xmp.get("dc:creator"),
            Some(XmpValue::List(vec!["Somebody".into()])),
            "{name}"
        );
        assert_eq!(inspect(&edited).unwrap().segments_of(Kind::Xmp).count(), 1, "{name}");
        assert_eq!(decode(&edited).unwrap(), pixels, "{name}");
        let removed = edit_xmp(&edited, |xmp| {
            assert!(xmp.remove("dc:creator"));
            Ok(())
        })
        .unwrap();
        assert!(
            read_xmp(&removed).unwrap().unwrap().get("dc:creator").is_none(),
            "{name}"
        );
        assert!(
            matches!(edit_xmp(&removed, |_| Ok(())).unwrap(), std::borrow::Cow::Borrowed(_)),
            "{name}"
        );
    }
}

fn test_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test_out/meta_xmp")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn exiftool_reads_and_writes_the_same_packets() {
    if Command::new("exiftool").arg("-ver").output().is_err() {
        eprintln!("exiftool not installed, skipped");
        return;
    }
    let dir = test_dir("exiftool");
    for (name, file) in files() {
        let path = dir.join(format!("a.{name}"));
        std::fs::write(&path, &file).unwrap();
        let status = Command::new("exiftool")
            .args([
                "-q",
                "-m",
                "-overwrite_original",
                "-XMP-dc:Creator=Alice",
                "-XMP-dc:Subject=red",
                "-XMP-dc:Subject=green",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "{name}");
        let xmp = read_xmp(&std::fs::read(&path).unwrap()).unwrap().unwrap();
        assert_eq!(
            xmp.get("dc:creator"),
            Some(XmpValue::List(vec!["Alice".into()])),
            "{name}"
        );
        assert_eq!(
            xmp.get("dc:subject"),
            Some(XmpValue::List(vec!["red".into(), "green".into()])),
            "{name}"
        );

        edit_xmp_file(&path, |xmp| {
            xmp.set("dc:creator", ["Bob", "Carol"].as_slice())?;
            xmp.set("photoshop:City", "Gdańsk")?;
            xmp.remove("dc:subject");
            Ok(())
        })
        .unwrap();
        let out = Command::new("exiftool")
            .args(["-a", "-G1", "-s", "-XMP:all"])
            .arg(&path)
            .output()
            .unwrap();
        let listing = String::from_utf8_lossy(&out.stdout);
        assert!(listing.contains("Bob, Carol"), "{name}\n{listing}");
        assert!(listing.contains("Gdańsk"), "{name}\n{listing}");
        assert!(
            !listing.contains("green") && !listing.contains("Alice"),
            "{name}\n{listing}"
        );
        decode(&std::fs::read(&path).unwrap()).unwrap();
    }
}

#[test]
fn damaged_packets_give_errors_not_panics() {
    let base = PACKET.as_bytes();
    for cut in 0..base.len() {
        if let Ok(mut xmp) = Xmp::parse(&base[..cut]) {
            let _ = xmp.properties();
            let _ = xmp.set("xmp:CreatorTool", "x");
            let _ = xmp.remove("dc:creator");
            let _ = xmp.set("dc:creator", ["x"].as_slice());
        }
    }
}
