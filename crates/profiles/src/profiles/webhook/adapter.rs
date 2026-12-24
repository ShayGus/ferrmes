//! The webhook adapter itself: what it holds, and its small doors to other parts.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, make},
    busy::{NONE, made},
    profiles::{http::Reply, regex},
    python::{str_of, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Object, Plain, is_true},
    },
    turn::tools::{given, inside, made_with, run_in, set_all, start_as},
};

macro_rules! adapter {
    ($name:literal) => {
        concat!("gateway.platforms.webhook:WebhookAdapter.", $name)
    };
}
macro_rules! webhook {
    ($name:literal) => {
        concat!("gateway.platforms.webhook:", $name)
    };
}

/// The Python program does this itself.
pub(in crate::profiles) const REFUSAL: &[Rule] = &[flow!(
    webhook!("_json_error"),
    |call, message: String, status: u16| async {
        Ok(json!(Reply::error(status, message).response()))
    }
)];

pub(in crate::profiles) const RULES: &[Rule] = &[
    plain!(webhook!("_is_loopback_host"), &[], |call,
                                                host: Option<
        String,
    >| {
        const LOCAL: [&str; 5] = [
            "127.0.0.1",
            "localhost",
            "::1",
            "ip6-localhost",
            "ip6-loopback",
        ];
        host.is_some_and(|host| LOCAL.contains(&&*strip(&host).to_lowercase()))
    }),
    flow!(adapter!("__init__"), |call| async {
        start(&Live::argument(call, "self")).await
    }),
    flow!(adapter!("token"), |call| async {
        token(&Live::argument(call, "self")).await
    }),
    flow!(adapter!("_handle_profile_ingress"), |call| async {
        for_profile(&Live::argument(call, "self")).await
    }),
    flow!(adapter!("_profile_scope"), |call, profile: Value| async {
        scope(&Live::argument(call, "profile"), &profile).await
    }),
    flow!(adapter!("_handle_batch_control"), |call| async {
        let this = Live::argument(call, "self");
        this.made_by(webhook!("handle_batch_control"), (&this, given("request")))
            .await
    }),
    flow!(adapter!("_github_env"), |call, profile: Value| async {
        environment(&Live::argument(call, "self"), &profile).await
    }),
    Rule::plain(
        "gateway.platforms.webhook_replay:_valid_timestamp",
        &[],
        |call| {
            let HermesPath { path } = call.get("path")?;
            let path = path.display();
            let problem = match call.get::<Value>("value")? {
                Value::Number(number) => return Some(number.as_f64()?.into()),
                Value::Object(value) if value.contains_key("$float") => "non-finite",
                Value::Object(value) if value.contains_key("$int") => {
                    let time = value["$int"].as_str()?.parse::<f64>().ok()?;
                    if time.is_finite() {
                        return Some(time.into());
                    }
                    "out-of-range"
                }
                _ => "non-numeric",
            };
            tracing::warn!("[webhook] Replay receipt ledger {path} has {problem} timestamp");
            let text = format!("replay receipt ledger {path} has {problem} timestamp");
            let error = "gateway.platforms.webhook_replay:LedgerUnavailable";
            Some(Answer::raises(HermesError::new(error, text)))
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook_filters:_op_regex",
        &[":_MISSING"],
        |call| {
            if call.get::<Value>("value")? == call.need::<Value>(":_MISSING")? {
                return Some(false.into());
            }
            let Plain(value) = call.get("value")?;
            let pattern = str_of(&call.get("pattern")?);
            regex::search(&pattern, &super::filters::text_of(&value)).map(Answer::from)
        },
    ),
    flow!("gateway.platforms.webhook_mcp_events:_json", |call| async {
        let near = Live::argument(call, "body");
        let send = near.other("aiohttp.web:json_response");
        send.make_named("", (given("body"),), json!({"status": given("status")}))
            .await
    })
    .keeps(&["body"]),
    flow!(
        "gateway.platforms.webhook_mcp_events:_store_cursor",
        |call| async {
            let near = Live::argument(call, "route_name");
            let args = (given("route_name"), given("cursor"));
            near.function::<()>("tools.mcp.events:store_cursor", args)
                .await
        }
    ),
    flow!(
        "gateway.platforms.webhook_mcp_events:_remove_route",
        |call| async {
            let near = Live::argument(call, "route_name");
            let route = given("route_name");
            let forget = made("operator:methodcaller", &("pop", &route, Value::Null));
            near.function::<()>("hermes_cli.webhook:_mutate_subscriptions", [forget])
                .await?;
            near.function::<()>("tools.mcp.events:drop_state", [route])
                .await
        }
    ),
    flow!(
        "gateway.platforms.tcp_site:has_live_listener",
        |call| async {
            let near = Live::argument(call, "host");
            let place = made("builtins:tuple", &[[given("host"), given("port")]]);
            let open = near.other("gateway.platforms.tcp_site:socket.create_connection");
            let work = async { Ok(()) };
            match open
                .within_named("", [place], json!({"timeout": 1.0}), work)
                .await
            {
                Ok(()) => Ok(true),
                Err(error) => {
                    let refused = Object::name("builtins:ConnectionRefusedError");
                    let is_refused: bool = near
                        .function("builtins:isinstance", (&error, refused))
                        .await?;
                    let os = Object::name("builtins:OSError");
                    if is_refused {
                        Ok(false)
                    } else if near.function("builtins:isinstance", (&error, os)).await? {
                        Ok(true) // no answer in time: somebody can still have the port
                    } else {
                        Err(error)
                    }
                }
            }
        }
    ),
];

/// The settings of the adapter, and everything empty that it holds while it runs.
async fn start(this: &Live<'_>) -> Done<()> {
    let config = this.given("config");
    let app = json!(Object::name(webhook!("Platform.WEBHOOK")));
    start_as(
        this,
        "gateway.platforms.base:BasePlatformAdapter",
        vec![json!(config), app],
    )
    .await?;
    let extra = config.part("extra").await?;
    let setting = |name: &str, default: Value| run_in(&extra, "get", vec![name.into(), default]);
    let whole = |name: &str, default: Value| made("builtins:int", &[setting(name, default)]);
    let host: Value = extra
        .call("get", ("host", Object::name(webhook!("DEFAULT_HOST"))))
        .await?;
    let home = made("hermes_constants:get_routing_process_hermes_home", &NONE);
    let file = Object::name(webhook!("_DYNAMIC_ROUTES_FILENAME"));
    let longest = json!(Object::name(webhook!("DEFAULT_SCRIPT_TIMEOUT_SECONDS")));
    let [dict, set] = ["builtins:dict", "builtins:set"].map(|kind| made(kind, &NONE));
    set_all(
        this,
        &[
            ("_host", Some(host).filter(is_true).unwrap_or_default()),
            (
                "_port",
                whole("port", json!(Object::name(webhook!("DEFAULT_PORT")))),
            ),
            ("_global_secret", setting("secret", "".into())),
            ("_static_routes", setting("routes", dict.clone())),
            // A served profile can stand in for the home of the process. The file belongs to the profile of the start.
            (
                "_subscriptions_path",
                made("operator:truediv", &(home, file)),
            ),
            ("_dynamic_routes", dict.clone()),
            ("_dynamic_routes_stat", Value::Null),
            ("_runner", Value::Null),
            ("_v1_signature_warned", set),
            ("_delivery_info", dict.clone()),
            ("_delivery_info_created", dict.clone()),
            ("_delivery_info_order", made("collections:deque", &NONE)),
            ("gateway_runner", Value::Null),
            ("_seen_deliveries", dict.clone()),
            ("_idempotency_ttl", 3600.into()),
            ("_seen_deliveries_next_prune_at", 0.0.into()),
            ("_replay_claim_lock", made("asyncio:Lock", &NONE)),
            ("_rate_counts", dict),
            ("_rate_limit", whole("rate_limit", 30.into())),
            ("_max_body_bytes", whole("max_body_bytes", 1_048_576.into())),
            (
                "_script_timeout_seconds",
                whole("script_timeout_seconds", longest),
            ),
        ],
    )
    .await?;
    let processor = json!({"script_timeout_seconds": inside(this, "_script_timeout_seconds")});
    let coalescer = json!({
        "dispatch": inside(this, "_spawn_agent_run"), "render": inside(this, "_render_prompt"),
    });
    let run = (Object::name(webhook!("run_cron_batch")), this);
    let batcher = json!({
        "run": made("functools:partial", &run), "clock": Object::name(webhook!("time.time")),
    });
    set_all(
        this,
        &[
            (
                "_routes",
                made("builtins:dict", &[inside(this, "_static_routes")]),
            ),
            (
                "_route_processor",
                made_with(webhook!("WebhookRouteProcessor"), &NONE, processor),
            ),
            (
                "_coalescer",
                made_with(webhook!("WebhookCoalescer"), &NONE, coalescer),
            ),
            (
                "_batcher",
                made_with(webhook!("CronEventBatcher"), &NONE, batcher),
            ),
        ],
    )
    .await
}

/// A text with the secrets that this adapter checks. It stays in Python. The routes of the file with the
/// subscriptions are not in it: they change while deliveries wait for their answer.
async fn token<'a>(this: &Live<'a>) -> Done<Option<Live<'a>>> {
    let own = inside(this, "_global_secret");
    let routes = this.part("_static_routes").await?;
    let mut secrets = serde_json::Map::new();
    for name in this
        .function::<Vec<String>>("builtins:list", [&routes])
        .await?
    {
        let route = made("operator:getitem", &(&routes, &name));
        let get = made("operator:methodcaller", &("get", "secret", &own));
        secrets.insert(name, made("operator:call", &(get, route)));
    }
    let write = this.other("json:dumps");
    write
        .make_named("", [json!([own, secrets])], json!({"sort_keys": true}))
        .await
}

