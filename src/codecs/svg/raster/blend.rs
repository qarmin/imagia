//! The W3C compositing blend modes on premultiplied colour, following the formulas of Skia.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    PlusLighter,
    Clear,
    Source,
    Destination,
    DestOver,
    SourceIn,
    SourceOut,
    SourceAtop,
    DestIn,
    DestOut,
    DestAtop,
    Xor,
}

type Rgb = [f32; 3];

fn lum(c: Rgb) -> f32 {
    c[0] * 0.30 + c[1] * 0.59 + c[2] * 0.11
}

fn sat(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn set_sat(c: Rgb, s: f32) -> Rgb {
    let (mn, mx) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let range = mx - mn;
    if range == 0.0 {
        return [0.0; 3];
    }
    c.map(|v| (v - mn) * s / range)
}

fn set_lum(c: Rgb, l: f32) -> Rgb {
    let diff = l - lum(c);
    c.map(|v| v + diff)
}

fn clip_color(c: Rgb, a: f32) -> Rgb {
    let (mn, mx, l) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]), lum(c));
    let mut c = c;
    if mn < 0.0 && l > mn {
        c = c.map(|v| l + (v - l) * l / (l - mn));
    }
    if mx > a && mx > l {
        c = c.map(|v| l + (v - l) * (a - l) / (mx - l));
    }
    c.map(|v| v.max(0.0))
}

fn separable(mode: BlendMode, s: f32, d: f32, sa: f32, da: f32) -> f32 {
    let (inv_sa, inv_da) = (1.0 - sa, 1.0 - da);
    let rest = s * inv_da + d * inv_sa;
    match mode {
        BlendMode::Multiply => rest + s * d,
        BlendMode::Screen => s + d - s * d,
        BlendMode::Overlay => {
            rest + if 2.0 * d <= da {
                2.0 * s * d
            } else {
                sa * da - 2.0 * (da - d) * (sa - s)
            }
        }
        BlendMode::Darken => s + d - (s * da).max(d * sa),
        BlendMode::Lighten => s + d - (s * da).min(d * sa),
        BlendMode::ColorDodge => {
            if d == 0.0 {
                s * inv_da
            } else if s >= sa {
                s + d * inv_sa
            } else {
                sa * da.min(d * sa / (sa - s)) + rest
            }
        }
        BlendMode::ColorBurn => {
            if d >= da {
                d + s * inv_da
            } else if s == 0.0 {
                d * inv_sa
            } else {
                sa * (da - da.min((da - d) * sa / s)) + rest
            }
        }
        BlendMode::HardLight => {
            rest + if 2.0 * s <= sa {
                2.0 * s * d
            } else {
                sa * da - 2.0 * (da - d) * (sa - s)
            }
        }
        BlendMode::SoftLight => {
            let m = if da > 0.0 { d / da } else { 0.0 };
            let (s2, m4) = (2.0 * s, 4.0 * m);
            let dark_src = d * (sa + (s2 - sa) * (1.0 - m));
            let dark_dst = (m4 * m4 + m4) * (m - 1.0) + 7.0 * m;
            let lite_dst = m.sqrt() - m;
            let lite_src = d * sa + da * (s2 - sa) * if 4.0 * d <= da { dark_dst } else { lite_dst };
            rest + if s2 <= sa { dark_src } else { lite_src }
        }
        BlendMode::Difference => s + d - 2.0 * (s * da).min(d * sa),
        BlendMode::Exclusion => s + d - 2.0 * s * d,
        _ => s + d * inv_sa,
    }
}

impl BlendMode {
    /// The Porter-Duff factors `(source, destination)` applied to the premultiplied colours, `None` for the other modes.
    fn porter_duff(self, sa: f32, da: f32) -> Option<(f32, f32)> {
        Some(match self {
            Self::Clear => (0.0, 0.0),
            Self::Source => (1.0, 0.0),
            Self::Destination => (0.0, 1.0),
            Self::DestOver => (1.0 - da, 1.0),
            Self::SourceIn => (da, 0.0),
            Self::SourceOut => (1.0 - da, 0.0),
            Self::SourceAtop => (da, 1.0 - sa),
            Self::DestIn => (0.0, sa),
            Self::DestOut => (0.0, 1.0 - sa),
            Self::DestAtop => (1.0 - da, sa),
            Self::Xor => (1.0 - da, 1.0 - sa),
            _ => return None,
        })
    }

    /// Whether an empty source pixel still changes the destination, so the whole target has to be visited.
    pub fn affects_empty_source(self) -> bool {
        matches!(
            self,
            Self::Clear | Self::Source | Self::SourceIn | Self::SourceOut | Self::DestIn | Self::DestAtop
        )
    }

    /// Blends premultiplied `src` over `dst` (both `[r, g, b, a]` in 0..=1) and returns the premultiplied result.
    pub fn blend(self, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
        let (sa, da) = (src[3], dst[3]);
        if let Some((fs, fd)) = self.porter_duff(sa, da) {
            return core::array::from_fn(|i| src[i] * fs + dst[i] * fd);
        }
        let alpha = if self == Self::PlusLighter {
            (sa + da).min(1.0)
        } else {
            sa + da - sa * da
        };
        let (s, d) = ([src[0], src[1], src[2]], [dst[0], dst[1], dst[2]]);
        let rest = |i: usize, extra: f32| s[i] * (1.0 - da) + d[i] * (1.0 - sa) + extra;
        let rgb: Rgb = match self {
            Self::PlusLighter => core::array::from_fn(|i| (s[i] + d[i]).min(1.0)),
            Self::Normal => core::array::from_fn(|i| s[i] + d[i] * (1.0 - sa)),
            Self::Hue => {
                let c = clip_color(set_lum(set_sat(s.map(|v| v * sa), sat(d) * sa), lum(d) * sa), sa * da);
                core::array::from_fn(|i| rest(i, c[i]))
            }
            Self::Saturation => {
                let c = clip_color(set_lum(set_sat(d.map(|v| v * sa), sat(s) * da), lum(d) * sa), sa * da);
                core::array::from_fn(|i| rest(i, c[i]))
            }
            Self::Color => {
                let c = clip_color(set_lum(s.map(|v| v * da), lum(d) * sa), sa * da);
                core::array::from_fn(|i| rest(i, c[i]))
            }
            Self::Luminosity => {
                let c = clip_color(set_lum(d.map(|v| v * sa), lum(s) * da), sa * da);
                core::array::from_fn(|i| rest(i, c[i]))
            }
            mode => core::array::from_fn(|i| separable(mode, s[i], d[i], sa, da)),
        };
        [rgb[0], rgb[1], rgb[2], alpha]
    }
}
