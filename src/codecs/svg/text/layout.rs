//! Placing the glyphs of the chunks: clusters, letter and word spacing, `textLength`, anchors, offsets, rotation,
//! baselines and decoration lines. Follows what resvg does (which follows Chrome) where the specification is vague.

use alloc::sync::Arc;
use std::collections::HashMap;

use unicode_script::{Script, UnicodeScript};

use super::{
    decoration::{Extent, LineStyle},
    fonts::{FontCache, Metrics, Resolved},
    model::{Anchor, Baseline, Chunk, Flow, Layout, LengthAdjust, Line, Shift, SpanStyle, WritingMode},
    path_flow,
    shape::{self, Glyph},
};
use crate::codecs::svg::raster::{Path, PathBuilder, Rect, Transform};

const APPROX_ZERO: f32 = 1.0e-6;
const QUARTER_TURN: f32 = 90.0;

pub(super) fn rotate_at(ts: Transform, degrees: f32, cx: f32, cy: f32) -> Transform {
    ts.pre_translate(cx, cy)
        .pre_concat(Transform::from_rotate(degrees))
        .pre_translate(-cx, -cy)
}

fn scale(ts: Transform, sx: f32, sy: f32) -> Transform {
    ts.pre_concat(Transform::from_scale(sx, sy))
}

pub(super) fn is_zero(v: f32) -> bool {
    v.abs() < APPROX_ZERO
}

#[derive(Clone)]
pub(super) struct PlacedGlyph {
    glyph_ts: Transform,
    pub id: u32,
    pub font: Arc<Resolved>,
    size: f32,
}

#[derive(Clone)]
pub(super) struct Cluster {
    pub byte_idx: usize,
    pub codepoint: char,
    /// The characters of the source text the cluster stands for (a ligature has several).
    pub chars: Vec<char>,
    pub width: f32,
    pub advance: f32,
    text_length_spacing: f32,
    ascent: f32,
    descent: f32,
    pub has_relative_shift: bool,
    glyphs: Vec<PlacedGlyph>,
    pub transform: Transform,
    path_transform: Transform,
    pub visible: bool,
}

impl Cluster {
    fn height(&self) -> f32 {
        self.ascent - self.descent
    }

    fn full_transform(&self) -> Transform {
        self.transform.pre_concat(self.path_transform)
    }
}

/// A glyph with the transform that maps its outline (font units, y up) to the user space of the text.
pub(super) struct DrawnGlyph {
    pub id: u32,
    pub font: Arc<Resolved>,
    pub transform: Transform,
}

pub(super) struct LaidSpan {
    pub style: Arc<SpanStyle>,
    pub glyphs: Vec<DrawnGlyph>,
    pub underline: Option<Path>,
    pub overline: Option<Path>,
    pub line_through: Option<Path>,
}

pub(super) struct Laid {
    pub spans: Vec<LaidSpan>,
    pub clusters: Vec<crate::codecs::svg::tree::TextCluster>,
    pub bbox: Option<Rect>,
}

fn form_cluster(glyphs: &[Glyph], text: &str, size: f32) -> Cluster {
    let (mut x, mut width, mut advance) = (0.0, 0.0f32, 0.0);
    let mut placed = Vec::with_capacity(glyphs.len());
    for glyph in glyphs {
        let sx = glyph.font.metrics.scale(size);
        placed.push(PlacedGlyph {
            glyph_ts: Transform::from_translate(x + glyph.dx as f32, -glyph.dy as f32),
            id: glyph.id,
            font: glyph.font.clone(),
            size,
        });
        x += glyph.width as f32;
        let glyph_width = glyph.width as f32 * sx;
        advance += glyph_width;
        width = width.max(glyph_width);
    }
    let first = &glyphs[0];
    Cluster {
        byte_idx: first.byte_idx,
        codepoint: shape::first_char(text, first.byte_idx),
        chars: text
            .get(first.byte_idx..first.byte_idx + first.cluster_len)
            .map_or_else(Vec::new, |t| t.chars().collect()),
        width,
        advance,
        text_length_spacing: 0.0,
        ascent: first.font.metrics.ascent(size),
        descent: first.font.metrics.descent(size),
        has_relative_shift: false,
        glyphs: placed,
        transform: Transform::identity(),
        path_transform: Transform::identity(),
        visible: true,
    }
}

