//! Inspecting and removing metadata (EXIF, XMP, IPTC, comments, ICC profiles, vendor segments) of finished files without
//! touching the pixel data. Every container is scanned into a list of byte ranges; the output is the input with the
//! unwanted ranges cut out, so everything not understood is copied byte for byte.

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
    let mut replacement = orientation.and_then(|o| frame_exif(report.format, &tiff_header::minimal_exif(o)));
    let mut selected = Vec::new();
    for segment in &report.segments {
        if !kinds.contains(segment.kind.flag()) {
            continue;
        }
        if segment.kind == Kind::Exif
            && let Some(new) = replacement.take()
        {
            if bytes[segment.range.clone()] == new[..] {
                continue;
            }
            selected.push((segment, Some(new)));
            continue;
        }
        selected.push((segment, None));
    }
    if selected.is_empty() {
        return Ok(None);
    }
    let removed: usize = selected.iter().map(|(s, _)| s.range.len()).sum();
    let mut out = Vec::with_capacity(bytes.len() - removed + 64);
    let mut at = 0;
    for (segment, new) in selected {
        out.extend_from_slice(&bytes[at..segment.range.start]);
        if let Some(new) = new {
            out.extend_from_slice(&new);
        }
        at = segment.range.end;
    }
    out.extend_from_slice(&bytes[at..]);
    finish(report.format, &mut out)?;
    Ok(Some(out))
}

/// The container framing of an EXIF block holding `tiff`; `None` when the format has no EXIF block.
fn frame_exif(format: Format, tiff: &[u8]) -> Option<Vec<u8>> {
    match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => Some(jpeg::frame_exif(tiff)),
        #[cfg(feature = "png")]
        Format::Png => Some(png::frame_exif(tiff)),
        #[cfg(feature = "webp")]
        Format::Webp => Some(webp::frame_exif(tiff)),
        #[cfg(feature = "jxl")]
        Format::Jxl => jxl::frame_exif(tiff),
        _ => {
            let _ = tiff;
            None
        }
    }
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
