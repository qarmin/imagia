//! SMIL animation (`animate`, `set`, `animateTransform`) evaluated at one moment.
//!
//! The document is written back as text with the animated attributes replaced by their values at that time, so the builder needs no notion of time. Not supported: event and `accessKey` begins, `restart` other than `always`.

pub(super) mod motion;
mod timing;
pub(super) mod transform;
pub(super) mod value;
pub(super) mod xml;

use core::cell::OnceCell;

use roxmltree::{Document, Node, NodeId};
use timing::Timing;
use xml::Changes;

use super::{
    build::{XLINK_NS, in_svg_namespace},
    css_geometry,
};
use crate::collections::HashMap;

const TRANSFORM: &str = "transform";
const SCALE: &str = "scale";
const TRANSLATE: &str = "translate";
const NONE: &str = "none";
const PACED: &str = "paced";
/// The key of the motion path transform, which is applied on top of the `transform` of the element.
const MOTION: &str = "motion";
const SUM: &str = "sum";
const SYNC_ROUNDS: usize = 4;
/// Animations beyond this many are ignored: additive ones build strings that grow with every one.
const MAX_ANIMATIONS: usize = 1 << 12;
const MAX_ACCUMULATED: u32 = 1 << 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Animate,
    Set,
    Transform,
    Motion,
}

struct Animation<'a> {
    node: Node<'a, 'a>,
    kind: Kind,
    target: Node<'a, 'a>,
    attribute: &'a str,
    timing: Timing,
}

fn kind_of(node: Node) -> Option<Kind> {
    if !node.is_element() || !in_svg_namespace(node.tag_name().namespace()) {
        return None;
    }
    match node.tag_name().name() {
        "animate" | "animateColor" => Some(Kind::Animate),
        "set" => Some(Kind::Set),
        "animateTransform" => Some(Kind::Transform),
        "animateMotion" => Some(Kind::Motion),
        _ => None,
    }
}

fn target_of<'a>(doc: &'a Document, node: Node<'a, 'a>) -> Option<Node<'a, 'a>> {
    let href = node
        .attribute("href")
        .or_else(|| node.attribute((XLINK_NS, "href")))
        .map(str::trim);
    match href {
        Some(href) => {
            let id = href.strip_prefix('#')?;
            doc.descendants()
                .find(|n| n.is_element() && n.attribute("id") == Some(id))
        }
        None => node.parent_element(),
    }
}

fn collect<'a>(doc: &'a Document<'a>) -> Vec<Animation<'a>> {
    let mut animations: Vec<Animation> = doc
        .descendants()
        .filter_map(|node| {
            let kind = kind_of(node)?;
            let attribute = if kind == Kind::Motion {
                MOTION
            } else {
                let name = node.attribute("attributeName")?.trim();
                name.rsplit(':').next().unwrap_or(name)
            };
            Some(Animation {
                node,
                kind,
                target: target_of(doc, node)?,
                attribute,
                timing: timing::parse(node),
            })
        })
        .take(MAX_ANIMATIONS)
        .collect();
    resolve_times(&mut animations);
    animations
}

/// The time after which nothing changes any more: the end of the last animation, infinite when one repeats or runs without end; `None` for a document without animation.
pub(super) fn end_time(doc: &Document) -> Option<f64> {
    let animations = collect(doc);
    animations
        .iter()
        .filter_map(|a| a.timing.begins.last().map(|b| a.timing.active_end(*b)))
        .reduce(f64::max)
}

