//! A person binds their chat account to this instance: the bot is shared, so the connector must know whose messages go
//! where. The gateway asks the connector for a code, and the person sends the code to the bot.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::kit::{quote, text_of, word_of},
    commands::step::{Step, is_a},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Bytes, Dict, Set, Truth, Tuple},
    },
};

const ERROR: &str = "gateway.relay.link:RelayLinkError";
const LIMIT: f64 = 10.0;

macro_rules! link {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.link:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "gateway.relay.link:json");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    link!("_bot_entry", |any, platform: String| async {
        let bots: Map<String, Value> = any.function("gateway.relay:_relay_bot_ids_map", ()).await?;
        let bot = bots.get(&platform).filter(|bot| bot.is_object());
        Ok(bot.cloned().unwrap_or_else(|| json!({})))
    }),
    link!(
        "shared_bot_url",
        |any, platform: String, code: Option<String>| async {
            let bot: Map<String, Value> = own(any, "_bot_entry").call("", [&platform]).await?;
            Ok(place_of_bot(&platform, code.as_deref(), &bot))
        }
    ),
    link!("relay_channel_view", |any| async {
        let set = |items| Set {
            items,
            is_frozen: true,
        };
        let address: Option<String> = any.function("gateway.relay:relay_url", ()).await?;
        if address.is_none_or(|address| address.is_empty()) {
            return Ok(Tuple {
                items: (set(Vec::new()), false),
            });
        }
        let read = "os:environ.get";
        let address: Option<String> = any.function(read, ["GATEWAY_RELAY_URL"]).await?;
        let mut is_alone = address.is_some_and(|address| !strip(&address).is_empty());
        if is_alone {
            let direct: Option<String> = any
                .function(read, ["GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS"])
                .await?;
            let is_direct: Truth = any.function("utils:is_truthy_value", [direct]).await?;
            is_alone = !is_direct.0;
        }
        let apps: Set<Value> = any.function(APPS, ()).await?;
        Ok(Tuple {
            items: (set(apps.items), is_alone),
        })
    }),
    link!("_bearer_and_base", |any| async {
        let address: Option<String> = any.function("gateway.relay:relay_url", ()).await?;
        let Some(address) = address.filter(|address| !address.is_empty()) else {
            let why = "Team Gateway is not configured on this instance.";
            return Err(problem("relay_not_configured", why, 0));
        };
        let base: Step<String> = any
            .function("gateway.relay:_connector_url", (address, ""))
            .await;
        let base = match base {
            Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => {
                let why = format!("Team Gateway's address {}.", error.text());
                return Err(problem("relay_url_not_encrypted", &why, 0).because(&error));
            }
            base => base?,
        };
        let login: Tuple<(Option<String>, Option<String>)> = any
            .function("gateway.relay:relay_connection_auth", ())
            .await?;
        let (name, secret) = login.items;
        let is_known = |word: &Option<String>| word.as_ref().is_some_and(|word| !word.is_empty());
        if !is_known(&name) || !is_known(&secret) {
            let why =
                "The gateway has not connected to Team Gateway yet. Wait a minute and try again.";
            return Err(problem("relay_not_provisioned", why, 0));
        }
        let make = "gateway.relay.auth:make_upgrade_token";
        let token: String = any.function(make, (name, secret)).await?;
        Ok(Tuple {
            items: (token, base),
        })
    }),
    link!("_http_error", |any, code: i64, reason: String| async {
        any.other(ERROR).part_of("", refusal(code, &reason)).await
    }),
    link!("_post", |any, path: String, body: Value| async {
        let (token, base) = login(any).await?;
        let order = (format!("{base}{path}"), &token, body, LIMIT);
        let answer = async {
            let post = any.other("gateway.relay:_json_post");
            let scope = post.open("", order, json!({})).await?;
            let answer = async { content(&scope.object()?).await }.await;
            scope.leave(answer).await
        };
        read(any, answer.await, &token).await
    }),
    link!("_get", |any, path: String| async {
        let (token, base) = login(any).await?;
        let named = json!({
            "method": "GET",
            "headers": {"Authorization": format!("Bearer {token}"), "Accept": "application/json"},
        });
        let request = own(any, "urllib.request.Request")
            .part_of_named("", [format!("{base}{path}")], named)
            .await?;
        let answer = async {
            let open = own(any, "open_credentialed_url");
            let scope = open.open("", [request], json!({"timeout": LIMIT})).await?;
            let answer = async { content(&scope.object()?).await }.await;
            scope.leave(answer).await
        };
        read(any, answer.await, &token).await
    }),
    link!("portal_agents_url", |any| async {
        let state = any.other("hermes_cli.auth:get_provider_auth_state");
        let state = match state.make("", ["nous"]).await? {
            Some(state) if state.is_true().await? => json!(state),
            _ => json!({}),
        };
        let place = "hermes_cli.auth_nous:_nous_portal_base_url";
        let place: String = any.function(place, [state]).await?;
        Ok(format!("{place}/agents"))
    }),
    link!("managed_by", |any| async {
        let answer = own(any, "_get")
            .call::<Dict>("", ["/manage/access/list"])
            .await;
        match answer {
            Err(error) if is_ours(&error) && error.field("status") == 404 => Ok("connector"),
            answer => {
                let is_portal = answer?.0.get("managedBy").is_some_and(|by| by == "portal");
                Ok(if is_portal { "portal" } else { "connector" })
            }
        }
    }),
    link!("_managed_by_for_listing", |any| async {
        match own(any, "managed_by").call::<Value>("", ()).await {
            Err(error) if is_ours(&error) => Ok(json!("unknown")),
            known => known,
        }
    }),
    link!("request_link", |any, platform: String| async {
        new_code(any, &platform).await
    }),
    link!("link_code_state", |any, code: Value| async {
        let order = ("/manage/link/state", json!({"code": code}));
        let answer: Dict = own(any, "_post").call("", order).await?;
        let state = answer.0.get("state").filter(|state| is_true(state));
        Ok(json!({"state": state.unwrap_or(&json!("inactive")), "reason": answer.0.get("reason")}))
    }),
    link!("link_status", |any| async { all_accounts(any).await }),
    link!(
        "unlink",
        |any, platform: Value, platform_user_id: Value| async {
            let order = json!({"platform": platform, "platformUserId": platform_user_id});
            let order = ("/manage/unlink", order);
            own(any, "_post").call::<Value>("", order).await?;
            Ok(json!({"unlinked": true}))
        }
    ),
    link!("relay_link_verb", |any, params: Dict| async {
        let word = |key: &str| text_of(params.0.get(key));
        let platform = word("platform");
        let work = match word("action").as_str() {
            "request" => own(any, "request_link").call::<Dict>("", [platform]).await,
            "state" => own(any, "link_code_state").call("", [word("code")]).await,
            "status" => own(any, "link_status").call("", ()).await,
            "unlink" => {
                let person = word("platform_user_id");
                own(any, "unlink").call("", (platform, person)).await
            }
            _ => {
                let why = "Unknown relay-link action.";
                return Ok(json!({"ok": false, "error": "unknown_action", "message": why}));
            }
        };
        match work {
            Ok(Dict(answer)) => {
                let mut all = Map::from_iter([("ok".to_owned(), json!(true))]);
                all.extend(answer);
                Ok(Value::Object(all))
            }
            Err(error) if is_ours(&error) => Ok(json!({
                "ok": false, "error": error.field("code"), "message": error.text(), "status": error.field("status"),
            })),
            Err(error) => Err(error),
        }
    }),
];

