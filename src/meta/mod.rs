//! Inspecting and removing metadata (EXIF, XMP, IPTC, comments, ICC profiles, vendor segments) of finished files without
//! touching the pixel data. Every container is scanned into a list of byte ranges; the output is the input with the
//! unwanted ranges cut out, so everything not understood is copied byte for byte.

mod exif;
#[cfg(feature = "gif")]
mod gif;
mod iptc;
mod jp2;
pub(crate) use jp2::{set_icc as set_jp2_icc, uuids as jp2_uuids};
#[cfg(any(feature = "heif", feature = "avif"))]
mod isobmff;
#[cfg(feature = "jpeg")]
mod jpeg;
#[cfg(feature = "jxl")]
mod jxl;
mod kinds;
#[cfg(feature = "png")]
mod png;
mod psd;
#[cfg(feature = "tiff")]
mod tiff;
mod tiff_header;
mod util;
#[cfg(feature = "webp")]
mod webp;
mod xmp;

use std::{borrow::Cow, ops::Range, path::Path};

#[cfg(feature = "metadata")]
pub use exif::TagInfo;
pub use exif::{Entry, Exif, Ifd, IntoTag, Tag, Value};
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
        kind: crate::ErrorKind::Io,
    };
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
    finish(format, &mut out)?;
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

pub(crate) fn jxl_brob_exif_body(body: &[u8]) -> Option<Vec<u8>> {
    #[cfg(feature = "jxl")]
    {
        jxl::brob_exif(body)
    }
    #[cfg(not(feature = "jxl"))]
    {
        let _ = body;
        None
    }
}

/// The TIFF data of a Brotli-compressed JPEG XL `Exif` box.
fn jxl_brob_exif(bytes: &[u8], segment: &Segment) -> Option<Vec<u8>> {
    #[cfg(not(feature = "jxl"))]
    {
        let _ = (bytes, segment);
        None
    }
    #[cfg(feature = "jxl")]
    {
        let header = if util::be32(bytes, segment.range.start) == Some(1) {
            16
        } else {
            8
        };
        jxl::brob_exif(bytes.get(segment.range.start + header..segment.range.end)?)
    }
}

fn segment_orientation(bytes: &[u8], format: Format, segment: &Segment) -> Option<u16> {
    #[cfg(feature = "png")]
    if format == Format::Png && segment.payload.is_empty() {
        let chunk = bytes.get(segment.range.start + 8..segment.range.end.checked_sub(4)?)?;
        let kind = bytes.get(segment.range.start + 4..segment.range.start + 8)?;
        return tiff_header::orientation(&png_raw_profile_exif(kind, chunk)?);
    }
    if format == Format::Jxl && segment.label == "brob" && segment.payload.is_empty() {
        return tiff_header::orientation(&jxl_brob_exif(bytes, segment)?);
    }
    tiff_header::orientation(bytes.get(segment.payload.clone())?)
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
    if Format::detect(bytes) == Some(Format::Raw) {
        return crate::metadata(bytes)?.exif.map(|e| Exif::parse(&e)).transpose();
    }
    let report = inspect(bytes)?;
    if report.format == Format::Tiff {
        return tiff_exif(bytes).map(Some);
    }
    let Some(segment) = report.segments_of(Kind::Exif).find(|s| !s.payload.is_empty()) else {
        return Ok(None);
    };
    Exif::parse(&bytes[segment.payload.clone()]).map(Some)
}

/// The XMP packet of the file, `None` when it has none.
pub fn read_xmp(bytes: &[u8]) -> Result<Option<Xmp>> {
    let report = inspect(bytes)?;
    let Some(segment) = report.segments_of(Kind::Xmp).find(|s| is_xmp_packet(bytes, s)) else {
        return Ok(None);
    };
    Xmp::parse(&bytes[segment.payload.clone()]).map(Some)
}

/// Extended XMP segments of JPEG files and compressed boxes are not packets.
fn is_xmp_packet(bytes: &[u8], segment: &Segment) -> bool {
    bytes
        .get(segment.payload.clone())
        .is_some_and(|p| p.trim_ascii_start().starts_with(b"<") || p.starts_with("\u{feff}".as_bytes()))
}

