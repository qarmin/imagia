//! Inspecting and removing metadata (EXIF, XMP, IPTC, comments, ICC profiles, vendor segments) of finished files without
//! touching the pixel data. Every container is scanned into a list of byte ranges; the output is the input with the
//! unwanted ranges cut out, so everything not understood is copied byte for byte.

use crate::prelude::*;

mod edit;
mod exif;
#[cfg(feature = "exr")]
mod exr;
#[cfg(feature = "gif")]
mod gif;
mod iptc;
mod jp2;
pub(crate) use jp2::{set_icc as set_jp2_icc, uuids as jp2_uuids};
#[cfg(any(feature = "heif", feature = "avif"))]
mod isobmff;
#[cfg(any(feature = "heif", feature = "avif"))]
pub(crate) use isobmff::{shifted_moov, strip_before_replacing as strip_isobmff_before_replacing};
#[cfg(feature = "jpeg")]
mod jpeg;
#[cfg(feature = "jxl")]
mod jxl;
mod kinds;
pub(crate) mod mpf;
#[cfg(feature = "png")]
mod png;
mod psd;
#[cfg(feature = "tiff")]
mod tiff;
mod tiff_header;
mod util;
#[cfg(feature = "webp")]
pub(crate) mod webp;
mod xmp;

use alloc::borrow::Cow;
use core::ops::Range;
#[cfg(feature = "std")]
use std::path::Path;

pub use edit::{
    edit_exif, edit_exif_in_place, edit_iptc, edit_iptc_in_place, edit_xmp, edit_xmp_in_place, read_exif, read_iptc,
    read_xmp,
};
#[cfg(feature = "std")]
pub use edit::{edit_exif_file, edit_iptc_file, edit_xmp_file};
use edit::{finish, frame_exif};
#[cfg(feature = "metadata")]
pub use exif::TagInfo;
pub(crate) use exif::describes_image;
pub use exif::{Entry, Exif, Ifd, IntoTag, Tag, Value};
pub(crate) use iptc::RESOURCE_SIGNATURES;
pub use iptc::{Dataset, Iptc};
pub use kinds::{Kind, MetadataKinds};
pub use xmp::{Xmp, XmpValue};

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

/// The format whose metadata code handles `bytes`: a DNG file is a TIFF file, the other camera raw files keep their
/// maker notes and offsets in places the TIFF editor does not know.
pub(crate) fn container_format(bytes: &[u8]) -> Option<Format> {
    match Format::detect(bytes) {
        Some(Format::Raw) if is_dng(bytes) => Some(Format::Tiff),
        other => other,
    }
}

#[cfg(feature = "tiff")]
fn is_dng(bytes: &[u8]) -> bool {
    tiff::is_dng(bytes)
}

#[cfg(not(feature = "tiff"))]
fn is_dng(_: &[u8]) -> bool {
    false
}

/// Lists the metadata blocks of `bytes`, reading the container structure only.
pub fn inspect(bytes: &[u8]) -> Result<Report> {
    let format = container_format(bytes).ok_or(Error::UnknownFormat)?;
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
        Format::Tiff => {
            #[cfg(feature = "tiff")]
            tiff::scan(bytes, &mut segments)?;
            #[cfg(not(feature = "tiff"))]
            return Err(disabled("tiff"));
        }
        Format::Heif | Format::Avif => {
            #[cfg(any(feature = "heif", feature = "avif"))]
            isobmff::scan(bytes, &mut segments)?;
            #[cfg(not(any(feature = "heif", feature = "avif")))]
            return Err(disabled("heif"));
        }
        Format::Exr => {
            #[cfg(feature = "exr")]
            exr::scan(bytes, &mut segments)?;
            #[cfg(not(feature = "exr"))]
            return Err(disabled("exr"));
        }
        Format::Psd => psd::scan(bytes, &mut segments)?,
        Format::Jpeg2000 | Format::Htj2k => jp2::scan(bytes, &mut segments)?,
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
    feature = "jxl",
    feature = "tiff",
    feature = "exr",
    any(feature = "heif", feature = "avif")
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
        Format::Qoi | Format::Pnm | Format::Bmp | Format::Tga | Format::Ico | Format::Svg | Format::Rle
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
#[cfg(feature = "std")]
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

/// Replaces the file, or the target of a symbolic link, by renaming a finished copy over it.
#[cfg(feature = "std")]
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let file_error = |e: std::io::Error| Error::File {
        path: path.display().to_string(),
        message: e.to_string(),
        kind: crate::ErrorKind::Io,
    };
    let path = &std::fs::canonicalize(path).map_err(file_error)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.imagia-tmp"));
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
    if format == Format::Jpeg {
        mpf::follow_moved_pictures(bytes, &mut out);
    }
    finish(format, &mut out, bytes.len())?;
    Ok(Some(out))
}

