//! The methods of the types of Python: texts, numbers, lists, dictionaries and sets.

use std::{cmp::Ordering, mem, sync::Arc};

use bstr::ByteSlice;
use ferrmes_base::python::is_space;
use futures_util::future::BoxFuture;

use crate::{
    Args, Error, Key, Object, Result, Table, Val, World,
    classes::Instance,
    codec::Codec,
    format,
    percent::percent,
    steps::Items,
    value::{Dict, List, Set, lock},
    world::base16,
};

/// The class of a value that is no object.
pub(crate) fn class(value: &Val) -> &'static str {
    match value {
        Val::None => "types:NoneType",
        Val::Bool(_) => "builtins:bool",
        Val::Int(_) => "builtins:int",
        Val::Float(_) => "builtins:float",
        Val::Text(_) => "builtins:str",
        Val::Bytes(_) => "builtins:bytes",
        Val::Tuple(_) => "builtins:tuple",
        Val::List(_) => "builtins:list",
        Val::Dict(_) => "builtins:dict",
        Val::Set(set) if set.is_frozen => "builtins:frozenset",
        Val::Set(_) => "builtins:set",
        Val::Object(_) => "builtins:object",
    }
}

const ALL: &[&str] = &[
    "__eq__",
    "__ne__",
    "__str__",
    "__repr__",
    "__bool__",
    "__hash__",
    "__class__",
    "__format__",
];
const ORDERED: &[&str] = &["__lt__", "__le__", "__gt__", "__ge__"];
const MANY: &[&str] = &["__len__", "__iter__", "__contains__"];
const NUMBER: &[&str] = &[
    "__add__",
    "__sub__",
    "__mul__",
    "__truediv__",
    "__floordiv__",
    "__mod__",
    "__neg__",
    "__abs__",
    "__int__",
    "__float__",
    "__and__",
    "__or__",
    "__xor__",
    "__lshift__",
    "__rshift__",
    "__pow__",
    "bit_length",
    "is_integer",
    "to_bytes",
];
const TEXT: &[&str] = &[
    "__add__",
    "__mul__",
    "__mod__",
    "__getitem__",
    "capitalize",
    "casefold",
    "center",
    "count",
    "encode",
    "endswith",
    "expandtabs",
    "find",
    "format",
    "format_map",
    "index",
    "isalnum",
    "isalpha",
    "isascii",
    "isdecimal",
    "isdigit",
    "isidentifier",
    "islower",
    "isnumeric",
    "isprintable",
    "isspace",
    "istitle",
    "isupper",
    "join",
    "ljust",
    "lower",
    "lstrip",
    "partition",
    "removeprefix",
    "removesuffix",
    "replace",
    "rfind",
    "rindex",
    "rjust",
    "rpartition",
    "rsplit",
    "rstrip",
    "split",
    "splitlines",
    "startswith",
    "strip",
    "swapcase",
    "title",
    "translate",
    "upper",
    "zfill",
];
const BYTES: &[&str] = &[
    "__add__",
    "__getitem__",
    "__mul__",
    "count",
    "decode",
    "endswith",
    "find",
    "hex",
    "index",
    "join",
    "ljust",
    "lower",
    "lstrip",
    "partition",
    "removeprefix",
    "removesuffix",
    "replace",
    "rfind",
    "rindex",
    "rjust",
    "rpartition",
    "rsplit",
    "rstrip",
    "split",
    "splitlines",
    "startswith",
    "strip",
    "translate",
    "upper",
];
const LIST: &[&str] = &[
    "__add__",
    "__delitem__",
    "__getitem__",
    "__iadd__",
    "__mul__",
    "__reversed__",
    "__setitem__",
    "append",
    "clear",
    "copy",
    "count",
    "extend",
    "index",
    "insert",
    "pop",
    "remove",
    "reverse",
    "sort",
];
const DICT: &[&str] = &[
    "__delitem__",
    "__getitem__",
    "__ior__",
    "__or__",
    "__reversed__",
    "__setitem__",
    "clear",
    "copy",
    "get",
    "items",
    "keys",
    "move_to_end",
    "pop",
    "popitem",
    "setdefault",
    "update",
    "values",
];
const FROZEN: &[&str] = &[
    "__and__",
    "__or__",
    "__sub__",
    "__xor__",
    "copy",
    "difference",
    "intersection",
    "isdisjoint",
    "issubset",
    "issuperset",
    "symmetric_difference",
    "union",
    "__le__",
    "__lt__",
    "__ge__",
    "__gt__",
];
const SET: &[&str] = &[
    "add",
    "clear",
    "difference_update",
    "discard",
    "intersection_update",
    "pop",
    "remove",
    "symmetric_difference_update",
    "update",
    "__ior__",
    "__iand__",
    "__isub__",
];

/// Whether a value that is no object has this method.
pub(crate) fn has(value: &Val, name: &str) -> bool {
    let lists: &[&[&str]] = match value {
        Val::None => &[ALL],
        Val::Bool(_) | Val::Int(_) | Val::Float(_) => &[ALL, ORDERED, NUMBER],
        Val::Text(_) => &[ALL, ORDERED, MANY, TEXT],
        Val::Bytes(_) => &[ALL, ORDERED, MANY, BYTES],
        Val::Tuple(_) => &[
            ALL,
            ORDERED,
            MANY,
            &["__add__", "__getitem__", "__mul__", "count", "index"],
        ],
        Val::List(_) => &[ALL, ORDERED, MANY, LIST],
        Val::Dict(_) => &[ALL, MANY, DICT],
        Val::Set(set) if set.is_frozen => &[ALL, MANY, FROZEN],
        Val::Set(_) => &[ALL, MANY, FROZEN, SET],
        Val::Object(_) => &[],
    };
    lists.iter().any(|list| list.contains(&name))
}

/// The things in a value that has them already.
pub(crate) fn items(value: &Val) -> Option<Vec<Val>> {
    Some(match value {
        Val::Tuple(items) => items.to_vec(),
        Val::List(list) => list.items().clone(),
        Val::Dict(dict) => dict.items().keys().map(|key| key.0.clone()).collect(),
        Val::Set(set) => set.items().keys().map(|key| key.0.clone()).collect(),
        Val::Text(text) => text
            .chars()
            .map(|letter| letter.to_string().into())
            .collect(),
        Val::Bytes(bytes) => bytes.iter().map(|&byte| byte.into()).collect(),
        _ => return None,
    })
}

