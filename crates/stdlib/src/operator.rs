//! `operator`: what `a + b`, `a[b]` and `a.b` do.

use ferrmes_objects::Key;
use futures_util::future::BoxFuture;

use crate::{
    arguments::{class_name, number_of},
    prelude::*,
};

/// Which number a slice begins with, how many things it has, and the step between them.
struct Slice {
    start: i128,
    step: i128,
    count: usize,
}

impl Slice {
    /// `slice.indices(count)`.
    fn of(slice: &Val, length: usize) -> Result<Self> {
        let length = length as i128;
        let mut parts = [None; 3];
        for (part, name) in parts.iter_mut().zip(["start", "stop", "step"]) {
            let value = match slice {
                Val::Object(slice) => slice.get(name).unwrap_or_default(),
                _ => Val::None,
            };
            if !value.is_none() {
                *part = Some(int_of(&value).ok_or_else(|| {
                    type_error("slice indices must be integers or None or have an __index__ method")
                })?);
            }
        }
        let [first, end, step] = parts;
        let step = step.unwrap_or(1);
        if step == 0 {
            return Err(value_error("slice step cannot be zero"));
        }
        let (low, high) = if step < 0 {
            (-1, length - 1)
        } else {
            (0, length)
        };
        let inside = |place: Option<i128>, default| match place {
            None => default,
            Some(place) if place < 0 => (place + length).max(low),
            Some(place) => place.min(high),
        };
        let (start, end) = if step < 0 {
            (inside(first, high), inside(end, low))
        } else {
            (inside(first, low), inside(end, high))
        };
        let count = (end - start + step - step.signum()) / step;
        let count = usize::try_from(count.max(0)).unwrap_or_default();
        Ok(Self { start, step, count })
    }

    fn places(&self) -> impl Iterator<Item = usize> {
        let (start, step) = (self.start, self.step);
        (0..self.count)
            .filter_map(move |number| usize::try_from(start + step * number as i128).ok())
    }

    fn take<T: Clone>(&self, items: &[T]) -> Vec<T> {
        self.places()
            .filter_map(|place| items.get(place).cloned())
            .collect()
    }
}

fn is_slice(value: &Val) -> bool {
    matches!(value, Val::Object(object) if object.class() == "builtins:slice")
}

/// The place of `items[index]`, also when it counts from the end.
fn place(index: &Val, length: usize, kind: &str) -> Result<usize> {
    let number = int_of(index).ok_or_else(|| {
        let class = class_name(index);
        type_error(match kind {
            "string" => format!("string indices must be integers, not '{class}'"),
            "byte" => format!("byte indices must be integers or slices, not {class}"),
            _ => format!("{kind} indices must be integers or slices, not {class}"),
        })
    })?;
    let place = if number < 0 {
        number + length as i128
    } else {
        number
    };
    usize::try_from(place)
        .ok()
        .filter(|place| *place < length)
        .ok_or_else(|| {
            let text = match kind {
                "byte" => "index out of range".to_owned(),
                _ => format!("{kind} index out of range"),
            };
            Error::new("builtins:IndexError", text)
        })
}

/// `value[index]`.
pub(crate) async fn item(value: &Val, index: &Val, world: &World) -> Result {
    let is_slice = is_slice(index);
    match value {
        Val::Dict(dict) => {
            let found = dict.items().get(&Key(index.clone())).cloned();
            found.ok_or_else(|| Error::new("builtins:KeyError", index.clone()))
        }
        Val::List(list) => {
            let items = list.items().clone();
            if is_slice {
                return Ok(Slice::of(index, items.len())?
                    .take(&items)
                    .into_iter()
                    .collect());
            }
            Ok(items[place(index, items.len(), "list")?].clone())
        }
        Val::Tuple(items) => {
            if is_slice {
                return Ok(Val::tuple(Slice::of(index, items.len())?.take(items)));
            }
            Ok(items[place(index, items.len(), "tuple")?].clone())
        }
        Val::Bytes(bytes) => {
            if is_slice {
                return Ok(Slice::of(index, bytes.len())?.take(bytes).into());
            }
            Ok(bytes[place(index, bytes.len(), "byte")?].into())
        }
        Val::Text(text) => {
            let letters: Vec<_> = text.chars().collect();
            if is_slice {
                let letters = Slice::of(index, letters.len())?.take(&letters);
                return Ok(letters.into_iter().collect::<String>().into());
            }
            Ok(letters[place(index, letters.len(), "string")?]
                .to_string()
                .into())
        }
        Val::Object(_) => {
            world
                .call(value, "__getitem__", Args::new([index.clone()]))
                .await
        }
        _ => {
            let class = class_name(value);
            Err(type_error(format!("'{class}' object is not subscriptable")))
        }
    }
}