fn clusters_of(chunk: &Chunk, fonts: &mut FontCache) -> Vec<Cluster> {
    let glyphs = shape::shape_chunk(chunk, fonts);
    shape::cluster_ranges(&glyphs)
        .into_iter()
        .filter_map(|(range, byte)| {
            let span = chunk.span_at(byte)?;
            Some(form_cluster(&glyphs[range], &chunk.text, span.style.size))
        })
        .collect()
}

fn script_supports_letter_spacing(script: Script) -> bool {
    !matches!(
        script,
        Script::Arabic
            | Script::Syriac
            | Script::Nko
            | Script::Manichaean
            | Script::Psalter_Pahlavi
            | Script::Mandaic
            | Script::Mongolian
            | Script::Phags_Pa
            | Script::Devanagari
            | Script::Bengali
            | Script::Gurmukhi
            | Script::Modi
            | Script::Sharada
            | Script::Syloti_Nagri
            | Script::Tirhuta
            | Script::Ogham
    )
}

fn is_word_separator(c: char) -> bool {
    matches!(
        c as u32,
        0x0020 | 0x00A0 | 0x1361 | 0x0001_0100 | 0x0001_0101 | 0x0001_039F | 0x0001_091F
    )
}

fn apply_letter_spacing(chunk: &Chunk, clusters: &mut [Cluster]) {
    if chunk.spans.iter().all(|s| is_zero(s.style.letter_spacing)) {
        return;
    }
    let count = clusters.len();
    for (i, cluster) in clusters.iter_mut().enumerate() {
        if !script_supports_letter_spacing(cluster.codepoint.script()) {
            continue;
        }
        let Some(span) = chunk.span_at(cluster.byte_idx) else {
            continue;
        };
        if i != count - 1 {
            cluster.advance += span.style.letter_spacing;
        }
        if cluster.advance < 0.0 || !cluster.advance.is_finite() {
            cluster.width = 0.0;
            cluster.advance = 0.0;
            cluster.glyphs.clear();
        }
    }
}

fn apply_word_spacing(chunk: &Chunk, clusters: &mut [Cluster]) {
    if chunk.spans.iter().all(|s| is_zero(s.style.word_spacing)) {
        return;
    }
    for cluster in clusters {
        if is_word_separator(cluster.codepoint)
            && let Some(span) = chunk.span_at(cluster.byte_idx)
        {
            cluster.advance += span.style.word_spacing;
        }
    }
}

fn apply_length_adjust(chunk: &Chunk, clusters: &mut [Cluster]) {
    let horizontal = matches!(chunk.flow, Flow::Linear);
    if chunk.spans.iter().all(|span| span.style.text_length.is_none()) {
        return;
    }
    let mut first_at: HashMap<usize, usize> = HashMap::new();
    for (i, cluster) in clusters.iter().enumerate().rev() {
        first_at.insert(cluster.byte_idx, i);
    }
    for span in &chunk.spans {
        let Some(target) = span.style.text_length else {
            continue;
        };
        let mut indexes: Vec<usize> = (span.start..span.end)
            .filter_map(|i| first_at.get(&i).copied())
            .collect();
        indexes.sort_unstable();
        indexes.dedup();
        if indexes.is_empty() {
            continue;
        }
        let width: f32 = indexes.iter().map(|i| clusters[*i].width).sum();
        if span.style.length_adjust == LengthAdjust::Spacing {
            let factor = if indexes.len() > 1 {
                (target - width) / (indexes.len() - 1) as f32
            } else {
                0.0
            };
            for i in indexes {
                clusters[i].advance = clusters[i].width + factor;
                clusters[i].text_length_spacing = factor;
            }
        } else {
            let factor = target / width;
            if factor < 0.001 {
                continue;
            }
            for i in indexes {
                clusters[i].transform = scale(clusters[i].transform, factor, 1.0);
                if !horizontal {
                    clusters[i].advance *= factor;
                    clusters[i].width *= factor;
                }
            }
        }
    }
}

