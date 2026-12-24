//! Small things that all chat apps use: secrets of a web request, what became of a message, and the lists of allowed
//! people of a running bot. It is the other part of `gateway/platforms/_shared.py` of Hermes.

use std::{fs, net::IpAddr};

use serde_json::{Value, json};

use super::{
    adapters::{flag, text},
    ask::{Done, ask, classes, make},
    dictionary::Dictionary,
    source::App,
};
use crate::{
    python::{strip, whole_number},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Object, Truth, Tuple, is_true, members, to_text},
    },
};

const NOW: &str = "time:time()";
const HAS_VARIABLES: &str = "gateway.platforms._shared:env_is_connected.<locals>.is_connected";
const HAS_SETTINGS: &str =
    "gateway.platforms._shared:config_connected_extra.<locals>.config_connected";

/// All parts of the message are in the chat.
const DELIVERED: &str = "delivered";
/// Some parts are in the chat.
const PARTIAL: &str = "partial";
/// The app did not say it, so maybe the message is in the chat.
const UNCERTAIN: &str = "uncertain";
/// Nothing is in the chat. Only then Hermes sends all of it again.
const NONE: &str = "none";

/// A rule that asks Python.
macro_rules! flow {
    ($name:literal, |$call:ident| $body:expr) => {
        Rule::flow(concat!("gateway.platforms._shared:", $name), &[], |$call| {
            Box::pin(async move { Some(Answer::result($body.await)) })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.platforms._shared:bearer_token", &[], |call| {
        let field: String = call.get("authorization")?;
        let token = field.strip_prefix("Bearer ").map(strip);
        Some(token.unwrap_or_default().into())
    }),
    Rule::plain("gateway.platforms._shared:secrets_match", &[], |call| {
        let [given, expected]: [Value; 2] = [call.get("provided")?, call.get("expected")?];
        Some(is_same_secret(&letters(&given), &letters(&expected)).into())
    })
    .alone(),
    Rule::plain(
        "gateway.platforms._shared:timestamp_fresh",
        &[NOW],
        |call| {
            let now: f64 = call.need(NOW)?;
            let limit: f64 = call.get("window")?;
            #[expect(
                clippy::cast_precision_loss,
                reason = "Python makes the same number from it"
            )]
            let is_new = whole_number(&call.get("raw")?)
                .is_some_and(|time| (now - time as f64).abs() <= limit);
            Some(is_new.into())
        },
    ),
    flow!("gate_config_version", |call| version(&call)),
    flow!("mark_live_gate_baseline", |call| async {
        let bot = Live::argument(&call, "adapter");
        if bot.child("_live_gate_version").await?.is_some() {
            return Ok(());
        }
        let loaded = match bot.child("config").await? {
            Some(settings) => settings.child("loaded_version").await?,
            None => None,
        };
        let nothing = json!(Tuple { items: json!([]) });
        bot.set(
            "_live_gate_version",
            loaded.map_or(nothing, |loaded| json!(loaded)),
        )
        .await
    }),
    flow!("_owner_scope", |call| as_owner(&call)),
    flow!("env_is_connected", |call| async {
        let near = Live::argument(&call, "names");
        let known = json!({"names": near});
        near.callback(HAS_VARIABLES, known, &["config"])
            .await
            .map(|function| json!(function))
    }),
    inner!(HAS_VARIABLES, |call, names: Tuple<Vec<Value>>| async {
        let read = Live::name(call, "hermes_cli.gateway:get_env_value");
        for name in names.items {
            let value: Option<String> = read.call("", [name]).await?;
            if value.is_none_or(|value| strip(&value).is_empty()) {
                return Ok(false);
            }
        }
        Ok(true)
    }),
    flow!("config_connected_extra", |call| async {
        let near = Live::argument(&call, "keys");
        let known = json!({"keys": near});
        near.callback(HAS_SETTINGS, known, &["config"])
            .await
            .map(|function| json!(function))
    }),
    inner!(HAS_SETTINGS, |call, keys: Tuple<Vec<Value>>| async {
        let settings = Live::argument(call, "config");
        if flag(&settings, "token").await? || flag(&settings, "api_key").await? {
            return Ok(true);
        }
        for key in keys.items {
            if !settings.says("extra.get", [key]).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }),
    flow!("refresh_live_gate_extra", |call| refresh(&call)),
    flow!("_reload_live_gate_extra", |call| reload(&call)),
    flow!("send_error", |call| async {
        let near = Live::argument(&call, "message");
        let words: String = ask(&near, "builtins:str", json!([near])).await?;
        let hide: Value = ask(&near, "gateway.outbound.senders:_error", json!([words])).await?;
        let mut error = Dictionary::or_empty(Some(&hide));
        if call.get("nothing_sent").as_ref().is_some_and(is_true) {
            error.set("retryable".into(), true.into());
        }
        Ok::<_, HermesError>(Value::from(error))
    }),
    flow!("request_never_left", |call| never_left(&call)),
    Rule::plain(
        "gateway.platforms._shared:DeliveryOutcome.__init__",
        &[],
        |_| {
            let answer = Answer::from(Value::Null).changes("self.message_ids", json!([]));
            Some(
                answer
                    .changes("self.has_landed", false)
                    .changes("self.is_ambiguous", false),
            )
        },
    ),
    flow!("DeliveryOutcome.landed", |call| async {
        let sent = Live::argument(&call, "self");
        sent.set("has_landed", true).await?;
        let id: Value = call.get("message_id").unwrap_or_default();
        if let Some(ids) = sent.child("message_ids").await?.filter(|_| !id.is_null()) {
            let args = json!([text(&sent, &id).await?]);
            ids.call::<Value>("append", args).await?;
        }
        Ok::<_, HermesError>(())
    }),
    Rule::plain(
        "gateway.platforms._shared:DeliveryOutcome.ambiguous",
        &[],
        |_| Some(Answer::from(Value::Null).changes("self.is_ambiguous", true)),
    ),
    Rule::plain(
        "gateway.platforms._shared:DeliveryOutcome.split_fields",
        &["message_ids"],
        |call| {
            let ids: Vec<Value> = call.need("message_ids")?;
            Some(match ids.len() {
                0 | 1 => json!({}).into(),
                _ => json!({"delivered_message_ids": ids}).into(),
            })
        },
    ),
    Rule::plain(
        "gateway.platforms._shared:DeliveryOutcome.failure",
        &["message_ids", "has_landed", "is_ambiguous"],
        |call| {
            let Truth(never_sent) = call.get("never_sent")?;
            let ids: Vec<Value> = call.need("message_ids")?;
            let [Truth(has_landed), Truth(is_open)] =
                [call.need("has_landed")?, call.need("is_ambiguous")?];
            let error = Dictionary::of(&call.get("error")?)?;
            Answer::of(&failure(error, ids, has_landed, is_open, never_sent)?)
        },
    ),
    Rule::plain("gateway.platforms._shared:delivery_state", &[], |call| {
        let result: Value = call.get("result")?;
        Some(state(&Dictionary::or_empty(Some(&result))).into())
    }),
    Rule::plain(
        "gateway.platforms._shared:delivered_message_ids",
        &[],
        |call| {
            let result: Value = call.get("result")?;
            Some(ids_of(&Dictionary::or_empty(Some(&result)))?.into())
        },
    ),
    Rule::plain("gateway.platforms._shared:coerce_port", &[], |call| {
        let port = whole_number(&call.get("value")?);
        Some(
            port.map(Value::from)
                .or_else(|| call.get("default"))?
                .into(),
        )
    }),
    Rule::plain("gateway.platforms._shared:loopback_peer_uid", &[], |call| {
        let end = |name| {
            let Tuple {
                items: (host, port),
            } = call.get::<Tuple<(String, u16)>>(name)?;
            Some((host.parse::<IpAddr>().ok()?.to_canonical(), port))
        };
        Some(
            json!(
                end("client")
                    .zip(end("server"))
                    .and_then(|ends| owner_of_connection(&ends))
            )
            .into(),
        )
    }),
];

