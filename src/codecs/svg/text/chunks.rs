//! Splits the content of a `text` element into chunks (runs that start at an absolute position) of spans (runs with
//! one style), and resolves the per-character positions, offsets and rotations.

use alloc::sync::Arc;

use roxmltree::Node;

use super::{
    features,
    model::{
        Anchor, Baseline, BidiStyle, Chunk, DecorationStyle, Flow, Frame, Layout, LengthAdjust, Line, SpanStyle,
        WritingMode,
    },
    resolve::{Walk, font_of, has_line, length_of, shifts_of},
    source::{Content, ElementKind, TextTree},
    transform::{FontVariantCaps, TextTransform},
};
use crate::{
    Result,
    codecs::svg::{
        attr::length_list,
        build::{self, Builder, Scope},
        props::Props,
        raster::Transform,
        refs::Slot,
        tree::{Fill, Stroke},
        units::{Axis, Units},
    },
};

#[derive(Clone, Copy, Default)]
struct CharPosition {
    x: Option<f32>,
    y: Option<f32>,
    dx: Option<f32>,
    dy: Option<f32>,
}

use super::decoration::Extent;

impl<'a> Builder<'a> {
    fn decoration_style(&mut self, frame: &Frame<'a>, in_clip: bool) -> Result<DecorationStyle> {
        let (fill, stroke) = self.span_paints(&frame.scope, frame.node, in_clip)?;
        let units = frame.scope.units();
        Ok(DecorationStyle {
            fill,
            stroke,
            stroke_first: frame.scope.style.stroke_first(),
            line_style: super::decoration::LineStyle::of(&frame.props),
            thickness: Extent::of(&frame.props, "text-decoration-thickness", &units),
            offset: Extent::of(&frame.props, "text-underline-offset", &units),
        })
    }

    pub(super) fn span_paints(
        &mut self,
        scope: &Scope,
        node: Node<'a, 'a>,
        in_clip: bool,
    ) -> Result<(Option<Fill>, Option<Stroke>)> {
        let style = &scope.style;
        if in_clip {
            let fill = Fill {
                paint: crate::codecs::svg::tree::Paint::Color(crate::codecs::svg::raster::Color::BLACK),
                opacity: 1.0,
                rule: style.clip_rule,
            };
            return Ok((Some(fill), None));
        }
        let fill = self
            .paint(&style.fill, scope, (node.id(), Slot::Fill))?
            .map(|paint| Fill {
                paint,
                opacity: style.fill_opacity,
                rule: crate::codecs::svg::raster::FillRule::Winding,
            });
        Ok((fill, self.stroke(scope, node, None)?))
    }

    fn decorations(&mut self, walk: &Walk<'_, 'a>, index: usize) -> Result<[Option<DecorationStyle>; 3]> {
        let mut out = [None, None, None];
        for line in Line::ALL {
            if !walk.chain(index).any(|p| has_line(p, line)) {
                continue;
            }
            let mut at = Some(index);
            let mut source = None;
            while let Some(i) = at {
                if i == 0 || walk.frames[i].as_ref().is_some_and(|f| has_line(&f.props, line)) {
                    source = Some(i);
                    break;
                }
                at = walk.tree.entries[i].parent;
            }
            if let Some(frame) = source.and_then(|i| walk.frames[i].as_ref()) {
                out[line as usize] = Some(self.decoration_style(frame, self.in_clip)?);
            }
        }
        Ok(out)
    }