/// The document as text with every animated attribute at its value at `time`; `None` when nothing is animated.
pub(super) fn animated_source(doc: &Document, time: f64) -> Option<String> {
    let animations = collect(doc);
    if animations.is_empty() {
        return None;
    }
    let mut active: Vec<(f64, usize, f64, u32)> = animations
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.timing.position(time).map(|p| (p.begin, i, p.fraction, p.iteration)))
        .collect();
    active.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let sheet = OnceCell::new();
    let mut current: HashMap<(NodeId, &str), String> = HashMap::new();
    for (_, index, fraction, iteration) in active {
        let animation = &animations[index];
        let key = (animation.target.id(), animation.attribute);
        let base = current.get(&key).cloned().or_else(|| {
            needs_base(animation).then(|| {
                let sheet = sheet.get_or_init(|| super::props::parse_stylesheets(doc.root()));
                super::css_initial::underlying(animation.target, sheet, animation.attribute)
            })?
        });
        if let Some(value) = evaluate(doc, animation, (fraction, iteration), base.as_deref()) {
            current.insert(key, value);
        }
    }
    if current.is_empty() {
        return None;
    }
    let motions: Vec<(NodeId, String)> = current
        .extract_if(|(_, name), _| *name == MOTION)
        .map(|((id, _), motion)| (id, motion))
        .collect();
    for (id, motion) in motions {
        let own = current.remove(&(id, TRANSFORM));
        let own = own.or_else(|| doc.get_node(id)?.attribute(TRANSFORM).map(str::to_owned));
        current.insert((id, TRANSFORM), own.map_or(motion.clone(), |t| format!("{motion} {t}")));
    }
    let mut changes: HashMap<NodeId, Changes> = HashMap::new();
    for ((id, name), value) in current {
        let entry = changes.entry(id).or_default();
        let tag = doc.get_node(id).map_or("", |n| n.tag_name().name());
        if super::props::is_style_property(name) && !css_geometry::is_attribute_only(tag, name) {
            entry
                .style
                .push((name.to_owned(), css_geometry::css_value(name, value)));
        } else {
            entry.attributes.push((name.to_owned(), value));
        }
    }
    Some(xml::write(doc.root_element(), &changes))
}

fn is_additive(node: Node) -> bool {
    node.attribute("additive").map(str::trim) == Some(SUM)
}

/// Whether the value depends on the one the attribute has without the animation.
fn needs_base(animation: &Animation) -> bool {
    let node = animation.node;
    let has_start = node.has_attribute("values") || node.has_attribute("from");
    match animation.kind {
        Kind::Set | Kind::Motion => false,
        Kind::Animate | Kind::Transform => is_additive(node) || !has_start,
    }
}

/// Begin and end lists may refer to other animations (`id.end+1s`); a few rounds settle chains of such references.
fn resolve_times(animations: &mut [Animation]) {
    let ids: Vec<(String, usize)> = animations
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.node.attribute("id").map(|id| (id.to_owned(), i)))
        .collect();
    for _ in 0..SYNC_ROUNDS {
        let named: HashMap<String, Timing> = ids
            .iter()
            .map(|(id, i)| (id.clone(), animations[*i].timing.clone()))
            .collect();
        for a in animations.iter_mut() {
            a.timing.begins = timing::times(a.node.attribute("begin"), &[0.0], &named);
            a.timing.ends = timing::times(a.node.attribute("end"), &[], &named);
        }
    }
}

fn evaluate(
    doc: &Document,
    animation: &Animation,
    (fraction, iteration): (f64, u32),
    base: Option<&str>,
) -> Option<String> {
    let node = animation.node;
    if animation.kind == Kind::Motion {
        let motion = motion::transform_at(node, doc, fraction)?;
        return Some(match base.filter(|_| is_additive(node)) {
            Some(base) => format!("{base} {motion}"),
            None => motion,
        });
    }
    let value = match animation.kind {
        Kind::Set => node.attribute("to")?.trim().to_owned(),
        Kind::Animate | Kind::Transform | Kind::Motion => animated_value(node, fraction, base, animation.kind)?,
    };
    if animation.kind == Kind::Transform {
        let kind = node.attribute("type").map_or(TRANSLATE, str::trim);
        let call = format!("{kind}({value})");
        return Some(match base.filter(|b| is_additive(node) && *b != NONE) {
            Some(base) => format!("{base} {call}"),
            None => call,
        });
    }
    let value = accumulated(node, animation.kind, value, iteration, base);
    match base.filter(|_| is_additive(node) && animation.kind == Kind::Animate) {
        Some(base) if animation.attribute == TRANSFORM => Some(format!("{base} {value}")),
        Some(base) => value::add(base, &value).or(Some(value)),
        None => Some(value),
    }
}

/// `accumulate="sum"`: every finished repeat adds the value at the end of the simple duration.
fn accumulated(node: Node, kind: Kind, value: String, iteration: u32, base: Option<&str>) -> String {
    let sums = node.attribute("accumulate").map(str::trim) == Some(SUM);
    if !sums || kind != Kind::Animate || iteration == 0 {
        return value;
    }
    let Some(last) = animated_value(node, 1.0, base, kind) else {
        return value;
    };
    (0..iteration.min(MAX_ACCUMULATED)).fold(value, |acc, _| value::add(&acc, &last).unwrap_or(acc))
}