/// The order of two values that need no method of Hermes.
pub(crate) fn order(a: &Val, b: &Val) -> Option<Ordering> {
    let all = |a: &[Val], b: &[Val]| {
        for (a, b) in a.iter().zip(b) {
            if !a.is_equal(b) {
                return order(a, b);
            }
        }
        Some(a.len().cmp(&b.len()))
    };
    match (a, b) {
        (Val::Text(a), Val::Text(b)) => Some(a.cmp(b)),
        (Val::Bytes(a), Val::Bytes(b)) => Some(a.cmp(b)),
        (Val::Tuple(a), Val::Tuple(b)) => all(a, b),
        (Val::List(a), Val::List(b)) => {
            let a = a.items().clone();
            let b = b.items().clone();
            all(&a, &b)
        }
        (Val::Object(a), b) if !matches!(b, Val::Object(_)) => order(&a.key().filter(is_plain)?, b),
        (a, Val::Object(b)) if !matches!(a, Val::Object(_)) => order(a, &b.key().filter(is_plain)?),
        (own @ Val::Object(a), other @ Val::Object(b)) if a.class() == b.class() => {
            let is_ordered = |class: &str| class.starts_with("datetime:");
            if let (Some(own), Some(other)) = (crate::Path::get(own), crate::Path::get(other)) {
                // Python compares the parts of a path one after the other.
                return Some(own.cmp(&other));
            }
            let (own, other) = (a.key()?, b.key()?);
            // A time with a zone and one without a zone have no order.
            if let (Val::Tuple(own), Val::Tuple(other)) = (&own, &other)
                && let (Some(own @ Val::Bool(_)), Some(other)) = (own.get(1), other.get(1))
                && !own.is_equal(other)
            {
                return None;
            }
            (is_plain(&own) || is_ordered(a.class())).then(|| order(&own, &other))?
        }
        _ => match (a.int(), b.int()) {
            (Some(a), Some(b)) => Some(a.cmp(&b)),
            _ => a.number()?.partial_cmp(&b.number()?),
        },
    }
}

/// A member of an enumeration of texts or of numbers is one of them.
const fn is_plain(key: &Val) -> bool {
    !matches!(key, Val::Tuple(_))
}

/// `slice(...)`.
pub(crate) struct Slice {
    pub(crate) start: Option<i128>,
    pub(crate) stop: Option<i128>,
    pub(crate) step: Option<i128>,
}

impl Object for Slice {
    fn class(&self) -> &'static str {
        "builtins:slice"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "start" => Some(self.start.into()),
            "stop" => Some(self.stop.into()),
            "step" => Some(self.step.into()),
            _ => None,
        }
    }
}

impl Slice {
    /// The places that it takes from `length` things.
    fn places(&self, length: usize) -> Vec<usize> {
        let length = i128::try_from(length).unwrap_or_default();
        let step = self.step.filter(|step| *step != 0).unwrap_or(1);
        let (low, high) = if step > 0 {
            (0, length)
        } else {
            (-1, length - 1)
        };
        let place = |value: Option<i128>, usual| {
            value.map_or(usual, |value| {
                if value < 0 { value + length } else { value }.clamp(low, high)
            })
        };
        let (mut at, end) = if step > 0 {
            (place(self.start, low), place(self.stop, high))
        } else {
            (place(self.start, high), place(self.stop, low))
        };
        let mut places = Vec::new();
        while if step > 0 { at < end } else { at > end } {
            places.extend(usize::try_from(at));
            at += step;
        }
        places
    }
}

fn wrong(class: &str, text: impl Into<Val>) -> Error {
    Error::new(&format!("builtins:{class}"), text)
}

/// The encoding and the way with errors that `encode` and `decode` got.
fn coding(args: &Args) -> Result<(Codec, String)> {
    let name = args.get(0, "encoding").map(Val::to_text);
    let errors = args.get(1, "errors").map(Val::to_text);
    Ok((
        Codec::named(name.as_deref().unwrap_or("utf-8"))?,
        errors.unwrap_or_else(|| "strict".to_owned()),
    ))
}

/// The start or the end in `text.find(part, start, end)`: from the end when it is negative, and never outside.
fn border(length: usize, index: i128) -> usize {
    let whole = i128::try_from(length).unwrap_or(i128::MAX);
    let index = if index < 0 { index + whole } else { index };
    usize::try_from(index.clamp(0, whole)).unwrap_or(length)
}

fn place(length: usize, index: i128) -> Option<usize> {
    let index = if index < 0 {
        index + i128::try_from(length).ok()?
    } else {
        index
    };
    usize::try_from(index).ok().filter(|place| *place < length)
}

fn whole(value: &Val) -> Result<i128> {
    let index = value
        .int()
        .or_else(|| value.as_object::<Instance>()?.key()?.int());
    index.ok_or_else(|| {
        wrong(
            "TypeError",
            format!("indices must be integers or slices, not {}", short(value)),
        )
    })
}

fn short(value: &Val) -> String {
    match value {
        Val::Object(object) => Error::shown_class(object.class()),
        other => crate::classes::short(class(other)).to_owned(),
    }
}

/// `items[index]`.
fn item(items: &[Val], index: &Val, kind: &str, join: impl Fn(Vec<Val>) -> Val) -> Result {
    if let Some(slice) = index.as_object::<Slice>() {
        return Ok(join(
            slice
                .places(items.len())
                .into_iter()
                .map(|place| items[place].clone())
                .collect(),
        ));
    }
    let place = place(items.len(), whole(index)?)
        .ok_or_else(|| wrong("IndexError", format!("{kind} index out of range")))?;
    Ok(items[place].clone())
}

/// An error for a key that has no hash.
fn check_key(key: &Val, kind: &str) -> Result<()> {
    let is_bad = match key {
        Val::List(_) | Val::Dict(_) => true,
        Val::Set(set) => !set.is_frozen,
        Val::Tuple(items) => return items.iter().try_for_each(|item| check_key(item, kind)),
        _ => false,
    };
    if is_bad {
        let class = short(key);
        return Err(wrong(
            "TypeError",
            format!("cannot use '{class}' as a {kind} (unhashable type: '{class}')"),
        ));
    }
    Ok(())
}

/// The things as the keys of a set.
pub(crate) fn keys(items: Vec<Val>) -> Result<Table> {
    let mut table = Table::with_capacity(items.len());
    for item in items {
        check_key(&item, "set element")?;
        table.entry(Key(item)).or_default();
    }
    Ok(table)
}

/// Puts a dictionary, or pairs, into another one.
pub(crate) async fn update(dict: &Dict, args: Args, world: &World) -> Result<()> {
    for more in args.items {
        let content = more
            .as_object::<Instance>()
            .and_then(|object| object.content());
        let more = content.unwrap_or(more);
        if let Val::Dict(more) = &more {
            let more = more.items().clone();
            dict.items().extend(more);
            continue;
        }
        if matches!(more, Val::Object(_)) && world.has(&more, "keys").await {
            let keys = world.call(&more, "keys", Args::default()).await?;
            for key in world.items(&keys).await? {
                let value = world
                    .call(&more, "__getitem__", Args::new([key.clone()]))
                    .await?;
                dict.items().insert(key.into(), value);
            }
            continue;
        }
        for pair in world.items(&more).await? {
            let pair = world.items(&pair).await?;
            let [key, value] = <[Val; 2]>::try_from(pair).map_err(|pair| {
                wrong(
                    "ValueError",
                    format!(
                        "dictionary update sequence element has length {}; 2 is required",
                        pair.len()
                    ),
                )
            })?;
            check_key(&key, "dict key")?;
            dict.items().insert(key.into(), value);
        }
    }
    for (name, value) in args.named {
        dict.put(name, value);
    }
    Ok(())
}

