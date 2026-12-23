use zelazo::{
    app::Element,
    ir::{Align, Dimension, Edges, LayoutStyle, Role, Size, Style, Token},
};

use super::{Palette, SLIDER_MARK, at, filled, inked};
use crate::{
    app::{BAR_HEIGHT, BarButton, Msg, Viewer},
    camera::Scaling,
    config::Shade,
    icons::Icon,
};

pub const SLIDER_KEY: &str = "slider";
const BUTTON_SIDE: f32 = 24.0;
const ICON_SIDE: u32 = 20;
const GAP: f32 = 4.0;
const SLIDER_MARGIN: f32 = 32.0;

impl BarButton {
    pub const fn key(self) -> &'static str {
        match self {
            Self::OriginalSize => "original-size",
            Self::FitBest => "fit-best",
            Self::FitStretch => "fit-stretch",
            Self::Shade => "shade",
            Self::Help => "toggle-help",
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::OriginalSize => "Original size",
            Self::FitBest => "Best fit",
            Self::FitStretch => "Fit to borders",
            Self::Shade => "Light or dark",
            Self::Help => "Help",
        }
    }
}

pub fn bar(viewer: &Viewer, colors: &'static Palette) -> Element<Msg> {
    let camera = &viewer.camera;
    let other_shade = match viewer.shade {
        Shade::Light => Icon::Dark,
        Shade::Dark => Icon::Light,
    };
    let fits = |scaling| camera.scaling() == scaling;
    let make = |which, icon, is_on| button(which, icon, is_on, colors);
    Element::container("bar")
        .layout(LayoutStyle {
            align_items: Align::Center,
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(BAR_HEIGHT),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .padding_xy(GAP, 0.0)
        .style(filled(colors.bar))
        .child(make(
            BarButton::OriginalSize,
            Icon::OriginalSize,
            camera.is_original_size(),
        ))
        .child(make(BarButton::FitBest, Icon::FitBest, fits(Scaling::FitBest)))
        .child(make(BarButton::FitStretch, Icon::FitStretch, fits(Scaling::FitStretch)))
        .child(slider(viewer, colors))
        .child(make(BarButton::Shade, other_shade, false))
        .child(Element::container("gap").width(GAP))
        .child(make(BarButton::Help, Icon::Help, viewer.help))
}

fn button(which: BarButton, icon: Icon, is_on: bool, colors: &'static Palette) -> Element<Msg> {
    let inset = (BUTTON_SIDE - ICON_SIDE as f32) / 2.0;
    let picture = Element::image(format!("{}-icon", which.key()), icon.source(ICON_SIDE))
        .layout(at(inset, inset, ICON_SIDE as f32, ICON_SIDE as f32))
        .style(inked(colors.ink));
    let style = if is_on {
        filled(colors.pressed)
    } else {
        filled(colors.bar)
    };
    Element::container(which.key())
        .role(Role::Button)
        .named(which.name())
        .width(BUTTON_SIDE)
        .height(BUTTON_SIDE)
        .style(style)
        .keeps_focus()
        .on_press(Msg::Button(which))
        .child(picture)
}

fn slider(viewer: &Viewer, colors: &'static Palette) -> Element<Msg> {
    let (window, _) = viewer.area();
    let buttons = 5.0 * BUTTON_SIDE + 3.0 * GAP;
    let width = (window - buttons - 2.0 * SLIDER_MARGIN).max(1.0);
    let mut slider = Element::container(SLIDER_KEY)
        .named("Pictures of the folder")
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(BUTTON_SIDE),
            },
            margin: Edges::symmetric(0.0, SLIDER_MARGIN),
            ..LayoutStyle::default()
        })
        .style(Style {
            border: Some(Token::new(colors.slider_edge)),
            ..Style::default()
        })
        .keeps_focus()
        .on_pointer_down(|press| Msg::Slid(press.x / press.width.max(1.0)))
        .on_drag(|drag| Msg::Slid(drag.x / drag.width.max(1.0)));
    if let Some(index) = viewer.index() {
        let place = (index as f32 + 0.5) / viewer.folder.len() as f32 * width;
        let pixel = 1.0 / viewer.scale;
        let place = (place * viewer.scale).floor() * pixel;
        slider = slider.child(
            Element::container("slider-mark")
                .layout(at(place, 0.0, pixel, BUTTON_SIDE))
                .style(filled(SLIDER_MARK)),
        );
    }
    slider
}
