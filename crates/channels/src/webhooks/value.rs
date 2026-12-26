//! Python comparisons, spacing and escaping for provider JSON. A pretty
//! prompt, a route digest and a compact chat key each use different options.

use crate::{python, wire_json};
use serde_json::Value;

pub(super) use crate::python::truth;

pub(super) fn repr(value: &Value) -> String {
    match value {
        Value::String(s) => python::str_repr(s),
        _ => text(value),
    }
}

pub(super) fn text(value: &Value) -> String {
    if let Value::Number(n) = value
        && n.is_f64()
    {
        wire_json::ascii(value)
    } else {
        python::json_str(value)
    }
}

fn number(value: &Value) -> Option<i128> {
    match value {
        Value::Bool(x) => Some(i128::from(*x)),
        Value::Number(x) => x
            .as_i64()
            .map(i128::from)
            .or_else(|| x.as_u64().map(i128::from)),
        _ => None,
    }
}

fn same_number(integer: i128, other: &Value) -> bool {
    if let Some(x) = number(other) {
        return integer == x;
    }
    if let Some(x) = other.as_f64()
        && x.fract() == 0.0
    {
        // Converting the JSON integer to f64 would round values above 2**53.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The float is integral. Saturation at either i128 bound cannot match an i64 or u64."
        )]
        let whole = x as i128;
        return whole == integer;
    }
    false
}

pub(super) fn equal(left: &Value, right: &Value) -> bool {
    if let Some(n) = number(left) {
        return same_number(n, right);
    }
    if let Some(n) = number(right) {
        return same_number(n, left);
    }
    match (left, right) {
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| equal(x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, x)| b.get(key).is_some_and(|y| equal(x, y)))
        }
        _ => left == right,
    }
}

#[derive(Copy, Clone)]
enum Output {
    Pretty { ascii: bool },
    Digest,
}

impl Output {
    fn newline(self, out: &mut String, indent: usize) {
        if matches!(self, Self::Pretty { .. }) {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', indent));
        }
    }
    fn scalar(self, v: &Value) -> String {
        match self {
            Self::Pretty { ascii: false } => wire_json::utf8(v, true),
            _ => wire_json::ascii(v),
        }
    }
    fn write(self, out: &mut String, v: &Value, indent: usize) {
        match v {
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    self.newline(out, indent + 2);
                    self.write(out, item, indent + 2);
                }
                if !items.is_empty() {
                    self.newline(out, indent);
                }
                out.push(']');
            }
            Value::Object(obj) => {
                out.push('{');
                for (index, (k, item)) in obj.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    self.newline(out, indent + 2);
                    out.push_str(&self.scalar(&Value::String(k.clone())));
                    out.push(':');
                    if matches!(self, Self::Pretty { .. }) {
                        out.push(' ');
                    }
                    self.write(out, item, indent + 2);
                }
                if !obj.is_empty() {
                    self.newline(out, indent);
                }
                out.push('}');
            }
            _ => out.push_str(&self.scalar(v)),
        }
    }
}

pub(super) fn pretty(value: &Value, ascii: bool) -> String {
    let mut out = String::new();
    Output::Pretty { ascii }.write(&mut out, value, 0);
    out
}

pub(super) fn sorted(mut value: Value, compact: bool) -> String {
    value.sort_all_objects();
    if compact {
        let mut out = String::new();
        Output::Digest.write(&mut out, &value, 0);
        out
    } else {
        wire_json::ascii(&value)
    }
}

pub(super) fn integer(value: &Value) -> Result<i64, String> {
    match value {
        Value::String(s)=>python::parse_int(s)?.parse().map_err(|e:std::num::ParseIntError|e.to_string()),
        Value::Number(n) if n.is_f64()=>n.as_f64().map(f64::trunc).and_then(|v|v.to_string().parse().ok()).ok_or_else(||"integer out of range".to_owned()),
        _=>number(value).and_then(|n|i64::try_from(n).ok()).ok_or_else(||format!("int() argument must be a string, a bytes-like object or a real number, not '{}'",python::json_type(value))),
    }
}