const APPS: &str = "gateway.relay:relay_fronted_platforms";

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.relay.link:{name}"))
}

/// The error for the person. The dashboard translates `code`.
fn problem(code: &str, why: &str, status: i64) -> HermesError {
    let error = HermesError::new(ERROR, why);
    error.with("code", code).with("status", status)
}

fn is_ours(error: &HermesError) -> bool {
    error.class_name() == "RelayLinkError"
}

/// The code, the text and the number of the error for an answer of the connector.
fn refusal(status: i64, reason: &str) -> (&'static str, String, i64) {
    let (code, why) = match status {
        401 => (
            "relay_not_authorized",
            "Team Gateway no longer accepts this instance's credentials. Restart the gateway to reconnect it.",
        ),
        403 => (
            "platform_not_provisioned",
            "Team Gateway is not set up for this platform on this instance.",
        ),
        409 => (
            "instance_not_bound",
            "This instance is not bound to Team Gateway yet. Restart the gateway and try again.",
        ),
        408 | 429 | 500.. => (
            "connector_unavailable",
            "Team Gateway is not answering right now. Try again shortly.",
        ),
        _ if reason.is_empty() => {
            let why = format!("Team Gateway answered HTTP {status}.");
            return ("connector_refused", why, status);
        }
        _ => ("connector_refused", reason),
    };
    (code, why.to_owned(), status)
}

/// Where a person writes to the shared bot. It is `None` when the settings do not name the bot.
fn place_of_bot(platform: &str, code: Option<&str>, bot: &Map<String, Value>) -> Option<String> {
    match platform {
        "telegram" => {
            let name = word_of(bot, "username");
            let name = name.trim_start_matches('@');
            (!name.is_empty()).then(|| format!("https://t.me/{name}"))
        }
        "discord" => {
            let number = word_of(bot, "botId");
            (!number.is_empty()).then(|| format!("https://discord.com/users/{number}"))
        }
        "whatsapp" => {
            let number = bot.get("waNumber").filter(|number| is_true(number));
            let number = text_of(number.or_else(|| bot.get("botId")));
            let number: String = number.chars().filter(|sign| sign.is_numeric()).collect();
            let code = code.filter(|code| !code.is_empty());
            let order = code.map_or_else(|| "/link".to_owned(), |code| format!("/link {code}"));
            // Python keeps the slash here.
            let order = quote(&order).replace("%2F", "/");
            (!number.is_empty()).then(|| format!("https://wa.me/{number}?text={order}"))
        }
        _ => None,
    }
}