/// `value[index] = new`.
pub(crate) async fn put(value: &Val, index: &Val, new: Val, world: &World) -> Result<()> {
    match value {
        Val::Dict(dict) => {
            dict.items().insert(index.clone().into(), new);
            Ok(())
        }
        Val::List(list) if is_slice(index) => {
            let length = list.items().len();
            let slice = Slice::of(index, length)?;
            let new = world.items(&new).await?;
            if slice.step == 1 {
                let start = usize::try_from(slice.start).unwrap_or_default();
                list.items().splice(start..start + slice.count, new);
                return Ok(());
            }
            if new.len() != slice.count {
                let (a, b) = (new.len(), slice.count);
                return Err(value_error(format!(
                    "attempt to assign sequence of size {a} to extended slice of size {b}"
                )));
            }
            let mut items = list.items();
            for (place, new) in slice.places().zip(new) {
                items[place] = new;
            }
            Ok(())
        }
        Val::List(list) => {
            let mut items = list.items();
            let length = items.len();
            let place = place(index, length, "list").map_err(|error| assignment(&error))?;
            items[place] = new;
            Ok(())
        }
        Val::Object(_) => world
            .call(value, "__setitem__", Args::new([index.clone(), new]))
            .await
            .map(drop),
        _ => {
            let class = class_name(value);
            Err(type_error(format!(
                "'{class}' object does not support item assignment"
            )))
        }
    }
}

/// The text of an error for a place that does not exist, when something is written there.
fn assignment(error: &Error) -> Error {
    if error.class() == "builtins:IndexError" {
        return Error::new(error.class(), "list assignment index out of range");
    }
    error.clone()
}

/// `del value[index]`.
pub(crate) async fn remove(value: &Val, index: &Val, world: &World) -> Result<()> {
    match value {
        Val::Dict(dict) => {
            let old = dict.items().shift_remove(&Key(index.clone()));
            old.map(drop)
                .ok_or_else(|| Error::new("builtins:KeyError", index.clone()))
        }
        Val::List(list) if is_slice(index) => {
            let length = list.items().len();
            let slice = Slice::of(index, length)?;
            let mut places: Vec<_> = slice.places().collect();
            places.sort_unstable();
            for place in places.into_iter().rev() {
                list.items().remove(place);
            }
            Ok(())
        }
        Val::List(list) => {
            let mut items = list.items();
            let length = items.len();
            items.remove(place(index, length, "list").map_err(|error| assignment(&error))?);
            Ok(())
        }
        Val::Object(_) => world
            .call(value, "__delitem__", Args::new([index.clone()]))
            .await
            .map(drop),
        _ => {
            let class = class_name(value);
            Err(type_error(format!(
                "'{class}' object doesn't support item deletion"
            )))
        }
    }
}

/// `thing in value`.
pub(crate) async fn contains(value: &Val, thing: &Val, world: &World) -> Result<bool> {
    Ok(match value {
        Val::Dict(dict) => dict.items().contains_key(&Key(thing.clone())),
        Val::Set(set) => set.items().contains_key(&Key(thing.clone())),
        Val::Tuple(items) => items.iter().any(|item| item.is_equal(thing)),
        Val::List(list) => {
            let items = list.items().clone();
            items.iter().any(|item| item.is_equal(thing))
        }
        Val::Text(text) => {
            let part = text_of(thing).ok_or_else(|| {
                let class = class_name(thing);
                type_error(format!(
                    "'in <string>' requires string as left operand, not {class}"
                ))
            })?;
            text.contains(&part)
        }
        Val::Bytes(bytes) => match (thing, thing.int()) {
            (Val::Bytes(part), _) => {
                part.is_empty() || bytes.windows(part.len()).any(|there| there == &**part)
            }
            (_, Some(number)) => bytes.iter().any(|byte| i128::from(*byte) == number),
            _ => {
                let class = class_name(thing);
                return Err(type_error(format!(
                    "a bytes-like object is required, not '{class}'"
                )));
            }
        },
        Val::Object(_) => match world
            .call(value, "__contains__", Args::new([thing.clone()]))
            .await
        {
            Err(error) if error.class() == "builtins:AttributeError" => world
                .items(value)
                .await?
                .iter()
                .any(|item| item.is_equal(thing)),
            answer => answer?.is_true(),
        },
        _ => {
            let class = class_name(value);
            return Err(type_error(format!(
                "argument of type '{class}' is not a container or iterable"
            )));
        }
    })
}

