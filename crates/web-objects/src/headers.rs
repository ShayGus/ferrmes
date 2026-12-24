//! Headers: a dictionary that does not look at large and small letters, and that can have a name several times.

use std::sync::{Arc, Mutex};

use ferrmes_objects::{Args, Dict, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::{
    HeaderMap,
    header::{HeaderName, HeaderValue},
};

use crate::common::lock;

/// The class of `request.query`.
pub(crate) const QUERY: &str = "multidict:MultiDictProxy";

pub(crate) struct Headers {
    class: &'static str,
    pairs: Mutex<Vec<(String, String)>>,
}

impl Headers {
    pub(crate) fn new(class: &'static str, pairs: Vec<(String, String)>) -> Self {
        Self {
            class,
            pairs: Mutex::new(pairs),
        }
    }

    pub(crate) fn of(class: &'static str, headers: &HeaderMap) -> Self {
        let pairs = headers.iter().map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        });
        Self::new(class, pairs.collect())
    }

    pub(crate) fn pairs(&self) -> Vec<(String, String)> {
        lock(&self.pairs).clone()
    }

    /// The parts of an address are no headers: `A` is not `a` there.
    fn is_same(&self, known: &str, name: &str) -> bool {
        if self.class == QUERY {
            known == name
        } else {
            known.eq_ignore_ascii_case(name)
        }
    }

    fn all(&self, name: &str) -> Vec<String> {
        let pairs = lock(&self.pairs);
        let same = pairs.iter().filter(|(known, _)| self.is_same(known, name));
        same.map(|(_, value)| value.clone()).collect()
    }

    /// `aiohttp` gives the first value of a name, and `httpx` gives all of them in one text.
    pub(crate) fn value(&self, name: &str) -> Option<String> {
        let all = self.all(name);
        if self.class.starts_with("httpx") {
            return (!all.is_empty()).then(|| all.join(", "));
        }
        all.into_iter().next()
    }

    /// Changes a header, or adds it.
    pub(crate) fn put(&self, name: &str, value: String) {
        let mut pairs = lock(&self.pairs);
        pairs.retain(|(known, _)| !known.eq_ignore_ascii_case(name));
        pairs.push((name.to_owned(), value));
    }

    pub(crate) fn put_if_new(&self, name: &str, value: &str) {
        if self.value(name).is_none() {
            self.put(name, value.to_owned());
        }
    }

    /// Puts them into an answer. A name with several values stays several headers.
    pub(crate) fn write_to(&self, headers: &mut HeaderMap) {
        let pairs = self.pairs();
        for (name, _) in &pairs {
            headers.remove(name);
        }
        for (name, value) in pairs {
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_bytes(value.as_bytes()),
            ) {
                headers.append(name, value);
            }
        }
    }

    /// Each name one time, with its value.
    fn items(&self) -> Vec<(String, String)> {
        if !self.class.starts_with("httpx") {
            return self.pairs();
        }
        let mut seen: Vec<(String, String)> = Vec::new();
        for (name, value) in self.pairs() {
            match seen
                .iter_mut()
                .find(|(known, _)| known.eq_ignore_ascii_case(&name))
            {
                Some((_, old)) => *old = format!("{old}, {value}"),
                None => seen.push((name, value)),
            }
        }
        seen
    }
}

fn pair((name, value): (String, String)) -> Val {
    Val::tuple([name.into(), value.into()])
}

impl Object for Headers {
    fn class(&self) -> &str {
        self.class
    }

    /// As `dict(headers)`.
    fn plain(&self) -> Option<Val> {
        let names = self.items().into_iter().map(|(name, _)| name);
        let content = Dict::default();
        for name in names {
            content.put(name.as_str(), self.value(&name).unwrap_or_default());
        }
        Some(Val::Dict(content.into()))
    }

    fn has(&self, name: &str) -> bool {
        [
            "get",
            "getall",
            "getone",
            "get_list",
            "items",
            "multi_items",
            "keys",
            "values",
            "copy",
            "update",
            "pop",
            "setdefault",
            "__getitem__",
            "__setitem__",
            "__delitem__",
            "__contains__",
            "__len__",
            "__iter__",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let key = || {
                args.items
                    .first()
                    .or_else(|| args.named("key"))
                    .map_or_default(Val::to_text)
            };
            let default = || args.items.get(1).or_else(|| args.named("default")).cloned();
            let missing = || Error::new("builtins:KeyError", key());
            Ok(match name {
                "get" => self
                    .value(&key())
                    .map(Val::from)
                    .or_else(default)
                    .unwrap_or_default(),
                "getone" => self
                    .value(&key())
                    .map(Val::from)
                    .or_else(default)
                    .ok_or_else(missing)?,
                "__getitem__" => self.value(&key()).ok_or_else(missing)?.into(),
                "getall" => match self.all(&key()) {
                    all if all.is_empty() => default().ok_or_else(missing)?,
                    all => all.into_iter().collect(),
                },
                "get_list" => self.all(&key()).into_iter().collect(),
                "items" => self.items().into_iter().map(pair).collect(),
                "multi_items" => self.pairs().into_iter().map(pair).collect(),
                "keys" | "__iter__" => self.items().into_iter().map(|(name, _)| name).collect(),
                "values" => self.items().into_iter().map(|(_, value)| value).collect(),
                "copy" => Val::object(Self::new(self.class, self.pairs())),
                "__contains__" => (!self.all(&key()).is_empty()).into(),
                "__len__" => self.items().len().into(),
                "__setitem__" => {
                    self.put(&key(), default().unwrap_or_default().to_text());
                    Val::None
                }
                "setdefault" => {
                    if let Some(old) = self.value(&key()) {
                        return Ok(old.into());
                    }
                    let value = default().unwrap_or_default();
                    self.put(&key(), value.to_text());
                    value
                }
                "update" => {
                    let more = args.items.first().map_or_default(crate::common::pairs);
                    let named = args
                        .named
                        .iter()
                        .map(|(name, value)| (name.clone(), value.to_text()));
                    for (name, value) in more.into_iter().chain(named) {
                        self.put(&name, value);
                    }
                    Val::None
                }
                "pop" | "__delitem__" => {
                    let old = self.value(&key());
                    lock(&self.pairs).retain(|(known, _)| !known.eq_ignore_ascii_case(&key()));
                    match (old, name) {
                        (Some(old), "pop") => old.into(),
                        (Some(_), _) => Val::None,
                        (None, _) => default().ok_or_else(missing)?,
                    }
                }
                _ => {
                    return Err(Error::new(
                        "builtins:AttributeError",
                        format!("'Headers' object has no attribute '{name}'"),
                    ));
                }
            })
        })
    }

    fn repr(&self) -> Option<String> {
        let shown = self.pairs().into_iter().map(|(name, value)| {
            // `httpx` hides these too.
            let is_secret = ["authorization", "proxy-authorization"]
                .contains(&name.to_ascii_lowercase().as_str());
            let value = if is_secret {
                "[secure]".to_owned()
            } else {
                value
            };
            format!("{}: {}", Val::from(name).repr(), Val::from(value).repr())
        });
        let shown: Vec<_> = shown.collect();
        let class = self.class.rsplit(':').next().unwrap_or_default();
        Some(format!("{class}({{{}}})", shown.join(", ")))
    }

    fn is_true(&self) -> bool {
        !lock(&self.pairs).is_empty()
    }
}
