//! The data of the laid out text: spans with their styles, chunks and the per-character offsets.

use alloc::sync::Arc;

use roxmltree::Node;

use super::spec::FontSpec;
use crate::codecs::svg::{
    build::Scope,
    props::Props,
    raster::Path,
    tree::{Fill, Stroke},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Anchor {
    #[default]
    Start,
    Middle,
    End,
}

/// Base direction and `unicode-bidi: bidi-override` of a span; shaping applies them to the whole chunk text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(super) struct BidiStyle {
    pub rtl: bool,
    pub force: bool,
}

impl BidiStyle {
    pub fn parse(direction: Option<&str>, unicode_bidi: Option<&str>) -> Self {
        Self {
            rtl: direction.map(str::trim) == Some("rtl"),
            force: matches!(unicode_bidi.map(str::trim), Some("bidi-override" | "isolate-override")),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Baseline {
    #[default]
    Auto,
    UseScript,
    NoChange,
    ResetSize,
    Ideographic,
    Alphabetic,
    Hanging,
    Mathematical,
    Central,
    Middle,
    TextAfterEdge,
    TextBeforeEdge,
    BeforeEdge,
    AfterEdge,
    Baseline,
}

impl Baseline {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "auto" => Self::Auto,
            "use-script" => Self::UseScript,
            "no-change" => Self::NoChange,
            "reset-size" => Self::ResetSize,
            "ideographic" => Self::Ideographic,
            "alphabetic" => Self::Alphabetic,
            "hanging" => Self::Hanging,
            "mathematical" => Self::Mathematical,
            "central" => Self::Central,
            "middle" => Self::Middle,
            "text-after-edge" => Self::TextAfterEdge,
            "text-before-edge" => Self::TextBeforeEdge,
            "before-edge" => Self::BeforeEdge,
            "after-edge" => Self::AfterEdge,
            "baseline" => Self::Baseline,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Shift {
    Baseline,
    Subscript,
    Superscript,
    Number(f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum LengthAdjust {
    #[default]
    Spacing,
    SpacingAndGlyphs,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum WritingMode {
    #[default]
    LeftToRight,
    TopToBottom,
}

#[derive(Clone)]
pub(super) struct DecorationStyle {
    pub fill: Option<Fill>,
    pub stroke: Option<Stroke>,
    pub stroke_first: bool,
    pub line_style: super::decoration::LineStyle,
    pub thickness: super::decoration::Extent,
    pub offset: super::decoration::Extent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Line {
    Underline,
    Overline,
    LineThrough,
}

impl Line {
    pub const ALL: [Self; 3] = [Self::Underline, Self::Overline, Self::LineThrough];

    pub fn keyword(self) -> &'static str {
        match self {
            Self::Underline => "underline",
            Self::Overline => "overline",
            Self::LineThrough => "line-through",
        }
    }
}

pub(super) struct SpanStyle {
    pub fill: Option<Fill>,
    pub stroke: Option<Stroke>,
    pub stroke_first: bool,
    pub font: FontSpec,
    pub size: f32,
    pub caps: super::transform::FontVariantCaps,
    pub transform: super::transform::TextTransform,
    pub features: Vec<super::features::FontFeature>,
    pub kerning: bool,
    pub bidi: BidiStyle,
    pub optical_sizing: bool,
    pub decoration: [Option<DecorationStyle>; 3],
    pub visible: bool,
    pub dominant: Baseline,
    pub alignment: Baseline,
    pub shifts: Vec<Shift>,
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub text_length: Option<f32>,
    pub length_adjust: LengthAdjust,
}

impl SpanStyle {
    pub(super) fn decoration(&self, line: Line) -> Option<&DecorationStyle> {
        self.decoration[line as usize].as_ref()
    }
}

pub(super) struct Span {
    pub start: usize,
    pub end: usize,
    pub style: Arc<SpanStyle>,
}

/// The geometry a `textPath` chunk follows.
pub(super) struct PathFlow {
    pub path: Path,
    pub start_offset: f32,
}

#[derive(Clone)]
pub(super) enum Flow {
    Linear,
    Path(Arc<PathFlow>),
}

pub(super) struct Chunk {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub anchor: Anchor,
    pub spans: Vec<Span>,
    pub flow: Flow,
    pub text: String,
    /// The span of every byte of `text`.
    span_of_byte: Vec<u32>,
    /// The index of the character of every byte of `text`.
    char_of_byte: Vec<u32>,
    chars: u32,
}

impl Chunk {
    pub fn new(x: Option<f32>, y: Option<f32>, anchor: Anchor, flow: Flow) -> Self {
        Self {
            x,
            y,
            anchor,
            spans: Vec::new(),
            flow,
            text: String::new(),
            span_of_byte: Vec::new(),
            char_of_byte: Vec::new(),
            chars: 0,
        }
    }

    pub fn push_char(&mut self, c: char, style: &Arc<SpanStyle>, new_span: bool) {
        let (start, len) = (self.text.len(), c.len_utf8());
        if new_span || self.spans.is_empty() {
            self.spans.push(Span {
                start,
                end: start + len,
                style: style.clone(),
            });
        } else if let Some(span) = self.spans.last_mut() {
            span.end += len;
        }
        let span = u32::try_from(self.spans.len() - 1).unwrap_or(u32::MAX);
        self.span_of_byte.extend(core::iter::repeat_n(span, len));
        self.char_of_byte.extend(core::iter::repeat_n(self.chars, len));
        self.chars += 1;
        self.text.push(c);
    }

    pub fn span_index(&self, byte: usize) -> Option<usize> {
        self.span_of_byte.get(byte).map(|i| *i as usize)
    }

    pub fn span_at(&self, byte: usize) -> Option<&Span> {
        self.spans.get(self.span_index(byte)?)
    }

    /// The number of characters before the byte offset.
    pub fn char_index(&self, byte: usize) -> usize {
        self.char_of_byte.get(byte).map_or(0, |i| *i as usize)
    }
}

/// One element of the text tree with its resolved properties.
pub(super) struct Frame<'a> {
    pub node: Node<'a, 'a>,
    pub props: Props<'a>,
    pub scope: Scope,
    pub shown: bool,
}

pub(super) struct Layout {
    pub chunks: Vec<Chunk>,
    pub dx: Vec<f32>,
    pub dy: Vec<f32>,
    pub rotate: Vec<f32>,
    pub writing_mode: WritingMode,
    pub anti_alias: bool,
    /// How far the arc length of a text path may be off, in user units.
    pub arclen_accuracy: f64,
}
