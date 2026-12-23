//! The filter primitives and filter functions of SVG, checked against the formulas of the Filter Effects specification.
#![cfg(feature = "svg")]
#![allow(clippy::unwrap_used)]

use std::fmt::Write;

use imagia::{Decode, Error, Pixels};

const SIDE: usize = 16;
const CLEAR: [u8; 4] = [0; 4];
const A: [u8; 3] = [200, 100, 50];
const B: [u8; 3] = [100, 200, 20];

struct Picture(Vec<[u8; 4]>);

impl Picture {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        self.0[y * SIDE + x]
    }
}

fn render(body: &str) -> Picture {
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}">{body}</svg>"#);
    let image = Decode::new(svg.as_bytes())
        .run()
        .unwrap_or_else(|e| panic!("{e}: {body}"));
    let Pixels::U8(data) = image.pixels() else {
        panic!("not 8-bit")
    };
    assert_eq!(image.channels(), 4);
    Picture(data.as_chunks::<4>().0.to_vec())
}

/// `content` through a filter over the whole canvas that works on sRGB values.
fn filtered(primitives: &str, content: &str) -> Picture {
    render(&format!(
        r#"<filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="{SIDE}" height="{SIDE}" color-interpolation-filters="sRGB">{primitives}</filter><g filter="url(#f)">{content}</g>"#
    ))
}