/// `value.name(...)` for a value that is no object.
pub(crate) fn call<'a>(
    value: &'a Val,
    name: &'a str,
    args: Args,
    world: &'a World,
) -> BoxFuture<'a, Result> {
    Box::pin(async move {
        if !has(value, name) {
            return Err(if matches!(name, "__iter__" | "__getitem__" | "__call__") {
                let what = ["iterable", "subscriptable", "callable"][[
                    "__iter__",
                    "__getitem__",
                    "__call__",
                ]
                .iter()
                .position(|other| *other == name)
                .unwrap_or_default()];
                wrong(
                    "TypeError",
                    format!("'{}' object is not {what}", short(value)),
                )
            } else {
                Error::no_field(class(value), name)
            });
        }
        let first = || args.items.first().cloned().unwrap_or_default();
        if ORDERED.contains(&name) && !matches!(value, Val::Set(_)) {
            let other = first();
            let order = order(value, &other).ok_or_else(|| {
                let sign = ["<", "<=", ">", ">="][ORDERED
                    .iter()
                    .position(|known| *known == name)
                    .unwrap_or_default()];
                wrong(
                    "TypeError",
                    format!(
                        "'{sign}' not supported between instances of '{}' and '{}'",
                        short(value),
                        short(&other)
                    ),
                )
            })?;
            return Ok(match name {
                "__lt__" => order.is_lt(),
                "__le__" => order.is_le(),
                "__gt__" => order.is_gt(),
                _ => order.is_ge(),
            }
            .into());
        }
        match name {
            "__iter__" => return Ok(Items::of(items(value).unwrap_or_default())),
            "__len__" => return Ok(length(value).into()),
            "__format__" => {
                return format::format(
                    value,
                    args.items.first().and_then(Val::text).unwrap_or_default(),
                    world,
                )
                .await
                .map(Val::from);
            }
            _ => {}
        }
        if ALL.contains(&name) {
            return world.common(value, name, args).await;
        }
        match value {
            Val::Text(text) => text_method(text, name, args, world).await,
            Val::Bytes(bytes) => bytes_method(bytes, name, &args, world).await,
            Val::List(list) => list_method(value, list, name, args, world).await,
            Val::Tuple(items) => tuple_method(items, name, &args, world).await,
            Val::Dict(dict) => dict_method(value, dict, name, args, world).await,
            Val::Set(set) => set_method(value, set, name, args, world).await,
            _ => number_method(value, name, &args),
        }
    })
}

/// `len(value)` of a value that is no object.
pub(crate) fn length(value: &Val) -> usize {
    match value {
        Val::Text(text) => text.chars().count(),
        Val::Bytes(bytes) => bytes.len(),
        Val::Tuple(items) => items.len(),
        Val::List(list) => list.items().len(),
        Val::Dict(dict) => dict.items().len(),
        Val::Set(set) => set.items().len(),
        _ => 0,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "there is one arm for each method, and each arm is short"
)]
async fn dict_method(
    value: &Val,
    dict: &Arc<Dict>,
    name: &str,
    args: Args,
    world: &World,
) -> Result {
    let first = || args.items.first().cloned().unwrap_or_default();
    let second = |name: &str| {
        let named = args
            .named
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value);
        args.items.get(1).or(named).cloned()
    };
    let missing = |key: Val| Error::with_args("builtins:KeyError", vec![key]);
    if !args.items.is_empty() && !matches!(name, "update" | "popitem" | "__or__" | "__ior__") {
        check_key(&first(), "dict key")?;
    }
    Ok(match name {
        "get" => {
            let found = dict.items().get(&Key(first())).cloned();
            found.or_else(|| second("default")).unwrap_or_default()
        }
        "__getitem__" => {
            let found = dict.items().get(&Key(first())).cloned();
            found.ok_or_else(|| missing(first()))?
        }
        "__setitem__" => {
            let value = args.items.get(1).cloned().unwrap_or_default();
            dict.items().insert(Key(first()), value);
            Val::None
        }
        "__delitem__" => {
            let gone = dict.items().shift_remove(&Key(first()));
            gone.map(|_| Val::None).ok_or_else(|| missing(first()))?
        }
        "__contains__" => dict.items().contains_key(&Key(first())).into(),
        "pop" => {
            let gone = dict.items().shift_remove(&Key(first()));
            gone.or_else(|| second("default"))
                .ok_or_else(|| missing(first()))?
        }
        "popitem" => {
            let is_last = args.get(0, "last").is_none_or(Val::is_true);
            let mut items = dict.items();
            let pair = if is_last {
                items.pop()
            } else {
                items.shift_remove_index(0)
            };
            drop(items);
            let (key, value) =
                pair.ok_or_else(|| missing("popitem(): dictionary is empty".into()))?;
            Val::tuple([key.0, value])
        }
        "move_to_end" => {
            let mut items = dict.items();
            let place = items.get_index_of(&Key(first()));
            let is_last = args.get(1, "last").is_none_or(Val::is_true);
            let end = if is_last {
                items.len().saturating_sub(1)
            } else {
                0
            };
            if let Some(place) = place {
                items.move_index(place, end);
            }
            drop(items);
            place.map(|_| Val::None).ok_or_else(|| missing(first()))?
        }
        "setdefault" => dict
            .items()
            .entry(Key(first()))
            .or_insert_with(|| second("default").unwrap_or_default())
            .clone(),
        "update" => {
            update(dict, args, world).await?;
            Val::None
        }
        "__ior__" => {
            update(dict, args, world).await?;
            value.clone()
        }
        "__or__" | "copy" => {
            let items = dict.items().clone();
            let new = Dict::default();
            *new.items() = items;
            update(&new, args, world).await?;
            Val::Dict(Arc::new(new))
        }
        "clear" => {
            let old = mem::take(&mut *dict.items());
            drop(old);
            Val::None
        }
        "items" => dict
            .items()
            .iter()
            .map(|(key, value)| Val::tuple([key.0.clone(), value.clone()]))
            .collect(),
        "values" => dict.items().values().cloned().collect(),
        "__reversed__" => {
            let keys = dict.items().keys().rev().map(|key| key.0.clone()).collect();
            Items::of(keys)
        }
        // "keys": `a.keys() - b` and `a.keys() == b` work as with a set.
        _ => {
            let items = dict.items();
            let keys = items.keys().map(|key| (key.clone(), Val::None));
            Val::Set(Arc::new(Set::new(keys.collect(), true)))
        }
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "there is one arm for each method, and each arm is short"
)]
async fn list_method(
    value: &Val,
    list: &Arc<List>,
    name: &str,
    args: Args,
    world: &World,
) -> Result {
    let first = || args.items.first().cloned().unwrap_or_default();
    let range = |kind: &str| wrong("IndexError", kind.to_owned());
    Ok(match name {
        "append" => {
            list.items().push(first());
            Val::None
        }
        "extend" | "__iadd__" => {
            let more = world.items(&first()).await?;
            list.items().extend(more);
            if name == "extend" {
                Val::None
            } else {
                value.clone()
            }
        }
        "insert" => {
            let index = whole(&first())?;
            let mut items = list.items();
            let length = i128::try_from(items.len()).unwrap_or_default();
            let index = if index < 0 {
                (index + length).max(0)
            } else {
                index.min(length)
            };
            items.insert(
                usize::try_from(index).unwrap_or_default(),
                args.items.get(1).cloned().unwrap_or_default(),
            );
            Val::None
        }
        "pop" => {
            let index = args.items.first().map_or(Ok(-1), whole)?;
            let mut items = list.items();
            if items.is_empty() {
                return Err(range("pop from empty list"));
            }
            let place = place(items.len(), index).ok_or_else(|| range("pop index out of range"))?;
            items.remove(place)
        }
        "remove" => {
            let gone = first();
            let mut items = list.items();
            let place = items.iter().position(|item| item.is_equal(&gone));
            let place =
                place.ok_or_else(|| wrong("ValueError", "list.remove(x): x not in list"))?;
            items.remove(place)
        }
        "clear" => {
            let old = mem::take(&mut *list.items());
            drop(old);
            Val::None
        }
        "copy" => list.items().iter().cloned().collect(),
        "reverse" => {
            list.items().reverse();
            Val::None
        }
        "__reversed__" => {
            let items = list.items().iter().rev().cloned().collect();
            Items::of(items)
        }
        "sort" => {
            let items = list.items().clone();
            let sorted = sorted(
                items,
                args.named("key"),
                args.named("reverse").is_some_and(Val::is_true),
                world,
            )
            .await?;
            *list.items() = sorted;
            Val::None
        }
        "__setitem__" => {
            let new = args.items.get(1).cloned().unwrap_or_default();
            if let Some(slice) = first().as_object::<Slice>() {
                let new = world.items(&new).await?;
                let mut items = list.items();
                let places = slice.places(items.len());
                if slice.step.is_none_or(|step| step == 1) {
                    let start = places.first().copied().unwrap_or_else(|| {
                        Slice {
                            start: None,
                            stop: slice.start,
                            step: None,
                        }
                        .places(items.len())
                        .len()
                    });
                    items.splice(start..start + places.len(), new);
                } else {
                    for (place, value) in places.into_iter().zip(new) {
                        items[place] = value;
                    }
                }
                return Ok(Val::None);
            }
            let index = whole(&first())?;
            let mut items = list.items();
            let place = place(items.len(), index)
                .ok_or_else(|| range("list assignment index out of range"))?;
            items[place] = new;
            Val::None
        }
        "__delitem__" => {
            let mut items = list.items();
            let places = match first().as_object::<Slice>() {
                Some(slice) => slice.places(items.len()),
                None => vec![
                    place(items.len(), whole(&first())?)
                        .ok_or_else(|| range("list assignment index out of range"))?,
                ],
            };
            let mut place = 0;
            items.retain(|_| {
                place += 1;
                !places.contains(&(place - 1))
            });
            Val::None
        }
        _ => {
            let items = list.items().clone();
            return sequence_method(
                &items,
                name,
                &args,
                "list",
                |items| items.into_iter().collect(),
                world,
            )
            .await;
        }
    })
}

