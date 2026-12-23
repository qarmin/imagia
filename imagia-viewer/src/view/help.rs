use zelazo::{
    app::Element,
    ir::{
        Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Overflow, Size, Style, Token, tokens::typography,
    },
};

use super::{HELP_KEY, covering, filled, inked};
use crate::{
    app::Msg,
    keys::{Action, Keymap},
};

const SHADE: &str = "#000000b0";
const INK: &str = "#ffffff";
const LINE: &str = "#808080";
const WIDTH: f32 = 520.0;
const NAME_WIDTH: f32 = 260.0;
const INTRODUCTION: [&str; 3] = [
    "Click on the 'i' at the bottom to toggle this screen.",
    "Click on the sun or the moon to change the shade of the window.",
    "Click on the bar at the bottom to jump to a picture in the folder, or hold and drag to go through all of them.",
];

/// A line of the help: what it does, the ways to do it besides keys, and the action whose keys are listed.
type Line = (&'static str, &'static [&'static str], Option<Action>);

const GROUPS: [&[Line]; 8] = [
    &[("Leave full screen or quit", &[], Some(Action::Escape))],
    &[
        ("Previous picture", &[], Some(Action::Previous)),
        ("Next picture", &[], Some(Action::Next)),
    ],
    &[
        ("Zoom in", &["Scroll up"], Some(Action::ZoomIn)),
        ("Zoom out", &["Scroll down"], Some(Action::ZoomOut)),
    ],
    &[
        ("Original size", &[], Some(Action::OriginalSize)),
        ("Best fit, original size if it fits", &[], Some(Action::FitBest)),
        ("Fit to borders", &[], Some(Action::FitStretch)),
    ],
    &[
        ("Presentation", &[], Some(Action::Present)),
        ("Shuffled presentation", &[], Some(Action::PresentShuffled)),
        ("Play the folder as a film", &[], Some(Action::PlayFolder)),
    ],
    &[
        ("Move the picture", &["Left mouse button"], Some(Action::Pan)),
        ("Full screen", &["Double click"], Some(Action::ToggleFullscreen)),
    ],
    &[
        ("Toggle antialiasing", &[], Some(Action::ToggleAntialias)),
        ("Automatic antialiasing", &[], Some(Action::AutomaticAntialias)),
    ],
    &[
        ("Move the picture to the trash", &[], Some(Action::Delete)),
        ("Copy the picture", &[], Some(Action::Copy)),
    ],
];

fn text(key: String, content: String) -> Element<Msg> {
    Element::text(key, content).style(Style {
        typography: Some(Token::new(typography::CAPTION)),
        ..inked(INK)
    })
}

fn column(gap: f32) -> LayoutStyle {
    LayoutStyle {
        direction: FlexDirection::Column,
        gap,
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

/// How to use the viewer, over the picture; the keys are those in effect.
pub fn overlay(keymap: &Keymap) -> Element<Msg> {
    let introduction = INTRODUCTION
        .iter()
        .enumerate()
        .map(|(index, line)| text(format!("help-{index}"), (*line).to_owned()));
    let groups = GROUPS.iter().enumerate().map(|(index, lines)| {
        Element::container(format!("help-group-{index}"))
            .layout(column(1.0))
            .with_children(lines.iter().map(|line| row(*line, keymap)))
    });
    let page = Element::container("help-page")
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(WIDTH),
                height: Dimension::Auto,
            },
            max_size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            padding: Edges::all(10.0),
            ..column(7.0)
        })
        .with_children(introduction)
        .child(Element::container("help-line").height(1.0).style(filled(LINE)))
        .with_children(groups);
    Element::container(HELP_KEY)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            align_items: Align::Center,
            justify: Justify::Start,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Scroll,
            ..covering()
        })
        .style(filled(SHADE))
        .child(page)
}

fn row((name, ways, action): Line, keymap: &Keymap) -> Element<Msg> {
    let mut ways: Vec<String> = ways.iter().map(|way| (*way).to_owned()).collect();
    ways.extend(action.map(|action| keymap.keys_of(action)).unwrap_or_default());
    Element::container(format!("help-row-{name}"))
        .child(text(format!("help-name-{name}"), name.to_owned()).width(NAME_WIDTH))
        .child(text(format!("help-keys-{name}"), ways.join("  or  ")))
}
