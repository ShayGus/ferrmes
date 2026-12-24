//! `"%s" % value`, for texts and for the messages of a log.

use ferrmes_base::python::float_text;

use crate::{arguments::class_name, prelude::*};

/// One `%` in a text: `%-10.3f`.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a letter of the format"
)]
struct Spec {
    is_left: bool,
    sign: bool,
    space: bool,
    other_form: bool,
    zeros: bool,
    width: usize,
    exact: Option<usize>,
}

impl Spec {
    /// Fills up to the width. `number` has its sign and its `0x` before the digits.
    fn fill(&self, prefix: &str, body: &str, is_number: bool) -> String {
        let count = prefix.chars().count() + body.chars().count();
        let missing = self.width.saturating_sub(count);
        if self.is_left {
            format!("{prefix}{body}{}", " ".repeat(missing))
        } else if self.zeros && is_number {
            format!("{prefix}{}{body}", "0".repeat(missing))
        } else {
            format!("{}{prefix}{body}", " ".repeat(missing))
        }
    }

    fn sign(&self, is_negative: bool) -> &'static str {
        match (is_negative, self.sign, self.space) {
            (true, ..) => "-",
            (_, true, _) => "+",
            (_, _, true) => " ",
            _ => "",
        }
    }

    fn whole(&self, kind: char, number: i128) -> String {
        let size = number.unsigned_abs();
        let (mark, mut digits) = match kind {
            'x' => ("0x", format!("{size:x}")),
            'X' => ("0X", format!("{size:X}")),
            'o' => ("0o", format!("{size:o}")),
            _ => ("", size.to_string()),
        };
        if let Some(exact) = self.exact {
            digits = "0".repeat(exact.saturating_sub(digits.len())) + &digits;
        }
        let mark = if self.other_form { mark } else { "" };
        self.fill(&format!("{}{mark}", self.sign(number < 0)), &digits, true)
    }

    fn float(&self, kind: char, number: f64) -> String {
        let size = number.abs();
        let exact = self.exact.unwrap_or(6);
        let mut body = if size.is_nan() {
            "nan".to_owned()
        } else if size.is_infinite() {
            "inf".to_owned()
        } else {
            match kind.to_ascii_lowercase() {
                'f' => format!("{size:.exact$}"),
                'e' => scientific(size, exact),
                _ => general(size, exact.max(1), self.other_form),
            }
        };
        if kind.is_ascii_uppercase() {
            body.make_ascii_uppercase();
        }
        let is_negative = number.is_sign_negative() && !number.is_nan();
        self.fill(self.sign(is_negative), &body, number.is_finite())
    }
}

/// `1.5e+03`.
pub(crate) fn scientific(number: f64, exact: usize) -> String {
    let text = format!("{number:.exact$e}");
    let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
    let power: i32 = power.parse().unwrap_or_default();
    let sign = if power < 0 { '-' } else { '+' };
    format!("{digits}e{sign}{:02}", power.unsigned_abs())
}

/// `%g`: the shorter one of the two forms.
pub(crate) fn general(number: f64, exact: usize, keeps_zeros: bool) -> String {
    if number == 0.0 {
        return if keeps_zeros {
            format!("0.{}", "0".repeat(exact - 1))
        } else {
            "0".to_owned()
        };
    }
    let text = scientific(number, exact - 1);
    let power: i32 = text
        .rsplit('e')
        .next()
        .and_then(|power| power.parse().ok())
        .unwrap_or(0);
    let places = i32::try_from(exact).unwrap_or(i32::MAX);
    let short = |digits: &str| {
        if keeps_zeros || !digits.contains('.') {
            digits.to_owned()
        } else {
            digits
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        }
    };
    if (-4..places).contains(&power) {
        let after = usize::try_from(places - 1 - power).unwrap_or_default();
        return short(&format!("{number:.after$}"));
    }
    let (digits, power) = text.split_once('e').unwrap_or((&text, "+00"));
    format!("{}e{power}", short(digits))
}

/// The values for the `%` of a text.
struct Values<'a> {
    all: &'a Val,
    next: usize,
}

impl Values<'_> {
    fn next(&mut self) -> Result<Val> {
        let next = match self.all {
            Val::Tuple(items) => items.get(self.next).cloned(),
            other => (self.next == 0).then(|| other.clone()),
        };
        self.next += 1;
        next.ok_or_else(|| type_error("not enough arguments for format string"))
    }

    fn whole(&mut self) -> Result<i128> {
        self.next()?.int().ok_or_else(|| type_error("* wants int"))
    }
}

