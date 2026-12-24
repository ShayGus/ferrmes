//! `text % values`. The crate `rustpython-format` reads the text and writes numbers. This file finds
//! the value for each part and tells what does not fit.

use num_bigint::BigInt;
use num_traits::FromPrimitive;
use rustpython_format::cformat::{
    CConversionFlags, CFormatConversion, CFormatPart, CFormatPrecision, CFormatQuantity,
    CFormatSpec, CFormatString, CFormatType, CNumberType,
};

use crate::{Args, Error, Result, Val, World, codec::Codec};

fn type_error(text: impl Into<Val>) -> Error {
    Error::new("builtins:TypeError", text)
}

/// The values of a tuple, or the one value, one after another.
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

    /// The number for a `*`.
    fn amount(&mut self) -> Result<i128> {
        self.next()?.int().ok_or_else(|| type_error("* wants int"))
    }

    fn count(&self) -> usize {
        match self.all {
            Val::Tuple(items) => items.len(),
            _ => 1,
        }
    }
}

pub(crate) async fn percent(text: &str, all: &Val, world: &World) -> Result<String> {
    let mut parts: CFormatString =
        text.parse()
            .map_err(|error: rustpython_format::cformat::CFormatError| {
                Error::new("builtins:ValueError", error.to_string())
            })?;
    let (mut values, mut done) = (Values { all, next: 0 }, String::new());
    let mut uses_names = false;
    for (_, part) in parts.iter_mut() {
        let spec = match part {
            CFormatPart::Literal(text) => {
                done += text.as_str();
                continue;
            }
            CFormatPart::Spec(spec) => spec,
        };
        let named = match &spec.mapping_key {
            None => None,
            Some(_) if matches!(all, Val::Tuple(_) | Val::Text(_)) || all.number().is_some() => {
                return Err(type_error("format requires a mapping"));
            }
            Some(name) => {
                uses_names = true;
                let name = Args::new([name.as_str().into()]);
                Some(world.call(all, "__getitem__", name).await?)
            }
        };
        if matches!(spec.min_field_width, Some(CFormatQuantity::FromValuesTuple)) {
            let width = values.amount()?;
            if width < 0 {
                spec.flags.insert(CConversionFlags::LEFT_ADJUST);
            }
            let width = usize::try_from(width.unsigned_abs()).unwrap_or_default();
            spec.min_field_width = Some(CFormatQuantity::Amount(width));
        }
        if let Some(CFormatPrecision::Quantity(CFormatQuantity::FromValuesTuple)) = spec.precision {
            let exact = usize::try_from(values.amount()?).unwrap_or_default();
            spec.precision = Some(CFormatQuantity::Amount(exact).into());
        }
        let value = match named {
            Some(value) => value,
            None => values.next()?,
        };
        done += &one(spec, &value, world).await?;
    }
    let may_stay = uses_names || values.next == 0 && matches!(all, Val::Dict(_) | Val::List(_));
    if values.next < values.count() && !may_stay {
        return Err(type_error(
            "not all arguments converted during string formatting",
        ));
    }
    Ok(done)
}

/// `repr(value)`.
async fn shown(value: &Val, world: &World) -> Result<String> {
    if !matches!(value, Val::Object(_)) {
        return Ok(value.repr());
    }
    let shown = world.call(value, "__repr__", Args::default()).await?;
    Ok(shown.to_text())
}

async fn one(spec: &CFormatSpec, value: &Val, world: &World) -> Result<String> {
    let class = || Error::shown_class(&world.class_of(value));
    let letter = spec.format_char;
    Ok(match &spec.format_type {
        CFormatType::String(CFormatConversion::Str) => spec.format_string(world.text(value).await?),
        CFormatType::String(CFormatConversion::Ascii) => {
            let shown = shown(value, world).await?;
            let shown = Codec::Ascii.encode(&shown, "backslashreplace")?;
            spec.format_string(String::from_utf8_lossy(&shown).into_owned())
        }
        CFormatType::String(_) => spec.format_string(shown(value, world).await?),
        CFormatType::Number(kind) => {
            let is_decimal = matches!(kind, CNumberType::Decimal);
            let float = value.number().filter(|_| is_decimal);
            let number = match value.int() {
                Some(number) => Some(BigInt::from(number)),
                None => float.and_then(|number| BigInt::from_f64(number.trunc())),
            };
            let number = number.ok_or_else(|| {
                let need = if is_decimal {
                    "a real number"
                } else {
                    "an integer"
                };
                let class = class();
                type_error(format!("%{letter} format: {need} is required, not {class}"))
            })?;
            spec.format_number(&number)
        }
        CFormatType::Float(_) => {
            let number = value
                .number()
                .ok_or_else(|| type_error(format!("must be real number, not {}", class())))?;
            spec.format_float(number)
        }
        CFormatType::Character => {
            let letter = match (value.text(), value.int()) {
                (Some(text), _) => {
                    let mut letters = text.chars();
                    let letter = letters.next().filter(|_| letters.next().is_none());
                    letter.ok_or_else(|| format!("a string of length {}", text.chars().count()))
                }
                (_, Some(number)) => {
                    let letter = u32::try_from(number).ok().and_then(char::from_u32);
                    let text = "%c arg not in range(0x110000)";
                    Ok(letter.ok_or_else(|| Error::new("builtins:OverflowError", text))?)
                }
                _ => Err(class()),
            };
            spec.format_char(letter.map_err(|given| {
                let need = "an int or a unicode character";
                type_error(format!("%c requires {need}, not {given}"))
            })?)
        }
    })
}
