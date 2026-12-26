//! `construct_yaml_int` and `construct_yaml_float` of `ruamel.yaml`.

use std::fmt::Write as _;

use crate::scalar::{Class, Rules};

/// Python reads no longer whole number from decimal digits.
const MOST_DIGITS: usize = 4300;

/// The decimal digits of a whole number, because Python has no limit for its size.
pub(crate) fn integer(text: &str, rules: Rules) -> Result<String, Class> {
    let text = text.replace('_', "");
    let (mut is_negative, text) = split_sign(&text)?;
    if text.is_empty() && rules == Rules::Yaml11 {
        return Err("IndexError");
    }
    // Hermes writes `0o10` as `!!int '0o10'` when it changes a file. Without the tag it is a text.
    let prefixes = [("0b", 2), ("0x", 16), ("0o", 8)];
    let based = prefixes
        .iter()
        .find_map(|(prefix, base)| Some((text.strip_prefix(prefix)?, *base)));
    // `int` of Python takes a sign of its own after the one that Hermes cut off.
    let mut own_sign = |digits| {
        let (has_minus, digits) = split_sign(digits).map_err(|_| "ValueError")?;
        is_negative ^= has_minus;
        Ok::<_, Class>(digits)
    };
    let mut number = Whole::default();
    match based {
        Some((digits, base)) => number.push_digits(own_sign(digits)?, base)?,
        None if rules == Rules::Yaml11 && text.starts_with('0') => number.push_digits(text, 8)?,
        None if rules == Rules::Yaml12 || !text.contains(':') => {
            number.push_decimal(own_sign(text.trim())?)?;
        }
        None => {
            for part in text.split(':') {
                let mut digits = Whole::default();
                digits.push_decimal(part.trim_start().trim_start_matches('+'))?;
                number.multiply(60);
                number.add(&digits);
            }
        }
    }
    let digits = number.to_string();
    let sign = if is_negative && digits != "0" {
        "-"
    } else {
        ""
    };
    Ok(format!("{sign}{digits}"))
}

pub(crate) fn float(text: &str, rules: Rules) -> Result<f64, Class> {
    let text = text.replace('_', "").to_lowercase();
    let (is_negative, text) = split_sign(&text)?;
    let number = match text {
        ".inf" => f64::INFINITY,
        ".nan" => return Ok(f64::NAN),
        _ if rules == Rules::Yaml12 => text.trim().parse().map_err(|_| "ValueError")?,
        _ => {
            let mut number = 0.0;
            for part in text.split(':') {
                let part: f64 = part.trim().parse().map_err(|_| "ValueError")?;
                number = number * 60.0 + part;
            }
            number
        }
    };
    Ok(if is_negative { -number } else { number })
}

fn split_sign(text: &str) -> Result<(bool, &str), Class> {
    if text.is_empty() {
        return Err("IndexError");
    }
    let rest = text.strip_prefix(['-', '+']).unwrap_or(text);
    Ok((text.starts_with('-'), rest))
}

/// A whole number of any size, as groups of nine decimal digits. The lowest group comes first.
#[derive(Default)]
struct Whole(Vec<u32>);

const GROUP: u64 = 1_000_000_000;

impl Whole {
    fn push_digits(&mut self, digits: &str, base: u32) -> Result<(), Class> {
        let digits = digits.trim();
        if digits.is_empty() {
            return Err("ValueError");
        }
        for digit in digits.chars() {
            let digit = digit.to_digit(base).ok_or("ValueError")?;
            self.multiply(base);
            self.add(&Self(vec![digit]));
        }
        Ok(())
    }

    fn push_decimal(&mut self, digits: &str) -> Result<(), Class> {
        if digits.trim().len() > MOST_DIGITS {
            return Err("ValueError");
        }
        self.push_digits(digits, 10)
    }

    fn multiply(&mut self, factor: u32) {
        self.update(|group, _| u64::from(group) * u64::from(factor));
    }

    fn add(&mut self, other: &Self) {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        self.update(|group, place| {
            u64::from(group) + u64::from(other.0.get(place).copied().unwrap_or(0))
        });
    }

    fn update(&mut self, change: impl Fn(u32, usize) -> u64) {
        let mut carry = 0;
        for (place, group) in self.0.iter_mut().enumerate() {
            let sum = change(*group, place) + carry;
            *group = low_group(sum);
            carry = sum / GROUP;
        }
        if carry > 0 {
            self.0.push(low_group(carry));
        }
    }
}

fn low_group(number: u64) -> u32 {
    u32::try_from(number % GROUP).unwrap_or_else(|_| unreachable!("a group fits"))
}

impl std::fmt::Display for Whole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut digits = String::new();
        for group in self.0.iter().rev() {
            write!(digits, "{group:09}")?;
        }
        let digits = digits.trim_start_matches('0');
        f.write_str(if digits.is_empty() { "0" } else { digits })
    }
}