fn rect(x: usize, y: usize, width: usize, height: usize, [r, g, b]: [u8; 3]) -> String {
    format!(r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="rgb({r},{g},{b})"/>"#)
}

fn full(color: [u8; 3]) -> String {
    rect(0, 0, SIDE, SIDE, color)
}

fn flood(result: &str, [r, g, b]: [u8; 3], attributes: &str) -> String {
    format!(r#"<feFlood result="{result}" flood-color="rgb({r},{g},{b})" {attributes}/>"#)
}

/// One column per brightness step.
fn ramp() -> String {
    (0..SIDE).map(|x| rect(x, 0, 1, SIDE, [ramp_value(x); 3])).collect()
}

fn ramp_value(x: usize) -> u8 {
    (x * 17) as u8
}

fn opaque([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 255]
}

fn assert_close(got: [u8; 4], want: [f64; 4], tolerance: f64, what: &str) {
    let close = got
        .iter()
        .zip(want)
        .all(|(&g, w)| (f64::from(g) - w).abs() <= tolerance);
    assert!(close, "{what}: {got:?} instead of {want:?}");
}

/// The colour `f` gives for `color` in 0..=1, as opaque bytes.
fn opaque_from(color: [u8; 3], f: impl Fn([f64; 3]) -> [f64; 3]) -> [f64; 4] {
    let [r, g, b] = f(color.map(|v| f64::from(v) / 255.0)).map(|v| v.clamp(0.0, 1.0) * 255.0);
    [r, g, b, 255.0]
}

#[test]
fn offset_and_flood() {
    let picture = filtered(r#"<feOffset dx="3" dy="-2"/>"#, &rect(4, 4, 4, 4, A));
    for y in 0..SIDE {
        for x in 0..SIDE {
            let inside = (7..11).contains(&x) && (2..6).contains(&y);
            assert_eq!(picture.at(x, y), if inside { opaque(A) } else { CLEAR }, "{x} {y}");
        }
    }
    let picture = filtered(
        &flood("a", B, r#"x="2" y="3" width="5" height="6" flood-opacity="0.4""#),
        &full(A),
    );
    assert_close(picture.at(2, 3), [100.0, 200.0, 20.0, 102.0], 1.0, "flood");
    assert_close(picture.at(6, 8), [100.0, 200.0, 20.0, 102.0], 1.0, "flood");
    assert_eq!(
        (picture.at(1, 3), picture.at(7, 8), picture.at(6, 9)),
        (CLEAR, CLEAR, CLEAR)
    );
}

#[test]
fn composite_operators_choose_the_quadrants() {
    let (a, b) = (opaque(A), opaque(B));
    // Where both are, where only the first is, where only the second is.
    for (operator, both, first, second) in [
        ("over", a, a, b),
        ("in", a, CLEAR, CLEAR),
        ("out", CLEAR, a, CLEAR),
        ("atop", a, CLEAR, b),
        ("xor", CLEAR, a, b),
        ("lighter", [255, 255, 70, 255], a, b),
    ] {
        let half = SIDE / 2;
        let picture = filtered(
            &format!(
                r#"{}{}<feComposite in="a" in2="b" operator="{operator}" x="0" y="0" width="{SIDE}" height="{SIDE}"/>"#,
                flood("a", A, &format!(r#"x="0" y="0" width="{half}" height="{SIDE}""#)),
                flood("b", B, &format!(r#"x="0" y="0" width="{SIDE}" height="{half}""#)),
            ),
            &full(A),
        );
        let quadrants = [
            picture.at(2, 2),
            picture.at(2, 12),
            picture.at(12, 2),
            picture.at(12, 12),
        ];
        assert_eq!(quadrants, [both, first, second, CLEAR], "{operator}");
    }
}

#[test]
fn arithmetic_composite() {
    for k in [
        [0.0, 0.5, 0.5, 0.0],
        [1.0, 0.0, 0.0, 0.0],
        [0.5, 0.25, 0.25, 0.0],
        [0.0, 1.0, -0.5, 0.5],
    ] {
        let [k1, k2, k3, k4] = k;
        let picture = filtered(
            &format!(
                r#"{}{}<feComposite in="a" in2="b" operator="arithmetic" k1="{k1}" k2="{k2}" k3="{k3}" k4="{k4}"/>"#,
                flood("a", A, ""),
                flood("b", B, "")
            ),
            &full(A),
        );
        let formula = |a: f64, b: f64| k1 * a * b + k2 * a + k3 * b + k4;
        let second = B.map(|v| f64::from(v) / 255.0);
        assert!((formula(1.0, 1.0) - 1.0).abs() < 1.0e-9);
        let want = opaque_from(A, |a| [0, 1, 2].map(|c| formula(a[c], second[c])));
        assert_close(picture.at(5, 5), want, 1.0, &format!("{k:?}"));
    }
}

#[test]
fn blend_modes_of_opaque_colours() {
    type Mode = fn(f64, f64) -> f64;
    fn hard_light(s: f64, b: f64) -> f64 {
        if s <= 0.5 {
            2.0 * s * b
        } else {
            1.0 - 2.0 * (1.0 - s) * (1.0 - b)
        }
    }
    fn soft_light(s: f64, b: f64) -> f64 {
        if s <= 0.5 {
            return b - (1.0 - 2.0 * s) * b * (1.0 - b);
        }
        let d = if b <= 0.25 {
            ((16.0 * b - 12.0) * b + 4.0) * b
        } else {
            b.sqrt()
        };
        b + (2.0 * s - 1.0) * (d - b)
    }
    let modes: [(&str, Mode); 12] = [
        ("normal", |s, _| s),
        ("multiply", |s, b| s * b),
        ("screen", |s, b| s + b - s * b),
        ("darken", f64::min),
        ("lighten", f64::max),
        ("overlay", |s, b| hard_light(b, s)),
        ("hard-light", hard_light),
        ("soft-light", soft_light),
        ("color-dodge", |s, b| (b / (1.0 - s)).min(1.0)),
        ("color-burn", |s, b| 1.0 - ((1.0 - b) / s).min(1.0)),
        ("difference", |s, b| (s - b).abs()),
        ("exclusion", |s, b| s + b - 2.0 * s * b),
    ];
    for (name, mode) in modes {
        let picture = filtered(
            &format!(
                r#"{}<feBlend in="SourceGraphic" in2="b" mode="{name}"/>"#,
                flood("b", B, "")
            ),
            &full(A),
        );
        let back = B.map(|v| f64::from(v) / 255.0);
        let want = opaque_from(A, |s| [0, 1, 2].map(|c| mode(s[c], back[c])));
        assert_close(picture.at(5, 5), want, 1.0, name);
    }
}

fn hue_rotated([r, g, b]: [f64; 3], degrees: f64) -> [f64; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let row = |k: [f64; 9]| {
        let weight = |i: usize| k[i] + cos * k[i + 3] + sin * k[i + 6];
        weight(0) * r + weight(1) * g + weight(2) * b
    };
    [
        row([0.213, 0.715, 0.072, 0.787, -0.715, -0.072, -0.213, -0.715, 0.928]),
        row([0.213, 0.715, 0.072, -0.213, 0.285, -0.072, 0.143, 0.140, -0.283]),
        row([0.213, 0.715, 0.072, -0.213, -0.715, 0.928, -0.787, 0.715, 0.072]),
    ]
}

fn saturated([r, g, b]: [f64; 3], s: f64) -> [f64; 3] {
    let gray = 0.213 * r + 0.715 * g + 0.072 * b;
    [r, g, b].map(|v| gray + (v - gray) * s)
}

#[test]
fn color_matrix_types() {
    let run = |attributes: &str| filtered(&format!("<feColorMatrix {attributes}/>"), &full(A)).at(5, 5);
    assert_eq!(
        run(r#"type="matrix" values="0 0 1 0 0  1 0 0 0 0  0 1 0 0 0  0 0 0 1 0""#),
        [50, 200, 100, 255]
    );
    assert_eq!(run(r#"type="matrix" values="1 0 0""#), opaque(A));
    for s in [0.0, 0.4, 1.0] {
        let want = opaque_from(A, |c| saturated(c, s));
        assert_close(run(&format!(r#"type="saturate" values="{s}""#)), want, 1.0, "saturate");
    }
    for degrees in [0.0, 90.0, 200.0] {
        let want = opaque_from(A, |c| hue_rotated(c, degrees));
        let got = run(&format!(r#"type="hueRotate" values="{degrees}""#));
        assert_close(got, want, 1.0, "hueRotate");
    }
    let luminance = 0.2126 * 200.0 + 0.7152 * 100.0 + 0.0722 * 50.0;
    assert_close(
        run(r#"type="luminanceToAlpha""#),
        [0.0, 0.0, 0.0, luminance],
        1.0,
        "luminance",
    );
}

#[test]
fn component_transfer_functions() {
    let table = [0.2, 0.9, 0.1, 0.6];
    let list = table.map(|v| v.to_string()).join(" ");
    type Transfer<'a> = Box<dyn Fn(f64) -> f64 + 'a>;
    let functions: Vec<(String, Transfer)> = vec![
        (r#"type="identity""#.into(), Box::new(|c| c)),
        (
            format!(r#"type="table" tableValues="{list}""#),
            Box::new(|c| {
                let position = c * (table.len() - 1) as f64;
                let k = (position as usize).min(table.len() - 2);
                table[k] + (position - k as f64) * (table[k + 1] - table[k])
            }),
        ),
        (
            format!(r#"type="discrete" tableValues="{list}""#),
            Box::new(|c| table[((c * table.len() as f64) as usize).min(table.len() - 1)]),
        ),
        (
            r#"type="linear" slope="1.5" intercept="-0.25""#.into(),
            Box::new(|c| 1.5 * c - 0.25),
        ),
        (
            r#"type="gamma" amplitude="0.8" exponent="2.2" offset="0.1""#.into(),
            Box::new(|c| 0.8 * c.powf(2.2) + 0.1),
        ),
    ];
    for (attributes, transfer) in functions {
        let picture = filtered(
            &format!("<feComponentTransfer><feFuncG {attributes}/></feComponentTransfer>"),
            &ramp(),
        );
        for x in 0..SIDE {
            let value = ramp_value(x);
            let want = opaque_from([value; 3], |[r, g, b]| [r, transfer(g), b]);
            assert_close(picture.at(x, 7), want, 1.0, &format!("{attributes} of {value}"));
        }
    }
}

#[test]
fn morphology_grows_and_shrinks_a_rectangle() {
    for (operator, radius, xs, ys) in [
        ("dilate", "2 1", 2..14, 3..13),
        ("erode", "2 1", 6..10, 5..11),
        ("dilate", "100", 0..SIDE, 0..SIDE),
    ] {
        let picture = filtered(
            &format!(r#"<feMorphology operator="{operator}" radius="{radius}"/>"#),
            &rect(4, 4, 8, 8, A),
        );
        for y in 0..SIDE {
            for x in 0..SIDE {
                let inside = xs.contains(&x) && ys.contains(&y);
                let want = if inside { opaque(A) } else { CLEAR };
                assert_eq!(picture.at(x, y), want, "{operator} {radius} at {x} {y}");
            }
        }
    }
}

#[test]
fn convolution_uses_the_rotated_kernel_and_the_edge_mode() {
    let last = SIDE - 1;
    // The first weight belongs to the pixel right of and below the target.
    for (mode, beyond) in [
        ("duplicate", ramp_value(last)),
        ("wrap", ramp_value(0)),
        ("mirror", ramp_value(last)),
    ] {
        let picture = filtered(
            &format!(r#"<feConvolveMatrix order="3" kernelMatrix="1 0 0 0 0 0 0 0 0" edgeMode="{mode}"/>"#),
            &ramp(),
        );
        for x in 0..last {
            assert_eq!(picture.at(x, 5), opaque([ramp_value(x + 1); 3]), "{mode} {x}");
        }
        assert_eq!(picture.at(last, 5), opaque([beyond; 3]), "{mode} edge");
    }
    let picture = filtered(
        r#"<feConvolveMatrix order="3" kernelMatrix="1 0 0 0 0 0 0 0 0" edgeMode="none"/>"#,
        &ramp(),
    );
    assert_eq!(picture.at(last, 5), CLEAR);
    let picture = filtered(
        r#"<feConvolveMatrix order="3 1" kernelMatrix="1 2 1" preserveAlpha="true"/>"#,
        &ramp(),
    );
    for x in 1..last {
        assert_eq!(picture.at(x, 5), opaque([ramp_value(x); 3]), "smooth {x}");
    }
    assert_close(picture.at(0, 5), [4.25, 4.25, 4.25, 255.0], 0.5, "smooth edge");
}

#[test]
fn displacement_moves_by_the_map() {
    // Red 1 moves by half the scale to one side, green 0 to the other.
    let picture = filtered(
        &format!(
            r#"{}<feDisplacementMap in="SourceGraphic" in2="m" scale="6" xChannelSelector="R" yChannelSelector="G"/>"#,
            flood("m", [255, 0, 0], "")
        ),
        &rect(6, 6, 4, 4, A),
    );
    for y in 0..SIDE {
        for x in 0..SIDE {
            let inside = (3..7).contains(&x) && (9..13).contains(&y);
            assert_eq!(picture.at(x, y), if inside { opaque(A) } else { CLEAR }, "{x} {y}");
        }
    }
}

#[test]
fn tile_repeats_the_cell_in_both_directions() {
    let picture = filtered(
        r#"<feOffset x="5" y="6" width="4" height="3"/><feTile/>"#,
        &format!("{}{}", full(B), rect(6, 7, 1, 1, A)),
    );
    for y in 0..SIDE {
        for x in 0..SIDE {
            let marked = x % 4 == 6 % 4 && y % 3 == 7 % 3;
            assert_eq!(picture.at(x, y), opaque(if marked { A } else { B }), "{x} {y}");
        }
    }
}

#[test]
fn a_tile_larger_than_the_canvas_changes_nothing() {
    for size in ["4e9", "1e30", "3e38"] {
        let picture = filtered(
            &format!(r#"<feOffset x="-3e9" y="-3e9" width="{size}" height="{size}"/><feTile/>"#),
            &rect(6, 7, 3, 2, A),
        );
        assert_eq!(
            (picture.at(6, 7), picture.at(8, 8), picture.at(9, 8)),
            (opaque(A), opaque(A), CLEAR),
            "{size}"
        );
    }
}

#[test]
fn merge_stacks_its_inputs_and_source_alpha_is_black() {
    let picture = filtered(
        r#"<feOffset in="SourceAlpha" dx="4" result="shadow"/><feMerge><feMergeNode in="shadow"/><feMergeNode in="SourceGraphic"/></feMerge>"#,
        &rect(2, 2, 6, 6, A),
    );
    assert_eq!(picture.at(3, 3), opaque(A));
    assert_eq!(picture.at(7, 3), opaque(A));
    assert_eq!(picture.at(9, 3), [0, 0, 0, 255]);
    assert_eq!(picture.at(12, 3), CLEAR);
}

#[test]
fn an_element_is_drawn_by_fe_image() {
    let picture = render(&format!(
        r##"<defs>{}</defs><filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="{SIDE}" height="{SIDE}"><feImage href="#r"/></filter><g filter="url(#f)">{}</g>"##,
        rect(3, 4, 5, 6, A).replace("<rect", r#"<rect id="r""#),
        full(B)
    ));
    assert_eq!((picture.at(3, 4), picture.at(7, 9)), (opaque(A), opaque(A)));
    assert_eq!((picture.at(2, 4), picture.at(8, 9)), (CLEAR, CLEAR));
}

#[test]
fn a_blurred_edge_follows_the_gaussian() {
    let sigma = 2.5;
    let picture = filtered(
        &format!(r#"<feGaussianBlur stdDeviation="{sigma} 0"/>"#),
        &rect(0, 0, 8, SIDE, [0; 3]),
    );
    for x in 0..SIDE {
        // The integral of the Gaussian over the rectangle, by summing thin slices.
        const SLICES: usize = 800;
        let centre = x as f64 + 0.5;
        let width = 8.0 / SLICES as f64;
        let covered: f64 = (0..SLICES)
            .map(|i| {
                let d = (i as f64 + 0.5) * width - centre;
                (-d * d / (2.0 * sigma * sigma)).exp() * width
            })
            .sum::<f64>()
            / (sigma * std::f64::consts::TAU.sqrt());
        assert_close(
            picture.at(x, 8),
            [0.0, 0.0, 0.0, covered * 255.0],
            4.0,
            &format!("column {x}"),
        );
    }
}

#[test]
fn light_on_a_flat_surface() {
    let run = |attributes: &str, light: &str| {
        filtered(
            &format!("<feDiffuseLighting {attributes}>{light}</feDiffuseLighting>"),
            &full(A),
        )
    };
    for elevation in [30.0f64, 60.0, 90.0] {
        let light = format!(r#"<feDistantLight azimuth="40" elevation="{elevation}"/>"#);
        let diffuse = run(r#"lighting-color="rgb(200,100,50)""#, &light);
        let want = opaque_from(A, |c| c.map(|v| v * elevation.to_radians().sin()));
        assert_close(diffuse.at(8, 8), want, 1.0, "diffuse");
    }
    let point = run(r#"surfaceScale="0""#, r#"<fePointLight x="8" y="8" z="6"/>"#);
    for (x, y) in [(8usize, 8usize), (12, 8), (2, 5), (15, 15)] {
        let d = (x as f64 - 8.0).hypot(y as f64 - 8.0);
        let v = 255.0 * 6.0 / d.hypot(6.0);
        assert_close(point.at(x, y), [v, v, v, 255.0], 1.0, "point light");
    }
    let spot = run(
        r#"surfaceScale="0""#,
        r#"<feSpotLight x="8" y="8" z="8" pointsAtX="8" pointsAtY="8" pointsAtZ="0" limitingConeAngle="20"/>"#,
    );
    assert_close(spot.at(8, 8), [255.0; 4], 1.0, "in the cone");
    assert_eq!(spot.at(14, 8), [0, 0, 0, 255], "outside the cone");
}

#[test]
fn specular_light_on_a_flat_surface() {
    let (elevation, exponent) = (50.0f64, 7);
    let picture = filtered(
        &format!(
            r#"<feSpecularLighting lighting-color="white" specularConstant="0.8" specularExponent="{exponent}"><feDistantLight azimuth="10" elevation="{elevation}"/></feSpecularLighting>"#
        ),
        &full(A),
    );
    // The halfway vector between the light and the eye leans half as far as the light.
    let half = ((90.0 - elevation) / 2.0).to_radians().cos();
    let alpha = 0.8 * half.powi(exponent) * 255.0;
    assert_close(picture.at(8, 8), [255.0, 255.0, 255.0, alpha], 1.0, "specular");
}

/// The reference code of the specification, without stitching.
struct Noise {
    lattice: Vec<usize>,
    gradient: Vec<Vec<[f64; 2]>>,
}

impl Noise {
    const SIZE: usize = 256;

    fn new(seed: i64) -> Self {
        let mut state = seed;
        let mut random = || {
            state = 16807 * (state % 127_773) - 2836 * (state / 127_773);
            if state <= 0 {
                state += 2_147_483_647;
            }
            state as usize
        };
        let mut lattice: Vec<usize> = (0..Self::SIZE).collect();
        let mut gradient = vec![vec![[0.0; 2]; Self::SIZE]; 4];
        for g in gradient.iter_mut().flatten() {
            for v in g.iter_mut() {
                *v = (random() % (2 * Self::SIZE)) as f64 / Self::SIZE as f64 - 1.0;
            }
            let length = g[0].hypot(g[1]);
            *g = g.map(|v| v / length);
        }
        for i in (1..Self::SIZE).rev() {
            lattice.swap(i, random() % Self::SIZE);
        }
        Self { lattice, gradient }
    }

    fn at(&self, channel: usize, [x, y]: [f64; 2]) -> f64 {
        let (cx, cy) = (x.floor(), y.floor());
        let (rx, ry) = (x - cx, y - cy);
        let corner = |dx: usize, dy: usize| {
            let column = self.lattice[(cx as usize + dx) % Self::SIZE];
            let g = self.gradient[channel][self.lattice[(column + cy as usize + dy) % Self::SIZE]];
            (rx - dx as f64) * g[0] + (ry - dy as f64) * g[1]
        };
        let curve = |t: f64| t * t * (3.0 - 2.0 * t);
        let mix = |t: f64, a: f64, b: f64| a + t * (b - a);
        let top = mix(curve(rx), corner(0, 0), corner(1, 0));
        let bottom = mix(curve(rx), corner(0, 1), corner(1, 1));
        mix(curve(ry), top, bottom)
    }
}

#[test]
fn turbulence_is_the_noise_of_the_specification() {
    let (seed, octaves, frequency) = (5, 3, [0.13, 0.21]);
    let noise = Noise::new(seed);
    for fractal in [false, true] {
        let name = if fractal { "fractalNoise" } else { "turbulence" };
        let picture = filtered(
            &format!(
                r#"<feTurbulence type="{name}" seed="{seed}" numOctaves="{octaves}" baseFrequency="{} {}"/>"#,
                frequency[0], frequency[1]
            ),
            &full(A),
        );
        for y in 0..SIDE {
            for x in 0..SIDE {
                let channel = |c: usize| {
                    let sum: f64 = (0..octaves)
                        .map(|octave| {
                            let factor = f64::from(1 << octave);
                            let v = noise.at(c, [x as f64 * frequency[0] * factor, y as f64 * frequency[1] * factor]);
                            (if fractal { v } else { v.abs() }) / factor
                        })
                        .sum();
                    (if fractal { f64::midpoint(sum, 1.0) } else { sum }).clamp(0.0, 1.0)
                };
                let (got, alpha) = (picture.at(x, y), channel(3));
                // Little alpha leaves little precision in the straight colours.
                for c in 0..3 {
                    let premultiplied = f64::from(got[c]) * f64::from(got[3]) / 255.0;
                    let want = channel(c) * alpha * 255.0;
                    assert!(
                        (premultiplied - want).abs() <= 1.6,
                        "{name} {x} {y} channel {c}: {premultiplied} instead of {want}"
                    );
                }
                assert!((f64::from(got[3]) - alpha * 255.0).abs() <= 1.0, "{name} {x} {y} alpha");
            }
        }
    }
}

#[test]
fn filter_functions_of_css() {
    let run = |functions: &str| render(&format!(r#"<g filter="{functions}">{}</g>"#, full(A))).at(8, 8);
    let gray = |[r, g, b]: [f64; 3]| [0.2126 * r + 0.7152 * g + 0.0722 * b; 3];
    let sepia = |[r, g, b]: [f64; 3]| {
        [
            0.393 * r + 0.769 * g + 0.189 * b,
            0.349 * r + 0.686 * g + 0.168 * b,
            0.272 * r + 0.534 * g + 0.131 * b,
        ]
    };
    type Function<'a> = &'a dyn Fn([f64; 3]) -> [f64; 3];
    let cases: [(&str, Function); 10] = [
        ("grayscale(1)", &gray),
        ("sepia(100%)", &sepia),
        ("invert(1)", &|c| c.map(|v| 1.0 - v)),
        ("invert(0.25)", &|c| c.map(|v| 0.25 + v * 0.5)),
        ("brightness(0.5)", &|c| c.map(|v| v * 0.5)),
        ("brightness(150%)", &|c| c.map(|v| v * 1.5)),
        ("contrast(0.5)", &|c| c.map(|v| (v - 0.5) * 0.5 + 0.5)),
        ("saturate(0.3)", &|c| saturated(c, 0.3)),
        ("hue-rotate(75deg)", &|c| hue_rotated(c, 75.0)),
        ("brightness(0.5) invert(1)", &|c| c.map(|v| 1.0 - v * 0.5)),
    ];
    for (functions, f) in cases {
        assert_close(run(functions), opaque_from(A, f), 1.0, functions);
    }
    assert_close(run("opacity(0.4)"), [200.0, 100.0, 50.0, 102.0], 1.0, "opacity");

    let picture = render(&format!(
        r#"<g filter="drop-shadow(4 3 0 rgb(100,200,20))">{}</g>"#,
        rect(2, 2, 5, 5, A)
    ));
    assert_eq!((picture.at(6, 6), picture.at(8, 8)), (opaque(A), opaque(B)));
    assert_eq!((picture.at(1, 1), picture.at(11, 9)), (CLEAR, CLEAR));
}

#[test]
fn huge_values_do_not_overflow() {
    let (mut documents, mut panics) = (0, Vec::new());
    for value in ["1e30", "-1e30", "1e19", "-1e19", "3e38", "2147483648", "-2147483649"] {
        let primitives = [
            format!(r#"<feOffset dx="{value}" dy="{value}"/>"#),
            format!(r#"<feOffset x="{value}" y="{value}" width="3e38" height="3e38"/><feTile/>"#),
            format!(r#"<feOffset x="{value}" y="1" width="1" height="1"/><feTile/>"#),
            format!(
                r#"{}<feDisplacementMap in="SourceGraphic" in2="m" scale="{value}" xChannelSelector="R" yChannelSelector="G"/>"#,
                flood("m", [255, 0, 0], "")
            ),
            format!(r#"<feMorphology operator="dilate" radius="{value}"/>"#),
            format!(r#"<feMorphology operator="erode" radius="{value}"/>"#),
            format!(r#"<feGaussianBlur stdDeviation="{value}"/>"#),
            format!(r#"<feDropShadow dx="{value}" dy="{value}" stdDeviation="{value}"/>"#),
            format!(r#"<feTurbulence baseFrequency="{value}" seed="{value}" numOctaves="{value}"/>"#),
            format!(
                r#"<feTurbulence stitchTiles="stitch" x="{value}" y="{value}" width="{value}" baseFrequency="{value}" seed="{value}" numOctaves="9"/>"#
            ),
            format!(r#"<feConvolveMatrix order="{value}" kernelMatrix="1" targetX="{value}" bias="{value}"/>"#),
            format!(r#"<feConvolveMatrix order="1" kernelMatrix="{value}" divisor="{value}" targetX="{value}"/>"#),
            format!(
                r#"<feDiffuseLighting surfaceScale="{value}" diffuseConstant="{value}"><fePointLight x="{value}" z="{value}"/></feDiffuseLighting>"#
            ),
            format!(
                r#"<feSpecularLighting specularExponent="{value}"><feSpotLight x="{value}" pointsAtX="{value}" specularExponent="{value}" limitingConeAngle="{value}"/></feSpecularLighting>"#
            ),
        ];
        for primitive in primitives {
            let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}">"#);
            write!(
                svg,
                r#"<filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="{SIDE}" height="{SIDE}">{primitive}</filter><g filter="url(#f)">{}</g></svg>"#,
                rect(2, 2, 9, 9, A)
            )
            .unwrap();
            if let Err(Error::Panic { message, .. }) = Decode::new(svg.as_bytes()).run() {
                panics.push(format!("{message}: {primitive}"));
            }
            documents += 1;
        }
    }
    assert_eq!((documents, panics), (7 * 14, Vec::<String>::new()));
}
