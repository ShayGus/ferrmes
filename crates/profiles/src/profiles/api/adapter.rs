//! What the HTTP interface holds, its table of addresses, and the queues between the thread of a turn and a client.

use serde_json::{Map, Value, json};
use tokio::sync::Mutex;

use crate::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{is_true, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Truth, Tuple},
    },
    turn::tools::{
        all_of, each_of, fields, given, inside, made_with, quiet, set_all, sleep, start_as, tell,
    },
};

macro_rules! api {
    ($name:literal) => {
        concat!("gateway.platforms.api_server:", $name)
    };
}
macro_rules! adapter {
    ($name:literal) => {
        concat!("gateway.platforms.api_server:APIServerAdapter.", $name)
    };
}
macro_rules! events {
    ($name:literal) => {
        concat!("gateway.platforms.api_server:_SessionEventQueue.", $name)
    };
}

const PUT_LATER: &str = events!("enqueue.<locals>._apply");
const WITH_PROFILE: &str =
    adapter!("_make_profile_prefix_middleware.<locals>.profile_prefix_middleware");
const END_OF_FIRE: &str = adapter!("_handle_cron_fire.<locals>.<lambda>");
const CHECKED: &str = api!("_require_auth.<locals>._wrapped");
const COUNTED: &str = api!("_admit_api_agent_request.<locals>._wrapped");
const FOR_ROOMS: &str = api!("_room_grant_delegate.<locals>._handler");
const FOR_RUNS: &str = api!("_run_route_delegate.<locals>._handler");
const RELEASE: &str = api!("_release_pending_api_work");

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(api!("ThreadSafeAsyncQueue.put_threadsafe"), |call| async {
        let this = Live::argument(call, "self");
        let event_loop = match this.given_or_none("loop") {
            Some(event_loop) => event_loop,
            None => this.part("_loop_ref").await?,
        };
        let put = (given("self.put_nowait"), given("item"));
        event_loop.call::<()>("call_soon_threadsafe", put).await
    })
    .keeps(&["item"]),
    flow!(api!("ThreadSafeAsyncQueue.__init__"), |call| async {
        let this = Live::argument(call, "self");
        let mut args = vec![given("self")];
        args.extend(each_of(&this.given("args")).await?);
        let named = all_of(call, "kwargs").await?.into();
        let start = this.other("asyncio:Queue.__init__");
        start.call_named::<()>("", args, named).await?;
        this.set("_loop_ref", made("asyncio:get_running_loop", &NONE))
            .await
    }),
    flow!(api!("_is_compressed_summary_message"), |call| async {
        let message = Live::argument(call, "message");
        if !message.is_one_of(&["builtins:dict"]).await? {
            return Ok(false.into());
        }
        let is_summary = "session_rules.turns:is_compaction_summary_message";
        message.function::<Value>(is_summary, [&message]).await
    }),
    flow!(
        api!("_project_client_message"),
        |call, message: Dictionary| async {
            for_client(&Live::argument(call, "message"), &message).await
        }
    ),
    flow!(api!("_IdempotencyCache.__init__"), |call| async {
        let this = Live::argument(call, "self");
        let rows = [
            ("_store", made("collections:OrderedDict", &NONE)),
            ("_inflight", made("builtins:dict", &NONE)),
            ("_ttl", given("ttl_seconds")),
            ("_max", given("max_items")),
        ];
        set_all(&this, &rows).await
    }),
    Rule::plain(events!("__init__"), &[], |_| {
        fields(&[
            ("loop", made("asyncio:get_running_loop", &NONE)),
            ("queue", made("asyncio:Queue", &NONE)),
            ("session_id", given("session_id")),
            ("run_id", given("run_id")),
            ("seq", 0.into()),
            // Events that a thread gave to the event loop and that are not in the queue yet, see `flush`.
            ("_inflight", 0.into()),
            ("_inflight_lock", made("threading:Lock", &NONE)),
        ])
    }),
    flow!(events!("payload"), |call| async {
        let this = Live::argument(call, "self");
        number_event(&this, &this.given("payload")).await?;
        Ok::<_, HermesError>(Tuple {
            items: (given("name"), given("payload")),
        })
    }),
    flow!(events!("enqueue"), |call| async {
        enqueue(&Live::argument(call, "self")).await
    }),
    inner!(PUT_LATER, |call| async {
        let this = Live::argument(call, "this");
        let put = this.call::<()>("queue.put_nowait", [given("event")]).await;
        this.call::<()>("_settle_one", ()).await?;
        put
    }),
    flow!(events!("_settle_one"), |call| async {
        count(&Live::argument(call, "self"), -1).await
    }),
    flow!(events!("flush"), |call| async {
        let this = Live::argument(call, "self");
        while this
            .hold("_inflight_lock", this.field::<i64>("_inflight"))
            .await?
            != 0
        {
            sleep(&this, 0).await?;
        }
        Ok::<_, HermesError>(())
    }),
    // Python makes these four when it loads the module. Then each request for one of these addresses comes to them.
    flow!(api!("_require_auth"), |call| async {
        wrapped(&Live::argument(call, "handler"), CHECKED).await
    }),
    flow!(CHECKED, |call| async {
        let own = Live::argument(call, "self");
        if let Some(refusal) = refused(&own, "_check_auth", json!({})).await? {
            return Ok(Some(refusal));
        }
        handle(call, &own).await
    }),
    flow!(api!("_admit_api_agent_request"), |call| async {
        wrapped(&Live::argument(call, "handler"), COUNTED).await
    }),
    flow!(COUNTED, |call| async {
        let own = Live::argument(call, "self");
        admit(&own, handle(call, &own)).await
    }),
    flow!(api!("_room_grant_delegate"), |call| async {
        delegate(&Live::argument(call, "name"), FOR_ROOMS).await
    }),
    flow!(FOR_ROOMS, |call, name: String| async {
        let near = Live::argument(call, "self");
        let [error, profile] =
            [api!("_openai_error"), api!("_api_request_profile")].map(Object::name);
        let named = json!({"_openai_error": error, "_api_request_profile": profile});
        let handler = near.other(&format!("gateway.platforms.api_server:_room_grants.{name}"));
        handler
            .make_named("", (&near, given("request")), named)
            .await
    }),
    flow!(api!("_run_route_delegate"), |call| async {
        delegate(&Live::argument(call, "name"), FOR_RUNS).await
    }),
    flow!(FOR_RUNS, |call, name: String| async {
        let near = Live::argument(call, "self");
        let server = made("importlib:import_module", &["gateway.platforms.api_server"]);
        let handler = near.other(&format!("gateway.platforms.api_server:_api_runs.{name}"));
        let named = json!({"_api_server": server});
        handler
            .make_named("", (&near, given("request")), named)
            .await
    }),
    flow!(adapter!("__init__"), |call| async {
        start(&Live::argument(call, "self")).await
    }),
    flow!(adapter!("mark_shutdown_requested"), |call| async {
        let this = Live::argument(call, "self");
        this.function::<Value>(api!("_api_runs._mark_shutdown_requested"), [&this])
            .await
    }),
    flow!(adapter!("_make_profile_prefix_middleware"), |call| async {
        let this = Live::argument(call, "self");
        let known = json!({"this": this});
        let layer = this
            .callback(WITH_PROFILE, known, &["request", "handler"])
            .await?;
        this.made_by("aiohttp.web:middleware", [layer]).await
    }),
    flow!(WITH_PROFILE, |call| async {
        with_profile(&Live::argument(call, "this")).await
    }),
    Rule::plain(
        adapter!("_http_route_table"),
        &[":_CRON_AVAILABLE"],
        |call| {
            Some(
                addresses(
                    call.need::<Value>(":_CRON_AVAILABLE")
                        .as_ref()
                        .is_some_and(is_true),
                )
                .into(),
            )
        },
    ),
    flow!(adapter!("_message_response"), |call| async {
        const SAFE: [&str; 16] = [
            "id",
            "session_id",
            "role",
            "content",
            "tool_call_id",
            "tool_calls",
            "tool_name",
            "timestamp",
            "token_count",
            "finish_reason",
            "reasoning",
            "reasoning_content",
            "display_kind",
            "content_truncated",
            "content_bytes",
            "content_chars",
        ];
        let message = Live::argument(call, "message");
        let message: Dictionary = message
            .function(api!("_project_client_message"), [&message])
            .await?;
        let safe = SAFE
            .iter()
            .filter_map(|key| Some((key.to_string(), message.named(key)?.clone())));
        Ok::<_, HermesError>(safe.collect::<Map<_, _>>())
    }),
    flow!(adapter!("_handle_cron_fire"), |call| async {
        fire(&Live::argument(call, "self")).await
    }),
    inner!(END_OF_FIRE, |call| async {
        let own = Live::argument(call, "own");
        own.function::<()>(RELEASE, (&own, given("reservation")))
            .await
    }),
];

