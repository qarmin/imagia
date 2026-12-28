//! Modular predictors, the weighted (self-correcting) predictor and MA tree properties; decodes one channel.

use super::ma::Tree;
use crate::{
    Error, Result,
    codecs::jxl_dec::{
        bitreader::{BitReader, unpack_signed},
        entropy::Decoder,
    },
    prelude::*,
};

const CODEC: &str = "jxl";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Predictor {
    Zero,
    West,
    North,
    AvgWestAndNorth,
    Select,
    Gradient,
    SelfCorrecting,
    NorthEast,
    NorthWest,
    WestWest,
    AvgWestAndNorthWest,
    AvgNorthAndNorthWest,
    AvgNorthAndNorthEast,
    AvgAll,
}

impl Predictor {
    pub(crate) fn from_u32(v: u32) -> Result<Self> {
        use Predictor::{
            AvgAll, AvgNorthAndNorthEast, AvgNorthAndNorthWest, AvgWestAndNorth, AvgWestAndNorthWest, Gradient, North,
            NorthEast, NorthWest, Select, SelfCorrecting, West, WestWest, Zero,
        };
        Ok(match v {
            0 => Zero,
            1 => West,
            2 => North,
            3 => AvgWestAndNorth,
            4 => Select,
            5 => Gradient,
            6 => SelfCorrecting,
            7 => NorthEast,
            8 => NorthWest,
            9 => WestWest,
            10 => AvgWestAndNorthWest,
            11 => AvgNorthAndNorthWest,
            12 => AvgNorthAndNorthEast,
            13 => AvgAll,
            _ => return Err(Error::corrupt(CODEC, "predictor")),
        })
    }
}

/// Parameters of the weighted predictor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WpHeader {
    p1: i64,
    p2: i64,
    p3: [i64; 5],
    weights: [u32; 4],
}

impl WpHeader {
    pub(crate) fn default_params() -> Self {
        Self {
            p1: 16,
            p2: 10,
            p3: [7, 7, 7, 0, 0],
            weights: [13, 12, 12, 12],
        }
    }

    pub(crate) fn parse(r: &mut BitReader) -> Result<Self> {
        if r.read_bool()? {
            return Ok(Self::default_params());
        }
        let p1 = i64::from(r.read(5)?);
        let p2 = i64::from(r.read(5)?);
        let mut p3 = [0i64; 5];
        for v in &mut p3 {
            *v = i64::from(r.read(5)?);
        }
        let mut weights = [0u32; 4];
        for v in &mut weights {
            *v = r.read(4)?;
        }
        Ok(Self { p1, p2, p3, weights })
    }
}

const fn div_lookup() -> [u32; 65] {
    let mut out = [0u32; 65];
    let mut i = 1;
    while i <= 64 {
        out[i] = (1u32 << 24) / i as u32;
        i += 1;
    }
    out
}

const DIV_LOOKUP: [u32; 65] = div_lookup();

pub(crate) struct WpPrediction {
    prediction: i64,
    max_error: i32,
    subpred: [i64; 4],
}

/// Weighted predictor state of one channel, advanced pixel by pixel in raster order.
pub(crate) struct Weighted {
    width: usize,
    x: usize,
    y: usize,
    header: WpHeader,
    true_err_row: Vec<i32>,
    subpred_err_row: Vec<[u32; 4]>,
    true_err_w: i32,
    true_err_nw: i32,
    true_err_n: i32,
    true_err_ne: i32,
    err_nw_ww: [u32; 4],
    err_n_w: [u32; 4],
    err_ne: [u32; 4],
}

impl WpPrediction {
    pub(crate) fn max_error(&self) -> i32 {
        self.max_error
    }
}

impl Weighted {
    pub(crate) fn new(width: usize, header: WpHeader) -> Self {
        Self {
            width,
            x: 0,
            y: 0,
            header,
            true_err_row: vec![0; width],
            subpred_err_row: vec![[0; 4]; width],
            true_err_w: 0,
            true_err_nw: 0,
            true_err_n: 0,
            true_err_ne: 0,
            err_nw_ww: [0; 4],
            err_n_w: [0; 4],
            err_ne: [0; 4],
        }
    }

    pub(crate) fn predict_at(&self, nb: &Neighbours) -> WpPrediction {
        self.predict(nb.n, nb.nw, nb.ne, nb.w, nb.nn)
    }