/// The bytes of a secret. A header can have half letters, which Python keeps as numbers.
fn letters(value: &Value) -> Vec<u32> {
    match value {
        Value::String(text) => text.chars().map(u32::from).collect(),
        value => serde_json::from_value(value["$codes"].clone()).unwrap_or_default(),
    }
}

/// The time for the comparison does not depend on the place of a difference. An empty secret never fits.
fn is_same_secret(given: &[u32], expected: &[u32]) -> bool {
    let difference = given
        .iter()
        .zip(expected)
        .fold(0, |sum, (one, other)| sum | (one ^ other));
    given.len() == expected.len() && !expected.is_empty() && difference == 0
}

/// Works for the profile with this home. A task can start while another profile works, and must not use the lists and
/// the secrets of that one.
async fn as_owner(call: &Call) -> Done<()> {
    let near = Live::argument(call, "home");
    let home: String = near.field("").await?;
    let key = async |home: Value| {
        near.function::<Value>("hermes_constants:hermes_home_key", [home])
            .await
    };
    let work = async { call.give::<Value>(Value::Null).await.map(drop) };
    let other = "agent.secret_scope:current_secret_scope_home";
    let other: Value = near.function(other, ()).await?;
    let now = near.made_by("hermes_constants:get_hermes_home", ()).await?;
    let now: String = near.function("builtins:str", [now]).await?;
    if now == home && (other.is_null() || key(other).await? == key(home.clone().into()).await?) {
        return work.await;
    }
    let path = near.other("pathlib:Path").part_of("", [home]).await?;
    let scope = near.other("gateway.run:_profile_runtime_scope");
    scope.within("", [path], work).await
}