/// A message without the marks of a summary. A summary of its own is an empty row that no client shows.
async fn for_client(near: &Live<'_>, message: &Dictionary) -> Done<Value> {
    const KEPT: [&str; 6] = [
        "id",
        "session_id",
        "role",
        "timestamp",
        "display_kind",
        "platform_message_id",
    ];
    let kind = message.some("display_metadata").and_then(|data| {
        Dictionary::of(data)?
            .named("notification_category")
            .cloned()
    });
    let empty = |mut rows: Map<String, Value>| {
        rows.insert("content".to_owned(), "".into());
        rows
    };
    let rows = |is_kept: &dyn Fn(&str) -> bool| {
        let rows = message.0.iter().filter_map(|(key, value)| {
            let key = key.as_str().filter(|key| is_kept(key))?;
            Some((key.to_owned(), value.clone()))
        });
        rows.collect::<Map<_, _>>()
    };
    if message.named("display_kind") == Some(&"hidden".into()) && kind == Some("diagnostic".into())
    {
        // The database keeps all of it. A client sees only that there is something.
        return Ok(empty(rows(&|key| KEPT.contains(&key))).into());
    }
    let show = "agent.compaction_display:project_compaction_message_for_display";
    if let Some(shown) = near.made_by(show, [near]).await? {
        return Ok(json!(shown));
    }
    let hidden = Object::name("agent.compaction_display:_COMPACTION_INTERNAL_FIELDS");
    let hidden: Vec<String> = near.function("builtins:list", [hidden]).await?;
    let mut shown = empty(rows(&|key| !hidden.iter().any(|name| name == key)));
    shown.insert("display_kind".to_owned(), "hidden".into());
    Ok(shown.into())
}