/// `text % values`.
pub(crate) fn percent(text: &str, all: &Val) -> Result<String> {
    let mut values = Values { all, next: 0 };
    let mut done = String::new();
    let mut letters = text.chars().enumerate().peekable();
    let mut uses_names = false;
    while let Some((_, letter)) = letters.next() {
        if letter != '%' {
            done.push(letter);
            continue;
        }
        let mut named = None;
        if letters.next_if(|(_, letter)| *letter == '(').is_some() {
            let (mut name, mut depth) = (String::new(), 1);
            for (_, letter) in letters.by_ref() {
                depth += i32::from(letter == '(') - i32::from(letter == ')');
                if depth == 0 {
                    break;
                }
                name.push(letter);
            }
            if depth > 0 {
                return Err(value_error("incomplete format key"));
            }
            let Val::Dict(dict) = all else {
                return Err(type_error("format requires a mapping"));
            };
            let value = dict.get(&name);
            named = Some(value.ok_or_else(|| Error::new("builtins:KeyError", name))?);
            uses_names = true;
        }
        let mut spec = Spec::default();
        while let Some((_, flag)) = letters.next_if(|(_, letter)| "-+ #0".contains(*letter)) {
            match flag {
                '-' => spec.is_left = true,
                '+' => spec.sign = true,
                ' ' => spec.space = true,
                '#' => spec.other_form = true,
                _ => spec.zeros = true,
            }
        }
        let mut number = |values: &mut Values<'_>| -> Result<Option<i128>> {
            if letters.next_if(|(_, letter)| *letter == '*').is_some() {
                return values.whole().map(Some);
            }
            let mut digits = String::new();
            while let Some((_, digit)) = letters.next_if(|(_, letter)| letter.is_ascii_digit()) {
                digits.push(digit);
            }
            Ok(digits.parse().ok())
        };
        let width = number(&mut values)?.unwrap_or_default();
        spec.is_left |= width < 0;
        spec.width = usize::try_from(width.unsigned_abs()).unwrap_or_default();
        if letters.next_if(|(_, letter)| *letter == '.').is_some() {
            let mut digits = String::new();
            if letters.next_if(|(_, letter)| *letter == '*').is_some() {
                digits = values.whole()?.max(0).to_string();
            }
            while let Some((_, digit)) = letters.next_if(|(_, letter)| letter.is_ascii_digit()) {
                digits.push(digit);
            }
            spec.exact = Some(digits.parse().unwrap_or_default());
        }
        while letters
            .next_if(|(_, letter)| "hlL".contains(*letter))
            .is_some()
        {}
        let Some((place, kind)) = letters.next() else {
            return Err(value_error("incomplete format"));
        };
        if kind == '%' {
            done.push('%');
            continue;
        }
        let value = match named {
            Some(value) => value,
            None => values.next()?,
        };
        done += &one(&spec, kind, place, &value)?;
    }
    let count = match all {
        Val::Tuple(items) => items.len(),
        _ => 1,
    };
    let may_stay = uses_names || matches!(all, Val::Dict(_) | Val::List(_)) && values.next == 0;
    if values.next < count && !may_stay {
        return Err(type_error(
            "not all arguments converted during string formatting",
        ));
    }
    Ok(done)
}

/// One value in its format.
fn one(spec: &Spec, kind: char, place: usize, value: &Val) -> Result<String> {
    Ok(match kind {
        's' | 'r' | 'a' => {
            let mut text = match kind {
                's' => value.to_text(),
                'r' => value.repr(),
                _ => ascii(&value.repr()),
            };
            if let Some(exact) = spec.exact {
                text = text.chars().take(exact).collect();
            }
            spec.fill("", &text, false)
        }
        'd' | 'i' | 'u' | 'x' | 'X' | 'o' => {
            let is_decimal = "diu".contains(kind);
            let number = match (value, int_of(value)) {
                (_, Some(number)) => number,
                #[expect(clippy::cast_possible_truncation, reason = "`int(number)`")]
                (Val::Float(number), _) if is_decimal => number.trunc() as i128,
                _ => {
                    let need = if is_decimal {
                        "a real number"
                    } else {
                        "an integer"
                    };
                    let class = class_name(value);
                    return Err(type_error(format!(
                        "%{kind} format: {need} is required, not {class}"
                    )));
                }
            };
            spec.whole(kind, number)
        }
        'e' | 'E' | 'f' | 'F' | 'g' | 'G' => {
            let number = crate::arguments::number_of(value).ok_or_else(|| {
                type_error(format!("must be real number, not {}", class_name(value)))
            })?;
            spec.float(kind, number)
        }
        'c' => {
            let letter = match (value, value.int()) {
                (Val::Text(text), _) if text.chars().count() == 1 => text.to_string(),
                (_, Some(number)) => u32::try_from(number)
                    .ok()
                    .and_then(char::from_u32)
                    .map(String::from)
                    .ok_or_else(|| {
                        Error::new("builtins:OverflowError", "%c arg not in range(0x110000)")
                    })?,
                _ => {
                    let given = value.text().map(|text| text.chars().count());
                    let given = given.map_or_else(
                        || class_name(value).to_owned(),
                        |count| format!("a string of length {count}"),
                    );
                    return Err(type_error(format!(
                        "%c requires an int or a unicode character, not {given}"
                    )));
                }
            };
            spec.fill("", &letter, false)
        }
        other => {
            let code = u32::from(other);
            let shown = if (31..127).contains(&code) {
                other
            } else {
                '?'
            };
            return Err(value_error(format!(
                "unsupported format character '{shown}' ({code:#x}) at index {place}"
            )));
        }
    })
}

/// `ascii(value)` from its `repr`.
pub(crate) fn ascii(text: &str) -> String {
    let letters = text.chars().map(|letter| match u32::from(letter) {
        0..=127 => letter.to_string(),
        code @ 128..=255 => format!("\\x{code:02x}"),
        code @ 256..=0xffff => format!("\\u{code:04x}"),
        code => format!("\\U{code:08x}"),
    });
    letters.collect()
}

/// The shortest text of a number with a fraction, for other modules.
pub(crate) fn short_float(number: f64) -> String {
    float_text(number)
}
