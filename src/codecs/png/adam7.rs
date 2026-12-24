use crate::prelude::*;

/// First column and row, column and row distance of the seven passes.
const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

pub(super) struct Pass {
    pub(super) x0: usize,
    pub(super) y0: usize,
    pub(super) dx: usize,
    pub(super) dy: usize,
    pub(super) width: usize,
    pub(super) height: usize,
}

pub(super) fn passes(interlaced: bool, w: usize, h: usize) -> Vec<Pass> {
    if !interlaced {
        return vec![Pass {
            x0: 0,
            y0: 0,
            dx: 1,
            dy: 1,
            width: w,
            height: h,
        }];
    }
    ADAM7
        .iter()
        .map(|&(x0, y0, dx, dy)| Pass {
            x0,
            y0,
            dx,
            dy,
            width: (w + dx - 1 - x0.min(w + dx - 1)) / dx,
            height: (h + dy - 1 - y0.min(h + dy - 1)) / dy,
        })
        .filter(|p| p.width > 0 && p.height > 0)
        .collect()
}

/// How much of a cut picture was read.
pub(super) struct Cut {
    /// Complete rows of every pass, in the order of the plan.
    pass_rows: Vec<usize>,
}

impl Cut {
    /// `stored` bytes were read of the passes, whose rows take `row_bytes(width)` each.
    pub(super) fn new(plan: &[Pass], stored: usize, row_bytes: impl Fn(usize) -> usize) -> Self {
        let mut left = stored;
        let pass_rows = plan
            .iter()
            .map(|p| {
                let bytes = row_bytes(p.width);
                let rows = (left / bytes).min(p.height);
                left = left.saturating_sub(p.height * bytes);
                rows
            })
            .collect();
        Self { pass_rows }
    }

    /// Leading rows that show something read from the file: the first pass of an interlaced picture stands for eight
    /// rows each.
    pub(super) fn valid_rows(&self, plan: &[Pass], height: usize) -> usize {
        (self.pass_rows[0] * plan[0].dy).min(height)
    }

    /// Gives every missing pixel the pixel of an earlier pass to the left or above, so that the picture is coarse
    /// instead of full of holes.
    pub(super) fn conceal<T: Copy>(&self, plan: &[Pass], pixels: &mut [T], width: usize, channels: usize) {
        for (pass, &rows) in plan.iter().zip(&self.pass_rows).skip(1) {
            for j in rows..pass.height {
                let y = pass.y0 + j * pass.dy;
                for i in 0..pass.width {
                    let x = pass.x0 + i * pass.dx;
                    let from = ((y - pass.y0) * width + x - pass.x0) * channels;
                    pixels.copy_within(from..from + channels, (y * width + x) * channels);
                }
            }
        }
    }
}