/// Gives a request for a profile to the program that serves this profile.
async fn for_profile<'a>(this: &Live<'a>) -> Done<Option<Live<'a>>> {
    let request = this.given("request");
    let profile = this.make("_resolve_request_profile", [&request]).await?;
    let nobody = this.other(webhook!("_PROFILE_REJECTED"));
    let Some(profile) = profile else {
        return unknown(this).await;
    };
    if profile.same(&nobody).await? {
        return unknown(this).await;
    }
    let tail = run_in(&request, "match_info.get", vec!["tail".into(), "".into()]);
    let send = "gateway.platforms.shared_ingress:dispatch_profile_ingress";
    this.made_by(
        send,
        (inside(this, "gateway_runner"), profile, tail, &request),
    )
    .await
}

async fn unknown<'a>(this: &Live<'a>) -> Done<Option<Live<'a>>> {
    let refuse = webhook!("_json_error");
    this.made_by(refuse, ("Unknown or unconfigured profile", 404))
        .await
}

/// The settings and the secrets of the profile of a request. A request without a profile is for the profile of the
/// start.
async fn scope<'a>(near: &Live<'a>, profile: &Value) -> Done<Option<Live<'a>>> {
    let Some(name) = profile.as_str().filter(|name| !name.is_empty()) else {
        let start = "tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed";
        return near.made_by(start, ()).await;
    };
    let home = made("hermes_cli.profiles:get_profile_dir", &[name]);
    make(near, "gateway.run:_profile_runtime_scope", json!([home])).await
}

/// The variables for the `gh` program. A profile has its own login there, and never the one of the default profile. The
/// logins stay in Python.
async fn environment<'a>(this: &Live<'a>, profile: &Value) -> Done<Option<Live<'a>>> {
    const LOGINS: [&str; 2] = ["GH_TOKEN", "GITHUB_TOKEN"];
    if !profile
        .as_str()
        .is_some_and(|name| !name.is_empty() && name != "default")
    {
        return Ok(None);
    }
    let all = [Object::name(webhook!("os.environ"))];
    let variables = this.other("builtins:dict").part_of("", all).await?;
    for name in LOGINS {
        variables.make("pop", (name, Value::Null)).await?;
    }
    this.within("_profile_scope", [profile], async {
        for name in LOGINS {
            if let Some(login) = this
                .made_by("agent.secret_scope:get_secret", [name])
                .await?
                && login.is_true().await?
            {
                variables.put("", name, &login).await?;
            }
        }
        Ok(())
    })
    .await?;
    Ok(Some(variables))
}