async fn tuple_method(items: &[Val], name: &str, args: &Args, world: &World) -> Result {
    sequence_method(items, name, args, "tuple", Val::tuple, world).await
}

async fn sequence_method(
    items: &[Val],
    name: &str,
    args: &Args,
    kind: &str,
    join: impl Fn(Vec<Val>) -> Val + Send,
    world: &World,
) -> Result {
    let first = args.items.first().cloned().unwrap_or_default();
    Ok(match name {
        "__getitem__" => item(items, &first, kind, join)?,
        "__contains__" => items.iter().any(|item| item.is_equal(&first)).into(),
        "__add__" => {
            let more = world.items(&first).await?;
            join(items.iter().cloned().chain(more).collect())
        }
        "__mul__" => {
            let count = usize::try_from(whole(&first)?).unwrap_or_default();
            join(
                items
                    .iter()
                    .cycle()
                    .take(items.len() * count)
                    .cloned()
                    .collect(),
            )
        }
        "count" => items
            .iter()
            .filter(|item| item.is_equal(&first))
            .count()
            .into(),
        // "index"
        _ => {
            let place = items.iter().position(|item| item.is_equal(&first));
            place
                .ok_or_else(|| wrong("ValueError", format!("{} is not in {kind}", first.repr())))?
                .into()
        }
    })
}

async fn set_method(value: &Val, set: &Arc<Set>, name: &str, args: Args, world: &World) -> Result {
    let first = || args.items.first().cloned().unwrap_or_default();
    if matches!(name, "add" | "discard" | "remove" | "__contains__") {
        let key = first();
        check_key(&key, "set element")?;
        let key = Key(key);
        let mut items = set.items();
        return Ok(match name {
            "add" => {
                items.entry(key).or_default();
                Val::None
            }
            "__contains__" => items.contains_key(&key).into(),
            _ => {
                let gone = items.shift_remove(&key);
                drop(items);
                if gone.is_none() && name == "remove" {
                    return Err(Error::with_args("builtins:KeyError", vec![key.0]));
                }
                Val::None
            }
        });
    }
    if name == "pop" {
        let gone = set.items().shift_remove_index(0);
        return gone
            .map(|(key, _)| key.0)
            .ok_or_else(|| wrong("KeyError", "pop from an empty set"));
    }
    if name == "clear" {
        set.items().clear();
        return Ok(Val::None);
    }
    let own = set.items().clone();
    let mut others = Vec::new();
    for other in &args.items {
        others.push(keys(world.items(other).await?)?);
    }
    let other = others.first().cloned().unwrap_or_default();
    let is_in = |a: &Table, b: &Table| a.keys().all(|key| b.contains_key(key));
    let only = |mut items: Table, keep: &dyn Fn(&Key) -> bool| {
        items.retain(|key, _| keep(key));
        items
    };
    let both = |others: &[Table]| {
        let mut all = own.clone();
        all.extend(
            others
                .iter()
                .flatten()
                .map(|(key, _)| (key.clone(), Val::None)),
        );
        all
    };
    let new = |items| Val::Set(Arc::new(Set::new(items, set.is_frozen)));
    let in_all = |key: &Key| others.iter().all(|other| other.contains_key(key));
    let in_none = |key: &Key| !others.iter().any(|other| other.contains_key(key));
    let result = match name {
        "copy" => own,
        "isdisjoint" => return Ok((!own.keys().any(|key| other.contains_key(key))).into()),
        "issubset" | "__le__" => return Ok(is_in(&own, &other).into()),
        "issuperset" | "__ge__" => return Ok(is_in(&other, &own).into()),
        "__lt__" => return Ok((is_in(&own, &other) && own.len() < other.len()).into()),
        "__gt__" => return Ok((is_in(&other, &own) && own.len() > other.len()).into()),
        "union" | "__or__" | "update" | "__ior__" => both(&others),
        "intersection" | "__and__" | "intersection_update" | "__iand__" => only(own, &in_all),
        "difference" | "__sub__" | "difference_update" | "__isub__" => only(own, &in_none),
        // "symmetric_difference", "__xor__" and "symmetric_difference_update"
        _ => {
            let mut all = only(own.clone(), &|key| !other.contains_key(key));
            all.extend(only(other.clone(), &|key| !own.contains_key(key)));
            all
        }
    };
    if name.starts_with("__i") || name.ends_with("update") {
        *set.items() = result;
        return Ok(if name.ends_with("update") {
            Val::None
        } else {
            value.clone()
        });
    }
    Ok(new(result))
}