/// Only one thread at a time gives an event its number.
static NUMBERS: Mutex<()> = Mutex::const_new(());

/// Gives an event its number, its time and the names of its chat and its run, if it does not have them.
async fn number_event(this: &Live<'_>, payload: &Live<'_>) -> Done<()> {
    let guard = NUMBERS.lock().await;
    let number = this.field::<u64>("seq").await? + 1;
    this.set("seq", number).await?;
    drop(guard);
    let now = made("time:time", &NONE);
    let rows = [
        ("session_id", given("self.session_id")),
        ("run_id", given("self.run_id")),
        ("seq", number.into()),
        ("ts", now),
    ];
    for (key, value) in rows {
        tell(payload, "setdefault", (key, value)).await?;
    }
    Ok(())
}

/// Puts an event into the queue of the client. In another thread, the event loop has to do it.
async fn enqueue(this: &Live<'_>) -> Done<()> {
    let event = this
        .part_of("payload", (given("name"), given("payload")))
        .await?;
    let here = this.other("asyncio:get_running_loop").make("", ()).await;
    let here = match here {
        Err(error) if error.is("builtins:RuntimeError") => None,
        here => here?,
    };
    let own = this.part("loop").await?;
    if let Some(here) = here
        && here.same(&own).await?
    {
        return tell(this, "queue.put_nowait", [event]).await;
    }
    count(this, 1).await?;
    let known = json!({"this": this, "event": event});
    let put = this.callback(PUT_LATER, known, &[]).await?;
    match tell(&own, "call_soon_threadsafe", [put]).await {
        // The event loop has ended, and the client with it.
        Err(error) if error.is("builtins:RuntimeError") => tell(this, "_settle_one", ()).await,
        put => put,
    }
}

