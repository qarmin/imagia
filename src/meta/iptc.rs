//! IPTC-IIM datasets (the "IPTC" of JPEG files, stored in the Photoshop `8BIM` resource 0x0404): reading always, changing
//! with the `metadata` feature.
#![cfg_attr(not(feature = "metadata"), allow(dead_code, reason = "used by the editing code"))]

use crate::{Error, Result, prelude::*};

const CODEC: &str = "iptc";
pub(super) const MARKER: u8 = 0x1C;
const UTF8_ESCAPE: &[u8] = b"\x1b%G";

/// One IPTC dataset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dataset {
    pub record: u8,
    pub number: u8,
    pub data: Vec<u8>,
}

impl Dataset {
    /// The text of the dataset: UTF-8, or ISO 8859-1 when the bytes are not valid UTF-8.
    pub fn text(&self) -> String {
        String::from_utf8(self.data.clone()).unwrap_or_else(|_| self.data.iter().map(|&b| char::from(b)).collect())
    }
}

/// A list of IPTC datasets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Iptc {
    datasets: Vec<Dataset>,
}

impl Iptc {
    /// Reads the datasets of an IIM block (the content of the Photoshop resource 0x0404 or of the TIFF tag 0x83BB).
    pub fn parse(mut bytes: &[u8]) -> Result<Self> {
        let mut datasets = Vec::new();
        // TIFF files pad the block with zeros to whole 32-bit words.
        while bytes.iter().any(|&b| b != 0) {
            let [marker, record, number, hi, lo, rest @ ..] = bytes else {
                return Err(Error::corrupt(CODEC, "truncated dataset header").with_kind(crate::ErrorKind::Truncated));
            };
            if *marker != MARKER {
                return Err(Error::corrupt(CODEC, "dataset marker expected"));
            }
            if hi & 0x80 != 0 {
                return Err(Error::unsupported(CODEC, "datasets longer than 32767 bytes"));
            }
            let len = usize::from(u16::from_be_bytes([*hi, *lo]));
            let (data, rest) = rest
                .split_at_checked(len)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated dataset").with_kind(crate::ErrorKind::Truncated))?;
            datasets.push(Dataset {
                record: *record,
                number: *number,
                data: data.to_vec(),
            });
            bytes = rest;
        }
        Ok(Self { datasets })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for d in &self.datasets {
            out.extend_from_slice(&[MARKER, d.record, d.number]);
            out.extend_from_slice(&u16::try_from(d.data.len()).unwrap_or(u16::MAX).to_be_bytes());
            out.extend_from_slice(&d.data[..d.data.len().min(usize::from(u16::MAX >> 1))]);
        }
        out
    }

    pub fn datasets(&self) -> &[Dataset] {
        &self.datasets
    }

    pub fn is_empty(&self) -> bool {
        self.datasets.is_empty()
    }

    /// The texts of all datasets with the number (repeatable datasets such as the keywords have several).
    pub fn get_raw(&self, record: u8, number: u8) -> Vec<String> {
        self.datasets
            .iter()
            .filter(|d| d.record == record && d.number == number)
            .map(Dataset::text)
            .collect()
    }
}

#[cfg(feature = "metadata")]
mod edit {
    use super::{Dataset, Error, Iptc, Result, UTF8_ESCAPE};
    use crate::prelude::*;

