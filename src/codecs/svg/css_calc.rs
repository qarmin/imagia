//! CSS math functions (`calc()`, `min()`, `max()`, `clamp()`) in property values, folded into one plain length when every term is an absolute length, a percentage, an `em` or a number.

const FUNCTIONS: [&str; 4] = ["calc(", "min(", "max(", "clamp("];
const MAX_DEPTH: usize = 16;
const PX_PER_INCH: f64 = 96.0;
const PX_PER_PT: f64 = PX_PER_INCH / 72.0;
const PX_PER_PC: f64 = PX_PER_INCH / 6.0;
const CM_PER_INCH: f64 = 2.54;
const MM_PER_CM: f64 = 10.0;
const Q_PER_CM: f64 = 40.0;

/// A linear combination of the units a length can have.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Quantity {
    px: f64,
    percent: f64,
    em: f64,
    number: f64,
}

impl Quantity {
    fn scaled(self, factor: f64) -> Self {
        Self {
            px: self.px * factor,
            percent: self.percent * factor,
            em: self.em * factor,
            number: self.number * factor,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            px: self.px + other.px,
            percent: self.percent + other.percent,
            em: self.em + other.em,
            number: self.number + other.number,
        }
    }

    fn is_number(self) -> bool {
        self.px == 0.0 && self.percent == 0.0 && self.em == 0.0
    }

    /// The single quantity that stands for the value when all values of a comparison are of one kind.
    fn comparable(self, other: Self) -> Option<(f64, f64)> {
        let kind = |q: Self| [q.px != 0.0, q.percent != 0.0, q.em != 0.0, q.number != 0.0];
        let (a, b) = (kind(self), kind(other));
        let single = |k: [bool; 4]| k.iter().filter(|set| **set).count() <= 1;
        if !single(a) || !single(b) {
            return None;
        }
        let same = a == b || a.iter().all(|s| !s) || b.iter().all(|s| !s);
        same.then_some((
            self.px + self.percent + self.em + self.number,
            other.px + other.percent + other.em + other.number,
        ))
    }

    fn text(self) -> Option<String> {
        let kinds = [self.px != 0.0, self.percent != 0.0, self.em != 0.0, self.number != 0.0];
        if kinds.iter().filter(|set| **set).count() > 1 {
            return None;
        }
        Some(if self.percent != 0.0 {
            format!("{}%", self.percent)
        } else if self.em != 0.0 {
            format!("{}em", self.em)
        } else if self.number != 0.0 && self.px == 0.0 {
            self.number.to_string()
        } else {
            format!("{}px", self.px)
        })
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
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
                    product.scaled(other.number)
                } else if product.is_number() {
                    other.scaled(product.number)
                } else {
                    return None;
                };
            } else if self.eat(b'/') {
                let other = self.factor(depth)?;
                if !other.is_number() || other.number == 0.0 {
                    return None;
                }
                product = product.scaled(1.0 / other.number);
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
        let mut q = Quantity::default();
        match unit.as_str() {
            "" => q.number = value,
            "px" => q.px = value,
            "pt" => q.px = value * PX_PER_PT,
            "pc" => q.px = value * PX_PER_PC,
            "in" => q.px = value * PX_PER_INCH,
            "cm" => q.px = value * PX_PER_INCH / CM_PER_INCH,
            "mm" => q.px = value * PX_PER_INCH / CM_PER_INCH / MM_PER_CM,
            "q" => q.px = value * PX_PER_INCH / CM_PER_INCH / Q_PER_CM,
            "%" => q.percent = value,
            "em" => q.em = value,
            _ => return None,
        }
        Some(q)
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
            let mut parser = Parser { bytes, at };
            let name_end = at + function.len() - 1;
            parser.at = at;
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
        assert_eq!(fold("10px"), None);
        assert_eq!(fold("admin(1px)"), None);
    }
}
