//! Patches of the encoders: small shapes on a plain background (the letters of a text) go into a hidden reference frame, each once, and are added to the picture where they were.

use core::ops::Range;

use super::{
    bits::BitSink,
    entropy::{Coder, pack_signed},
};
use crate::{collections::HashMap, prelude::*};

/// Least connected area of one colour that counts as background.
const BACKGROUND_PIXELS: usize = 2048;
const MAX_SIDE: usize = 128;
/// Fewer pixels than this that differ from the background cost less than the position of a patch.
const MIN_SHAPE_PIXELS: usize = 4;
/// Runs of one colour are shorter than this on average in pictures without a plain background.
const MIN_MEAN_RUN: usize = 2;
/// Bounding boxes together may hold this many times the pixels of the picture.
const MAX_BOX_SHARE: usize = 2;
/// Decoders refuse more shapes than one for this many pixels.
const MIN_PIXELS_PER_SHAPE: usize = 16;

/// Reference slot of the shapes, which no other frame uses.
pub(super) const PATCH_SLOT: u64 = 3;
const BLEND_NONE: u32 = 0;
const BLEND_ADD: u32 = 2;

/// Contexts of the patch dictionary by their number in the specification.
const CONTEXTS: usize = 10;
const CONTEXT_COUNT_OF_SHAPES: u32 = 0;
const CONTEXT_SLOT: u32 = 1;
const CONTEXT_SIZE: u32 = 2;
const CONTEXT_REFERENCE_POSITION: u32 = 3;
const CONTEXT_FIRST_POSITION: u32 = 4;
const CONTEXT_BLEND_MODE: u32 = 5;
const CONTEXT_OFFSET: u32 = 6;
const CONTEXT_COUNT_OF_TARGETS: u32 = 7;

struct Shape {
    width: usize,
    height: usize,
    /// Differences to the background, one plane after the other, zero outside of the shape.
    samples: Vec<i32>,
    /// Top left corners in the picture, row by row.
    targets: Vec<(usize, usize)>,
}

/// What the patches do to an alpha channel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AlphaChannel {
    Absent,
    /// The last plane of the picture, taken apart with the others.
    InPatches,
    /// Not among the planes; its place in the reference frame stays unused.
    Untouched,
}

/// A picture taken apart.
pub(super) struct Patched {
    /// Pixels of the shapes, with a pixel of the background that takes their place.
    pub covered: Vec<(Range<usize>, usize)>,
    /// The planes of the reference frame, which hold the differences to the background.
    pub reference: Vec<Vec<i32>>,
    pub reference_size: (usize, usize),
    /// The patch dictionary of the frame with the rest.
    pub dictionary: BitSink,
}

/// Pixels `start..end` of a row (counted from the first pixel of the picture) that have the same colour.
#[derive(Clone, Copy)]
struct Run {
    start: usize,
    end: usize,
}

struct Runs {
    all: Vec<Run>,
    /// Index of the first run of every row, and the count of all runs.
    rows: Vec<usize>,
}

impl Runs {
    fn new(planes: &[Vec<i32>], width: usize) -> Option<Self> {
        let pixels = planes[0].len();
        let mut runs = Self {
            all: Vec::new(),
            rows: vec![0],
        };
        for row in (0..pixels).step_by(width) {
            let mut start = row;
            for i in row + 1..row + width {
                if !same(planes, i, i - 1) {
                    runs.all.push(Run { start, end: i });
                    start = i;
                }
            }
            runs.all.push(Run {
                start,
                end: row + width,
            });
            if runs.all.len() * MIN_MEAN_RUN > pixels {
                return None;
            }
            runs.rows.push(runs.all.len());
        }
        Some(runs)
    }

    /// Calls `touch` with every pair of runs of adjacent rows that share a column, or with `diagonal` at least a corner.
    fn for_each_contact(&self, width: usize, diagonal: bool, mut touch: impl FnMut(usize, usize)) {
        let reach = usize::from(diagonal);
        for rows in self.rows.windows(3) {
            let mut first = rows[0];
            for below in rows[1]..rows[2] {
                let Run { start, end } = self.all[below];
                while self.all[first].end + width + reach <= start {
                    first += 1;
                }
                (first..rows[1])
                    .take_while(|&above| self.all[above].start + width < end + reach)
                    .for_each(|above| touch(above, below));
            }
        }
    }
}

fn same(planes: &[Vec<i32>], a: usize, b: usize) -> bool {
    planes.iter().all(|p| p[a] == p[b])
}

/// Sets of runs; the root of a set is its first run.
struct Sets(Vec<usize>);

impl Sets {
    fn new(count: usize) -> Self {
        Self((0..count).collect())
    }

