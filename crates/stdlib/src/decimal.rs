//! `decimal`, for amounts of money. The arithmetic is the one of libdecnumber, which follows the same standard as Python.

use std::cmp::Ordering;

use dec::{Context, Decimal, Rounding};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};

use crate::{
    arguments::{Arguments, class_name, int_of, text_of},
    errors::{type_error, value_error},
    forms::{calls, class, quick, quickly, value},
};

/// Up to 126 digits. Python has no limit, and an amount of money is far from it.
type Digits = Decimal<42>;

/// The digits that a result has at most, see `decimal.getcontext()`.
const PRECISION: usize = 28;

struct Number(Digits);

impl Object for Number {
    fn class(&self) -> &'static str {
        "decimal:Decimal"
    }

    fn text(&self) -> Option<String> {
        Some(self.0.to_string())
    }

    fn repr(&self) -> Option<String> {
        Some(format!("Decimal('{}')", self.0))
    }

    /// Equal numbers have the same key: a whole number, a fraction that a `float` has too, or the digits.
    fn key(&self) -> Option<Val> {
        if self.0.is_nan() {
            return None;
        }
        let mut number = self.0;
        if let Ok(number) = i128::try_from(number) {
            return Some(number.into());
        }
        let near: f64 = number.to_string().parse().ok()?;
        if near.is_infinite() || exact(near).is_some_and(|other| other == number) {
            return Some(near.into());
        }
        Context::<Digits>::default().reduce(&mut number);
        Some(Val::tuple([self.class().into(), number.to_string().into()]))
    }

    fn is_true(&self) -> bool {
        !self.0.is_zero()
    }
}

/// The error of an operation that has no result.
fn invalid(reason: &str) -> Error {
    let text = format!("[<class 'decimal.{reason}'>]");
    Error::new("decimal:InvalidOperation", text)
}

fn shown(number: Digits) -> Val {
    Val::object(Number(number))
}

/// `Decimal(0.1)` has all digits of the number in the memory.
fn exact(number: f64) -> Option<Digits> {
    let text = format!("{number:.1074}");
    let text = if number.is_finite() {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text.as_str()
    };
    Context::<Digits>::default().parse(text).ok()
}

/// A number for an operation with a decimal: `float` is none of them.
fn operand(value: &Val) -> Option<Digits> {
    if let Some(number) = value.as_object::<Number>() {
        return Some(number.0);
    }
    let number = int_of(value)?;
    Context::<Digits>::default().parse(number.to_string()).ok()
}

fn make(args: &Args) -> Result<Val> {
    let Some(value) = args.given(0, "value") else {
        return Ok(shown(Digits::zero()));
    };
    if let Some(number) = operand(value) {
        return Ok(shown(number));
    }
    if let Some(text) = text_of(value) {
        let text = text.trim().replace('_', "");
        let number = Context::<Digits>::default().parse(text);
        return number.map(shown).map_err(|_| invalid("ConversionSyntax"));
    }
    if let Some(number) = value.number() {
        return exact(number)
            .map(shown)
            .ok_or_else(|| invalid("ConversionSyntax"));
    }
    let class = class_name(value);
    Err(type_error(format!(
        "conversion from {class} to Decimal is not supported"
    )))
}

fn context() -> Context<Digits> {
    let mut context = Context::<Digits>::default();
    // The type holds more digits than this, and larger exponents.
    context.set_precision(PRECISION).ok();
    context.set_max_exponent(999_999).ok();
    context.set_min_exponent(-999_999).ok();
    context.set_rounding(Rounding::HalfEven);
    context
}

/// The result of an operation, or the error of its state.
fn done(context: &Context<Digits>, number: Digits) -> Result<Val> {
    let status = context.status();
    if status.division_by_zero() {
        let text = "[<class 'decimal.DivisionByZero'>]";
        return Err(Error::new("decimal:DivisionByZero", text));
    }
    if status.division_undefined() {
        return Err(invalid("DivisionUndefined"));
    }
    if status.overflow() {
        let text = "[<class 'decimal.Overflow'>]";
        return Err(Error::new("decimal:Overflow", text));
    }
    if status.invalid_operation() {
        return Err(invalid("InvalidOperation"));
    }
    Ok(shown(number))
}

