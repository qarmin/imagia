//! A small 2D renderer for the SVG interpreter: paths, anti-aliased fill and stroke, dashes, gradients, masks and
//! layers on premultiplied RGBA8. Written for hostile input: all work that grows with the input is charged to a
//! [`Budget`], coordinates are clamped and the work is limited to the visible region.

mod blend;
mod budget;
mod dash;
mod draw;
mod fill;
mod flatten;
mod geom;
mod path;
mod pixmap;
mod shader;
mod stroke;

pub use blend::BlendMode;
pub use budget::{Budget, LimitError};
pub use dash::Dash;
pub use draw::{Paint, Stroke, fill_mask, fill_path, stroke_path};
pub use fill::FillRule;
pub use flatten::{Contour, flatten};
pub use geom::{IRect, Point, Rect, Transform};
pub use path::{Path, PathBuilder, Segment};
pub use pixmap::{Mask, MaskType, Pixmap};
pub use shader::{Color, Filter, GradientStop, Shader, SpreadMode};
pub use stroke::{LineCap, LineJoin};