    fn root(&mut self, mut at: usize) -> usize {
        while self.0[at] != at {
            self.0[at] = self.0[self.0[at]];
            at = self.0[at];
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Whether each run belongs to a large area of one colour.
fn backgrounds(planes: &[Vec<i32>], width: usize, runs: &Runs) -> Vec<bool> {
    let count = runs.all.len();
    let mut areas = Sets::new(count);
    runs.for_each_contact(width, false, |above, below| {
        if same(planes, runs.all[above].start, runs.all[below].start) {
            areas.join(above, below);
        }
    });
    let mut pixels = vec![0usize; count];
    for (i, run) in runs.all.iter().enumerate() {
        pixels[areas.root(i)] += run.end - run.start;
    }
    (0..count).map(|i| pixels[areas.root(i)] >= BACKGROUND_PIXELS).collect()
}

/// Connected runs that are no background, with the box around them (`right` and `bottom` are outside).
struct Piece {
    runs: Vec<Run>,
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    /// A pixel of the background around the piece.
    background: Option<usize>,
    /// Backgrounds of several colours touch the piece.
    mixed: bool,
}

fn pieces(planes: &[Vec<i32>], width: usize, runs: &Runs) -> Vec<Piece> {
    let plain = backgrounds(planes, width, runs);
    if !plain.contains(&true) {
        return Vec::new();
    }
    let mut sets = Sets::new(runs.all.len());
    let mut borders: Vec<(usize, usize)> = Vec::new();
    let mut touch = |a: usize, b: usize| match (plain[a], plain[b]) {
        (false, false) => sets.join(a, b),
        (false, true) => borders.push((a, b)),
        (true, false) => borders.push((b, a)),
        (true, true) => {}
    };
    for row in runs.rows.windows(2) {
        (row[0] + 1..row[1]).for_each(|i| touch(i - 1, i));
    }
    runs.for_each_contact(width, true, touch);
    let mut piece_of = vec![usize::MAX; runs.all.len()];
    let mut pieces: Vec<Piece> = Vec::new();
    for (i, &run) in runs.all.iter().enumerate().filter(|&(i, _)| !plain[i]) {
        let root = sets.root(i);
        let (left, right, y) = (run.start % width, (run.end - 1) % width + 1, run.start / width);
        if root == i {
            piece_of[i] = pieces.len();
            pieces.push(Piece {
                runs: Vec::new(),
                left,
                right,
                top: y,
                bottom: y + 1,
                background: None,
                mixed: false,
            });
        }
        let piece = &mut pieces[piece_of[root]];
        piece.left = piece.left.min(left);
        piece.right = piece.right.max(right);
        piece.bottom = y + 1;
        piece.runs.push(run);
    }
    for (inner, outer) in borders {
        let piece = &mut pieces[piece_of[sets.root(inner)]];
        let pixel = runs.all[outer].start;
        match piece.background {
            None => piece.background = Some(pixel),
            Some(known) => piece.mixed |= !same(planes, known, pixel),
        }
    }
    pieces
        .retain(|p| !p.mixed && p.background.is_some() && p.right - p.left <= MAX_SIDE && p.bottom - p.top <= MAX_SIDE);
    pieces
}

/// The shapes with the pixels they cover, if some of them occur several times; the others go along, because shapes of one kind next to each other predict one another better than with the background between them.
fn find_shapes(
    planes: &[Vec<i32>],
    width: usize,
    single_area: usize,
) -> Option<(Vec<Shape>, Vec<(Range<usize>, usize)>)> {
    let runs = Runs::new(planes, width)?;
    let pieces = pieces(planes, width, &runs);
    let boxes: usize = pieces.iter().map(|p| (p.right - p.left) * (p.bottom - p.top)).sum();
    if boxes > planes[0].len() * MAX_BOX_SHARE {
        return None;
    }
    let mut known: HashMap<Vec<i32>, usize> = HashMap::new();
    let mut found: Vec<(Shape, Vec<usize>)> = Vec::new();
    let mut key: Vec<i32> = Vec::new();
    for (index, piece) in pieces.iter().enumerate() {
        let (w, h) = (piece.right - piece.left, piece.bottom - piece.top);
        let background = piece.background.expect("only pieces on a background are kept");
        key.clear();
        key.resize(w * h * planes.len(), 0);
        let mut differing = vec![false; w * h];
        for run in &piece.runs {
            let at = (run.start / width - piece.top) * w + run.start % width - piece.left;
            for (plane, out) in planes.iter().zip(key.chunks_exact_mut(w * h)) {
                let difference = plane[run.start] - plane[background];
                out[at..][..run.end - run.start].fill(difference);
                if difference != 0 {
                    differing[at..][..run.end - run.start].fill(true);
                }
            }
        }
        if differing.iter().filter(|&&d| d).count() < MIN_SHAPE_PIXELS {
            continue;
        }
        key.push(w as i32);
        let at = known.get(&key).copied().unwrap_or_else(|| {
            known.insert(key.clone(), found.len());
            let shape = Shape {
                width: w,
                height: h,
                samples: key[..key.len() - 1].to_vec(),
                targets: Vec::new(),
            };
            found.push((shape, Vec::new()));
            found.len() - 1
        });
        found[at].0.targets.push((piece.left, piece.top));
        found[at].1.push(index);
    }
    found.retain(|(shape, _)| shape.targets.len() > 1 || shape.width * shape.height <= single_area);
    if found.iter().all(|(shape, _)| shape.targets.len() == 1) || found.len() > planes[0].len() / MIN_PIXELS_PER_SHAPE {
        return None;
    }
    let covered = found
        .iter()
        .flat_map(|(_, members)| members)
        .flat_map(|&index| {
            let background = pieces[index].background.expect("only pieces on a background are kept");
            pieces[index]
                .runs
                .iter()
                .map(move |run| (run.start..run.end, background))
        })
        .collect();
    Some((found.into_iter().map(|(shape, _)| shape).collect(), covered))
}

/// Puts the background in place of the shapes.
pub(super) fn cover<T: Copy>(plane: &mut [T], covered: &[(Range<usize>, usize)]) {
    for (pixels, background) in covered {
        let value = plane[*background];
        plane[pixels.clone()].fill(value);
    }
}

/// Places the shapes on shelves, similar heights together; returns the corners and the size of the sheet.
fn shelves(shapes: &[Shape]) -> (Vec<(usize, usize)>, (usize, usize)) {
    let area: usize = shapes.iter().map(|s| s.width * s.height).sum();
    let widest = shapes.iter().map(|s| s.width).max().unwrap_or(1);
    let room = widest.max((area as f64).sqrt().ceil() as usize);
    let (mut x, mut y, mut shelf, mut width) = (0, 0, 0, 0);
    let corners = shapes
        .iter()
        .map(|shape| {
            if x + shape.width > room {
                y += shelf;
                (x, shelf) = (0, 0);
            }
            let corner = (x, y);
            x += shape.width;
            width = width.max(x);
            shelf = shelf.max(shape.height);
            corner
        })
        .collect();
    (corners, (width, y + shelf))
}

fn write_dictionary(shapes: &[Shape], corners: &[(usize, usize)], alpha: AlphaChannel) -> BitSink {
    let mut tokens = vec![(CONTEXT_COUNT_OF_SHAPES, shapes.len() as u32)];
    for (shape, &(x0, y0)) in shapes.iter().zip(corners) {
        tokens.extend([
            (CONTEXT_SLOT, PATCH_SLOT as u32),
            (CONTEXT_REFERENCE_POSITION, x0 as u32),
            (CONTEXT_REFERENCE_POSITION, y0 as u32),
            (CONTEXT_SIZE, shape.width as u32 - 1),
            (CONTEXT_SIZE, shape.height as u32 - 1),
            (CONTEXT_COUNT_OF_TARGETS, shape.targets.len() as u32 - 1),
        ]);
        let mut previous = None;
        for &(x, y) in &shape.targets {
            tokens.extend(match previous {
                None => [(CONTEXT_FIRST_POSITION, x as u32), (CONTEXT_FIRST_POSITION, y as u32)],
                Some((px, py)) => {
                    [x as i32 - px as i32, y as i32 - py as i32].map(|d| (CONTEXT_OFFSET, pack_signed(d)))
                }
            });
            previous = Some((x, y));
            tokens.push((CONTEXT_BLEND_MODE, BLEND_ADD));
            tokens.extend(match alpha {
                AlphaChannel::Absent => None,
                AlphaChannel::InPatches => Some((CONTEXT_BLEND_MODE, BLEND_ADD)),
                AlphaChannel::Untouched => Some((CONTEXT_BLEND_MODE, BLEND_NONE)),
            });
        }
    }
    let mut out = BitSink::new();
    let mut coder = Coder::build_ans(CONTEXTS, [&tokens[..]]);
    coder.write_header(&mut out);
    coder.write_stream(&mut out, &tokens);
    out
}

/// Takes a picture apart, `None` when nothing in it repeats; shapes that occur once are taken up to a box of `single_area` pixels.
pub(super) fn find(planes: &[Vec<i32>], width: usize, alpha: AlphaChannel, single_area: usize) -> Option<Patched> {
    let (mut shapes, covered) = find_shapes(planes, width, single_area)?;
    shapes.sort_by_key(|s| core::cmp::Reverse((s.height, s.width)));
    let (corners, (sheet_width, sheet_height)) = shelves(&shapes);
    let unused = usize::from(alpha == AlphaChannel::Untouched);
    let mut reference = vec![vec![0; sheet_width * sheet_height]; planes.len() + unused];
    for (shape, &(x0, y0)) in shapes.iter().zip(&corners) {
        let samples = shape.samples.chunks_exact(shape.width * shape.height);
        for (plane, samples) in reference.iter_mut().zip(samples) {
            for (y, row) in samples.chunks_exact(shape.width).enumerate() {
                plane[(y0 + y) * sheet_width + x0..][..shape.width].copy_from_slice(row);
            }
        }
    }
    Some(Patched {
        covered,
        reference,
        reference_size: (sheet_width, sheet_height),
        dictionary: write_dictionary(&shapes, &corners, alpha),
    })
}
