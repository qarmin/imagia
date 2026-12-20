//! Turning the text of a chunk into glyphs: bidirectional reordering, shaping (`HarfRust`) and font fallback.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use fontdb::ID;
use harfrust::{Buffer, Direction, Feature, ShapeOptions, ShapePlan, ShapePlanKey, ShaperFont, Tag};

use super::{
    fonts::{FontCache, Resolved},
    model::{BidiStyle, Chunk, SpanStyle},
    spec::{FontSpec, VariationSetting},
};

#[derive(Clone)]
pub(super) struct Glyph {
    pub id: u32,
    pub byte_idx: usize,
    pub cluster_len: usize,
    pub dx: i32,
    pub dy: i32,
    pub width: i32,
    pub font: Arc<Resolved>,
}

impl Glyph {
    fn is_missing(&self) -> bool {
        self.id == 0
    }
}

/// The variation settings a span uses at its size: `opsz` first (an explicit one overrides it).
pub(super) fn variations_for(style: &SpanStyle) -> Vec<VariationSetting> {
    let mut all = Vec::with_capacity(style.font.variations.len() + 1);
    if style.optical_sizing {
        all.push(VariationSetting::new(*b"opsz", style.size));
    }
    all.extend_from_slice(&style.font.variations);
    all
}

fn char_at(text: &str, byte: usize) -> char {
    text.get(byte..)
        .and_then(|rest| rest.chars().next())
        .unwrap_or('\u{fffd}')
}

fn shape_with_font(
    text: &str,
    font: &Arc<Resolved>,
    variations: &[VariationSetting],
    style: &SpanStyle,
    fonts: &mut FontCache,
) -> Option<Vec<Glyph>> {
    let instance = fonts.instance(font.id, variations)?;
    let (hr_font, plans) = (&instance.font, &mut instance.plans);
    let base = if style.bidi.rtl {
        unicode_bidi::Level::rtl()
    } else {
        unicode_bidi::Level::ltr()
    };
    let bidi = unicode_bidi::BidiInfo::new(text, Some(base));
    let paragraph = bidi.paragraphs.first()?;
    let (levels, runs) = if style.bidi.force {
        (vec![base; text.len()], vec![paragraph.range.clone()])
    } else {
        bidi.visual_runs(paragraph, paragraph.range.clone())
    };
    let shaper = ShaperFont::new(hr_font);
    let mut features = Vec::new();
    features.extend(style.caps.tags().iter().map(|tag| Feature::new(Tag::new(tag), 1, ..)));
    if !style.kerning {
        features.push(Feature::new(Tag::new(b"kern"), 0, ..));
    }
    features.extend(
        style
            .features
            .iter()
            .map(|&(tag, value)| Feature::new(Tag::new(&tag), value, ..)),
    );
    let mut glyphs = Vec::new();
    for run in &runs {
        let Some(sub_text) = text.get(run.clone()) else {
            continue;
        };
        if sub_text.is_empty() {
            continue;
        }
        let ltr = levels[run.start].is_ltr();
        let direction = if ltr {
            Direction::LeftToRight
        } else {
            Direction::RightToLeft
        };
        let mut buffer = Buffer::new();
        buffer.push_str(sub_text);
        buffer.set_direction(direction);
        buffer.guess_segment_properties();
        let key = ShapePlanKey::new(hr_font, buffer.script(), direction)
            .language(buffer.language())
            .features(&features);
        let plan = if let Some(index) = plans.iter().position(|plan| key.matches(plan)) {
            &plans[index]
        } else {
            plans.push(ShapePlan::new(
                hr_font,
                direction,
                buffer.script(),
                buffer.language(),
                &features,
            ));
            plans.last()?
        };
        harfrust::shape(
            &shaper,
            &mut buffer,
            ShapeOptions::new().features(&features).plan(Some(plan)),
        )
        .ok()?;
        let positions = buffer.glyph_positions();
        let infos = buffer.glyph_infos();
        for i in 0..buffer.len() {
            let (pos, info) = (positions[i], infos[i]);
            let start = info.cluster as usize;
            let end = if ltr { i.checked_add(1) } else { i.checked_sub(1) }
                .and_then(|neighbour| infos.get(neighbour))
                .map_or(sub_text.len(), |info| info.cluster as usize);
            glyphs.push(Glyph {
                id: info.glyph_id,
                byte_idx: run.start + start,
                cluster_len: end.saturating_sub(start),
                dx: pos.x_offset,
                dy: pos.y_offset,
                width: pos.x_advance,
                font: font.clone(),
            });
        }
    }
    Some(glyphs)
}