async fn count(this: &Live<'_>, more: i64) -> Done<()> {
    let work = async {
        let count: i64 = this.field("_inflight").await?;
        this.set("_inflight", count + more).await
    };
    this.hold("_inflight_lock", work).await
}

/// A function around a function of the adapter, with the name and the text of the original.
async fn wrapped<'a>(handler: &Live<'a>, name: &str) -> Done<Option<Live<'a>>> {
    let around = handler
        .callback(name, json!({"handler": handler}), &["self", "request"])
        .await?;
    handler
        .made_by("functools:update_wrapper", (around, handler))
        .await
}

/// A function of the adapter that gives the request to a function of another module.
async fn delegate<'a>(name: &Live<'a>, to: &str) -> Done<Option<Live<'a>>> {
    let text = given("name");
    let handler = name
        .callback(to, json!({"name": text}), &["self", "request"])
        .await?;
    if let Some(handler) = &handler {
        handler.set("__name__", text).await?;
    }
    Ok(handler)
}

/// The function of the adapter that a wrapper has inside.
async fn handle<'a>(call: &Call, own: &Live<'a>) -> Done<Option<Live<'a>>> {
    let handler = own.given("handler");
    let mut args = vec![json!(own), given("request")];
    let named = match own.given_or_none("args") {
        // A wrapper that Python made while it read the module.
        Some(more) => {
            args.extend(each_of(&more).await?);
            all_of(call, "kwargs").await?.into()
        }
        None => call.others(&["self", "request", "handler"]).into(),
    };
    handler.make_named("", args, named).await
}

/// The refusal of a check, if it has one.
async fn refused<'a>(own: &Live<'a>, check: &str, named: Value) -> Done<Option<Live<'a>>> {
    let refusal = own.make_named(check, [given("request")], named).await?;
    Ok(match refusal {
        Some(refusal) if refusal.is_true().await? => Some(refusal),
        _ => None,
    })
}

/// Counts a request before the first wait of its work. So a stop of the gateway does not miss it.
async fn admit<'a>(
    own: &Live<'a>,
    work: impl Future<Output = Done<Option<Live<'a>>>>,
) -> Done<Option<Live<'a>>> {
    let is_for_room = api!("_api_runs._uses_room_run_auth");
    let refusal = if own
        .function::<bool>(is_for_room, (own, given("request")))
        .await?
    {
        refused(own, "_check_run_auth", json!({"permission": "dispatch"})).await?
    } else {
        refused(own, "_check_auth", json!({})).await?
    };
    if refusal.is_some() {
        return Ok(refusal);
    }
    let ending = own.make("_draining_response", ()).await?;
    if ending.is_some() {
        return Ok(ending);
    }
    let reservation = own
        .other("builtins:dict")
        .part_of("", [json!({"active": true})])
        .await?;
    let current = own.other(api!("_api_agent_request_reservation"));
    let before = current.part_of("set", [&reservation]).await?;
    let waiting: i64 = own.field("_pending_agent_requests").await?;
    own.set("_pending_agent_requests", waiting + 1).await?;
    let done = work.await;
    own.function::<()>(RELEASE, (own, reservation)).await?;
    current.call::<()>("reset", [before]).await?;
    done
}

