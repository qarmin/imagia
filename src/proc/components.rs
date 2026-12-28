use super::Gray;
use crate::{ColorType, Image, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connectivity {
    Four,
    Eight,
}

/// Labelled foreground regions: label 0 is background, regions are numbered from 1 in raster order of their first pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Components {
    pub width: usize,
    pub height: usize,
    pub labels: Vec<u32>,
    /// Number of regions.
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComponentStats {
    pub label: u32,
    pub area: usize,
    pub x: usize,
    pub y: usize,
    /// Bounding box size.
    pub width: usize,
    pub height: usize,
    pub centroid: (f32, f32),
}

fn find(parent: &mut [u32], mut a: u32) -> u32 {
    while parent[a as usize] != a {
        parent[a as usize] = parent[parent[a as usize] as usize];
        a = parent[a as usize];
    }
    a
}

/// Two-pass connected component labelling of the non-zero pixels.
pub fn connected_components(image: &Image, connectivity: Connectivity) -> Components {
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let mut labels = vec![0_u32; w * h];
    let mut parent: Vec<u32> = vec![0];
    for y in 0..h {
        for x in 0..w {
            if gray.at(x, y) == 0 {
                continue;
            }
            let mut near = [0_u32; 4];
            let mut n = 0;
            let mut push = |l: u32| {
                if l != 0 {
                    near[n] = l;
                    n += 1;
                }
            };
            if x > 0 {
                push(labels[y * w + x - 1]);
            }
            if y > 0 {
                push(labels[(y - 1) * w + x]);
                if connectivity == Connectivity::Eight {
                    if x > 0 {
                        push(labels[(y - 1) * w + x - 1]);
                    }
                    if x + 1 < w {
                        push(labels[(y - 1) * w + x + 1]);
                    }
                }
            }
            if n == 0 {
                let l = parent.len() as u32;
                parent.push(l);
                labels[y * w + x] = l;
            } else {
                let root = near[..n].iter().map(|&l| find(&mut parent, l)).min().unwrap_or(0);
                for &l in &near[..n] {
                    let r = find(&mut parent, l);
                    parent[r as usize] = root;
                }
                labels[y * w + x] = root;
            }
        }
    }
    let mut renumber = vec![0_u32; parent.len()];
    let mut count = 0;
    for l in &mut labels {
        if *l != 0 {
            let root = find(&mut parent, *l);
            if renumber[root as usize] == 0 {
                count += 1;
                renumber[root as usize] = count;
            }
            *l = renumber[root as usize];
        }
    }
    Components {
        width: w,
        height: h,
        labels,
        count,
    }
}

impl ComponentStats {
    /// The bounding box as a [`Rect`](super::Rect).
    pub fn rect(&self) -> super::Rect {
        super::Rect::new(self.x as i32, self.y as i32, self.width as u32, self.height as u32)
    }
}

impl Components {
    /// Area, bounding box and centroid of every region, indexed by `label - 1`.
    pub fn stats(&self) -> Vec<ComponentStats> {
        let mut stats: Vec<(usize, usize, usize, usize, usize, f64, f64)> =
            vec![(0, usize::MAX, usize::MAX, 0, 0, 0.0, 0.0); self.count as usize];
        for (i, &l) in self.labels.iter().enumerate() {
            if l == 0 {
                continue;
            }
            let (x, y) = (i % self.width, i / self.width);
            let s = &mut stats[l as usize - 1];
            s.0 += 1;
            s.1 = s.1.min(x);
            s.2 = s.2.min(y);
            s.3 = s.3.max(x);
            s.4 = s.4.max(y);
            s.5 += x as f64;
            s.6 += y as f64;
        }
        stats
            .iter()
            .enumerate()
            .map(|(i, s)| ComponentStats {
                label: i as u32 + 1,
                area: s.0,
                x: s.1,
                y: s.2,
                width: s.3 - s.1 + 1,
                height: s.4 - s.2 + 1,
                centroid: ((s.5 / s.0 as f64) as f32, (s.6 / s.0 as f64) as f32),
            })
            .collect()
    }
}

/// The outer boundary of one region, pixel by pixel in clockwise order (y down), starting at its first pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contour {
    pub label: u32,
    pub points: Vec<(usize, usize)>,
}

const DIRS: [(isize, isize); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

fn dir_index(dx: isize, dy: isize) -> usize {
    DIRS.iter().position(|&d| d == (dx, dy)).unwrap_or(0)
}

/// Outer contours of the 8-connected regions of the non-zero pixels (Moore neighbour tracing, holes are not traced).
pub fn find_contours(image: &Image) -> Vec<Contour> {
    let comps = connected_components(image, Connectivity::Eight);
    trace_regions(&comps.labels, comps.width, comps.height, comps.count)
}

/// Contours of the holes of the foreground: the 4-connected background regions that do not touch the image border,
/// numbered in raster order of their first pixel (`label` is the number among the holes, from 1).
pub fn find_hole_contours(image: &Image) -> Result<Vec<Contour>> {
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let mut background = vec![0_u8; w * h];
    for y in 0..h {
        for x in 0..w {
            background[y * w + x] = u8::from(gray.at(x, y) == 0);
        }
    }
    let mask = Image::from_u8(w as u32, h as u32, ColorType::Gray, background)?;
    let comps = connected_components(&mask, Connectivity::Four);
    let mut touches_border = vec![false; comps.count as usize + 1];
    for (i, &label) in comps.labels.iter().enumerate() {
        let (x, y) = (i % w, i / w);
        if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
            touches_border[label as usize] = true;
        }
    }
    let mut renumber = vec![0_u32; comps.count as usize + 1];
    let mut holes = 0;
    for label in 1..=comps.count as usize {
        if !touches_border[label] {
            holes += 1;
            renumber[label] = holes;
        }
    }
    let labels: Vec<u32> = comps.labels.iter().map(|&l| renumber[l as usize]).collect();
    Ok(trace_regions(&labels, w, h, holes))
}

