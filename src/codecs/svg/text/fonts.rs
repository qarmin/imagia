//! The fonts SVG text can use: a database of font files (the `fontdb` crate matches family, weight, style and
//! stretch) and, per rendered document, the faces loaded from it with their metrics, shaping plans and outlines.

use alloc::sync::Arc;
use std::{collections::HashMap, path::Path as FsPath, sync::OnceLock};

use fontdb::{Database, FaceInfo, Family, ID, Query, Source};
use skrifa::{
    DrawMemory, Tag,
    font::{Font, Variation},
};

use super::spec::{FontSpec, Generic, NamedFamily, VariationSetting};
use crate::codecs::svg::{
    pictures::Budget,
    raster::{Path, PathBuilder, Pixmap},
};

const MAX_SVG_GLYPH_DOCUMENT: usize = 1 << 24;
/// Decoded pictures of all bitmap and SVG glyphs of a document.
const MAX_GLYPH_PICTURE_BYTES: u64 = 1 << 29;
const MIN_UNITS_PER_EM: u16 = 16;
const MAX_UNITS_PER_EM: u16 = 16384;
/// Firefox: the x-height of a font that does not state one.
const X_HEIGHT_FALLBACK: f32 = 0.45;
const UNDERLINE_THICKNESS_DIVISOR: u16 = 12;
const UNDERLINE_POSITION_DIVISOR: i16 = 9;
const SUBSCRIPT_DIVISOR: f32 = 5.0;
const SUPERSCRIPT_DIVISOR: f32 = 3.0;

/// Font files that SVG `text` is drawn with. Without a set given to [`crate::Decode::svg_fonts`] the system fonts are
/// used.
#[derive(Clone, Debug)]
pub struct SvgFonts {
    db: Arc<Database>,
}

static SYSTEM: OnceLock<Arc<Database>> = OnceLock::new();
/// Sets handed to decoders live for the process, so that the decode options stay `Copy`.
static INTERNED: std::sync::Mutex<Vec<&'static SvgFonts>> = std::sync::Mutex::new(Vec::new());

impl Default for SvgFonts {
    fn default() -> Self {
        Self::system()
    }
}

impl SvgFonts {
    /// No fonts at all: text is not drawn until fonts are added.
    pub fn empty() -> Self {
        Self {
            db: Arc::new(Database::new()),
        }
    }

    /// The fonts installed on the system, scanned once per process.
    pub fn system() -> Self {
        let db = SYSTEM.get_or_init(|| {
            let mut db = Database::new();
            db.load_system_fonts();
            choose_generic_families(&mut db);
            Arc::new(db)
        });
        Self { db: db.clone() }
    }

    pub fn with_dir(mut self, dir: impl AsRef<FsPath>) -> Self {
        Arc::make_mut(&mut self.db).load_fonts_dir(dir);
        self
    }

    pub fn with_file(mut self, file: impl AsRef<FsPath>) -> Self {
        let _ = Arc::make_mut(&mut self.db).load_font_file(file);
        self
    }

    /// A font file held in memory (TTF, OTF or a collection).
    pub fn with_data(mut self, data: Vec<u8>) -> Self {
        Arc::make_mut(&mut self.db).load_font_data(data);
        self
    }

    /// The family names the generic `serif`, `sans-serif`, `cursive`, `fantasy` and `monospace` stand for.
    pub fn with_generic_families(
        mut self,
        serif: &str,
        sans_serif: &str,
        cursive: &str,
        fantasy: &str,
        monospace: &str,
    ) -> Self {
        let db = Arc::make_mut(&mut self.db);
        db.set_serif_family(serif);
        db.set_sans_serif_family(sans_serif);
        db.set_cursive_family(cursive);
        db.set_fantasy_family(fantasy);
        db.set_monospace_family(monospace);
        self
    }

