//! What a text without quotation marks means in YAML 1.1.

use std::sync::LazyLock;

use ferrmes_base::python::pattern;
use regex::Regex;
use serde_json::{Value, json};

use super::YamlError;

static BOOL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        "^(?:y|Y|yes|Yes|YES|n|N|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF)$",
    )
});
static FLOAT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^(?:
         [-+]?(?:[0-9][0-9_]*)\.[0-9_]*(?:[eE][-+]?[0-9]+)?
        |[-+]?(?:[0-9][0-9_]*)(?:[eE][-+]?[0-9]+)
        |\.[0-9_]+(?:[eE][-+][0-9]+)?
        |[-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*
        |[-+]?\.(?:inf|Inf|INF)
        |\.(?:nan|NaN|NAN))$",
    )
});
static INT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^(?:[-+]?0b[0-1_]+
        |[-+]?0?[0-7_]+
        |[-+]?(?:0|[1-9][0-9_]*)
        |[-+]?0x[0-9a-fA-F_]+
        |[-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+)$",
    )
});
static TIME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^(?:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]
        |[0-9][0-9][0-9][0-9]-[0-9][0-9]?-[0-9][0-9]?
        (?:[Tt]|[\ \t]+)[0-9][0-9]?
        :[0-9][0-9]:[0-9][0-9](?:\.[0-9]*)?
        (?:[\ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)$",
    )
});
static TIME_PARTS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^(?P<year>[0-9][0-9][0-9][0-9])-(?P<month>[0-9][0-9]?)-(?P<day>[0-9][0-9]?)
        (?:(?:[Tt]|[\ \t]+)(?P<hour>[0-9][0-9]?):(?P<minute>[0-9][0-9]):(?P<second>[0-9][0-9])
        (?:\.(?P<fraction>[0-9]*))?
        (?:[\ \t]*(?P<zone>Z|(?P<sign>[-+])(?P<zone_hour>[0-9][0-9]?)(?::(?P<zone_minute>[0-9][0-9]))?))?)?$",
    )
});

/// The kind of value that a text without a tag and without quotation marks has.
pub(super) fn kind(text: &str) -> &'static str {
    let Some(first) = text.chars().next() else {
        return "null";
    };
    let is_number = matches!(first, '-' | '+' | '0'..='9');
    match first {
        'y' | 'Y' | 'n' | 'N' | 't' | 'T' | 'f' | 'F' | 'o' | 'O' if BOOL.is_match(text) => "bool",
        '-' | '+' | '.' | '0'..='9' if FLOAT.is_match(text) => "float",
        _ if is_number && INT.is_match(text) => "int",
        '<' if text == "<<" => "merge",
        '~' | 'n' | 'N' if ["~", "null", "Null", "NULL"].contains(&text) => "null",
        '0'..='9' if TIME.is_match(text) => "timestamp",
        '=' if text == "=" => "value",
        _ => "str",
    }
}

pub(super) fn truth(text: &str) -> Option<bool> {
    match text.to_lowercase().as_str() {
        "yes" | "y" | "true" | "on" => Some(true),
        "no" | "n" | "false" | "off" => Some(false),
        _ => None,
    }
}

fn sign_of(text: &str) -> (bool, &str) {
    match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    }
}

