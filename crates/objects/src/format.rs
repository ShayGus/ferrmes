//! `format`, `str.format` and `%` of Python.

use ferrmes_base::python::float_text;

use crate::{Args, Error, Result, Val, World};

fn wrong(text: impl Into<Val>) -> Error {
    Error::new("builtins:ValueError", text)
}

/// `int(value)` for a number.
#[expect(clippy::cast_possible_truncation, reason = "`int` cuts the fraction")]
pub(crate) fn whole(value: &Val) -> Result {
    if let Some(number) = value.int() {
        return Ok(number.into());
    }
    let number = value.number().unwrap_or_default();
    if number.is_finite() {
        return Ok((number.trunc() as i128).into());
    }
    let (class, what) = if number.is_nan() {
        ("ValueError", "NaN")
    } else {
        ("OverflowError", "infinity")
    };
    Err(Error::new(
        &format!("builtins:{class}"),
        format!("cannot convert float {what} to integer"),
    ))
}

/// Makes a text longer. `=` puts the signs behind a minus.
pub(crate) fn pad(text: &str, fill: char, align: char, width: usize) -> String {
    let missing = width.saturating_sub(text.chars().count());
    let signs = |count: usize| std::iter::repeat_n(fill, count).collect::<String>();
    match align {
        '<' => text.to_owned() + &signs(missing),
        '^' => signs(missing / 2) + text + &signs(missing - missing / 2),
        '=' if text.starts_with(['-', '+']) => text[..1].to_owned() + &signs(missing) + &text[1..],
        _ => signs(missing) + text,
    }
}

/// Puts a sign between each three digits.
fn grouped(digits: &str, sign: char) -> String {
    let (whole, rest) = digits
        .find(['.', 'e'])
        .map_or((digits, ""), |place| digits.split_at(place));
    let mut text = String::new();
    for (place, digit) in whole.chars().enumerate() {
        if place > 0 && (whole.len() - place).is_multiple_of(3) {
            text.push(sign);
        }
        text.push(digit);
    }
    text + rest
}

/// `e` of Python has two digits at least.
fn with_exponent(number: f64, precision: usize) -> String {
    let text = format!("{number:.precision$e}");
    let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let (sign, exponent) = exponent
        .strip_prefix('-')
        .map_or(('+', exponent), |exponent| ('-', exponent));
    format!("{digits}e{sign}{exponent:0>2}")
}

fn general(number: f64, precision: usize) -> String {
    let precision = precision.max(1);
    let exponent: i64 = format!("{number:.*e}", precision - 1)
        .split_once('e')
        .and_then(|(_, exponent)| exponent.parse().ok())
        .unwrap_or_default();
    let limit = i64::try_from(precision).unwrap_or(i64::MAX);
    let cut = |text: String| {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text
        }
    };
    if exponent < -4 || exponent >= limit {
        let text = with_exponent(number, precision - 1);
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, ""));
        return format!("{}e{exponent}", cut(digits.to_owned()));
    }
    cut(format!(
        "{number:.*}",
        usize::try_from(limit - 1 - exponent).unwrap_or_default()
    ))
}

/// The rule in `{value:rule}`.
struct Rule {
    fill: char,
    align: Option<char>,
    sign: Option<char>,
    is_other_form: bool,
    width: usize,
    group: Option<char>,
    precision: Option<usize>,
    kind: Option<char>,
}

impl Rule {
    fn read(text: &str) -> Result<Self> {
        let letters: Vec<char> = text.chars().collect();
        let mut at = 0;
        let is_align =
            |letter: Option<&char>| letter.is_some_and(|letter| "<>=^".contains(*letter));
        let (mut fill, mut align) = (' ', None);
        if is_align(letters.get(1)) {
            (fill, align) = (letters[0], Some(letters[1]));
            at = 2;
        } else if is_align(letters.first()) {
            align = Some(letters[0]);
            at = 1;
        }
        let mut take = |known: &str| {
            let letter = letters
                .get(at)
                .copied()
                .filter(|letter| known.contains(*letter));
            at += usize::from(letter.is_some());
            letter
        };
        let sign = take("+- ");
        let is_other_form = take("#").is_some();
        if take("0").is_some() && align.is_none() {
            (fill, align) = ('0', Some('='));
        }
        let number = |take: &mut dyn FnMut(&str) -> Option<char>| {
            let mut digits = String::new();
            while let Some(digit) = take("0123456789") {
                digits.push(digit);
            }
            digits.parse().ok()
        };
        let width = number(&mut take).unwrap_or_default();
        let group = take(",_");
        let precision = if take(".").is_some() {
            number(&mut take)
        } else {
            None
        };
        let kind = take("bcdeEfFgGnosxX%");
        if at < letters.len() {
            return Err(wrong(format!("Invalid format specifier '{text}'")));
        }
        Ok(Self {
            fill,
            align,
            sign,
            is_other_form,
            width,
            group,
            precision,
            kind,
        })
    }
}

