//! `aiohttp.web`, the server part of `aiohttp`, on [`ferrmes_net::server`].

mod answer;
mod app;
mod request;
mod router;
#[cfg(test)]
mod tests;

use ferrmes_net::server;
use ferrmes_objects::{Args, Error, Names, Native, Val};

use crate::{
    common::{given, pairs, text_of},
    headers::Headers,
};

pub(crate) const NAMES: Names = &[
    (
        "aiohttp.web:Application",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(app::application(&args)) }),
        },
    ),
    (
        "aiohttp.web:AppRunner",
        Native::Class {
            bases: &["aiohttp.web:BaseRunner"],
            make: |args, world| Box::pin(async move { app::runner(&args, world) }),
        },
    ),
    (
        "aiohttp.web:TCPSite",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { app::site(&args) }),
        },
    ),
    // Hermes marks each of its functions between the server and a handler with it.
    (
        "aiohttp.web:middleware",
        Native::Function(|args, _| {
            Box::pin(async move { Ok(args.get(0, "f").cloned().unwrap_or_default()) })
        }),
    ),
    (
        "aiohttp.web:Request",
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
        "aiohttp.web:StreamResponse",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { answer::stream(&args) }),
        },
    ),
    (
        "aiohttp.web:Response",
        Native::Class {
            bases: &["aiohttp.web:StreamResponse"],
            make: |args, _| Box::pin(async move { answer::whole(&args) }),
        },
    ),
    (
        "aiohttp.web:FileResponse",
        Native::Class {
            bases: &["aiohttp.web:StreamResponse"],
            make: |args, _| Box::pin(async move { answer::file(&args) }),
        },
    ),
    (
        "aiohttp.web:json_response",
        Native::Function(|args, world| Box::pin(answer::json(args, world))),
    ),
    (
        "aiohttp.web:HTTPException",
        Native::Error(&["aiohttp.web:Response", "builtins:Exception"]),
    ),
    (
        "aiohttp.web:HTTPError",
        Native::Error(&["aiohttp.web:HTTPException"]),
    ),
    (
        "aiohttp.web:HTTPClientError",
        Native::Error(&["aiohttp.web:HTTPError"]),
    ),
    (
        "aiohttp.web:HTTPServerError",
        Native::Error(&["aiohttp.web:HTTPError"]),
    ),
    (
        "aiohttp.web:HTTPNotFound",
        Native::Class {
            bases: &["aiohttp.web:HTTPClientError"],
            make: |args, _| Box::pin(async move { Ok(refused(404, &args).into()) }),
        },
    ),
    (
        "aiohttp.web:HTTPMethodNotAllowed",
        Native::Class {
            bases: &["aiohttp.web:HTTPClientError"],
            make: |args, _| Box::pin(async move { Ok(refused(405, &args).into()) }),
        },
    ),
    (
        "aiohttp.web:HTTPRequestEntityTooLarge",
        Native::Class {
            bases: &["aiohttp.web:HTTPClientError"],
            make: |args, _| {
                Box::pin(async move { Ok(too_large(args.need(0, "max_size")?).into()) })
            },
        },
    ),
    (
        "aiohttp.web:HTTPServiceUnavailable",
        Native::Class {
            bases: &["aiohttp.web:HTTPServerError"],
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
        404 => "aiohttp.web:HTTPNotFound",
        405 => "aiohttp.web:HTTPMethodNotAllowed",
        413 => "aiohttp.web:HTTPRequestEntityTooLarge",
        _ => "aiohttp.web:HTTPServiceUnavailable",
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
