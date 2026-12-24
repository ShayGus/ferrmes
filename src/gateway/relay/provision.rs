//! The secret of this gateway for the connector. A gateway without one asks for it when it starts, and again later
//! when that fails.

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use super::{
    here,
    settings::{identities, some, variable},
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, is_a, log_error},
    pattern::Pattern,
    python::{NoValue, integer, is_true, json_dumps, number, parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Bytes, Tuple},
    },
};

/// The seconds for one request.
const LIMIT: f64 = 15.0;
const PROVISIONED: &str = "provisioned";
const SKIPPED: &str = "skipped";
const REFUSED: &str = "refused";
const FAILED: &str = "failed";
const IDP_KEYS: [&str; 4] = ["token_url", "client_id", "client_secret", "scope"];

/// A token, and not a text such as `unauthorized`.
static TOKEN: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::new(
        r"[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+){2,}|[A-Za-z0-9_-]{32,}",
        "",
    )
});

pub(in crate::gateway) const RULES: &[Rule] = &[
    here!(
        "_connector_url",
        |own, relay_dial_url: Value, path: String| async {
            let read = "gateway.relay.media:media_base_url";
            let base: String = own.function(read, [relay_dial_url]).await?;
            Ok(base + &path)
        }
    ),
    here!("_provision_url", |own, relay_dial_url: Value| async {
        let make = "gateway.relay:_connector_url";
        own.function::<String>(make, (relay_dial_url, "/relay/provision"))
            .await
    }),
    here!("_json_post", |own,
                         url: Value,
                         token: String,
                         body: Value,
                         timeout: Value| async {
        let body = json_dumps(&body)
            .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
        let named = json!({
            "data": Bytes(body.into_bytes()), "method": "POST", "headers": {
                "Authorization": format!("Bearer {token}"), "Content-Type": "application/json",
                "Accept": "application/json",
            },
        });
        let request = own.other("gateway.relay:urllib.request.Request");
        let request = request.part_of_named("", [url], named).await?;
        own.other("gateway.relay:open_tls_or_loopback_url")
            .part_of_named("", [request], json!({"timeout": timeout}))
            .await
    }),
    here!(
        "_post_provision",
        |own,
         provision_url: Value,
         access_token: String,
         gateway_id: Value,
         platform: Value,
         bot_id: Value,
         gateway_endpoint: Option<String>,
         route_keys: Value,
         instance_id: Value,
         wake_url: Value,
         display_name: Value,
         timeout: Value| async {
            let mut body = json!({
                "gatewayId": gateway_id, "platform": platform, "botId": bot_id,
                "gatewayEndpoint": gateway_endpoint.unwrap_or_default(), "routeKeys": route_keys,
            });
            let others = [
                ("instanceId", instance_id),
                ("wakeUrl", wake_url),
                ("displayName", display_name),
            ];
            for (key, value) in others {
                if is_true(&value) {
                    body[key] = value;
                }
            }
            let order = (provision_url, &access_token, body, timeout);
            let answer = async {
                let post = own.other("gateway.relay:_json_post");
                let scope = post.open("", order, json!({})).await?;
                let answer = async { content(&scope.object()?).await }.await;
                scope.leave(answer).await
            };
            match except(answer.await)? {
                Ok(Some(answer)) => credentials(answer),
                Ok(None) => Err(problem("connector returned a non-JSON response")),
                Err(error) => Err(why_not(own, error, &access_token).await?),
            }
        }
    ),
    here!("_resolve_relay_identity_token", |own| async {
        identity(own).await
    }),
    here!("self_provision_relay", |own| async {
        let result: Value = own.function("gateway.relay:_self_provision", ()).await?;
        Ok(result == PROVISIONED)
    }),
    here!("relay_provision_pending", |own| async {
        if is_unclaimed(own).await? || dial_url(own).await?.is_none() {
            return Ok(false);
        }
        Ok(auth(own).await?.is_none())
    }),
    here!("_self_provision", |own| async { provision(own).await }),
    here!("_provision_each_platform", |own,
                                       identities: Vec<
        Tuple<(String, String)>,
    >,
                                       gateway_id: String,
                                       post_kwargs: Map<
        String,
        Value,
    >| async {
        let mut end = Ending::default();
        for Tuple { items } in identities {
            end.ask(own, items, &gateway_id, &post_kwargs).await?;
        }
        Ok(Tuple {
            items: (end.names, end.refused, end.answer, end.problem),
        })
    }),
    here!("retry_self_provision", |own| async {
        let sleep = own.given("sleep");
        try_again(own, &sleep).await
    }),
    here!("_post_policy", |own,
                           policy_url: Value,
                           token: Value,
                           policy: Value,
                           timeout: Value| async {
        let post = own.other("gateway.relay:_json_post");
        let answer = async {
            let order = (policy_url, token, policy, timeout);
            let scope = post.open("", order, json!({})).await?;
            let status = async { scope.object()?.field::<i64>("status").await }.await;
            scope.leave(status).await
        };
        let error = match except(answer.await)? {
            Ok(status) => return Ok(json!(status)),
            Err(error) => error,
        };
        if is_a(own, &error, &["urllib.error:HTTPError"]).await? {
            return Ok(error.field("code").clone());
        }
        Err(not_reached(own, error).await?)
    }),
    here!("send_relay_policy", |own| async {
        send_policies(own).await
    }),
];