    /// (record 2 dataset number, name, repeatable), after the IPTC-NAA Information Interchange Model 4.2.
    const NAMES: &[(u8, &str, bool)] = &[
        (3, "ObjectTypeReference", false),
        (4, "ObjectAttributeReference", true),
        (5, "ObjectName", false),
        (7, "EditStatus", false),
        (8, "EditorialUpdate", false),
        (10, "Urgency", false),
        (12, "SubjectReference", true),
        (15, "Category", false),
        (20, "SupplementalCategories", true),
        (22, "FixtureIdentifier", false),
        (25, "Keywords", true),
        (26, "ContentLocationCode", true),
        (27, "ContentLocationName", true),
        (30, "ReleaseDate", false),
        (35, "ReleaseTime", false),
        (37, "ExpirationDate", false),
        (38, "ExpirationTime", false),
        (40, "SpecialInstructions", false),
        (42, "ActionAdvised", false),
        (45, "ReferenceService", true),
        (47, "ReferenceDate", true),
        (50, "ReferenceNumber", true),
        (55, "DateCreated", false),
        (60, "TimeCreated", false),
        (62, "DigitalCreationDate", false),
        (63, "DigitalCreationTime", false),
        (65, "OriginatingProgram", false),
        (70, "ProgramVersion", false),
        (75, "ObjectCycle", false),
        (80, "By-line", true),
        (85, "By-lineTitle", true),
        (90, "City", false),
        (92, "Sub-location", false),
        (95, "Province-State", false),
        (100, "Country-PrimaryLocationCode", false),
        (101, "Country-PrimaryLocationName", false),
        (103, "OriginalTransmissionReference", false),
        (105, "Headline", false),
        (110, "Credit", false),
        (115, "Source", false),
        (116, "CopyrightNotice", false),
        (118, "Contact", true),
        (120, "Caption-Abstract", false),
        (122, "Writer-Editor", true),
        (130, "ImageType", false),
        (131, "ImageOrientation", false),
        (135, "LanguageIdentifier", false),
    ];

    /// The record and number of a dataset named `"By-line"`, `"Keywords"`, ... of record 2, or written as `"2:25"`.
    fn resolve(name: &str) -> Result<(u8, u8, bool)> {
        if let Some((record, number)) = name.split_once(':')
            && let (Ok(record), Ok(number)) = (record.parse::<u8>(), number.parse::<u8>())
        {
            let repeatable = record != 2 || NAMES.iter().any(|&(n, _, rep)| n == number && rep);
            return Ok((record, number, repeatable));
        }
        NAMES
            .iter()
            .find(|(_, n, _)| n.eq_ignore_ascii_case(name))
            .map(|&(number, _, repeatable)| (2, number, repeatable))
            .ok_or_else(|| Error::InvalidArgument(format!("unknown IPTC dataset `{name}`")))
    }

    impl Dataset {
        /// The name of the dataset in record 2, `None` for the others.
        pub fn name(&self) -> Option<&'static str> {
            (self.record == 2)
                .then(|| {
                    NAMES
                        .iter()
                        .find(|&&(n, _, _)| n == self.number)
                        .map(|&(_, name, _)| name)
                })
                .flatten()
        }
    }

    impl Iptc {
        /// The texts of the dataset with this name.
        pub fn get(&self, name: &str) -> Vec<String> {
            resolve(name).map(|(r, n, _)| self.get_raw(r, n)).unwrap_or_default()
        }

        /// Replaces all datasets of this name by one dataset per value (only the repeatable ones take several); the texts are
        /// written as UTF-8 and the character set dataset 1:90 says so.
        pub fn set(&mut self, name: &str, values: &[&str]) -> Result<()> {
            let (record, number, repeatable) = resolve(name)?;
            if values.len() > 1 && !repeatable {
                return Err(Error::InvalidArgument(format!("`{name}` takes one value")));
            }
            if record == 1 && number == 90 {
                return Err(Error::InvalidArgument(
                    "the character set is managed by the library".into(),
                ));
            }
            if let Some(long) = values.iter().find(|v| v.len() > 32767) {
                return Err(Error::InvalidArgument(format!(
                    "value of {} bytes is too long for IPTC",
                    long.len()
                )));
            }
            self.remove_raw(record, number);
            let at = self
                .datasets
                .iter()
                .rposition(|d| (d.record, d.number) < (record, number))
                .map_or(0, |i| i + 1);
            let new = values.iter().map(|v| Dataset {
                record,
                number,
                data: v.as_bytes().to_vec(),
            });
            self.datasets.splice(at..at, new);
            if !values.is_empty() {
                self.ensure_utf8();
            }
            Ok(())
        }

        /// Marks the texts as UTF-8 and converts those that are not yet.
        fn ensure_utf8(&mut self) {
            for d in &mut self.datasets {
                if d.record == 2
                    && NAMES.iter().any(|&(n, _, _)| n == d.number)
                    && core::str::from_utf8(&d.data).is_err()
                {
                    d.data = d.text().into_bytes();
                }
            }
            match self.datasets.iter_mut().find(|d| d.record == 1 && d.number == 90) {
                Some(d) => d.data = UTF8_ESCAPE.to_vec(),
                None => self.datasets.insert(
                    0,
                    Dataset {
                        record: 1,
                        number: 90,
                        data: UTF8_ESCAPE.to_vec(),
                    },
                ),
            }
        }

        fn remove_raw(&mut self, record: u8, number: u8) -> bool {
            let before = self.datasets.len();
            self.datasets.retain(|d| !(d.record == record && d.number == number));
            self.datasets.len() != before
        }

        /// Removes all datasets of this name; `false` when there were none.
        pub fn remove(&mut self, name: &str) -> Result<bool> {
            let (record, number, _) = resolve(name)?;
            Ok(self.remove_raw(record, number))
        }

        /// Removes everything.
        pub fn clear(&mut self) {
            self.datasets.clear();
        }
    }
}

