//! Container and maker detection for camera raw files. Only DNG is decoded so far; every other maker is named in the
//! error so a caller can fall back to another decoder. `doc/raw_own.md` lists the documents each maker format is
//! written from (clean-room rules included).

use super::tiff::Tiff;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    Dng,
    CanonCr2,
    CanonCr3,
    CanonCrw,
    NikonNef,
    SonyArw,
    OlympusOrf,
    PanasonicRw2,
    FujiRaf,
    PentaxPef,
    SamsungSrw,
    MinoltaMrw,
    KodakDcr,
    Hasselblad3fr,
    PhaseOneIiq,
    EpsonErf,
    MamiyaMef,
    LeafMos,
    /// TIFF structure with a `Make` the table does not know.
    OtherTiff,
}

impl Maker {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dng => "DNG",
            Self::CanonCr2 => "Canon CR2",
            Self::CanonCr3 => "Canon CR3",
            Self::CanonCrw => "Canon CRW",
            Self::NikonNef => "Nikon NEF/NRW",
            Self::SonyArw => "Sony ARW/SR2/SRF",
            Self::OlympusOrf => "Olympus ORF",
            Self::PanasonicRw2 => "Panasonic RW2",
            Self::FujiRaf => "Fujifilm RAF",
            Self::PentaxPef => "Pentax PEF",
            Self::SamsungSrw => "Samsung SRW",
            Self::MinoltaMrw => "Minolta MRW",
            Self::KodakDcr => "Kodak DCR/KDC",
            Self::Hasselblad3fr => "Hasselblad 3FR/FFF",
            Self::PhaseOneIiq => "Phase One IIQ",
            Self::EpsonErf => "Epson ERF",
            Self::MamiyaMef => "Mamiya MEF",
            Self::LeafMos => "Leaf MOS",
            Self::OtherTiff => "unknown TIFF based raw",
        }
    }

    /// True for the formats the own decoder reads.
    pub const fn is_decoded(self) -> bool {
        matches!(
            self,
            Self::Dng
                | Self::CanonCr2
                | Self::CanonCr3
                | Self::SonyArw
                | Self::NikonNef
                | Self::MinoltaMrw
                | Self::FujiRaf
                | Self::PentaxPef
                | Self::PanasonicRw2
                | Self::OlympusOrf
                | Self::MamiyaMef
                | Self::Hasselblad3fr
                | Self::EpsonErf
                | Self::LeafMos
                | Self::SamsungSrw
                | Self::OtherTiff
        )
    }
}

impl Maker {
    /// True for the formats `RawBackend::Auto` gives to the own decoder when `rawler` is compiled in too: mosaics
    /// identical to LibRaw on the CC0 samples (`doc/raw_own.md`). Unknown TIFF makers stay with rawler.
    pub const fn auto_own(self) -> bool {
        matches!(
            self,
            Self::Dng
                | Self::CanonCr2
                | Self::CanonCr3
                | Self::SonyArw
                | Self::NikonNef
                | Self::MinoltaMrw
                | Self::FujiRaf
                | Self::PentaxPef
                | Self::PanasonicRw2
                | Self::OlympusOrf
                | Self::SamsungSrw
                | Self::MamiyaMef
                | Self::EpsonErf
                | Self::LeafMos
                | Self::Hasselblad3fr
        )
    }
}

fn make_matches(make: &str, names: &[&str]) -> bool {
    let make = make.to_ascii_uppercase();
    names.iter().any(|n| make.starts_with(n))
}

/// Recognises the maker format from the first bytes and, for TIFF based files, the `Make` tag.
pub fn detect(bytes: &[u8]) -> Option<Maker> {
    if bytes.get(4..12) == Some(b"ftypcrx ") {
        return Some(Maker::CanonCr3);
    }
    if bytes.get(6..14) == Some(b"HEAPCCDR") {
        return Some(Maker::CanonCrw);
    }
    if bytes.starts_with(b"FUJIFILMCCD-RAW") {
        return Some(Maker::FujiRaf);
    }
    if bytes.starts_with(b"\0MRM") {
        return Some(Maker::MinoltaMrw);
    }
    if matches!(bytes.get(..4), Some(b"IIRO" | b"IIRS" | b"MMOR")) {
        return Some(Maker::OlympusOrf);
    }
    if bytes.starts_with(b"IIU\0") {
        return Some(Maker::PanasonicRw2);
    }
    let tiff = Tiff::parse(bytes).ok()?;
    let ifd = tiff.first_ifd().ok()?;
    if ifd.get(50706).is_some() {
        return Some(Maker::Dng);
    }
    if bytes.get(8..10) == Some(b"CR") {
        return Some(Maker::CanonCr2);
    }
    let make = ifd.get(271).map(|e| tiff.text(e)).unwrap_or_default();
    Some(if make_matches(&make, &["NIKON"]) {
        Maker::NikonNef
    } else if make_matches(&make, &["SONY"]) {
        Maker::SonyArw
    } else if make_matches(&make, &["OLYMPUS", "OM DIGITAL"]) {
        Maker::OlympusOrf
    } else if make_matches(&make, &["PENTAX", "RICOH"]) {
        Maker::PentaxPef
    } else if make_matches(&make, &["SAMSUNG"]) {
        Maker::SamsungSrw
    } else if make_matches(&make, &["KODAK", "EASTMAN KODAK"]) {
        Maker::KodakDcr
    } else if make_matches(&make, &["HASSELBLAD"]) {
        Maker::Hasselblad3fr
    } else if make_matches(&make, &["PHASE ONE"]) {
        Maker::PhaseOneIiq
    } else if make_matches(&make, &["SEIKO EPSON", "EPSON"]) {
        Maker::EpsonErf
    } else if make_matches(&make, &["MAMIYA"]) {
        Maker::MamiyaMef
    } else if make_matches(&make, &["LEAF"]) {
        Maker::LeafMos
    } else if make_matches(&make, &["PANASONIC", "LEICA"]) {
        Maker::PanasonicRw2
    } else {
        Maker::OtherTiff
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_numbers_name_the_container() {
        assert_eq!(detect(b"FUJIFILMCCD-RAW 0201"), Some(Maker::FujiRaf));
        assert_eq!(detect(b"\0\0\0\x18ftypcrx \0\0\0\0"), Some(Maker::CanonCr3));
        assert_eq!(detect(b"IIRO\x08\0\0\0"), Some(Maker::OlympusOrf));
        assert_eq!(detect(b"IIU\0\x18\0\0\0"), Some(Maker::PanasonicRw2));
        assert_eq!(detect(b"\0MRM\0\0\0\0"), Some(Maker::MinoltaMrw));
        assert_eq!(detect(b"not a raw file at all"), None);
    }
}
