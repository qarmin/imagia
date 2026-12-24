//! CSS math functions (`calc()`, `min()`, `max()`, `clamp()`) in property values: folded into one plain length when all terms have one unit, otherwise evaluated where the length is used.

use super::{
    attr::{Length, LengthUnit},
    units::Units,
};

const FUNCTIONS: [&str; 4] = ["calc(", "min(", "max(", "clamp("];
const MAX_DEPTH: usize = 16;
const PX_PER_INCH: f64 = 96.0;
const PX_PER_PT: f64 = PX_PER_INCH / 72.0;
const PX_PER_PC: f64 = PX_PER_INCH / 6.0;
const CM_PER_INCH: f64 = 2.54;
const MM_PER_CM: f64 = 10.0;
const Q_PER_CM: f64 = 40.0;
const DEGREES_PER_GRADIAN: f64 = 0.9;
const DEGREES_PER_TURN: f64 = 360.0;
const SECONDS_PER_MS: f64 = 0.001;

/// The kinds of terms that are added up separately.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Px,
    Percent,
    Em,
    Number,
    Degrees,
    Seconds,
}

impl Kind {
    const ALL: [Self; 6] = [
        Self::Px,
        Self::Percent,
        Self::Em,
        Self::Number,
        Self::Degrees,
        Self::Seconds,
    ];

    fn suffix(self) -> &'static str {
        match self {
            Self::Px => "px",
            Self::Percent => "%",
            Self::Em => "em",
            Self::Number => "",
            Self::Degrees => "deg",
            Self::Seconds => "s",
        }
    }
}

/// A sum of terms of different kinds.
#[derive(Clone, Copy, Debug)]
struct Quantity {
    terms: [f64; Kind::ALL.len()],
    /// What the value is when all terms are zero (`0 * 45deg` is an angle).
    kind: Kind,
}

impl Quantity {
    fn new(value: f64, kind: Kind) -> Self {
        let mut terms = [0.0; Kind::ALL.len()];
        terms[kind as usize] = value;
        Self { terms, kind }
    }

    fn get(self, kind: Kind) -> f64 {
        self.terms[kind as usize]
    }

    fn scaled(self, factor: f64) -> Self {
        Self {
            terms: self.terms.map(|term| term * factor),
            ..self
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            terms: core::array::from_fn(|i| self.terms[i] + other.terms[i]),
            kind: if self.kind == Kind::Number {
                other.kind
            } else {
                self.kind
            },
        }
    }

    fn is_number(self) -> bool {
        self.kind == Kind::Number
    }

    /// The only kind of term that is not zero, if there is one; `None` for a mixture.
    fn single_kind(self) -> Option<Option<Kind>> {
        let mut present = Kind::ALL.into_iter().filter(|k| self.get(*k) != 0.0);
        let first = present.next();
        present.next().is_none().then_some(first)
    }

    /// The two values as numbers of one kind; a zero is of any kind.
    fn comparable(self, other: Self) -> Option<(f64, f64)> {
        let (a, b) = (self.single_kind()?, other.single_kind()?);
        let kind = a.or(b).unwrap_or(Kind::Px);
        (a.unwrap_or(kind) == b.unwrap_or(kind)).then_some((self.get(kind), other.get(kind)))
    }

    fn text(self) -> Option<String> {
        let kind = self.single_kind()?.unwrap_or(self.kind);
        Some(format!("{}{}", self.get(kind), kind.suffix()))
    }
}

/// What relative units are resolved with; percentages are of `whole`.
#[derive(Clone, Copy)]
struct Context {
    units: Units,
    whole: f64,
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
    /// Without one, percentages and `em` stay as they are and other relative units fail.
    context: Option<Context>,
}