/// Does the work of a request with the settings of the profile in its address.
async fn with_profile<'a>(own: &Live<'a>) -> Done<Option<Live<'a>>> {
    let request = given("request");
    let profile = own.make("_resolve_request_profile", [&request]).await?;
    if let Some(profile) = &profile
        && profile.same(&own.other(api!("_PROFILE_REJECTED"))).await?
    {
        let refuse = "gateway.platforms.api_server_profile_prefix:rejection_response";
        return own.made_by(refuse, [request]).await;
    }
    let current = own.other(api!("_api_request_profile"));
    let before = current.part_of("set", [&profile]).await?;
    let work = async { own.given("handler").make("", [request]).await };
    let done = own.within("_profile_scope", [&profile], work).await;
    current.call::<()>("reset", [before]).await?;
    done
}

/// All addresses, with the function of the adapter that answers each one.
fn addresses(has_cron: bool) -> Value {
    const ROWS: [(&str, &str, &str); 31] = [
        ("GET", "/health", "_handle_health"),
        ("GET", "/health/detailed", "_handle_health_detailed"),
        ("GET", "/v1/health", "_handle_health"),
        ("GET", "/v1/models", "_handle_models"),
        ("GET", "/api/model/options", "_handle_model_options"),
        ("GET", "/v1/capabilities", "_handle_capabilities"),
        ("GET", "/v1/skills", "_handle_skills"),
        ("GET", "/v1/toolsets", "_handle_toolsets"),
        ("GET", "/api/sessions", "_handle_list_sessions"),
        ("POST", "/api/sessions", "_handle_create_session"),
        ("GET", "/api/sessions/{session_id}", "_handle_get_session"),
        (
            "PATCH",
            "/api/sessions/{session_id}",
            "_handle_patch_session",
        ),
        (
            "DELETE",
            "/api/sessions/{session_id}",
            "_handle_delete_session",
        ),
        (
            "GET",
            "/api/sessions/{session_id}/messages",
            "_handle_session_messages",
        ),
        (
            "GET",
            "/api/sessions/{session_id}/messages/{message_id}",
            "_handle_session_message",
        ),
        (
            "POST",
            "/api/sessions/{session_id}/fork",
            "_handle_fork_session",
        ),
        (
            "POST",
            "/api/sessions/{session_id}/chat",
            "_handle_session_chat",
        ),
        (
            "POST",
            "/api/sessions/{session_id}/chat/stream",
            "_handle_session_chat_stream",
        ),
        (
            "POST",
            "/api/sessions/{session_id}/model",
            "_handle_session_model_lock",
        ),
        ("POST", "/v1/chat/completions", "_handle_chat_completions"),
        ("POST", "/v1/responses", "_handle_responses"),
        ("GET", "/v1/responses/{response_id}", "_handle_get_response"),
        (
            "DELETE",
            "/v1/responses/{response_id}",
            "_handle_delete_response",
        ),
        // The app itself checks who sends these events. The other program has no key of this interface.
        (
            "POST",
            "/api/platforms/{platform}/events",
            "_handle_platform_event_callback",
        ),
        ("GET", "/api/jobs", "_handle_list_jobs"),
        ("POST", "/api/jobs", "_handle_create_job"),
        ("GET", "/api/jobs/{job_id}", "_handle_get_job"),
        ("PATCH", "/api/jobs/{job_id}", "_handle_update_job"),
        ("DELETE", "/api/jobs/{job_id}", "_handle_delete_job"),
        ("POST", "/api/jobs/{job_id}/pause", "_handle_pause_job"),
        ("POST", "/api/jobs/{job_id}/resume", "_handle_resume_job"),
    ];
    let row = |method: &str, path: &str, handler: &str| {
        json!(Tuple {
            items: (method, path, given(&format!("self.{handler}")))
        })
    };
    let mut rows: Vec<_> = ROWS
        .iter()
        .map(|(method, path, handler)| row(method, path, handler))
        .collect();
    rows.push(row("POST", "/api/jobs/{job_id}/run", "_handle_run_job"));
    let more = [
        api!("_room_grants._http_routes"),
        api!("_api_runs._http_routes"),
    ]
    .map(|routes| made(routes, &[given("self")]));
    // A signed token from the server of Nous allows this one, and not the key of this interface.
    let cron = has_cron.then(|| row("POST", "/api/cron/fire", "_handle_cron_fire"));
    let all = (rows, &more[0], &more[1], Vec::from_iter(cron));
    made("builtins:list", &[made("itertools:chain", &all)])
}