fn apply_writing_mode(mode: WritingMode, clusters: &mut [Cluster]) {
    if mode != WritingMode::TopToBottom {
        return;
    }
    for cluster in clusters {
        let middle = f32::midpoint(cluster.ascent, cluster.descent);
        if unicode_vo::char_orientation(cluster.codepoint) == unicode_vo::Orientation::Upright {
            let ts = Transform::identity().pre_translate(0.0, middle);
            cluster.path_transform = rotate_at(ts, -QUARTER_TURN, cluster.width / 2.0, -middle);
            cluster.ascent = cluster.width / 2.0;
            cluster.descent = -cluster.width / 2.0;
        } else {
            cluster.transform = cluster.transform.pre_translate(0.0, middle);
        }
    }
}

pub(super) fn process_anchor(anchor: Anchor, width: f32) -> f32 {
    match anchor {
        Anchor::Start => 0.0,
        Anchor::Middle => -width / 2.0,
        Anchor::End => -width,
    }
}

/// The accumulated `dx` and `dy` of every cluster, in logical order.
pub(super) fn relative_shifts(
    layout: &Layout,
    chunk: &Chunk,
    offset: usize,
    clusters: &[Cluster],
) -> (Vec<(f32, f32)>, Vec<usize>) {
    let mut logical: Vec<usize> = (0..clusters.len()).collect();
    logical.sort_by_key(|&i| clusters[i].byte_idx);
    let mut shifts = vec![(0.0, 0.0); clusters.len()];
    let (mut sx, mut sy) = (0.0, 0.0);
    for &i in &logical {
        let cp = offset + chunk.char_index(clusters[i].byte_idx);
        sx += layout.dx.get(cp).copied().unwrap_or(0.0);
        sy += layout.dy.get(cp).copied().unwrap_or(0.0);
        shifts[i] = (sx, sy);
    }
    (shifts, logical)
}

fn place_horizontal(layout: &Layout, chunk: &Chunk, offset: usize, clusters: &mut [Cluster]) -> (f32, f32) {
    let (mut shifts, logical) = relative_shifts(layout, chunk, offset, clusters);
    let (first, last) = (logical[0], logical[logical.len() - 1]);
    if layout.writing_mode == WritingMode::TopToBottom {
        for shift in &mut shifts {
            *shift = (shift.1, -shift.0);
        }
    }
    for i in 1..clusters.len() {
        if shifts[i] != shifts[i - 1] {
            clusters[i].has_relative_shift = true;
        }
    }
    let (mut left, mut right, mut advance) = (f32::INFINITY, f32::NEG_INFINITY, 0.0);
    for (cluster, (shift_x, _)) in clusters.iter().zip(&shifts) {
        let start = advance + shift_x;
        let end = start + cluster.advance - cluster.text_length_spacing;
        left = left.min(start).min(end);
        right = right.max(start).max(end);
        advance += cluster.advance;
    }
    let mut x = shifts[first].0 - left + process_anchor(chunk.anchor, right - left);
    for (cluster, (shift_x, shift_y)) in clusters.iter_mut().zip(&shifts) {
        let cp = offset + chunk.char_index(cluster.byte_idx);
        cluster.transform = cluster.transform.pre_translate(x + shift_x, *shift_y);
        if let Some(angle) = layout.rotate.get(cp).copied()
            && !is_zero(angle)
        {
            cluster.transform = cluster.transform.pre_concat(Transform::from_rotate(angle));
            cluster.has_relative_shift = true;
        }
        x += cluster.advance;
    }
    (x + shifts[last].0, shifts[last].1)
}