/// `sorted(items, key=key, reverse=reverse)`.
pub(crate) async fn sorted(
    items: Vec<Val>,
    key: Option<&Val>,
    is_reverse: bool,
    world: &World,
) -> Result<Vec<Val>> {
    let mut pairs = Vec::with_capacity(items.len());
    for item in items {
        let key = match key {
            Some(function) => {
                world
                    .call(function, "__call__", Args::new([item.clone()]))
                    .await?
            }
            None => item.clone(),
        };
        pairs.push((key, item));
    }
    // Equal things keep their order, also in the other direction.
    if is_reverse {
        pairs.reverse();
    }
    if pairs
        .iter()
        .zip(pairs.iter().skip(1))
        .all(|(a, b)| order(&a.0, &b.0).is_some())
    {
        pairs.sort_by(|a, b| order(&a.0, &b.0).unwrap_or(Ordering::Equal));
    } else {
        let mut sorted: Vec<(Val, Val)> = Vec::with_capacity(pairs.len());
        for pair in pairs {
            let mut place = sorted.len();
            while place > 0 && world.compare(&pair.0, &sorted[place - 1].0).await?.is_lt() {
                place -= 1;
            }
            sorted.insert(place, pair);
        }
        pairs = sorted;
    }
    if is_reverse {
        pairs.reverse();
    }
    Ok(pairs.into_iter().map(|(_, item)| item).collect())
}

fn number_method(value: &Val, name: &str, args: &Args) -> Result {
    let other = args.items.first().cloned().unwrap_or_default();
    match name {
        "__neg__" => {
            return Ok(value.int().map_or_else(
                || (-value.number().unwrap_or_default()).into(),
                |number| (-number).into(),
            ));
        }
        "__abs__" => {
            return Ok(value.int().map_or_else(
                || value.number().unwrap_or_default().abs().into(),
                |number| number.abs().into(),
            ));
        }
        "__int__" => return format::whole(value),
        "__float__" => return Ok(value.number().unwrap_or_default().into()),
        "bit_length" => {
            return Ok((128
                - value
                    .int()
                    .unwrap_or_default()
                    .unsigned_abs()
                    .leading_zeros())
            .into());
        }
        "is_integer" => {
            return Ok(value
                .number()
                .is_some_and(|number| number.fract() == 0.0)
                .into());
        }
        "to_bytes" => {
            let length = args
                .get(0, "length")
                .and_then(Val::int)
                .and_then(|length| usize::try_from(length).ok())
                .unwrap_or(1);
            let is_little = args
                .get(1, "byteorder")
                .is_some_and(|order| order.to_text() == "little");
            let mut bytes = value.int().unwrap_or_default().to_be_bytes()
                [16_usize.saturating_sub(length)..]
                .to_vec();
            if is_little {
                bytes.reverse();
            }
            return Ok(bytes.into());
        }
        _ => {}
    }
    arithmetic(value, name, &other)
}

/// `a + b` and so on, for numbers.
#[expect(clippy::cast_precision_loss, reason = "Python does it in the same way")]
fn arithmetic(value: &Val, name: &str, other: &Val) -> Result {
    let sign = match name {
        "__add__" => "+",
        "__sub__" => "-",
        "__mul__" => "*",
        "__truediv__" => "/",
        "__floordiv__" => "//",
        "__mod__" => "%",
        "__pow__" => "**",
        "__and__" => "&",
        "__or__" => "|",
        "__xor__" => "^",
        "__lshift__" => "<<",
        _ => ">>",
    };
    let bad = || {
        wrong(
            "TypeError",
            format!(
                "unsupported operand type(s) for {sign}: '{}' and '{}'",
                short(value),
                short(other)
            ),
        )
    };
    let zero = || wrong("ZeroDivisionError", "division by zero");
    let large = || wrong("OverflowError", "the number is too large");
    if let (Some(a), Some(b)) = (value.int(), other.int())
        && !(sign == "**" && b < 0)
    {
        let shift = u32::try_from(b).unwrap_or(u32::MAX);
        let number = match sign {
            "+" => a.checked_add(b),
            "-" => a.checked_sub(b),
            "*" => a.checked_mul(b),
            "/" | "//" | "%" if b == 0 => return Err(zero()),
            "/" => return Ok((a as f64 / b as f64).into()),
            "//" => Some(a.div_euclid(b) - i128::from(b < 0 && a.rem_euclid(b) != 0)),
            "%" => Some(((a % b) + b) % b),
            "**" => a.checked_pow(shift),
            "&" => Some(a & b),
            "|" => Some(a | b),
            "^" => Some(a ^ b),
            "<<" => a.checked_shl(shift),
            _ => Some(a.checked_shr(shift).unwrap_or(if a < 0 { -1 } else { 0 })),
        };
        let number = number.ok_or_else(large)?;
        let are_bools = matches!((value, other), (Val::Bool(_), Val::Bool(_)))
            && matches!(sign, "&" | "|" | "^");
        return Ok(if are_bools {
            (number != 0).into()
        } else {
            number.into()
        });
    }
    let (a, b) = (
        value.number().ok_or_else(bad)?,
        other.number().ok_or_else(bad)?,
    );
    Ok(match sign {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" | "//" | "%" if b == 0.0 => return Err(zero()),
        "/" => a / b,
        "//" => (a / b).floor(),
        "%" => b.mul_add(-(a / b).floor(), a),
        "**" => a.powf(b),
        _ => return Err(bad()),
    }
    .into())
}

fn texts(value: &Val) -> Vec<String> {
    match value {
        Val::Tuple(items) => items
            .iter()
            .filter_map(|item| item.text().map(str::to_owned))
            .collect(),
        other => other.text().map(str::to_owned).into_iter().collect(),
    }
}

fn title(text: &str) -> String {
    ferrmes_base::python::title(text)
}

