//! `aiohttp.web`, the server part of `aiohttp`, on [`ferrmes_net::server`].

mod answer;
mod app;
mod request;
mod router;
#[cfg(test)]
mod tests;

use ferrmes_net::server;
use ferrmes_objects::{Args, Error, Names, Native, Object, Val};

use crate::{
    common::{given, pairs, raise, text_of},
    headers::Headers,
};

pub(crate) const NAMES: Names = &[
    (
        "aiohttp.web_app:Application",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(app::application(&args)) }),
        },
    ),
    // Only the parent of `AppRunner`.
    (
        "aiohttp.web_runner:BaseRunner",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Err(raise("builtins:TypeError", "abstract class")) }),
        },
    ),
    (
        "aiohttp.web_runner:AppRunner",
        Native::Class {
            bases: &["aiohttp.web_runner:BaseRunner"],
            make: |args, world| Box::pin(async move { app::runner(&args, world) }),
        },
    ),
    (
        "aiohttp.web_runner:TCPSite",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { app::site(&args) }),
        },
    ),
    // Hermes marks each of its functions between the server and a handler with it.
    (
        "aiohttp.web_middlewares:middleware",
        Native::Function(|args, _| {
            Box::pin(async move { Ok(args.get(0, "f").cloned().unwrap_or_default()) })
        }),
    ),
    (
        "aiohttp.helpers:RequestKey",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(
                    async move { Ok(Val::object(RequestKey(args.text(0, "name")?.to_owned()))) },
                )
            },
        },
    ),
    (
        "aiohttp.web_request:Request",
        Native::Class {
            bases: &[],
            make: |_, _| {
                Box::pin(async {
                    let text = "only aiohttp makes a Request";
                    Err(Error::new("builtins:TypeError", text))
                })
            },
        },
    ),
    (
        "aiohttp.web_response:StreamResponse",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { answer::stream(&args) }),
        },
    ),
    (
        "aiohttp.web_response:Response",
        Native::Class {
            bases: &["aiohttp.web_response:StreamResponse"],
            make: |args, _| Box::pin(async move { answer::whole(&args) }),
        },
    ),
    (
        "aiohttp.web_fileresponse:FileResponse",
        Native::Class {
            bases: &["aiohttp.web_response:StreamResponse"],
            make: |args, _| Box::pin(async move { answer::file(&args) }),
        },
    ),
    (
        "aiohttp.web_response:json_response",
        Native::Function(|args, world| Box::pin(answer::json(args, world))),
    ),
    (
        "aiohttp.web_exceptions:HTTPException",
        Native::Error(&["aiohttp.web_response:Response", "builtins:Exception"]),
    ),
    (
        "aiohttp.web_exceptions:HTTPError",
        Native::Error(&["aiohttp.web_exceptions:HTTPException"]),
    ),
    (
        "aiohttp.web_exceptions:HTTPClientError",
        Native::Error(&["aiohttp.web_exceptions:HTTPError"]),
    ),
    (
        "aiohttp.web_exceptions:HTTPServerError",
        Native::Error(&["aiohttp.web_exceptions:HTTPError"]),
    ),
    (
        "aiohttp.web_exceptions:HTTPNotFound",
        Native::Class {
            bases: &["aiohttp.web_exceptions:HTTPClientError"],
            make: |args, _| Box::pin(async move { Ok(refused(404, &args).into()) }),
        },
    ),
    (
        "aiohttp.web_exceptions:HTTPMethodNotAllowed",
        Native::Class {
            bases: &["aiohttp.web_exceptions:HTTPClientError"],
            make: |args, _| Box::pin(async move { Ok(refused(405, &args).into()) }),
        },
    ),
    (
        "aiohttp.web_exceptions:HTTPRequestEntityTooLarge",
        Native::Class {
            bases: &["aiohttp.web_exceptions:HTTPClientError"],
            make: |args, _| {
                Box::pin(async move { Ok(too_large(args.need(0, "max_size")?).into()) })
            },
        },
    ),
    (
        "aiohttp.web_exceptions:HTTPServiceUnavailable",
        Native::Class {
            bases: &["aiohttp.web_exceptions:HTTPServerError"],
            make: |args, _| Box::pin(async move { Ok(refused(503, &args).into()) }),
        },
    ),
    (
        "aiohttp.web_urldispatcher:UrlMappingMatchInfo",
        Native::Error(&[]),
    ),
    (
        "aiohttp.web_urldispatcher:MatchInfoError",
        Native::Error(&["aiohttp.web_urldispatcher:UrlMappingMatchInfo"]),
    ),
];

/// An answer as an error, with the arguments `text`, `reason` and `headers`.
fn refused(status: u16, args: &Args) -> Error {
    let class = match status {
        404 => "aiohttp.web_exceptions:HTTPNotFound",
        405 => "aiohttp.web_exceptions:HTTPMethodNotAllowed",
        413 => "aiohttp.web_exceptions:HTTPRequestEntityTooLarge",
        _ => "aiohttp.web_exceptions:HTTPServiceUnavailable",
    };
    let text = |name| {
        given(args, name)
            .filter(|value| !value.is_none())
            .map(text_of)
    };
    let reason = text("reason").unwrap_or_else(|| server::reason(status).to_owned());
    let text = text("text").unwrap_or_else(|| format!("{status}: {reason}"));
    let mut headers = given(args, "headers").map_or_default(pairs);
    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    {
        headers.push(("Content-Type".into(), "text/plain; charset=utf-8".into()));
    }
    let headers = Val::object(Headers::new("multidict:CIMultiDict", headers));
    Error::new(class, reason.as_str())
        .with("status", usize::from(status))
        .with("reason", reason)
        .with("body", text.as_bytes().to_vec())
        .with("text", text)
        .with("headers", headers)
}

fn too_large(most: &Val) -> Error {
    let text = format!("Maximum request body size {} exceeded.", most.to_text());
    refused(413, &Args::default().with("text", text))
}

/// `RequestKey`: a key of `request[key]` that is only equal to itself.
struct RequestKey(String);

impl Object for RequestKey {
    fn class(&self) -> &'static str {
        "aiohttp.helpers:RequestKey"
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<RequestKey({})>", self.0))
    }
}