/// The settings of the interface, and everything empty that it holds while it runs.
#[expect(clippy::too_many_lines, reason = "it is one list of fields")]
async fn start(this: &Live<'_>) -> Done<()> {
    let config = this.given("config");
    let app = json!(Object::name(api!("Platform.API_SERVER")));
    start_as(
        this,
        "gateway.platforms.base:BasePlatformAdapter",
        vec![json!(config), app],
    )
    .await?;
    let extra = match config.child("extra").await? {
        Some(extra) if extra.is_true().await? => extra,
        _ => this.other("builtins:dict").part_of("", ()).await?,
    };
    let setting =
        |key: &str, default: Value| made("operator:call", &(inside(&extra, "get"), key, default));
    let secret = |name: &str| made(api!("_get_scoped_secret"), &(name, ""));
    let own = |method: &str, args: Vec<Value>| {
        let args: Vec<_> = [given(&format!("self.{method}"))]
            .into_iter()
            .chain(args)
            .collect();
        made("operator:call", &args)
    };
    let yes_or_no = |key: &str, default: bool| {
        let named = json!({"default": default});
        made_with(
            api!("_coerce_request_bool"),
            &[setting(key, Value::Null)],
            named,
        )
    };
    let origins = made(api!("os.getenv"), &("API_SERVER_CORS_ORIGINS", ""));
    let address = this
        .other(api!("listen_address"))
        .part_of("", [&extra])
        .await?;
    let [host, port] = [0, 1].map(|place| made("operator:getitem", &(&address, place)));
    set_all(
        this,
        &[
            ("_host", host),
            ("_port", port),
            ("_api_key", setting("key", secret("API_SERVER_KEY"))),
            (
                "_cors_origins",
                own(
                    "_parse_cors_origins",
                    vec![setting("cors_origins", origins)],
                ),
            ),
            (
                "_model_name",
                own(
                    "_resolve_model_name",
                    vec![setting("model_name", secret("API_SERVER_MODEL_NAME"))],
                ),
            ),
            // The name that a client uses for a model, and the model, the provider, the key and the address behind it.
            (
                "_model_routes",
                own(
                    "_parse_model_routes",
                    vec![setting("model_routes", Value::Null)],
                ),
            ),
            // Many programs have the name of an `OpenAI` model inside, so the name of a request alone changes nothing.
            (
                "_direct_model_requests",
                yes_or_no("direct_model_requests", false),
            ),
            // Some strict clients do not know these events.
            (
                "_tool_progress_events",
                yes_or_no("tool_progress_events", true),
            ),
            ("_app", Value::Null),
            ("_runner", Value::Null),
            ("_site", Value::Null),
            ("_drain_gate", made(api!("_api_drain.DrainGate"), &NONE)),
        ],
    )
    .await?;
    start_state(this).await
}