/// Shapes `text` with the face of a span, asking other faces for the characters it lacks.
fn shape_text(text: &str, font: &Arc<Resolved>, style: &SpanStyle, fonts: &mut FontCache) -> Vec<Glyph> {
    let variations = variations_for(style);
    let mut glyphs = shape_with_font(text, font, &variations, style, fonts).unwrap_or_default();
    let mut used: Vec<ID> = vec![font.id];
    while let Some(missing) = glyphs
        .iter()
        .find(|g| g.is_missing())
        .map(|g| char_at(text, g.byte_idx))
    {
        let Some(fallback) = fonts
            .fallback(missing, &used)
            .and_then(|id| fonts.resolve(id, &style.font.variations))
        else {
            break;
        };
        let replaced = shape_with_font(text, &fallback, &variations, style, fonts).unwrap_or_default();
        if replaced.iter().all(|g| !g.is_missing()) {
            glyphs = replaced;
            break;
        }
        // shaping with any face is assumed to give the same number of glyphs
        if glyphs.len() != replaced.len() {
            break;
        }
        for (glyph, new) in glyphs.iter_mut().zip(replaced) {
            if glyph.is_missing() && !new.is_missing() {
                *glyph = new;
            }
        }
        used.push(fallback.id);
    }
    glyphs
}

/// What decides the glyphs a span's text is shaped to; spans with the same key share one shaping run.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ShapeKey {
    font: FontSpec,
    caps: super::transform::FontVariantCaps,
    features: Vec<super::features::FontFeature>,
    kerning: bool,
    bidi: BidiStyle,
    optical_size: Option<u32>,
}

impl ShapeKey {
    fn of(style: &SpanStyle) -> Self {
        Self {
            font: style.font.clone(),
            caps: style.caps,
            features: style.features.clone(),
            kerning: style.kerning,
            bidi: style.bidi,
            optical_size: style.optical_sizing.then(|| style.size.to_bits()),
        }
    }
}

/// The glyphs shaped for one key, grouped by the span their text belongs to.
struct Shaped {
    glyphs: Vec<Glyph>,
    by_span: Vec<Vec<usize>>,
}

/// The glyphs of a chunk; spans with other faces overwrite whole clusters of the first run.
pub(super) fn shape_chunk(chunk: &Chunk, fonts: &mut FontCache) -> Vec<Glyph> {
    let mut glyphs: Vec<Glyph> = Vec::new();
    let mut first_key = None;
    let mut cache: HashMap<ShapeKey, Option<Shaped>> = HashMap::new();
    let mut at_byte: HashMap<usize, usize> = HashMap::new();
    for (span_index, span) in chunk.spans.iter().enumerate() {
        let Some(font) = fonts.select(&span.style.font) else {
            continue;
        };
        let key = ShapeKey::of(&span.style);
        if glyphs.is_empty() {
            glyphs = shape_text(&chunk.text, &font, &span.style, fonts);
            first_key = Some(key);
            at_byte.clear();
            continue;
        }
        if first_key.as_ref() == Some(&key) {
            continue;
        }
        let shaped = cache.entry(key).or_insert_with(|| {
            let all = shape_text(&chunk.text, &font, &span.style, fonts);
            let mut by_span = vec![Vec::new(); chunk.spans.len()];
            for (i, glyph) in all.iter().enumerate() {
                if let Some(index) = chunk.span_index(glyph.byte_idx) {
                    by_span[index].push(i);
                }
            }
            Some(Shaped { glyphs: all, by_span })
        });
        let Some(shaped) = shaped else { continue };
        overwrite(&mut glyphs, &mut at_byte, shaped, span_index);
    }
    glyphs
}

/// Replaces the glyphs of the clusters of one span by those shaped with its own face.
fn overwrite(glyphs: &mut Vec<Glyph>, at_byte: &mut HashMap<usize, usize>, shaped: &Shaped, span_index: usize) {
    let mut taken = HashSet::new();
    let mut iter = shaped.by_span[span_index].iter().map(|i| &shaped.glyphs[*i]);
    while let Some(new) = iter.next() {
        if at_byte.is_empty() {
            for (i, glyph) in glyphs.iter().enumerate().rev() {
                at_byte.insert(glyph.byte_idx, i);
            }
        }
        let Some(at) = at_byte.get(&new.byte_idx).copied().filter(|pos| !taken.contains(pos)) else {
            continue;
        };
        taken.insert(at);
        let previous = glyphs[at].cluster_len;
        if previous < new.cluster_len {
            for _ in 1..new.cluster_len {
                if at + 1 < glyphs.len() {
                    glyphs.remove(at + 1);
                }
            }
            at_byte.clear();
        } else if previous > new.cluster_len {
            for j in 1..previous {
                if let Some(extra) = iter.next() {
                    glyphs.insert((at + j).min(glyphs.len()), extra.clone());
                }
            }
            at_byte.clear();
        }
        glyphs[at] = new.clone();
    }
}

/// Ranges of consecutive glyphs of one cluster.
pub(super) fn cluster_ranges(glyphs: &[Glyph]) -> Vec<(std::ops::Range<usize>, usize)> {
    let mut ranges = Vec::new();
    let mut at = 0;
    while at < glyphs.len() {
        let byte = glyphs[at].byte_idx;
        let end = glyphs[at..]
            .iter()
            .position(|g| g.byte_idx != byte)
            .map_or(glyphs.len(), |n| at + n);
        ranges.push((at..end, byte));
        at = end;
    }
    ranges
}

pub(super) fn first_char(text: &str, byte: usize) -> char {
    char_at(text, byte)
}