fn assemble(bytes: &[u8], report: &Report, kinds: MetadataKinds) -> Result<Option<Vec<u8>>> {
    #[cfg(feature = "tiff")]
    if report.format == Format::Tiff {
        return tiff::strip(bytes, kinds);
    }
    if report.format == Format::Psd {
        return psd::strip(bytes, kinds);
    }
    #[cfg(any(feature = "heif", feature = "avif"))]
    if matches!(report.format, Format::Heif | Format::Avif) {
        return isobmff::strip(bytes, kinds);
    }
    #[cfg(feature = "jxl")]
    if report.format == Format::Jxl && kinds.contains(MetadataKinds::ICC) {
        let boxes = assemble_boxes(bytes, report, kinds)?;
        let current = boxes.as_deref().unwrap_or(bytes);
        return Ok(crate::codecs::jxl_dec::strip_icc(current)?.or(boxes));
    }
    assemble_boxes(bytes, report, kinds)
}

fn assemble_boxes(bytes: &[u8], report: &Report, kinds: MetadataKinds) -> Result<Option<Vec<u8>>> {
    let keep_orientation = kinds.contains(MetadataKinds::EXIF) && !kinds.contains(MetadataKinds::ORIENTATION);
    let orientation = if keep_orientation {
        report
            .segments_of(Kind::Exif)
            .find_map(|s| segment_orientation(bytes, report.format, s))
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

#[cfg(feature = "png")]
pub(crate) fn png_raw_profile_iptc(kind: &[u8], chunk: &[u8]) -> Option<Vec<u8>> {
    png::raw_profile_iptc(kind, chunk)
}

#[cfg(not(feature = "png"))]
pub(crate) fn png_raw_profile_iptc(_kind: &[u8], _chunk: &[u8]) -> Option<Vec<u8>> {
    None
}

#[cfg(feature = "png")]
pub(crate) fn png_raw_profile_iptc_text(iptc: &[u8]) -> Vec<u8> {
    png::raw_profile_iptc_text(iptc)
}

#[cfg(feature = "png")]
pub(crate) fn png_is_iptc_text(chunk: &[u8]) -> bool {
    png::is_iptc_text(chunk)
}

pub(crate) fn png_raw_profile_exif(kind: &[u8], chunk: &[u8]) -> Option<Vec<u8>> {
    #[cfg(feature = "png")]
    return if kind == b"iTXt" {
        png::raw_profile_exif_itxt(chunk)
    } else {
        png::raw_profile_exif(chunk)
    };
    #[cfg(not(feature = "png"))]
    {
        let _ = (kind, chunk);
        None
    }
}

pub(crate) fn png_xmp_packet(kind: &[u8], chunk: &[u8]) -> Option<Vec<u8>> {
    #[cfg(feature = "png")]
    return png::xmp_packet(kind, chunk);
    #[cfg(not(feature = "png"))]
    {
        let _ = (kind, chunk);
        None
    }
}

/// The TIFF data or the XMP packet inside a `brob` box (`body` is the box without its header).
pub(crate) fn jxl_unpacked(body: &[u8], kind: Kind) -> Option<Vec<u8>> {
    #[cfg(feature = "jxl")]
    return match kind {
        Kind::Exif => jxl::brob_exif(body),
        Kind::Xmp => jxl::brob_xmp(body),
        _ => None,
    };
    #[cfg(not(feature = "jxl"))]
    {
        let _ = (body, kind);
        None
    }
}

/// The content of a block, unpacked when the container stores it compressed or as text (JPEG XL `brob` boxes, PNG text
/// chunks); empty when it cannot be read.
fn segment_content<'a>(bytes: &'a [u8], format: Format, segment: &Segment) -> Cow<'a, [u8]> {
    #[cfg(feature = "exr")]
    if format == Format::Exr && !exr::is_block(segment) {
        return Cow::Borrowed(&[]);
    }
    if !segment.payload.is_empty() {
        return Cow::Borrowed(bytes.get(segment.payload.clone()).unwrap_or_default());
    }
    let unpacked = match format {
        Format::Png => packed_text(bytes, segment),
        Format::Jxl if segment.label == "brob" => {
            let header = if util::be32(bytes, segment.range.start) == Some(1) {
                16
            } else {
                8
            };
            bytes
                .get(segment.range.start + header..segment.range.end)
                .and_then(|body| jxl_unpacked(body, segment.kind))
        }
        _ => None,
    };
    Cow::Owned(unpacked.unwrap_or_default())
}

fn packed_text(bytes: &[u8], segment: &Segment) -> Option<Vec<u8>> {
    const CHUNK_HEAD: usize = 8;
    const CRC: usize = 4;
    let (head, chunk) = bytes
        .get(segment.range.start..segment.range.end.checked_sub(CRC)?)?
        .split_at_checked(CHUNK_HEAD)?;
    let kind = &head[4..];
    match segment.kind {
        Kind::Exif => png_raw_profile_exif(kind, chunk),
        Kind::Xmp => png_xmp_packet(kind, chunk),
        _ => None,
    }
}

fn segment_orientation(bytes: &[u8], format: Format, segment: &Segment) -> Option<u16> {
    tiff_header::orientation(&segment_content(bytes, format, segment))
}

#[cfg(feature = "metadata")]
fn remove_thumbnail(bytes: &[u8], format: Format, segment: &Segment) -> Result<Option<Edit>> {
    let Ok(mut exif) = Exif::parse(&segment_content(bytes, format, segment)) else {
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