fn baseline_shift(shifts: &[Shift], metrics: &Metrics, size: f32) -> f32 {
    shifts.iter().rev().fold(0.0, |acc, shift| match shift {
        Shift::Baseline => acc,
        Shift::Subscript => acc - metrics.subscript_offset(size),
        Shift::Superscript => acc + metrics.superscript_offset(size),
        Shift::Number(n) => acc + n,
    })
}

fn alignment_shift(alignment: Baseline, metrics: &Metrics, size: f32) -> f32 {
    match alignment {
        Baseline::Auto
        | Baseline::Baseline
        | Baseline::Alphabetic
        | Baseline::UseScript
        | Baseline::NoChange
        | Baseline::ResetSize => 0.0,
        Baseline::BeforeEdge | Baseline::TextBeforeEdge => metrics.ascent(size),
        Baseline::Middle => metrics.x_height(size) * 0.5,
        Baseline::Central => metrics.ascent(size) - metrics.height(size) * 0.5,
        Baseline::AfterEdge | Baseline::TextAfterEdge | Baseline::Ideographic => metrics.descent(size),
        Baseline::Hanging => metrics.ascent(size) * 0.8,
        Baseline::Mathematical => metrics.ascent(size) * 0.5,
    }
}

pub(super) fn resolve_baseline(style: &SpanStyle, metrics: &Metrics, mode: WritingMode) -> f32 {
    let mut shift = -baseline_shift(&style.shifts, metrics, style.size);
    if mode == WritingMode::LeftToRight {
        shift += if matches!(style.alignment, Baseline::Auto | Baseline::Baseline) {
            alignment_shift(style.dominant, metrics, style.size)
        } else {
            alignment_shift(style.alignment, metrics, style.size)
        };
    }
    shift
}

struct DecorationSpan {
    width: f32,
    transform: Transform,
}

fn decoration_spans(span_start: usize, span_end: usize, clusters: &[Cluster]) -> Vec<DecorationSpan> {
    let mut spans = Vec::new();
    let (mut started, mut width, mut transform) = (false, 0.0, Transform::identity());
    for cluster in clusters {
        let inside = cluster.byte_idx >= span_start && cluster.byte_idx < span_end;
        if inside {
            if started && cluster.has_relative_shift {
                started = false;
                spans.push(DecorationSpan { width, transform });
            }
            if started {
                width += cluster.advance;
            } else {
                width = cluster.advance;
                started = true;
                transform = cluster.transform;
            }
        } else if started {
            spans.push(DecorationSpan { width, transform });
            started = false;
        }
    }
    if started {
        spans.push(DecorationSpan { width, transform });
    }
    spans
}

fn decoration_path(
    dy: f32,
    thickness: f32,
    line_style: LineStyle,
    spans: &[DecorationSpan],
    transform: Transform,
) -> Option<Path> {
    let mut any = false;
    let mut builder = PathBuilder::new();
    for span in spans {
        if !(span.width > 0.0 && thickness > 0.0) {
            continue;
        }
        let mut run = PathBuilder::new();
        if !line_style.add_run(&mut run, span.width, thickness) {
            continue;
        }
        let Some(path) = run
            .finish()
            .and_then(|p| p.transform(span.transform.pre_translate(0.0, dy)))
        else {
            continue;
        };
        for segment in path.segments() {
            push_segment(&mut builder, segment);
        }
        any = true;
    }
    if !any {
        return None;
    }
    builder.finish()?.transform(transform)
}

fn push_segment(builder: &mut PathBuilder, segment: crate::codecs::svg::raster::Segment) {
    use crate::codecs::svg::raster::Segment;
    match segment {
        Segment::Move(p) => builder.move_to(p.x, p.y),
        Segment::Line(p) => builder.line_to(p.x, p.y),
        Segment::Quad(a, b) => builder.quad_to(a.x, a.y, b.x, b.y),
        Segment::Cubic(a, b, c) => builder.cubic_to(a.x, a.y, b.x, b.y, c.x, c.y),
        Segment::Close => builder.close(),
    }
}