/// `format(value, rule)`.
pub(crate) async fn format(value: &Val, rule: &str, world: &World) -> Result<String> {
    if rule.is_empty() {
        return world.text(value).await;
    }
    if matches!(value, Val::Object(_)) && world.has(value, "__format__").await {
        return Ok(world
            .call(value, "__format__", Args::new([rule.into()]))
            .await?
            .to_text());
    }
    let rule = Rule::read(rule)?;
    let is_text = matches!(value, Val::Text(_) | Val::Object(_)) || value.number().is_none();
    if is_text {
        let mut text = world.text(value).await?;
        if let Some(limit) = rule.precision {
            text = text.chars().take(limit).collect();
        }
        return Ok(pad(&text, rule.fill, rule.align.unwrap_or('<'), rule.width));
    }
    let number = value.number().unwrap_or_default();
    let digits = match (rule.kind, value.int()) {
        (Some('x'), Some(number)) => format!(
            "{}{:x}",
            if rule.is_other_form { "0x" } else { "" },
            number.unsigned_abs()
        ),
        (Some('X'), Some(number)) => format!("{:X}", number.unsigned_abs()),
        (Some('o'), Some(number)) => format!("{:o}", number.unsigned_abs()),
        (Some('b'), Some(number)) => format!("{:b}", number.unsigned_abs()),
        (Some('c'), Some(number)) => u32::try_from(number)
            .ok()
            .and_then(char::from_u32)
            .map_or_default(String::from),
        (None | Some('d' | 'n'), Some(number)) => number.unsigned_abs().to_string(),
        (Some('f' | 'F'), _) => format!("{:.*}", rule.precision.unwrap_or(6), number.abs()),
        (Some('e' | 'E'), _) => with_exponent(number.abs(), rule.precision.unwrap_or(6)),
        (Some('%'), _) => format!("{:.*}%", rule.precision.unwrap_or(6), number.abs() * 100.0),
        (None, None) if rule.precision.is_none() => float_text(number.abs()),
        _ => general(number.abs(), rule.precision.unwrap_or(6)),
    };
    let digits = rule
        .group
        .map_or_else(|| digits.clone(), |sign| grouped(&digits, sign));
    let is_negative = number.is_sign_negative() && (number != 0.0 || value.int().is_none());
    let sign = match (is_negative, rule.sign) {
        (true, _) => "-",
        (false, Some('+')) => "+",
        (false, Some(' ')) => " ",
        _ => "",
    };
    Ok(pad(
        &format!("{sign}{digits}"),
        rule.fill,
        rule.align.unwrap_or('>'),
        rule.width,
    ))
}

