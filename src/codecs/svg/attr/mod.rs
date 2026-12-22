//! Parsers of attribute values (colours, lengths, numbers), written for hostile input: every parser is linear in
//! the text and allocates at most the name of a function or keyword.

mod color;
mod color_modern;
mod geometry;
mod length;
mod names;
mod paint;
mod scan;

pub(super) use color::{Color, parse_color, scan_color};
pub(super) use geometry::{
    Align, AspectRatio, ViewBox, parse_aspect_ratio, parse_transform, parse_transform_origin, parse_view_box,
};
pub(super) use length::{Length, LengthUnit, length_list, parse_angle, parse_length};
pub(super) use paint::{Paint, PaintFallback, parse_paint};
pub(super) use scan::{PointsParser, Scanner, parse_number, parse_number_list};