fn decoration(
    line: Line,
    style: &SpanStyle,
    metrics: &Metrics,
    mode: WritingMode,
    spans: &[DecorationSpan],
    span_ts: Transform,
) -> Option<Path> {
    let dec = style.decoration(line)?;
    let line_style = dec.line_style;
    let size = style.size;
    let offset = match (line, mode) {
        (Line::Underline, WritingMode::LeftToRight) if dec.offset != Extent::Auto => {
            dec.offset.resolve(0.0, size) + metrics.underline_thickness(size) / 2.0
        }
        (Line::Underline, WritingMode::LeftToRight) => -metrics.underline_position(size),
        (Line::Underline, WritingMode::TopToBottom) => metrics.height(size) / 2.0,
        (Line::Overline, WritingMode::LeftToRight) => -metrics.ascent(size),
        (Line::Overline, WritingMode::TopToBottom) => -metrics.height(size) / 2.0,
        (Line::LineThrough, WritingMode::LeftToRight) => -metrics.line_through_position(size),
        (Line::LineThrough, WritingMode::TopToBottom) => 0.0,
    };
    decoration_path(
        offset,
        dec.thickness.resolve(metrics.underline_thickness(size), size),
        line_style,
        spans,
        span_ts,
    )
}

/// The union of the boxes (ascent to descent, advance wide) of the visible clusters of one span, before the span
/// moves them. The spans of a chunk only translate or turn them by a right angle, so the box is this one transformed.
fn clusters_box<'a>(clusters: impl Iterator<Item = &'a Cluster>) -> Option<Rect> {
    let mut bounds: Option<Rect> = None;
    for cluster in clusters.filter(|c| c.visible) {
        let advance = if cluster.advance <= 0.0 { 1.0 } else { cluster.advance };
        let Some(rect) = Rect::from_xywh(0.0, -cluster.ascent, advance, cluster.height()) else {
            continue;
        };
        let Some(placed) = rect.transform(cluster.full_transform()) else {
            continue;
        };
        bounds = Some(bounds.map_or(placed, |b| b.union(&placed)));
    }
    bounds
}

