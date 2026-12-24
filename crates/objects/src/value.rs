//! The values that a variable of Hermes can hold.

use std::{
    any::Any,
    fmt,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_base::python::{float_text, quoted, quoted_bytes};
use serde_json::{Map, Number, Value};

use crate::{Error, Key, Object, Table};

/// A value. A clone of a list, a dictionary, a set or an object is the same thing, as a second name for it in Python.
#[derive(Clone, Default)]
pub enum Val {
    #[default]
    None,
    Bool(bool),
    Int(i128),
    Float(f64),
    Text(Arc<str>),
    Bytes(Arc<[u8]>),
    Tuple(Arc<[Self]>),
    List(Arc<List>),
    Dict(Arc<Dict>),
    Set(Arc<Set>),
    Object(Arc<dyn Object>),
}

/// A list that everybody who has it can change.
#[derive(Default)]
pub struct List(Mutex<Vec<Val>>);

/// A dictionary that everybody who has it can change. It keeps the order of its keys.
#[derive(Default)]
pub struct Dict(Mutex<Table>);

/// A set. Hermes never changes a frozen one.
pub struct Set {
    items: Mutex<Table>,
    pub is_frozen: bool,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl List {
    /// The things in it. Nothing else can use the list while the guard lives, so never wait for something with it.
    pub fn items(&self) -> MutexGuard<'_, Vec<Val>> {
        lock(&self.0)
    }
}

impl Dict {
    pub fn items(&self) -> MutexGuard<'_, Table> {
        lock(&self.0)
    }

    pub fn get(&self, name: &str) -> Option<Val> {
        self.items().get(&Key::from(name)).cloned()
    }

    pub fn put(&self, key: impl Into<Val>, value: impl Into<Val>) {
        self.items().insert(Key::from(key), value.into());
    }
}

impl Set {
    pub fn new(items: Table, is_frozen: bool) -> Self {
        Self {
            items: Mutex::new(items),
            is_frozen,
        }
    }

    /// The things in it are the keys.
    pub fn items(&self) -> MutexGuard<'_, Table> {
        lock(&self.items)
    }
}

impl Val {
    /// A value of JSON that came from outside. Nothing in it has a special meaning.
    pub fn from_json(value: Value) -> Self {
        match value {
            Value::Null => Self::None,
            Value::Bool(value) => Self::Bool(value),
            Value::Number(number) => Self::from(&number),
            Value::String(text) => text.into(),
            Value::Array(items) => items.into_iter().map(Self::from_json).collect(),
            Value::Object(fields) => fields
                .into_iter()
                .map(|(name, value)| (name, Self::from_json(value)))
                .collect(),
        }
    }

    /// The same value as JSON. `None` means that JSON does not have it, for example an object or a number as a key.
    pub fn to_json(&self) -> Option<Value> {
        Some(match self {
            Self::None => Value::Null,
            Self::Bool(value) => (*value).into(),
            Self::Int(number) => i64::try_from(*number)
                .map(Number::from)
                .or_else(|_| u64::try_from(*number).map(Number::from))
                .ok()?
                .into(),
            Self::Float(number) => Number::from_f64(*number)?.into(),
            Self::Text(text) => (**text).into(),
            Self::Tuple(items) => items.iter().map(Self::to_json).collect::<Option<_>>()?,
            Self::List(list) => {
                let items = list.items().clone();
                items.iter().map(Self::to_json).collect::<Option<_>>()?
            }
            Self::Dict(dict) => {
                let fields = dict.items().clone();
                let fields = fields
                    .iter()
                    .map(|(name, value)| Some((name.text()?.to_owned(), value.to_json()?)));
                fields.collect::<Option<Map<_, _>>>()?.into()
            }
            Self::Bytes(_) | Self::Set(_) | Self::Object(_) => return None,
        })
    }

    pub fn object(object: impl Object) -> Self {
        Self::Object(Arc::new(object))
    }

    pub fn tuple(items: impl IntoIterator<Item = Self>) -> Self {
        Self::Tuple(items.into_iter().collect())
    }

