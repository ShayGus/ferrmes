//! What the libraries have in common.

use std::{
    io,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use encoding_rs::Encoding;
use ferrmes_base::python::is_space;
use ferrmes_net::{
    body::Body,
    error::{Library, WebError},
    proxy::{Proxies, Proxy},
};
use ferrmes_objects::{Args, Error, Result, Val, World};
use futures_util::stream;
use hyper::body::Bytes;
use serde_json::Value;

use crate::{errors::raised, headers::Headers, record::field};

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The async client gives its work, and the other one the result.
pub(crate) async fn answer(
    is_async: bool,
    world: &World,
    work: impl Future<Output = Result> + Send + 'static,
) -> Result {
    if is_async {
        Ok(world.later(work))
    } else {
        Box::pin(work).await
    }
}

/// A number of seconds. `None` is no limit.
pub(crate) fn seconds(value: &Val) -> Option<Duration> {
    Duration::try_from_secs_f64(value.number()?).ok()
}

/// A text, or an object that is an address or a path.
pub(crate) fn text_of(value: &Val) -> String {
    value.to_text()
}

/// The argument with this name, if the caller gave it. `None` of Python counts too.
pub(crate) fn given<'a>(args: &'a Args, name: &str) -> Option<&'a Val> {
    args.named
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| value)
}

/// Pairs of texts from a dictionary, a list of pairs, or the headers of a request. A list as a value is several pairs.
pub(crate) fn pairs(value: &Val) -> Vec<(String, String)> {
    let several = |name: &Val, value: &Val| -> Vec<(String, String)> {
        let name = plain_text(name);
        match value {
            Val::List(list) => list
                .items()
                .iter()
                .map(|value| (name.clone(), plain_text(value)))
                .collect(),
            Val::Tuple(items) => items
                .iter()
                .map(|value| (name.clone(), plain_text(value)))
                .collect(),
            value => vec![(name, plain_text(value))],
        }
    };
    let of_list = |items: &[Val]| {
        let pair = |item: &Val| match item {
            Val::Tuple(pair) => Some((pair.first()?.clone(), pair.get(1)?.clone())),
            Val::List(pair) => {
                let pair = pair.items();
                Some((pair.first()?.clone(), pair.get(1)?.clone()))
            }
            _ => None,
        };
        items
            .iter()
            .filter_map(pair)
            .flat_map(|(name, value)| several(&name, &value))
            .collect()
    };
    match value {
        Val::Dict(dict) => dict
            .items()
            .iter()
            .flat_map(|(name, value)| several(&name.0, value))
            .collect(),
        Val::List(list) => of_list(&list.items()),
        Val::Tuple(items) => of_list(items),
        value => value
            .as_object::<Headers>()
            .map_or_default(|headers| headers.pairs()),
    }
}

/// `str` of a value of a form or of an address: `true` and an empty text, as `httpx` writes them.
fn plain_text(value: &Val) -> String {
    match value {
        Val::Bool(value) => value.to_string(),
        Val::None => String::new(),
        Val::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        value => value.to_text(),
    }
}

pub(crate) fn as_pairs(pairs: &[(String, String)]) -> impl Iterator<Item = (&str, &str)> {
    pairs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
}

/// JSON of a value that Hermes made.
pub(crate) fn to_json(value: &Val) -> Result<Value> {
    value.to_json().ok_or_else(|| {
        let text = format!("{} is not JSON serializable", value.repr());
        Error::new("builtins:TypeError", text)
    })
}

/// `json.loads` for an answer from outside.
pub(crate) fn from_json(text: &str) -> Result {
    let error = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(value) => return Ok(Val::from_json(value)),
        Err(error) => error,
    };
    let start: String = text
        .chars()
        .take_while(|letter| is_space(*letter))
        .collect();
    let is_no_value = |rest: &str| {
        !rest.starts_with(['{', '[', '"', '-', 't', 'f', 'n'])
            && !rest.starts_with(|letter: char| letter.is_ascii_digit())
    };
    let (line, column, place) = if is_no_value(&text[start.len()..]) {
        let line = start.matches('\n').count() + 1;
        let column = start
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .chars()
            .count()
            + 1;
        (line, column, start.chars().count())
    } else {
        let before: usize = text
            .split_inclusive('\n')
            .take(error.line().saturating_sub(1))
            .map(|line| line.chars().count())
            .sum();
        (
            error.line(),
            error.column(),
            (before + error.column()).saturating_sub(1),
        )
    };
    let why = "Expecting value";
    let error = Error::new(
        "json.decoder:JSONDecodeError",
        format!("{why}: line {line} column {column} (char {place})"),
    );
    Err(error
        .with("msg", why)
        .with("doc", text)
        .with("pos", place)
        .with("lineno", line)
        .with("colno", column))
}

