//! Reading and editing single metadata blocks (EXIF, XMP, IPTC) of finished files.

use alloc::borrow::Cow;
#[cfg(feature = "std")]
use std::path::Path;

#[cfg(feature = "std")]
use super::write_atomic;
use super::{CODEC, Edit, Exif, Iptc, Kind, Xmp, apply_edits, container_format, inspect, iptc, segment_content};
#[cfg(feature = "metadata")]
use super::{Ifd, Tag, Value};
use crate::{Error, Format, Result, prelude::*};

/// The EXIF block of the file, `None` when it has none.
pub fn read_exif(bytes: &[u8]) -> Result<Option<Exif>> {
    if Format::detect(bytes) == Some(Format::Raw) {
        return crate::metadata(bytes)?.exif.map(|e| Exif::parse(&e)).transpose();
    }
    let report = inspect(bytes)?;
    if report.format == Format::Tiff {
        return tiff_exif(bytes).map(Some);
    }
    report
        .segments_of(Kind::Exif)
        .map(|s| segment_content(bytes, report.format, s))
        .find(|content| !content.is_empty())
        .map(|content| Exif::parse(&content))
        .transpose()
}

/// The XMP packet of the file, `None` when it has none.
pub fn read_xmp(bytes: &[u8]) -> Result<Option<Xmp>> {
    let report = inspect(bytes)?;
    report
        .segments_of(Kind::Xmp)
        .map(|s| segment_content(bytes, report.format, s))
        .find(|content| is_xmp_packet(content))
        .map(|content| Xmp::parse(&content))
        .transpose()
}

/// Extended XMP segments of JPEG files are not packets.
fn is_xmp_packet(content: &[u8]) -> bool {
    content.trim_ascii_start().starts_with(b"<") || content.starts_with("\u{feff}".as_bytes())
}

/// Replaces (or, when the file has none, adds) the one block of `kind` that `select` accepts: `parse` reads it,
/// `change` edits it, `serialize` and `frame` write it back. Borrowed when the block did not change.
struct BlockEditor<T> {
    kind: Kind,
    select: fn(&[u8]) -> bool,
    parse: fn(&[u8]) -> Result<T>,
    empty: fn() -> T,
    is_empty: fn(&T) -> bool,
    serialize: fn(&T) -> Vec<u8>,
    frame: fn(Format, &[u8]) -> Result<Vec<u8>>,
}

impl<T: Clone + PartialEq> BlockEditor<T> {
    fn run<'a>(&self, bytes: &'a [u8], change: impl FnOnce(&mut T) -> Result<()>) -> Result<Cow<'a, [u8]>> {
        let report = inspect(bytes)?;
        let existing = report
            .segments_of(self.kind)
            .map(|s| (s, segment_content(bytes, report.format, s)))
            .find(|(_, content)| (self.select)(content));
        let mut block = match &existing {
            Some((_, content)) => (self.parse)(content)?,
            None => (self.empty)(),
        };
        let before = block.clone();
        change(&mut block)?;
        if block == before && (existing.is_some() || (self.is_empty)(&block)) {
            return Ok(Cow::Borrowed(bytes));
        }
        let with = (self.frame)(report.format, &(self.serialize)(&block))?;
        let range = if let Some((s, _)) = existing {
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
        select: |content| !content.is_empty(),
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
        select: |content| !content.is_empty(),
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
        select: |content| !content.is_empty(),
        parse: |data| match data.first() {
            #[cfg(feature = "png")]
            _ if super::png::is_iptc_text(data) => super::png::parse_iptc_chunk(data),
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
        Format::Webp => Ok(super::webp::frame_iptc(datasets)),
        #[cfg(feature = "png")]
        Format::Png => Ok(super::png::frame_iptc(datasets)),
        Format::Jpeg2000 | Format::Htj2k => super::jp2::frame_iptc(datasets)
            .ok_or_else(|| Error::unsupported(CODEC, "an IPTC block of this size in JPEG 2000 files")),
        _ => frame_iptc(format, datasets),
    }
}

