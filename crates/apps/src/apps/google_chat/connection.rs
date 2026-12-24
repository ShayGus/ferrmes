//! The connection to Google Chat: its start and its end, the stream of new messages, and who may call the bot over the
//! web.

use serde_json::{Value, json};

use super::{HERE, files::LOGIN};
use crate::{
    apps::text::text_of,
    commands::step::{Step, bound, except, is_a, log_error},
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

/// The module, for its log.
const MODULE: &str = "plugins.platforms.google_chat.adapter";
/// The key of the person whose turn it is.
const TURN: &str = "plugins.platforms.google_chat.adapter:_TURN_SENDER";
const BASE: &str = "gateway.platforms.base:BasePlatformAdapter.";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.google_chat.adapter:_sender_key_bound",
        |call| async { bound(call, TURN, Live::argument(call, "key")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_turn_sender_bound",
        |call, raw: Value| async {
            let any = Live::name(call, TURN);
            let key = key_of(&any, &raw).await?;
            let bind = any.other(&format!("{HERE}_sender_key_bound"));
            bind.part_of("", [key]).await.map(|scope| json!(scope))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.handle_message",
        |call| async {
            let me = Live::argument(call, "self");
            let event = me.given("event");
            let base = me.other(&format!("{BASE}handle_message"));
            in_turn(&event, base.run("", (&me, &event))).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._process_message_background",
        |call| async {
            let me = Live::argument(call, "self");
            let event = me.given("event");
            let base = me.other(&format!("{BASE}_process_message_background"));
            in_turn(&event, base.run("", (&me, &event, me.given("session_key")))).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.claim_admission_turn",
        |call, raw_message: Value| async {
            let event = Live::argument(call, "event");
            let is_restored =
                raw_message.is_null() && event.is_on("_restored_native_input").await?;
            let scope = if is_restored {
                let user: Value = event.field("source.user_id").await?;
                let user = strip(&text_of(Some(&user))).to_lowercase();
                let is_address = user.contains('@') && !user.starts_with("users/");
                let key = if is_address { user.as_str() } else { "" };
                let bind = event.other(&format!("{HERE}_sender_key_bound"));
                bind.part_of("", [key]).await?
            } else {
                let bind = event.other(&format!("{HERE}_turn_sender_bound"));
                bind.part_of("", [event.given("raw_message")]).await?
            };
            Step::Ok(json!(scope))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.claim_follow_up_event",
        |call| async {
            let event = Live::argument(call, "event");
            let turn = event.other(TURN);
            let first: Value = turn.call("get", ()).await?;
            let work = async { call.give::<Value>(&event).await.map(drop) };
            in_turn(&event, work).await?;
            let raw: Value = event.field("raw_message").await?;
            if raw.is_object() && key_of(&event, &raw).await? != first {
                // Two people asked in one turn, so its files belong to nobody.
                turn.run("set", [""]).await?;
            }
            Step::Ok(())
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._handle_setup_files_command",
        |call| async {
            let me = Live::argument(call, "self");
            let names = ["chat_id", "thread_id", "raw_text", "sender_email"];
            let [chat, thread, text, address] = names.map(|name| me.given(name));
            me.function::<bool>(
                "plugins.platforms.google_chat.setup_files:handle_setup_files_command",
                (&me, chat, thread, text, address),
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._new_authed_http",
        |call| async {
            // Each call needs its own connection, because `httplib2` is not made for more than one thread.
            let me = Live::argument(call, "self");
            let http = me
                .other(&format!("{HERE}httplib2.Http"))
                .part_of_named("", (), json!({"timeout": 30}))
                .await?;
            me.other(&format!("{HERE}AuthorizedHttp"))
                .part_of_named("", [me.child("_credentials").await?], json!({"http": http}))
                .await
                .map(|http| json!(http))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._log_background_failure",
        |call| async {
            let future = Live::argument(call, "future");
            if let Err(error) = except(future.make("result", ()).await)? {
                let text = "[GoogleChat] Background inbound processing failed";
                log_error(&future, MODULE, "error", text, &error).await?;
            }
            Step::Ok(())
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._loop_accepts_callbacks",
        |call| async {
            let Some(events) = Live::optional(call, "loop") else {
                return Ok(false);
            };
            match events.method("is_closed").await? {
                Some(is_closed) => is_closed.says("", ()).await.map(|is_closed| !is_closed),
                None => Step::Ok(true),
            }
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._submit_on_loop",
        |call| async { submit(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._on_pubsub_message",
        |call| async {
            let me = Live::argument(call, "self");
            let handle = me.part("_handle_pubsub_message").await?;
            let scope = own_scope(&me).await?;
            scope.run("run", (handle, me.given("message"))).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._load_user_oauth",
        |call| async { load_logins(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._check_subscription",
        |call| async { check_list(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._run_supervisor",
        |call| async { listen(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_CachedGoogleAuthRequest.__init__",
        |call| async {
            let me = Live::argument(call, "self");
            let lock = me
                .other(&format!("{HERE}threading.Lock"))
                .part_of("", ())
                .await?;
            for (name, value) in [
                ("_request", json!(me.given("request"))),
                ("_ttl_seconds", json!(me.given("ttl_seconds"))),
                ("_lock", json!(lock)),
                ("_cache", json!({})),
            ] {
                me.set(name, value).await?;
            }
            Step::Ok(())
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_CachedGoogleAuthRequest.__call__",
        |call, url: String, method: String, kwargs: Value| async {
            fetch_keys(&Live::argument(call, "self"), &url, &method, kwargs)
                .await
                .map(|answer| json!(answer))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_get_google_id_token_request",
        |call| async {
            let any = Live::name(
                call,
                "plugins.platforms.google_chat.adapter:_google_id_token_request_lock",
            );
            any.hold("", way_to_keys(&any)).await.map(|way| json!(way))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_verify_google_id_token",
        |call| async {
            let token = Live::argument(call, "token");
            let library = library(&token, "google.oauth2.id_token").await?;
            let way = token.other(&format!("{HERE}_get_google_id_token_request"));
            let way = way.part_of("", ()).await?;
            library
                .part_of(
                    "verify_oauth2_token",
                    (&token, way, token.given("audience")),
                )
                .await
                .map(|claims| json!(claims))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.verify_http_event_request",
        |call, auth_header: String| async {
            let problem = caller(&Live::argument(call, "self"), &auth_header).await?;
            Step::Ok(Tuple {
                items: (problem.is_none(), problem.unwrap_or_default()),
            })
        }
    ),
];

/// The key of the person who wrote this message. Something else than a message has none.
async fn key_of(any: &Live<'_>, raw: &Value) -> Step<Value> {
    if !raw.is_object() {
        return Ok(Value::Null);
    }
    any.function(&format!("{HERE}_sender_token_key"), [raw])
        .await
}

/// Does the work for the person who wrote this message. A later message must not change whose login sends the files of a
/// turn.
async fn in_turn(event: &Live<'_>, work: impl Future<Output = Step<()>>) -> Step<()> {
    let raw = event.child("raw_message").await?;
    event
        .other(&format!("{HERE}_turn_sender_bound"))
        .within("", [raw], work)
        .await
}

/// Runs a function of a library in a thread of its own, because it waits for the network.
async fn in_a_thread<'a>(
    me: &Live<'a>,
    work: &Live<'_>,
    args: &[Value],
    named: Value,
) -> Step<Option<Live<'a>>> {
    let mut all = vec![json!(work)];
    all.extend_from_slice(args);
    me.other(&format!("{HERE}asyncio.to_thread"))
        .make_named("", all, named)
        .await
}

/// A copy of what `connect` ran in: the profile of the bot. A thread of Google does not know it.
async fn own_scope<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    match me.child("_scope_ctx").await? {
        Some(scope) => scope.part_of("copy", ()).await,
        None => {
            let copy = me.other(&format!("{HERE}contextvars.copy_context"));
            copy.part_of("", ()).await
        }
    }
}

/// Gives a message from a thread of Google to the event loop. When the loop has ended, Google sends the message again.
async fn submit(me: &Live<'_>) -> Step<()> {
    let events = me.child("_loop").await?;
    if !me.says("_loop_accepts_callbacks", [&events]).await? {
        tracing::warn!("[GoogleChat] Loop not accepting callbacks; dropping event");
        return Ok(());
    }
    let work = async {
        let start = me.other("agent.async_utils:safe_schedule_threadsafe");
        let named = json!({
            "logger": me.other(&format!("{HERE}logger")),
            "log_message": "[GoogleChat] Failed to schedule background callback",
            "log_level": 30,
        });
        let args = (start, me.given("coro"), events);
        own_scope(me).await?.later_named("run", args, named).await
    };
    match work.await {
        Err(error) if is_a(me, &error, &["builtins:RuntimeError"]).await? => {
            tracing::warn!("[GoogleChat] Loop closed between check and submit");
            Ok(())
        }
        Ok(Some(future)) => {
            let tell = me.part("_log_background_failure").await?;
            future.run("add_done_callback", [tell]).await
        }
        done => done.map(drop),
    }
}

/// Loads the login that all people of an old setup share. A login of one person comes with the first file of this
/// person. Without a login the bot can still write, but it cannot send files.
async fn load_logins(me: &Live<'_>) -> Step<()> {
    let own = |name: &str| me.other(&format!("{LOGIN}{name}"));
    let work = async {
        let login = in_a_thread(me, &own("load_user_credentials"), &[], json!({})).await?;
        if let Some(login) = &login {
            me.set("_user_credentials", login).await?;
            let build = own("build_user_chat_service");
            let service = in_a_thread(me, &build, &[json!(login)], json!({})).await?;
            me.set("_user_chat_api", service).await?;
            tracing::info!(
                "[GoogleChat] Legacy user OAuth loaded — fallback attachment delivery enabled"
            );
        }
        let people = in_a_thread(me, &own("list_authorized_emails"), &[], json!({})).await?;
        let people: Vec<String> = match people {
            Some(people) => people.field("").await?,
            None => Vec::new(),
        };
        if !people.is_empty() {
            tracing::info!(
                "[GoogleChat] {} per-user OAuth tokens on disk: {}",
                people.len(),
                people.join(", ")
            );
        } else if login.is_none() {
            tracing::info!(
                "[GoogleChat] No user OAuth tokens at setup — file attachments will degrade to text-only fallback. Each user runs /setup-files once in their own DM to enable native attachments."
            );
        }
        Step::Ok(())
    };
    if let Err(error) = except(work.await)? {
        let text: String = me.function(&format!("{HERE}_exc_text"), [&error]).await?;
        tracing::warn!(
            "[GoogleChat] User OAuth load failed (attachments will degrade to text-only fallback): {text}"
        );
        me.set("_user_chat_api", Value::Null).await?;
        me.set("_user_credentials", Value::Null).await?;
    }
    Ok(())
}

/// Ends the connection for a reason that a person must repair.
async fn give_up(me: &Live<'_>, code: &str, message: &str) -> Step<()> {
    let named = json!({"code": code, "message": message, "retryable": false});
    me.run_named("_set_fatal_error", (), named).await
}

/// Writes why the start did not work. The result is always `false`.
async fn no_start(
    me: &Live<'_>,
    line: &str,
    error: &HermesError,
    code: &str,
    can_repeat: bool,
) -> Step<bool> {
    let named = json!({"retryable": can_repeat});
    me.call_named("_connect_failed", (line, error, code), named)
        .await
}

/// The code and the words for an error of Google that does not go away. The last field of a row has them.
async fn lasting(
    me: &Live<'_>,
    error: &HermesError,
    kinds: [(&str, &'static str, &'static str); 2],
) -> Step<Option<(&'static str, &'static str)>> {
    for (kind, code, message) in kinds {
        let class = format!("{HERE}gax_exceptions.{kind}");
        if is_a(me, error, &[&class]).await? {
            return Ok(Some((code, message)));
        }
    }
    Ok(None)
}

/// Looks whether the list of new messages is there, and whether the bot may read it.
async fn check_list(me: &Live<'_>) -> Step<bool> {
    let named = json!({"credentials": me.given("credentials")});
    let client = me
        .other(&format!("{HERE}pubsub_v1.SubscriberClient"))
        .part_of_named("", (), named)
        .await?;
    me.set("_subscriber", &client).await?;
    let ask = client.part("get_subscription").await?;
    let named = json!({"request": {"subscription": me.given("subscription_path")}});
    let Err(error) = except(in_a_thread(me, &ask, &[], named).await)? else {
        return Ok(true);
    };
    let kinds = [
        (
            "NotFound",
            "subscription_not_found",
            "Pub/Sub subscription not found at configured path",
        ),
        (
            "PermissionDenied",
            "subscription_permission",
            "Service Account lacks roles/pubsub.subscriber on the subscription",
        ),
    ];
    if let Some((code, message)) = lasting(me, &error, kinds).await? {
        give_up(me, code, message).await?;
        return Ok(false);
    }
    let line = "[GoogleChat] subscription.get failed: %s";
    no_start(me, line, &error, "subscription_check", true).await
}

async fn connect(me: &Live<'_>) -> Step<bool> {
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    if !own("_load_google_modules").says("", ()).await? {
        let message = "google-cloud-pubsub / google-api-python-client not installed";
        give_up(me, "missing_deps", message).await?;
        return Ok(false);
    }
    let events = own("asyncio.get_running_loop").later("", ()).await?;
    me.set("_loop", events).await?;
    let scope = own("contextvars.copy_context").part_of("", ()).await?;
    me.set("_scope_ctx", scope).await?;
    let settings = async {
        let place: Tuple<(Value, Value)> = me.call("_validate_config", ()).await?;
        let key = me.make("_load_sa_credentials", ()).await?;
        Step::Ok((place.items, key))
    };
    let ((project, list), key) = match settings.await {
        Err(error)
            if is_a(
                me,
                &error,
                &["builtins:ValueError", "builtins:FileNotFoundError"],
            )
            .await? =>
        {
            let line = "[GoogleChat] Config validation failed: %s";
            return no_start(me, line, &error, "config_invalid", false).await;
        }
        settings => settings?,
    };
    for (name, value) in [
        ("_project_id", json!(project)),
        ("_subscription_path", json!(list)),
        ("_credentials", json!(key)),
    ] {
        me.set(name, value).await?;
    }
    let named = json!({"credentials": key, "cache_discovery": false});
    let args = ["chat".into(), "v1".into()];
    let service = in_a_thread(me, &own("build_service"), &args, named).await;
    match except(service)? {
        Ok(service) => me.set("_chat_api", service).await?,
        Err(error) => {
            let line = "[GoogleChat] Failed to build Chat API client: %s";
            return no_start(me, line, &error, "chat_api_init", false).await;
        }
    }
    me.run("_load_user_oauth", ()).await?;
    let load = me.part("_thread_count_store.load").await?;
    if let Err(error) = except(in_a_thread(me, &load, &[], json!({})).await)? {
        let text = "[GoogleChat] thread-count store load failed (treating all threads as fresh)";
        log_error(me, MODULE, "warning", text, &error).await?;
    }
    let has_list = !list.is_null();
    if has_list && !me.says("_check_subscription", (&list, &key)).await? {
        return Ok(false);
    }
    let bot = find_bot(me).await?;
    let task = if has_list {
        let work = me.later("_run_supervisor", ()).await?;
        own("asyncio.create_task").later("", [work]).await?
    } else {
        None
    };
    me.set("_supervisor_task", task).await?;
    me.run("_mark_connected", ()).await?;
    let or = |value: &Value, other: &str| {
        if is_true(value) {
            str_of(value)
        } else {
            other.to_owned()
        }
    };
    let [count, size]: [Value; 2] = [
        me.field("_max_messages").await?,
        me.field("_max_bytes").await?,
    ];
    tracing::info!(
        "[GoogleChat] Connected; project={}, inbound={}, subscription={}, bot_user_id={}, flow_control(msgs={}, bytes={})",
        or(&project, "<unset>"),
        if has_list { "pubsub" } else { "http" },
        if is_true(&list) {
            "<redacted>"
        } else {
            "<none>"
        },
        or(&bot, "<unresolved>"),
        str_of(&count),
        str_of(&size)
    );
    me.run("_wire_plugin_handlers", [Value::Null]).await?;
    Ok(true)
}

/// Finds the number of the bot: in its file, or in the list of the people of a room.
async fn find_bot(me: &Live<'_>) -> Step<Value> {
    let known: Value = me.call("_load_cached_bot_id", ()).await?;
    me.set("_bot_user_id", &known).await?;
    if is_true(&known) {
        return Ok(known);
    }
    let found: Value = me.call("_resolve_bot_user_id", ()).await?;
    me.set("_bot_user_id", &found).await?;
    if is_true(&found) {
        me.run("_save_cached_bot_id", [&found]).await?;
    } else {
        tracing::info!(
            "[GoogleChat] bot_user_id not yet resolved; will resolve on first addedToSpace or member lookup"
        );
    }
    Ok(found)
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    me.set("_shutting_down", true).await?;
    if let Some(task) = me.child("_supervisor_task").await?
        && !task.says("done", ()).await?
    {
        task.run("cancel", ()).await?;
        let wait = me.other(&format!("{HERE}asyncio.wait_for"));
        let ended = wait.run_named("", [task], json!({"timeout": 5.0})).await;
        if let Err(error) = ended {
            let is_expected = is_cancelled(&error)
                || !error.is_cancel() && is_a(me, &error, &["builtins:TimeoutError"]).await?;
            if !is_expected {
                return Err(error);
            }
        }
    }
    if let Some(stream) = me.child("_streaming_pull_future").await? {
        let end = async {
            stream.run("cancel", ()).await?;
            let result = stream.part("result").await?;
            in_a_thread(me, &result, &[10.0.into()], json!({})).await
        };
        except(end.await)?.ok();
        me.set("_streaming_pull_future", Value::Null).await?;
    }
    if let Some(client) = me.child("_subscriber").await? {
        let end = async {
            let close = client.part("close").await?;
            in_a_thread(me, &close, &[], json!({})).await
        };
        except(end.await)?.ok();
        me.set("_subscriber", Value::Null).await?;
    }
    me.run("_mark_disconnected", ()).await?;
    tracing::info!("[GoogleChat] Disconnected");
    Ok(())
}

/// Whether somebody cancelled the task that gave this error.
fn is_cancelled(error: &HermesError) -> bool {
    error.class_name() == "CancelledError"
}

/// Keeps the stream of new messages open. After an error it waits longer each time, and at last it gives up.
async fn listen(me: &Live<'_>) -> Step<()> {
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    let mut tries = 0;
    while !me.is_on("_shutting_down").await? {
        let limits = json!({
            "max_messages": me.child("_max_messages").await?, "max_bytes": me.child("_max_bytes").await?,
        });
        let limits = own("pubsub_v1.types.FlowControl").part_of_named("", (), limits);
        let limits = limits.await?;
        let work = async {
            let take = me.part("_on_pubsub_message").await?;
            let named = json!({"callback": take, "flow_control": limits});
            let list = me.child("_subscription_path").await?;
            let stream = me
                .part_of_named("_subscriber.subscribe", [list], named)
                .await?;
            me.set("_streaming_pull_future", &stream).await?;
            if tries > 0 {
                tracing::info!("[GoogleChat] Pub/Sub stream reconnected after {tries} attempts");
            }
            tries = 0;
            let end = stream.part("result").await?;
            in_a_thread(me, &end, &[], json!({})).await?;
            me.is_on("_shutting_down").await
        };
        let error = match work.await {
            Ok(true) => return Ok(()),
            Ok(false) => continue,
            Err(error) if is_cancelled(&error) => return Ok(()),
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => error,
        };
        let kinds = [
            (
                "Unauthenticated",
                "pubsub_auth",
                "Pub/Sub authentication failed; check service-account credentials and gateway logs",
            ),
            (
                "PermissionDenied",
                "pubsub_permission",
                "SA lacks pubsub.subscriber on the subscription",
            ),
        ];
        if let Some((code, message)) = lasting(me, &error, kinds).await? {
            return give_up(me, code, message).await;
        }
        tries += 1;
        let most: i32 = me.field("_MAX_RECONNECT_ATTEMPTS").await?;
        let text: String = own("_exc_text").call("", [&error]).await?;
        tracing::warn!("[GoogleChat] Pub/Sub stream died (attempt {tries}/{most}): {text}");
        if tries >= most {
            let message = format!("Pub/Sub reconnect failed {tries} times; giving up");
            return give_up(me, "pubsub_reconnect_exhausted", &message).await;
        }
        let first: f64 = me.field("_RECONNECT_BASE_DELAY").await?;
        let longest: f64 = me.field("_RECONNECT_MAX_DELAY").await?;
        let pause = (first * 2_f64.powi(tries - 1)).min(longest);
        let pause: f64 = own("random.uniform").call("", (0, pause)).await?;
        match own("asyncio.sleep").run("", [pause]).await {
            Err(error) if is_cancelled(&error) => return Ok(()),
            done => done?,
        }
    }
    Ok(())
}

/// A library of Google that checks who calls the bot.
async fn library<'a>(any: &Live<'a>, name: &str) -> Step<Live<'a>> {
    match any
        .other("importlib:import_module")
        .part_of("", [name])
        .await
    {
        Err(error) if is_a(any, &error, &["builtins:ImportError"]).await? => Err(HermesError::new(
            "builtins:RuntimeError",
            "google-auth is required for Google Chat HTTP callbacks",
        )
        .because(&error)),
        library => library,
    }
}

/// The way to the public keys of Google. All bots share it, and it keeps the keys for some minutes.
async fn way_to_keys<'a>(any: &Live<'a>) -> Step<Live<'a>> {
    let known = any.other(&format!("{HERE}_google_id_token_request"));
    if let Some(known) = known.child("").await? {
        return Ok(known);
    }
    let library = library(any, "google.auth.transport.requests").await?;
    let way = library.part_of("Request", ()).await?;
    let way = any
        .other(&format!("{HERE}_CachedGoogleAuthRequest"))
        .part_of("", [way])
        .await?;
    any.other(&format!("{HERE}__dict__"))
        .put("", "_google_id_token_request", &way)
        .await?;
    Ok(way)
}

/// Asks for something, and keeps a good answer for some minutes.
async fn fetch_keys<'a>(
    me: &Live<'a>,
    address: &str,
    method: &str,
    mut named: Value,
) -> Step<Live<'a>> {
    named["url"] = address.into();
    named["method"] = method.into();
    let key = Tuple {
        items: (method.to_uppercase(), address),
    };
    if key.items.0 != "GET" {
        return me.part_of_named("_request", (), named).await;
    }
    let clock = me.other(&format!("{HERE}time.monotonic"));
    let now: f64 = clock.call("", ()).await?;
    let known = async {
        let Some(known) = me.make("_cache.get", [&key]).await? else {
            return Ok(None);
        };
        if known.value::<f64>(0).await? > now {
            known.item(1).await
        } else {
            Ok(None)
        }
    };
    if let Some(known) = me.hold("_lock", known).await? {
        return Ok(known);
    }
    let answer = me.part_of_named("_request", (), named).await?;
    let status: Option<Value> = answer.known_field("status").await?;
    if status.is_some_and(|status| status == 200) {
        let life: f64 = me.field("_ttl_seconds").await?;
        let row = Tuple {
            items: (now + life, &answer),
        };
        me.hold("_lock", async { me.put("_cache", &key, row).await })
            .await?;
    }
    Ok(answer)
}

/// Why this caller is not Google, or `None` when it is.
async fn caller(me: &Live<'_>, header: &str) -> Step<Option<&'static str>> {
    let audience: Value = me.field("_http_events_audience").await?;
    let account: Value = me.field("_http_events_service_account_email").await?;
    if !is_true(&audience) || !is_true(&account) {
        return Ok(Some("google_chat_http_events_not_configured"));
    }
    let token = header
        .strip_prefix("Bearer ")
        .map(strip)
        .unwrap_or_default();
    if token.is_empty() {
        return Ok(Some("missing_google_bearer"));
    }
    let check = me.other(&format!("{HERE}_verify_google_id_token"));
    let claims = async {
        let claims = check.part_of("", (token, audience)).await?;
        claims.call::<Value>("get", ["email"]).await
    };
    let address = match except(claims.await)? {
        Ok(address) => strip(&text_of(Some(&address))).to_lowercase(),
        Err(error) => {
            let text: String = me.function(&format!("{HERE}_exc_text"), [&error]).await?;
            tracing::warn!("[GoogleChat] HTTP event bearer verification failed: {text}");
            return Ok(Some("invalid_google_bearer"));
        }
    };
    let account = str_of(&account);
    let mut known = account
        .split(',')
        .map(strip)
        .filter(|name| !name.is_empty());
    Ok((!known.any(|name| name.to_lowercase() == address))
        .then_some("unexpected_google_bearer_identity"))
}
