//! Inspecting and removing metadata (EXIF, XMP, IPTC, comments, ICC profiles, vendor segments) of finished files without
//! touching the pixel data. Every container is scanned into a list of byte ranges; the output is the input with the
//! unwanted ranges cut out, so everything not understood is copied byte for byte.

mod exif;
#[cfg(feature = "gif")]
mod gif;
#[cfg(feature = "jpeg")]
mod jpeg;
#[cfg(feature = "jxl")]
mod jxl;
mod kinds;
#[cfg(feature = "png")]
mod png;
mod tiff_header;
mod util;
#[cfg(feature = "webp")]
mod webp;

use std::borrow::Cow;
use std::ops::Range;
use std::path::Path;

#[cfg(feature = "metadata")]
pub use exif::TagInfo;
pub use exif::{Entry, Exif, Ifd, IntoTag, Tag, Value};
pub use kinds::{Kind, MetadataKinds};

use crate::{Error, Format, Result};

const CODEC: &str = "metadata";

/// One metadata block of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub kind: Kind,
    /// The container name of the block (`"APP1"`, `"eXIf"`, `"EXIF"`, ...).
    pub label: &'static str,
    /// The whole block including its container framing: what removing it cuts out.
    pub range: Range<usize>,
    /// The content without framing (the TIFF header of an EXIF block, the XML of an XMP packet); empty when it cannot be
    /// read directly (compressed boxes).
    pub payload: Range<usize>,
}

/// The metadata blocks of a file, in file order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub format: Format,
    pub segments: Vec<Segment>,
}

impl Report {
    /// The kinds present in the file.
    pub fn kinds(&self) -> MetadataKinds {
        self.segments
            .iter()
            .fold(MetadataKinds::NONE, |acc, s| acc | s.kind.flag())
    }

    pub fn segments_of(&self, kind: Kind) -> impl Iterator<Item = &Segment> {
        self.segments.iter().filter(move |s| s.kind == kind)
    }
}

/// Lists the metadata blocks of `bytes`, reading the container structure only.
pub fn inspect(bytes: &[u8]) -> Result<Report> {
    let format = Format::detect(bytes).ok_or(Error::UnknownFormat)?;
    #[allow(unused_mut, reason = "no scanner writes to it when every container feature is off")]
    let mut segments = Vec::new();
    match format {
        Format::Jpeg => {
            #[cfg(feature = "jpeg")]
            jpeg::scan(bytes, &mut segments)?;
            #[cfg(not(feature = "jpeg"))]
            return Err(disabled("jpeg"));
        }
        Format::Png => {
            #[cfg(feature = "png")]
            png::scan(bytes, &mut segments)?;
            #[cfg(not(feature = "png"))]
            return Err(disabled("png"));
        }
        Format::Webp => {
            #[cfg(feature = "webp")]
            webp::scan(bytes, &mut segments)?;
            #[cfg(not(feature = "webp"))]
            return Err(disabled("webp"));
        }
        Format::Gif => {
            #[cfg(feature = "gif")]
            gif::scan(bytes, &mut segments)?;
            #[cfg(not(feature = "gif"))]
            return Err(disabled("gif"));
        }
        Format::Jxl => {
            #[cfg(feature = "jxl")]
            jxl::scan(bytes, &mut segments)?;
            #[cfg(not(feature = "jxl"))]
            return Err(disabled("jxl"));
        }
        f if has_no_metadata(f) => {}
        f => return Err(Error::unsupported(CODEC, format!("metadata of {f:?} files"))),
    }
    Ok(Report { format, segments })
}

#[cfg(not(all(
    feature = "jpeg",
    feature = "png",
    feature = "webp",
    feature = "gif",
    feature = "jxl"
)))]
fn disabled(feature: &'static str) -> Error {
    Error::FeatureDisabled {
        what: "metadata of this format",
        feature,
    }
}

/// Formats that cannot carry metadata at all.
fn has_no_metadata(format: Format) -> bool {
    matches!(
        format,
        Format::Qoi
            | Format::Farbfeld
            | Format::Pnm
            | Format::Bmp
            | Format::Tga
            | Format::Ico
            | Format::Pcx
            | Format::Sgi
            | Format::Sun
            | Format::Wbmp
            | Format::Xbm
            | Format::Xpm
            | Format::Xwd
            | Format::Rle
            | Format::Pgx
            | Format::Avs
    )
}

