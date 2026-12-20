//! Resolving the `filter` property of an element into [`Filter`]s (the rules of usvg).

use alloc::sync::Arc;

use roxmltree::Node;

use super::{
    Filter, Node as FilterNode, Primitive, Subregion,
    functions::{self, Function},
    primitives::Fe,
};
use crate::codecs::svg::{
    attr::{Length, LengthUnit},
    build::{Builder, Scope, href, in_svg_namespace},
    props::Props,
    tree::Rect,
    units::{Axis, bbox_fraction},
};

const MAX_HREF_CHAIN: usize = 16;
const REGION_MARGIN: f64 = 0.1;
const USER_SPACE: &str = "userSpaceOnUse";
const BOUNDING_BOX: &str = "objectBoundingBox";
const SRGB: &str = "sRGB";
const MAX_PRIMITIVES: usize = 1 << 12;

impl<'a> Builder<'a> {
    /// The filters of an element; `None` when the element is not drawn at all (every reference is invalid).
    pub(in crate::codecs::svg) fn filters(
        &mut self,
        props: &Props<'a>,
        scope: &Scope,
        bbox: Option<Rect>,
    ) -> Option<Vec<Arc<Filter>>> {
        let text = props.get("filter")?;
        let Some(list) = functions::parse_list(text) else {
            return Some(Vec::new());
        };
        let mut filters = Vec::new();
        let mut invalid = false;
        for item in list {
            let Function::Url(id) = item else {
                if let Some(b) = bbox {
                    filters.push(Arc::new(functions::filter_of(item, scope, b)));
                }
                continue;
            };
            let Some(link) = self.ids.get(id).copied().filter(|n| Self::is_filter(*n)) else {
                return Some(Vec::new());
            };
            match self.filter_element(link, scope, bbox) {
                Some(filter) => filters.push(Arc::new(filter)),
                None => invalid = true,
            }
        }
        (!(filters.is_empty() && invalid)).then_some(filters)
    }

    fn is_filter(node: Node) -> bool {
        in_svg_namespace(node.tag_name().namespace()) && node.tag_name().name() == "filter"
    }

    fn filter_chain(&self, node: Node<'a, 'a>) -> Vec<Node<'a, 'a>> {
        let mut chain = vec![node];
        while chain.len() < MAX_HREF_CHAIN {
            let Some(next) = href(chain[chain.len() - 1]).and_then(|id| self.ids.get(id).copied()) else {
                break;
            };
            if chain.contains(&next) {
                break;
            }
            chain.push(next);
        }
        chain
    }

    fn filter_element(&mut self, node: Node<'a, 'a>, scope: &Scope, bbox: Option<Rect>) -> Option<Filter> {
        let chain = self.filter_chain(node);
        let filters_only: Vec<_> = chain.iter().copied().take_while(|n| Self::is_filter(*n)).collect();
        let attr = |name: &str| filters_only.iter().find_map(|n| n.attribute(name));
        let user_units = |name: &str| {
            attr(name).and_then(|v| match v {
                USER_SPACE => Some(true),
                BOUNDING_BOX => Some(false),
                _ => None,
            })
        };
        let region_in_user = user_units("filterUnits").unwrap_or(false);
        let primitives_in_user = user_units("primitiveUnits").unwrap_or(true);
        let units = scope.units();
        let value = |name: &str, axis: Axis, default: f64| -> f64 {
            let parsed = filters_only.iter().find_map(|n| {
                n.attribute(name).and_then(|v| {
                    if region_in_user {
                        units.text(v, axis)
                    } else {
                        bbox_fraction(v)
                    }
                })
            });
            parsed.unwrap_or_else(|| {
                if region_in_user {
                    units.resolve(Length::new(default * 100.0, LengthUnit::Percent), axis)
                } else {
                    default
                }
            })
        };
        let mut rect = Rect {
            x: value("x", Axis::X, -REGION_MARGIN) as f32,
            y: value("y", Axis::Y, -REGION_MARGIN) as f32,
            width: value("width", Axis::X, 1.0 + 2.0 * REGION_MARGIN) as f32,
            height: value("height", Axis::Y, 1.0 + 2.0 * REGION_MARGIN) as f32,
        };
        if !(rect.width > 0.0 && rect.height > 0.0 && rect.width.is_finite() && rect.height.is_finite()) {
            return None;
        }
        if !region_in_user {
            let b = bbox?;
            rect = Rect {
                x: b.x + rect.x * b.width,
                y: b.y + rect.y * b.height,
                width: rect.width * b.width,
                height: rect.height * b.height,
            };
        }
        let holder = filters_only
            .iter()
            .copied()
            .find(|n| n.children().any(|c| c.is_element()))?;
        let nodes = self.primitives(holder, primitives_in_user, scope, bbox, rect);
        (!nodes.is_empty()).then_some(Filter { region: rect, nodes })
    }