type Work = fn(&mut Context<Digits>, &mut Digits, &Digits);

/// `a + b` and the like. `is_turned` is for `__radd__`.
fn both(args: &Args, world: &World, is_turned: bool, work: Work) -> Result<Val> {
    let own = args.me::<Number>()?.0;
    let Some(other) = args.given(1, "other").and_then(operand) else {
        return world.name("builtins:NotImplemented");
    };
    let (mut a, b) = if is_turned {
        (other, own)
    } else {
        (own, other)
    };
    let mut context = context();
    work(&mut context, &mut a, &b);
    done(&context, a)
}

fn ordered(args: &Args, fits: fn(Ordering) -> bool) -> Result<Val> {
    let own = args.me::<Number>()?.0;
    let other = args.given(1, "other");
    let number = other.and_then(|other| operand(other).or_else(|| exact(other.number()?)));
    let Some(number) = number else {
        let class = other.map_or("nothing", class_name);
        return Err(type_error(format!(
            "'<' not supported between instances of 'decimal.Decimal' and '{class}'"
        )));
    };
    if own.is_nan() || number.is_nan() {
        return Err(invalid("InvalidOperation"));
    }
    let order = Context::<Digits>::default().partial_cmp(&own, &number);
    Ok(order.is_some_and(fits).into())
}

/// The way to round of an argument such as `ROUND_HALF_UP`.
fn rounding(args: &Args, place: usize) -> Result<Rounding> {
    let name = args.maybe_text(place, "rounding");
    Ok(match name.as_deref() {
        None | Some("ROUND_HALF_EVEN") => Rounding::HalfEven,
        Some("ROUND_HALF_UP") => Rounding::HalfUp,
        Some("ROUND_HALF_DOWN") => Rounding::HalfDown,
        Some("ROUND_UP") => Rounding::Up,
        Some("ROUND_DOWN") => Rounding::Down,
        Some("ROUND_CEILING") => Rounding::Ceiling,
        Some("ROUND_FLOOR") => Rounding::Floor,
        Some("ROUND_05UP") => Rounding::ZeroFiveUp,
        Some(_) => {
            return Err(type_error(
                "valid values for rounding are:\n  [ROUND_CEILING, ROUND_FLOOR, ROUND_UP, ROUND_DOWN,\n   \
                 ROUND_HALF_UP, ROUND_HALF_DOWN, ROUND_HALF_EVEN,\n   ROUND_05UP]",
            ));
        }
    })
}

fn quantize(args: &Args) -> Result<Val> {
    let mut number = args.me::<Number>()?.0;
    let places = args.given(1, "exp").and_then(operand);
    let places = places.ok_or_else(|| {
        let class = args.given(1, "exp").map_or("nothing", class_name);
        type_error(format!(
            "conversion from {class} to Decimal is not supported"
        ))
    })?;
    let mut context = context();
    context.set_rounding(rounding(args, 2)?);
    context.quantize(&mut number, &places);
    done(&context, number)
}

/// The nearest whole number. It keeps all its digits, as in Python.
fn whole(number: Digits, rounding: Rounding) -> Digits {
    let mut number = number;
    if number.exponent() < 0 {
        let mut context = Context::<Digits>::default();
        context.set_rounding(rounding);
        context.round(&mut number);
    }
    number
}

/// `int(number)`.
fn to_int(number: Digits) -> Result<Val> {
    if number.is_nan() {
        return Err(value_error("cannot convert NaN to integer"));
    }
    if number.is_infinite() {
        let text = "cannot convert Infinity to integer";
        return Err(Error::new("builtins:OverflowError", text));
    }
    let number = i128::try_from(whole(number, Rounding::Down));
    number
        .map(Val::from)
        .map_err(|_| Error::new("builtins:OverflowError", "the number is too large"))
}

