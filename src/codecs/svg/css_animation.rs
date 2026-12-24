//! CSS animations (`@keyframes` and the `animation` properties) evaluated at one moment: the animated properties of an element are replaced by their values then.
//!
//! Not supported: `animation-timeline`, `animation-composition`, transitions, and the interpolation of values that are not numbers, colours or lists of them (those switch halfway).

use alloc::borrow::Cow;
use std::collections::HashMap;

use roxmltree::Node;

use super::{
    css::{Declaration, Keyframes, StyleSheet},
    css_initial,
    smil::{transform, value},
};

const SHORTHAND: &str = "animation";
const MS_PER_SECOND: f64 = 1000.0;
const STEP_START: &str = "step-start";
const STEP_END: &str = "step-end";
const INFINITE: &str = "infinite";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Direction {
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}

impl Direction {
    fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "normal" => Self::Normal,
            "reverse" => Self::Reverse,
            "alternate" => Self::Alternate,
            "alternate-reverse" => Self::AlternateReverse,
            _ => return None,
        })
    }

    fn reversed(self, iteration: u64) -> bool {
        match self {
            Self::Normal => false,
            Self::Reverse => true,
            Self::Alternate => iteration % 2 == 1,
            Self::AlternateReverse => iteration.is_multiple_of(2),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fill {
    None,
    Forwards,
    Backwards,
    Both,
}

impl Fill {
    fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "none" => Self::None,
            "forwards" => Self::Forwards,
            "backwards" => Self::Backwards,
            "both" => Self::Both,
            _ => return None,
        })
    }

    fn before(self) -> bool {
        matches!(self, Self::Backwards | Self::Both)
    }

    fn after(self) -> bool {
        matches!(self, Self::Forwards | Self::Both)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Easing {
    Bezier([f64; 4]),
    Steps(u32, bool),
}

const LINEAR: Easing = Easing::Bezier([0.0, 0.0, 1.0, 1.0]);

impl Easing {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        Some(match text {
            "linear" => LINEAR,
            "ease" => Self::Bezier([0.25, 0.1, 0.25, 1.0]),
            "ease-in" => Self::Bezier([0.42, 0.0, 1.0, 1.0]),
            "ease-out" => Self::Bezier([0.0, 0.0, 0.58, 1.0]),
            "ease-in-out" => Self::Bezier([0.42, 0.0, 0.58, 1.0]),
            STEP_START => Self::Steps(1, true),
            STEP_END => Self::Steps(1, false),
            _ => {
                let (name, args) = text.split_once('(')?;
                let args: Vec<&str> = args.strip_suffix(')')?.split(',').map(str::trim).collect();
                match name.trim() {
                    "cubic-bezier" => {
                        let v: Vec<f64> = args.iter().filter_map(|a| a.parse().ok()).collect();
                        let [a, b, c, d] = <[f64; 4]>::try_from(v).ok()?;
                        Self::Bezier([a, b, c, d])
                    }
                    "steps" => Self::Steps(
                        args.first()?.parse().ok().filter(|n| *n > 0)?,
                        matches!(args.get(1).copied(), Some("start" | "jump-start" | "jump-both")),
                    ),
                    _ => return None,
                }
            }
        })
    }

    fn apply(self, x: f64) -> f64 {
        match self {
            Self::Bezier(points) => value::spline(points, x),
            Self::Steps(count, at_start) => {
                let n = f64::from(count);
                let step = (x * n).floor() + f64::from(u8::from(at_start));
                (step / n).clamp(0.0, 1.0)
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Spec {
    name: String,
    duration: f64,
    delay: f64,
    iterations: f64,
    direction: Direction,
    fill: Fill,
    easing: Easing,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            name: String::new(),
            duration: 0.0,
            delay: 0.0,
            iterations: 1.0,
            direction: Direction::Normal,
            fill: Fill::None,
            easing: Easing::Bezier([0.25, 0.1, 0.25, 1.0]),
        }
    }
}

const EASING_PROPERTY: &str = "animation-timing-function";

fn time_value(word: &str) -> Option<f64> {
    if let Some(ms) = word.strip_suffix("ms") {
        return ms.parse::<f64>().ok().map(|v| v / MS_PER_SECOND);
    }
    word.strip_suffix('s')?.parse().ok()
}

/// A comma list that is not split inside parentheses.
fn split_list(text: &str) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0usize, 0usize, Vec::new());
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(text.get(start..i).unwrap_or_default().trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(text.get(start..).unwrap_or_default().trim());
    out
}

fn shorthand(item: &str) -> Spec {
    let mut spec = Spec::default();
    let mut times = 0;
    for word in split_words(item) {
        if let Some(t) = time_value(word) {
            if times == 0 {
                spec.duration = t;
            } else {
                spec.delay = t;
            }
            times += 1;
        } else if let Some(easing) = Easing::parse(word) {
            spec.easing = easing;
        } else if word == INFINITE {
            spec.iterations = f64::INFINITY;
        } else if let Ok(n) = word.parse::<f64>() {
            spec.iterations = n.max(0.0);
        } else if let Some(d) = Direction::parse(word) {
            spec.direction = d;
        } else if let Some(f) = Fill::parse(word) {
            spec.fill = f;
        } else if !matches!(word, "running" | "paused" | "none") {
            spec.name = word.to_owned();
        }
    }
    spec
}

/// Words split at spaces outside parentheses.
fn split_words(text: &str) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0usize, None, Vec::new());
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                if let Some(s) = start.take() {
                    out.push(text.get(s..i).unwrap_or_default());
                }
                continue;
            }
            _ => {}
        }
        start.get_or_insert(i);
    }
    if let Some(s) = start {
        out.push(text.get(s..).unwrap_or_default());
    }
    out
}