    pub(crate) fn predict(&self, n: i32, nw: i32, ne: i32, w: i32, nn: i32) -> WpPrediction {
        let h = &self.header;
        let (te_w, te_nw, te_n, te_ne) = (
            i64::from(self.true_err_w),
            i64::from(self.true_err_nw),
            i64::from(self.true_err_n),
            i64::from(self.true_err_ne),
        );
        let (n3, nw3, ne3, w3, nn3) = (
            i64::from(n) << 3,
            i64::from(nw) << 3,
            i64::from(ne) << 3,
            i64::from(w) << 3,
            i64::from(nn) << 3,
        );
        let subpred = [
            w3 + ne3 - n3,
            n3 - (((te_w + te_n + te_ne) * h.p1) >> 5),
            w3 - (((te_w + te_n + te_nw) * h.p2) >> 5),
            n3 - ((te_nw * h.p3[0] + te_n * h.p3[1] + te_ne * h.p3[2] + (nn3 - n3) * h.p3[3] + (nw3 - w3) * h.p3[4])
                >> 5),
        ];
        let mut weight = [0u32; 4];
        for i in 0..4 {
            let err_sum = self.err_nw_ww[i]
                .wrapping_add(self.err_n_w[i])
                .wrapping_add(self.err_ne[i]);
            let shift = ((u64::from(err_sum) + 1) >> 5).checked_ilog2().unwrap_or(0);
            weight[i] = 4 + ((h.weights[i] * DIV_LOOKUP[((err_sum >> shift) as usize + 1).min(64)]) >> shift);
        }
        let sum: u32 = weight.iter().sum();
        let log_weight = (u64::from(sum) >> 4).ilog2();
        for w in &mut weight {
            *w >>= log_weight;
        }
        let sum: u32 = weight.iter().sum();
        let mut s = (i64::from(sum) >> 1) - 1;
        for i in 0..4 {
            s += subpred[i] * i64::from(weight[i]);
        }
        let mut prediction = (s * i64::from(DIV_LOOKUP[sum as usize])) >> 24;
        if (te_n ^ te_w) | (te_n ^ te_nw) <= 0 {
            prediction = prediction.clamp(n3.min(w3).min(ne3), n3.max(w3).max(ne3));
        }
        let mut max_error = te_w;
        for e in [te_n, te_nw, te_ne] {
            if e.abs() > max_error.abs() {
                max_error = e;
            }
        }
        WpPrediction {
            prediction,
            max_error: max_error as i32,
            subpred,
        }
    }

    pub(crate) fn record(&mut self, p: &WpPrediction, sample: i32) {
        let scaled = i64::from(sample) << 3;
        let true_err = (p.prediction - scaled) as i32;
        let mut sub_err = [0u32; 4];
        for i in 0..4 {
            sub_err[i] = ((p.subpred[i].abs_diff(scaled) + 3) >> 3) as u32;
        }
        self.true_err_row[self.x] = true_err;
        self.subpred_err_row[self.x] = sub_err;
        self.x += 1;
        if self.x >= self.width {
            self.y += 1;
            self.x = 0;
            self.true_err_w = 0;
            self.true_err_n = self.true_err_row[0];
            self.true_err_nw = self.true_err_n;
            self.err_n_w = self.subpred_err_row[0];
            self.err_nw_ww = self.err_n_w;
            if self.width <= 1 {
                self.true_err_ne = self.true_err_n;
                self.err_ne = self.err_n_w;
            } else {
                self.true_err_ne = self.true_err_row[1];
                self.err_ne = self.subpred_err_row[1];
            }
        } else {
            self.true_err_w = true_err;
            self.true_err_nw = self.true_err_n;
            self.true_err_n = self.true_err_ne;
            self.err_nw_ww = self.err_n_w;
            self.err_n_w = self.err_ne;
            for i in 0..4 {
                self.err_n_w[i] = self.err_n_w[i].wrapping_add(sub_err[i]);
            }
            if self.x + 1 >= self.width {
                self.true_err_ne = self.true_err_n;
                self.err_ne = self.err_n_w;
            } else if self.y != 0 {
                self.true_err_ne = self.true_err_row[self.x + 1];
                self.err_ne = self.subpred_err_row[self.x + 1];
            }
        }
    }
}

pub(crate) struct Neighbours {
    w: i32,
    n: i32,
    nw: i32,
    ne: i32,
    nee: i32,
    ww: i32,
    nn: i32,
}

impl Neighbours {
    #[inline(always)]
    pub(crate) fn unclamped_gradient(&self) -> i32 {
        self.w.wrapping_sub(self.nw).wrapping_add(self.n)
    }

