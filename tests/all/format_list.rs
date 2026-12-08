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