/// The name of a method for an operator, the one for its other side, and its sign.
pub(crate) type Operator = (&'static str, &'static str, &'static str);

pub(crate) const ADD: Operator = ("__add__", "__radd__", "+");
pub(crate) const SUBTRACT: Operator = ("__sub__", "__rsub__", "-");
pub(crate) const TIMES: Operator = ("__mul__", "__rmul__", "*");
pub(crate) const DIVIDE: Operator = ("__truediv__", "__rtruediv__", "/");
pub(crate) const FLOOR: Operator = ("__floordiv__", "__rfloordiv__", "//");
pub(crate) const MODULO: Operator = ("__mod__", "__rmod__", "%");
pub(crate) const POWER: Operator = ("__pow__", "__rpow__", "** or pow()");
pub(crate) const OR: Operator = ("__or__", "__ror__", "|");
pub(crate) const AND: Operator = ("__and__", "__rand__", "&");
pub(crate) const XOR: Operator = ("__xor__", "__rxor__", "^");
pub(crate) const LEFT: Operator = ("__lshift__", "__rlshift__", "<<");
pub(crate) const RIGHT: Operator = ("__rshift__", "__rrshift__", ">>");

/// The same things again and again.
fn many(items: &[Val], times: usize) -> Vec<Val> {
    std::iter::repeat_n(items, times)
        .flatten()
        .cloned()
        .collect()
}

fn zero() -> Error {
    Error::new("builtins:ZeroDivisionError", "division by zero")
}

/// The answer for two values of Python itself. `None` means that they do not fit.
fn known(operator: Operator, a: &Val, b: &Val) -> Result<Option<Val>> {
    let sign = operator.2;
    // The keys of a dictionary are a list here, and Python can take them for a set.
    if matches!(
        (a, b),
        (Val::List(_), Val::Set(_) | Val::List(_)) | (Val::Set(_), Val::List(_))
    ) && matches!(sign, "&" | "|" | "-" | "^")
    {
        let as_set = |value: &Val| match value {
            Val::List(list) => {
                let keys = list
                    .items()
                    .iter()
                    .map(|key| (Key(key.clone()), Val::None))
                    .collect();
                Val::Set(Arc::new(ferrmes_objects::Set::new(keys, false)))
            }
            other => other.clone(),
        };
        return known(operator, &as_set(a), &as_set(b));
    }
    match (a, b, sign) {
        (Val::Text(a), Val::Text(b), "+") => return Ok(Some(format!("{a}{b}").into())),
        (Val::Bytes(a), Val::Bytes(b), "+") => return Ok(Some([&**a, b].concat().into())),
        (Val::Tuple(a), Val::Tuple(b), "+") => return Ok(Some(Val::tuple([&**a, b].concat()))),
        (Val::List(a), Val::List(b), "+") => {
            let mut all = a.items().clone();
            let more = b.items().clone();
            all.extend(more);
            return Ok(Some(all.into_iter().collect()));
        }
        (Val::Dict(a), Val::Dict(b), "|") => {
            let mut all = a.items().clone();
            let more = b.items().clone();
            all.extend(more);
            return Ok(Some(
                all.into_iter().map(|(key, value)| (key.0, value)).collect(),
            ));
        }
        (Val::Set(a), Val::Set(b), "|" | "&" | "-" | "^") => {
            let is_frozen = a.is_frozen;
            // Two steps, because `a` and `b` can be the same set.
            let mut a = a.items().clone();
            let mut b = b.items().clone();
            match sign {
                "&" => a.retain(|key, _| b.contains_key(key)),
                "-" => a.retain(|key, _| !b.contains_key(key)),
                "^" => {
                    let old = a.clone();
                    a.retain(|key, _| !b.contains_key(key));
                    b.retain(|key, _| !old.contains_key(key));
                    a.extend(b);
                }
                _ => a.extend(b),
            }
            return Ok(Some(Val::Set(Arc::new(ferrmes_objects::Set::new(
                a, is_frozen,
            )))));
        }
        (items, count, "*") | (count, items, "*")
            if count.int().is_some() && items.int().is_none() =>
        {
            let times = usize::try_from(count.int().unwrap_or_default()).unwrap_or_default();
            match items {
                Val::Text(text) => return Ok(Some(text.repeat(times).into())),
                Val::Bytes(bytes) => return Ok(Some(bytes.repeat(times).into())),
                Val::Tuple(items) => return Ok(Some(Val::tuple(many(items, times)))),
                Val::List(list) => {
                    return Ok(Some(many(&list.items(), times).into_iter().collect()));
                }
                _ => {}
            }
        }
        _ => {}
    }
    numbers(sign, a, b)
}

fn numbers(sign: &str, a: &Val, b: &Val) -> Result<Option<Val>> {
    if let (Some(x), Some(y)) = (a.int(), b.int()) {
        let both_bool = matches!((a, b), (Val::Bool(_), Val::Bool(_)));
        let number = match sign {
            "+" => x.checked_add(y),
            "-" => x.checked_sub(y),
            "*" => x.checked_mul(y),
            "/" | "//" | "%" if y == 0 => return Err(zero()),
            "/" => {
                #[expect(clippy::cast_precision_loss, reason = "Python does it in the same way")]
                return Ok(Some((x as f64 / y as f64).into()));
            }
            "//" => x.checked_div_euclid(y).map(|_| (x - modulo(x, y)) / y),
            "%" => Some(modulo(x, y)),
            "** or pow()" if y < 0 => {
                #[expect(clippy::cast_precision_loss, reason = "Python does it in the same way")]
                return Ok(Some((x as f64).powf(y as f64).into()));
            }
            "** or pow()" => u32::try_from(y).ok().and_then(|y| x.checked_pow(y)),
            "|" | "&" | "^" if both_bool => {
                let bits = match sign {
                    "|" => x | y,
                    "&" => x & y,
                    _ => x ^ y,
                };
                return Ok(Some((bits != 0).into()));
            }
            "|" => Some(x | y),
            "&" => Some(x & y),
            "^" => Some(x ^ y),
            "<<" | ">>" if y < 0 => return Err(value_error("negative shift count")),
            "<<" => u32::try_from(y)
                .ok()
                .and_then(|y| x.checked_mul(1_i128.checked_shl(y)?)),
            _ => Some(x >> y.min(127)),
        };
        return number.map(|number| Some(number.into())).ok_or_else(|| {
            let text = "the number is too large for this gateway";
            Error::new("builtins:OverflowError", text)
        });
    }
    let (Some(x), Some(y)) = (a.number(), b.number()) else {
        return Ok(None);
    };
    Ok(Some(Val::Float(match sign {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "/" | "//" | "%" if y == 0.0 => return Err(zero()),
        "/" => x / y,
        "//" => ((x - float_modulo(x, y)) / y).round(),
        "%" => float_modulo(x, y),
        "** or pow()" => x.powf(y),
        _ => return Ok(None),
    })))
}

/// The rest of a division, with the sign of `b`.
pub(crate) fn modulo(a: i128, b: i128) -> i128 {
    let rest = a.checked_rem(b).unwrap_or_default();
    if rest != 0 && (rest < 0) != (b < 0) {
        rest + b
    } else {
        rest
    }
}

fn float_modulo(a: f64, b: f64) -> f64 {
    let rest = a % b;
    if rest == 0.0 {
        0.0_f64.copysign(b)
    } else if (rest < 0.0) == (b < 0.0) {
        rest
    } else {
        rest + b
    }
}

/// A member of an enumeration of numbers or texts, as its number or text.
fn plain(value: &Val) -> Option<Val> {
    match value {
        Val::Object(object) => object.key().filter(|key| {
            matches!(
                key,
                Val::Int(_) | Val::Bool(_) | Val::Float(_) | Val::Text(_)
            )
        }),
        _ => None,
    }
}

/// `a + b` and the like.
pub(crate) async fn operate(operator: Operator, a: &Val, b: &Val, world: &World) -> Result {
    if operator == MODULO
        && let Some(text) = text_of(a)
    {
        return world
            .call(&text.into(), "__mod__", Args::new([b.clone()]))
            .await;
    }
    if let Some(answer) = known(operator, a, b)? {
        return Ok(answer);
    }
    let refuses = |error: &Error| {
        error.class() == "builtins:AttributeError" && error.text().contains("has no attribute '__")
    };
    let nothing = world.name("builtins:NotImplemented")?;
    for (own, other, method) in [(a, b, operator.0), (b, a, operator.1)] {
        if let Val::Object(_) = own {
            match world.call(own, method, Args::new([other.clone()])).await {
                Err(error) if refuses(&error) => {}
                Ok(answer) if is_same(&answer, &nothing) => {}
                answer => return answer,
            }
        }
    }
    let (x, y) = (plain(a), plain(b));
    if (x.is_some() || y.is_some())
        && let Some(answer) = known(operator, x.as_ref().unwrap_or(a), y.as_ref().unwrap_or(b))?
    {
        return Ok(answer);
    }
    let [x, y] = [a, b].map(|value| Error::shown_class(&world.class_of(value)));
    Err(match (operator.2, a, b) {
        ("+", Val::Text(_), _) => {
            type_error(format!("can only concatenate str (not \"{y}\") to str"))
        }
        ("+", Val::List(_), _) => {
            type_error(format!("can only concatenate list (not \"{y}\") to list"))
        }
        ("+", Val::Tuple(_), _) => {
            type_error(format!("can only concatenate tuple (not \"{y}\") to tuple"))
        }
        ("+", Val::Bytes(_), _) => type_error(format!("can't concat {y} to bytes")),
        (sign, ..) => type_error(format!(
            "unsupported operand type(s) for {sign}: '{x}' and '{y}'"
        )),
    })
}

macro_rules! operator {
    ($operator:expr) => {
        calls!(async |args: Args, world: &World| {
            operate(
                $operator,
                args.given(0, "a").unwrap_or(&Val::None),
                args.given(1, "b").unwrap_or(&Val::None),
                world,
            )
            .await
        })
    };
}

fn two(args: &Args) -> Result<(&Val, &Val)> {
    match (args.items.first(), args.items.get(1)) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => Err(type_error(format!(
            "expected 2 arguments, got {}",
            args.items.len()
        ))),
    }
}