    #[doc(hidden)]
    pub fn interned(&self) -> &'static Self {
        let mut all = INTERNED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(found) = all.iter().find(|f| Arc::ptr_eq(&f.db, &self.db)) {
            return found;
        }
        let leaked: &'static Self = Box::leak(Box::new(self.clone()));
        all.push(leaked);
        leaked
    }

    pub fn is_empty(&self) -> bool {
        self.db.is_empty()
    }

    /// Loads a font under `family`; `weights` (one entry each) and `style` override what the file says.
    pub(super) fn add_face(&mut self, family: &str, weights: &[u16], style: Option<fontdb::Style>, data: Vec<u8>) {
        let db = Arc::make_mut(&mut self.db);
        let source = Source::Binary(Arc::new(data));
        let ids = db.load_font_source(source.clone());
        let mut faces: Vec<FaceInfo> = ids.iter().filter_map(|&id| db.face(id).cloned()).collect();
        for id in ids {
            db.remove_face(id);
        }
        if faces.is_empty() {
            faces.extend(nameless_face(source));
        }
        for mut info in faces {
            info.families = vec![(family.to_owned(), fontdb::Language::English_UnitedStates)];
            if let Some(style) = style {
                info.style = style;
            }
            if weights.is_empty() {
                db.push_face_info(info);
                continue;
            }
            for &weight in weights {
                db.push_face_info(FaceInfo {
                    weight: fontdb::Weight(weight),
                    ..info.clone()
                });
            }
        }
    }
}

/// A usable font that `fontdb` refuses because subsetting took its family or PostScript name.
fn nameless_face(source: Source) -> Option<FaceInfo> {
    let Source::Binary(data) = &source else { return None };
    metrics_of(&Font::new(data.clone(), 0)?)?;
    Some(FaceInfo {
        id: ID::dummy(),
        source,
        index: 0,
        families: Vec::new(),
        post_script_name: String::new(),
        style: fontdb::Style::Normal,
        weight: fontdb::Weight::NORMAL,
        stretch: fontdb::Stretch::Normal,
        monospaced: false,
    })
}

/// Installed families that commonly stand for the CSS generic families, the best known first.
const SERIF_CANDIDATES: &[&str] = &[
    "Noto Serif",
    "DejaVu Serif",
    "Liberation Serif",
    "Times New Roman",
    "Nimbus Roman",
    "FreeSerif",
];
const SANS_CANDIDATES: &[&str] = &[
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "Arial",
    "Nimbus Sans",
    "FreeSans",
    "Helvetica",
];
const MONO_CANDIDATES: &[&str] = &[
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Courier New",
    "Nimbus Mono PS",
    "FreeMono",
];
const CURSIVE_CANDIDATES: &[&str] = &["Comic Sans MS", "URW Chancery L", "Z003", "Comic Neue"];
const FANTASY_CANDIDATES: &[&str] = &["Impact", "Papyrus", "Fantasque Sans Mono"];

fn choose_generic_families(db: &mut Database) {
    let installed = |name: &str| {
        db.faces()
            .any(|face| face.families.iter().any(|(family, _)| family == name))
    };
    let pick = |candidates: &[&'static str]| candidates.iter().copied().find(|name| installed(name));
    let (serif, sans, mono, cursive, fantasy) = (
        pick(SERIF_CANDIDATES),
        pick(SANS_CANDIDATES),
        pick(MONO_CANDIDATES),
        pick(CURSIVE_CANDIDATES),
        pick(FANTASY_CANDIDATES),
    );
    if let Some(family) = serif {
        db.set_serif_family(family);
    }
    if let Some(family) = sans {
        db.set_sans_serif_family(family);
    }
    if let Some(family) = mono {
        db.set_monospace_family(family);
    }
    if let Some(family) = cursive {
        db.set_cursive_family(family);
    }
    if let Some(family) = fantasy {
        db.set_fantasy_family(family);
    }
}

/// A face with the metrics the layout needs, in font units.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub units_per_em: u16,
    pub ascent: i16,
    pub descent: i16,
    pub x_height: u16,
    pub underline_position: i16,
    pub underline_thickness: u16,
    pub line_through_position: i16,
    pub subscript_offset: i16,
    pub superscript_offset: i16,
}

impl Metrics {
    pub fn scale(&self, font_size: f32) -> f32 {
        font_size / f32::from(self.units_per_em)
    }

    pub fn ascent(&self, size: f32) -> f32 {
        f32::from(self.ascent) * self.scale(size)
    }

