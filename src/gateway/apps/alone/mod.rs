//! Sends without a running bot, for example from a timed job in a program of its own. Each one opens a connection, sends
//! one text, and closes it. A key stays in Python, and Rust only says where it goes.

use serde::Serialize;
use serde_json::{Value, json};

use crate::gateway::{
    commands::step::{Step, is_a},
    python::is_true,
    rules::{
        Call, HermesError, Rule,
        live::{Live, Scope},
    },
};

mod company;
mod discord;
mod irc;
mod photon;
mod slack;
mod small;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    company::RULES,
    discord::RULES,
    irc::RULES,
    photon::RULES,
    slack::RULES,
    small::RULES,
];

const NO_AIOHTTP: &str = "aiohttp not installed. Run: pip install aiohttp";

/// The library for HTTP, or nothing when it is not there.
async fn aiohttp<'a>(app: &App<'a>) -> Step<Option<Live<'a>>> {
    let load = app.settings.other("importlib:import_module");
    match load.part_of("", ["aiohttp"]).await {
        Ok(library) => Ok(Some(library)),
        Err(error) if is_a(&load, &error, &["builtins:ImportError"]).await? => Ok(None),
        Err(error) => Err(error),
    }
}

/// Opens a session of `aiohttp` that ends after these seconds.
async fn session<'a>(library: &Live<'a>, seconds: f64, mut settings: Value) -> Step<Scope<'a>> {
    let limit = json!({"total": seconds});
    let limit = library.make_named("ClientTimeout", (), limit).await?;
    settings["timeout"] = json!(limit);
    library.open("ClientSession", (), settings).await
}

/// A chat app with its settings.
struct App<'a> {
    settings: Live<'a>,
    /// The module of the app. In a running gateway it has another name, see `rules/rules.py`.
    here: &'static str,
}

impl<'a> App<'a> {
    fn of(call: &'a Call, here: &'static str) -> Self {
        let settings = Live::argument(call, "pconfig");
        Self { settings, here }
    }

    /// Something of the module of the app.
    fn own(&self, name: &str) -> Live<'a> {
        self.settings.other(&format!("{}{name}", self.here))
    }

    /// Something of the module that all apps use.
    fn base(&self, name: &str) -> Live<'a> {
        let name = format!("gateway.platforms.base:{name}");
        self.settings.other(&name)
    }

    /// A field of the settings, or nothing when it is not there or empty.
    async fn field(&self, name: &str) -> Step<Option<Live<'a>>> {
        let read = self.settings.other("builtins:getattr");
        filled(read.make("", (&self.settings, name, Value::Null)).await?).await
    }

    /// The settings that only this app has.
    async fn extra(&self) -> Step<Extra<'a>> {
        let all = self.field("extra").await?;
        Ok(Extra {
            all: all.map_or_else(|| json!({}), |all| json!(all)),
            read: self.settings.other("builtins:dict.get"),
        })
    }

    /// A secret of the profile, or a variable of the environment.
    async fn secret(&self, name: &str) -> Step<Option<Live<'a>>> {
        let read = self.own("_get_scoped_secret");
        filled(read.make("", (name, "")).await?).await
    }

    /// The same for a text that is no key. It is empty when it is not there.
    async fn word(&self, name: &str) -> Step<String> {
        let word: Option<String> = self.own("_get_scoped_secret").call("", (name, "")).await?;
        Ok(word.unwrap_or_default())
    }

    /// The headers of a request with JSON. The key goes from Python to Python.
    async fn head(&self, key: &Live<'a>) -> Step<Value> {
        let key = self
            .settings
            .other("builtins:str.format")
            .part_of("", ("Bearer {}", key))
            .await?;
        Ok(json!({"Authorization": key, "Content-Type": "application/json"}))
    }

    /// Whether the module has only `None` for this name, for example because a library is not there.
    async fn is_none(&self, name: &str) -> Step<bool> {
        let compare = self.settings.other("operator:is_");
        compare.call("", (self.own(name), Value::Null)).await
    }

    /// The time now, as a whole number of milliseconds.
    async fn milliseconds(&self) -> Step<String> {
        let now: f64 = self.own("time.time").call("", ()).await?;
        Ok(format!("{:.0}", (now * 1000.0).trunc()))
    }

    /// The answer that says what went wrong. Hermes takes the keys out of the text.
    async fn problem(&self, text: &str) -> Step<Value> {
        self.own("send_error").call("", [text]).await
    }

    /// The same when it is sure that nothing came to the chat. Then a timed job can try again.
    async fn not_sent(&self, text: &str) -> Step<Value> {
        let named = json!({"nothing_sent": true});
        self.own("send_error").call_named("", [text], named).await
    }

    /// The text of an error without the password of the proxy. `proxy` is its address.
    async fn text_of(&self, error: &HermesError, proxy: Value) -> Step<String> {
        let describe = self.base("describe_proxy_error");
        let text: Option<String> = describe.call("", (error, proxy)).await?;
        let text = text.filter(|text| !text.is_empty());
        Ok(text.unwrap_or_else(|| error.text()))
    }

    /// The address of the proxy of the settings.
    async fn proxy(&self) -> Step<Value> {
        self.base("resolve_proxy_url").call("", ()).await
    }

    /// How a session of `aiohttp` uses this proxy, and how one request does.
    async fn with_proxy(&self, proxy: &Value) -> Step<(Value, Value)> {
        let both = self
            .base("proxy_kwargs_for_aiohttp")
            .part_of("", [proxy])
            .await?;
        Ok((both.value(0).await?, both.value(1).await?))
    }

    /// The proxy that the library finds itself for these addresses. `trusts` is the setting that allows it.
    async fn proxy_for(&self, addresses: &[&str], trusts: Option<&Live<'a>>) -> Step<Value> {
        let named = trusts.map_or_else(|| json!({}), |trusts| json!({"trust_env": trusts}));
        let find = self.base("env_proxy_for_redaction");
        find.call_named("", addresses, named).await
    }

    /// Whether the library may use the proxy of the environment.
    async fn trusts(&self) -> Step<Live<'a>> {
        self.base("gateway_trust_env").part_of("", ()).await
    }
}

/// The settings that only one app has.
struct Extra<'a> {
    all: Value,
    read: Live<'a>,
}

impl<'a> Extra<'a> {
    /// A setting, or nothing when it is not there or empty.
    async fn get(&self, name: &str) -> Step<Option<Value>> {
        let value: Value = self.read.call("", (&self.all, name)).await?;
        Ok(Some(value).filter(is_true))
    }

    /// The same for a key, which stays in Python.
    async fn part(&self, name: &str) -> Step<Option<Live<'a>>> {
        filled(self.read.make("", (&self.all, name)).await?).await
    }

    /// `dict.get(name, other)`.
    async fn or(&self, name: &str, other: impl Serialize) -> Step<Value> {
        self.read.call("", (&self.all, name, other)).await
    }
}

/// `value or None`.
async fn filled(value: Option<Live<'_>>) -> Step<Option<Live<'_>>> {
    match value {
        Some(value) if value.is_true().await? => Ok(Some(value)),
        _ => Ok(None),
    }
}