impl Parser<'_> {
    fn skip_spaces(&mut self) {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.skip_spaces();
        let found = self.bytes.get(self.at) == Some(&byte);
        self.at += usize::from(found);
        found
    }

    fn expression(&mut self, depth: usize) -> Option<Quantity> {
        if depth > MAX_DEPTH {
            return None;
        }
        let mut sum = self.term(depth)?;
        loop {
            if self.eat(b'+') {
                sum = sum.plus(self.term(depth)?);
            } else if self.eat(b'-') {
                sum = sum.plus(self.term(depth)?.scaled(-1.0));
            } else {
                return Some(sum);
            }
        }
    }

    fn term(&mut self, depth: usize) -> Option<Quantity> {
        let mut product = self.factor(depth)?;
        loop {
            if self.eat(b'*') {
                let other = self.factor(depth)?;
                product = if other.is_number() {
                    product.scaled(other.get(Kind::Number))
                } else if product.is_number() {
                    other.scaled(product.get(Kind::Number))
                } else {
                    return None;
                };
            } else if self.eat(b'/') {
                let other = self.factor(depth)?;
                let divisor = other.get(Kind::Number);
                if !other.is_number() || divisor == 0.0 {
                    return None;
                }
                product = product.scaled(1.0 / divisor);
            } else {
                return Some(product);
            }
        }
    }

    fn arguments(&mut self, depth: usize) -> Option<Vec<Quantity>> {
        let mut out = vec![self.expression(depth + 1)?];
        while self.eat(b',') {
            out.push(self.expression(depth + 1)?);
        }
        self.eat(b')').then_some(out)
    }

    fn factor(&mut self, depth: usize) -> Option<Quantity> {
        self.skip_spaces();
        if self.eat(b'(') {
            let inner = self.expression(depth + 1)?;
            return self.eat(b')').then_some(inner);
        }
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_alphabetic) {
            self.at += 1;
        }
        if self.at > start && self.bytes.get(self.at) == Some(&b'(') {
            let name = core::str::from_utf8(self.bytes.get(start..self.at)?)
                .ok()?
                .to_ascii_lowercase();
            self.at += 1;
            let args = self.arguments(depth)?;
            return function(&name, &args);
        }
        self.at = start;
        self.number()
    }

    fn number(&mut self) -> Option<Quantity> {
        let start = self.at;
        let digit_at = |bytes: &[u8], at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
        if matches!(self.bytes.get(self.at), Some(b'+' | b'-')) {
            self.at += 1;
        }
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
        {
            self.at += 1;
        }
        let exponent_sign = usize::from(matches!(self.bytes.get(self.at + 1), Some(b'+' | b'-')));
        if matches!(self.bytes.get(self.at), Some(b'e' | b'E')) && digit_at(self.bytes, self.at + 1 + exponent_sign) {
            self.at += 1 + exponent_sign;
            while digit_at(self.bytes, self.at) {
                self.at += 1;
            }
        }
        let value: f64 = core::str::from_utf8(self.bytes.get(start..self.at)?)
            .ok()?
            .parse()
            .ok()?;
        let unit_start = self.at;
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'%')
        {
            self.at += 1;
        }
        let unit = core::str::from_utf8(self.bytes.get(unit_start..self.at)?)
            .ok()?
            .to_ascii_lowercase();
        if let Some(Context { units, whole }) = self.context {
            return Some(match LengthUnit::of(&unit)? {
                LengthUnit::None => Quantity::new(value, Kind::Number),
                known => Quantity::new(units.resolve_against(Length::new(value, known), whole), Kind::Px),
            });
        }
        let (factor, kind) = match unit.as_str() {
            "" => (1.0, Kind::Number),
            "px" => (1.0, Kind::Px),
            "pt" => (PX_PER_PT, Kind::Px),
            "pc" => (PX_PER_PC, Kind::Px),
            "in" => (PX_PER_INCH, Kind::Px),
            "cm" => (PX_PER_INCH / CM_PER_INCH, Kind::Px),
            "mm" => (PX_PER_INCH / CM_PER_INCH / MM_PER_CM, Kind::Px),
            "q" => (PX_PER_INCH / CM_PER_INCH / Q_PER_CM, Kind::Px),
            "%" => (1.0, Kind::Percent),
            "em" => (1.0, Kind::Em),
            "deg" => (1.0, Kind::Degrees),
            "grad" => (DEGREES_PER_GRADIAN, Kind::Degrees),
            "rad" => (1f64.to_degrees(), Kind::Degrees),
            "turn" => (DEGREES_PER_TURN, Kind::Degrees),
            "s" => (1.0, Kind::Seconds),
            "ms" => (SECONDS_PER_MS, Kind::Seconds),
            _ => return None,
        };
        Some(Quantity::new(value * factor, kind))
    }
}

