//! The picture and the checkerboard that shows through it, laid on whole pixels of the screen.

use zelazo::{
    app::Element,
    assets::{Rgba8Image, SharedAssets},
    ir::{Cursor, LayoutStyle, Overflow, Style},
};

use super::{AREA_KEY, at};
use crate::{
    app::{Msg, Shown, Viewer},
    camera::Placement,
    config::Shade,
    tiles::{Tile, Tiles},
};

/// Pixels of the screen to a side of a square of the checkerboard.
const CELL: f32 = 12.0;
/// The checkerboard in squares: enough for a screen of 12288 by 7680 pixels.
const BOARD: (u32, u32) = (1024, 640);

const fn board_name(shade: Shade) -> &'static str {
    match shade {
        Shade::Light => "checkerboard-light",
        Shade::Dark => "checkerboard-dark",
    }
}

const fn cells(shade: Shade) -> [u8; 2] {
    match shade {
        Shade::Light => [192, 251],
        Shade::Dark => [70, 93],
    }
}

/// Both checkerboards, one texel to a square.
pub fn add_checkerboards(assets: &SharedAssets) {
    for shade in [Shade::Light, Shade::Dark] {
        let [first, second] = cells(shade);
        let (width, height) = BOARD;
        let squares = (0..height).flat_map(|y| (0..width).map(move |x| (x + y) % 2 == 0));
        let data = squares.flat_map(|is_first| {
            let gray = if is_first { first } else { second };
            [gray, gray, gray, u8::MAX]
        });
        assets.replace(
            board_name(shade),
            Rgba8Image {
                width,
                height,
                data: data.collect(),
            },
        );
    }
}

pub fn area(viewer: &Viewer) -> Element<Msg> {
    let mut area = Element::container(AREA_KEY)
        .layout(LayoutStyle {
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .grow()
        .on_pointer_down(|press| Msg::PointerDown { clicks: press.clicks })
        .on_drag(|drag| Msg::Dragged {
            dx: drag.dx,
            dy: drag.dy,
        })
        .on_context_menu(|_| Msg::SecondaryPress)
        .on_context_release(Msg::SecondaryRelease)
        .on_pinch(|pinch| Msg::Zoomed {
            x: pinch.x,
            y: pinch.y,
            factor: pinch.scale,
        })
        .wheel_zooms();
    if viewer.key_pan.is_on() {
        area = area
            .on_pointer_move(|x, y| Msg::PointerMoved { x, y })
            .cursor(Cursor::Grabbing);
    }
    if let (Shown::Picture { tiles, .. }, Some(placement)) = (&viewer.shown, viewer.camera.placement()) {
        if tiles.translucent {
            area = area.child(board(viewer, placement));
        }
        let smooth = viewer.drawing.is_some() || viewer.antialias.is_smooth(viewer.camera.zoom());
        let detail = viewer
            .drawing
            .as_ref()
            .and_then(|drawing| drawing.detail(&viewer.camera));
        area = area.with_children(match detail {
            Some((tiles, placement)) => visible(viewer, tiles, placement, true),
            None => visible(viewer, tiles, placement, smooth),
        });
    }
    area
}

/// Fixed to the area, not to the picture: only the hole it is seen through moves.
fn board(viewer: &Viewer, placement: Placement) -> Element<Msg> {
    let scale = f64::from(viewer.scale);
    let (width, height) = viewer.area();
    let left = (placement.x / scale).max(0.0) as f32;
    let top = (placement.y / scale).max(0.0) as f32;
    let right = ((placement.x + placement.width) / scale).min(f64::from(width)) as f32;
    let bottom = ((placement.y + placement.height) / scale).min(f64::from(height)) as f32;
    let cell = CELL / viewer.scale;
    let squares = Element::image("checkerboard", board_name(viewer.shade))
        .layout(at(-left, -top, BOARD.0 as f32 * cell, BOARD.1 as f32 * cell))
        .style_with(Style::pixelated);
    Element::container("behind")
        .layout(LayoutStyle {
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..at(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
        })
        .child(squares)
}

/// The tiles that lie in the area at least in part.
fn visible(viewer: &Viewer, tiles: &Tiles, placement: Placement, smooth: bool) -> Vec<Element<Msg>> {
    let scale = f64::from(viewer.scale);
    let (width, height) = viewer.area();
    let (width, height) = (f64::from(width) * scale, f64::from(height) * scale);
    // Neighbours share a rounded edge, so there is neither a gap nor an overlap between them.
    let edge =
        |start: f64, length: f64, pixel: u32, of: u32| (start + f64::from(pixel) * length / f64::from(of)).round();
    let place = |tile: &Tile| {
        let left = edge(placement.x, placement.width, tile.x, tiles.width);
        let right = edge(placement.x, placement.width, tile.x + tile.width, tiles.width);
        let top = edge(placement.y, placement.height, tile.y, tiles.height);
        let bottom = edge(placement.y, placement.height, tile.y + tile.height, tiles.height);
        let is_visible = left < width && top < height && right > 0.0 && bottom > 0.0 && right > left && bottom > top;
        is_visible.then_some((left, top, right - left, bottom - top))
    };
    let parts = tiles.parts.iter().enumerate();
    parts
        .filter_map(|(index, tile)| {
            let (x, y, width, height) = place(tile)?;
            let unit = |pixels: f64| (pixels / scale) as f32;
            let image = Element::image(format!("tile-{index}"), tile.source.clone())
                .named("picture")
                .layout(at(unit(x), unit(y), unit(width), unit(height)));
            Some(if smooth {
                image
            } else {
                image.style_with(Style::pixelated)
            })
        })
        .collect()
}