fn specs(map: &HashMap<&'static str, Cow<'_, str>>) -> Vec<Spec> {
    let mut specs: Vec<Spec> = map
        .get(SHORTHAND)
        .map_or_else(Vec::new, |s| split_list(s).into_iter().map(shorthand).collect());
    let list = |name: &str| map.get(name).map(|v| split_list(v));
    if let Some(names) = list("animation-name") {
        specs.resize_with(specs.len().max(names.len()), Spec::default);
        for (spec, name) in specs.iter_mut().zip(names) {
            spec.name = name.to_owned();
        }
    }
    let each = |specs: &mut Vec<Spec>, key: &str, set: &dyn Fn(&mut Spec, &str)| {
        if let Some(values) = list(key).filter(|v| !v.is_empty()) {
            for (i, spec) in specs.iter_mut().enumerate() {
                set(spec, values[i % values.len()]);
            }
        }
    };
    each(&mut specs, "animation-duration", &|s, v| {
        s.duration = time_value(v).unwrap_or(s.duration);
    });
    each(&mut specs, "animation-delay", &|s, v| {
        s.delay = time_value(v).unwrap_or(s.delay);
    });
    each(&mut specs, "animation-iteration-count", &|s, v| {
        s.iterations = if v == INFINITE {
            f64::INFINITY
        } else {
            v.parse().map_or(s.iterations, |n: f64| n.max(0.0))
        };
    });
    each(&mut specs, "animation-direction", &|s, v| {
        s.direction = Direction::parse(v).unwrap_or(s.direction);
    });
    each(&mut specs, "animation-fill-mode", &|s, v| {
        s.fill = Fill::parse(v).unwrap_or(s.fill);
    });
    each(&mut specs, "animation-timing-function", &|s, v| {
        s.easing = Easing::parse(v).unwrap_or(s.easing);
    });
    specs.retain(|s| !s.name.is_empty() && s.name != "none");
    specs
}

/// The progress (0 to 1) of the keyframe timeline at `time`, `None` when the animation does not apply then.
fn progress(spec: &Spec, time: f64) -> Option<f64> {
    let local = time - spec.delay;
    let total = spec.duration * spec.iterations;
    if local < 0.0 {
        return spec
            .fill
            .before()
            .then(|| if spec.direction.reversed(0) { 1.0 } else { 0.0 });
    }
    if spec.duration <= 0.0 || local >= total {
        if !spec.fill.after() {
            return None;
        }
        let iterations = spec.iterations;
        if !iterations.is_finite() {
            return None;
        }
        let last = (iterations.ceil() - 1.0).max(0.0);
        let fraction = if iterations.fract() == 0.0 {
            1.0
        } else {
            iterations.fract()
        };
        return Some(if spec.direction.reversed(last as u64) {
            1.0 - fraction
        } else {
            fraction
        });
    }
    let cycles = local / spec.duration;
    let iteration = cycles.floor();
    let fraction = cycles - iteration;
    Some(if spec.direction.reversed(iteration as u64) {
        1.0 - fraction
    } else {
        fraction
    })
}

