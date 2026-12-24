//! `urllib.request.Request`

use std::sync::{Arc, Mutex};

use ferrmes_objects::{Args, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::body::Bytes;

use super::place::scheme_of;
use crate::common::{lock, no_field, pairs, raise, text_of};

/// `urllib.request.Request`
pub(super) struct Request {
    pub(super) url: String,
    method: Option<String>,
    pub(super) data: Mutex<Option<Bytes>>,
    /// The names have one large letter, as `Content-type`.
    pub(super) headers: Mutex<Vec<(String, String)>>,
}

/// `X-Api-Key` as `X-api-key`.
pub(super) fn capital(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters
        .next()
        .map_or_default(|first| first.to_uppercase().to_string());
    first + &letters.as_str().to_lowercase()
}

impl Request {
    pub(super) fn new(args: &Args) -> Result<Self> {
        let url = args.text(0, "url")?.trim();
        let url = url
            .strip_prefix("<")
            .and_then(|url| url.strip_suffix(">"))
            .unwrap_or(url);
        let url = url.strip_prefix("URL:").unwrap_or(url).trim();
        if scheme_of(url).is_none() {
            let text = format!("unknown url type: {}", Val::from(url).repr());
            return Err(raise("builtins:ValueError", &text));
        }
        let headers = args.get(2, "headers").map_or_default(pairs);
        let headers = headers
            .into_iter()
            .map(|(name, value)| (capital(&name), value));
        Ok(Self {
            url: url.to_owned(),
            method: args.get(5, "method").map(text_of),
            data: Mutex::new(args.get(1, "data").map(bytes_of).transpose()?),
            headers: Mutex::new(headers.collect()),
        })
    }

    pub(super) fn make(args: &Args) -> Result {
        Ok(Val::object(Self::new(args)?))
    }

    pub(super) fn method(&self) -> String {
        let has_data = lock(&self.data).is_some();
        let usual = if has_data { "POST" } else { "GET" };
        self.method.clone().unwrap_or_else(|| usual.to_owned())
    }

    fn header(&self, name: &str) -> Option<String> {
        let headers = lock(&self.headers);
        let mut same = headers.iter().filter(|(known, _)| known == name);
        same.next_back().map(|(_, value)| value.clone())
    }
}

pub(super) fn bytes_of(value: &Val) -> Result<Bytes> {
    match value {
        Val::Bytes(bytes) => Ok(Bytes::copy_from_slice(bytes)),
        _ => Err(raise(
            "builtins:TypeError",
            "POST data should be bytes, an iterable of bytes, or a file object. It cannot be of type str.",
        )),
    }
}

impl Object for Request {
    fn class(&self) -> &'static str {
        "urllib.request:Request"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let host = || {
            let (_, rest) = self.url.split_once("//")?;
            rest.split(['/', '?', '#']).next()
        };
        let selector = || {
            let (_, rest) = self.url.split_once("//")?;
            let path = &rest[rest.find(['/', '?', '#'])?..];
            path.split('#').next().filter(|path| !path.is_empty())
        };
        Some(match name {
            "selector" => selector().unwrap_or("/").into(),
            "full_url" => self.url.as_str().into(),
            "data" => lock(&self.data).as_ref().map(|data| data.to_vec()).into(),
            "method" => self.method.clone()?.into(),
            "headers" => lock(&self.headers).iter().cloned().collect(),
            "type" => scheme_of(&self.url).into(),
            "host" => host().map(str::to_owned).into(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name != "data" {
            return false;
        }
        *lock(&self.data) = bytes_of(&value).ok();
        true
    }

    fn has(&self, name: &str) -> bool {
        [
            "get_method",
            "add_header",
            "get_header",
            "has_header",
            "remove_header",
            "header_items",
            "get_full_url",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let key = || {
                args.get(0, "key")
                    .or_else(|| args.named("header_name"))
                    .map(text_of)
            };
            Ok(match name {
                "get_method" => self.method().into(),
                "get_full_url" => self.url.as_str().into(),
                "header_items" => {
                    let headers = lock(&self.headers).clone();
                    let pair =
                        |(name, value): (String, String)| Val::tuple([name.into(), value.into()]);
                    headers.into_iter().map(pair).collect()
                }
                "add_header" => {
                    let name = capital(&key().unwrap_or_default());
                    let value = text_of(args.need(1, "val")?);
                    let mut headers = lock(&self.headers);
                    match headers.iter_mut().find(|(known, _)| *known == name) {
                        Some((_, old)) => *old = value,
                        None => headers.push((name, value)),
                    }
                    Val::None
                }
                "remove_header" => {
                    let name = key().unwrap_or_default();
                    lock(&self.headers).retain(|(known, _)| *known != name);
                    Val::None
                }
                "has_header" => self.header(&key().unwrap_or_default()).is_some().into(),
                "get_header" => match self.header(&key().unwrap_or_default()) {
                    Some(value) => value.into(),
                    None => args.get(1, "default").cloned().unwrap_or_default(),
                },
                _ => return Err(no_field(self.class(), name)),
            })
        })
    }
}