    /// The module and the class, such as `builtins:str`.
    pub fn class(&self) -> &str {
        match self {
            Self::None => "types:NoneType",
            Self::Bool(_) => "builtins:bool",
            Self::Int(_) => "builtins:int",
            Self::Float(_) => "builtins:float",
            Self::Text(_) => "builtins:str",
            Self::Bytes(_) => "builtins:bytes",
            Self::Tuple(_) => "builtins:tuple",
            Self::List(_) => "builtins:list",
            Self::Dict(_) => "builtins:dict",
            Self::Set(set) if set.is_frozen => "builtins:frozenset",
            Self::Set(_) => "builtins:set",
            Self::Object(object) => object.class(),
        }
    }

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub const fn int(&self) -> Option<i128> {
        match self {
            Self::Int(number) => Some(*number),
            Self::Bool(value) => Some(*value as i128),
            _ => None,
        }
    }

    /// A number with or without a fraction, for example a time in seconds.
    #[expect(clippy::cast_precision_loss, reason = "Python does it in the same way")]
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Float(number) => Some(*number),
            _ => self.int().map(|number| number as f64),
        }
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// The object as the Rust type that made it.
    pub fn as_object<T: Object>(&self) -> Option<Arc<T>> {
        match self {
            Self::Object(object) => {
                let object: Arc<dyn Any + Send + Sync> = Arc::clone(object) as _;
                object.downcast().ok()
            }
            _ => None,
        }
    }
}

impl fmt::Debug for Val {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.repr())
    }
}

impl From<&Number> for Val {
    fn from(number: &Number) -> Self {
        let whole = number
            .as_i64()
            .map(i128::from)
            .or_else(|| number.as_u64().map(i128::from));
        whole.map_or_else(
            || Self::Float(number.as_f64().unwrap_or(f64::NAN)),
            Self::Int,
        )
    }
}

impl From<()> for Val {
    fn from((): ()) -> Self {
        Self::None
    }
}

impl From<bool> for Val {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

macro_rules! whole {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Val {
            fn from(number: $kind) -> Self {
                Self::Int(number.into())
            }
        })*
    };
}
whole!(u8, u16, u32, u64, i32, i64, i128);

impl From<usize> for Val {
    fn from(number: usize) -> Self {
        Self::Int(number as i128)
    }
}

impl From<f64> for Val {
    fn from(number: f64) -> Self {
        Self::Float(number)
    }
}

impl From<&str> for Val {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for Val {
    fn from(text: String) -> Self {
        Self::Text(text.into())
    }
}

impl From<Vec<u8>> for Val {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Bytes(bytes.into())
    }
}

impl<T: Into<Self>> From<Option<T>> for Val {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::None, Into::into)
    }
}

impl From<Error> for Val {
    fn from(error: Error) -> Self {
        Self::Object(error.0)
    }
}

impl<T: Into<Self>> FromIterator<T> for Val {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let items = items.into_iter().map(Into::into).collect();
        Self::List(Arc::new(List(Mutex::new(items))))
    }
}

impl<K: Into<Self>, V: Into<Self>> FromIterator<(K, V)> for Val {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> Self {
        let dict = Dict::default();
        for (key, value) in items {
            dict.put(key, value);
        }
        Self::Dict(Arc::new(dict))
    }
}