    /// Properties 4 to 14 of the specification; `prev_grad` is the gradient at the sample to the left (0 in the first column).
    #[inline(always)]
    pub(crate) fn property(&self, number: u32, prev_grad: i32) -> i32 {
        match number {
            4 => self.n.unsigned_abs() as i32,
            5 => self.w.unsigned_abs() as i32,
            6 => self.n,
            7 => self.w,
            8 => self.w.wrapping_sub(prev_grad),
            9 => self.unclamped_gradient(),
            10 => self.w.wrapping_sub(self.nw),
            11 => self.nw.wrapping_sub(self.n),
            12 => self.n.wrapping_sub(self.ne),
            13 => self.n.wrapping_sub(self.nn),
            14 => self.w.wrapping_sub(self.ww),
            _ => unreachable!("not a property of the neighbours"),
        }
    }
}

#[inline(always)]
pub(crate) fn neighbours(data: &[i32], width: usize, x: usize, y: usize) -> Neighbours {
    let at = y * width + x;
    let w = if x > 0 {
        data[at - 1]
    } else if y > 0 {
        data[at - width]
    } else {
        0
    };
    let n = if y > 0 { data[at - width] } else { w };
    let nw = if x > 0 && y > 0 { data[at - width - 1] } else { w };
    let ne = if y > 0 && x + 1 < width {
        data[at - width + 1]
    } else {
        n
    };
    let nee = if y > 0 && x + 2 < width {
        data[at - width + 2]
    } else {
        ne
    };
    let ww = if x >= 2 { data[at - 2] } else { w };
    let nn = if y >= 2 { data[at - 2 * width] } else { n };
    Neighbours {
        w,
        n,
        nw,
        ne,
        nee,
        ww,
        nn,
    }
}

fn gradient_clamped(n: i32, w: i32, nw: i32) -> i32 {
    let g = i64::from(n) + i64::from(w) - i64::from(nw);
    g.clamp(i64::from(w.min(n)), i64::from(w.max(n))) as i32
}

pub(crate) fn predict(predictor: Predictor, nb: &Neighbours, weighted: Option<&WpPrediction>) -> i32 {
    let (w, n, nw, ne) = (nb.w, nb.n, nb.nw, nb.ne);
    let avg = |a: i32, b: i32| i64::midpoint(i64::from(a), i64::from(b)) as i32;
    match predictor {
        Predictor::Zero => 0,
        Predictor::West => w,
        Predictor::North => n,
        Predictor::AvgWestAndNorth => avg(w, n),
        Predictor::Select => {
            if n.abs_diff(nw) < w.abs_diff(nw) {
                w
            } else {
                n
            }
        }
        Predictor::Gradient => gradient_clamped(n, w, nw),
        Predictor::SelfCorrecting => weighted.map_or(0, |p| ((p.prediction + 3) >> 3) as i32),
        Predictor::NorthEast => ne,
        Predictor::NorthWest => nw,
        Predictor::WestWest => nb.ww,
        Predictor::AvgWestAndNorthWest => avg(w, nw),
        Predictor::AvgNorthAndNorthWest => avg(n, nw),
        Predictor::AvgNorthAndNorthEast => avg(n, ne),
        Predictor::AvgAll => {
            let (n, w, nn, ww, nee, ne) = (
                i64::from(n),
                i64::from(w),
                i64::from(nb.nn),
                i64::from(nb.ww),
                i64::from(nb.nee),
                i64::from(ne),
            );
            ((6 * n - 2 * nn + 7 * w + ww + nee + 3 * ne + 8) / 16) as i32
        }
    }
}

/// Prediction of the pixel at (x, y) from the already decoded samples in `data`, for code that predicts outside of `decode_channel` (palette deltas).
pub(crate) fn predict_pixel(
    predictor: Predictor,
    weighted: Option<&Weighted>,
    data: &[i32],
    width: usize,
    x: usize,
    y: usize,
) -> (i32, Option<WpPrediction>) {
    let nb = neighbours(data, width, x, y);
    let wp = weighted.map(|w| w.predict(nb.n, nb.nw, nb.ne, nb.w, nb.nn));
    (predict(predictor, &nb, wp.as_ref()), wp)
}

/// Property of a previous channel at the same position: `kind` 0 absolute value, 1 value, 2 absolute difference to the gradient, 3 difference.
pub(crate) fn previous_channel_property(prev: &[i32], width: usize, x: usize, y: usize, kind: u32) -> i32 {
    let c = prev[y * width + x];
    match kind {
        0 => c.unsigned_abs() as i32,
        1 => c,
        _ => {
            let g = match (x, y) {
                (0, 0) => 0,
                (0, y) => prev[(y - 1) * width],
                (x, 0) => prev[x - 1],
                (x, y) => gradient_clamped(
                    prev[(y - 1) * width + x],
                    prev[y * width + x - 1],
                    prev[(y - 1) * width + x - 1],
                ),
            };
            if kind == 2 {
                c.abs_diff(g) as i32
            } else {
                c.wrapping_sub(g)
            }
        }
    }
}

