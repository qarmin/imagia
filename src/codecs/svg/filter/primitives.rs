//! Conversion of the primitive elements of a filter (`feFlood`, `feOffset`, ...) into [`Primitive`]s.

use roxmltree::Node;

use super::{
    Channel, CompositeOperator, Convolve, EdgeMode, Input, Light, Lighting, Primitive, Reflection, TransferFunction,
    Turbulence,
    matrices::{self, IDENTITY, Matrix, hue_rotate, saturate},
};
use crate::codecs::svg::{
    attr::{parse_color, parse_number, parse_number_list},
    build::{Builder, in_svg_namespace},
    raster::BlendMode,
    style,
};

const DROP_SHADOW_DEFAULT: f32 = 2.0;
const GRAY_LUMINANCE: [f32; 3] = [0.2126, 0.7152, 0.0722];
const INHERIT: &str = "inherit";
const CURRENT_COLOR: &str = "currentColor";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fe {
    Flood,
    Offset,
    GaussianBlur,
    Merge,
    Composite,
    Blend,
    ColorMatrix,
    ComponentTransfer,
    Tile,
    Morphology,
    DropShadow,
    Turbulence,
    ConvolveMatrix,
    DisplacementMap,
    DiffuseLighting,
    SpecularLighting,
    Image,
    Other,
}

impl Fe {
    pub(super) fn of(node: Node) -> Self {
        if !in_svg_namespace(node.tag_name().namespace()) {
            return Self::Other;
        }
        match node.tag_name().name() {
            "feFlood" => Self::Flood,
            "feOffset" => Self::Offset,
            "feGaussianBlur" => Self::GaussianBlur,
            "feMerge" => Self::Merge,
            "feComposite" => Self::Composite,
            "feBlend" => Self::Blend,
            "feColorMatrix" => Self::ColorMatrix,
            "feComponentTransfer" => Self::ComponentTransfer,
            "feTile" => Self::Tile,
            "feMorphology" => Self::Morphology,
            "feDropShadow" => Self::DropShadow,
            "feTurbulence" => Self::Turbulence,
            "feConvolveMatrix" => Self::ConvolveMatrix,
            "feDisplacementMap" => Self::DisplacementMap,
            "feDiffuseLighting" => Self::DiffuseLighting,
            "feSpecularLighting" => Self::SpecularLighting,
            "feImage" => Self::Image,
            _ => Self::Other,
        }
    }
}

impl<'a> Builder<'a> {
    pub(super) fn input(fe: Node, name: &str, results: &[Option<&str>]) -> Input {
        let previous = || results.len().checked_sub(1).map_or(Input::SourceGraphic, Input::Result);
        match fe.attribute(name) {
            Some("SourceGraphic" | "BackgroundImage" | "BackgroundAlpha" | "FillPaint" | "StrokePaint") => {
                Input::SourceGraphic
            }
            Some("SourceAlpha") => Input::SourceAlpha,
            Some(result) => results
                .iter()
                .rposition(|r| *r == Some(result))
                .map_or_else(previous, Input::Result),
            None => previous(),
        }
    }

    fn lighting_color(&self, fe: Node<'a, 'a>) -> [f32; 3] {
        let current = || {
            fe.ancestors()
                .find_map(|a| self.props(a).get("color").and_then(parse_color))
        };
        let color = match self.props(fe).get("lighting-color") {
            Some(CURRENT_COLOR) => Some(current().unwrap_or(crate::codecs::svg::attr::Color::BLACK)),
            Some(v) => parse_color(v),
            None => None,
        };
        color.map_or([1.0; 3], |c| [c.red, c.green, c.blue].map(|v| f32::from(v) / 255.0))
    }

    pub(super) fn color_of(&self, fe: Node<'a, 'a>, name: &str, opacity_name: &str, default: [f32; 3]) -> [f32; 4] {
        let own = self.props(fe);
        let parent = fe.parent_element().map(|p| self.props(p));
        let value = |property: &str| match own.get(property) {
            Some(INHERIT) => parent.as_ref().and_then(|p| p.get(property)),
            v => v,
        };
        let current = || {
            fe.ancestors()
                .find_map(|a| self.props(a).get("color").and_then(parse_color))
        };
        let color = value(name).and_then(|v| if v == CURRENT_COLOR { current() } else { parse_color(v) });
        let opacity = value(opacity_name).and_then(style::opacity).unwrap_or(1.0);
        match color {
            Some(c) => [
                f32::from(c.red) / 255.0,
                f32::from(c.green) / 255.0,
                f32::from(c.blue) / 255.0,
                f32::from(c.alpha) / 255.0 * opacity,
            ],
            None => [default[0], default[1], default[2], opacity],
        }
    }