/// The databases of the interface and its counts, all empty.
async fn start_state(this: &Live<'_>) -> Done<()> {
    let own = |method: &str| made("operator:call", &[given(&format!("self.{method}"))]);
    let dict = made("builtins:dict", &NONE);
    let home = made("hermes_constants:get_hermes_home", &NONE);
    let gate = json!({"drain_gate": given("self._drain_gate")});
    set_all(
        this,
        &[
            // The answers of this home. A profile with its own address gets its own list.
            (
                "_response_store",
                made_with(api!("ResponseStore"), &NONE, gate),
            ),
            ("_response_store_home", made("builtins:str", &[home])),
            ("_response_stores", dict.clone()),
            ("_response_store_lock", made("threading:Lock", &NONE)),
        ],
    )
    .await?;
    let named = json!({"store_factory": Object::name(api!("RunIdempotencyStore"))});
    let runs = this.other(api!("_api_runs._initialize_run_state"));
    runs.call_named::<()>("", [this], named).await?;
    let output = json!({"default": 0});
    let output = json!(
        this.make_named(
            "_resolve_api_server_int",
            ["history_tool_output_max_chars"],
            output
        )
        .await?
    );
    set_all(
        this,
        &[
            ("_session_db", Value::Null),
            ("_home_stores", dict.clone()),
            ("_session_db_cache_lock", made("threading:Lock", &NONE)),
            ("_session_db_cache_closed", false.into()),
            // The last model that worked, for each key of a chat. It helps when the settings give no model for a moment.
            ("_last_resolved_model", dict.clone()),
            ("_session_db_lock", Value::Null),
            ("_max_concurrent_runs", own("_resolve_max_concurrent_runs")),
            ("_history_tool_output_max_chars", output),
            ("_inflight_agent_runs", 0.into()),
            ("_shutdown_interruptible_agents", dict),
            (
                "_memory_sessions",
                made(api!("ApiServerMemorySessions"), &NONE),
            ),
            ("gateway_runner", Value::Null),
            ("_pending_agent_requests", 0.into()),
            ("_metrics_day", own("_metrics_day_key")),
            ("_metrics_requests_today", 0.into()),
            ("_metrics_messages_today", 0.into()),
            ("_metrics_tokens_today", 0.into()),
            ("_metrics_latency_ms", made("builtins:list", &NONE)),
            ("_metrics_last_request_at", Value::Null),
            ("_metrics_last_heartbeat_at", Value::Null),
        ],
    )
    .await
}

/// An answer with a JSON body, as `web.json_response`.
fn reply(status: u16, body: Value) -> Value {
    made_with(
        api!("web.json_response"),
        &[body],
        json!({"status": status}),
    )
}

/// The server of Nous starts a timed job. A signed token says that it is this server.
async fn fire(own: &Live<'_>) -> Done<Value> {
    // The time to wait for the start of the gateway begins here, so that the check of the token is a part of it.
    let clock = own
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let begin: f64 = clock.call("time", ()).await?;
    let request = own.given("request");
    let login: String = request.call("headers.get", ("Authorization", "")).await?;
    let token = login.strip_prefix("Bearer ").map_or_default(strip);
    let verify = |name: &str| own.other(&format!("plugins.cron_providers.chronos.verify:{name}"));
    let verifier = verify("get_fire_verifier").make("", ()).await?;
    let mut named = Dictionary::default();
    named.put("token", token);
    named.update(verify("fire_verification_settings").call("", ()).await?);
    let check = own.other(api!("_call_verifier"));
    let claims = check.make_named("", [verifier], named.into()).await;
    let claims = except(claims)?.unwrap_or_else(|error| {
        // Nobody may start a job when the check breaks.
        tracing::error!(
            "cron fire: verifier crashed; rejecting token: {}",
            error.text()
        );
        None
    });
    if claims.is_none() {
        let who: Value = own.call("_request_audit_log_suffix", [&request]).await?;
        tracing::warn!("cron fire: rejected invalid token: {}", str_of(&who));
        return Ok(reply(401, json!({"error": "invalid fire token"})));
    }
    if let Some(ending) = own.make("_draining_response", ()).await? {
        return Ok(json!(ending));
    }
    let scope = own
        .other(api!("_reserve_pending_api_work"))
        .open("", [own], json!({}))
        .await?;
    let reservation = scope.object()?;
    let done = start_job(own, &request, &reservation, begin).await;
    scope.leave(done).await
}

