//! The arguments of a function as Rust types.

use std::{
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_objects::{Args, Object, Path, Result, Val};

use crate::errors::{type_error, value_error};

pub(crate) trait Arguments {
    /// The argument that has this place or this name, also when it is `None`.
    fn given(&self, place: usize, name: &str) -> Option<&Val>;

    /// The object that a method belongs to.
    fn me<T: Object>(&self) -> Result<Arc<T>>;

    fn flag(&self, place: usize, name: &str, default: bool) -> bool {
        self.given(place, name).map_or(default, Val::is_true)
    }

    /// A whole number. `None` and a missing one are the same.
    fn whole(&self, place: usize, name: &str) -> Result<Option<i64>> {
        let Some(value) = self.given(place, name).filter(|value| !value.is_none()) else {
            return Ok(None);
        };
        let number = int_of(value).ok_or_else(|| {
            let class = class_name(value);
            type_error(format!(
                "'{class}' object cannot be interpreted as an integer"
            ))
        })?;
        let number = i64::try_from(number);
        number.map(Some).map_err(|_| {
            ferrmes_objects::Error::new(
                "builtins:OverflowError",
                "Python int too large to convert to C long",
            )
        })
    }

    /// A number of seconds and the like.
    fn float(&self, place: usize, name: &str) -> Result<Option<f64>> {
        let Some(value) = self.given(place, name).filter(|value| !value.is_none()) else {
            return Ok(None);
        };
        let number = number_of(value);
        number
            .map(Some)
            .ok_or_else(|| type_error(format!("must be real number, not {}", class_name(value))))
    }

    fn need_whole(&self, place: usize, name: &str) -> Result<i64> {
        self.whole(place, name)?.ok_or_else(|| missing(name))
    }

    fn need_float(&self, place: usize, name: &str) -> Result<f64> {
        self.float(place, name)?.ok_or_else(|| missing(name))
    }

    /// A path: a text, bytes, or a `Path`.
    fn path(&self, place: usize, name: &str) -> Result<PathBuf> {
        path_of(self.given(place, name).ok_or_else(|| missing(name))?)
    }

    fn maybe_path(&self, place: usize, name: &str) -> Result<Option<PathBuf>> {
        let value = self.given(place, name).filter(|value| !value.is_none());
        value.map(path_of).transpose()
    }

    /// A text that can be missing.
    fn maybe_text(&self, place: usize, name: &str) -> Option<String> {
        self.given(place, name).and_then(text_of)
    }
}

impl Arguments for Args {
    fn given(&self, place: usize, name: &str) -> Option<&Val> {
        let named = self.named.iter().find(|(known, _)| known == name);
        self.items.get(place).or(named.map(|(_, value)| value))
    }

    fn me<T: Object>(&self) -> Result<Arc<T>> {
        let own = self.items.first();
        let content = || own.and_then(Val::content)?.as_object();
        own.and_then(Val::as_object)
            .or_else(content)
            .ok_or_else(|| {
                let given = self.items.first().map_or("nothing", class_name);
                type_error(format!("this method is not for '{given}' objects"))
            })
    }
}

fn missing(name: &str) -> ferrmes_objects::Error {
    type_error(format!("missing a required argument: '{name}'"))
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A whole number, also a member of an enumeration of numbers such as `signal.SIGTERM`.
pub(crate) fn int_of(value: &Val) -> Option<i128> {
    match value {
        Val::Object(object) => object.key()?.int(),
        value => value.int(),
    }
}

pub(crate) fn number_of(value: &Val) -> Option<f64> {
    match value {
        Val::Object(object) => object.key()?.number(),
        value => value.number(),
    }
}

/// A text, also a member of an enumeration of texts.
pub(crate) fn text_of(value: &Val) -> Option<String> {
    match value {
        Val::Object(object) => object.key()?.text().map(str::to_owned),
        value => value.text().map(str::to_owned),
    }
}

/// `os.fspath(value)`.
pub(crate) fn path_of(value: &Val) -> Result<PathBuf> {
    if let Some(path) = Path::get(value) {
        return Ok(path);
    }
    if let Some(entry) = value.as_object::<crate::os::Entry>() {
        return Ok(entry.path.clone());
    }
    let bytes = match value {
        Val::Bytes(bytes) => Some(bytes.to_vec()),
        value => text_of(value).map(String::into_bytes),
    };
    let bytes = bytes.ok_or_else(|| {
        let class = class_name(value);
        type_error(format!(
            "expected str, bytes or os.PathLike object, not {class}"
        ))
    })?;
    if bytes.contains(&0) {
        return Err(value_error("embedded null byte"));
    }
    Ok(OsStr::from_bytes(&bytes).into())
}

/// `type(value).__name__`.
pub(crate) fn class_name(value: &Val) -> &str {
    match value {
        Val::None => "NoneType",
        Val::Bool(_) => "bool",
        Val::Int(_) => "int",
        Val::Float(_) => "float",
        Val::Text(_) => "str",
        Val::Bytes(_) => "bytes",
        Val::Tuple(_) => "tuple",
        Val::List(_) => "list",
        Val::Dict(_) => "dict",
        Val::Set(set) if set.is_frozen => "frozenset",
        Val::Set(_) => "set",
        Val::Object(object) => {
            let class = object.class();
            class.rsplit([':', '.']).next().unwrap_or(class)
        }
    }
}