/// Decodes the samples of one channel into `data` (`width * height`, zeroed). `prev` holds the earlier channels of the same size, newest first.
pub(crate) fn decode_channel(
    r: &mut BitReader,
    decoder: &mut Decoder,
    tree: &Tree,
    wp_header: &WpHeader,
    width: usize,
    height: usize,
    data: &mut [i32],
    prev: &[&[i32]],
    stream_index: u32,
    channel_index: u32,
    dist_multiplier: u32,
) -> Result<()> {
    let mut weighted = tree
        .needs_weighted_predictor()
        .then(|| Weighted::new(width, *wp_header));
    for y in 0..height {
        let mut prev_grad = 0i32;
        for x in 0..width {
            let nb = neighbours(data, width, x, y);
            let wp = weighted.as_ref().map(|wp| wp.predict(nb.n, nb.nw, nb.ne, nb.w, nb.nn));
            let max_error = wp.as_ref().map_or(0, |p| p.max_error);
            let leaf = tree.leaf(|p| match p {
                0 => channel_index as i32,
                1 => stream_index as i32,
                2 => y as i32,
                3 => x as i32,
                4..=14 => nb.property(p, prev_grad),
                15 => max_error,
                _ => match prev.get((p as usize - 16) / 4) {
                    Some(channel) => previous_channel_property(channel, width, x, y, (p - 16) % 4),
                    None => 0,
                },
            });
            let token = decoder.read_clustered(r, leaf.cluster, dist_multiplier)?;
            let diff = unpack_signed(token)
                .wrapping_mul(leaf.multiplier as i32)
                .wrapping_add(leaf.offset);
            let sample = diff.wrapping_add(predict(leaf.predictor, &nb, wp.as_ref()));
            data[y * width + x] = sample;
            if let (Some(state), Some(p)) = (weighted.as_mut(), wp.as_ref()) {
                state.record(p, sample);
            }
            prev_grad = nb.unclamped_gradient();
        }
        if r.overrun() {
            return Err(Error::corrupt(CODEC, "truncated modular stream").with_kind(crate::ErrorKind::Truncated));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_follow_the_edge_rules() {
        // 3x3 image 1..9
        let data: Vec<i32> = (1..=9).collect();
        let first = neighbours(&data, 3, 0, 0);
        assert_eq!((first.w, first.n, first.nw, first.ne), (0, 0, 0, 0));
        let mid = neighbours(&data, 3, 1, 1);
        assert_eq!((mid.w, mid.n, mid.nw, mid.ne, mid.ww, mid.nn), (4, 2, 1, 3, 4, 2));
        let left = neighbours(&data, 3, 0, 2);
        assert_eq!((left.w, left.n, left.nw, left.ne, left.nn), (4, 4, 4, 5, 1));
        let right = neighbours(&data, 3, 2, 1);
        assert_eq!((right.ne, right.nee), (3, 3));
    }

    #[test]
    fn simple_predictors() {
        let nb = Neighbours {
            w: 10,
            n: 20,
            nw: 12,
            ne: 30,
            nee: 40,
            ww: 8,
            nn: 18,
        };
        assert_eq!(predict(Predictor::Gradient, &nb, None), 18);
        assert_eq!(predict(Predictor::AvgWestAndNorth, &nb, None), 15);
        assert_eq!(predict(Predictor::Select, &nb, None), 20);
        assert_eq!(
            predict(Predictor::AvgAll, &nb, None),
            (6 * 20 - 2 * 18 + 7 * 10 + 8 + 40 + 3 * 30 + 8) / 16
        );
    }

    #[test]
    fn previous_channel_properties() {
        let prev = [1, 2, 3, 4, 5, 6, 7, 8, 9];
        assert_eq!(previous_channel_property(&prev, 3, 1, 1, 1), 5);
        // gradient of (n=2, w=4, nw=1) is clamp(5, 2, 4) = 4
        assert_eq!(previous_channel_property(&prev, 3, 1, 1, 3), 1);
        assert_eq!(previous_channel_property(&prev, 3, 1, 1, 2), 1);
    }

    #[test]
    fn division_table() {
        assert_eq!(DIV_LOOKUP[1], 1 << 24);
        assert_eq!(DIV_LOOKUP[2], 1 << 23);
    }
}
