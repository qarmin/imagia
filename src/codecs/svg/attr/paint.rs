//! `fill` and `stroke` values.

use super::{
    color::{Color, parse_color},
    scan::Scanner,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PaintFallback {
    None,
    CurrentColor,
    Color(Color),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Paint<'a> {
    None,
    Inherit,
    CurrentColor,
    Color(Color),
    FuncIri(&'a str, Option<PaintFallback>),
    ContextFill,
    ContextStroke,
}

const NONE: &str = "none";
const INHERIT: &str = "inherit";
const CURRENT_COLOR: &str = "currentColor";
const CONTEXT_FILL: &str = "context-fill";
const CONTEXT_STROKE: &str = "context-stroke";
const URL_OPEN: &str = "url(";

/// The id of `url(#id)`, with optional quotes and spaces; the scanner ends after the closing parenthesis.
fn func_iri<'a>(s: &mut Scanner<'a>) -> Option<&'a str> {
    s.skip_spaces();
    if !s.starts_with(URL_OPEN) {
        return None;
    }
    s.skip(URL_OPEN.len());
    s.skip_spaces();
    let quote = s.peek().filter(|c| matches!(c, b'\'' | b'"'));
    if quote.is_some() {
        s.skip(1);
        s.skip_spaces();
    }
    s.expect(b'#')?;
    let link = match quote {
        Some(q) => s.take_while(|c| c != q).trim_end(),
        None => s.take_while(|c| c != b' ' && c != b')'),
    };
    if link.is_empty() || link.contains(['\'', '"']) {
        return None;
    }
    s.skip_spaces();
    if let Some(q) = quote {
        s.expect(q)?;
        s.skip_spaces();
    }
    s.expect(b')')?;
    Some(link)
}

pub(crate) fn parse_paint(text: &str) -> Option<Paint<'_>> {
    let text = text.trim();
    match text {
        NONE => return Some(Paint::None),
        INHERIT => return Some(Paint::Inherit),
        CURRENT_COLOR => return Some(Paint::CurrentColor),
        CONTEXT_FILL => return Some(Paint::ContextFill),
        CONTEXT_STROKE => return Some(Paint::ContextStroke),
        _ => {}
    }
    if !text.starts_with(URL_OPEN) {
        return parse_color(text).map(Paint::Color);
    }
    let mut s = Scanner::new(text);
    let link = func_iri(&mut s)?;
    s.skip_spaces();
    if s.at_end() {
        return Some(Paint::FuncIri(link, None));
    }
    let fallback = match s.rest() {
        NONE => PaintFallback::None,
        CURRENT_COLOR => PaintFallback::CurrentColor,
        other => PaintFallback::Color(parse_color(other)?),
    };
    Some(Paint::FuncIri(link, Some(fallback)))
}
