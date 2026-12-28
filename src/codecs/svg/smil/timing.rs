//! SMIL timing of one animation element: begin and end lists, simple and active durations, freeze.

use roxmltree::Node;

use crate::collections::HashMap;

const INDEFINITE: &str = "indefinite";
const CYCLE_TOLERANCE: f64 = 1e-9;

/// What a begin time does while the animation already runs, or ran before.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Restart {
    #[default]
    Always,
    WhenNotActive,
    Never,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Timing {
    pub begins: Vec<f64>,
    pub ends: Vec<f64>,
    /// `None` is `indefinite`.
    pub simple_duration: Option<f64>,
    pub repeat_count: Option<f64>,
    pub repeat_duration: Option<f64>,
    /// The shortest and the longest active duration.
    pub min: f64,
    pub max: f64,
    pub restart: Restart,
    pub freeze: bool,
}

/// Where an animation is at a moment: the progress through the simple duration (0 to 1) and the time since begin.
#[derive(Clone, Copy, Debug)]
pub(super) struct Position {
    pub begin: f64,
    pub fraction: f64,
    /// Completed repeats of the simple duration, for `accumulate`.
    pub iteration: u32,
}

/// A clock value: `1.5s`, `200ms`, `2min`, `1h`, `01:30`, `00:01:30.5` or a plain number of seconds, with an optional sign.
pub(super) fn clock(text: &str) -> Option<f64> {
    let text = text.trim();
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest.trim()),
        None => (1.0, text.strip_prefix('+').unwrap_or(text).trim()),
    };
    if body.contains(':') {
        let parts: Vec<f64> = body.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
        let seconds = match parts.as_slice() {
            [m, s] => m * 60.0 + s,
            [h, m, s] => h * 3600.0 + m * 60.0 + s,
            _ => return None,
        };
        return Some(sign * seconds);
    }
    let (number, scale) = [("ms", 0.001), ("min", 60.0), ("h", 3600.0), ("s", 1.0)]
        .iter()
        .find_map(|(unit, scale)| body.strip_suffix(unit).map(|n| (n, *scale)))
        .unwrap_or((body, 1.0));
    number
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| sign * v * scale)
}

/// A count of repeats without the rounding error of the times it comes from: 0.4 s - 0.3 s is a little more than 0.1 s.
fn settled(cycles: f64) -> f64 {
    let whole = cycles.round();
    if (cycles - whole).abs() <= CYCLE_TOLERANCE * whole.max(1.0) {
        whole
    } else {
        cycles
    }
}

fn duration(text: Option<&str>) -> Option<f64> {
    text.filter(|t| t.trim() != INDEFINITE && t.trim() != "media")
        .and_then(clock)
        .filter(|d| *d > 0.0)
}

pub(super) fn parse(node: Node) -> Timing {
    let repeat_count = node.attribute("repeatCount").map(str::trim).and_then(|c| {
        if c == INDEFINITE {
            Some(f64::INFINITY)
        } else {
            c.parse::<f64>().ok().filter(|v| *v > 0.0)
        }
    });
    let repeat_duration = node.attribute("repeatDur").and_then(|d| {
        if d.trim() == INDEFINITE {
            Some(f64::INFINITY)
        } else {
            clock(d).filter(|v| *v > 0.0)
        }
    });
    let max = duration(node.attribute("max")).unwrap_or(f64::INFINITY);
    let min = duration(node.attribute("min")).unwrap_or(0.0);
    let (min, max) = if min > max { (0.0, f64::INFINITY) } else { (min, max) };
    Timing {
        min,
        max,
        restart: match node.attribute("restart").map(str::trim) {
            Some("whenNotActive") => Restart::WhenNotActive,
            Some("never") => Restart::Never,
            _ => Restart::Always,
        },
        begins: Vec::new(),
        ends: Vec::new(),
        simple_duration: duration(node.attribute("dur")),
        repeat_count,
        repeat_duration,
        freeze: node.attribute("fill").map(str::trim) == Some("freeze"),
    }
}

/// A reference to another animation's `begin` or `end` plus an offset, `id.begin+2s`.
pub(super) fn sync_reference(token: &str) -> Option<(&str, bool, f64)> {
    let (id, rest) = token.split_once('.')?;
    let (point, offset) = match rest.find(['+', '-']).and_then(|at| rest.split_at_checked(at)) {
        Some((point, offset)) => (point, clock(offset)?),
        None => (rest, 0.0),
    };
    let is_begin = match point.trim() {
        "begin" => true,
        "end" => false,
        _ => return None,
    };
    Some((id.trim(), is_begin, offset))
}

/// Times of a `begin` or `end` list that do not depend on events; sync references are resolved against `others`.
pub(super) fn times(list: Option<&str>, default: &[f64], others: &HashMap<String, Timing>) -> Vec<f64> {
    let Some(list) = list else {
        return default.to_vec();
    };
    let mut out = Vec::new();
    for token in list.split(';').map(str::trim) {
        if token == INDEFINITE {
            continue;
        }
        if let Some(t) = clock(token) {
            out.push(t);
        } else if let Some((id, is_begin, offset)) = sync_reference(token)
            && let Some(timing) = others.get(id)
        {
            let base = if is_begin {
                timing.begins.first().copied()
            } else {
                timing.begins.first().map(|b| timing.active_end(*b))
            };
            out.extend(base.map(|b| b + offset));
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

impl Timing {
    /// How long the animation plays after a begin, `f64::INFINITY` when it does not end by itself.
    fn played_duration(&self) -> f64 {
        let whole = match (self.simple_duration, self.repeat_count, self.repeat_duration) {
            (Some(d), Some(n), Some(r)) => (d * n).min(r),
            (Some(d), Some(n), None) => d * n,
            (Some(_), None, Some(r)) | (None, _, Some(r)) => r,
            (Some(d), None, None) => d,
            (None, _, None) => f64::INFINITY,
        };
        whole.min(self.max)
    }

    /// The time the interval that starts at `begin` ends.
    pub(super) fn active_end(&self, begin: f64) -> f64 {
        let natural = begin + self.played_duration();
        self.ends
            .iter()
            .copied()
            .find(|e| *e > begin)
            .map_or(natural, |e| e.min(natural))
            .max(begin + self.min)
    }

    /// The begin of the last interval that has started at `time`.
    pub(super) fn last_begin(&self, time: f64) -> Option<f64> {
        let mut started = self.begins.iter().copied().take_while(|b| *b <= time);
        match self.restart {
            Restart::Always => started.last(),
            Restart::Never => started.next(),
            Restart::WhenNotActive => started.reduce(|current, begin| {
                if begin >= self.active_end(current) {
                    begin
                } else {
                    current
                }
            }),
        }
    }

    /// The state at `time`, `None` when the animation has no effect then.
    pub(super) fn position(&self, time: f64) -> Option<Position> {
        let begin = self.last_begin(time)?;
        // an interval `min` makes longer than the animation plays only holds what `fill` holds
        let end = self.active_end(begin).min(begin + self.played_duration());
        let (local, frozen) = if time >= end {
            if !self.freeze {
                return None;
            }
            (end - begin, true)
        } else {
            (time - begin, false)
        };
        let (fraction, iteration) = match self.simple_duration {
            Some(d) => {
                let cycles = settled(local / d);
                let part = cycles.fract();
                if frozen && part == 0.0 && cycles > 0.0 {
                    (1.0, cycles as u32 - 1)
                } else {
                    (part, cycles as u32)
                }
            }
            None => (0.0, 0),
        };
        Some(Position {
            begin,
            fraction,
            iteration,
        })
    }
}