async fn start_job(
    own: &Live<'_>,
    request: &Live<'_>,
    reservation: &Live<'_>,
    begin: f64,
) -> Done<Value> {
    let body = quiet(request.call::<Value>("json", ()).await)?.filter(is_true);
    let body = body.as_ref().and_then(Dictionary::of).unwrap_or_default();
    let Some(job) = body.some("job_id") else {
        return Ok(reply(400, json!({"error": "missing job_id"})));
    };
    // `hermes pause` stops all jobs. The server tries again later. A sender without a token does not see this.
    let is_paused = own.other("agent.estop:check_paused");
    let is_paused = is_paused
        .call::<Value>("", ("cron-webhook", Object::name(api!("logger"))))
        .await;
    let is_paused = match is_paused {
        Err(error)
            if error.is("builtins:ImportError") || error.is("builtins:ModuleNotFoundError") =>
        {
            false
        }
        is_paused => is_true(&is_paused?),
    };
    if is_paused {
        let mut refusal = reply(
            503,
            json!({"error": "hermes is paused (ESTOP)", "job_id": job}),
        );
        refusal["named"]["headers"] = json!({"Retry-After": "60"});
        return Ok(refusal);
    }
    let cron = |name: &str| own.other(&format!("cron.scheduler_provider:{name}"));
    let provider = cron("resolve_cron_scheduler").part_of("", ()).await?;
    let started = own.other("gateway.platforms.api_server_fire_startup:live_adapters_once_started");
    let named = json!({"received_at": begin});
    let started = started
        .part_of_named("", (own, request, job), named)
        .await?;
    if let Some(refusal) = started.item(0).await? {
        return Ok(json!(refusal));
    }
    let adapters = json!(started.item(1).await?);
    if !cron("provider_supports_split_fire")
        .call::<Truth>("", [&provider])
        .await?
        .0
    {
        // An older provider does both steps in one, and the two steps would go around it.
        return detach(
            own,
            reservation,
            (inside(&provider, "fire_due"), job.clone()),
            &adapters,
            job,
        )
        .await;
    }
    // The start of the job is in the database before the server gets its answer. With `fire_at`, a second message about
    // the same time does nothing.
    let when = json!({"occurrence": body.value("fire_at")});
    let claim = async {
        let more: Value = cron("provider_claim_fire_kwargs")
            .call_named("", [&provider], when)
            .await?;
        let args = (inside(&provider, "claim_fire"), job);
        own.other("asyncio:to_thread")
            .make_named("", args, more)
            .await
    };
    match except(claim.await)? {
        Err(error) => {
            tracing::error!(
                "cron fire admission failed for {}: {}",
                str_of(job),
                error.text()
            );
            Ok(reply(
                503,
                json!({"error": "cron fire admission failed", "job_id": job}),
            ))
        }
        Ok(None) => Ok(reply(200, json!({"status": "duplicate", "job_id": job}))),
        Ok(Some(claimed)) => {
            let run = (inside(&provider, "fire_claimed"), json!(claimed));
            detach(own, reservation, run, &adapters, job).await
        }
    }
}

/// Runs the job in the background. The end of the task gives the place of the request back.
async fn detach(
    own: &Live<'_>,
    reservation: &Live<'_>,
    run: (Value, Value),
    adapters: &Value,
    job: &Value,
) -> Done<Value> {
    let event_loop = made("asyncio:get_running_loop", &NONE);
    let named = json!({"adapters": adapters, "loop": event_loop});
    let work = own
        .other(api!("_api_runs.on_turn_executor"))
        .later_named("", run, named)
        .await?;
    let start = own.other(api!("asyncio.create_task"));
    let task = start.later("", [work]).await?;
    reservation.put("", "detached", true).await?;
    let known = json!({"own": own, "reservation": reservation});
    let end = own.callback(END_OF_FIRE, known, &["_task"]).await?;
    if let Some(task) = &task {
        tell(task, "add_done_callback", [end]).await?;
    }
    let named = json!({"tolerate_missing": true});
    own.call_named::<()>("_track_background_task", [task], named)
        .await?;
    Ok(reply(202, json!({"status": "accepted", "job_id": job})))
}