/// Changes when somebody changes `config.yaml` of a home, or the file of the administrator.
async fn version(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "home");
    let home = if call.get::<Value>("home").is_none_or(|home| home.is_null()) {
        make(&near, "hermes_constants:get_hermes_home", json!([])).await?
    } else {
        make(&near, "pathlib:Path", json!([near])).await?
    };
    let Some(home) = home else {
        return Ok(Value::Null);
    };
    let file = "hermes_cli.config_backend:config_version_or_none";
    let known = "hermes_cli.config_backend:config_cache_version_or_none";
    let of_admin = make(&near, "hermes_cli.managed_scope:get_managed_dir", json!([])).await?;
    let mut managed = None;
    if let Some(of_admin) = of_admin
        && let Some(backend) = make(
            &near,
            "hermes_cli.config_backend:get_config_backend",
            json!([]),
        )
        .await?
        && is_true(&backend.call("honors_managed_config", json!([])).await?)
    {
        let path = of_admin.make("__truediv__", json!(["config.yaml"])).await?;
        managed = make(&near, file, json!([path])).await?;
    }
    let path = home.make("__truediv__", json!(["config.yaml"])).await?;
    let own = make(&near, known, json!([path])).await?;
    let name: String = ask(&near, "builtins:str", json!([home])).await?;
    Ok(json!(Tuple {
        items: (name, own, managed)
    }))
}

