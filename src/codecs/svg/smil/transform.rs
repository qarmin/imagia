//! Interpolation of transforms: the parameters of `animateTransform` and the function lists of CSS.

use super::{
    super::css_words::{split_arguments, split_at_closing},
    value,
};

const NONE: &str = "none";

/// The parameters of a `type` of `animateTransform` with the omitted ones filled in; `None` for a list of another length.
pub(super) fn parameters(kind: &str, text: &str) -> Option<String> {
    let numbers = value::numbers(text);
    let full: Vec<f64> = match (kind, numbers.as_slice()) {
        ("translate", [x]) => vec![*x, 0.0],
        ("scale", [both]) => vec![*both, *both],
        ("rotate", [angle]) => vec![*angle, 0.0, 0.0],
        ("translate" | "scale", [_, _]) | ("rotate", [_, _, _]) | ("skewX" | "skewY", [_]) => numbers,
        _ => return None,
    };
    Some(full.iter().map(f64::to_string).collect::<Vec<_>>().join(" "))
}

/// One function of a transform list with its omitted arguments written out.
#[derive(Clone, PartialEq, Debug)]
struct Function {
    name: String,
    arguments: Vec<String>,
}

impl Function {
    fn new(name: &str, arguments: &[&str]) -> Option<Self> {
        let (name, arguments) = match (name, arguments) {
            ("translate" | "translateX", [x]) => ("translate", vec![*x, "0"]),
            ("translateY", [y]) => ("translate", vec!["0", *y]),
            ("translateZ", [_]) => ("translate", vec!["0", "0"]),
            ("translate3d", [x, y, _]) => ("translate", vec![*x, *y]),
            ("scale", [both]) => ("scale", vec![*both, *both]),
            ("scaleZ", [_]) => ("scale", vec!["1", "1"]),
            ("scale3d", [x, y, _]) => ("scale", vec![*x, *y]),
            ("scaleX", [x]) => ("scale", vec![*x, "1"]),
            ("scaleY", [y]) => ("scale", vec!["1", *y]),
            ("rotate" | "rotateZ", [angle]) => ("rotate", vec![*angle]),
            ("translate" | "scale" | "skew", [_, _])
            | ("rotate", [_, _, _])
            | ("skewX" | "skewY", [_])
            | ("matrix", [_, _, _, _, _, _]) => (name, arguments.to_vec()),
            _ => return None,
        };
        Some(Self {
            name: name.to_owned(),
            arguments: arguments.into_iter().map(str::to_owned).collect(),
        })
    }

    /// The same function without effect.
    fn identity(&self) -> Self {
        let arguments: Vec<&str> = match self.name.as_str() {
            "scale" => vec!["1"; 2],
            "matrix" => vec!["1", "0", "0", "1", "0", "0"],
            _ => vec!["0"; self.arguments.len()],
        };
        Self {
            name: self.name.clone(),
            arguments: arguments.into_iter().map(str::to_owned).collect(),
        }
    }

    fn lerp(&self, other: &Self, t: f64) -> Option<String> {
        if self.name != other.name || self.arguments.len() != other.arguments.len() {
            return None;
        }
        let arguments: Vec<String> = self
            .arguments
            .iter()
            .zip(&other.arguments)
            .map(|(a, b)| value::lerp(a, b, t, false))
            .collect();
        Some(format!("{}({})", self.name, arguments.join(" ")))
    }
}

fn functions(text: &str) -> Option<Vec<Function>> {
    let mut rest = text.trim();
    let mut out = Vec::new();
    if rest == NONE {
        return Some(out);
    }
    while !rest.is_empty() {
        let (name, after) = rest.split_once('(')?;
        let (arguments, after) = split_at_closing(after)?;
        out.push(Function::new(name.trim(), &split_arguments(arguments))?);
        rest = after.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }
    Some(out)
}

/// `t` of the way from one transform list to another: function by function, the shorter list extended by functions without effect. `None` when the lists do not match (or hold functions that are not known).
pub(in crate::codecs::svg) fn lerp(a: &str, b: &str, t: f64) -> Option<String> {
    let (mut a, mut b) = (functions(a)?, functions(b)?);
    let common = a.len().min(b.len());
    let missing_in_a: Vec<Function> = b.iter().skip(common).map(Function::identity).collect();
    let missing_in_b: Vec<Function> = a.iter().skip(common).map(Function::identity).collect();
    a.extend(missing_in_a);
    b.extend(missing_in_b);
    let parts: Option<Vec<String>> = a.iter().zip(&b).map(|(x, y)| x.lerp(y, t)).collect();
    parts.map(|p| p.join(" "))
}

/// The same for the values of the properties `translate`, `rotate` and `scale`.
pub(in crate::codecs::svg) fn lerp_individual(property: &str, a: &str, b: &str, t: f64) -> Option<String> {
    let call = |value: &str| match value.trim() {
        NONE => NONE.to_owned(),
        value => format!("{property}({value})"),
    };
    let mixed = lerp(&call(a), &call(b), t)?;
    if mixed.is_empty() {
        return Some(NONE.to_owned());
    }
    let arguments = mixed.strip_prefix(property)?.strip_prefix('(')?.strip_suffix(')')?;
    Some(arguments.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{lerp, lerp_individual, parameters};

    #[test]
    fn lists_match_function_by_function() {
        let half = |a, b| lerp(a, b, 0.5);
        assert_eq!(half("none", "rotate(90deg)").as_deref(), Some("rotate(45deg)"));
        assert_eq!(half("rotate(1turn)", "none").as_deref(), Some("rotate(0.5turn)"));
        assert_eq!(
            half("translateX(10px)", "translate(20px, 4px) scale(3)").as_deref(),
            Some("translate(15px 2px) scale(2 2)")
        );
        assert_eq!(
            half("none", "matrix(3 0 0 1 8 0)").as_deref(),
            Some("matrix(2 0 0 1 4 0)")
        );
        assert_eq!(half("none", "none").as_deref(), Some(""));
        assert_eq!(half("rotate(1deg)", "scale(2)"), None);
        assert_eq!(half("unknown(1)", "none"), None);
        assert_eq!(
            lerp("translate(-50%)", "translateX(20px) rotate(4deg)", 0.25).as_deref(),
            Some("translate(calc(-50% * 0.75 + 20px * 0.25) 0) rotate(1deg)")
        );
        assert_eq!(
            half("translate(calc(100% - 4px), 2px)", "none").as_deref(),
            Some("translate(calc(calc(100% - 4px) * 0.5 + 0 * 0.5) 1px)")
        );
        assert_eq!(lerp_individual("scale", "none", "3", 0.5).as_deref(), Some("2 2"));
        assert_eq!(
            lerp_individual("translate", "10px", "0 6px", 0.5).as_deref(),
            Some("5px 3px")
        );
    }

    #[test]
    fn omitted_parameters_get_their_defaults() {
        assert_eq!(parameters("translate", "5").as_deref(), Some("5 0"));
        assert_eq!(parameters("scale", "2").as_deref(), Some("2 2"));
        assert_eq!(parameters("rotate", "90").as_deref(), Some("90 0 0"));
        assert_eq!(parameters("rotate", "90,1,2").as_deref(), Some("90 1 2"));
        assert_eq!(parameters("rotate", "90 1"), None);
        assert_eq!(parameters("skewX", ""), None);
    }
}