fn trace_regions(labels: &[u32], w: usize, h: usize, count: u32) -> Vec<Contour> {
    let mut seen = vec![false; count as usize];
    let at = |x: isize, y: isize, label: u32| {
        x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && labels[y as usize * w + x as usize] == label
    };
    let mut out = Vec::new();
    for (i, &label) in labels.iter().enumerate() {
        if label == 0 || seen[label as usize - 1] {
            continue;
        }
        seen[label as usize - 1] = true;
        let start = ((i % w) as isize, (i / w) as isize);
        let mut points = vec![(start.0 as usize, start.1 as usize)];
        let (mut cur, mut back) = (start, (start.0 - 1, start.1));
        let mut second: Option<(isize, isize)> = None;
        let limit = 4 * w * h + 8;
        'trace: for _ in 0..limit {
            let from = dir_index(back.0 - cur.0, back.1 - cur.1);
            let mut moved = false;
            for k in 1..=8 {
                let idx = (from + k) % 8;
                let n = (cur.0 + DIRS[idx].0, cur.1 + DIRS[idx].1);
                if at(n.0, n.1, label) {
                    // the start pixel may join several branches, so only repeating the first step ends the contour
                    if cur == start && second == Some(n) {
                        points.pop();
                        break 'trace;
                    }
                    second.get_or_insert(n);
                    let prev = (idx + 7) % 8;
                    back = (cur.0 + DIRS[prev].0, cur.1 + DIRS[prev].1);
                    cur = n;
                    moved = true;
                    break;
                }
            }
            if !moved {
                break;
            }
            points.push((cur.0 as usize, cur.1 as usize));
        }
        out.push(Contour { label, points });
    }
    out
}

impl Contour {
    /// The convex hull of the contour points in clockwise order (y down), collinear points dropped.
    pub fn convex_hull(&self) -> Vec<(usize, usize)> {
        convex_hull(&self.points)
    }

    /// The area enclosed by the contour polygon (pixel centres as vertices).
    pub fn area(&self) -> f64 {
        super::contour_area(&self.points)
    }

    /// The length of the closed contour polygon.
    pub fn arc_length(&self) -> f64 {
        super::arc_length(&self.points, true)
    }

    /// The bounding box of the contour points.
    pub fn bounding_rect(&self) -> Option<super::Rect> {
        super::Rect::bounding(&self.points)
    }

    /// The smallest area rectangle around the contour.
    pub fn min_area_rect(&self) -> Option<super::RotatedRect> {
        super::min_area_rect(&self.points)
    }

    /// The contour reduced with the Douglas-Peucker algorithm; points further than `epsilon` from the simplified
    /// closed polygon are kept.
    pub fn simplify(&self, epsilon: f64) -> Vec<(usize, usize)> {
        simplify_closed(&self.points, epsilon)
    }
}

fn cross(o: (usize, usize), a: (usize, usize), b: (usize, usize)) -> i64 {
    let (ox, oy) = (o.0 as i64, o.1 as i64);
    (a.0 as i64 - ox) * (b.1 as i64 - oy) - (a.1 as i64 - oy) * (b.0 as i64 - ox)
}

/// The convex hull of a point set (Andrew's monotone chain), clockwise on screen (y down), collinear points dropped.
pub fn convex_hull(points: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut pts = points.to_vec();
    pts.sort_unstable();
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let mut hull: Vec<(usize, usize)> = Vec::with_capacity(pts.len() * 2);
    for pass in 0..2 {
        let start = hull.len();
        let iter: Box<dyn Iterator<Item = &(usize, usize)>> = if pass == 0 {
            Box::new(pts.iter())
        } else {
            Box::new(pts.iter().rev())
        };
        for &p in iter {
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0 {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

fn simplify_closed(points: &[(usize, usize)], epsilon: f64) -> Vec<(usize, usize)> {
    if points.len() < 4 {
        return points.to_vec();
    }
    let far = (0..points.len())
        .max_by_key(|&i| {
            let (dx, dy) = (
                points[i].0 as i64 - points[0].0 as i64,
                points[i].1 as i64 - points[0].1 as i64,
            );
            dx * dx + dy * dy
        })
        .unwrap_or(0);
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[far] = true;
    let mut closed = points.to_vec();
    closed.push(points[0]);
    simplify_range(&closed, 0, far, epsilon, &mut keep);
    simplify_range(&closed, far, points.len(), epsilon, &mut keep);
    points.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}

fn simplify_range(points: &[(usize, usize)], a: usize, b: usize, epsilon: f64, keep: &mut [bool]) {
    if b <= a + 1 {
        return;
    }
    let (pa, pb) = (points[a], points[b]);
    let (dx, dy) = (pb.0 as f64 - pa.0 as f64, pb.1 as f64 - pa.1 as f64);
    let len = dx.hypot(dy);
    let distance = |p: (usize, usize)| {
        let (px, py) = (p.0 as f64 - pa.0 as f64, p.1 as f64 - pa.1 as f64);
        if len == 0.0 {
            px.hypot(py)
        } else {
            (px * dy - py * dx).abs() / len
        }
    };
    let (mut best, mut best_d) = (a, -1.0);
    for i in a + 1..b {
        let d = distance(points[i]);
        if d > best_d {
            (best, best_d) = (i, d);
        }
    }
    if best_d > epsilon {
        keep[best] = true;
        simplify_range(points, a, best, epsilon, keep);
        simplify_range(points, best, b, epsilon, keep);
    }
}