/// Reads the lists of allowed people again when the owner changed `config.yaml`. The bot does not have to connect
/// again. It reads the file of its own profile, and not of the profile that works now.
async fn refresh(call: &Call) -> Done<bool> {
    let bot = Live::argument(call, "adapter");
    let known: Value = bot
        .known_field("_live_gate_version")
        .await?
        .unwrap_or_default();
    let home = members(&known)
        .and_then(|parts| parts.first())
        .filter(|home| is_true(home));
    let Some(home) = home else {
        return Ok(false);
    };
    let version: Value = ask(
        &bot,
        "gateway.platforms._shared:gate_config_version",
        json!([home]),
    )
    .await?;
    let is_known =
        async || Ok::<_, HermesError>(bot.field::<Value>("_live_gate_version").await? == version);
    if is_known().await? {
        return Ok(false);
    }
    let lock = bot.other("gateway.platforms._shared:_LIVE_GATE_LOCK");
    let done = async {
        if is_known().await? {
            return Ok(false);
        }
        let key = async |home: Value| {
            ask::<Value>(&bot, "hermes_constants:hermes_home_key", json!([home])).await
        };
        let first = make(
            &bot,
            "hermes_constants:get_routing_process_hermes_home",
            json!([]),
        )
        .await?;
        let is_first = key(home.clone()).await? == key(json!(first)).await?;
        let scope = bot.other("gateway.platforms._shared:_owner_scope");
        let args = json!([
            bot,
            Object::argument("keys"),
            version,
            Object::argument("on_reload")
        ]);
        let read = bot.other("gateway.platforms._shared:_reload_live_gate_extra");
        let read = read.call_named("", args, json!({"launch": is_first}));
        scope.within("", [home], read).await
    };
    lock.hold("", done).await
}

async fn reload(call: &Call) -> Done<bool> {
    let bot = Live::argument(call, "adapter");
    let version = json!(Object::argument("version"));
    let is_first = call.get("launch").as_ref().is_some_and(is_true);
    let mark = bot.other("gateway.platforms._shared:_LAUNCH_GATE_RELOAD");
    let token = mark.make("set", json!([is_first])).await?;
    let read = bot.other("gateway.config:load_gateway_config");
    // A file with a mistake must raise, because the lists would be empty then.
    let settings = read
        .make_named("", json!([]), json!({"strict": true}))
        .await;
    mark.call::<Value>("reset", json!([token])).await?;
    let settings = match settings {
        Ok(settings) => settings,
        Err(error) if error.is_cancel() => return Err(error),
        Err(_) => {
            let failed: Value = bot
                .known_field("_live_gate_failed_version")
                .await?
                .unwrap_or_default();
            if Some(failed) != call.get("version") {
                bot.set("_live_gate_failed_version", &version).await?;
                let name: Value = bot.known_field("name").await?.unwrap_or_else(|| "?".into());
                let name = text(&bot, &name).await?;
                tracing::warn!(
                    "[{name}] config.yaml changed but cannot be loaded; keeping the current allowlists"
                );
            }
            return Ok(false);
        }
    };
    if is_first {
        let follow = "tui_gateway.launch_profile_policy:follow_launch_bridged_env";
        ask::<Value>(&bot, follow, json!([])).await?;
    }
    let App(app) = bot.field("platform").await?;
    let own = match settings {
        Some(settings) => {
            let apps = settings.child("platforms").await?;
            super::adapters::get(apps.as_ref(), &json!(App(app))).await?
        }
        None => None,
    };
    let new: Dictionary = match own {
        Some(own) => own.field("extra").await?,
        None => Dictionary::default(),
    };
    if let Some(extra) = bot.child("config.extra").await? {
        let keys: Vec<Value> =
            ask(&bot, "builtins:list", json!([Object::argument("keys")])).await?;
        for key in keys {
            let (method, args) = match new.get(&key) {
                Some(value) => ("__setitem__", json!([key, value])),
                None => ("pop", json!([key, null])),
            };
            extra.call::<Value>(method, args).await?;
        }
    }
    if call
        .get::<Value>("on_reload")
        .is_some_and(|then| !then.is_null())
    {
        let then = Live::argument(call, "on_reload");
        then.call::<Value>("", json!([])).await?;
    }
    bot.set("_live_gate_version", version).await?;
    Ok(true)
}

/// The errors of a connection that did not start, so the app has no part of the message.
const NO_CONNECTION: [&str; 8] = [
    "ConnectError",
    "ConnectTimeout",
    "PoolTimeout",
    "ClientConnectorError",
    "ClientConnectorDNSError",
    "ClientProxyConnectionError",
    "ConnectionTimeoutError",
    "ConnectionRefusedError",
];