/// Replaces (or, when the file has none, adds) the one block of `kind` that `select` accepts: `parse` reads it,
/// `change` edits it, `serialize` and `frame` write it back. Borrowed when the block did not change.
struct BlockEditor<T> {
    kind: Kind,
    select: fn(&[u8], &Segment) -> bool,
    parse: fn(&[u8]) -> Result<T>,
    empty: fn() -> T,
    is_empty: fn(&T) -> bool,
    serialize: fn(&T) -> Vec<u8>,
    frame: fn(Format, &[u8]) -> Result<Vec<u8>>,
}

impl<T: Clone + PartialEq> BlockEditor<T> {
    fn run<'a>(&self, bytes: &'a [u8], change: impl FnOnce(&mut T) -> Result<()>) -> Result<Cow<'a, [u8]>> {
        let report = inspect(bytes)?;
        let existing = report.segments_of(self.kind).find(|s| (self.select)(bytes, s));
        let mut block = match existing {
            Some(s) => (self.parse)(&bytes[s.payload.clone()])?,
            None => (self.empty)(),
        };
        let before = block.clone();
        change(&mut block)?;
        if block == before && (existing.is_some() || (self.is_empty)(&block)) {
            return Ok(Cow::Borrowed(bytes));
        }
        let with = (self.frame)(report.format, &(self.serialize)(&block))?;
        let range = if let Some(s) = existing {
            s.range.clone()
        } else {
            let mut at = insert_position(bytes, report.format)?;
            if report.format == Format::Jpeg {
                at = report
                    .segments
                    .iter()
                    .filter(|s| matches!(s.kind, Kind::Exif | Kind::Xmp))
                    .map(|s| s.range.end)
                    .fold(at, usize::max);
            }
            at..at
        };
        let out = apply_edits(bytes, report.format, vec![Edit { range, with }])?;
        Ok(out.map_or(Cow::Borrowed(bytes), Cow::Owned))
    }
}

fn exif_editor() -> BlockEditor<Exif> {
    BlockEditor {
        kind: Kind::Exif,
        select: |_, s| !s.payload.is_empty(),
        parse: Exif::parse,
        empty: Exif::empty,
        is_empty: |e| e.entries().is_empty(),
        serialize: |e| e.as_bytes().to_vec(),
        frame: frame_exif,
    }
}

fn xmp_editor() -> BlockEditor<Xmp> {
    BlockEditor {
        kind: Kind::Xmp,
        select: is_xmp_packet,
        parse: Xmp::parse,
        empty: Xmp::default,
        is_empty: |x| x.properties().is_empty(),
        serialize: |x| x.as_bytes().to_vec(),
        frame: frame_xmp,
    }
}

fn iptc_editor() -> BlockEditor<iptc::Photoshop> {
    BlockEditor {
        kind: Kind::Iptc,
        select: |_, s| !s.payload.is_empty(),
        parse: iptc::Photoshop::parse,
        empty: iptc::Photoshop::empty,
        is_empty: |p| p.iptc.is_empty(),
        serialize: iptc::Photoshop::to_bytes,
        frame: frame_iptc,
    }
}

/// WebP carries the bare datasets in an `IPTC` chunk (the `ImageMagick` convention).
fn raw_iptc_editor() -> BlockEditor<Iptc> {
    BlockEditor {
        kind: Kind::Iptc,
        select: |_, s| !s.payload.is_empty(),
        parse: |data| match data.first() {
            #[cfg(feature = "png")]
            _ if png::is_iptc_text(data) => png::parse_iptc_chunk(data),
            Some(&iptc::MARKER) => Iptc::parse(data),
            _ => Ok(iptc::Photoshop::parse(data)?.iptc),
        },
        empty: Iptc::default,
        is_empty: Iptc::is_empty,
        serialize: Iptc::to_bytes,
        frame: frame_raw_iptc,
    }
}

fn frame_raw_iptc(format: Format, datasets: &[u8]) -> Result<Vec<u8>> {
    match format {
        #[cfg(feature = "webp")]
        Format::Webp => Ok(webp::frame_iptc(datasets)),
        #[cfg(feature = "png")]
        Format::Png => Ok(png::frame_iptc(datasets)),
        Format::Jpeg2000 | Format::Htj2k => jp2::frame_iptc(datasets)
            .ok_or_else(|| Error::unsupported(CODEC, "an IPTC block of this size in JPEG 2000 files")),
        _ => frame_iptc(format, datasets),
    }
}