fn round(args: &Args) -> Result<Val> {
    let mut number = args.me::<Number>()?.0;
    let Some(places) = args.whole(1, "n")? else {
        return to_int(whole(number, Rounding::HalfEven));
    };
    let unit = Context::<Digits>::default().parse(format!("1E{}", -places));
    let mut context = context();
    context.quantize(&mut number, &unit.map_err(|_| invalid("InvalidOperation"))?);
    done(&context, number)
}

/// `format(number, rule)`.
fn format_with(args: &Args) -> Result<Val> {
    let number = args.me::<Number>()?.0;
    let rule = args.maybe_text(1, "specifier").unwrap_or_default();
    let form = Form::read(&rule).ok_or_else(|| value_error("invalid format string"))?;
    Ok(form.write(number).into())
}

/// The rule of an f-string, such as `,.2f`.
struct Form {
    fill: char,
    align: char,
    sign: Option<char>,
    width: usize,
    group: Option<char>,
    places: Option<usize>,
    kind: char,
}

impl Form {
    fn read(rule: &str) -> Option<Self> {
        let letters: Vec<char> = rule.chars().collect();
        let mut rest = letters.as_slice();
        let (mut fill, mut align) = (' ', '>');
        match rest {
            [own, side @ ('<' | '>' | '=' | '^'), ..] => {
                (fill, align) = (*own, *side);
                rest = rest.get(2..)?;
            }
            [side @ ('<' | '>' | '=' | '^'), ..] => {
                align = *side;
                rest = rest.get(1..)?;
            }
            _ => {}
        }
        let mut take = |known: &str| {
            let (first, others) = rest.split_first()?;
            let is_known = known.contains(*first);
            if is_known {
                rest = others;
            }
            is_known.then_some(*first)
        };
        let sign = take("+- ");
        if take("0").is_some() {
            (fill, align) = ('0', '=');
        }
        let mut number = || {
            let mut digits = String::new();
            while let Some(digit) = take("0123456789") {
                digits.push(digit);
            }
            digits
        };
        let width = number().parse().unwrap_or_default();
        let group = take(",_");
        let places = match take(".") {
            Some(_) => {
                let mut digits = String::new();
                while let Some(digit) = take("0123456789") {
                    digits.push(digit);
                }
                Some(digits.parse().ok()?)
            }
            None => None,
        };
        let kind = take("eEfFgG%").unwrap_or('G');
        rest.is_empty().then_some(Self {
            fill,
            align,
            sign,
            width,
            group,
            places,
            kind,
        })
    }