async fn login(any: &Live<'_>) -> Step<(String, String)> {
    let login: Tuple<(String, String)> = own(any, "_bearer_and_base").call("", ()).await?;
    Ok(login.items)
}

/// The JSON in an answer of the connector.
async fn content(answer: &Live<'_>) -> Step<Value> {
    let bytes: Bytes = answer.call("read", ()).await?;
    let text: String = answer.function("builtins:str", (bytes, "utf-8")).await?;
    let text = if text.is_empty() {
        "{}".to_owned()
    } else {
        text
    };
    answer.function("json:loads", [text]).await
}

/// The answer of the connector, or the error for the person. The error never has the login.
async fn read(any: &Live<'_>, answer: Step<Value>, token: &str) -> Step<Value> {
    let error = match answer {
        Ok(answer) => {
            return Ok(if answer.is_object() {
                answer
            } else {
                json!({})
            });
        }
        Err(error) => error,
    };
    if is_a(any, &error, &["urllib.error:HTTPError"]).await? {
        let tool = |name: &str| any.other(&format!("gateway.relay.http_diagnostics:{name}"));
        let body: Value = tool("read_error_body").call("", [&error]).await?;
        let why: Value = tool("connector_reason").call("", [body]).await?;
        let hidden = Tuple { items: [token] };
        let why: String = tool("redact_excerpt").call("", (why, hidden)).await?;
        let status = error.field("code").as_i64().unwrap_or_default();
        let (code, why, status) = refusal(status, &why);
        return Err(problem(code, &why, status).because(&error));
    }
    if is_a(any, &error, &["builtins:OSError", "builtins:ValueError"]).await? {
        let why = format!("Could not reach Team Gateway: {}", error.text());
        return Err(problem("connector_unreachable", &why, 0).because(&error));
    }
    Err(error)
}

async fn apps(any: &Live<'_>) -> Step<BTreeSet<String>> {
    let apps: Set<String> = any.function(APPS, ()).await?;
    Ok(apps.items.into_iter().collect())
}

/// A code for one use. The account that sends it to the bot belongs to this instance after that.
async fn new_code(any: &Live<'_>, platform: &str) -> Step<Value> {
    if !apps(any).await?.contains(platform) {
        let why = format!("Team Gateway does not carry {platform} on this instance.");
        return Err(problem("platform_not_fronted", &why, 0));
    }
    if own(any, "managed_by").call::<Value>("", ()).await? == "portal" {
        let why = "Accounts for this agent are linked from Nous Portal: open the agent there and use Message \
                   platforms.";
        return Err(problem("managed_by_portal", why, 409));
    }
    let order = ("/manage/link", json!({"platform": platform}));
    let answer: Dict = own(any, "_post").call("", order).await?;
    let code = word_of(&answer.0, "code");
    if code.is_empty() {
        let why = "Team Gateway did not issue a link code.";
        return Err(problem("connector_refused", why, 0));
    }
    let place: Value = own(any, "shared_bot_url")
        .call("", (platform, &code))
        .await?;
    Ok(json!({
        "platform": platform, "code": code, "command": format!("/link {code}"),
        "expires_at": answer.0.get("expiresAt"), "bot_url": place,
    }))
}

/// The accounts of this instance in each app, and where to write to the bot of the app.
async fn all_accounts(any: &Live<'_>) -> Step<Value> {
    let apps = apps(any).await?;
    let mut accounts = Map::new();
    let mut managed_by = json!("connector");
    if !apps.is_empty() {
        let order = ("/manage/link-status", json!({"platforms": &apps}));
        let answer: Dict = own(any, "_post").call("", order).await?;
        let rows = answer.0.get("statuses").and_then(Value::as_array);
        for row in rows.into_iter().flatten().filter_map(Value::as_object) {
            let known = row.get("accounts").filter(|known| is_true(known));
            let known = known.cloned().unwrap_or_else(|| json!([]));
            if let Some(app) = row.get("platform") {
                accounts.insert(str_of(app), known);
            }
        }
        managed_by = own(any, "_managed_by_for_listing").call("", ()).await?;
    }
    let portal: Value = own(any, "portal_agents_url").call("", ()).await?;
    let mut rows = Vec::new();
    for app in apps {
        let place: Value = own(any, "shared_bot_url").call("", [&app]).await?;
        let known = accounts.get(&app).cloned().unwrap_or_else(|| json!([]));
        rows.push(json!({"platform": app, "bot_url": place, "accounts": known}));
    }
    Ok(json!({"managed_by": managed_by, "portal_url": portal, "platforms": rows}))
}