    pub(super) fn primitive(
        &self,
        kind: Fe,
        fe: Node<'a, 'a>,
        scale: (f32, f32),
        results: &[Option<&str>],
    ) -> (Primitive, Vec<Input>) {
        let input = |name| Self::input(fe, name, results);
        let number = |name: &str| fe.attribute(name).and_then(parse_number).map(|v| v as f32);
        let pair = |name: &str| -> Option<[f32; 2]> {
            let list = parse_number_list(fe.attribute(name)?)?;
            match list[..] {
                [n] => Some([n as f32; 2]),
                [x, y] => Some([x as f32, y as f32]),
                _ => None,
            }
        };
        let std_dev = |default: f32| {
            let [x, y] = pair("stdDeviation").unwrap_or([default; 2]);
            [x * scale.0, y * scale.1]
        };
        match kind {
            Fe::Flood => (
                Primitive::Flood {
                    color: self.color_of(fe, "flood-color", "flood-opacity", [0.0; 3]),
                },
                vec![],
            ),
            Fe::Offset => (
                Primitive::Offset {
                    dx: number("dx").unwrap_or(0.0) * scale.0,
                    dy: number("dy").unwrap_or(0.0) * scale.1,
                },
                vec![input("in")],
            ),
            Fe::GaussianBlur => (Primitive::GaussianBlur { std_dev: std_dev(0.0) }, vec![input("in")]),
            Fe::DropShadow => (
                Primitive::DropShadow {
                    dx: number("dx").unwrap_or(DROP_SHADOW_DEFAULT) * scale.0,
                    dy: number("dy").unwrap_or(DROP_SHADOW_DEFAULT) * scale.1,
                    std_dev: std_dev(DROP_SHADOW_DEFAULT),
                    color: self.color_of(fe, "flood-color", "flood-opacity", [0.0; 3]),
                },
                vec![input("in")],
            ),
            Fe::Merge => (
                Primitive::Merge,
                fe.children()
                    .filter(Node::is_element)
                    .map(|c| Self::input(c, "in", results))
                    .collect(),
            ),
            Fe::Composite => (Primitive::Composite(composite(fe)), vec![input("in"), input("in2")]),
            Fe::Blend => {
                let mode = match fe.attribute("mode").map_or(BlendMode::Normal, style::blend_mode) {
                    BlendMode::PlusLighter => BlendMode::Normal,
                    m => m,
                };
                (Primitive::Blend(mode), vec![input("in"), input("in2")])
            }
            Fe::ColorMatrix => (
                Primitive::ColorMatrix(color_matrix(fe).unwrap_or(IDENTITY)),
                vec![input("in")],
            ),
            Fe::ComponentTransfer => (Primitive::ComponentTransfer(component_transfer(fe)), vec![input("in")]),
            Fe::Tile => (Primitive::Tile, vec![input("in")]),
            Fe::Morphology => {
                let [rx, ry] = pair("radius").unwrap_or([0.0; 2]);
                (
                    Primitive::Morphology {
                        dilate: fe.attribute("operator") == Some("dilate"),
                        radius: [rx * scale.0, ry * scale.1],
                    },
                    vec![input("in")],
                )
            }
            Fe::Turbulence => {
                let [bx, by] = pair("baseFrequency").unwrap_or([0.0; 2]);
                let t = Turbulence {
                    base_frequency: [bx, by],
                    octaves: number("numOctaves").unwrap_or(1.0).round() as i32,
                    seed: number("seed").unwrap_or(0.0),
                    stitch: fe.attribute("stitchTiles") == Some("stitch"),
                    fractal: fe.attribute("type") == Some("fractalNoise"),
                };
                (Primitive::Turbulence(t), vec![])
            }
            Fe::ConvolveMatrix => {
                let order = match pair("order") {
                    Some([x, y]) if x >= 1.0 && y >= 1.0 => [x as u32, y as u32],
                    _ => [3, 3],
                };
                let edge_mode = match fe.attribute("edgeMode").unwrap_or("duplicate") {
                    "none" => EdgeMode::None,
                    "wrap" => EdgeMode::Wrap,
                    "mirror" => EdgeMode::Mirror,
                    _ => EdgeMode::Duplicate,
                };
                let c = Convolve {
                    order,
                    kernel: fe
                        .attribute("kernelMatrix")
                        .and_then(parse_number_list)
                        .map(|v| v.into_iter().map(|n| n as f32).collect())
                        .unwrap_or_default(),
                    divisor: number("divisor"),
                    bias: number("bias").unwrap_or(0.0),
                    target: [number("targetX").map(|v| v as i32), number("targetY").map(|v| v as i32)],
                    edge_mode,
                    preserve_alpha: fe.attribute("preserveAlpha") == Some("true"),
                };
                (Primitive::ConvolveMatrix(c), vec![input("in")])
            }
            Fe::DisplacementMap => {
                let channel = |name: &str| match fe.attribute(name).unwrap_or("A") {
                    "R" => Channel::Red,
                    "G" => Channel::Green,
                    "B" => Channel::Blue,
                    _ => Channel::Alpha,
                };
                let mean_scale = f32::midpoint(scale.0, scale.1);
                (
                    Primitive::DisplacementMap {
                        scale: number("scale").unwrap_or(0.0) * mean_scale,
                        channels: [channel("xChannelSelector"), channel("yChannelSelector")],
                    },
                    vec![input("in"), input("in2")],
                )
            }
            Fe::DiffuseLighting | Fe::SpecularLighting => {
                let Some(light) = light_source(fe) else {
                    return (Primitive::ColorMatrix([0.0; matrices::SIZE]), vec![input("in")]);
                };
                let color = self.lighting_color(fe);
                let reflection = if kind == Fe::DiffuseLighting {
                    Reflection::Diffuse {
                        constant: number("diffuseConstant").unwrap_or(1.0),
                    }
                } else {
                    Reflection::Specular {
                        constant: number("specularConstant").unwrap_or(1.0),
                        exponent: number("specularExponent").unwrap_or(1.0),
                    }
                };
                let lighting = Lighting {
                    reflection,
                    surface_scale: number("surfaceScale").unwrap_or(1.0),
                    color,
                    light,
                };
                (Primitive::Lighting(lighting), vec![input("in")])
            }
            Fe::Image | Fe::Other => (Primitive::ColorMatrix([0.0; matrices::SIZE]), vec![input("in")]),
        }
    }
}
fn composite(fe: Node) -> CompositeOperator {
    let k = |name: &str| fe.attribute(name).and_then(parse_number).unwrap_or(0.0) as f32;
    match fe.attribute("operator").unwrap_or("over") {
        "in" => CompositeOperator::In,
        "out" => CompositeOperator::Out,
        "atop" => CompositeOperator::Atop,
        "xor" => CompositeOperator::Xor,
        "lighter" => CompositeOperator::Lighter,
        "arithmetic" => CompositeOperator::Arithmetic([k("k1"), k("k2"), k("k3"), k("k4")]),
        _ => CompositeOperator::Over,
    }
}