fn function(name: &str, args: &[Quantity]) -> Option<Quantity> {
    match (name, args) {
        ("calc", [only]) => Some(*only),
        ("min" | "max", [first, rest @ ..]) => rest.iter().try_fold(*first, |best, other| {
            let (a, b) = best.comparable(*other)?;
            let pick_other = if name == "min" { b < a } else { b > a };
            Some(if pick_other { *other } else { best })
        }),
        ("clamp", [low, value, high]) => {
            let (v, l) = value.comparable(*low)?;
            let (_, h) = value.comparable(*high)?;
            Some(if v < l {
                *low
            } else if v > h {
                *high
            } else {
                *value
            })
        }
        _ => None,
    }
}

pub(super) fn is_function(text: &str) -> bool {
    text.ends_with(')')
        && FUNCTIONS
            .iter()
            .any(|f| text.get(..f.len()).is_some_and(|start| start.eq_ignore_ascii_case(f)))
}

/// The length in user units of a `text` that is one math function; plain numbers count as pixels.
pub(super) fn evaluate(text: &str, units: Units, whole: f64) -> Option<f64> {
    let text = text.trim();
    if !is_function(text) {
        return None;
    }
    let mut parser = Parser {
        bytes: text.as_bytes(),
        at: 0,
        context: Some(Context { units, whole }),
    };
    let value = parser.factor(0)?;
    let length = value.get(Kind::Px) + value.get(Kind::Number);
    (parser.at == text.len() && length.is_finite()).then_some(length)
}

/// `value` with every math function replaced by the length it comes to; the function stays when it cannot be folded.
pub(super) fn fold(value: &str) -> Option<String> {
    if !value.contains('(') {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    if !FUNCTIONS.iter().any(|f| lower.contains(f)) {
        return None;
    }
    let (mut out, mut at) = (String::with_capacity(value.len()), 0);
    let bytes = value.as_bytes();
    while at < bytes.len() {
        let rest = lower.get(at..)?;
        let starts_function = FUNCTIONS
            .iter()
            .find(|f| rest.starts_with(**f))
            .filter(|_| at == 0 || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'-');
        if let Some(function) = starts_function {
            let mut parser = Parser {
                bytes,
                at,
                context: None,
            };
            let name_end = at + function.len() - 1;
            if let Some(folded) = parser.factor(0).and_then(Quantity::text) {
                out.push_str(&folded);
                at = parser.at;
                continue;
            }
            out.push_str(value.get(at..=name_end)?);
            at = name_end + 1;
            continue;
        }
        let next = value.get(at..)?.chars().next()?;
        out.push(next);
        at += next.len_utf8();
    }
    (out != value).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn math_functions_fold_into_lengths() {
        assert_eq!(fold("calc(2px*5)").as_deref(), Some("10px"));
        assert_eq!(fold("calc(5px * 2)").as_deref(), Some("10px"));
        assert_eq!(fold("calc(1px + 9px)").as_deref(), Some("10px"));
        assert_eq!(fold("calc(2 * 5px)").as_deref(), Some("10px"));
        assert_eq!(fold("min(10px, 50px)").as_deref(), Some("10px"));
        assert_eq!(fold("max(2px, 1in)").as_deref(), Some("96px"));
        assert_eq!(fold("clamp(1px, 100px, 20px)").as_deref(), Some("20px"));
        assert_eq!(fold("calc(50% - 10%)").as_deref(), Some("40%"));
        assert_eq!(
            fold("translate(calc(1px + 2px) calc(3em))").as_deref(),
            Some("translate(3px 3em)")
        );
        assert_eq!(fold("calc((1px + 2px) * 2 / 3)").as_deref(), Some("2px"));
        assert_eq!(fold("calc(50% - 40px)"), None);
        assert_eq!(fold("calc(1px * 2px)"), None);
        assert_eq!(fold("calc(1px / 0)"), None);
        assert_eq!(fold("rotate(calc(0 * 45deg))").as_deref(), Some("rotate(0deg)"));
        assert_eq!(fold("calc(0.25turn + 10deg)").as_deref(), Some("100deg"));
        assert_eq!(fold("calc(2 * 250ms + 1s)").as_deref(), Some("1.5s"));
        assert_eq!(fold("calc(1 - 1)").as_deref(), Some("0"));
        assert_eq!(fold("calc(1s + 1px)"), None);
        assert_eq!(fold("10px"), None);
        assert_eq!(fold("admin(1px)"), None);
    }
}