#[expect(
    clippy::too_many_lines,
    reason = "there is one arm for each method, and each arm is short"
)]
async fn text_method(text: &Arc<str>, name: &str, args: Args, world: &World) -> Result {
    let first = || args.items.first().cloned().unwrap_or_default();
    let part = |place: usize| {
        args.items
            .get(place)
            .and_then(Val::text)
            .unwrap_or_default()
            .to_owned()
    };
    let letters = args.get(0, "chars").and_then(Val::text).map(str::to_owned);
    let is_out = |letter: char| {
        letters
            .as_deref()
            .map_or_else(|| is_space(letter), |letters| letters.contains(letter))
    };
    let every = |test: fn(char) -> bool| Val::from(!text.is_empty() && text.chars().all(test));
    let count_of = |place: usize| args.items.get(place).and_then(Val::int);
    Ok(match name {
        "strip" => text.trim_matches(is_out).into(),
        "lstrip" => text.trim_start_matches(is_out).into(),
        "rstrip" => text.trim_end_matches(is_out).into(),
        "lower" => text.to_lowercase().into(),
        "upper" => text.to_uppercase().into(),
        "casefold" => text.to_lowercase().replace('ß', "ss").into(),
        "title" => title(text).into(),
        "capitalize" => {
            let mut letters = text.chars();
            letters
                .next()
                .map_or_default(|first| {
                    first
                        .to_uppercase()
                        .chain(letters.as_str().to_lowercase().chars())
                        .collect::<String>()
                })
                .into()
        }
        "swapcase" => {
            let swap = |letter: char| -> String {
                if letter.is_uppercase() {
                    letter.to_lowercase().collect()
                } else {
                    letter.to_uppercase().collect()
                }
            };
            text.chars().map(swap).collect::<String>().into()
        }
        "startswith" => window(text, &args)
            .is_some_and(|(_, text)| {
                let mut starts = texts(&first()).into_iter();
                starts.any(|start| text.starts_with(start.as_str()))
            })
            .into(),
        "endswith" => window(text, &args)
            .is_some_and(|(_, text)| {
                let mut ends = texts(&first()).into_iter();
                ends.any(|end| text.ends_with(end.as_str()))
            })
            .into(),
        "removeprefix" => text.strip_prefix(part(0).as_str()).unwrap_or(text).into(),
        "removesuffix" => text.strip_suffix(part(0).as_str()).unwrap_or(text).into(),
        "replace" => {
            let count = args
                .get(2, "count")
                .and_then(Val::int)
                .and_then(|count| usize::try_from(count).ok());
            match count {
                Some(count) => text.replacen(part(0).as_str(), &part(1), count).into(),
                None => text.replace(part(0).as_str(), &part(1)).into(),
            }
        }
        "join" => {
            let items = world.items(&first()).await?;
            let mut parts = Vec::with_capacity(items.len());
            for (place, item) in items.iter().enumerate() {
                let plain = match item {
                    Val::Object(object) => object.key().filter(|key| key.text().is_some()),
                    other => Some(other.clone()),
                };
                let part = plain.as_ref().and_then(Val::text).map(str::to_owned);
                parts.push(part.ok_or_else(|| {
                    wrong(
                        "TypeError",
                        format!(
                            "sequence item {place}: expected str instance, {} found",
                            short(item)
                        ),
                    )
                })?);
            }
            parts.join(text).into()
        }
        "split" | "rsplit" => {
            let sign = args.get(0, "sep").and_then(Val::text).map(str::to_owned);
            let limit = args
                .get(1, "maxsplit")
                .and_then(Val::int)
                .and_then(|limit| usize::try_from(limit).ok());
            split(text, sign.as_deref(), limit, name == "rsplit")?
        }
        "splitlines" => {
            let keep = args.get(0, "keepends").is_some_and(Val::is_true);
            lines(text, keep).into_iter().collect()
        }
        "partition" | "rpartition" => {
            let sign = part(0);
            let cut = if name == "partition" {
                text.split_once(sign.as_str())
            } else {
                text.rsplit_once(sign.as_str())
            };
            match cut {
                Some((a, b)) => Val::tuple([a.into(), sign.into(), b.into()]),
                None if name == "partition" => {
                    Val::tuple([Val::Text(Arc::clone(text)), "".into(), "".into()])
                }
                None => Val::tuple(["".into(), "".into(), Val::Text(Arc::clone(text))]),
            }
        }
        "find" | "index" | "rfind" | "rindex" => {
            let sign = part(0);
            let found = window(text, &args).and_then(|(start, rest)| {
                let byte = if name.starts_with('r') {
                    rest.rfind(sign.as_str())
                } else {
                    rest.find(sign.as_str())
                };
                byte.map(|byte| start + rest[..byte].chars().count())
            });
            match found {
                Some(place) => place.into(),
                None if name.ends_with("index") => {
                    return Err(wrong("ValueError", "substring not found"));
                }
                None => (-1_i32).into(),
            }
        }
        "count" => window(text, &args)
            .map_or(0, |(_, text)| text.matches(part(0).as_str()).count())
            .into(),
        "encode" => {
            let (codec, errors) = coding(&args)?;
            codec.encode(text, &errors)?.into_owned().into()
        }
        "format" => format::fill(text, &args, None, world).await?.into(),
        "format_map" => {
            let table = first();
            format::fill(text, &args, Some(&table), world).await?.into()
        }
        "ljust" | "rjust" | "center" | "zfill" => {
            let width = count_of(0)
                .and_then(|width| usize::try_from(width).ok())
                .unwrap_or_default();
            let fill = if name == "zfill" {
                '0'
            } else {
                part(1).chars().next().unwrap_or(' ')
            };
            let align = match name {
                "ljust" => '<',
                "rjust" => '>',
                "center" => '^',
                _ => '=',
            };
            format::pad(text, fill, align, width).into()
        }
        "isdigit" | "isdecimal" | "isnumeric" => every(char::is_numeric),
        "isalpha" => every(char::is_alphabetic),
        "isalnum" => every(char::is_alphanumeric),
        "isspace" => every(is_space),
        "isascii" => text.is_ascii().into(),
        "isprintable" => text.chars().all(ferrmes_base::python::is_printable).into(),
        "isupper" => {
            (text.chars().any(char::is_uppercase) && !text.chars().any(char::is_lowercase)).into()
        }
        "islower" => {
            (text.chars().any(char::is_lowercase) && !text.chars().any(char::is_uppercase)).into()
        }
        "istitle" => (!text.is_empty() && title(text) == **text).into(),
        "isidentifier" => {
            let is_start = |letter: char| letter == '_' || letter.is_alphabetic();
            (text.starts_with(is_start)
                && text
                    .chars()
                    .all(|letter| is_start(letter) || letter.is_alphanumeric()))
            .into()
        }
        "expandtabs" => text.replace('\t', "        ").into(),
        "translate" => {
            let table = first();
            let mut result = String::new();
            for letter in text.chars() {
                let new = match &table {
                    Val::Dict(table) => table.items().get(&Key::from(u32::from(letter))).cloned(),
                    _ => None,
                };
                match new {
                    None => result.push(letter),
                    Some(Val::None) => {}
                    Some(new) => match new
                        .int()
                        .and_then(|code| u32::try_from(code).ok())
                        .and_then(char::from_u32)
                    {
                        Some(letter) => result.push(letter),
                        None => result.push_str(&new.to_text()),
                    },
                }
            }
            result.into()
        }
        "__contains__" => match first().text() {
            Some(part) => text.contains(part).into(),
            None => {
                return Err(wrong(
                    "TypeError",
                    format!(
                        "'in <string>' requires string as left operand, not {}",
                        short(&first())
                    ),
                ));
            }
        },
        "__add__" => match first().text() {
            Some(more) => format!("{text}{more}").into(),
            None => {
                return Err(wrong(
                    "TypeError",
                    format!(
                        "can only concatenate str (not \"{}\") to str",
                        short(&first())
                    ),
                ));
            }
        },
        "__mul__" => text
            .repeat(usize::try_from(whole(&first())?).unwrap_or_default())
            .into(),
        "__mod__" => percent(text, &first(), world).await?.into(),
        // "__getitem__"
        _ => {
            let all: Vec<Val> = text
                .chars()
                .map(|letter| letter.to_string().into())
                .collect();
            item(&all, &first(), "string", |items| {
                items.iter().map(Val::to_text).collect::<String>().into()
            })?
        }
    })
}

