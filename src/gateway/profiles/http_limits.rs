//! How long the bots keep a connection to their service that nothing uses.

use serde_json::{Value, json};

use crate::gateway::{
    access::ask::{Done, variable},
    python::strip,
    rules::{Rule, live::Live, macros::flow, values::Object},
};

macro_rules! limits {
    ($name:literal) => {
        concat!("gateway.platforms._http_client_limits:", $name)
    };
}

const NUMBER: &str = limits!("_positive_env");

pub(super) const RULES: &[Rule] = &[
    flow!(NUMBER, |call, name: String, allow_zero: bool| async {
        let kind = Live::argument(call, "cast");
        let number = number(&kind, &name, allow_zero).await?;
        Ok(number.map_or_else(
            || Object::argument("default").into(),
            |number| json!(number),
        ))
    })
    .keeps(&["cast", "default"]),
    flow!(limits!("platform_httpx_limits"), |call| async {
        let library = Live::name(call, limits!("httpx"));
        if library.child("").await?.is_none() {
            return Ok(None);
        }
        let read = library.other(NUMBER);
        let most = (
            "HERMES_GATEWAY_HTTPX_MAX_KEEPALIVE",
            Object::name(limits!("_DEFAULT_MAX_KEEPALIVE")),
            Object::name("builtins:int"),
        );
        let seconds = (
            "HERMES_GATEWAY_HTTPX_KEEPALIVE_EXPIRY",
            Object::name(limits!("_DEFAULT_KEEPALIVE_EXPIRY_S")),
            Object::name("builtins:float"),
        );
        // With 0 the bots keep no connection at all.
        let most: Value = read
            .call_named("", most, json!({"allow_zero": true}))
            .await?;
        let seconds: Value = read.call("", seconds).await?;
        let limits = json!({"max_keepalive_connections": most, "keepalive_expiry": seconds});
        library.make_named("Limits", (), limits).await
    }),
];

/// A number above 0 in the environment. `None` is no variable, or a wrong one.
async fn number<'a>(kind: &Live<'a>, name: &str, or_zero: bool) -> Done<Option<Live<'a>>> {
    let text = variable(kind, name).await?.unwrap_or_default();
    let text = strip(&text);
    if text.is_empty() {
        return Ok(None);
    }
    let number = match kind.make("", [text]).await {
        Err(error) if error.is("builtins:ValueError") => return Ok(None),
        number => number?,
    };
    let is_good = if or_zero {
        "operator:ge"
    } else {
        "operator:gt"
    };
    let Some(number) = number else {
        return Ok(None);
    };
    let is_good: bool = kind.function(is_good, (&number, 0)).await?;
    Ok(is_good.then_some(number))
}