/// The IPTC datasets of the file (JPEG), `None` when it has none.
pub fn read_iptc(bytes: &[u8]) -> Result<Option<Iptc>> {
    let report = inspect(bytes)?;
    let Some(segment) = report.segments_of(Kind::Iptc).find(|s| !s.payload.is_empty()) else {
        return Ok(None);
    };
    let data = &bytes[segment.payload.clone()];
    #[cfg(feature = "png")]
    if segment.label == "tEXt" || segment.label == "zTXt" || segment.label == "iTXt" {
        let iptc = png::parse_iptc_chunk(data)?;
        return Ok((!iptc.is_empty()).then_some(iptc));
    }
    let iptc = if segment.label == "IPTC-NAA" || data.first() == Some(&iptc::MARKER) {
        Iptc::parse(data)?
    } else {
        iptc::Photoshop::parse(data)?.iptc
    };
    Ok((!iptc.is_empty()).then_some(iptc))
}

/// Like [`edit_exif`] for the IPTC datasets (JPEG files).
pub fn edit_iptc(bytes: &[u8], change: impl FnOnce(&mut Iptc) -> Result<()>) -> Result<Cow<'_, [u8]>> {
    if container_format(bytes) == Some(Format::Tiff) {
        return edit_tiff_block(
            bytes,
            0x83BB,
            Iptc::parse,
            Iptc::default,
            Iptc::is_empty,
            Iptc::to_bytes,
            change,
        );
    }
    if Format::detect(bytes) == Some(Format::Psd) {
        return psd::edit_block(
            bytes,
            &psd::Block {
                id: psd::IPTC_ID,
                skip_prefix: psd::NO_PREFIX,
                parse: Iptc::parse,
                empty: Iptc::default,
                is_empty: Iptc::is_empty,
                serialize: Iptc::to_bytes,
            },
            change,
        );
    }
    if matches!(
        Format::detect(bytes),
        Some(Format::Webp | Format::Png | Format::Jpeg2000 | Format::Htj2k)
    ) {
        return raw_iptc_editor().run(bytes, change);
    }
    iptc_editor().run(bytes, |block| change(&mut block.iptc))
}

/// Like [`edit_iptc`] in place; returns whether the file changed.
pub fn edit_iptc_in_place(bytes: &mut Vec<u8>, change: impl FnOnce(&mut Iptc) -> Result<()>) -> Result<bool> {
    in_place(bytes, |b| edit_iptc(b, change))
}

/// Like [`edit_iptc`] on a file, replaced atomically; returns whether it changed.
pub fn edit_iptc_file(path: impl AsRef<Path>, change: impl FnOnce(&mut Iptc) -> Result<()>) -> Result<bool> {
    on_file(path.as_ref(), |bytes| edit_iptc_in_place(bytes, change))
}

#[cfg_attr(not(feature = "jpeg"), allow(unused_variables, reason = "only JPEG carries IPTC"))]
fn frame_iptc(format: Format, resources: &[u8]) -> Result<Vec<u8>> {
    match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::frame_iptc(resources),
        _ => None,
    }
    .ok_or_else(|| Error::unsupported(CODEC, format!("IPTC data in {format:?} files")))
}

fn in_place(bytes: &mut Vec<u8>, edit: impl FnOnce(&[u8]) -> Result<Cow<'_, [u8]>>) -> Result<bool> {
    match edit(bytes)? {
        Cow::Borrowed(_) => Ok(false),
        Cow::Owned(out) => {
            *bytes = out;
            Ok(true)
        }
    }
}

fn on_file(path: &Path, edit: impl FnOnce(&mut Vec<u8>) -> Result<bool>) -> Result<bool> {
    let mut bytes = crate::read_file(path, u64::MAX)?;
    let changed = edit(&mut bytes)?;
    if changed {
        write_atomic(path, &bytes)?;
    }
    Ok(changed)
}