    pub fn descent(&self, size: f32) -> f32 {
        f32::from(self.descent) * self.scale(size)
    }

    pub fn height(&self, size: f32) -> f32 {
        self.ascent(size) - self.descent(size)
    }

    pub fn x_height(&self, size: f32) -> f32 {
        f32::from(self.x_height) * self.scale(size)
    }

    pub fn underline_position(&self, size: f32) -> f32 {
        f32::from(self.underline_position) * self.scale(size)
    }

    pub fn underline_thickness(&self, size: f32) -> f32 {
        f32::from(self.underline_thickness) * self.scale(size)
    }

    pub fn line_through_position(&self, size: f32) -> f32 {
        f32::from(self.line_through_position) * self.scale(size)
    }

    pub fn subscript_offset(&self, size: f32) -> f32 {
        f32::from(self.subscript_offset) * self.scale(size)
    }

    pub fn superscript_offset(&self, size: f32) -> f32 {
        f32::from(self.superscript_offset) * self.scale(size)
    }
}

/// A face together with its metrics at one variation setting.
pub struct Resolved {
    pub id: ID,
    pub metrics: Metrics,
}

pub struct Instance {
    pub font: Font,
    pub plans: Vec<harfrust::ShapePlan>,
    outlines: HashMap<u32, Option<Path>>,
    bitmaps: HashMap<u32, Option<Arc<GlyphBitmap>>>,
    /// Whether the font has any colour glyph source (`COLR`, bitmap strikes, `SVG `).
    pub colorful: bool,
}

impl FontCache {
    /// The SVG document of a glyph (`SVG ` table), inflated.
    pub fn svg_document(&mut self, id: ID, variations: &[VariationSetting], glyph: u32) -> Option<Vec<u8>> {
        use skrifa::raw::TableProvider;
        let instance = self.instance(id, variations)?;
        let data = instance
            .font
            .tables()
            .svg()
            .ok()?
            .glyph_data(skrifa::GlyphId::new(glyph))?;
        if crate::codecs::gzip::has_magic(data) {
            return crate::codecs::gzip::gunzip(data, MAX_SVG_GLYPH_DOCUMENT).ok();
        }
        Some(data.to_vec())
    }

    /// The embedded picture of a glyph, if the font has one.
    pub fn bitmap(&mut self, id: ID, variations: &[VariationSetting], glyph: u32) -> Option<Arc<GlyphBitmap>> {
        let instance = self.instance(id, variations).filter(|i| i.colorful)?;
        if let Some(known) = instance.bitmaps.get(&glyph) {
            return known.clone();
        }
        let font = instance.font.clone();
        let bitmap = bitmap_glyph(&font, glyph, &mut self.pictures).map(Arc::new);
        self.instance(id, variations)?.bitmaps.insert(glyph, bitmap.clone());
        bitmap
    }
}

struct Loaded {
    font: Font,
    instances: HashMap<Vec<VariationSetting>, Instance>,
}

pub struct FontCache {
    fonts: SvgFonts,
    loaded: HashMap<ID, Option<Loaded>>,
    resolved: HashMap<FontSpec, Option<Arc<Resolved>>>,
    pub pictures: Budget,
}

fn skrifa_variation(v: VariationSetting) -> Variation {
    Variation::new(Tag::from_be_bytes(v.tag), v.value())
}

impl FontCache {
    pub fn new(fonts: SvgFonts) -> Self {
        Self {
            fonts,
            loaded: HashMap::new(),
            resolved: HashMap::new(),
            pictures: Budget::new(MAX_GLYPH_PICTURE_BYTES),
        }
    }

    fn load(&mut self, id: ID) -> Option<&mut Loaded> {
        let db = &self.fonts.db;
        self.loaded
            .entry(id)
            .or_insert_with(|| {
                let (source, index) = db.face_source(id)?;
                let font = match source {
                    Source::Binary(data) | Source::SharedFile(_, data) => Font::new(data, index),
                    Source::File(_) => db.with_face_data(id, |data, index| Font::new(data.to_vec(), index))?,
                }?;
                Some(Loaded {
                    font,
                    instances: HashMap::new(),
                })
            })
            .as_mut()
    }

