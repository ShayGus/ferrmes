//! Which function answers which address.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use matchit::InsertError;

use super::{refused, request::Request};
use crate::common::{lock, no_field, raise};

/// `app.router`. Each method has its own table, and `*` is the one for all methods.
#[derive(Default)]
pub(super) struct Router(Mutex<BTreeMap<String, matchit::Router<Route>>>);

#[derive(Clone)]
struct Route {
    handler: Val,
    /// The names of the changing parts, in their order.
    names: Arc<[String]>,
}

/// The function for a request, and the changing parts of its address.
pub(super) type Found = (Val, Vec<(String, String)>);

impl Router {
    fn add(&self, method: &str, path: &str, handler: &Val) -> Result<()> {
        if !path.is_empty() && !path.starts_with('/') {
            let text = "path should be started with / or be empty";
            return Err(raise("builtins:ValueError", text));
        }
        let (paths, names) = pattern(path)?;
        let names = Arc::from(names);
        let mut methods = lock(&self.0);
        let table = methods.entry(method.to_ascii_uppercase()).or_default();
        for path in paths {
            let (handler, names) = (handler.clone(), Arc::clone(&names));
            let added = table.insert(path, Route { handler, names });
            added.map_err(|error| match error {
                InsertError::Conflict { .. } => {
                    let text = format!(
                        "Added route will never be executed, method {method} is already registered"
                    );
                    raise("builtins:RuntimeError", &text)
                }
                error => raise("builtins:ValueError", &error.to_string()),
            })?;
        }
        Ok(())
    }

    /// The error is the answer 404 or 405.
    pub(super) fn find(&self, request: &Request) -> Result<Found> {
        let path = request.target.safe_path();
        let methods = lock(&self.0);
        let mut tables = [request.method.as_str(), "*"]
            .into_iter()
            .filter_map(|method| methods.get(method)?.at(&path).ok());
        if let Some(found) = tables.next() {
            let part = |(name, (_, part)): (&String, (&str, &str))| {
                // These two are still quoted, see `Target::safe_path`.
                let part = part.replace("%2F", "/").replace("%25", "%");
                (name.clone(), part)
            };
            // A tail that is empty has a name and no part.
            let parts = found.params.iter().chain([("", "")]);
            let parts = found.value.names.iter().zip(parts).map(part).collect();
            return Ok((found.value.handler.clone(), parts));
        }
        let allowed: Vec<_> = methods
            .iter()
            .filter(|(_, table)| table.at(&path).is_ok())
            .map(|(method, _)| method.as_str())
            .collect();
        if allowed.is_empty() {
            return Err(refused(404, &Args::default()));
        }
        let allowed: Val = [("Allow", allowed.join(","))].into_iter().collect();
        Err(refused(405, &Args::default().with("headers", allowed)))
    }
}

/// `/p/{profile}/{tail:.*}` for `matchit`, and the names in it. There the names of two addresses must not differ, so
/// each name is only its place. A tail can be empty, which is a second address.
fn pattern(path: &str) -> Result<(Vec<String>, Vec<String>)> {
    let (mut out, mut names, mut rest) = (String::new(), Vec::new(), path);
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let bad = || raise("builtins:ValueError", &format!("Invalid path '{path}'"));
        let (part, after) = after.split_once('}').ok_or_else(bad)?;
        let place = names.len();
        match part.split_once(':') {
            None => {
                names.push(part.to_owned());
                out = format!("{out}{{{place}}}");
            }
            Some((name, ".*")) if after.is_empty() => {
                names.push(name.to_owned());
                return Ok((vec![format!("{out}{{*{place}}}"), out], names));
            }
            // Hermes has no other rule for a part.
            Some(_) => return Err(bad()),
        }
        rest = after;
    }
    out.push_str(rest);
    Ok((vec![out], names))
}

impl Object for Router {
    fn class(&self) -> &'static str {
        "aiohttp.web_urldispatcher:UrlDispatcher"
    }

    fn has(&self, name: &str) -> bool {
        name == "resolve" || method_of(name).is_some()
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "resolve" {
                let request = args.need(0, "request")?;
                let found = request.as_object::<Request>().map(|ask| self.find(&ask));
                let found = found.ok_or_else(|| raise("builtins:TypeError", "no Request"))?;
                return Ok(world.later(async move { Ok(Val::object(Match(found.err()))) }));
            }
            if name == "add_route" {
                let (method, path) = (args.text(0, "method")?, args.text(1, "path")?);
                self.add(method, path, args.need(2, "handler")?)?;
                return Ok(Val::None);
            }
            let method = method_of(name).ok_or_else(|| no_field(self.class(), name))?;
            let (path, handler) = (args.text(0, "path")?, args.need(1, "handler")?);
            self.add(method, path, handler)?;
            if method == "GET" {
                self.add("HEAD", path, handler)?;
            }
            Ok(Val::None)
        })
    }
}

fn method_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "add_route" => "*",
        "add_get" => "GET",
        "add_post" => "POST",
        "add_put" => "PUT",
        "add_patch" => "PATCH",
        "add_delete" => "DELETE",
        _ => return None,
    })
}

/// What `router.resolve` gives. The error is the answer when no function fits.
struct Match(Option<Error>);

impl Object for Match {
    fn class(&self) -> &'static str {
        match self.0 {
            Some(_) => "aiohttp.web_urldispatcher:MatchInfoError",
            None => "aiohttp.web_urldispatcher:UrlMappingMatchInfo",
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "http_exception").then(|| self.0.clone().map_or_default(Val::from))
    }
}