/// A keyframe value with the easing its own `animation-timing-function` sets for the segment that starts there.
type Point = (f64, String, Option<Easing>);

fn declared(frames: &[(f64, Vec<Declaration<'_>>)], property: &str) -> Vec<Point> {
    let mut out: Vec<Point> = frames
        .iter()
        .filter_map(|(offset, declarations)| {
            let value = declarations.iter().rev().find(|d| d.name == property)?.value;
            let easing = declarations
                .iter()
                .rev()
                .find(|d| d.name == EASING_PROPERTY)
                .and_then(|d| Easing::parse(d.value));
            Some((*offset, value.to_owned(), easing))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn value_at(property: &str, points: &[Point], progress: f64, easing: Easing) -> Option<String> {
    let first = points.first()?;
    let last = points.last()?;
    if progress <= first.0 {
        return Some(first.1.clone());
    }
    if progress >= last.0 {
        return Some(last.1.clone());
    }
    let at = points.iter().rposition(|(o, _, _)| *o <= progress)?;
    let (from, to) = (&points[at], points.get(at + 1)?);
    let span = to.0 - from.0;
    let t = if span > 0.0 { (progress - from.0) / span } else { 1.0 };
    Some(lerp(property, &from.1, &to.1, from.2.unwrap_or(easing).apply(t)))
}

fn lerp(property: &str, from: &str, to: &str, t: f64) -> String {
    let transformed = match property {
        "transform" => transform::lerp(from, to, t),
        "translate" | "rotate" | "scale" => transform::lerp_individual(property, from, to, t),
        _ => None,
    };
    transformed.unwrap_or_else(|| value::lerp(from, to, t, false))
}

fn keyframes_named<'s, 'a>(sheet: &'s StyleSheet<'a>, name: &str) -> Option<&'s Keyframes<'a>> {
    sheet.keyframes.iter().rev().find(|k| k.name == name)
}

/// Replaces the animated properties in `map` by their values at `time`.
pub(super) fn apply<'a>(
    map: &mut HashMap<&'static str, Cow<'a, str>>,
    node: Node<'a, 'a>,
    sheet: &StyleSheet<'a>,
    time: f64,
) {
    for spec in specs(map) {
        let Some(frames) = keyframes_named(sheet, &spec.name) else {
            continue;
        };
        let Some(position) = progress(&spec, time) else {
            continue;
        };
        let mut properties: Vec<&str> = frames
            .frames
            .iter()
            .flat_map(|(_, d)| d.iter().map(|d| d.name))
            .filter(|name| *name != EASING_PROPERTY)
            .collect();
        properties.sort_unstable();
        properties.dedup();
        for property in properties {
            let mut points = declared(&frames.frames, property);
            let no_start = points.first().is_none_or(|p| p.0 > 0.0);
            let no_end = points.last().is_none_or(|p| p.0 < 1.0);
            if (no_start || no_end)
                && let Some(base) = super::props::current(map, property)
                    .map(str::to_owned)
                    .or_else(|| css_initial::inherited_or_initial(node, sheet, property))
            {
                if no_start {
                    points.insert(0, (0.0, base.clone(), None));
                }
                if no_end {
                    points.push((1.0, base, None));
                }
            }
            if let Some(value) = value_at(property, &points, position, spec.easing) {
                super::props::set(map, property, value);
            }
        }
    }
}

/// The time after which the animations of an element no longer change it (infinite for an endless one); `None` without one.
pub(super) fn end_time(map: &HashMap<&'static str, Cow<'_, str>>, sheet: &StyleSheet<'_>) -> Option<f64> {
    specs(map)
        .into_iter()
        .filter(|spec| keyframes_named(sheet, &spec.name).is_some())
        .map(|spec| {
            if spec.fill.after() || spec.duration > 0.0 {
                spec.delay + spec.duration * spec.iterations
            } else {
                spec.delay
            }
        })
        .reduce(f64::max)
}