fn split(text: &str, sign: Option<&str>, limit: Option<usize>, is_from_end: bool) -> Result {
    let limit = limit.unwrap_or(usize::MAX - 1);
    let mut parts: Vec<String> = Vec::new();
    match sign {
        Some("") => return Err(wrong("ValueError", "empty separator")),
        Some(sign) if is_from_end => {
            parts.extend(text.rsplitn(limit + 1, sign).map(str::to_owned));
            parts.reverse();
        }
        Some(sign) => parts.extend(text.splitn(limit + 1, sign).map(str::to_owned)),
        None => {
            let mut rest = if is_from_end {
                text.trim_end_matches(is_space)
            } else {
                text.trim_start_matches(is_space)
            };
            while !rest.is_empty() {
                if parts.len() == limit {
                    parts.push(rest.to_owned());
                    break;
                }
                if is_from_end {
                    let start = rest
                        .char_indices()
                        .rev()
                        .find(|(_, letter)| is_space(*letter))
                        .map_or(0, |(byte, letter)| byte + letter.len_utf8());
                    parts.push(rest[start..].to_owned());
                    rest = rest[..start].trim_end_matches(is_space);
                } else {
                    let end = rest.find(is_space).unwrap_or(rest.len());
                    parts.push(rest[..end].to_owned());
                    rest = rest[end..].trim_start_matches(is_space);
                }
            }
            if is_from_end {
                parts.reverse();
            }
        }
    }
    Ok(parts.into_iter().collect())
}

/// `text.splitlines(keepends)`.
fn lines(text: &str, keep: bool) -> Vec<String> {
    let is_end = |letter: char| {
        matches!(
            letter,
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'
                ..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
    };
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some((byte, letter)) = rest.char_indices().find(|(_, letter)| is_end(*letter)) else {
            lines.push(rest.to_owned());
            break;
        };
        let end = if rest[byte..].starts_with("\r\n") {
            byte + 2
        } else {
            byte + letter.len_utf8()
        };
        lines.push(rest[..if keep { end } else { byte }].to_owned());
        rest = &rest[end..];
    }
    lines
}

/// `bytes.split(sep, maxsplit)`. Without a sign it cuts at spaces.
fn split_bytes(
    bytes: &[u8],
    sign: Option<&[u8]>,
    limit: Option<usize>,
    is_from_end: bool,
) -> Vec<Vec<u8>> {
    let count = limit.map_or(usize::MAX, |limit| limit.saturating_add(1));
    let mut parts: Vec<Vec<u8>> = match (sign, is_from_end) {
        (Some(sign), false) => bytes.splitn_str(count, sign).map(<[u8]>::to_vec).collect(),
        (Some(sign), true) => bytes.rsplitn_str(count, sign).map(<[u8]>::to_vec).collect(),
        (None, _) => {
            // The part that is left at the limit keeps its spaces at the other end.
            let mut rest = cut_ends(bytes, !is_from_end, is_from_end, is_byte_space);
            let mut parts = Vec::new();
            while !rest.is_empty() && parts.len() + 1 < count {
                let place = if is_from_end {
                    rest.rfind_byteset(SPACES)
                } else {
                    rest.find_byteset(SPACES)
                };
                let Some(place) = place else { break };
                let (start, end) = rest.split_at(place);
                if is_from_end {
                    parts.push(end[1..].to_vec());
                    rest = cut_ends(start, false, true, is_byte_space);
                } else {
                    parts.push(start.to_vec());
                    rest = cut_ends(end, true, false, is_byte_space);
                }
            }
            if !rest.is_empty() {
                parts.push(rest.to_vec());
            }
            parts
        }
    };
    if is_from_end {
        parts.reverse();
    }
    parts
}

const SPACES: &[u8] = b" \t\n\r\x0b\x0c";

fn is_byte_space(letter: char) -> bool {
    letter.is_ascii() && SPACES.contains(&(letter as u8))
}

/// The place of the part in `bytes[start:end]`.
/// The part of a text between the second and the third argument, as `text.find(sign, start, end)` takes it, and the
/// number of the letters before it. There is none when the start is behind the end of the text.
fn window<'a>(text: &'a str, args: &Args) -> Option<(usize, &'a str)> {
    let given = |at: usize| args.items.get(at).and_then(Val::int);
    if given(1).is_none() && given(2).is_none() {
        return Some((0, text));
    }
    let length = text.chars().count();
    let (start, end) = borders(length, given(1), given(2))?;
    let byte = |place| {
        let found = text.char_indices().nth(place);
        found.map_or(text.len(), |(byte, _)| byte)
    };
    Some((start, text.get(byte(start)..byte(end))?))
}

/// The same for bytes.
fn byte_window<'a>(bytes: &'a [u8], args: &Args) -> Option<(usize, &'a [u8])> {
    let given = |at: usize| args.items.get(at).and_then(Val::int);
    let (start, end) = borders(bytes.len(), given(1), given(2))?;
    Some((start, bytes.get(start..end)?))
}

fn borders(length: usize, start: Option<i128>, end: Option<i128>) -> Option<(usize, usize)> {
    let is_behind =
        start.is_some_and(|start| usize::try_from(start).is_ok_and(|start| start > length));
    let start = start.map_or(0, |start| border(length, start));
    let end = end.map_or(length, |end| border(length, end));
    (!is_behind && start <= end).then_some((start, end))
}

fn find_bytes(bytes: &[u8], args: &Args, is_from_end: bool) -> Option<usize> {
    let byte: [u8; 1];
    let first = args.items.first()?;
    let part = if let Some(number) = first.int() {
        byte = [u8::try_from(number).ok()?];
        &byte[..]
    } else {
        first.bytes()?
    };
    let (start, inside) = byte_window(bytes, args)?;
    let found = if is_from_end {
        inside.rfind(part)
    } else {
        inside.find(part)
    };
    found.map(|found| found + start)
}