/// Runs `change` on the EXIF block of the file (an empty one when the file has none) and writes the result back; the
/// file is borrowed when nothing changed. Files without EXIF get the block at the container's usual place.
pub fn edit_exif(bytes: &[u8], change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<Cow<'_, [u8]>> {
    if container_format(bytes) == Some(Format::Tiff) {
        if crate::metadata::big_tiff::is_big(bytes) {
            return edit_big_tiff_exif(bytes, change);
        }
        return edit_tiff(bytes, |exif| change(exif));
    }
    if matches!(Format::detect(bytes), Some(Format::Heif | Format::Avif)) {
        return edit_heif(bytes, Kind::Exif, change, |exif, meta| {
            meta.exif = Some(exif.into_bytes());
        });
    }
    if Format::detect(bytes) == Some(Format::Psd) {
        return psd::edit_block(
            bytes,
            &psd::Block {
                id: psd::EXIF_ID,
                skip_prefix: psd::EXIF_HEADER,
                parse: Exif::parse,
                empty: Exif::empty,
                is_empty: |e| e.entries().is_empty(),
                serialize: |e| e.as_bytes().to_vec(),
            },
            change,
        );
    }
    exif_editor().run(bytes, change)
}

/// For TIFF files the EXIF block is the file itself: tags of the first directory (the Exif and GPS directories hang off
/// it) are changed in place, the image data stays where it is.
fn tiff_exif(bytes: &[u8]) -> Result<Exif> {
    if crate::metadata::big_tiff::is_big(bytes) {
        return big_tiff_exif(bytes);
    }
    Exif::parse_file(bytes)
}

#[cfg(feature = "metadata")]
fn big_tiff_exif(bytes: &[u8]) -> Result<Exif> {
    Exif::from_big_tiff(bytes)
}

#[cfg(not(feature = "metadata"))]
fn big_tiff_exif(_: &[u8]) -> Result<Exif> {
    Err(Error::FeatureDisabled {
        what: "reading the tags of a BigTIFF file",
        feature: "metadata",
    })
}

/// HEIF and AVIF: the item is replaced by `embed_metadata` (which rewrites the item tables and offsets), or removed when
/// the edit left nothing in it.
#[cfg(any(feature = "heif", feature = "avif"))]
trait HeifBlock: Clone + PartialEq {
    fn parse_block(bytes: &[u8]) -> Result<Self>;
    fn empty_block() -> Self;
    fn is_empty_block(&self) -> bool;
}

#[cfg(any(feature = "heif", feature = "avif"))]
impl HeifBlock for Exif {
    fn parse_block(bytes: &[u8]) -> Result<Self> {
        Self::parse(bytes)
    }

    fn empty_block() -> Self {
        Self::empty()
    }

    fn is_empty_block(&self) -> bool {
        self.entries().is_empty()
    }
}

#[cfg(any(feature = "heif", feature = "avif"))]
impl HeifBlock for Xmp {
    fn parse_block(bytes: &[u8]) -> Result<Self> {
        Self::parse(bytes)
    }

    fn empty_block() -> Self {
        Self::default()
    }

    fn is_empty_block(&self) -> bool {
        self.properties().is_empty()
    }
}

#[cfg(any(feature = "heif", feature = "avif"))]
fn edit_heif<T: HeifBlock>(
    bytes: &[u8],
    kind: Kind,
    change: impl FnOnce(&mut T) -> Result<()>,
    store: impl FnOnce(T, &mut crate::Metadata),
) -> Result<Cow<'_, [u8]>> {
    let report = inspect(bytes)?;
    let existing = report
        .segments_of(kind)
        .find(|s| (kind != Kind::Xmp || is_xmp_packet(bytes, s)) && !s.payload.is_empty());
    let mut block = match existing {
        Some(s) => T::parse_block(&bytes[s.payload.clone()])?,
        None => T::empty_block(),
    };
    let before = block.clone();
    change(&mut block)?;
    let nothing_to_add = existing.is_some() || block.is_empty_block();
    if block == before && nothing_to_add {
        return Ok(Cow::Borrowed(bytes));
    }
    if block.is_empty_block() {
        return strip_metadata(bytes, kind.flag() | MetadataKinds::ORIENTATION);
    }
    let mut meta = crate::Metadata::default();
    store(block, &mut meta);
    crate::embed_metadata(bytes, &meta).map(Cow::Owned)
}

#[cfg(not(any(feature = "heif", feature = "avif")))]
fn edit_heif<T>(
    _: &[u8],
    _: Kind,
    _: impl FnOnce(&mut T) -> Result<()>,
    _: impl FnOnce(T, &mut crate::Metadata),
) -> Result<Cow<'_, [u8]>> {
    Err(disabled("heif"))
}