    /// The face for a font specification, its metrics fixed (`None` when nothing matches or the face is unusable).
    pub fn select(&mut self, spec: &FontSpec) -> Option<Arc<Resolved>> {
        if let Some(found) = self.resolved.get(spec) {
            return found.clone();
        }
        let found = self.query(spec).and_then(|id| self.resolve(id, &spec.variations));
        self.resolved.insert(spec.clone(), found.clone());
        found
    }

    fn query(&self, spec: &FontSpec) -> Option<ID> {
        let mut families: Vec<Family> = spec
            .families
            .iter()
            .map(|family| match family {
                NamedFamily::Generic(Generic::Serif) => Family::Serif,
                NamedFamily::Generic(Generic::SansSerif) => Family::SansSerif,
                NamedFamily::Generic(Generic::Cursive) => Family::Cursive,
                NamedFamily::Generic(Generic::Fantasy) => Family::Fantasy,
                NamedFamily::Generic(Generic::Monospace) => Family::Monospace,
                NamedFamily::Name(name) => Family::Name(name),
            })
            .collect();
        families.push(Family::Serif);
        self.fonts.db.query(&Query {
            families: &families,
            weight: fontdb::Weight(spec.weight),
            stretch: spec.stretch.into(),
            style: spec.style.into(),
        })
    }

    /// A face that has a glyph for `c` and looks like the first of `used`.
    pub fn fallback(&self, c: char, used: &[ID]) -> Option<ID> {
        let db = &self.fonts.db;
        let base = db.face(*used.first()?)?;
        db.faces().find_map(|face| {
            if used.contains(&face.id)
                || (base.style != face.style && base.weight != face.weight && base.stretch != face.stretch)
            {
                return None;
            }
            let has_glyph = db
                .with_face_data(face.id, |data, index| {
                    let font = skrifa::FontRef::from_index(data, index).ok()?;
                    skrifa::charmap::Charmap::new(&font).map(c)
                })
                .flatten()
                .is_some();
            has_glyph.then_some(face.id)
        })
    }

    pub fn resolve(&mut self, id: ID, variations: &[VariationSetting]) -> Option<Arc<Resolved>> {
        let instance = self.instance(id, variations)?;
        let metrics = metrics_of(&instance.font)?;
        Some(Arc::new(Resolved { id, metrics }))
    }

    pub fn instance(&mut self, id: ID, variations: &[VariationSetting]) -> Option<&mut Instance> {
        let loaded = self.load(id)?;
        let key: Vec<VariationSetting> = loaded
            .font
            .axes()
            .filter(variations.iter().copied().map(skrifa_variation))
            .map(|v| VariationSetting::new(v.tag.to_be_bytes(), v.value))
            .collect();
        if !loaded.instances.contains_key(&key) {
            let font = if key.is_empty() {
                loaded.font.clone()
            } else {
                loaded
                    .font
                    .instance_builder()
                    .variations(key.iter().copied().map(skrifa_variation))
                    .build()
            };
            loaded.instances.insert(
                key.clone(),
                Instance {
                    colorful: has_color_sources(&font),
                    font,
                    plans: Vec::new(),
                    outlines: HashMap::new(),
                    bitmaps: HashMap::new(),
                },
            );
        }
        loaded.instances.get_mut(&key)
    }

    /// The outline of a glyph in font units, y up.
    pub fn outline(&mut self, id: ID, variations: &[VariationSetting], glyph: u32) -> Option<Path> {
        let instance = self.instance(id, variations)?;
        instance
            .outlines
            .entry(glyph)
            .or_insert_with(|| draw_outline(&instance.font, glyph))
            .clone()
    }
}

/// An embedded colour picture of a glyph (`sbix`, `CBDT`) of the largest strike.
pub struct GlyphBitmap {
    pub pixmap: Arc<Pixmap>,
    /// The font units of the glyph per pixel of the picture.
    pub pixel_size: f32,
    /// The lower left corner of the picture in pixels from the glyph origin, y up.
    pub left: f32,
    pub bottom: f32,
}

fn has_color_sources(font: &Font) -> bool {
    !font.color_glyphs().is_empty() || !font.bitmap_strikes().is_empty() || font.tables().svg_data().is_some()
}