    fn span_style(&mut self, walk: &Walk<'_, 'a>, index: usize) -> Result<Option<SpanStyle>> {
        let Some(frame) = walk.frames[index].as_ref() else {
            return Ok(None);
        };
        let size = frame.scope.style.font_size as f32;
        if size <= 0.0 {
            return Ok(None);
        }
        let (fill, stroke) = self.span_paints(&frame.scope, frame.node, self.in_clip)?;
        let mut dominant = walk
            .find(index, "dominant-baseline")
            .and_then(Baseline::parse)
            .unwrap_or_default();
        if dominant == Baseline::NoChange {
            let parent = walk.tree.entries[index].parent.unwrap_or(0);
            dominant = walk
                .find(parent, "dominant-baseline")
                .and_then(Baseline::parse)
                .unwrap_or_default();
        }
        let own_or_parent = |name: &str| {
            let own = frame.node.attribute(name);
            own.or_else(|| {
                let parent = walk.tree.entries[index].parent?;
                walk.element_node(parent)?.attribute(name)
            })
        };
        let alignment = walk
            .chain(index)
            .take(2)
            .filter_map(|p| p.get("alignment-baseline"))
            .find(|value| value.trim() != "inherit")
            .and_then(Baseline::parse)
            .unwrap_or_default();
        let kerning_zero = walk
            .find(index, "kerning")
            .is_some_and(|v| length_of(v).is_some_and(|l| l.number == 0.0));
        let kerning = !kerning_zero && walk.find(index, "font-kerning") != Some("none");
        let text_length = frame
            .node
            .attribute("textLength")
            .and_then(length_of)
            .map(|l| frame.scope.units().resolve(l, Axis::X) as f32)
            .filter(|n| *n >= 0.0);
        let length_adjust = match own_or_parent("lengthAdjust") {
            Some("spacingAndGlyphs") => LengthAdjust::SpacingAndGlyphs,
            _ => LengthAdjust::Spacing,
        };
        let optical_sizing = walk.find(index, "font-optical-sizing") != Some("none");
        let decoration = self.decorations(walk, index)?;
        let frame = walk.frames[index].as_ref().expect("checked above");
        Ok(Some(SpanStyle {
            fill,
            stroke,
            stroke_first: frame.scope.style.stroke_first(),
            font: font_of(walk, index, frame.scope.style.options.default_font_family.as_deref()),
            size,
            caps: FontVariantCaps::parse(
                walk.find(index, "font-variant-caps")
                    .or_else(|| walk.find(index, "font-variant")),
            ),
            transform: TextTransform::parse(walk.find(index, "text-transform")),
            features: features::resolve(&features::Sources {
                numeric: walk.find(index, "font-variant-numeric"),
                ligatures: walk.find(index, "font-variant-ligatures"),
                east_asian: walk.find(index, "font-variant-east-asian"),
                position: walk.find(index, "font-variant-position"),
                settings: walk.find(index, "font-feature-settings"),
            }),
            kerning,
            bidi: BidiStyle::parse(walk.find(index, "direction"), walk.find(index, "unicode-bidi")),
            optical_sizing,
            decoration,
            visible: frame.scope.style.visible,
            dominant,
            alignment,
            shifts: shifts_of(walk, index),
            letter_spacing: walk.find_length(index, "letter-spacing").unwrap_or(0.0),
            word_spacing: walk.find_length(index, "word-spacing").unwrap_or(0.0),
            text_length,
            length_adjust,
        }))
    }

    fn list_of(frame: &Frame<'a>, name: &str, axis: Axis) -> Option<Vec<f32>> {
        let text = frame.node.attribute(name)?;
        let units: Units = frame.scope.units();
        Some(
            length_list(text)
                .flatten()
                .map(|l| units.resolve(l, axis) as f32)
                .collect(),
        )
    }

    fn positions(walk: &Walk<'_, 'a>) -> Vec<CharPosition> {
        let total = walk.tree.char_count(0);
        let mut list = vec![CharPosition::default(); total];
        let mut offset = 0;
        // document order walk of the entries
        fn visit(walk: &Walk<'_, '_>, index: usize, offset: &mut usize, list: &mut [CharPosition]) {
            match &walk.tree.entries[index].content {
                Content::Text(text) => *offset += text.chars().count(),
                Content::Element { kind, .. } => {
                    if *kind != ElementKind::TextPath
                        && let Some(frame) = &walk.frames[index]
                    {
                        let count = walk.tree.char_count(index);
                        for (name, axis) in [("x", Axis::X), ("y", Axis::Y), ("dx", Axis::X), ("dy", Axis::Y)] {
                            if let Some(values) = Builder::list_of(frame, name, axis) {
                                for (i, v) in values.into_iter().take(count).enumerate() {
                                    let slot = &mut list[*offset + i];
                                    match name {
                                        "x" => slot.x = Some(v),
                                        "y" => slot.y = Some(v),
                                        "dx" => slot.dx = Some(v),
                                        _ => slot.dy = Some(v),
                                    }
                                }
                            }
                        }
                    }
                    for &child in &walk.tree.entries[index].children {
                        visit(walk, child, offset, list);
                    }
                }
            }
        }
        visit(walk, 0, &mut offset, &mut list);
        list
    }