/// Whether the error, or one behind it, shows that the request never left this computer.
async fn never_left(call: &Call) -> Done<bool> {
    let first = Live::argument(call, "exc");
    let (mut seen, mut open) = (Vec::<Value>::new(), vec![first.clone()]);
    while let Some(error) = open.pop() {
        let id: Value = ask(&first, "builtins:id", json!([error])).await?;
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let names = classes(&first, &json!(error)).await?;
        if names
            .iter()
            .any(|name| NO_CONNECTION.contains(&name.as_str()))
        {
            return Ok(true);
        }
        for behind in ["__cause__", "__context__"] {
            open.extend(error.child(behind).await?);
        }
    }
    Ok(false)
}

/// The ids of the messages that a result names. `None` is an id that only Python can write.
fn ids_of(result: &Dictionary) -> Option<Vec<String>> {
    let ids = result
        .named("delivered_message_ids")
        .filter(|ids| is_true(ids));
    let Some(ids) = ids else {
        return Some(Vec::new());
    };
    members(ids)?
        .iter()
        .filter(|id| !id.is_null())
        .map(to_text)
        .collect()
}

/// What became of a message that a program sent in one go.
fn state(result: &Dictionary) -> &'static str {
    if !result.named("error").is_some_and(is_true) {
        return DELIVERED;
    }
    let known = result.named("delivery").and_then(Value::as_str);
    let known = [PARTIAL, UNCERTAIN, NONE]
        .into_iter()
        .find(|state| Some(*state) == known);
    known.unwrap_or_else(|| {
        if result.named("retryable") == Some(&Value::Bool(true)) {
            NONE
        } else {
            UNCERTAIN
        }
    })
}

/// The error with the state of the message after all attempts. `None` is an id that only Python can write.
fn failure(
    mut error: Dictionary,
    ids: Vec<Value>,
    has_landed: bool,
    is_open: bool,
    never_sent: bool,
) -> Option<Dictionary> {
    let inner = error
        .named("delivery")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let is = |state: &str| inner.as_deref() == Some(state);
    let mut all: Vec<Value> = Vec::new();
    for id in ids
        .into_iter()
        .chain(ids_of(&error)?.into_iter().map(Value::from))
    {
        if !all.contains(&id) {
            all.push(id);
        }
    }
    let state = if has_landed || !all.is_empty() || is(PARTIAL) {
        PARTIAL
    } else if is_open || is(UNCERTAIN) || !(never_sent || is(NONE)) {
        UNCERTAIN
    } else {
        NONE
    };
    for key in ["retryable", "delivered_message_ids"] {
        error.remove(&key.into());
    }
    error.set("delivery".into(), state.into());
    if !all.is_empty() {
        error.set("delivered_message_ids".into(), all.into());
    }
    if state == NONE {
        error.set("retryable".into(), true.into());
    }
    Some(error)
}

type End = (IpAddr, u16);

/// The number of the user with the other end of a connection inside this computer, from the tables of Linux.
fn owner_of_connection(ends: &(End, End)) -> Option<u32> {
    let tables = ["/proc/net/tcp", "/proc/net/tcp6"].into_iter();
    tables
        .filter_map(|table| fs::read_to_string(table).ok())
        .find_map(|table| owner_in(&table, ends))
}

fn owner_in(table: &str, ends: &(End, End)) -> Option<u32> {
    table.lines().skip(1).find_map(|row| {
        let fields: Vec<_> = row.split_whitespace().collect();
        let wanted = (end(fields.get(1)?)?, end(fields.get(2)?)?);
        // Without a file number nobody has the connection any more. Linux then writes the user 0.
        let is_open = fields.get(9)?.parse::<u64>().ok()? != 0;
        let user = fields.get(7)?.parse().ok()?;
        (wanted == *ends && is_open).then_some(user)
    })
}