fn color_matrix(fe: Node) -> Option<Matrix> {
    let values = || fe.attribute("values").and_then(parse_number_list);
    let first = |default: f32| values().map(|v| v.first().map_or(default, |n| *n as f32));
    match fe.attribute("type") {
        Some("saturate") => first(1.0).map(saturate),
        Some("hueRotate") => first(0.0).map(hue_rotate),
        Some("luminanceToAlpha") => {
            let mut m = [0.0; matrices::SIZE];
            m[15..18].copy_from_slice(&GRAY_LUMINANCE);
            Some(m)
        }
        _ => values().and_then(|v| v.iter().map(|n| *n as f32).collect::<Vec<_>>().try_into().ok()),
    }
}

fn component_transfer(fe: Node) -> [TransferFunction; 4] {
    let mut out = [(); 4].map(|()| TransferFunction::Identity);
    for child in fe.children().filter(Node::is_element) {
        let slot = match child.tag_name().name() {
            "feFuncR" => 0,
            "feFuncG" => 1,
            "feFuncB" => 2,
            "feFuncA" => 3,
            _ => continue,
        };
        if let Some(f) = transfer_function(child) {
            out[slot] = f;
        }
    }
    out
}

fn transfer_function(node: Node) -> Option<TransferFunction> {
    let number = |name: &str, default: f32| {
        node.attribute(name)
            .and_then(parse_number)
            .map_or(default, |v| v as f32)
    };
    let table = || {
        node.attribute("tableValues")
            .and_then(parse_number_list)
            .map(|v| v.into_iter().map(|n| n as f32).collect())
            .unwrap_or_default()
    };
    match node.attribute("type")? {
        "identity" => Some(TransferFunction::Identity),
        "table" => Some(TransferFunction::Table(table())),
        "discrete" => Some(TransferFunction::Discrete(table())),
        "linear" => Some(TransferFunction::Linear {
            slope: number("slope", 1.0),
            intercept: number("intercept", 0.0),
        }),
        "gamma" => Some(TransferFunction::Gamma {
            amplitude: number("amplitude", 1.0),
            exponent: number("exponent", 1.0),
            offset: number("offset", 0.0),
        }),
        _ => None,
    }
}

fn light_source(fe: Node) -> Option<Light> {
    let child = fe
        .children()
        .find(|c| c.is_element() && matches!(c.tag_name().name(), "feDistantLight" | "fePointLight" | "feSpotLight"))?;
    let n = |name: &str| child.attribute(name).and_then(parse_number).map(|v| v as f32);
    let triple = |x: &str, y: &str, z: &str| [n(x).unwrap_or(0.0), n(y).unwrap_or(0.0), n(z).unwrap_or(0.0)];
    Some(match child.tag_name().name() {
        "feDistantLight" => Light::Distant {
            azimuth: n("azimuth").unwrap_or(0.0),
            elevation: n("elevation").unwrap_or(0.0),
        },
        "fePointLight" => Light::Point {
            position: triple("x", "y", "z"),
        },
        _ => Light::Spot {
            position: triple("x", "y", "z"),
            points_at: triple("pointsAtX", "pointsAtY", "pointsAtZ"),
            exponent: n("specularExponent").unwrap_or(1.0),
            cone: n("limitingConeAngle"),
        },
    })
}