/// `proxy=` of a request or of a client. `None` means that the caller gave none.
pub(crate) fn proxy_of(library: Library, value: Option<&Val>) -> Result<Option<Proxies>> {
    let Some(value) = value.filter(|value| !value.is_none()) else {
        return Ok(None);
    };
    let url = match field(value, "url") {
        Val::None => text_of(value),
        url => text_of(&url),
    };
    let proxy = Proxy::parse(library, &url).map_err(|error| raised(&error, library, &url))?;
    Ok(Some(Proxies::Of(proxy)))
}

/// All bytes of a value that a request sends: bytes, a text, or an open file.
pub(crate) async fn bytes_of(world: &World, value: &Val) -> Result<Bytes> {
    let value = match value {
        Val::Object(object) if object.has("read") => {
            let read = world.call(value, "read", Args::default()).await?;
            world.wait(read).await?
        }
        value => value.clone(),
    };
    match &value {
        Val::Bytes(bytes) => Ok(Bytes::copy_from_slice(bytes)),
        Val::Text(text) => Ok(Bytes::copy_from_slice(text.as_bytes())),
        Val::None => Ok(Bytes::new()),
        value => Err(Error::new(
            "builtins:TypeError",
            format!("a request cannot send {}", value.repr()),
        )),
    }
}

/// The body for bytes, a text, a file, or something that gives its pieces one after the other.
pub(crate) async fn body_of(world: &World, value: &Val) -> Result<Body> {
    let Val::Object(object) = value else {
        return Ok(Body::Bytes(bytes_of(world, value).await?));
    };
    if !object.has("__aiter__") {
        return Ok(Body::Bytes(bytes_of(world, value).await?));
    }
    let pieces = world.call(value, "__aiter__", Args::default()).await?;
    let world = world.clone();
    let next = move |pieces: Val| {
        let world = world.clone();
        async move {
            let piece = async {
                let piece = world.call(&pieces, "__anext__", Args::default()).await?;
                bytes_of(&world, &world.wait(piece).await?).await
            };
            match piece.await {
                Ok(piece) => Ok(Some((piece, pieces))),
                Err(error) if error.class() == "builtins:StopAsyncIteration" => Ok(None),
                Err(error) => Err(io::Error::other(error)),
            }
        }
    };
    Ok(Body::stream(stream::try_unfold(pieces, next)))
}

/// The text of an answer. `None` for the errors means that a wrong byte raises an error.
pub(crate) fn decoded(bytes: &[u8], name: &str, replaces: bool) -> Result<String> {
    let name = name
        .trim()
        .trim_matches(['"', '\''])
        .to_ascii_lowercase()
        .replace('_', "-");
    if matches!(
        name.as_str(),
        "latin-1" | "latin1" | "iso-8859-1" | "iso8859-1"
    ) {
        return Ok(bytes.iter().map(|byte| char::from(*byte)).collect());
    }
    let encoding = Encoding::for_label(name.as_bytes())
        .ok_or_else(|| Error::new("builtins:LookupError", format!("unknown encoding: {name}")))?;
    let (text, has_errors) = encoding.decode_without_bom_handling(bytes);
    if !has_errors || replaces {
        return Ok(text.into_owned());
    }
    let place = std::str::from_utf8(bytes)
        .err()
        .map_or(0, |error| error.valid_up_to());
    let wrong = bytes.get(place).copied().unwrap_or_default();
    let is_start = matches!(wrong, 0xC2..=0xF4);
    let why = match (is_start, bytes.len() - place) {
        (true, 1) => "unexpected end of data",
        (true, _) => "invalid continuation byte",
        (false, _) => "invalid start byte",
    };
    let text = format!("'{name}' codec can't decode byte 0x{wrong:02x} in position {place}: {why}");
    Err(Error::new("builtins:UnicodeDecodeError", text))
}

/// Whether Python knows this encoding.
pub(crate) fn is_encoding(name: &str) -> bool {
    decoded(b"", name, true).is_ok()
}

/// `text/html; charset=utf-8` in its parts: the type in small letters, and the charset.
pub(crate) fn content_type(header: Option<&str>) -> (String, Option<String>) {
    let mut parts = header.unwrap_or_default().split(';').map(str::trim);
    let kind = parts.next().unwrap_or_default().to_ascii_lowercase();
    let charset = parts.find_map(|part| {
        let (name, value) = part.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| value.trim().trim_matches(['"', '\'']).to_owned())
    });
    (kind, charset.filter(|name| !name.is_empty()))
}

pub(crate) fn raise(class: &str, text: &str) -> Error {
    Error::new(class, text)
}

/// The error for a method or a field that is not there.
pub(crate) fn no_field(class: &str, name: &str) -> Error {
    let class = class.rsplit([':', '.']).next().unwrap_or(class);
    Error::new(
        "builtins:AttributeError",
        format!("'{class}' object has no attribute '{name}'"),
    )
}

/// An error of the network as the one of this library.
pub(crate) fn lost(error: &WebError, library: Library, url: &str) -> Error {
    raised(error, library, url)
}

/// `self` for `__enter__` and `__aenter__`.
pub(crate) fn itself(object: &Arc<impl ferrmes_objects::Object>) -> Val {
    Val::Object(Arc::clone(object) as Arc<dyn ferrmes_objects::Object>)
}