/// `text.format(...)`.
pub(crate) async fn fill(text: &str, args: &Args, world: &World) -> Result<String> {
    let mut result = String::new();
    let mut rest = text;
    let mut next = 0;
    while let Some(place) = rest.find(['{', '}']) {
        result.push_str(&rest[..place]);
        let sign = &rest[place..=place];
        rest = &rest[place + 1..];
        if let Some(more) = rest.strip_prefix(sign) {
            result.push_str(sign);
            rest = more;
            continue;
        }
        if sign == "}" {
            return Err(wrong("Single '}' encountered in format string"));
        }
        let mut depth = 1;
        let end = rest.char_indices().find(|(_, letter)| {
            depth += match letter {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            depth == 0
        });
        let (end, _) = end.ok_or_else(|| wrong("expected '}' before end of string"))?;
        let field = &rest[..end];
        rest = &rest[end + 1..];
        let (field, rule) = field.split_once(':').unwrap_or((field, ""));
        let (field, way) = field.split_once('!').unwrap_or((field, ""));
        let value = field_value(field, args, &mut next, world).await?;
        let rule = if rule.contains('{') {
            Box::pin(fill(rule, args, world)).await?
        } else {
            rule.to_owned()
        };
        let value = match way {
            "r" | "a" => value.repr().into(),
            "s" => world.text(&value).await?.into(),
            _ => value,
        };
        result.push_str(&format(&value, &rule, world).await?);
    }
    Ok(result + rest)
}

async fn field_value(field: &str, args: &Args, next: &mut usize, world: &World) -> Result {
    let end = field.find(['.', '[']).unwrap_or(field.len());
    let (name, mut path) = field.split_at(end);
    let mut value = if name.is_empty() || name.bytes().all(|sign| sign.is_ascii_digit()) {
        let place = name.parse().unwrap_or(*next);
        *next += usize::from(name.is_empty());
        let missing = || {
            Error::new(
                "builtins:IndexError",
                format!("Replacement index {place} out of range for positional args tuple"),
            )
        };
        args.items.get(place).cloned().ok_or_else(missing)?
    } else {
        let found = args.named.iter().find(|(known, _)| known == name);
        found
            .map(|(_, value)| value.clone())
            .ok_or_else(|| Error::new("builtins:KeyError", name))?
    };
    while !path.is_empty() {
        if let Some(more) = path.strip_prefix('[') {
            let (key, more) = more
                .split_once(']')
                .ok_or_else(|| wrong("Missing ']' in format string"))?;
            let key = key.parse::<i128>().map_or_else(|_| key.into(), Val::from);
            value = world.call(&value, "__getitem__", Args::new([key])).await?;
            path = more;
        } else {
            path = &path[1..];
            let end = path.find(['.', '[']).unwrap_or(path.len());
            value = world.get(&value, &path[..end]).await?;
            path = &path[end..];
        }
    }
    Ok(value)
}

/// `text % value`.
pub(crate) async fn percent(text: &str, value: &Val, world: &World) -> Result<String> {
    let mut given = match value {
        Val::Tuple(items) => items.to_vec(),
        other => vec![other.clone()],
    }
    .into_iter();
    let mut result = String::new();
    let mut rest = text;
    while let Some(place) = rest.find('%') {
        result.push_str(&rest[..place]);
        rest = &rest[place + 1..];
        if let Some(more) = rest.strip_prefix('%') {
            result.push('%');
            rest = more;
            continue;
        }
        let mut own = None;
        if let Some(more) = rest.strip_prefix('(')
            && let Some((name, more)) = more.split_once(')')
        {
            own = Some(
                world
                    .call(value, "__getitem__", Args::new([name.into()]))
                    .await?,
            );
            rest = more;
        }
        let end = rest
            .find(|letter: char| letter.is_ascii_alphabetic())
            .ok_or_else(|| wrong("incomplete format"))?;
        let (rule, kind) = (&rest[..end], &rest[end..=end]);
        rest = &rest[end + 1..];
        let missing = || {
            Error::new(
                "builtins:TypeError",
                "not enough arguments for format string",
            )
        };
        let item = own.or_else(|| given.next()).ok_or_else(missing)?;
        let is_left = rule.starts_with('-');
        let rule = rule.trim_start_matches('-');
        result.push_str(&match kind {
            "s" | "r" => {
                let text = if kind == "r" {
                    item.repr()
                } else {
                    world.text(&item).await?
                };
                format(
                    &text.into(),
                    &format!(
                        "{}{rule}",
                        if is_left || rule.is_empty() { "" } else { ">" }
                    ),
                    world,
                )
                .await?
            }
            "d" | "i" => {
                format(
                    &whole(&item)?,
                    &format!("{}{rule}d", if is_left { "<" } else { "" }),
                    world,
                )
                .await?
            }
            kind => {
                format(
                    &item,
                    &format!("{}{rule}{kind}", if is_left { "<" } else { "" }),
                    world,
                )
                .await?
            }
        });
    }
    if given.next().is_some() && !matches!(value, Val::Dict(_)) {
        return Err(Error::new(
            "builtins:TypeError",
            "not all arguments converted during string formatting",
        ));
    }
    Ok(result + rest)
}