    fn rotations(walk: &Walk<'_, 'a>) -> Vec<f32> {
        let mut list = vec![0.0; walk.tree.char_count(0)];
        let mut last = 0.0;
        let mut offset = 0;
        fn visit(walk: &Walk, index: usize, offset: &mut usize, last: &mut f32, list: &mut [f32]) {
            match &walk.tree.entries[index].content {
                Content::Text(text) => *offset += text.chars().count(),
                Content::Element { node, .. } => {
                    if let Some(angles) = node.attribute("rotate").and_then(number_list) {
                        for i in 0..walk.tree.char_count(index) {
                            if let Some(a) = angles.get(i) {
                                list[*offset + i] = *a;
                                *last = *a;
                            } else {
                                list[*offset + i] = *last;
                            }
                        }
                    }
                    for &child in &walk.tree.entries[index].children {
                        visit(walk, child, offset, last, list);
                    }
                }
            }
        }
        visit(walk, 0, &mut offset, &mut last, &mut list);
        list
    }

    /// Resolves the styles and positions of the text content and cuts it into chunks.
    pub(super) fn text_layout(&mut self, text: Node<'a, 'a>, scope: &Scope, tree: &TextTree<'a>) -> Result<Layout> {
        let outer: Vec<Props<'a>> = text
            .ancestors()
            .skip(1)
            .filter(Node::is_element)
            .map(|a| self.props(a))
            .collect();
        let mut frames: Vec<Option<Frame<'a>>> = Vec::with_capacity(tree.entries.len());
        for (index, entry) in tree.entries.iter().enumerate() {
            let Content::Element { node, .. } = &entry.content else {
                frames.push(None);
                continue;
            };
            let props = self.props(*node);
            let (scope, shown) = if index == 0 {
                (scope.clone(), true)
            } else {
                let parent = entry
                    .parent
                    .and_then(|p| frames[p].as_ref())
                    .map_or(scope, |f| &f.scope);
                let mut own = parent.clone();
                own.style.apply(&props, own.viewport);
                let shown = Self::is_shown(*node, &props, &own);
                (own, shown)
            };
            frames.push(Some(Frame {
                node: *node,
                props,
                scope,
                shown,
            }));
        }
        let walk = Walk { tree, frames, outer };
        let positions = Self::positions(&walk);
        let rotate = Self::rotations(&walk);
        let mut state = State {
            chars: 0,
            split: false,
            flow: Flow::Linear,
            chunks: Vec::new(),
        };
        self.collect(&walk, 0, &positions, &mut state)?;
        let writing_mode = match walk.find(0, "writing-mode") {
            Some("tb" | "tb-rl" | "vertical-rl" | "vertical-lr") => WritingMode::TopToBottom,
            _ => WritingMode::LeftToRight,
        };
        let anti_alias =
            scope
                .style
                .options
                .force_text_antialias
                .unwrap_or_else(|| match walk.find(0, "text-rendering") {
                    Some("optimizeSpeed") => false,
                    Some(_) => true,
                    None => !scope.style.options.aliased_text,
                });
        Ok(Layout {
            chunks: state.chunks,
            dx: positions.iter().map(|p| p.dx.unwrap_or(0.0)).collect(),
            dy: positions.iter().map(|p| p.dy.unwrap_or(0.0)).collect(),
            rotate,
            writing_mode,
            anti_alias,
            arclen_accuracy: Self::arclen_accuracy(text, scope),
        })
    }

