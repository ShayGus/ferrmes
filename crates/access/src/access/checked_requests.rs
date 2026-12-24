//! Gets a file from an address that somebody sent, and never one of this computer or of its network. It is a part of
//! `gateway/platforms/helpers.py` of Hermes.
//!
//! A web server can send the program on to another address. So each address on the way gets the same check.

use serde_json::{Value, json};

use super::{
    adapters::text,
    ask::{Done, things},
};
use crate::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{Object, Tuple},
};

const ORIGIN: &str = "gateway.platforms.helpers:_origin";
const SENDS_KEYS: &str = "gateway.platforms.helpers:_sends_credentials";
const IS_SAFE: &str = "utils.url_safety:async_is_safe_url";
/// The answers of a server that send the program on.
const GO_ON: [i64; 5] = [301, 302, 303, 307, 308];
const MOST: usize = 10;

pub(super) const RULES: &[Rule] = &[
    function!(ORIGIN, &[], |call| async {
        let url = Live::argument(&call, "url");
        let parts = url
            .other("urllib.parse:urlsplit")
            .part_of("", [&url])
            .await?;
        let scheme: String = parts.field("scheme").await?;
        let scheme = scheme.to_lowercase();
        let host: Value = parts.field("hostname").await?;
        let port: Option<u16> = parts.field("port").await?;
        let usual = if scheme == "https" { 443 } else { 80 };
        let port = port.filter(|port| *port != 0).unwrap_or(usual);
        let items = (scheme, host, port);
        Ok::<_, HermesError>(json!(Tuple { items }))
    }
    .await),
    function!(SENDS_KEYS, &[], |call| async {
        let session = Live::argument(&call, "session");
        let options = session.given("kwargs");
        let own = session.known_field::<Object>("_default_auth").await?;
        if own.is_some() || options.make("get", ["auth"]).await?.is_some() {
            return Ok(true.into());
        }
        let more = options.make("get", ["headers"]).await?;
        for headers in [session.child("headers").await?, more] {
            for name in things(&session, json!(headers.map_or(json!([]), |all| json!(all)))).await?
            {
                let name = text(&session, &json!(name)).await?;
                if name.to_lowercase() == "authorization" {
                    return Ok(true.into());
                }
            }
        }
        Ok::<_, HermesError>(Value::from(false))
    }
    .await),
    function!(
        "gateway.platforms.helpers:ssrf_checked_aiohttp_get",
        &[],
        |call| async {
            let session = Live::argument(&call, "session");
            let own = session.given("kwargs").make("get", ["timeout"]).await?;
            let time = match own {
                Some(time) if time.is_true().await? => Some(time),
                _ => session.child("timeout").await?,
            };
            let most: Option<Value> = match time {
                Some(time) => time.known_field("total").await?,
                None => None,
            };
            // All addresses together have the time of one request.
            let most = most.filter(|most| most.is_number() || most.is_boolean());
            let limit = session.other("asyncio:timeout");
            limit.within("", [most], follow(&call, &session)).await
        }
        .await
        .map(|()| Value::Null)
    ),
];

/// Gives the caller the first answer that does not send the program on.
async fn follow(call: &Call, session: &Live<'_>) -> Done<()> {
    let wrong = |text: &str| Err(HermesError::new("builtins:ValueError", text));
    let origin = async |url: &str| session.function::<Value>(ORIGIN, [url]).await;
    let options = session.given("kwargs");
    let mut url: String = session.given("url").field("").await?;
    let first = origin(&url).await?;
    let is_known = session.given("first_hop_vetted").is_true().await?;
    let mut named: Value = options.field("").await?;
    named["allow_redirects"] = false.into();
    for step in 0..=MOST {
        if (step > 0 || !is_known) && !session.other(IS_SAFE).says("", [&url]).await? {
            return wrong("Blocked URL targeting a private or internal address");
        }
        // The library would send the keys for the first server to the next one too.
        if origin(&url).await? != first
            && session
                .function::<bool>(SENDS_KEYS, (session, &options))
                .await?
        {
            return wrong("Blocked credential-bearing cross-origin redirect");
        }
        let request = session.open("get", [&url], named.clone()).await?;
        let next = async {
            let answer = request.object()?;
            let next: Option<String> = answer.call("headers.get", ["Location"]).await?;
            let next = next.filter(|next| !next.is_empty());
            if let Some(next) = next
                && GO_ON.contains(&answer.field("status").await?)
            {
                let join = "urllib.parse:urljoin";
                return session.function(join, (&url, next)).await.map(Some);
            }
            call.give::<Value>(&answer).await?;
            Ok(None)
        };
        let next = next.await;
        match request.leave(next).await? {
            Some(next) => url = next,
            None => return Ok(()),
        }
    }
    wrong("Too many redirects")
}
