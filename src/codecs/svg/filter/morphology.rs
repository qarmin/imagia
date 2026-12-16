//! `feMorphology`: separable sliding window minimum or maximum in constant time per pixel (van Herk and
//! Gil-Werman), with the semantics of resvg: an eroding window that leaves the image gives transparent black.

use super::{Area, scratch::Scratch};

const CHANNELS: usize = 4;

#[inline(always)]
fn combine<const DILATE: bool>(dst: &mut [u8], a: &[u8], b: &[u8]) {
    let n = dst.len().min(a.len()).min(b.len());
    let (dst, a, b) = (&mut dst[..n], &a[..n], &b[..n]);
    for i in 0..n {
        dst[i] = if DILATE { a[i].max(b[i]) } else { a[i].min(b[i]) };
    }
}

/// Sliding extremes over `count` elements of `lane` bytes, windows of `window` elements: output `c` combines
/// the inputs `c..c + window`.
fn slide<const DILATE: bool>(input: &[u8], lane: usize, window: usize, out: &mut [u8]) {
    let count = input.len() / lane;
    let outputs = count + 1 - window;
    let mut prefix = Scratch::take(input.len());
    prefix.copy_from_slice(input);
    let mut suffix = Scratch::take(input.len());
    suffix.copy_from_slice(input);
    for i in 1..count {
        if i % window != 0 {
            let (done, rest) = prefix.split_at_mut(i * lane);
            let prev = &done[(i - 1) * lane..];
            let cur = &input[i * lane..][..lane];
            combine::<DILATE>(&mut rest[..lane], prev, cur);
        }
    }
    for i in (0..count.saturating_sub(1)).rev() {
        if i % window != window - 1 {
            let (head, done) = suffix.split_at_mut((i + 1) * lane);
            let cur = &input[i * lane..][..lane];
            combine::<DILATE>(&mut head[i * lane..], &done[..lane], cur);
        }
    }
    for c in 0..outputs {
        let a = &suffix[c * lane..][..lane];
        let b = &prefix[(c + window - 1) * lane..][..lane];
        combine::<DILATE>(&mut out[c * lane..][..lane], a, b);
    }
    Scratch::give(prefix);
    Scratch::give(suffix);
}

#[inline(always)]
pub(super) fn morphology(
    src: &[u8],
    dst: &mut [u8],
    width: usize,
    height: usize,
    area: Area,
    dilate: bool,
    radius: [usize; 2],
) {
    // A window wider than the plane sees the same pixels as one of the plane size.
    let [rx, ry] = [radius[0].min(width), radius[1].min(height)];
    let columns = Area {
        x0: area.x0.saturating_sub(rx),
        x1: (area.x1 + rx).min(width),
        y0: area.y0,
        y1: area.y1,
    };
    let identity = if dilate { u8::MIN } else { u8::MAX };
    let mut tmp = Scratch::take(width * height * CHANNELS);
    let (cw, rows, window) = (columns.width(), columns.y1.saturating_sub(columns.y0), 2 * rx + 1);
    if cw > 0 && rows > 0 {
        // One element per column holding all rows, so the window slides over wide vectorisable lanes.
        let lane = rows * CHANNELS;
        let mut line = Scratch::take((cw + 2 * rx) * lane);
        line.fill(identity);
        let first = columns.x0.saturating_sub(rx);
        let last = (columns.x1 + rx).min(width);
        for y in columns.y0..columns.y1 {
            let from = y * width * CHANNELS;
            for x in first..last {
                let to = (x + rx - columns.x0) * lane + (y - columns.y0) * CHANNELS;
                line[to..to + CHANNELS].copy_from_slice(&src[from + x * CHANNELS..][..CHANNELS]);
            }
        }
        let mut slid = Scratch::take(cw * lane);
        if dilate {
            slide::<true>(&line, lane, window, &mut slid);
        } else {
            slide::<false>(&line, lane, window, &mut slid);
        }
        for y in columns.y0..columns.y1 {
            let from = y * width * CHANNELS;
            for x in columns.x0..columns.x1 {
                let pixel = &slid[(x - columns.x0) * lane + (y - columns.y0) * CHANNELS..][..CHANNELS];
                let out = &mut tmp[from + x * CHANNELS..][..CHANNELS];
                if !dilate && (x < rx || x + rx >= width) {
                    out.fill(0);
                } else {
                    out.copy_from_slice(pixel);
                }
            }
        }
        Scratch::give(line);
        Scratch::give(slid);
    }
    if area.is_empty() {
        Scratch::give(tmp);
        return;
    }
    let (aw, ah, window) = (area.width(), area.height(), 2 * ry + 1);
    let lane = aw * CHANNELS;
    let mut plane = Scratch::take((ah + 2 * ry) * lane);
    for y in area.y0..area.y1 {
        let to = (y - area.y0 + ry) * lane;
        plane[to..to + lane].copy_from_slice(&tmp[(y * width + area.x0) * CHANNELS..][..lane]);
    }
    let mut slid = Scratch::take(ah * lane);
    if dilate {
        slide::<true>(&plane, lane, window, &mut slid);
    } else {
        slide::<false>(&plane, lane, window, &mut slid);
    }
    for y in area.y0..area.y1 {
        let row = &mut dst[(y * width + area.x0) * CHANNELS..][..lane];
        if !dilate && (y < ry || y + ry >= height) {
            row.fill(0);
        } else {
            row.copy_from_slice(&slid[(y - area.y0) * lane..][..lane]);
        }
    }
    Scratch::give(tmp);
    Scratch::give(plane);
    Scratch::give(slid);
}
