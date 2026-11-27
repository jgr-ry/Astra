//! The palette's calculator: arithmetic and unit conversions typed in the
//! palette ("23*1,21", "(4+6)/3", "200 + 10%", "5 km en millas", "30 c a f"),
//! answered at once, on the PC, without any AI. Pure: the app evaluates
//! what the page sends and copies the result itself.
//!
//! Only numbers, the four operations, powers, percentages, brackets, square
//! roots and a fixed list of units are read; anything else is not a sum (the
//! palette then offers what it always does). Nothing is ever executed.

use serde::Serialize;

/// The longest input read (a sum, not a document).
pub const MAX_INPUT: usize = 200;
/// How deep brackets may nest.
const MAX_DEPTH: usize = 40;

/// What a sum came to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub value: f64,
    /// The unit of the result ("mi", "°F"), for a conversion.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Num(f64),
    Op(char),
    Open,
    Close,
    Percent,
    Sqrt,
}

/// A number as typed: "1.5", "1,5" (a decimal comma), "1.000.000" or
/// "1,234.5" (thousands and a decimal point).
fn number(s: &str) -> Option<f64> {
    // Thousands come in groups of three: "1.000.000", never "1..2" or "1.23.4".
    let grouped = |int: &str, sep: char| {
        let mut parts = int.split(sep);
        let head = parts.next().unwrap_or("");
        (1..=3).contains(&head.len()) && parts.all(|g| g.len() == 3) && int.chars().all(|c| c.is_ascii_digit() || c == sep)
    };
    let dots = s.matches('.').count();
    let commas = s.matches(',').count();
    let plain = match (dots, commas) {
        (0, 0) => s.to_string(),
        (_, 0) if dots > 1 => grouped(s, '.').then(|| s.replace('.', ""))?,
        (0, _) if commas > 1 => grouped(s, ',').then(|| s.replace(',', ""))?,
        (0, 1) => s.replace(',', "."),
        (1, 0) => s.to_string(),
        _ => {
            // Both: the one that comes last is the decimal mark.
            let (thousands, decimal) = if s.rfind('.') > s.rfind(',') { (',', '.') } else { ('.', ',') };
            let (int, frac) = s.rsplit_once(decimal)?;
            if !grouped(int, thousands) || frac.contains(thousands) {
                return None;
            }
            s.replace(thousands, "").replace(decimal, ".")
        }
    };
    if plain.is_empty() || plain == "." {
        return None;
    }
    plain.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn tokens(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' => i += 1,
            '0'..='9' | '.' | ',' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == ',') {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                out.push(Tok::Num(number(&raw)?));
            }
            '+' | '-' | '*' | '/' | '^' => {
                out.push(Tok::Op(c));
                i += 1;
            }
            '×' | 'x' | 'X' => {
                out.push(Tok::Op('*'));
                i += 1;
            }
            '÷' | ':' => {
                out.push(Tok::Op('/'));
                i += 1;
            }
            '−' => {
                out.push(Tok::Op('-'));
                i += 1;
            }
            '(' => {
                out.push(Tok::Open);
                i += 1;
            }
            ')' => {
                out.push(Tok::Close);
                i += 1;
            }
            '%' => {
                out.push(Tok::Percent);
                i += 1;
            }
            '√' => {
                out.push(Tok::Sqrt);
                i += 1;
            }
            _ => {
                // "sqrt(", "raiz(", "arrel(": the only words a sum may hold.
                let rest: String = chars[i..].iter().collect::<String>().to_lowercase();
                let word = ["sqrt", "raiz", "raíz", "arrel"].into_iter().find(|w| rest.starts_with(w))?;
                out.push(Tok::Sqrt);
                i += word.chars().count();
            }
        }
    }
    Some(out)
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<Tok> {
        self.toks.get(self.at).copied()
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.peek();
        self.at += 1;
        t
    }

    /// `a + b`, `a - b`; `a + b%` is a plus b per cent of a, as calculators do.
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?.0;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek() {
            self.at += 1;
            let (rhs, percent) = self.term()?;
            let rhs = if percent { v * rhs } else { rhs };
            v = if op == '+' { v + rhs } else { v - rhs };
        }
        Some(v)
    }

    /// `a * b`, `a / b`; also whether it was a bare percentage ("10%").
    fn term(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut percent) = self.power()?;
        while let Some(Tok::Op(op @ ('*' | '/'))) = self.peek() {
            self.at += 1;
            let (rhs, _) = self.power()?;
            v = if op == '*' { v * rhs } else { v / rhs };
            percent = false;
        }
        Some((v, percent))
    }

    fn power(&mut self) -> Option<(f64, bool)> {
        let (base, percent) = self.unary()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.at += 1;
            let (exp, _) = self.power()?;
            return Some((base.powf(exp), false));
        }
        Some((base, percent))
    }

    fn unary(&mut self) -> Option<(f64, bool)> {
        match self.peek()? {
            Tok::Op('-') => {
                self.at += 1;
                let (v, p) = self.unary()?;
                Some((-v, p))
            }
            Tok::Op('+') => {
                self.at += 1;
                self.unary()
            }
            Tok::Sqrt => {
                self.at += 1;
                let (v, _) = self.unary()?;
                (v >= 0.0).then(|| (v.sqrt(), false))
            }
            _ => {
                let v = self.primary()?;
                if let Some(Tok::Percent) = self.peek() {
                    self.at += 1;
                    return Some((v / 100.0, true));
                }
                Some((v, false))
            }
        }
    }

    fn primary(&mut self) -> Option<f64> {
        match self.next()? {
            Tok::Num(n) => Some(n),
            Tok::Open => {
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return None;
                }
                let v = self.expr()?;
                self.depth -= 1;
                // A bracket left open at the end is closed (typing goes on).
                match self.peek() {
                    Some(Tok::Close) => {
                        self.at += 1;
                        Some(v)
                    }
                    None => Some(v),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// An arithmetic sum, when `input` is one: it must have an operation (a bare
/// number is not a sum) and only what a sum may hold.
fn arithmetic(input: &str) -> Option<f64> {
    let toks = tokens(input)?;
    let operations = toks
        .iter()
        .filter(|t| matches!(t, Tok::Op(_) | Tok::Percent | Tok::Sqrt))
        .count();
    // "-5" alone or "5" is a number, not a sum.
    let first_is_sign = matches!(toks.first(), Some(Tok::Op('-' | '+')));
    if operations == 0 || (operations == 1 && first_is_sign) {
        return None;
    }
    let mut p = Parser { toks, at: 0, depth: 0 };
    let v = p.expr()?;
    // Closing brackets typed past an open one are fine; anything else left is not.
    while let Some(Tok::Close) = p.peek() {
        p.at += 1;
    }
    (p.at == p.toks.len() && v.is_finite()).then_some(v)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Dim {
    Length,
    Mass,
    Volume,
    Data,
    Time,
    Speed,
    Temperature,
}

/// The units read, by their names in Spanish, English and Catalan: the
/// dimension, how many base units one is (metres, grams, litres, bytes,
/// seconds, metres per second) and how the result is written.
const UNITS: &[(&[&str], Dim, f64, &str)] = &[
    (
        &[
            "mm",
            "milimetro",
            "milimetros",
            "millimetre",
            "millimeter",
            "millimeters",
            "mil·límetres",
        ],
        Dim::Length,
        0.001,
        "mm",
    ),
    (
        &[
            "cm",
            "centimetro",
            "centimetros",
            "centimetre",
            "centimeter",
            "centimeters",
            "centímetres",
        ],
        Dim::Length,
        0.01,
        "cm",
    ),
    (
        &["m", "metro", "metros", "metre", "meter", "meters", "metres"],
        Dim::Length,
        1.0,
        "m",
    ),
    (
        &[
            "km",
            "kilometro",
            "kilometros",
            "kilometre",
            "kilometer",
            "kilometers",
            "quilometre",
            "quilometres",
        ],
        Dim::Length,
        1000.0,
        "km",
    ),
    (
        &["in", "pulgada", "pulgadas", "inch", "inches", "polzada", "polzades"],
        Dim::Length,
        0.0254,
        "in",
    ),
    (
        &["ft", "pie", "pies", "foot", "feet", "peu", "peus"],
        Dim::Length,
        0.3048,
        "ft",
    ),
    (
        &["yd", "yarda", "yardas", "yard", "yards", "iarda", "iardes"],
        Dim::Length,
        0.9144,
        "yd",
    ),
    (
        &["mi", "milla", "millas", "mile", "miles", "milles"],
        Dim::Length,
        1609.344,
        "mi",
    ),
    (
        &["mg", "miligramo", "miligramos", "milligram", "milligrams"],
        Dim::Mass,
        0.001,
        "mg",
    ),
    (
        &["g", "gramo", "gramos", "gram", "grams", "gramme", "grams"],
        Dim::Mass,
        1.0,
        "g",
    ),
    (
        &[
            "kg",
            "kilo",
            "kilos",
            "kilogramo",
            "kilogramos",
            "kilogram",
            "kilograms",
            "quilo",
            "quilos",
        ],
        Dim::Mass,
        1000.0,
        "kg",
    ),
    (
        &["t", "tonelada", "toneladas", "tonne", "tonnes", "tona", "tones"],
        Dim::Mass,
        1_000_000.0,
        "t",
    ),
    (
        &["oz", "onza", "onzas", "ounce", "ounces", "unça", "unces"],
        Dim::Mass,
        28.349_523_125,
        "oz",
    ),
    (
        &["lb", "lbs", "libra", "libras", "pound", "pounds", "lliura", "lliures"],
        Dim::Mass,
        453.592_37,
        "lb",
    ),
    (
        &[
            "ml",
            "mililitro",
            "mililitros",
            "millilitre",
            "milliliter",
            "milliliters",
            "mil·lilitres",
        ],
        Dim::Volume,
        0.001,
        "ml",
    ),
    (
        &["l", "litro", "litros", "litre", "liter", "liters", "litres"],
        Dim::Volume,
        1.0,
        "l",
    ),
    (
        &["gal", "galon", "galón", "galones", "gallon", "gallons", "galó", "galons"],
        Dim::Volume,
        3.785_411_784,
        "gal",
    ),
    (&["b", "byte", "bytes"], Dim::Data, 1.0, "B"),
    (&["kb"], Dim::Data, 1e3, "KB"),
    (&["mb"], Dim::Data, 1e6, "MB"),
    (&["gb"], Dim::Data, 1e9, "GB"),
    (&["tb"], Dim::Data, 1e12, "TB"),
    (&["kib"], Dim::Data, 1024.0, "KiB"),
    (&["mib"], Dim::Data, 1_048_576.0, "MiB"),
    (&["gib"], Dim::Data, 1_073_741_824.0, "GiB"),
    (
        &["s", "seg", "segundo", "segundos", "second", "seconds", "segon", "segons"],
        Dim::Time,
        1.0,
        "s",
    ),
    (
        &["min", "minuto", "minutos", "minute", "minutes", "minut", "minuts"],
        Dim::Time,
        60.0,
        "min",
    ),
    (&["h", "hora", "horas", "hour", "hours", "hores"], Dim::Time, 3600.0, "h"),
    (&["dia", "días", "dias", "day", "days", "dies"], Dim::Time, 86_400.0, "d"),
    (
        &["semana", "semanas", "week", "weeks", "setmana", "setmanes"],
        Dim::Time,
        604_800.0,
        "sem",
    ),
    (&["km/h", "kmh", "kph"], Dim::Speed, 1000.0 / 3600.0, "km/h"),
    (&["m/s"], Dim::Speed, 1.0, "m/s"),
    (&["mph"], Dim::Speed, 1609.344 / 3600.0, "mph"),
    (
        &["nudo", "nudos", "knot", "knots", "kn", "nus", "nusos"],
        Dim::Speed,
        1852.0 / 3600.0,
        "kn",
    ),
    (
        &["c", "ºc", "°c", "celsius", "centigrados", "centígrados", "graus"],
        Dim::Temperature,
        0.0,
        "°C",
    ),
    (&["f", "ºf", "°f", "fahrenheit"], Dim::Temperature, 1.0, "°F"),
    (&["k", "kelvin"], Dim::Temperature, 2.0, "K"),
];

fn fold(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .replace(['á', 'à'], "a")
        .replace(['é', 'è'], "e")
        .replace(['í', 'ï'], "i")
        .replace(['ó', 'ò'], "o")
        .replace(['ú', 'ü'], "u")
}

fn unit(name: &str) -> Option<(Dim, f64, &'static str)> {
    let n = fold(name);
    let n = n.strip_prefix("grados ").or_else(|| n.strip_prefix("degrees ")).unwrap_or(&n);
    UNITS
        .iter()
        .find(|(names, ..)| names.iter().any(|x| fold(x) == n))
        .map(|&(_, d, f, show)| (d, f, show))
}

fn temperature(v: f64, from: f64, to: f64) -> f64 {
    // Tags: 0 °C, 1 °F, 2 K.
    let c = match from as u8 {
        0 => v,
        1 => (v - 32.0) * 5.0 / 9.0,
        _ => v - 273.15,
    };
    match to as u8 {
        0 => c,
        1 => c * 9.0 / 5.0 + 32.0,
        _ => c + 273.15,
    }
}

/// "5 km en millas", "30 c a f", "2,5 kg to lb", "10 gb in mib".
fn conversion(input: &str) -> Option<Answer> {
    let lower = input.to_lowercase();
    let joints = [" en ", " a ", " in ", " to ", " -> ", " → ", " = "];
    let (left, right) = joints.iter().find_map(|j| lower.rsplit_once(j))?;
    let left = left.trim();
    // The number, then its unit ("5km" or "5 km"); the number may be a sum.
    let split = left
        .char_indices()
        .find(|&(_, c)| c.is_alphabetic() || c == '°' || c == 'º')
        .map(|(i, _)| i)?;
    let (amount, from) = left.split_at(split);
    let amount = amount.trim();
    let value = number(amount.replace(' ', "").as_str()).or_else(|| arithmetic(amount))?;
    let (dim, f, _) = unit(from)?;
    let (dim2, t, show) = unit(right)?;
    if dim != dim2 {
        return None;
    }
    let out = if dim == Dim::Temperature {
        temperature(value, f, t)
    } else {
        value * f / t
    };
    out.is_finite().then(|| Answer {
        value: out,
        unit: Some(show.to_string()),
    })
}

/// What `input` comes to, when it is a sum or a conversion; None otherwise
/// (words, a time like "17:30", a lone number, anything else).
pub fn evaluate(input: &str) -> Option<Answer> {
    let s = input.trim().trim_end_matches('=').trim();
    if s.is_empty() || s.chars().count() > MAX_INPUT {
        return None;
    }
    // A clock time or a date is not a division: "17:30", "3:15".
    if s.len() <= 5 && s.contains(':') && s.chars().all(|c| c.is_ascii_digit() || c == ':') {
        return None;
    }
    if let Some(a) = conversion(s) {
        return Some(a);
    }
    arithmetic(s).map(|value| Answer { value, unit: None })
}

/// The result as text to copy or show: up to 10 significant digits, no
/// trailing zeros, the decimal mark asked for (",": Spanish and Catalan).
pub fn format(value: f64, decimal_comma: bool) -> String {
    format_digits(value, 10, decimal_comma)
}

/// An answer as the palette shows it and copies it: a sum with up to 10
/// significant digits, a conversion with 6 (3.10686 mi, not 3.106855961).
pub fn format_answer(a: &Answer, decimal_comma: bool) -> String {
    format_digits(a.value, if a.unit.is_some() { 6 } else { 10 }, decimal_comma)
}

fn format_digits(value: f64, digits: i32, decimal_comma: bool) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let magnitude = value.abs().log10().floor() as i32;
    let decimals = (digits - 1 - magnitude).clamp(0, 12) as usize;
    let mut s = if value.abs() >= 1e15 || value.abs() < 1e-9 {
        format!("{value:e}")
    } else {
        let s = format!("{value:.decimals$}");
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
    };
    if s == "-0" {
        s = "0".into();
    }
    if decimal_comma {
        s = s.replace('.', ",");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> f64 {
        evaluate(s).unwrap_or_else(|| panic!("{s:?} should be a sum")).value
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn sums_as_people_type_them() {
        assert_eq!(v("2+2"), 4.0);
        assert!(close(v("23*1,21"), 27.83));
        assert!(close(v("23 x 1.21"), 27.83));
        assert_eq!(v("(4+6)/3*3"), 10.0);
        assert_eq!(v("2^10"), 1024.0);
        assert_eq!(v("2^3^2"), 512.0);
        assert_eq!(v("-3+5"), 2.0);
        assert_eq!(v("10 ÷ 4"), 2.5);
        assert_eq!(v("√16 + 1"), 5.0);
        assert_eq!(v("raiz(81)"), 9.0);
        assert_eq!(v("1.000.000 / 4"), 250_000.0);
        assert_eq!(v("1,234.5 * 2"), 2469.0);
        assert_eq!(v("(2+3"), 5.0);
        assert_eq!(v("7*6="), 42.0);
    }

    #[test]
    fn percentages_like_a_calculator() {
        assert!(close(v("200 + 10%"), 220.0));
        assert!(close(v("80 - 25%"), 60.0));
        assert!(close(v("15% * 200"), 30.0));
        assert!(close(v("50%"), 0.5));
    }

    #[test]
    fn what_is_not_a_sum_says_nothing() {
        for s in [
            "",
            "5",
            "-5",
            "hola",
            "ajustes",
            "17:30",
            "3:15",
            "llamar a Ana a las 5",
            "2+",
            "*3",
            "1/0",
            "(",
            "))",
            "2 + hola",
            "sqrt(-4)",
            "a las 8-9",
            "rm -rf /",
            "1..2+3",
        ] {
            assert_eq!(evaluate(s), None, "{s:?}");
        }
        assert_eq!(evaluate(&"1+".repeat(150)), None);
        assert_eq!(evaluate(&format!("{}1{}", "(".repeat(60), ")".repeat(60))), None);
    }

    #[test]
    fn units_in_three_languages() {
        let c = |s: &str| evaluate(s).unwrap_or_else(|| panic!("{s:?}"));
        let a = c("5 km en millas");
        assert!(close(a.value, 3.106_855_96));
        assert_eq!(a.unit.as_deref(), Some("mi"));
        assert!(close(c("30 c a f").value, 86.0));
        assert!(close(c("100 grados fahrenheit en celsius").value, 37.777_777_777_8));
        assert!(close(c("0 k to c").value, -273.15));
        assert!(close(c("2,5 kg to lb").value, 5.511_556_555_6));
        assert!(close(c("10 gb in mib").value, 9_536.743_164_062_5));
        assert!(close(c("120 km/h en mph").value, 74.564_543_068_4));
        assert!(close(c("3 hores a minuts").value, 180.0));
        assert!(close(c("12in to cm").value, 30.48));
        assert!(close(c("2*3 m en cm").value, 600.0));
        // Different things, or a word that is not a unit: no answer.
        assert_eq!(evaluate("5 km en kg"), None);
        assert_eq!(evaluate("5 km en casa"), None);
        assert_eq!(evaluate("ir a casa"), None);
    }

    #[test]
    fn results_are_written_short() {
        assert_eq!(format(27.83, false), "27.83");
        assert_eq!(format(27.83, true), "27,83");
        assert_eq!(format(0.1 + 0.2, false), "0.3");
        assert_eq!(format(1.0 / 3.0, false), "0.3333333333");
        assert_eq!(format(1024.0, false), "1024");
        assert_eq!(format(-0.0, false), "0");
        assert_eq!(format(2.5e20, false), "2.5e20");
        assert_eq!(format(-12.5, true), "-12,5");
        let mi = evaluate("5 km en millas").unwrap();
        assert_eq!(format_answer(&mi, false), "3.10686");
        assert_eq!(format_answer(&evaluate("23*1,21").unwrap(), true), "27,83");
    }
}