async fn bytes_method(bytes: &Arc<[u8]>, name: &str, args: &Args, world: &World) -> Result {
    let first = args.items.first().cloned().unwrap_or_default();
    let part = first.bytes().unwrap_or_default();
    // `strip` without letters takes the spaces.
    let is_cut = |letter: char| match first.bytes() {
        Some(letters) => u8::try_from(letter).is_ok_and(|byte| letters.contains(&byte)),
        None => is_byte_space(letter),
    };
    let inside = byte_window(bytes, args).map(|(_, inside)| inside);
    let starts = |test: &dyn Fn(&[u8]) -> bool| match &first {
        Val::Tuple(items) => items.iter().filter_map(Val::bytes).any(test),
        _ => test(part),
    };
    Ok(match name {
        "decode" => {
            let (codec, errors) = coding(args)?;
            codec.decode(bytes, &errors)?.into()
        }
        "hex" => base16(bytes).into(),
        "startswith" => starts(&|part| inside.is_some_and(|bytes| bytes.starts_with(part))).into(),
        "endswith" => starts(&|part| inside.is_some_and(|bytes| bytes.ends_with(part))).into(),
        "find" | "index" | "rfind" | "rindex" => {
            match find_bytes(bytes, args, name.starts_with('r')) {
                Some(place) => place.into(),
                None if name.ends_with("index") => {
                    return Err(wrong("ValueError", "subsection not found"));
                }
                None => (-1_i32).into(),
            }
        }
        "count" => inside
            .map_or(0, |bytes| bytes.find_iter(part).count())
            .into(),
        "__contains__" => find_bytes(bytes, args, false).is_some().into(),
        "strip" => cut_ends(bytes, true, true, is_cut).to_vec().into(),
        "lstrip" => cut_ends(bytes, true, false, is_cut).to_vec().into(),
        "rstrip" => cut_ends(bytes, false, true, is_cut).to_vec().into(),
        "removeprefix" => bytes.strip_prefix(part).unwrap_or(bytes).to_vec().into(),
        "removesuffix" => bytes.strip_suffix(part).unwrap_or(bytes).to_vec().into(),
        "translate" => {
            let removed = args
                .get(1, "delete")
                .and_then(Val::bytes)
                .unwrap_or_default();
            let kept = bytes.iter().filter(|byte| !removed.contains(byte));
            let table = first.bytes();
            kept.map(|byte| {
                table
                    .and_then(|table| table.get(usize::from(*byte)))
                    .unwrap_or(byte)
            })
            .copied()
            .collect::<Vec<_>>()
            .into()
        }
        "lower" => bytes.to_ascii_lowercase().into(),
        "upper" => bytes.to_ascii_uppercase().into(),
        "ljust" => [bytes, &*missing_bytes(bytes, args)].concat().into(),
        "rjust" => [&*missing_bytes(bytes, args), bytes].concat().into(),
        "__add__" => [&**bytes, part].concat().into(),
        "__mul__" => {
            let count = usize::try_from(first.int().unwrap_or_default()).unwrap_or_default();
            bytes.repeat(count).into()
        }
        "join" => {
            let items = world.items(&first).await?;
            let parts: Vec<_> = items.iter().filter_map(Val::bytes).collect();
            parts.join(&**bytes).into()
        }
        "split" | "rsplit" => {
            let sign = args.get(0, "sep").and_then(Val::bytes);
            if sign.is_some_and(<[u8]>::is_empty) {
                return Err(wrong("ValueError", "empty separator"));
            }
            let limit = args.get(1, "maxsplit").and_then(Val::int);
            let limit = limit.and_then(|limit| usize::try_from(limit).ok());
            let parts = split_bytes(bytes, sign, limit, name == "rsplit");
            parts.into_iter().collect()
        }
        "splitlines" => {
            let keep = args.get(0, "keepends").is_some_and(Val::is_true);
            byte_lines(bytes, keep).into_iter().collect()
        }
        "partition" | "rpartition" => {
            let own = || Val::from(bytes.to_vec());
            let none = || Val::from(Vec::<u8>::new());
            match find_bytes(bytes, args, name == "rpartition") {
                Some(place) => Val::tuple([
                    bytes[..place].to_vec().into(),
                    first.clone(),
                    bytes[place + part.len()..].to_vec().into(),
                ]),
                None if name == "partition" => Val::tuple([own(), none(), none()]),
                None => Val::tuple([none(), none(), own()]),
            }
        }
        "replace" => {
            let new = args.items.get(1).and_then(Val::bytes).unwrap_or_default();
            let limit = args.items.get(2).and_then(Val::int);
            let limit = limit.and_then(|limit| usize::try_from(limit).ok());
            bytes
                .replacen(part, new, limit.unwrap_or(usize::MAX))
                .into()
        }
        // "__getitem__"
        _ => {
            let all: Vec<Val> = bytes.iter().map(|&byte| byte.into()).collect();
            item(&all, &first, "index", |items| {
                items
                    .iter()
                    .filter_map(|byte| u8::try_from(byte.int()?).ok())
                    .collect::<Vec<_>>()
                    .into()
            })?
        }
    })
}

/// What `bytes.ljust(width, fill)` adds.
fn missing_bytes(bytes: &[u8], args: &Args) -> Vec<u8> {
    let width = args.items.first().and_then(Val::int);
    let width = width.and_then(|width| usize::try_from(width).ok());
    let fill = args.items.get(1).and_then(Val::bytes).unwrap_or(b" ");
    fill.repeat(width.unwrap_or_default().saturating_sub(bytes.len()))
}

/// `bytes.strip()` and its two halves.
fn cut_ends(bytes: &[u8], at_start: bool, at_end: bool, is_cut: impl Fn(char) -> bool) -> &[u8] {
    // Each byte is one letter here, also when the bytes are no text.
    let is_cut = |byte: &u8| is_cut(char::from(*byte));
    let start = if at_start {
        bytes.iter().position(|byte| !is_cut(byte))
    } else {
        Some(0)
    };
    let end = if at_end {
        bytes
            .iter()
            .rposition(|byte| !is_cut(byte))
            .map(|end| end + 1)
    } else {
        Some(bytes.len())
    };
    let (start, end) = (start.unwrap_or(bytes.len()), end.unwrap_or_default());
    bytes.get(start..end).unwrap_or_default()
}

/// `bytes.splitlines(keepends)`.
fn byte_lines(bytes: &[u8], keep: bool) -> Vec<Vec<u8>> {
    let (mut lines, mut rest) = (Vec::new(), bytes);
    while !rest.is_empty() {
        let Some(place) = rest.find_byteset(b"\r\n") else {
            lines.push(rest.to_vec());
            break;
        };
        let end = place
            + if rest[place..].starts_with(b"\r\n") {
                2
            } else {
                1
            };
        lines.push(rest[..if keep { end } else { place }].to_vec());
        rest = &rest[end..];
    }
    lines
}

/// Work that somebody holds for a generator of values, such as `map`.
pub(crate) struct Lazy {
    kind: &'static str,
    function: Val,
    sources: Vec<Val>,
    count: std::sync::Mutex<i128>,
}

impl Lazy {
    /// `kind` is `map`, `filter`, `zip` or `enumerate`.
    pub(crate) async fn of(
        kind: &'static str,
        function: Val,
        sources: &[Val],
        start: i128,
        world: &World,
    ) -> Result {
        let mut all = Vec::with_capacity(sources.len());
        for source in sources {
            all.push(world.iterator(source).await?);
        }
        Ok(Val::object(Self {
            kind,
            function,
            sources: all,
            count: start.into(),
        }))
    }

    async fn next(&self, world: &World) -> Result<Option<Val>> {
        loop {
            let mut values = Vec::with_capacity(self.sources.len());
            for source in &self.sources {
                let Some(value) = world.next(source).await? else {
                    return Ok(None);
                };
                values.push(value);
            }
            if values.is_empty() {
                return Ok(None);
            }
            return Ok(Some(match self.kind {
                "zip" => Val::tuple(values),
                "enumerate" => {
                    let place = mem::replace(&mut *lock(&self.count), 0);
                    *lock(&self.count) = place + 1;
                    Val::tuple(std::iter::once(place.into()).chain(values))
                }
                "map" => {
                    world
                        .call(&self.function, "__call__", Args::new(values))
                        .await?
                }
                _ => {
                    let value = values.remove(0);
                    let is_in = if self.function.is_none() {
                        world.is_true(&value).await?
                    } else {
                        let answer = world
                            .call(&self.function, "__call__", Args::new([value.clone()]))
                            .await?;
                        world.is_true(&answer).await?
                    };
                    if !is_in {
                        continue;
                    }
                    value
                }
            }));
        }
    }
}

impl Object for Lazy {
    fn class(&self) -> &'static str {
        match self.kind {
            "map" => "builtins:map",
            "filter" => "builtins:filter",
            "zip" => "builtins:zip",
            _ => "builtins:enumerate",
        }
    }

    fn has(&self, name: &str) -> bool {
        ["__iter__", "__next__"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__iter__" => Ok(Val::Object(self)),
                "__next__" => self
                    .next(world)
                    .await?
                    .ok_or_else(|| Error::with_args("builtins:StopIteration", Vec::new())),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}