/// A Photoshop image resource block (`8BIM` resources) around the IPTC resource 0x0404.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Photoshop {
    resources: Vec<Resource>,
    pub(super) iptc: Iptc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Resource {
    signature: [u8; 4],
    id: u16,
    name: Vec<u8>,
    data: Vec<u8>,
}

const IPTC_RESOURCE: u16 = 0x0404;
/// Photoshop itself, `PhotoDeluxe`, `ImageReady` and the plug-ins that share the resource section.
pub(crate) const RESOURCE_SIGNATURES: [&[u8; 4]; 5] = [b"8BIM", b"MeSa", b"PHUT", b"AgHg", b"DCSR"];

impl Photoshop {
    pub(super) fn empty() -> Self {
        Self {
            resources: Vec::new(),
            iptc: Iptc::default(),
        }
    }

    pub(super) fn parse(mut bytes: &[u8]) -> Result<Self> {
        let mut resources = Vec::new();
        let mut iptc = Iptc::default();
        let bad = || Error::corrupt(CODEC, "malformed Photoshop resource block");
        while !bytes.is_empty() {
            let (&signature, rest) = bytes.split_first_chunk::<4>().ok_or_else(bad)?;
            if !RESOURCE_SIGNATURES.contains(&&signature) {
                return Err(bad());
            }
            let (&id_hi, rest) = rest.split_first().ok_or_else(bad)?;
            let (&id_lo, rest) = rest.split_first().ok_or_else(bad)?;
            let (&name_len, rest) = rest.split_first().ok_or_else(bad)?;
            let name_total = (1 + usize::from(name_len) + 1) & !1;
            let (name, rest) = rest.split_at_checked(name_total - 1).ok_or_else(bad)?;
            let (size, rest) = rest.split_at_checked(4).ok_or_else(bad)?;
            let size = u32::from_be_bytes(size.try_into().map_err(|_| bad())?) as usize;
            let (data, rest) = rest.split_at_checked(size).ok_or_else(bad)?;
            let rest = rest.get(size & 1..).unwrap_or_default();
            let id = u16::from_be_bytes([id_hi, id_lo]);
            if id == IPTC_RESOURCE && iptc.is_empty() {
                iptc = Iptc::parse(data)?;
            }
            resources.push(Resource {
                signature,
                id,
                name: name[..usize::from(name_len)].to_vec(),
                data: data.to_vec(),
            });
            bytes = rest;
        }
        Ok(Self { resources, iptc })
    }

    pub(super) fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut written_iptc = false;
        let iptc = self.iptc.to_bytes();
        let put = |out: &mut Vec<u8>, signature: [u8; 4], id: u16, name: &[u8], data: &[u8]| {
            out.extend_from_slice(&signature);
            out.extend_from_slice(&id.to_be_bytes());
            out.push(name.len() as u8);
            out.extend_from_slice(name);
            if (1 + name.len()) % 2 == 1 {
                out.push(0);
            }
            out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
            out.extend_from_slice(data);
            if data.len() % 2 == 1 {
                out.push(0);
            }
        };
        for r in &self.resources {
            if r.id == IPTC_RESOURCE {
                if !written_iptc && !iptc.is_empty() {
                    put(&mut out, r.signature, r.id, &r.name, &iptc);
                }
                written_iptc = true;
            } else {
                put(&mut out, r.signature, r.id, &r.name, &r.data);
            }
        }
        if !written_iptc && !iptc.is_empty() {
            put(&mut out, *b"8BIM", IPTC_RESOURCE, b"", &iptc);
        }
        out
    }
}