/// `a is b`.
pub(crate) fn is_same(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::List(a), Val::List(b)) => Arc::ptr_eq(a, b),
        (Val::Dict(a), Val::Dict(b)) => Arc::ptr_eq(a, b),
        (Val::Set(a), Val::Set(b)) => Arc::ptr_eq(a, b),
        (Val::Object(a), Val::Object(b)) => {
            // Each use of the name of a class or a function makes a new object for the store.
            let is_name = ["builtins:function", "builtins:type"].contains(&a.class());
            Arc::ptr_eq(a, b)
                || is_name && a.class() == b.class() && a.key().is_some() && {
                    let (a, b) = (a.key().unwrap_or_default(), b.key().unwrap_or_default());
                    a.is_equal(&b)
                }
        }
        (Val::Object(_), _) | (_, Val::Object(_)) => false,
        (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b) && a.is_equal(b),
    }
}

/// `a == b`, also for an object whose class has its own `__eq__`.
pub(crate) async fn equal(a: &Val, b: &Val, world: &World) -> Result<bool> {
    let nothing = world.name("builtins:NotImplemented")?;
    for (a, b) in [(a, b), (b, a)] {
        if matches!(a, Val::Object(_)) && world.has(a, "__eq__").await {
            let answer = world.call(a, "__eq__", Args::new([b.clone()])).await?;
            if !is_same(&answer, &nothing) {
                return world.is_true(&answer).await;
            }
        }
    }
    let is_equal = a.is_equal(b);
    let (a, b) = match (a, b) {
        (Val::List(a), Val::List(b)) => (a.items().clone(), b.items().clone()),
        (Val::Tuple(a), Val::Tuple(b)) => (a.to_vec(), b.to_vec()),
        _ => return Ok(is_equal),
    };
    if is_equal || a.len() != b.len() {
        return Ok(is_equal);
    }
    // The things in it can have their own `__eq__` too.
    for (a, b) in a.iter().zip(&b) {
        if !Box::pin(equal(a, b, world)).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `a < b` for sets is about their content.
pub(crate) async fn ordered(
    args: &Args,
    world: &World,
    fits: fn(std::cmp::Ordering) -> bool,
) -> Result<bool> {
    let (a, b) = two(args)?;
    if let (Val::Set(x), Val::Set(y)) = (a, b) {
        let x = x.items().clone();
        let y = y.items().clone();
        let inside = |a: &ferrmes_objects::Table, b: &ferrmes_objects::Table| {
            a.keys().all(|key| b.contains_key(key))
        };
        let order = match (inside(&x, &y), inside(&y, &x)) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (false, false) => return Ok(false),
        };
        return Ok(fits(order));
    }
    if [a, b]
        .into_iter()
        .any(|value| number_of(value).is_some_and(f64::is_nan))
    {
        return Ok(false);
    }
    world.compare(a, b).await.map(fits)
}

/// `operator.attrgetter`, `itemgetter` and `methodcaller`: functions that wait for an object.
struct Getter {
    class: &'static str,
    args: Args,
}

impl Object for Getter {
    fn class(&self) -> &str {
        self.class
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn repr(&self) -> Option<String> {
        let items = self.args.items.iter().map(Val::repr);
        let named = self
            .args
            .named
            .iter()
            .map(|(name, value)| format!("{name}={}", value.repr()));
        let all: Vec<_> = items.chain(named).collect();
        Some(format!(
            "{}({})",
            self.class.replace(':', "."),
            all.join(", ")
        ))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                let text = format!("'{}' object has no attribute '{name}'", self.class);
                return Err(Error::new("builtins:AttributeError", text));
            }
            let object = args
                .given(0, "obj")
                .ok_or_else(|| type_error("expected 1 argument, got 0"))?;
            if self.class == "operator:methodcaller" {
                let mut given = self.args.clone();
                let name = given.items.remove(0).to_text();
                return world.call(object, &name, given).await;
            }
            let mut all = Vec::new();
            for name in &self.args.items {
                all.push(if self.class == "operator:attrgetter" {
                    let name = name.to_text();
                    world.get(object, &name).await?
                } else {
                    item(object, name, world).await?
                });
            }
            Ok(if all.len() == 1 {
                all.remove(0)
            } else {
                Val::tuple(all)
            })
        })
    }
}

