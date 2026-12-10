use std::collections::HashSet;

use imgalifier::{Decode, Error, Format, FormatGroup};

#[test]
fn all_lists_every_variant_once_in_declaration_order() {
    for (index, format) in Format::ALL.iter().enumerate() {
        assert_eq!(*format as usize, index, "{format:?}");
    }
    assert_eq!(Format::ALL.len(), Format::Neochrome as usize + 1);
    assert_eq!(Format::ALL.iter().collect::<HashSet<_>>().len(), Format::ALL.len());
}

#[test]
fn every_extension_maps_back_to_the_first_format_listing_it() {
    for format in Format::ALL {
        for extension in format.extensions() {
            let first = Format::ALL.iter().find(|f| f.extensions().contains(extension)).copied();
            assert_eq!(Format::from_extension(extension), first, "{extension}");
            assert_eq!(Format::from_extension(&format!(".{}", extension.to_uppercase())), first);
        }
    }
    assert_eq!(Format::from_extension("jpg"), Some(Format::Jpeg));
    assert_eq!(Format::from_extension("pic"), Some(Format::Softimage));
    assert_eq!(Format::from_extension("nope"), None);
}

#[test]
fn enabled_agrees_with_the_decoders() {
    for format in Format::ALL.iter().copied() {
        let result = Decode::new(&[]).format(format).run();
        let disabled = matches!(result, Err(Error::FeatureDisabled { .. }));
        assert_eq!(format.is_enabled(), !disabled, "{format:?}: {result:?}");
    }
    assert!(Format::enabled().all(Format::is_enabled));
    assert_eq!(
        Format::enabled().count(),
        Format::ALL.iter().filter(|f| f.is_enabled()).count()
    );
}

#[test]
fn groups_match_the_cargo_feature_groups() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    let group_features = |name: &str| -> Vec<String> {
        let prefix = format!("{name} = [");
        let line = manifest.lines().find(|l| l.starts_with(&prefix)).unwrap();
        line.strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap()
            .split(',')
            .map(|f| f.trim().trim_matches('"').to_owned())
            .collect()
    };
    let groups = [
        (FormatGroup::Common, group_features("common")),
        (FormatGroup::Professional, group_features("professional")),
        (FormatGroup::Uncommon, group_features("uncommon")),
        (FormatGroup::Retro, group_features("retro")),
    ];
    for format in Format::ALL.iter().copied() {
        let containing: Vec<FormatGroup> = groups
            .iter()
            .filter(|(_, features)| features.iter().any(|f| f == format.feature()))
            .map(|(group, _)| *group)
            .collect();
        if format == Format::Raw {
            assert!(containing.is_empty());
            assert_eq!(format.group(), FormatGroup::CameraRaw);
        } else {
            assert_eq!(containing, [format.group()], "{format:?}");
        }
    }
}

/// Every extension of every format, written by ImageMagick where it can: the content must be detected as the format
/// the extension maps to, and decode.
#[test]
#[allow(clippy::print_stderr, clippy::unwrap_used)]
fn imagemagick_files_match_the_extension_table() {
    use std::process::Command;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/extension_table");
    std::fs::create_dir_all(&dir).unwrap();
    if Command::new("magick").arg("-version").output().is_err() {
        eprintln!("magick not installed, skipped");
        return;
    }
    let (mut written, mut mismatches) = (0, Vec::new());
    for format in Format::enabled() {
        for extension in format.extensions() {
            let path = dir.join(format!("a.{extension}"));
            let _ = std::fs::remove_file(&path);
            let run = Command::new("magick")
                .args(["-size", "24x16", "gradient:red-blue"])
                .arg(&path)
                .output()
                .unwrap();
            let Ok(bytes) = std::fs::read(&path) else {
                let _ = run;
                continue;
            };
            // ImageMagick writes raw samples for .rgb/.rgba and PFS for .art, other formats than ours.
            if bytes.is_empty() || matches!(*extension, "rgb" | "rgba" | "art") {
                continue;
            }
            written += 1;
            let expected = Format::from_extension(extension);
            let detected = Format::detect(&bytes);
            if detected != expected {
                mismatches.push(format!(
                    "{extension}: extension says {expected:?}, content is {detected:?}"
                ));
            } else if let Err(e) = Decode::new(&bytes).run() {
                mismatches.push(format!("{extension}: {e}"));
            }
        }
    }
    eprintln!("{written} extensions written by ImageMagick");
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}