    fn write(&self, number: Digits) -> String {
        let is_fixed = matches!(self.kind, 'f' | 'F' | '%');
        let mut number = number;
        let mut context = Context::<Digits>::default();
        context.set_rounding(Rounding::HalfEven);
        if self.kind == '%' && !number.is_special() {
            number.set_exponent(number.exponent() + 2);
        }
        if number.is_special() {
            return self.pad(
                number.is_negative(),
                number.to_string().trim_start_matches('-'),
            );
        }
        if let Some(places) = self.places {
            let places = i64::try_from(places).unwrap_or_default();
            // The place of the first digit.
            let first = i64::from(number.exponent()) + i64::from(number.digits()) - 1;
            let exponent = match self.kind {
                _ if is_fixed => Some(-places),
                'e' | 'E' if number.is_zero() => None,
                'e' | 'E' => Some(first - places),
                _ => {
                    let last = first + 1 - places.max(1);
                    (last > i64::from(number.exponent())).then_some(last)
                }
            };
            if let Some(unit) = exponent.and_then(|exponent| {
                Context::<Digits>::default()
                    .parse(format!("1E{exponent}"))
                    .ok()
            }) {
                context.quantize(&mut number, &unit);
            }
        }
        let digits: String = if number.is_zero() {
            "0".to_owned()
        } else {
            let digits = number.coefficient_digits();
            let digits = digits.iter().map(|digit| char::from(b'0' + digit));
            digits
                .collect::<String>()
                .trim_start_matches('0')
                .to_owned()
        };
        let count = i64::try_from(digits.len()).unwrap_or_default();
        let exponent = i64::from(number.exponent());
        let exponent = if number.is_zero() && exponent > 0 && is_fixed {
            0
        } else {
            exponent
        };
        let left = exponent + count;
        let point = match self.kind {
            'e' | 'E' if number.is_zero() => {
                1 - i64::try_from(self.places.unwrap_or_default()).unwrap_or_default()
            }
            'e' | 'E' => 1,
            'g' | 'G' if exponent > 0 || left <= -6 => 1,
            _ => left,
        };
        let zeros = |number: i64| "0".repeat(usize::try_from(number).unwrap_or_default());
        let (whole, part) = if point < 0 {
            ("0".to_owned(), zeros(-point) + &digits)
        } else if point > count {
            (digits.clone() + &zeros(point - count), String::new())
        } else {
            let (whole, part) = digits.split_at(usize::try_from(point).unwrap_or_default());
            let whole = if whole.is_empty() { "0" } else { whole };
            (whole.to_owned(), part.to_owned())
        };
        let mut text = match self.group {
            Some(sign) => grouped(&whole, sign),
            None => whole,
        };
        if !part.is_empty() {
            text = format!("{text}.{part}");
        }
        let exponent = left - point;
        if exponent != 0 || matches!(self.kind, 'e' | 'E') {
            let letter = if self.kind.is_uppercase() { 'E' } else { 'e' };
            text = format!("{text}{letter}{exponent:+}");
        }
        if self.kind == '%' {
            text.push('%');
        }
        self.pad(number.is_negative(), &text)
    }

    fn pad(&self, is_negative: bool, text: &str) -> String {
        let sign = match (is_negative, self.sign) {
            (true, _) => "-",
            (false, Some('+')) => "+",
            (false, Some(' ')) => " ",
            _ => "",
        };
        let missing = self.width.saturating_sub(sign.len() + text.chars().count());
        let fill = |count: usize| self.fill.to_string().repeat(count);
        match self.align {
            '<' => format!("{sign}{text}{}", fill(missing)),
            '=' => format!("{sign}{}{text}", fill(missing)),
            '^' => format!(
                "{}{sign}{text}{}",
                fill(missing / 2),
                fill(missing - missing / 2)
            ),
            _ => format!("{}{sign}{text}", fill(missing)),
        }
    }
}

/// `1,234,567`.
fn grouped(digits: &str, sign: char) -> String {
    let mut text = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            text.push(sign);
        }
        text.push(digit);
    }
    text
}

/// A question about a number.
macro_rules! asks {
    ($work:expr) => {
        quick!(|args: &Args| {
            let work: fn(&Digits) -> bool = $work;
            args.me::<Number>().map(|own| work(&own.0))
        })
    };
}

macro_rules! operator {
    ($is_turned:expr, $work:ident) => {
        calls!(async |args: Args, world: &World| {
            both(&args, world, $is_turned, |context, a, b| {
                context.$work(a, b);
            })
        })
    };
}

macro_rules! order {
    ($fits:expr) => {
        quick!(|args: &Args| ordered(args, $fits))
    };
}

const WHOLE: Native = quick!(|args: &Args| {
    let number = args.me::<Number>()?.0;
    Ok::<_, Error>(shown(whole(number, rounding(args, 1)?)))
});