fn getter(class: &'static str, args: &Args) -> Result<Val> {
    let class_only = class.rsplit(':').next().unwrap_or_default();
    match args.items.first() {
        None => Err(type_error(format!(
            "{class_only} expected 1 argument, got 0"
        ))),
        Some(name) if class != "operator:itemgetter" && name.text().is_none() => {
            Err(type_error(if class == "operator:attrgetter" {
                "attribute name must be a string"
            } else {
                "method name must be a string"
            }))
        }
        Some(_) => Ok(Val::object(Getter {
            class,
            args: args.clone(),
        })),
    }
}

pub(crate) fn negative(args: &Args) -> Result<Val> {
    let value = args.need(0, "a")?;
    match value {
        Val::Float(number) => Ok((-number).into()),
        value => {
            let number = int_of(value).ok_or_else(|| {
                type_error(format!(
                    "bad operand type for unary -: '{}'",
                    class_name(value)
                ))
            })?;
            Ok((-number).into())
        }
    }
}

pub(crate) static NAMES: Names = &[
    (
        "operator:call",
        calls!(async |mut args: Args, world: &World| {
            if args.items.is_empty() {
                return Err(type_error(
                    "call() missing 1 required positional argument: 'obj'",
                ));
            }
            let function = args.items.remove(0);
            world.call(&function, "__call__", args).await
        }),
    ),
    (
        "operator:getitem",
        calls!(async |args: Args, world: &World| {
            let (value, index) = two(&args)?;
            item(value, index, world).await
        }),
    ),
    (
        "operator:setitem",
        calls!(async |args: Args, world: &World| {
            let (value, index) = two(&args)?;
            put(
                value,
                index,
                args.items.get(2).cloned().unwrap_or_default(),
                world,
            )
            .await
        }),
    ),
    (
        "operator:delitem",
        calls!(async |args: Args, world: &World| {
            let (value, index) = two(&args)?;
            remove(value, index, world).await
        }),
    ),
    (
        "operator:contains",
        calls!(async |args: Args, world: &World| {
            let (value, thing) = two(&args)?;
            contains(value, thing, world).await
        }),
    ),
    (
        "operator:eq",
        calls!(async |args: Args, world: &World| {
            let (a, b) = two(&args)?;
            equal(a, b, world).await
        }),
    ),
    (
        "operator:ne",
        calls!(async |args: Args, world: &World| {
            let (a, b) = two(&args)?;
            Ok::<_, Error>(!equal(a, b, world).await?)
        }),
    ),
    (
        "operator:is_",
        quick!(|args: &Args| two(args).map(|(a, b)| is_same(a, b))),
    ),
    (
        "operator:is_not",
        quick!(|args: &Args| two(args).map(|(a, b)| !is_same(a, b))),
    ),
    (
        "operator:is_none",
        quick!(|args: &Args| Ok(args.get(0, "a").is_none())),
    ),
    (
        "operator:is_not_none",
        quick!(|args: &Args| Ok(args.get(0, "a").is_some())),
    ),
    (
        "operator:truth",
        quick!(|args: &Args| Ok(args.flag(0, "a", false))),
    ),
    (
        "operator:not_",
        quick!(|args: &Args| Ok(!args.flag(0, "a", false))),
    ),
    (
        "operator:lt",
        calls!(
            async |args: Args, world: &World| ordered(&args, world, std::cmp::Ordering::is_lt)
                .await
        ),
    ),
    (
        "operator:le",
        calls!(
            async |args: Args, world: &World| ordered(&args, world, std::cmp::Ordering::is_le)
                .await
        ),
    ),
    (
        "operator:gt",
        calls!(
            async |args: Args, world: &World| ordered(&args, world, std::cmp::Ordering::is_gt)
                .await
        ),
    ),
    (
        "operator:ge",
        calls!(
            async |args: Args, world: &World| ordered(&args, world, std::cmp::Ordering::is_ge)
                .await
        ),
    ),
    ("operator:add", operator!(ADD)),
    ("operator:concat", operator!(ADD)),
    ("operator:sub", operator!(SUBTRACT)),
    ("operator:mul", operator!(TIMES)),
    ("operator:truediv", operator!(DIVIDE)),
    ("operator:floordiv", operator!(FLOOR)),
    ("operator:mod", operator!(MODULO)),
    ("operator:pow", operator!(POWER)),
    ("operator:or_", operator!(OR)),
    ("operator:and_", operator!(AND)),
    ("operator:xor", operator!(XOR)),
    ("operator:lshift", operator!(LEFT)),
    ("operator:rshift", operator!(RIGHT)),
    ("operator:neg", quick!(negative)),
    (
        "operator:index",
        quick!(|args: &Args| args.need(0, "a").and_then(|value| {
            int_of(value).ok_or_else(|| {
                type_error(format!(
                    "'{}' object cannot be interpreted as an integer",
                    class_name(value)
                ))
            })
        })),
    ),
    (
        "operator:attrgetter",
        class!(
            &[],
            quickly!(|args: &Args| getter("operator:attrgetter", args))
        ),
    ),
    (
        "operator:itemgetter",
        class!(
            &[],
            quickly!(|args: &Args| getter("operator:itemgetter", args))
        ),
    ),
    (
        "operator:methodcaller",
        class!(
            &[],
            quickly!(|args: &Args| getter("operator:methodcaller", args))
        ),
    ),
];