fn edit_tiff(bytes: &[u8], change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<Cow<'_, [u8]>> {
    let mut exif = tiff_exif(bytes)?;
    let before = exif.clone();
    change(&mut exif)?;
    Ok(if exif == before {
        Cow::Borrowed(bytes)
    } else {
        Cow::Owned(exif.into_bytes())
    })
}

#[cfg(not(feature = "metadata"))]
fn edit_tiff_block<T>(
    _: &[u8],
    _: u16,
    _: fn(&[u8]) -> Result<T>,
    _: fn() -> T,
    _: fn(&T) -> bool,
    _: fn(&T) -> Vec<u8>,
    _: impl FnOnce(&mut T) -> Result<()>,
) -> Result<Cow<'_, [u8]>> {
    Err(Error::FeatureDisabled {
        what: "changing XMP and IPTC of TIFF files",
        feature: "metadata",
    })
}

const XMP_TAG: u16 = 0x02BC;

/// Changes the block stored in the tag `id` of a TIFF file.
#[cfg(feature = "metadata")]
fn edit_tiff_block<T: Clone + PartialEq>(
    bytes: &[u8],
    id: u16,
    parse: fn(&[u8]) -> Result<T>,
    empty: fn() -> T,
    is_empty: fn(&T) -> bool,
    serialize: fn(&T) -> Vec<u8>,
    change: impl FnOnce(&mut T) -> Result<()>,
) -> Result<Cow<'_, [u8]>> {
    if crate::metadata::big_tiff::is_big(bytes) {
        return edit_big_tiff_block(bytes, id, parse, empty, is_empty, serialize, change);
    }
    edit_tiff(bytes, |exif| {
        let tag = Tag { ifd: Ifd::Primary, id };
        let mut block = match exif.raw_value(tag) {
            Some(raw) => parse(&raw)?,
            None => empty(),
        };
        let before = block.clone();
        change(&mut block)?;
        if block == before {
            return Ok(());
        }
        if is_empty(&block) {
            exif.remove(tag).map(drop)
        } else if id == XMP_TAG {
            exif.set(tag, Value::Byte(serialize(&block)))
        } else {
            exif.set(tag, Value::Undefined(serialize(&block)))
        }
    })
}

#[cfg(feature = "metadata")]
fn edit_big_tiff_exif(bytes: &[u8], change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<Cow<'_, [u8]>> {
    let before = Exif::from_big_tiff(bytes)?;
    let mut after = before.clone();
    change(&mut after)?;
    let changes = after.big_tiff_changes(&before, bytes[0] == b'I');
    if changes.is_empty() {
        return Ok(Cow::Borrowed(bytes));
    }
    crate::metadata_write::big_tiff::edit_tree(bytes, &changes).map(Cow::Owned)
}

#[cfg(not(feature = "metadata"))]
fn edit_big_tiff_exif(_: &[u8], _: impl FnOnce(&mut Exif) -> Result<()>) -> Result<Cow<'_, [u8]>> {
    Err(Error::FeatureDisabled {
        what: "changing the tags of a BigTIFF file",
        feature: "metadata",
    })
}

#[cfg(feature = "metadata")]
fn edit_big_tiff_block<T: Clone + PartialEq>(
    bytes: &[u8],
    id: u16,
    parse: fn(&[u8]) -> Result<T>,
    empty: fn() -> T,
    is_empty: fn(&T) -> bool,
    serialize: fn(&T) -> Vec<u8>,
    change: impl FnOnce(&mut T) -> Result<()>,
) -> Result<Cow<'_, [u8]>> {
    use crate::{
        metadata::big_tiff::{TYPE_BYTE, TYPE_UNDEFINED, raw_value},
        metadata_write::big_tiff::{Change, edit},
    };
    let mut block = match raw_value(bytes, id) {
        Some(raw) => parse(raw)?,
        None => empty(),
    };
    let before = block.clone();
    change(&mut block)?;
    if block == before {
        return Ok(Cow::Borrowed(bytes));
    }
    let kind = if id == XMP_TAG { TYPE_BYTE } else { TYPE_UNDEFINED };
    let change = Change::bytes(id, kind, (!is_empty(&block)).then(|| serialize(&block)));
    edit(bytes, vec![change]).map(Cow::Owned)
}

