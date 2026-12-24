//! The errors of Discord as errors of the gateway.

use crate::error::{Error, Refusal};
use ferrmes_objects::{self as objects, Args, Names, Native, Object, Val, World};
use futures_util::future::BoxFuture;
use std::sync::Arc;

const ALL: &str = "discord.errors:DiscordException";
const CLIENT: &str = "discord.errors:ClientException";
const HTTP: &str = "discord.errors:HTTPException";
const COMMAND: &str = "discord.app_commands.errors:AppCommandError";

pub const NAMES: Names = &[
    (ALL, Native::Error(&["builtins:Exception"])),
    (CLIENT, Native::Error(&[ALL])),
    (HTTP, Native::Error(&[ALL])),
    ("discord.errors:Forbidden", Native::Error(&[HTTP])),
    ("discord.errors:NotFound", Native::Error(&[HTTP])),
    ("discord.errors:DiscordServerError", Native::Error(&[HTTP])),
    ("discord.errors:RateLimited", Native::Error(&[ALL])),
    ("discord.errors:GatewayNotFound", Native::Error(&[ALL])),
    ("discord.errors:InvalidData", Native::Error(&[CLIENT])),
    ("discord.errors:LoginFailure", Native::Error(&[CLIENT])),
    ("discord.errors:ConnectionClosed", Native::Error(&[CLIENT])),
    (
        "discord.errors:PrivilegedIntentsRequired",
        Native::Error(&[CLIENT]),
    ),
    (
        "discord.errors:InteractionResponded",
        Native::Error(&[CLIENT]),
    ),
    (
        "discord.errors:MissingApplicationID",
        Native::Error(&[CLIENT]),
    ),
    (COMMAND, Native::Error(&[ALL])),
    (
        "discord.app_commands.errors:CommandAlreadyRegistered",
        Native::Error(&[COMMAND]),
    ),
    (
        "discord.app_commands.errors:CommandLimitReached",
        Native::Error(&[COMMAND]),
    ),
    (
        "discord.app_commands.errors:CommandNotFound",
        Native::Error(&[COMMAND]),
    ),
    (
        "discord.app_commands.errors:CommandSignatureMismatch",
        Native::Error(&[COMMAND]),
    ),
];

impl From<Error> for objects::Error {
    fn from(error: Error) -> Self {
        let mut made = Self::new(error.kind.class(), error.message.as_str());
        if let Some(code) = error.code() {
            made = made.with("code", code);
        }
        if let Some(seconds) = error.retry_after {
            made = made.with("retry_after", seconds);
        }
        if let Some(refusal) = error.refusal {
            made = made
                .with("status", i64::from(refusal.status))
                .with("text", refusal.text.as_str());
            made = made.with("response", Val::object(Response(Arc::from(refusal))));
        }
        made
    }
}

/// The web answer of a refused request, as `aiohttp` gives it.
struct Response(Arc<Refusal>);

impl Object for Response {
    fn class(&self) -> &'static str {
        "aiohttp.client_reqrep:ClientResponse"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "status" => Some(i64::from(self.0.status).into()),
            "headers" => Some(Val::object(Headers(Arc::clone(&self.0)))),
            _ => None,
        }
    }
}

/// The headers of an answer. Small and capital letters are the same in a name.
struct Headers(Arc<Refusal>);

impl Headers {
    fn find(&self, name: &str) -> Option<Val> {
        let found = self
            .0
            .headers
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.as_str().into())
    }
}

impl Object for Headers {
    fn class(&self) -> &'static str {
        "multidict:CIMultiDictProxy"
    }

    fn has(&self, name: &str) -> bool {
        ["get", "__getitem__", "__contains__"].contains(&name)
    }

    fn is_true(&self) -> bool {
        !self.0.headers.is_empty()
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _: &'a World,
    ) -> BoxFuture<'a, objects::Result> {
        Box::pin(async move {
            let found = self.find(args.text(0, "key")?);
            match name {
                "get" => {
                    Ok(found
                        .unwrap_or_else(|| args.get(1, "default").cloned().unwrap_or(Val::None)))
                }
                "__contains__" => Ok(found.is_some().into()),
                "__getitem__" => found.ok_or_else(|| {
                    objects::Error::new("builtins:KeyError", args.text(0, "key").unwrap_or(""))
                }),
                _ => super::no_method(self.class(), name),
            }
        })
    }
}
