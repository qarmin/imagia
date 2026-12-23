//! What the window looks like: the picture area with everything over it, the bar at the bottom.

mod bar;
mod help;
mod notices;
mod picture;

use zelazo::{
    app::Element,
    ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Position, Size, Style, Token},
    theme::Theme,
};

pub use self::picture::add_checkerboards;
use crate::{
    app::{Msg, Viewer},
    config::Shade,
};

pub const AREA_KEY: &str = "area";
pub const HELP_KEY: &str = "help";
pub const NOTICE_KEY: &str = "notice";
pub const HINT_KEY: &str = "hint";

/// The colours of emulsion as they come out on the screen.
struct Palette {
    background: &'static str,
    bar: &'static str,
    ink: &'static str,
    pressed: &'static str,
    slider_edge: &'static str,
}

const SLIDER_MARK: &str = "#aaaaaa";

const LIGHT: Palette = Palette {
    background: "#ededed",
    bar: "#ffffff",
    ink: "#1c1c1c",
    pressed: "#d1d1d1",
    slider_edge: "#d0d0d0",
};
const DARK: Palette = Palette {
    background: "#313131",
    bar: "#505050",
    ink: "#ffffff",
    pressed: "#797979",
    slider_edge: "#3c3c3c",
};

const fn palette(shade: Shade) -> &'static Palette {
    match shade {
        Shade::Light => &LIGHT,
        Shade::Dark => &DARK,
    }
}

pub fn theme(shade: Shade) -> Theme {
    match shade {
        Shade::Light => Theme::light(),
        Shade::Dark => Theme::dark(),
    }
}

fn filled(color: &'static str) -> Style {
    Style {
        fill: Some(Token::new(color)),
        ..Style::default()
    }
}

fn inked(color: &'static str) -> Style {
    Style {
        foreground: Some(Token::new(color)),
        ..Style::default()
    }
}

/// Out of the flow, at a place measured from the top left of the parent.
fn at(x: f32, y: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(x),
            top: Some(y),
            ..Edges::default()
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

/// Over the whole parent.
fn covering() -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(0.0),
            right: Some(0.0),
            bottom: Some(0.0),
            left: Some(0.0),
        },
        ..LayoutStyle::default()
    }
}

pub fn window(viewer: &Viewer) -> Element<Msg> {
    let colors = palette(viewer.shade);
    let keymap = viewer.keymap.clone();
    let mut area = picture::area(viewer);
    if viewer.hint {
        area = area.child(notices::hint());
    }
    if let Some(notice) = viewer.notice {
        area = area.child(notices::copy(notice));
    }
    if viewer.help {
        area = area.child(help::overlay(&viewer.keymap));
    }
    let mut root = Element::container("window")
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .fill()
        .style(filled(colors.background))
        .on_shortcut(move |key, modifiers| keymap.bound(key, modifiers).map(Msg::KeyDown))
        .on_key_up(|key, _| Some(Msg::KeyUp(key)))
        .on_files(|drop| Some(Msg::Files(drop.clone())))
        .child(area);
    if viewer.shows_bar() {
        root = root.child(bar::bar(viewer, colors));
    }
    root
}