/// The IPTC datasets of the file (JPEG), `None` when it has none.
pub fn read_iptc(bytes: &[u8]) -> Result<Option<Iptc>> {
    let report = inspect(bytes)?;
    if report.format == Format::Exr {
        // single values of OpenImageIO, no block of datasets
        return Ok(None);
    }
    let Some(segment) = report.segments_of(Kind::Iptc).find(|s| !s.payload.is_empty()) else {
        return Ok(None);
    };
    let data = &bytes[segment.payload.clone()];
    #[cfg(feature = "png")]
    if segment.label == "tEXt" || segment.label == "zTXt" || segment.label == "iTXt" {
        let iptc = super::png::parse_iptc_chunk(data)?;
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
        return super::psd::edit_block(
            bytes,
            &super::psd::Block {
                id: super::psd::IPTC_ID,
                skip_prefix: super::psd::NO_PREFIX,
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
#[cfg(feature = "std")]
pub fn edit_iptc_file(path: impl AsRef<Path>, change: impl FnOnce(&mut Iptc) -> Result<()>) -> Result<bool> {
    on_file(path.as_ref(), |bytes| edit_iptc_in_place(bytes, change))
}

#[cfg_attr(not(feature = "jpeg"), allow(unused_variables, reason = "only JPEG carries IPTC"))]
fn frame_iptc(format: Format, resources: &[u8]) -> Result<Vec<u8>> {
    match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => super::jpeg::frame_iptc(resources),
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

#[cfg(feature = "std")]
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
        return super::psd::edit_block(
            bytes,
            &super::psd::Block {
                id: super::psd::EXIF_ID,
                skip_prefix: super::psd::EXIF_HEADER,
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
        .filter_map(|s| bytes.get(s.payload.clone()))
        .find(|content| !content.is_empty() && (kind != Kind::Xmp || is_xmp_packet(content)));
    let mut block = match existing {
        Some(content) => T::parse_block(content)?,
        None => T::empty_block(),
    };
    let before = block.clone();
    change(&mut block)?;
    let nothing_to_add = existing.is_some() || block.is_empty_block();
    if block == before && nothing_to_add {
        return Ok(Cow::Borrowed(bytes));
    }
    if block.is_empty_block() {
        return super::strip_metadata(bytes, kind.flag() | super::MetadataKinds::ORIENTATION);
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
    Err(super::disabled("heif"))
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
#[cfg(feature = "std")]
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
        return super::psd::edit_block(
            bytes,
            &super::psd::Block {
                id: super::psd::XMP_ID,
                skip_prefix: super::psd::NO_PREFIX,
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
#[cfg(feature = "std")]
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
        Format::Jpeg => super::jpeg::insert_position(bytes),
        #[cfg(feature = "png")]
        Format::Png => super::png::insert_position(bytes),
        #[cfg(feature = "webp")]
        Format::Webp => super::webp::insert_position(bytes),
        #[cfg(feature = "jxl")]
        Format::Jxl => super::jxl::insert_position(bytes),
        #[cfg(feature = "gif")]
        Format::Gif => super::gif::insert_position(bytes),
        #[cfg(feature = "exr")]
        Format::Exr => super::exr::insert_position(bytes),
        Format::Jpeg2000 | Format::Htj2k => super::jp2::insert_position(bytes),
        _ => None,
    };
    position.ok_or_else(|| Error::unsupported(CODEC, format!("adding EXIF to this {format:?} file")))
}

/// The container framing of an EXIF block holding `tiff`.
#[cfg_attr(
    not(any(feature = "jpeg", feature = "png", feature = "webp", feature = "jxl")),
    allow(unused_variables, reason = "only the container features use the arguments")
)]
pub(super) fn frame_exif(format: Format, tiff: &[u8]) -> Result<Vec<u8>> {
    let framed = match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => super::jpeg::frame_exif(tiff),
        #[cfg(feature = "png")]
        Format::Png => Some(super::png::frame_exif(tiff)),
        #[cfg(feature = "webp")]
        Format::Webp => Some(super::webp::frame_exif(tiff)),
        #[cfg(feature = "jxl")]
        Format::Jxl => super::jxl::frame_exif(tiff),
        #[cfg(feature = "exr")]
        Format::Exr => super::exr::frame_exif(tiff),
        Format::Jpeg2000 | Format::Htj2k => super::jp2::frame_exif(tiff),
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
        Format::Jpeg => super::jpeg::frame_xmp(xml),
        #[cfg(feature = "png")]
        Format::Png => Some(super::png::frame_xmp(xml)),
        #[cfg(feature = "webp")]
        Format::Webp => Some(super::webp::frame_xmp(xml)),
        #[cfg(feature = "jxl")]
        Format::Jxl => super::jxl::frame_xmp(xml),
        #[cfg(feature = "gif")]
        Format::Gif => Some(super::gif::frame_xmp(xml)),
        #[cfg(feature = "exr")]
        Format::Exr => super::exr::frame_xmp(xml),
        Format::Jpeg2000 | Format::Htj2k => super::jp2::frame_xmp(xml),
        _ => None,
    };
    framed.ok_or_else(|| Error::unsupported(CODEC, format!("an XMP packet of this size in {format:?} files")))
}

/// Fixes the container headers (sizes, flags, version) after blocks of a file of `old_len` bytes were cut out or added.
#[allow(
    clippy::unnecessary_wraps,
    clippy::needless_pass_by_ref_mut,
    reason = "only some of the fix-ups can fail or write"
)]
pub(super) fn finish(format: Format, out: &mut [u8], old_len: usize) -> Result<()> {
    match format {
        #[cfg(feature = "webp")]
        Format::Webp => super::webp::finish(out, old_len),
        #[cfg(feature = "gif")]
        Format::Gif => {
            if out.len() > old_len {
                super::gif::require_extensions(out);
            }
            Ok(())
        }
        #[cfg(feature = "exr")]
        Format::Exr => crate::codecs::exr_attributes::follow_header_size(out, old_len),
        _ => {
            let _ = (out, old_len);
            Ok(())
        }
    }
}