fn problem(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

/// The JSON in an answer, or nothing when it has another text.
async fn content(answer: &Live<'_>) -> Step<Option<Value>> {
    let bytes: Bytes = answer.call("read", ()).await?;
    let Ok(text) = String::from_utf8(bytes.0) else {
        return Ok(None);
    };
    match parse(&text) {
        Ok(content) => Ok(Some(content)),
        Err(NoValue::Broken) => Ok(None),
        Err(NoValue::OnlyPython) => answer.function("json:loads", [text]).await.map(Some),
    }
}

/// The connector gives the secret only once, and says so with `secretIssued: false` the next time.
fn credentials(answer: Value) -> Step<Value> {
    let Some(parts) = answer.as_object() else {
        return Err(problem("connector returned an unexpected response"));
    };
    let has_secret = parts.get("secret").is_some_and(is_true);
    if !has_secret && parts.get("secretIssued") != Some(&Value::Bool(false)) {
        let why = "connector returned an unexpected response (no secret)";
        return Err(problem(why));
    }
    Ok(answer)
}

async fn not_reached(own: &Live<'_>, error: HermesError) -> Step<HermesError> {
    if !is_a(own, &error, &["urllib.error:URLError"]).await? {
        return Ok(error);
    }
    let read = own.other("builtins:getattr");
    let reason = read.make("", (&error, "reason")).await?;
    let reason: String = own.function("builtins:str", [reason]).await?;
    Ok(problem(&format!("could not reach connector: {reason}")).because(&error))
}

/// The error for the person. It says who answered, and never has the token.
async fn why_not(own: &Live<'_>, error: HermesError, token: &str) -> Step<HermesError> {
    if !is_a(own, &error, &["urllib.error:HTTPError"]).await? {
        if is_a(own, &error, &["builtins:ValueError"]).await? {
            return Ok(problem("connector returned a non-JSON response").because(&error));
        }
        return not_reached(own, error).await;
    }
    let part = |name: &str| own.other(&format!("gateway.relay.http_diagnostics:{name}"));
    let secrets = Tuple { items: [token] };
    let body: Bytes = part("read_error_body").call("", [&error]).await?;
    let reason: String = part("connector_reason").call("", [&body]).await?;
    let detail: String = part("redact_excerpt").call("", (reason, &secrets)).await?;
    let code = number(error.field("code")).unwrap_or_default();
    if !detail.is_empty()
        && (400.0..500.0).contains(&code)
        && ![408.0, 429.0].contains(&code)
        && !part("answered_by_proxy").call::<bool>("", [&error]).await?
    {
        let why = format!("connector returned HTTP {code}: {detail}");
        return Ok(HermesError::new("gateway.relay:ProvisionRefused", why).because(&error));
    }
    let named = json!({"secrets": secrets});
    let mut why: String = part("describe_http_error")
        .call_named("", (&error, &body), named)
        .await?;
    if !detail.is_empty() {
        why.extend([": ", &detail]);
    }
    Ok(problem(&why).because(&error))
}

async fn is_unclaimed(own: &Live<'_>) -> Step<bool> {
    let ask = "hermes_cli.pool_claim:is_pool_unclaimed";
    Ok(is_true(&own.function(ask, ()).await?))
}

async fn dial_url(own: &Live<'_>) -> Step<Option<String>> {
    let url: Option<String> = own.function("gateway.relay:relay_url", ()).await?;
    Ok(url.filter(|url| !url.is_empty()))
}

/// The name of this gateway and its secret, when it has both.
async fn auth(own: &Live<'_>) -> Step<Option<(String, String)>> {
    let read = "gateway.relay:relay_connection_auth";
    let known: Tuple<(Option<String>, Option<String>)> = own.function(read, ()).await?;
    let (name, secret) = known.items;
    let known = name.zip(secret);
    Ok(known.filter(|(name, secret)| !name.is_empty() && !secret.is_empty()))
}

/// The token that shows the connector who asks: from the server of the person, or from the Nous Portal.
async fn identity(own: &Live<'_>) -> Step<String> {
    let mut known = Vec::with_capacity(IDP_KEYS.len());
    for key in IDP_KEYS {
        let name = format!("GATEWAY_RELAY_IDP_{}", key.to_uppercase());
        known.push(variable(own, &name).await?);
    }
    if known.first().is_none_or(String::is_empty) {
        let block: Value = own.function("gateway.relay:_gateway_cfg", ()).await?;
        for (value, key) in known.iter_mut().zip(IDP_KEYS) {
            if value.is_empty() {
                let given = block.get("idp").and_then(|idp| idp.get(key));
                strip(&text_of(given)).clone_into(value);
            }
        }
    }
    let [url, name, secret, scope] = known.as_slice() else {
        return Err(problem("no settings"));
    };
    if url.is_empty() {
        let read = async {
            let read = "hermes_cli.auth:resolve_nous_access_token";
            own.function::<String>(read, ()).await
        };
        let scope = own.other("gateway.relay:_launch_profile_scope");
        return scope.within("", (), read).await;
    }
    if name.is_empty() && secret.is_empty() {
        return ambient_token(own, url).await;
    }
    if name.is_empty() || secret.is_empty() {
        let missing = if secret.is_empty() {
            "client_secret"
        } else {
            "client_id"
        };
        return Err(problem(&format!(
            "gateway.idp.token_url is configured with a partial client credential ({missing} missing). Configure both \
             client_id and client_secret for the OAuth2 client_credentials grant, or neither to treat token_url as an \
             ambient token endpoint (plain GET returning the token)."
        )));
    }
    let mut form = Map::from_iter([
        ("grant_type".to_owned(), json!("client_credentials")),
        ("client_id".to_owned(), json!(name)),
        ("client_secret".to_owned(), json!(secret)),
    ]);
    if !scope.is_empty() {
        form.insert("scope".to_owned(), json!(scope));
    }
    let form: String = own.function("urllib.parse:urlencode", [form]).await?;
    let named = json!({
        "data": Bytes(form.into_bytes()), "method": "POST",
        "headers": {"Content-Type": "application/x-www-form-urlencoded", "Accept": "application/json"},
    });
    let answer = ask(own, url, named).await?;
    let answer = parse_as_python(own, &answer).await?;
    let token = answer.get("access_token").and_then(Value::as_str);
    let token = strip(token.unwrap_or_default());
    if token.is_empty() {
        let why = "IdP client_credentials response had no access_token";
        return Err(problem(why));
    }
    Ok(token.to_owned())
}

/// The text of an answer.
async fn ask(own: &Live<'_>, url: &str, named: Value) -> Step<String> {
    let request = own.other("gateway.relay:urllib.request.Request");
    let request = request.part_of_named("", [url], named).await?;
    let open = own.other("gateway.relay:urllib.request.urlopen");
    let scope = open.open("", [request], json!({"timeout": LIMIT})).await?;
    let text = async {
        let bytes = scope.object()?.make("read", ()).await?;
        own.function::<String>("builtins:bytes.decode", [bytes])
            .await
    };
    let text = text.await;
    scope.leave(text).await
}

/// `json.loads(text)` with the error of Python.
async fn parse_as_python(own: &Live<'_>, text: &str) -> Step<Value> {
    match parse(text) {
        Ok(value) => Ok(value),
        Err(_) => own.function("json:loads", [text]).await,
    }
}

/// An address on this computer that gives the token as its whole answer, or in JSON.
async fn ambient_token(own: &Live<'_>, url: &str) -> Step<String> {
    let named = json!({"method": "GET", "headers": {"Accept": "application/json, text/plain"}});
    let answer = ask(own, url, named).await?;
    let answer = strip(&answer);
    let token = if answer.starts_with('{') {
        let content = parse(answer).unwrap_or_default();
        let token = content.get("access_token").and_then(Value::as_str);
        strip(token.unwrap_or_default()).to_owned()
    } else if TOKEN.fits(answer).is_some() {
        answer.to_owned()
    } else {
        String::new()
    };
    if token.is_empty() {
        return Err(problem(
            "no client_id/client_secret configured, so gateway.idp.token_url was treated as an ambient token endpoint \
             (GET), but the response body was not a token. For the OAuth2 client_credentials grant, configure \
             client_id and client_secret alongside token_url.",
        ));
    }
    Ok(token)
}

/// Why the gateway has no secret, for `hermes status`.
async fn note(own: &Live<'_>, why: Option<String>) -> Step<()> {
    let module = own.other("importlib:import_module");
    let module = module.part_of("", ["gateway.relay"]).await?;
    module.set("_last_provision_problem", why).await
}

/// The same for a text that can hold a secret.
async fn note_hidden(own: &Live<'_>, why: &str) -> Step<()> {
    let hide = own.other("agent.redact:redact_sensitive_text");
    let why = hide.call_named("", [why], json!({"force": true})).await?;
    note(own, Some(why)).await
}

/// The apps with an answer, how many apps the connector refused, its last answer and the last problem.
type EndOfAll = (Vec<String>, usize, Map<String, Value>, Option<String>);

/// Asks for the secret of this gateway, for each app behind the relay. It does not stop the start of the gateway.
async fn provision(own: &Live<'_>) -> Step<&'static str> {
    if is_unclaimed(own).await? {
        return Ok(SKIPPED);
    }
    let Some(url) = dial_url(own).await? else {
        return Ok(SKIPPED);
    };
    if auth(own).await?.is_some() {
        tracing::info!("relay self-provision skipped: GATEWAY_RELAY_SECRET already set");
        return Ok(SKIPPED);
    }
    let address = own.function::<String>("gateway.relay:_provision_url", [&url]);
    let address = match address.await {
        Ok(address) => address,
        Err(error) if is_a(own, &error, &["builtins:ValueError"]).await? => {
            let why = format!("GATEWAY_RELAY_URL {}", error.text());
            tracing::warn!("relay self-provision skipped: {why}");
            note(own, Some(why)).await?;
            return Ok(FAILED);
        }
        Err(error) => return Err(error),
    };
    let token = own.function::<Value>("gateway.relay:_resolve_relay_identity_token", ());
    let token = match except(token.await)? {
        Ok(token) => token,
        Err(error) => {
            let why = format!("could not resolve identity token ({})", error.text());
            tracing::warn!("relay self-provision skipped: {why}");
            note_hidden(own, &why).await?;
            return Ok(FAILED);
        }
    };
    let read = |name: &str| own.other(&format!("gateway.relay:{name}"));
    let all = identities(own).await?;
    let computer = own.function::<String>("gateway.relay:socket.gethostname", ());
    let computer = match computer.await {
        Ok(name) => strip(&name).to_owned(),
        Err(error) if is_a(own, &error, &["builtins:OSError"]).await? => String::new(),
        Err(error) => return Err(error),
    };
    let name = variable(own, "GATEWAY_RELAY_ID").await?;
    let name = some(&name).unwrap_or_else(|| {
        let computer = some(&computer).unwrap_or_else(|| "hermes".to_owned());
        format!("gw-{computer}")
    });
    let endpoint: Option<String> = read("relay_endpoint").call("", ()).await?;
    let keys: Vec<String> = read("relay_route_keys").call("", ()).await?;
    let instance: Option<String> = read("relay_instance_id").call("", ()).await?;
    let wake: Option<String> = read("relay_wake_url").call("", ()).await?;
    let shown: Option<String> = read("relay_display_name").call("", ()).await?;
    let items = all.iter().cloned().map(|items| Tuple { items });
    let how = json!({
        "provision_url": address, "access_token": token, "gateway_id": name, "gateway_endpoint": endpoint,
        "route_keys": keys, "instance_id": instance, "wake_url": wake, "display_name": shown,
    });
    let ask = read("_provision_each_platform");
    let end: Tuple<EndOfAll> = ask.call_named("", [items.collect::<Vec<_>>()], how).await?;
    let (names, refused, answer, last) = end.items;
    if names.is_empty() {
        let all_names: Vec<_> = all.iter().map(|(name, _)| name.as_str()).collect();
        tracing::warn!(
            "relay self-provision failed for ALL platforms ({}); gateway will boot without relay auth and retry in the \
             background",
            all_names.join(",")
        );
        note(own, last).await?;
        return Ok(if refused == all.len() {
            REFUSED
        } else {
            FAILED
        });
    }
    if variable(own, "GATEWAY_RELAY_SECRET").await?.is_empty() {
        tracing::warn!(
            "relay self-provision withheld credentials for ALL platforms ({}): the connector holds a binding for \
             gateway_id={name} this caller could not prove ownership of; gateway will boot without relay auth. Recover \
             with POST /relay/rotate or pin GATEWAY_RELAY_SECRET",
            names.join(",")
        );
        let why = format!("connector withheld credentials for gateway_id={name}");
        note(own, Some(why)).await?;
        return Ok(REFUSED);
    }
    let tenant = some(&text_of(answer.get("tenant")));
    let own_name = some(&variable(own, "GATEWAY_RELAY_ID").await?);
    let inbound = endpoint.map_or("outbound-only", |_| "yes");
    tracing::info!(
        "relay self-provisioned (gateway_id={} tenant={} platforms={} routes={} inbound={inbound} instance={} wake={})",
        own_name.unwrap_or(name),
        tenant.as_deref().unwrap_or("?"),
        names.join(","),
        keys.len(),
        instance.as_deref().unwrap_or("unbound"),
        wake.map_or("none", |_| "yes")
    );
    note(own, None).await?;
    Ok(PROVISIONED)
}

/// What the connector said for each app.
#[derive(Default)]
struct Ending {
    names: Vec<String>,
    refused: usize,
    answer: Map<String, Value>,
    problem: Option<String>,
}

impl Ending {
    async fn ask(
        &mut self,
        own: &Live<'_>,
        (platform, bot): (String, String),
        gateway: &str,
        others: &Map<String, Value>,
    ) -> Step<()> {
        let mut named = others.clone();
        for (key, value) in [
            ("platform", platform.as_str()),
            ("bot_id", &bot),
            ("gateway_id", gateway),
        ] {
            named.insert(key.to_owned(), json!(value));
        }
        let post = own.other("gateway.relay:_post_provision");
        match post.call_named("", (), Value::Object(named)).await {
            Ok(answer) => self.answer = answer,
            Err(error) if is_a(own, &error, &["builtins:RuntimeError"]).await? => {
                if is_a(own, &error, &["gateway.relay:ProvisionRefused"]).await? {
                    self.refused += 1;
                }
                let why = error.text();
                tracing::warn!(
                    "relay self-provision failed for platform={platform} ({why}); continuing with the rest"
                );
                self.problem = Some(why);
                return Ok(());
            }
            Err(error) => return Err(error),
        }
        self.names.push(platform);
        let secret = text_of(self.answer.get("secret"));
        // Only the first answer has the secret. An answer without one must not remove it.
        if !secret.is_empty() && variable(own, "GATEWAY_RELAY_SECRET").await?.is_empty() {
            let name = some(&text_of(self.answer.get("gatewayId")));
            let name = name.unwrap_or_else(|| gateway.to_owned());
            let key = text_of(self.answer.get("deliveryKey"));
            let variables = own.other("os:environ");
            for (variable, value) in [("ID", name), ("SECRET", secret), ("DELIVERY_KEY", key)] {
                variables
                    .put("", format!("GATEWAY_RELAY_{variable}"), value)
                    .await?;
            }
        }
        Ok(())
    }
}

/// Runs a function of the relay in a thread, as the network is slow.
async fn in_thread<T: serde::de::DeserializeOwned>(own: &Live<'_>, name: &str) -> Step<T> {
    let context = own
        .other("contextvars:copy_context")
        .part_of("", ())
        .await?;
    let events = own
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let work = own.other(&format!("gateway.relay:{name}"));
    let run = context.part("run").await?;
    events
        .call("run_in_executor", (Value::Null, run, work))
        .await
}

async fn try_again(own: &Live<'_>, sleep: &Live<'_>) -> Step<bool> {
    // The seconds before each new try. The last one repeats.
    let pauses = own.other("gateway.relay:_PROVISION_RETRY_DELAYS_S");
    let pauses: Vec<f64> = pauses.field::<Tuple<_>>("").await?.items;
    let mut count = 0;
    let mut pause = pauses.first().copied().unwrap_or_default();
    loop {
        sleep.call::<Value>("", [pause]).await?;
        let ask = "gateway.relay:relay_provision_pending";
        if !is_true(&own.function(ask, ()).await?) {
            return Ok(false);
        }
        count += 1;
        let result = match except(in_thread::<String>(own, "_self_provision").await)? {
            Ok(result) => result,
            Err(error) => {
                let text = format!("relay self-provision retry {count} raised");
                log_error(own, "gateway.relay", "warning", &text, &error).await?;
                let why = some(&error.text()).unwrap_or_else(|| error.class_name().to_owned());
                note_hidden(own, &why).await?;
                FAILED.to_owned()
            }
        };
        if result == PROVISIONED {
            tracing::info!(
                "relay credentials obtained on self-provision retry {count}; reconnecting the relay"
            );
            except(in_thread::<Value>(own, "send_relay_policy").await)?.ok();
            if let Some(then) = own.given_or_none("on_provisioned") {
                then.call::<Value>("", ()).await?;
            }
            return Ok(true);
        }
        if result == SKIPPED {
            return Ok(false);
        }
        pause = if result == REFUSED {
            // A connector that says no with a reason changes that only when a person does something.
            let long = own.other("gateway.relay:_PROVISION_REFUSAL_RETRY_S");
            long.field("").await?
        } else {
            let next = pauses.get(count).or(pauses.last());
            next.copied().unwrap_or_default()
        };
        tracing::info!("relay self-provision retry {count} {result}; next attempt in {pause:.0}s");
    }
}

/// Tells the connector when the bot answers in a group, for each app behind the relay.
async fn send_policies(own: &Live<'_>) -> Step<bool> {
    let Some(url) = dial_url(own).await? else {
        return Ok(false);
    };
    let Some(known) = auth(own).await? else {
        return Ok(false);
    };
    let token = own.function::<String>("gateway.relay.auth:make_upgrade_token", known);
    let token = match except(token.await)? {
        Ok(token) => token,
        Err(error) => {
            tracing::warn!(
                "relay policy declaration failed to build token ({}); connector keeps prior policy",
                error.text()
            );
            return Ok(false);
        }
    };
    let address = own.function::<String>("gateway.relay:_connector_url", (url, "/relay/policy"));
    let address = match address.await {
        Ok(address) => address,
        Err(error) if is_a(own, &error, &["builtins:ValueError"]).await? => {
            tracing::warn!(
                "relay policy not declared: GATEWAY_RELAY_URL {}",
                error.text()
            );
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    let mut is_known = false;
    for (platform, _) in identities(own).await? {
        let read = "gateway.relay:relay_relevance_policy";
        let policy: Option<Map<String, Value>> = own.function(read, [&platform]).await?;
        let Some(policy) = policy else {
            continue;
        };
        let named = json!({"policy_url": address, "token": token, "policy": policy});
        let post = own.other("gateway.relay:_post_policy");
        let status = match except(post.call_named::<Value>("", (), named).await)? {
            Ok(status) => str_of(&status),
            Err(error) => {
                tracing::warn!(
                    "relay policy declaration failed for platform={platform} ({}); continuing",
                    error.text()
                );
                continue;
            }
        };
        if integer(&status) != Some(200) {
            tracing::warn!(
                "relay policy declaration for platform={platform} returned HTTP {status}; connector keeps \
                 prior/default policy"
            );
            continue;
        }
        is_known = true;
        let word = |key: &str| str_of(policy.get(key).unwrap_or(&Value::Null));
        let free = policy.get("freeResponseScopes").and_then(Value::as_array);
        tracing::info!(
            "relay policy declared (platform={} require_address={} free_scopes={} allow_bots={})",
            word("platform"),
            word("requireAddress"),
            free.map_or(0, Vec::len),
            word("allowOtherBots")
        );
    }
    Ok(is_known)
}