pub(crate) static NAMES: Names = &[
    ("decimal:Decimal", class!(&[], quickly!(make))),
    (
        "decimal:DecimalException",
        Native::Error(&["builtins:ArithmeticError"]),
    ),
    (
        "decimal:InvalidOperation",
        Native::Error(&["decimal:DecimalException"]),
    ),
    (
        "decimal:DivisionByZero",
        Native::Error(&["decimal:DecimalException", "builtins:ZeroDivisionError"]),
    ),
    (
        "decimal:Overflow",
        Native::Error(&["decimal:DecimalException"]),
    ),
    ("decimal:ROUND_HALF_EVEN", value!("ROUND_HALF_EVEN")),
    ("decimal:ROUND_HALF_UP", value!("ROUND_HALF_UP")),
    ("decimal:ROUND_HALF_DOWN", value!("ROUND_HALF_DOWN")),
    ("decimal:ROUND_UP", value!("ROUND_UP")),
    ("decimal:ROUND_DOWN", value!("ROUND_DOWN")),
    ("decimal:ROUND_CEILING", value!("ROUND_CEILING")),
    ("decimal:ROUND_FLOOR", value!("ROUND_FLOOR")),
    ("decimal:Decimal.quantize", quick!(quantize)),
    ("decimal:Decimal.to_integral_value", WHOLE),
    ("decimal:Decimal.to_integral", WHOLE),
    ("decimal:Decimal.to_integral_exact", WHOLE),
    (
        "decimal:Decimal.normalize",
        quick!(|args: &Args| {
            let mut number = args.me::<Number>()?.0;
            let mut context = context();
            context.reduce(&mut number);
            done(&context, number)
        }),
    ),
    ("decimal:Decimal.is_nan", asks!(Digits::is_nan)),
    ("decimal:Decimal.is_finite", asks!(Digits::is_finite)),
    ("decimal:Decimal.is_infinite", asks!(Digits::is_infinite)),
    ("decimal:Decimal.is_zero", asks!(Digits::is_zero)),
    ("decimal:Decimal.is_signed", asks!(Digits::is_negative)),
    ("decimal:Decimal.__add__", operator!(false, add)),
    ("decimal:Decimal.__radd__", operator!(true, add)),
    ("decimal:Decimal.__sub__", operator!(false, sub)),
    ("decimal:Decimal.__rsub__", operator!(true, sub)),
    ("decimal:Decimal.__mul__", operator!(false, mul)),
    ("decimal:Decimal.__rmul__", operator!(true, mul)),
    ("decimal:Decimal.__truediv__", operator!(false, div)),
    ("decimal:Decimal.__rtruediv__", operator!(true, div)),
    (
        "decimal:Decimal.__floordiv__",
        operator!(false, div_integer),
    ),
    ("decimal:Decimal.__mod__", operator!(false, rem)),
    (
        "decimal:Decimal.__neg__",
        quick!(|args: &Args| {
            let mut number = args.me::<Number>()?.0;
            let mut context = context();
            context.minus(&mut number);
            done(&context, number)
        }),
    ),
    (
        "decimal:Decimal.__abs__",
        quick!(|args: &Args| {
            let mut number = args.me::<Number>()?.0;
            let mut context = context();
            context.abs(&mut number);
            done(&context, number)
        }),
    ),
    ("decimal:Decimal.__lt__", order!(Ordering::is_lt)),
    ("decimal:Decimal.__le__", order!(Ordering::is_le)),
    ("decimal:Decimal.__gt__", order!(Ordering::is_gt)),
    ("decimal:Decimal.__ge__", order!(Ordering::is_ge)),
    ("decimal:Decimal.__format__", quick!(format_with)),
    ("decimal:Decimal.__round__", quick!(round)),
    (
        "decimal:Decimal.__int__",
        quick!(|args: &Args| to_int(args.me::<Number>()?.0)),
    ),
    (
        "decimal:Decimal.__float__",
        quick!(|args: &Args| {
            let number = args.me::<Number>()?.0.to_string();
            Ok::<_, Error>(number.parse::<f64>().unwrap_or(f64::NAN))
        }),
    ),
];