pub(super) fn layout_text(layout: &Layout, fonts: &mut FontCache) -> Laid {
    let mut spans = Vec::new();
    let mut cells = Vec::new();
    let mut bbox: Option<Rect> = None;
    let (mut char_offset, mut last_x, mut last_y) = (0usize, 0.0f32, 0.0f32);
    let union = |bbox: &mut Option<Rect>, r: Rect| *bbox = Some(bbox.map_or(r, |b| b.union(&r)));
    for chunk in &layout.chunks {
        let (x, y) = match chunk.flow {
            Flow::Linear => (chunk.x.unwrap_or(last_x), chunk.y.unwrap_or(last_y)),
            Flow::Path(_) => (0.0, 0.0),
        };
        let mut clusters = clusters_of(chunk, fonts);
        if clusters.is_empty() {
            char_offset += chunk.text.chars().count();
            continue;
        }
        apply_writing_mode(layout.writing_mode, &mut clusters);
        apply_letter_spacing(chunk, &mut clusters);
        apply_word_spacing(chunk, &mut clusters);
        apply_length_adjust(chunk, &mut clusters);
        let mut current = match &chunk.flow {
            Flow::Linear => place_horizontal(layout, chunk, char_offset, &mut clusters),
            Flow::Path(path) => path_flow::place(layout, chunk, char_offset, path, fonts, &mut clusters),
        };
        let mut text_ts = Transform::identity();
        if layout.writing_mode == WritingMode::TopToBottom && matches!(chunk.flow, Flow::Linear) {
            text_ts = rotate_at(text_ts, QUARTER_TURN, x, y);
        }
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); chunk.spans.len()];
        for (i, cluster) in clusters.iter().enumerate() {
            if let Some(index) = chunk.span_index(cluster.byte_idx) {
                members[index].push(i);
            }
        }
        for (span_index, span) in chunk.spans.iter().enumerate() {
            let Some(font) = fonts.select(&span.style.font) else {
                continue;
            };
            let style = &span.style;
            let metrics = &font.metrics;
            let dec_spans = if style.decoration.iter().any(Option::is_some) {
                let (lo, hi) = members[span_index]
                    .first()
                    .zip(members[span_index].last())
                    .map_or((0, 0), |(a, b)| (*a.min(b), *a.max(b) + 1));
                decoration_spans(span.start, span.end, &clusters[lo..hi])
            } else {
                Vec::new()
            };
            let mut span_ts = text_ts.pre_translate(x, y);
            if matches!(chunk.flow, Flow::Linear) {
                span_ts = span_ts.pre_translate(0.0, resolve_baseline(style, metrics, layout.writing_mode));
            }
            let make = |line| decoration(line, style, metrics, layout.writing_mode, &dec_spans, span_ts);
            let (underline, overline, line_through) =
                (make(Line::Underline), make(Line::Overline), make(Line::LineThrough));
            for path in [&underline, &overline, &line_through].into_iter().flatten() {
                if let Some(b) = path.compute_tight_bounds() {
                    union(&mut bbox, b);
                }
            }
            let local_box = clusters_box(members[span_index].iter().map(|i| &clusters[*i]));
            let Some(span_bounds) = local_box.and_then(|b| b.transform(span_ts)) else {
                continue;
            };
            union(&mut bbox, span_bounds);
            cells.extend(
                members[span_index]
                    .iter()
                    .map(|i| &clusters[*i])
                    .filter(|c| c.visible)
                    .flat_map(|c| {
                        let first = char_offset + chunk.text.get(..c.byte_idx).map_or(0, |head| head.chars().count());
                        let split = c.chars.len() > 1 && layout.writing_mode == WritingMode::LeftToRight;
                        let chars = if split { c.chars.clone() } else { vec![c.codepoint] };
                        let share = c.advance / chars.len() as f32;
                        let ts = span_ts.pre_concat(c.full_transform());
                        chars
                            .into_iter()
                            .enumerate()
                            .map(move |(k, ch)| crate::codecs::svg::tree::TextCluster {
                                ch,
                                index: first + k,
                                transform: ts.pre_translate(share * k as f32, 0.0),
                                advance: share,
                                ascent: c.ascent,
                                descent: -c.descent,
                            })
                    }),
            );
            let glyphs = members[span_index]
                .iter()
                .map(|i| &clusters[*i])
                .filter(|c| c.visible)
                .flat_map(|cluster| {
                    let cluster_ts = cluster.full_transform();
                    cluster.glyphs.iter().map(move |g| DrawnGlyph {
                        id: g.id,
                        font: g.font.clone(),
                        transform: span_ts
                            .pre_concat(cluster_ts)
                            .pre_concat(Transform::from_scale(
                                g.size / f32::from(g.font.metrics.units_per_em),
                                g.size / f32::from(g.font.metrics.units_per_em),
                            ))
                            .pre_concat(g.glyph_ts)
                            .pre_concat(Transform::from_scale(1.0, -1.0)),
                    })
                })
                .collect();
            spans.push(LaidSpan {
                style: style.clone(),
                glyphs,
                underline,
                overline,
                line_through,
            });
        }
        char_offset += chunk.text.chars().count();
        if layout.writing_mode == WritingMode::TopToBottom && matches!(chunk.flow, Flow::Linear) {
            current = (current.1, current.0);
        }
        last_x = x + current.0;
        last_y = y + current.1;
    }
    Laid {
        spans,
        clusters: cells,
        bbox,
    }
}