/// `bytes` without the metadata of `kinds`; borrowed when there was nothing to remove. Removing EXIF keeps the
/// orientation (a minimal EXIF block with only that tag is written) unless `kinds` contains `ORIENTATION`.
pub fn strip_metadata(bytes: &[u8], kinds: MetadataKinds) -> Result<Cow<'_, [u8]>> {
    let report = inspect(bytes)?;
    match assemble(bytes, &report, kinds)? {
        Some(out) => Ok(Cow::Owned(out)),
        None => Ok(Cow::Borrowed(bytes)),
    }
}

/// Like [`strip_metadata`] in place; returns whether anything changed.
pub fn strip_metadata_in_place(bytes: &mut Vec<u8>, kinds: MetadataKinds) -> Result<bool> {
    let report = inspect(bytes)?;
    match assemble(bytes, &report, kinds)? {
        Some(out) => {
            *bytes = out;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Strips the file at `path` (replaced atomically through a temporary file next to it); returns whether it changed.
pub fn strip_metadata_file(path: impl AsRef<Path>, kinds: MetadataKinds) -> Result<bool> {
    let path = path.as_ref();
    let bytes = crate::read_file(path, u64::MAX)?;
    match strip_metadata(&bytes, kinds)? {
        Cow::Borrowed(_) => Ok(false),
        Cow::Owned(out) => {
            write_atomic(path, &out)?;
            Ok(true)
        }
    }
}

pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let file_error = |e: std::io::Error| Error::File {
        path: path.display().to_string(),
        message: e.to_string(),
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.imgalifier-tmp"));
    let permissions = std::fs::metadata(path).map_err(file_error)?.permissions();
    let result = std::fs::write(&temp, data)
        .and_then(|()| std::fs::set_permissions(&temp, permissions))
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(file_error(e));
    }
    Ok(())
}

struct Edit {
    range: Range<usize>,
    with: Vec<u8>,
}

fn apply_edits(bytes: &[u8], format: Format, mut edits: Vec<Edit>) -> Result<Option<Vec<u8>>> {
    if edits.is_empty() {
        return Ok(None);
    }
    edits.sort_by_key(|e| e.range.start);
    let removed: usize = edits.iter().map(|e| e.range.len()).sum();
    let added: usize = edits.iter().map(|e| e.with.len()).sum();
    let mut out = Vec::with_capacity(bytes.len() - removed + added);
    let mut at = 0;
    for edit in edits {
        out.extend_from_slice(&bytes[at..edit.range.start]);
        out.extend_from_slice(&edit.with);
        at = edit.range.end;
    }
    out.extend_from_slice(&bytes[at..]);
    finish(format, &mut out)?;
    Ok(Some(out))
}

fn assemble(bytes: &[u8], report: &Report, kinds: MetadataKinds) -> Result<Option<Vec<u8>>> {
    let keep_orientation = kinds.contains(MetadataKinds::EXIF) && !kinds.contains(MetadataKinds::ORIENTATION);
    let orientation = if keep_orientation {
        report
            .segments_of(Kind::Exif)
            .find_map(|s| tiff_header::orientation(bytes.get(s.payload.clone())?))
            .filter(|&o| o != 1)
    } else {
        None
    };
    let mut replacement = orientation.and_then(|o| frame_exif(report.format, &tiff_header::minimal_exif(o)).ok());
    let mut edits = Vec::new();
    for segment in &report.segments {
        if kinds.contains(segment.kind.flag()) {
            let with = match (segment.kind == Kind::Exif).then(|| replacement.take()).flatten() {
                Some(new) if bytes[segment.range.clone()] == new[..] => continue,
                Some(new) => new,
                None => Vec::new(),
            };
            edits.push(Edit {
                range: segment.range.clone(),
                with,
            });
        } else if segment.kind == Kind::Exif && kinds.contains(MetadataKinds::THUMBNAIL) {
            if let Some(edit) = remove_thumbnail(bytes, report.format, segment)? {
                edits.push(edit);
            }
            replacement = None;
        }
    }
    apply_edits(bytes, report.format, edits)
}

#[cfg(feature = "metadata")]
fn remove_thumbnail(bytes: &[u8], format: Format, segment: &Segment) -> Result<Option<Edit>> {
    let Some(tiff) = bytes.get(segment.payload.clone()) else {
        return Ok(None);
    };
    let Ok(mut exif) = Exif::parse(tiff) else {
        return Ok(None);
    };
    if !exif.remove_thumbnail() {
        return Ok(None);
    }
    let with = frame_exif(format, exif.as_bytes())?;
    Ok(Some(Edit {
        range: segment.range.clone(),
        with,
    }))
}

#[cfg(not(feature = "metadata"))]
fn remove_thumbnail(_: &[u8], _: Format, _: &Segment) -> Result<Option<Edit>> {
    Err(Error::FeatureDisabled {
        what: "removing the EXIF thumbnail alone",
        feature: "metadata",
    })
}

/// The EXIF block of the file, `None` when it has none.
pub fn read_exif(bytes: &[u8]) -> Result<Option<Exif>> {
    let report = inspect(bytes)?;
    let Some(segment) = report.segments_of(Kind::Exif).find(|s| !s.payload.is_empty()) else {
        return Ok(None);
    };
    Exif::parse(&bytes[segment.payload.clone()]).map(Some)
}

/// Runs `change` on the EXIF block of the file (an empty one when the file has none) and writes the result back; the
/// file is borrowed when nothing changed. Files without EXIF get the block at the container's usual place.
pub fn edit_exif(bytes: &[u8], change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<Cow<'_, [u8]>> {
    let report = inspect(bytes)?;
    let existing = report.segments_of(Kind::Exif).find(|s| !s.payload.is_empty());
    let mut exif = match existing {
        Some(s) => Exif::parse(&bytes[s.payload.clone()])?,
        None => Exif::empty(),
    };
    let before = exif.clone();
    change(&mut exif)?;
    if exif == before && (existing.is_some() || exif.entries().is_empty()) {
        return Ok(Cow::Borrowed(bytes));
    }
    let with = frame_exif(report.format, exif.as_bytes())?;
    let range = match existing {
        Some(s) => s.range.clone(),
        None => {
            let at = insert_position(bytes, report.format)?;
            at..at
        }
    };
    let out = apply_edits(bytes, report.format, vec![Edit { range, with }])?;
    Ok(out.map_or(Cow::Borrowed(bytes), Cow::Owned))
}

/// Like [`edit_exif`] in place; returns whether the file changed.
pub fn edit_exif_in_place(bytes: &mut Vec<u8>, change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<bool> {
    match edit_exif(bytes, change)? {
        Cow::Borrowed(_) => Ok(false),
        Cow::Owned(out) => {
            *bytes = out;
            Ok(true)
        }
    }
}

/// Like [`edit_exif`] on a file, replaced atomically; returns whether it changed.
pub fn edit_exif_file(path: impl AsRef<Path>, change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<bool> {
    let path = path.as_ref();
    let mut bytes = crate::read_file(path, u64::MAX)?;
    let changed = edit_exif_in_place(&mut bytes, change)?;
    if changed {
        write_atomic(path, &bytes)?;
    }
    Ok(changed)
}

#[cfg_attr(
    not(any(feature = "jpeg", feature = "png", feature = "webp", feature = "jxl")),
    allow(unused_variables, reason = "only the container features use the arguments")
)]
fn insert_position(bytes: &[u8], format: Format) -> Result<usize> {
    let position = match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::insert_position(bytes),
        #[cfg(feature = "png")]
        Format::Png => png::insert_position(bytes),
        #[cfg(feature = "webp")]
        Format::Webp => webp::insert_position(bytes),
        #[cfg(feature = "jxl")]
        Format::Jxl => jxl::insert_position(bytes),
        _ => None,
    };
    position.ok_or_else(|| Error::unsupported(CODEC, format!("adding EXIF to this {format:?} file")))
}

/// The container framing of an EXIF block holding `tiff`.
#[cfg_attr(
    not(any(feature = "jpeg", feature = "png", feature = "webp", feature = "jxl")),
    allow(unused_variables, reason = "only the container features use the arguments")
)]
fn frame_exif(format: Format, tiff: &[u8]) -> Result<Vec<u8>> {
    let framed = match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::frame_exif(tiff),
        #[cfg(feature = "png")]
        Format::Png => Some(png::frame_exif(tiff)),
        #[cfg(feature = "webp")]
        Format::Webp => Some(webp::frame_exif(tiff)),
        #[cfg(feature = "jxl")]
        Format::Jxl => jxl::frame_exif(tiff),
        _ => None,
    };
    framed.ok_or_else(|| Error::unsupported(CODEC, format!("an EXIF block of this size in {format:?} files")))
}

/// Fixes the container headers (sizes, flags) after blocks were cut out.
#[allow(
    clippy::unnecessary_wraps,
    clippy::needless_pass_by_ref_mut,
    reason = "only the WebP fix-up can fail or writes"
)]
fn finish(format: Format, out: &mut [u8]) -> Result<()> {
    match format {
        #[cfg(feature = "webp")]
        Format::Webp => webp::finish(out),
        _ => {
            let _ = out;
            Ok(())
        }
    }
}