fn bitmap_glyph(font: &Font, glyph: u32, pictures: &mut Budget) -> Option<GlyphBitmap> {
    use skrifa::raw::model::glyph::bitmap::{Origin, Pixels};
    let found = font.bitmap_strikes().select_bitmap(skrifa::GlyphId::new(glyph), None)?;
    let pixmap = match found.pixels() {
        Pixels::Png(bytes) => pictures.decode(bytes)?,
        Pixels::Bgra(bgra) => {
            let mut pixmap = Pixmap::new(bgra.width(), bgra.height())?;
            for (dst, src) in pixmap
                .data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(bgra.data().as_chunks::<4>().0)
            {
                *dst = [src[2], src[1], src[0], src[3]];
            }
            pixmap
        }
        Pixels::Mask(_) => return None,
    };
    let height = pixmap.height() as f32;
    let top_or_bottom = found.inner_y_bearing() as f32;
    let bottom = match found.origin() {
        Origin::BottomLeft => top_or_bottom,
        Origin::TopLeft => top_or_bottom - height,
    };
    Some(GlyphBitmap {
        pixmap: Arc::new(pixmap),
        pixel_size: f32::from(font.metrics().raw_units_per_em) / f32::from(found.ppem_y().max(1)),
        left: found.inner_x_bearing() as f32,
        bottom,
    })
}

struct Sink(PathBuilder);

impl skrifa::PathSink for Sink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

pub(super) fn draw_outline(font: &Font, glyph: u32) -> Option<Path> {
    let outline = font.outline_glyphs().get(skrifa::GlyphId::new(glyph))?;
    let mut sink = Sink(PathBuilder::new());
    outline
        .draw(
            &skrifa::font::glyph::outline::DrawOptions::default(),
            DrawMemory::Scratch,
            &mut sink,
        )
        .ok()?;
    sink.0.finish()
}

fn metrics_of(font: &Font) -> Option<Metrics> {
    let metrics = font.metrics();
    if !(MIN_UNITS_PER_EM..=MAX_UNITS_PER_EM).contains(&metrics.raw_units_per_em) {
        return None;
    }
    let units_per_em = metrics.raw_units_per_em;
    let line = metrics.h_line().unwrap_or_default();
    let (ascent, descent) = (line.ascender.to_f32(), line.descender.to_f32());
    let x_height = metrics
        .x_height
        .map(skrifa::raw::types::F48Dot16::to_f32)
        .filter(|x| *x > 0.0)
        .and_then(|x| u16::try_from(x.round() as i32).ok())
        .filter(|x| *x > 0)
        .or_else(|| {
            u16::try_from(((ascent - descent) * X_HEIGHT_FALLBACK).round() as i32)
                .ok()
                .filter(|x| *x > 0)
        })?;
    let style = font.style_metrics();
    let line_through_position = match style.strike_through {
        Some(m) => m.position.to_f32().round() as i16,
        None => (x_height / 2) as i16,
    };
    let default_thickness = (units_per_em / UNDERLINE_THICKNESS_DIVISOR).max(1);
    let (underline_position, underline_thickness) = match style.underline {
        Some(m) => {
            let thickness = u16::try_from(m.thickness.to_f32().round() as i32)
                .ok()
                .filter(|t| *t > 0)
                .unwrap_or(default_thickness);
            (m.position.to_f32().round() as i16, thickness)
        }
        None => (-(units_per_em as i16) / UNDERLINE_POSITION_DIVISOR, default_thickness),
    };
    let subscript_offset = match style.subscript {
        Some(m) => m.y_offset.to_f32().round() as i16,
        None => (f32::from(units_per_em) / SUBSCRIPT_DIVISOR).round() as i16,
    };
    let superscript_offset = match style.superscript {
        Some(m) => m.y_offset.to_f32().round() as i16,
        None => (f32::from(units_per_em) / SUPERSCRIPT_DIVISOR).round() as i16,
    };
    Some(Metrics {
        units_per_em,
        ascent: ascent.round() as i16,
        descent: descent.round() as i16,
        x_height,
        underline_position,
        underline_thickness,
        line_through_position,
        subscript_offset,
        superscript_offset,
    })
}
