use zelazo::{
    app::Element,
    ir::{Align, Dimension, Edges, Justify, LayoutStyle, Position, Size, Style, Token},
};

use super::{HINT_KEY, NOTICE_KEY, covering, inked};
use crate::app::{Msg, Notice};

const BACKGROUND: &str = "#202020e6";
const INK: &str = "#ffffff";
const NOTICE_SIZE: (f32, f32) = (128.0, 32.0);
const MARGIN: f32 = 4.0;

fn label(key: &'static str, text: &'static str, layout: LayoutStyle) -> Element<Msg> {
    Element::container(key)
        .layout(LayoutStyle {
            align_items: Align::Center,
            justify: Justify::Center,
            ..layout
        })
        .style(Style {
            fill: Some(Token::new(BACKGROUND)),
            ..Style::default()
        })
        .child(Element::text(format!("{key}-text"), text).style(inked(INK)))
}

pub fn copy(notice: Notice) -> Element<Msg> {
    let text = match notice {
        Notice::CopyStarted => "Copying...",
        Notice::CopyReady => "Copied",
        Notice::CopyFailed => "Copy failed",
    };
    let corner = LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            right: Some(MARGIN),
            bottom: Some(MARGIN),
            ..Edges::default()
        },
        size: Size {
            width: Dimension::Px(NOTICE_SIZE.0),
            height: Dimension::Px(NOTICE_SIZE.1),
        },
        ..LayoutStyle::default()
    };
    label(NOTICE_KEY, text, corner)
}

pub fn hint() -> Element<Msg> {
    let text = "Use the left mouse button to pan";
    let padded = LayoutStyle {
        padding: Edges::symmetric(6.0, 16.0),
        ..LayoutStyle::default()
    };
    Element::container("hint-place")
        .layout(LayoutStyle {
            align_items: Align::Center,
            justify: Justify::Center,
            ..covering()
        })
        .child(label(HINT_KEY, text, padded))
}
