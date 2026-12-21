use super::{SvgFit, SvgTree};
use crate::{Image, Result};

const FULL_TURN: f64 = 360.0;
const QUARTER_TURN: f64 = 90.0;
const HALF_TURN: f64 = 180.0;
const THREE_QUARTER_TURN: f64 = 270.0;
// A turn a hair off a quarter has a sine or cosine a hair off zero; that must not add a pixel.
const QUARTER_TURN_SLACK: f64 = 1e-6;

impl SvgTree {
    /// The transform (SVG `matrix(a b c d e f)`) that [`SvgTree::render_fit`] draws a `width` x `height` picture with.
    pub fn fit_transform(&self, width: u32, height: u32, fit: SvgFit) -> [f32; 6] {
        to_f32(self.placed((width, height), (width, height), fit))
    }

    /// Draws the document like [`SvgTree::render_fit`] and turns the fitted drawing clockwise by `degrees` about the middle of the picture; what the turn carries out of the picture is cut off. One arrow file draws every direction.
    pub fn render_turned(&self, width: u32, height: u32, fit: SvgFit, degrees: f32) -> Result<Image> {
        self.render_placed((width, height), (width, height), fit, degrees)
    }

    /// Like [`SvgTree::render_turned`], but the picture is [`SvgTree::turned_size`], grown evenly on every side to hold the whole turned `width` x `height` box, so nothing is cut off; the drawing keeps the size it has in the box.
    pub fn render_turned_whole(&self, width: u32, height: u32, fit: SvgFit, degrees: f32) -> Result<Image> {
        self.render_placed((width, height), Self::turned_size(width, height, degrees), fit, degrees)
    }

    /// The size of a picture that holds a `width` x `height` box turned by `degrees` about its middle: at least the box, grown by the same whole number of pixels on both sides of each axis, so the box stays in the middle.
    pub fn turned_size(width: u32, height: u32, degrees: f32) -> (u32, u32) {
        let (sin, cos) = sin_cos(f64::from(degrees).rem_euclid(FULL_TURN));
        let (sin, cos) = (sin.abs(), cos.abs());
        let (w, h) = (f64::from(width), f64::from(height));
        let grown = |length: u32, needed: f64| {
            let extra = ((needed - f64::from(length)) / 2.0 - QUARTER_TURN_SLACK)
                .ceil()
                .max(0.0) as u32;
            length + 2 * extra
        };
        (grown(width, w * cos + h * sin), grown(height, w * sin + h * cos))
    }

    fn render_placed(&self, fitted: (u32, u32), picture: (u32, u32), fit: SvgFit, degrees: f32) -> Result<Image> {
        let transform = turned_about(self.placed(fitted, picture, fit), degrees, picture);
        self.render_with(picture.0, picture.1, to_f32(transform))
    }

    fn placed(&self, (width, height): (u32, u32), (picture_w, picture_h): (u32, u32), fit: SvgFit) -> [f64; 6] {
        let (w, h) = self.size();
        let (ratio_x, ratio_y) = (f64::from(width) / w, f64::from(height) / h);
        let (sx, sy) = match fit {
            SvgFit::Contain => (ratio_x.min(ratio_y), ratio_x.min(ratio_y)),
            SvgFit::Cover => (ratio_x.max(ratio_y), ratio_x.max(ratio_y)),
            SvgFit::Stretch => (ratio_x, ratio_y),
            SvgFit::Width => (ratio_x, ratio_x),
            SvgFit::Height => (ratio_y, ratio_y),
            SvgFit::Zoom(zoom) => (f64::from(zoom), f64::from(zoom)),
        };
        let (tx, ty) = (
            (f64::from(picture_w) - w * sx) / 2.0,
            (f64::from(picture_h) - h * sy) / 2.0,
        );
        [sx, 0.0, 0.0, sy, tx, ty]
    }
}

fn turned_about(transform: [f64; 6], degrees: f32, (picture_w, picture_h): (u32, u32)) -> [f64; 6] {
    let turn = f64::from(degrees).rem_euclid(FULL_TURN);
    if turn == 0.0 {
        return transform;
    }
    let (x, y) = (f64::from(picture_w) / 2.0, f64::from(picture_h) / 2.0);
    let (sin, cos) = sin_cos(turn);
    let [a, b, c, d, e, f] = transform;
    let (e, f) = (e - x, f - y);
    [
        cos * a - sin * b,
        sin * a + cos * b,
        cos * c - sin * d,
        sin * c + cos * d,
        cos * e - sin * f + x,
        sin * e + cos * f + y,
    ]
}

/// Exact for quarter turns, so a drawing turned by 90, 180 or 270 degrees lands on the same pixel grid as unturned.
fn sin_cos(degrees: f64) -> (f64, f64) {
    match degrees {
        0.0 => (0.0, 1.0),
        QUARTER_TURN => (1.0, 0.0),
        HALF_TURN => (0.0, -1.0),
        THREE_QUARTER_TURN => (-1.0, 0.0),
        _ => degrees.to_radians().sin_cos(),
    }
}

fn to_f32(transform: [f64; 6]) -> [f32; 6] {
    transform.map(|v| v as f32)
}