/// `==`, `hash`, `bool` and `str` of Python.
impl Val {
    pub fn is_equal(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            (Self::Tuple(a), Self::Tuple(b)) => same_items(a, b),
            (Self::List(a), Self::List(b)) => {
                Arc::ptr_eq(a, b) || {
                    let (a, b) = (a.items().clone(), b.items().clone());
                    same_items(&a, &b)
                }
            }
            (Self::Dict(a), Self::Dict(b)) => {
                Arc::ptr_eq(a, b) || {
                    let (a, b) = (a.items().clone(), b.items().clone());
                    a.len() == b.len()
                        && a.iter().all(|(key, value)| {
                            b.get(key).is_some_and(|other| value.is_equal(other))
                        })
                }
            }
            (Self::Set(a), Self::Set(b)) => {
                Arc::ptr_eq(a, b) || {
                    let (a, b) = (a.items().clone(), b.items().clone());
                    a.len() == b.len() && a.keys().all(|key| b.contains_key(key))
                }
            }
            (Self::Object(a), Self::Object(b)) => {
                Arc::ptr_eq(a, b)
                    || matches!((a.key(), b.key()), (Some(a), Some(b)) if a.is_equal(&b))
            }
            // A member of an enumeration of texts is equal to its text.
            (Self::Object(a), b) | (b, Self::Object(a)) => a.key().is_some_and(|a| a.is_equal(b)),
            _ => match (self.int(), other.int()) {
                (Some(a), Some(b)) => a == b,
                #[expect(clippy::float_cmp, reason = "`==` of Python does the same")]
                _ => matches!((self.number(), other.number()), (Some(a), Some(b)) if a == b),
            },
        }
    }

    pub(crate) fn add_to(&self, state: &mut impl Hasher) {
        match self {
            Self::Text(text) => text.hash(state),
            Self::Bytes(bytes) => bytes.hash(state),
            Self::Tuple(items) => items.iter().for_each(|item| item.add_to(state)),
            Self::Object(object) => match object.key() {
                Some(key) => key.add_to(state),
                None => Arc::as_ptr(object).cast::<()>().hash(state),
            },
            // A set can be a key, and the order of its things does not count.
            Self::Set(set) => set.items().len().hash(state),
            Self::None | Self::List(_) | Self::Dict(_) => 0.hash(state),
            Self::Bool(_) | Self::Int(_) | Self::Float(_) => {
                // Equal numbers of different types are the same key.
                self.number()
                    .map(|number| (number + 0.0).to_bits())
                    .hash(state);
            }
        }
    }

    pub fn is_true(&self) -> bool {
        match self {
            Self::None => false,
            Self::Bool(value) => *value,
            Self::Int(number) => *number != 0,
            Self::Float(number) => *number != 0.0,
            Self::Text(text) => !text.is_empty(),
            Self::Bytes(bytes) => !bytes.is_empty(),
            Self::Tuple(items) => !items.is_empty(),
            Self::List(list) => !list.items().is_empty(),
            Self::Dict(dict) => !dict.items().is_empty(),
            Self::Set(set) => !set.items().is_empty(),
            Self::Object(object) => object.is_true(),
        }
    }

    /// `str(value)`.
    pub fn to_text(&self) -> String {
        match self {
            Self::Text(text) => (**text).to_owned(),
            Self::Object(object) => object.text().unwrap_or_else(|| named(object)),
            other => other.repr(),
        }
    }

    /// `repr(value)`.
    pub fn repr(&self) -> String {
        let all = |items: &[Self]| items.iter().map(Self::repr).collect::<Vec<_>>().join(", ");
        match self {
            Self::None => "None".to_owned(),
            Self::Bool(true) => "True".to_owned(),
            Self::Bool(false) => "False".to_owned(),
            Self::Int(number) => number.to_string(),
            Self::Float(number) if number.is_finite() => float_text(*number),
            Self::Float(number) if number.is_nan() => "nan".to_owned(),
            Self::Float(number) => if *number > 0.0 { "inf" } else { "-inf" }.to_owned(),
            Self::Text(text) => quoted(text),
            Self::Bytes(bytes) => quoted_bytes(bytes),
            Self::Tuple(items) if items.len() == 1 => format!("({},)", items[0].repr()),
            Self::Tuple(items) => format!("({})", all(items)),
            Self::List(list) => {
                let items = list.items().clone();
                format!("[{}]", all(&items))
            }
            Self::Dict(dict) => {
                let items = dict.items().clone();
                let items = items
                    .iter()
                    .map(|(key, value)| format!("{}: {}", key.0.repr(), value.repr()));
                format!("{{{}}}", items.collect::<Vec<_>>().join(", "))
            }
            Self::Set(set) => {
                let items: Vec<_> = set.items().keys().map(|key| key.0.clone()).collect();
                match (items.is_empty(), set.is_frozen) {
                    (true, false) => "set()".to_owned(),
                    (true, true) => "frozenset()".to_owned(),
                    (false, false) => format!("{{{}}}", all(&items)),
                    (false, true) => format!("frozenset({{{}}})", all(&items)),
                }
            }
            Self::Object(object) => object.repr().unwrap_or_else(|| named(object)),
        }
    }
}

/// `repr` of bytes: the quote is `"` only when the bytes have a `'` and no `"`.
fn bytes_repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut text = format!("b{quote}");
    for byte in bytes {
        match char::from(*byte) {
            '\\' => text += "\\\\",
            letter if letter == quote => text.extend(['\\', letter]),
            '\t' => text += "\\t",
            '\n' => text += "\\n",
            '\r' => text += "\\r",
            letter @ ' '..='~' => text.push(letter),
            _ => text.extend(byte.escape_ascii().map(char::from)),
        }
    }
    text.push(quote);
    text
}

/// The text of an object whose class gives none.
fn named(object: &Arc<dyn Object>) -> String {
    let class = object.class().replace(':', ".");
    format!("<{class} object at {:p}>", Arc::as_ptr(object).cast::<()>())
}

fn same_items(a: &[Val], b: &[Val]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_equal(b))
}