/// Like [`edit_exif`] in place; returns whether the file changed.
pub fn edit_exif_in_place(bytes: &mut Vec<u8>, change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<bool> {
    in_place(bytes, |b| edit_exif(b, change))
}

/// Like [`edit_exif`] on a file, replaced atomically; returns whether it changed.
pub fn edit_exif_file(path: impl AsRef<Path>, change: impl FnOnce(&mut Exif) -> Result<()>) -> Result<bool> {
    on_file(path.as_ref(), |bytes| edit_exif_in_place(bytes, change))
}

/// Like [`edit_exif`] for the XMP packet.
pub fn edit_xmp(bytes: &[u8], change: impl FnOnce(&mut Xmp) -> Result<()>) -> Result<Cow<'_, [u8]>> {
    if container_format(bytes) == Some(Format::Tiff) {
        return edit_tiff_block(
            bytes,
            XMP_TAG,
            Xmp::parse,
            Xmp::default,
            |x| x.properties().is_empty(),
            |x| x.as_bytes().to_vec(),
            change,
        );
    }
    if matches!(Format::detect(bytes), Some(Format::Heif | Format::Avif)) {
        return edit_heif(bytes, Kind::Xmp, change, |xmp, meta| {
            meta.xmp = Some(xmp.into_bytes());
        });
    }
    if Format::detect(bytes) == Some(Format::Psd) {
        return psd::edit_block(
            bytes,
            &psd::Block {
                id: psd::XMP_ID,
                skip_prefix: psd::NO_PREFIX,
                parse: Xmp::parse,
                empty: Xmp::default,
                is_empty: |x| x.properties().is_empty(),
                serialize: |x| x.as_bytes().to_vec(),
            },
            change,
        );
    }
    xmp_editor().run(bytes, change)
}

/// Like [`edit_xmp`] in place; returns whether the file changed.
pub fn edit_xmp_in_place(bytes: &mut Vec<u8>, change: impl FnOnce(&mut Xmp) -> Result<()>) -> Result<bool> {
    in_place(bytes, |b| edit_xmp(b, change))
}

/// Like [`edit_xmp`] on a file, replaced atomically; returns whether it changed.
pub fn edit_xmp_file(path: impl AsRef<Path>, change: impl FnOnce(&mut Xmp) -> Result<()>) -> Result<bool> {
    on_file(path.as_ref(), |bytes| edit_xmp_in_place(bytes, change))
}

#[cfg_attr(
    not(any(
        feature = "jpeg",
        feature = "png",
        feature = "webp",
        feature = "jxl",
        feature = "gif"
    )),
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
        #[cfg(feature = "gif")]
        Format::Gif => gif::insert_position(bytes),
        Format::Jpeg2000 | Format::Htj2k => jp2::insert_position(bytes),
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
        Format::Jpeg2000 | Format::Htj2k => jp2::frame_exif(tiff),
        _ => None,
    };
    framed.ok_or_else(|| Error::unsupported(CODEC, format!("an EXIF block of this size in {format:?} files")))
}

/// The container framing of an XMP packet.
#[cfg_attr(
    not(any(
        feature = "jpeg",
        feature = "png",
        feature = "webp",
        feature = "jxl",
        feature = "gif"
    )),
    allow(unused_variables, reason = "only the container features use the arguments")
)]
fn frame_xmp(format: Format, xml: &[u8]) -> Result<Vec<u8>> {
    let framed = match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => jpeg::frame_xmp(xml),
        #[cfg(feature = "png")]
        Format::Png => Some(png::frame_xmp(xml)),
        #[cfg(feature = "webp")]
        Format::Webp => Some(webp::frame_xmp(xml)),
        #[cfg(feature = "jxl")]
        Format::Jxl => jxl::frame_xmp(xml),
        #[cfg(feature = "gif")]
        Format::Gif => Some(gif::frame_xmp(xml)),
        Format::Jpeg2000 | Format::Htj2k => jp2::frame_xmp(xml),
        _ => None,
    };
    framed.ok_or_else(|| Error::unsupported(CODEC, format!("an XMP packet of this size in {format:?} files")))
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