pub(super) fn whole(text: &str) -> Result<Value, YamlError> {
    let text = text.replace('_', "");
    let (is_minus, digits) = sign_of(&text);
    let wrong = |digits: &str, base: u32| {
        YamlError::value(&format!(
            "invalid literal for int() with base {base}: '{digits}'"
        ))
    };
    let (digits, base) = match digits {
        "0" => return Ok(json!(0)),
        digits if digits.starts_with("0b") => (&digits[2..], 2),
        digits if digits.starts_with("0x") => (&digits[2..], 16),
        digits if digits.starts_with("0o") => (&digits[2..], 8),
        digits if digits.starts_with('0') => (digits, 8),
        digits => (digits, 10),
    };
    let number = if digits.contains(':') {
        digits.split(':').try_fold(0_i128, |sum, part| {
            let part: i128 = part.parse().ok()?;
            sum.checked_mul(60)?.checked_add(part)
        })
    } else {
        i128::from_str_radix(digits, base).ok()
    };
    let Some(number) = number else {
        if base == 10 && !digits.is_empty() && digits.bytes().all(|it| it.is_ascii_digit()) {
            let sign = if is_minus { "-" } else { "" };
            return Ok(json!({"$int": format!("{sign}{digits}")}));
        }
        return Err(wrong(digits, base));
    };
    let number = if is_minus { -number } else { number };
    Ok(i64::try_from(number)
        .map(Value::from)
        .or_else(|_| u64::try_from(number).map(Value::from))
        .unwrap_or_else(|_| json!({"$int": number.to_string()})))
}

pub(super) fn float(text: &str) -> Result<Value, YamlError> {
    let text = text.replace('_', "").to_lowercase();
    let (is_minus, digits) = sign_of(&text);
    let number = match digits {
        ".inf" => Some(f64::INFINITY),
        ".nan" => Some(f64::NAN),
        digits if digits.contains(':') => digits.split(':').try_fold(0.0, |sum, part| {
            Some(sum * 60.0 + part.parse::<f64>().ok()?)
        }),
        digits => digits.parse().ok(),
    };
    let number = number.ok_or_else(|| {
        YamlError::value(&format!("could not convert string to float: '{digits}'"))
    })?;
    let number = if is_minus { -number } else { number };
    Ok(if number.is_nan() {
        json!({"$float": "nan"})
    } else if number.is_infinite() {
        json!({"$float": if is_minus { "-inf" } else { "inf" }})
    } else {
        number.into()
    })
}

/// The time in the form of the wire, and for a day without a time its three numbers.
pub(super) fn time(text: &str) -> Option<Result<Value, YamlError>> {
    let parts = TIME_PARTS.captures(text)?;
    let number = |name: &str| {
        parts
            .name(name)
            .map_or(0, |it| it.as_str().parse().unwrap_or(0))
    };
    let (year, month, day): (u32, u32, u32) = (number("year"), number("month"), number("day"));
    let wrong = |text: String| Some(Err(YamlError::value(&text)));
    if !(1..=12).contains(&month) {
        return wrong(format!("month must be in 1..12, not {month}"));
    }
    let last = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=last).contains(&day) {
        return wrong(format!(
            "day {day} must be in range 1..{last} for month {month} in year {year}"
        ));
    }
    if parts.name("hour").is_none() {
        return Some(Ok(json!({DAY: [year, month, day]})));
    }
    let (hour, minute, second) = (number("hour"), number("minute"), number("second"));
    for (name, value, end) in [
        ("hour", hour, 23),
        ("minute", minute, 59),
        ("second", second, 59),
    ] {
        if value > end {
            return wrong(format!("{name} must be in 0..{end}, not {value}"));
        }
    }
    let fraction = parts.name("fraction").map_or("", |it| it.as_str());
    let mut micros: u32 = format!("{:0<6}", &fraction[..fraction.len().min(6)])
        .parse()
        .unwrap_or(0);
    if fraction.as_bytes().get(6).is_some_and(|it| *it > b'4') {
        micros += 1;
    }
    let micros = if micros == 0 {
        String::new()
    } else {
        format!(".{micros:06}")
    };
    let zone = match parts.name("zone").map(|it| it.as_str()) {
        None => String::new(),
        Some("Z") => "+00:00".to_owned(),
        Some(_) => format!(
            "{}{:02}:{:02}",
            &parts["sign"],
            number("zone_hour"),
            number("zone_minute")
        ),
    };
    let text =
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{micros}{zone}");
    Some(Ok(json!({"$time": text})))
}

/// The key of a day in the value of [`super::Document`]. The wire has no form for `datetime.date`.
pub(super) const DAY: &str = "$day";