    fn primitives(
        &mut self,
        holder: Node<'a, 'a>,
        user_units: bool,
        scope: &Scope,
        bbox: Option<Rect>,
        region: Rect,
    ) -> Vec<FilterNode> {
        let mut nodes: Vec<FilterNode> = Vec::new();
        let mut results: Vec<Option<&str>> = Vec::new();
        let bbox = if user_units {
            None
        } else {
            match bbox {
                Some(b) => Some(b),
                None => return nodes,
            }
        };
        let scale = bbox.map_or((1.0, 1.0), |b| (b.width, b.height));
        for fe in holder.children().filter(Node::is_element) {
            let kind = Fe::of(fe);
            if kind == Fe::Other || nodes.len() >= MAX_PRIMITIVES {
                continue;
            }
            let subregion = Self::subregion(fe, scope, bbox);
            let (primitive, inputs) = if kind == Fe::Image {
                (self.fe_image(fe, scope, subregion, region), Vec::new())
            } else {
                self.primitive(kind, fe, scale, &results)
            };
            nodes.push(FilterNode {
                primitive,
                inputs,
                subregion,
                linear_rgb: self.linear_filters(fe),
            });
            results.push(fe.attribute("result"));
        }
        nodes
    }

    fn fe_image(&mut self, fe: Node<'a, 'a>, scope: &Scope, subregion: Subregion, region: Rect) -> Primitive {
        let size = (
            subregion.width.unwrap_or(region.width),
            subregion.height.unwrap_or(region.height),
        );
        let root = (size.0 > 0.0 && size.1 > 0.0)
            .then(|| self.fe_image_root(fe, scope, size))
            .flatten();
        root.map_or(Primitive::Flood { color: [0.0; 4] }, |root| {
            Primitive::Image(Arc::new(root))
        })
    }

    fn linear_filters(&self, fe: Node<'a, 'a>) -> bool {
        fe.ancestors()
            .find_map(|a| self.props(a).get("color-interpolation-filters").map(str::to_owned))
            .is_none_or(|v| v != SRGB)
    }

    fn subregion(fe: Node<'a, 'a>, scope: &Scope, bbox: Option<Rect>) -> Subregion {
        let units = scope.units();
        let length = |name: &str, axis: Axis| -> Option<f32> {
            let text = fe.attribute(name)?;
            let v = if bbox.is_some() {
                bbox_fraction(text)
            } else {
                units.text(text, axis)
            };
            v.map(|v| v as f32)
        };
        let mut s = Subregion {
            x: length("x", Axis::X),
            y: length("y", Axis::Y),
            width: length("width", Axis::X),
            height: length("height", Axis::Y),
        };
        if let Some(b) = bbox {
            s.x = s.x.map(|x| b.x + x * b.width);
            s.y = s.y.map(|y| b.y + y * b.height);
            s.width = s.width.map(|w| w * b.width);
            s.height = s.height.map(|h| h * b.height);
        }
        s
    }
}