fn animated_value(node: Node, fraction: f64, base: Option<&str>, kind: Kind) -> Option<String> {
    let values: Vec<String> = if let Some(list) = node.attribute("values") {
        value::list(list).into_iter().map(str::to_owned).collect()
    } else {
        let from = node.attribute("from").map(str::trim);
        let zero = || (kind == Kind::Transform).then(|| neutral_like(node)).flatten();
        let from_value = from.map(str::to_owned).or_else(|| {
            if kind == Kind::Transform {
                zero()
            } else {
                base.map(str::to_owned).or_else(zero)
            }
        })?;
        let to = match (node.attribute("to"), node.attribute("by")) {
            (Some(to), _) => to.trim().to_owned(),
            (None, Some(by)) => value::add(&from_value, by.trim())?,
            (None, None) => return None,
        };
        vec![from_value, to]
    };
    if values.is_empty() || values.iter().any(String::is_empty) {
        return None;
    }
    let values = if kind == Kind::Transform {
        let transform_type = node.attribute("type").map_or(TRANSLATE, str::trim);
        let complete: Option<Vec<String>> = values
            .iter()
            .map(|v| transform::parameters(transform_type, v))
            .collect();
        complete.unwrap_or(values)
    } else {
        values
    };
    let mode = node.attribute("calcMode").map_or("linear", str::trim);
    let key_times: Option<Vec<f64>> = node
        .attribute("keyTimes")
        .filter(|_| mode != PACED)
        .and_then(|k| value::list(k).into_iter().map(|t| t.parse::<f64>().ok()).collect());
    let n = values.len();
    let key_times = key_times
        .filter(|k| k.len() == n && k.windows(2).all(|w| w[0] <= w[1]))
        .unwrap_or_else(|| {
            if mode == PACED
                && let Some(times) = paced_times(&values)
            {
                return times;
            }
            let steps = if mode == "discrete" {
                n
            } else {
                n.saturating_sub(1).max(1)
            };
            (0..n).map(|i| i as f64 / steps as f64).collect()
        });
    if n == 1 {
        return Some(values[0].clone());
    }
    if mode == "discrete" {
        let at = key_times.iter().rposition(|k| *k <= fraction).unwrap_or(0);
        return Some(values[at].clone());
    }
    if fraction >= 1.0 {
        return values.last().cloned();
    }
    let segment = key_times.iter().rposition(|k| *k <= fraction).unwrap_or(0).min(n - 2);
    let span = key_times[segment + 1] - key_times[segment];
    let mut local = if span > 0.0 {
        (fraction - key_times[segment]) / span
    } else {
        1.0
    };
    if mode == "spline" {
        let splines: Vec<[f64; 4]> = node
            .attribute("keySplines")
            .map(|s| {
                value::list(s)
                    .into_iter()
                    .filter_map(|one| {
                        let v: Vec<f64> = one
                            .split([' ', ','])
                            .filter(|p| !p.is_empty())
                            .filter_map(|p| p.parse().ok())
                            .collect();
                        <[f64; 4]>::try_from(v).ok()
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(spline) = splines.get(segment) {
            local = value::spline(*spline, local);
        }
    }
    let linear = node.attribute("color-interpolation").map(str::trim) == Some("linearRGB");
    Some(value::lerp(
        &values[segment],
        &values[segment + 1],
        local.clamp(0.0, 1.0),
        linear,
    ))
}

/// Key times that make the speed constant: proportional to the distance between consecutive numeric values.
fn paced_times(values: &[String]) -> Option<Vec<f64>> {
    let numbers: Vec<Vec<f64>> = values.iter().map(|v| value::numbers(v)).collect();
    let width = numbers.first()?.len();
    if width == 0 || numbers.iter().any(|n| n.len() != width) {
        return None;
    }
    let mut total = 0.0;
    let mut times = vec![0.0];
    for pair in numbers.windows(2) {
        total += pair[0]
            .iter()
            .zip(&pair[1])
            .map(|(a, b)| (b - a) * (b - a))
            .sum::<f64>()
            .sqrt();
        times.push(total);
    }
    (total > 0.0).then(|| times.into_iter().map(|t| t / total).collect())
}

/// The parameters without effect shaped like the end of a transform animation (`0 0` for `10 20`), where it starts without `from`.
fn neutral_like(node: Node) -> Option<String> {
    let (end, neutral) = match (node.attribute("by"), node.attribute("to")) {
        (_, Some(to)) if node.attribute("type").map(str::trim) == Some(SCALE) => (to, "1"),
        (Some(end), _) | (None, Some(end)) => (end, "0"),
        (None, None) => return None,
    };
    let count = value::numbers(end).len();
    (count > 0).then(|| vec![neutral; count].join(" "))
}
