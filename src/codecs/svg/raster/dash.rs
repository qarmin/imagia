//! Dashing of flattened contours.

use super::{
    budget::{Budget, LimitError},
    flatten::Contour,
};

/// A dash pattern that would cut one contour into more pieces than this is not applied (the line is drawn solid):
/// such a pattern is far below a pixel anyway, and the pieces would exhaust memory.
const MAX_DASHES_PER_CONTOUR: f32 = 65_536.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Dash {
    array: Vec<f32>,
    offset: f32,
}

impl Dash {
    /// An even number of non-negative finite lengths with a positive sum.
    pub fn new(array: Vec<f32>, offset: f32) -> Option<Self> {
        let ok = array.len() >= 2
            && array.len().is_multiple_of(2)
            && array.iter().all(|v| v.is_finite() && *v >= 0.0)
            && array.iter().sum::<f32>() > 0.0
            && offset.is_finite();
        ok.then_some(Self { array, offset })
    }
}

fn contour_length(c: &Contour) -> f32 {
    let mut total: f32 = c.points.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    if c.closed && c.points.len() > 1 {
        total += (c.points[0] - c.points[c.points.len() - 1]).length();
    }
    total
}

struct Cursor<'a> {
    array: &'a [f32],
    index: usize,
    remaining: f32,
}

impl<'a> Cursor<'a> {
    fn new(dash: &'a Dash) -> Self {
        let period: f32 = dash.array.iter().sum();
        let mut left = dash.offset.rem_euclid(period);
        let mut index = 0;
        while left >= dash.array[index] && left > 0.0 {
            left -= dash.array[index];
            index = (index + 1) % dash.array.len();
        }
        Self {
            array: &dash.array,
            index,
            remaining: dash.array[index] - left,
        }
    }

    fn on(&self) -> bool {
        self.index.is_multiple_of(2)
    }

    fn advance(&mut self) {
        self.index = (self.index + 1) % self.array.len();
        self.remaining = self.array[self.index];
    }
}

/// `Ok(None)` when the pattern is too fine for the length of a contour.
pub fn dash_contours(input: &[Contour], dash: &Dash, budget: &mut Budget) -> Result<Option<Vec<Contour>>, LimitError> {
    let period: f32 = dash.array.iter().sum();
    let pieces = dash.array.len() as f32 / 2.0;
    if input
        .iter()
        .any(|c| contour_length(c) / period * pieces > MAX_DASHES_PER_CONTOUR)
    {
        return Ok(None);
    }
    let mut out = Vec::new();
    for contour in input {
        dash_one(contour, dash, budget, &mut out)?;
    }
    Ok(Some(out))
}

#[allow(
    clippy::while_float,
    reason = "walks the edge in dash-sized steps; each step consumes a positive remainder"
)]
fn dash_one(c: &Contour, dash: &Dash, budget: &mut Budget, out: &mut Vec<Contour>) -> Result<(), LimitError> {
    let n = c.points.len();
    if n < 2 {
        return Ok(());
    }
    let mut cursor = Cursor::new(dash);
    let starts_on = cursor.on();
    let mut dashes: Vec<Contour> = Vec::new();
    let mut current: Option<Contour> = None;
    let edges = if c.closed { n } else { n - 1 };
    if starts_on {
        let mut first = Contour::default();
        first.points.push(c.points[0]);
        first.corner.push(true);
        current = Some(first);
    }
    for i in 0..edges {
        let (a, b) = (c.points[i], c.points[(i + 1) % n]);
        let corner_b = c.corner[(i + 1) % n];
        let length = (b - a).length();
        let mut done = 0.0;
        while done < length {
            let take = cursor.remaining.min(length - done);
            done += take;
            cursor.remaining -= take;
            let at = if done >= length {
                b
            } else {
                a + (b - a) * (done / length)
            };
            if let Some(d) = current.as_mut() {
                budget.spend(1)?;
                d.points.push(at);
                d.corner.push(corner_b || done < length);
            }
            if cursor.remaining <= 0.0 {
                let was_on = cursor.on();
                cursor.advance();
                if was_on {
                    dashes.extend(current.take());
                } else {
                    let mut d = Contour::default();
                    d.points.push(at);
                    d.corner.push(true);
                    current = Some(d);
                }
            }
        }
    }
    if let Some(open) = current.take() {
        dashes.push(open);
    }
    if c.closed && starts_on && cursor.on() && dashes.len() > 1 {
        let last = dashes.pop().unwrap_or_default();
        let first = core::mem::take(&mut dashes[0]);
        let mut merged = last;
        merged.points.extend_from_slice(&first.points[1..]);
        merged.corner.extend_from_slice(&first.corner[1..]);
        dashes[0] = merged;
    } else if c.closed && starts_on && cursor.on() && dashes.len() == 1 {
        let mut whole = c.clone();
        whole.closed = true;
        out.push(whole);
        return Ok(());
    }
    out.extend(dashes);
    Ok(())
}