/// An address in the table, such as `0100007F:1F90`. Each group of four bytes has the order of this computer.
fn end(field: &str) -> Option<End> {
    let (host, port) = field.split_once(':')?;
    let digits = host.as_bytes();
    if digits.len() % 8 != 0 {
        return None;
    }
    let groups: Option<Vec<_>> = digits
        .chunks(8)
        .map(|group| u32::from_str_radix(str::from_utf8(group).ok()?, 16).ok())
        .collect();
    let bytes: Vec<_> = groups?.into_iter().flat_map(u32::to_ne_bytes).collect();
    let host = match <[u8; 4]>::try_from(bytes.as_slice()) {
        Ok(four) => IpAddr::from(four),
        Err(_) => IpAddr::from(<[u8; 16]>::try_from(bytes).ok()?),
    };
    Some((host.to_canonical(), u16::from_str_radix(port, 16).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_must_be_complete() {
        let is_same =
            |given: Value, expected: Value| is_same_secret(&letters(&given), &letters(&expected));
        assert!(is_same(json!("geheim é"), json!("geheim é")));
        assert!(is_same(
            json!({"$codes": [97, 55357]}),
            json!({"$codes": [97, 55357]})
        ));
        for (given, expected) in [
            (json!("a"), json!("b")),
            (json!("a"), json!("ab")),
            (json!(""), json!("")),
            (json!(null), json!(null)),
            (json!("None"), json!(null)),
        ] {
            assert!(
                !is_same(given.clone(), expected.clone()),
                "{given} {expected}"
            );
        }
    }

    #[test]
    fn a_failure_says_what_is_in_the_chat() {
        let error = |more: Value| {
            let mut error = Dictionary::of(&json!({"error": "no", "retryable": true})).unwrap();
            error.update(Dictionary::of(&more).unwrap());
            error
        };
        let fail = |more, ids, is_open, never_sent| {
            Value::from(failure(error(more), ids, false, is_open, never_sent).unwrap())
        };
        assert_eq!(
            fail(json!({}), vec![], false, true),
            json!({"error": "no", "delivery": "none", "retryable": true})
        );
        assert_eq!(fail(json!({}), vec![], true, true)["delivery"], "uncertain");
        assert_eq!(
            fail(
                json!({"delivered_message_ids": [7, null, "8"]}),
                vec!["7".into()],
                false,
                false
            ),
            json!({"error": "no", "delivery": "partial", "delivered_message_ids": ["7", "8"]})
        );
    }

    #[test]
    fn a_connection_without_a_process_has_no_owner() {
        let host = u32::from_ne_bytes([127, 0, 0, 1]);
        let row = |state: &str, user: u32, file: u32| {
            format!(
                "   0: {host:08X}:3039 {host:08X}:26AC {state} 0:0 00:0 0 {user:5}        0 {file} 1 0\n"
            )
        };
        let ends = |port| ("127.0.0.1".parse().unwrap(), port);
        let ends = (ends(12345), ends(9900));
        for (rows, owner) in [
            (row("01", 0, 4242), Some(0)),
            (row("01", 1000, 4242), Some(1000)),
            (row("06", 0, 0), None),
            (row("05", 0, 0), None),
            (row("06", 0, 0) + &row("01", 1000, 4242), Some(1000)),
        ] {
            assert_eq!(
                owner_in(&format!("  sl  local_address\n{rows}"), &ends),
                owner,
                "{rows}"
            );
        }
    }

    #[test]
    fn an_address_of_linux_is_an_address() {
        if cfg!(target_endian = "little") {
            assert_eq!(
                end("0100007F:1F90"),
                Some(("127.0.0.1".parse().unwrap(), 8080))
            );
            let long = "0000000000000000FFFF00000100007F:0050";
            assert_eq!(end(long), Some(("127.0.0.1".parse().unwrap(), 80)));
        }
        assert_eq!(end("01:1"), None);
        assert_eq!(end("no address"), None);
    }
}