    fn collect(
        &mut self,
        walk: &Walk<'_, 'a>,
        index: usize,
        positions: &[CharPosition],
        state: &mut State,
    ) -> Result<()> {
        for &child in &walk.tree.entries[index].children {
            match &walk.tree.entries[child].content {
                Content::Element { kind, .. } => {
                    if *kind == ElementKind::TextPath {
                        if let Some(flow) = self.text_flow_of(walk, child)? {
                            state.flow = flow;
                        } else {
                            state.chars += walk.tree.char_count(child);
                            continue;
                        }
                        state.split = true;
                    }
                    self.collect(walk, child, positions, state)?;
                    state.flow = Flow::Linear;
                    if *kind == ElementKind::TextPath {
                        state.split = true;
                    }
                }
                Content::Text(text) => self.collect_text(walk, index, text, positions, state)?,
            }
        }
        Ok(())
    }

    fn collect_text(
        &mut self,
        walk: &Walk<'_, 'a>,
        parent: usize,
        text: &str,
        positions: &[CharPosition],
        state: &mut State,
    ) -> Result<()> {
        let count = text.chars().count();
        if !walk.frames[parent].as_ref().is_some_and(|f| f.shown) {
            state.chars += count;
            return Ok(());
        }
        let Some(style) = self.span_style(walk, parent)? else {
            state.chars += count;
            return Ok(());
        };
        let style = Arc::new(style);
        let vertical = matches!(
            walk.find(0, "writing-mode"),
            Some("tb" | "tb-rl" | "vertical-rl" | "vertical-lr")
        );
        let anchor = match walk.find(parent, "text-anchor") {
            Some("middle") => Anchor::Middle,
            Some("end") => Anchor::End,
            _ => Anchor::Start,
        };
        let anchor = match anchor {
            Anchor::Start if style.bidi.rtl && !vertical => Anchor::End,
            Anchor::End if style.bidi.rtl && !vertical => Anchor::Start,
            other => other,
        };
        let mut new_span = true;
        let mut word_start = true;
        for original in text.chars() {
            let c = style.transform.apply(original, word_start);
            word_start = !original.is_alphanumeric();
            let position = positions.get(state.chars).copied().unwrap_or_default();
            let new_chunk = position.x.is_some() || position.y.is_some() || state.split || state.chunks.is_empty();
            state.split = false;
            if new_chunk {
                state
                    .chunks
                    .push(Chunk::new(position.x, position.y, anchor, state.flow.clone()));
            }
            if let Some(chunk) = state.chunks.last_mut() {
                chunk.push_char(c, &style, new_span || new_chunk);
            }
            new_span = false;
            state.chars += 1;
        }
        Ok(())
    }

    /// resvg measures text paths with an accuracy of half a unit of the final picture.
    fn arclen_accuracy(text: Node<'a, 'a>, scope: &Scope) -> f64 {
        let ts = text
            .ancestors()
            .filter(Node::is_element)
            .fold(Transform::identity(), |acc, node| {
                let own = build::transform_at_origin(
                    node.attribute("transform"),
                    node.attribute("transform-origin"),
                    scope.units(),
                );
                own.pre_concat(acc)
            });
        let (sx, sy) = (ts.sx.hypot(ts.kx), ts.ky.hypot(ts.sy));
        BASE_ARCLEN_ACCURACY / f64::from((sx * sy).sqrt().max(1.0))
    }

    fn text_flow_of(&mut self, walk: &Walk<'_, 'a>, index: usize) -> Result<Option<Flow>> {
        match walk.frames[index].as_ref() {
            Some(frame) => self.text_flow(frame.node, &frame.scope),
            None => Ok(None),
        }
    }

    fn is_shown(node: Node<'a, 'a>, props: &Props<'a>, scope: &Scope) -> bool {
        props.get("display") != Some("none")
            && crate::codecs::svg::build::conditions_pass(node, scope.style.options)
            && crate::codecs::svg::build::transform_at_origin(
                props.get("transform"),
                props.get("transform-origin"),
                scope.units(),
            )
            .is_valid()
    }
}

struct State {
    chars: usize,
    split: bool,
    flow: Flow,
    chunks: Vec<Chunk>,
}

/// A list of numbers separated by spaces and commas; `None` when an item is not a plain number.
fn number_list(text: &str) -> Option<Vec<f32>> {
    text.split([' ', ',', '\t', '\n', '\r'])
        .filter(|item| !item.is_empty())
        .map(|item| item.parse::<f32>().ok())
        .collect()
}

const BASE_ARCLEN_ACCURACY: f64 = 0.5;
