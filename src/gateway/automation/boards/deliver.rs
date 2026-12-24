//! One subscription gets its news: messages for the person, and a wake for the agent of the chat.

use serde_json::{Value, json};

use super::{
    filled,
    route::{metadata_of, workspace_of},
    words::{Event, WAKES, words_of},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    busy::{NONE, made, values},
    delivery::objects::translated,
    python::{first_letters, repr, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Set, Tuple, is_true, members},
    },
    turn::tools::{attributes, inside, or_nothing, set_all, some, tell},
};

/// After so many errors one after the other the chat is gone. At 5 seconds for each look this is about one minute.
const MAX_FAILURES: &str = "gateway.kanban_watchers_notifier:MAX_SEND_FAILURES";
const OFF_LOOP: &str = "gateway.kanban_watchers_notifier:_to_thread_process_service";
const SCOPE: &str = "gateway.run:_async_profile_runtime_scope";
const DELIVER: &str = "gateway.wake:deliver_wake";
const SOURCE: &str = "gateway.session:SessionSource";
const EXISTS: &str = "hermes_cli.profiles:profile_exists";
const PING: &str =
    "gateway.kanban_watchers_notifier:_KanbanNotification._send_event.<locals>.send_ping";

const OWN: &[&str] = &[
    "d",
    "ev",
    "exc",
    "platform_cls",
    "runner",
    "self",
    "sub_fail_counts",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.__init__",
        |call| async { begin(&Live::argument(call, "self"), &Live::argument(call, "d")).await }
    )
    .keeps(OWN),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.rewind",
        |call| async {
            let own = Live::argument(call, "self");
            let news = own.part("d").await?;
            let [now, old]: [Value; 2] = values(&news, &["cursor", "old_cursor"]).await?;
            let old = if old.is_null() { 0.into() } else { old };
            change(&own, "_kanban_rewind", vec![now, old]).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.advance",
        |call| async {
            let own = Live::argument(call, "self");
            let [now]: [Value; 1] = values(&own.part("d").await?, &["cursor"]).await?;
            change(&own, "_kanban_advance", vec![now]).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.unsub",
        |call| async { change(&Live::argument(call, "self"), "_kanban_unsub", vec![]).await }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.clear_failures",
        |call| async {
            let own = Live::argument(call, "self");
            let key = inside(&own, "sub_key");
            own.make("sub_fail_counts.pop", (key, Value::Null)).await?;
            Ok(())
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.delivery_failed",
        |call, fmt: String, prefix: Value, drop_fmt: String| async {
            let own = Live::argument(call, "self");
            let prefix = members(&prefix).cloned().unwrap_or_default();
            failed(&own, &fmt, prefix, &drop_fmt).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification._wake_failed",
        |call, fmt: Value| async {
            let own = Live::argument(call, "self");
            let prefix = Tuple {
                items: [inside(&own, "task_id")],
            };
            let drop = "kanban notifier: dropping subscription %s on %s after %d consecutive wake \
                failures";
            let error = Object::argument("exc");
            tell(&own, "delivery_failed", (fmt, prefix, drop, error, true)).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.format_event",
        |call| async {
            let own = Live::argument(call, "self");
            let event = Event::of(&Live::argument(call, "ev")).await?;
            let Some(words) = words_of(&event, &own).await? else {
                return Ok(None);
            };
            let (message, end, detail) = words.items;
            if let Some(end) = end {
                own.set("wake_handoff", end).await?;
            }
            if let Some(detail) = detail {
                own.set("wake_review_detail", detail).await?;
            }
            Ok(Some(message))
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.build_wake_text",
        |call| async { wake_text(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification._log_woke",
        |call| async {
            let names = ["task_id", "platform_str", "sub_profile", "wake_kinds"];
            let own = Live::argument(call, "self");
            let [task, app, profile, kinds] = attributes(&own, names).await?;
            let sub: Dictionary = own.field("sub").await?;
            let kinds: Vec<_> = members(&kinds).into_iter().flatten().map(repr).collect();
            tracing::info!(
                "kanban notifier: woke agent for {} on {}/{} profile={} events={{{}}}",
                str_of(&task),
                str_of(&app),
                str_of(&sub.value("chat_id")),
                some(&profile).map_or_else(|| "default".to_owned(), str_of),
                kinds.join(", ")
            );
            Ok(())
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification._served_wake_profile",
        |call| async {
            let own = Live::argument(call, "self");
            let [profile] = attributes(&own, ["sub_profile"]).await?;
            let is_served = is_true(&profile) && serves_many(&own).await?;
            Ok(is_served.then_some(profile))
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification._owner_scope",
        |call| async {
            let own = Live::argument(call, "self");
            let profile: Value = own.call("_served_wake_profile", ()).await?;
            if !is_true(&profile) {
                return own.other("contextlib:nullcontext").part_of("", ()).await;
            }
            let sub: Dictionary = own.field("sub").await?;
            let named = json!({
                "platform": inside(&own, "plat"),
                "chat_id": sub.value("chat_id"),
                "profile": profile,
            });
            let source = own.other(SOURCE).part_of_named("", (), named).await?;
            let run = own.part("runner").await?;
            let home = "_resolve_profile_home_for_source";
            let home = run.make(home, [source]).await?;
            own.other(SCOPE).part_of("", [home]).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.wake",
        |call| async { wake(&Live::argument(call, "self")).await }
    ),
    flow!(PING, |call, chat: Value, text: Value| async {
        let app = Live::argument(call, "adapter");
        let named = json!({"metadata": Object::argument("metadata")});
        let sent = app.make_named("send", (chat, text), named).await?;
        tell(&Live::argument(call, "results"), "append", [sent]).await
    })
    .keeps(&["adapter", "metadata", "results"]),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification._send_event",
        |call, msg: Value| async {
            send(
                &Live::argument(call, "self"),
                &Live::argument(call, "ev"),
                msg,
            )
            .await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification._send_pings",
        |call| async { send_all(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_KanbanNotification.deliver",
        |call| async { deliver(&Live::argument(call, "self")).await }
    ),
];

async fn begin(own: &Live<'_>, news: &Live<'_>) -> Done<()> {
    let [sub, task, board]: [Value; 3] = values(news, &["sub", "task", "board"]).await?;
    let row = Dictionary::or_empty(Some(&sub));
    let id = row.value("task_id");
    let mut title = id.clone();
    let mut worker = Value::Null;
    if let Some(task) = news.make("get", ["task"]).await? {
        [title, worker] = attributes(&task, ["title", "assignee"]).await?;
    }
    let say = async |key: &str, values: Value| {
        translated(own, &format!("gateway.kanban.ping.{key}"), values).await
    };
    let mut board_tag = String::new();
    if is_true(&board) {
        board_tag = say("board_tag", json!({"board": board})).await?;
    }
    let mut worker_tag = String::new();
    if is_true(&worker) {
        worker_tag = say("assignee_tag", json!({"assignee": worker})).await?;
    }
    let head = json!({"board_tag": board_tag, "assignee_tag": worker_tag, "task_id": id});
    let head = say("head", head).await?;
    let thread = or_nothing(&row.value("thread_id"));
    let key = (&id, row.value("platform"), row.value("chat_id"), thread);
    let mode = row.some("delivery_mode").map(str_of);
    let mode = mode.as_deref().unwrap_or("notify");
    let nothing = || json!("");
    let rows = [
        ("runner", json!(Object::argument("runner"))),
        ("d", json!(news)),
        ("platform_cls", json!(Object::argument("platform_cls"))),
        (
            "sub_fail_counts",
            json!(Object::argument("sub_fail_counts")),
        ),
        ("sub", made("operator:getitem", &(news, "sub"))),
        ("task", task),
        ("board_slug", board),
        (
            "platform_str",
            or_nothing(&row.value("platform")).to_lowercase().into(),
        ),
        ("task_id", id.clone()),
        (
            "sub_profile",
            or_nothing(&row.value("notifier_profile")).into(),
        ),
        ("title", first_letters(&str_of(&title), 120).into()),
        ("board_tag", board_tag.into()),
        ("head", head.into()),
        // The wake needs the key also when no message goes out.
        ("sub_key", json!(Tuple { items: key })),
        ("wake_agent", ["notify+wake", "wake"].contains(&mode).into()),
        ("send_passive", (mode != "wake").into()),
        ("wake_handoff", nothing()),
        ("wake_review_detail", nothing()),
        ("session_key", nothing()),
        ("synth", nothing()),
        ("plat", Value::Null),
        ("adapter", Value::Null),
        ("is_push_adapter", true.into()),
        ("wake_kinds", made("builtins:set", &NONE)),
    ];
    set_all(own, &rows).await
}

/// Changes the subscription in the database, in another thread.
async fn change(own: &Live<'_>, method: &str, args: Vec<Value>) -> Done<()> {
    let method = inside(own, &format!("runner.{method}"));
    let (sub, board) = (inside(own, "sub"), inside(own, "board_slug"));
    let args = [method, sub].into_iter().chain(args).chain([board]);
    let work = own.other(OFF_LOOP);
    work.make("", args.collect::<Vec<_>>()).await.map(drop)
}

/// Counts an error. After too many of them the subscription ends, and before that the news comes again.
async fn failed(own: &Live<'_>, line: &str, prefix: Vec<Value>, drop_line: &str) -> Done<()> {
    let names = ["sub_key", "task_id", "platform_str"];
    let [key, task, app] = attributes(own, names).await?;
    let counts = own.part("sub_fail_counts").await?;
    let count = counts.call::<i64>("get", (&key, 0)).await? + 1;
    counts.put("", key, count).await?;
    let limit: i64 = own.other(MAX_FAILURES).field("").await?;
    let error = [Object::argument("exc")];
    let error: String = own.function("builtins:str", error).await?;
    let values = [count.into(), limit.into(), error.into()];
    let values: Vec<_> = prefix.into_iter().chain(values).collect();
    tracing::warn!("{}", filled(line, &values));
    if count < limit {
        return tell(own, "rewind", ()).await;
    }
    tracing::warn!("{}", filled(drop_line, &[task, app, count.into()]));
    tell(own, "unsub", ()).await?;
    tell(own, "clear_failures", ()).await
}

async fn serves_many(own: &Live<'_>) -> Done<bool> {
    let Some(config) = own.child("runner.config").await? else {
        return Ok(false);
    };
    let [is_shared] = attributes(&config, ["multiplex_profiles"]).await?;
    Ok(is_true(&is_shared))
}

/// The events of this news.
async fn events_of<'a>(own: &Live<'a>) -> Done<Vec<Live<'a>>> {
    let events = own
        .part("d")
        .await?
        .part_of("__getitem__", ["events"])
        .await?;
    events.items().await
}

/// The text that wakes the agent of the chat. No text means that nothing here needs the agent.
async fn wake_text(own: &Live<'_>) -> Done<()> {
    let mut kinds: Vec<String> = Vec::new();
    let mut is_diagnostic = true;
    if own.is_on("wake_agent").await? {
        for event in events_of(own).await? {
            let event = Event::of(&event).await?;
            if event.is_wake() {
                is_diagnostic &= event.is_diagnostic();
                kinds.push(event.kind);
            }
        }
    }
    let found = Set {
        items: kinds.clone(),
        is_frozen: false,
    };
    let rows = [
        ("wake_kinds", json!(found)),
        ("wake_diagnostic", is_diagnostic.into()),
    ];
    set_all(own, &rows).await?;
    if kinds.is_empty() {
        return Ok(());
    }
    let names = [
        "is_push_adapter",
        "title",
        "board_slug",
        "wake_handoff",
        "wake_review_detail",
    ];
    let [is_push, title, board, end, detail] = attributes(own, names).await?;
    let sub: Dictionary = own.field("sub").await?;
    let [chat, worker] = match own.child("task").await? {
        Some(task) => attributes(&task, ["session_id", "assignee"]).await?,
        None => [Value::Null, "".into()],
    };
    // Without push the subscriber gave the id of its conversation. The one of the task can belong to a worker.
    let subscribed = sub.some("chat_id").filter(|_| !is_true(&is_push));
    let chat = subscribed.or_else(|| some(&chat));
    own.set("session_key", chat.cloned().unwrap_or_else(|| "".into()))
        .await?;
    let say = async |key: &str, values: Value| {
        translated(own, &format!("gateway.kanban.wake.{key}"), values).await
    };
    let mut parts = Vec::new();
    for kind in WAKES {
        if kinds.iter().any(|found| found == kind) {
            parts.push(say(kind, json!({})).await?);
        }
    }
    let mut status = parts.join(&say("status_joiner", json!({})).await?);
    if status.is_empty() {
        status = say("status_default", json!({})).await?;
    }
    let values = json!({
        "task_id": sub.value("task_id"),
        "status": status,
        "title": title,
        "assignee": worker,
        "board": board,
    });
    let mut text = say("message", values).await?;
    // With the words of the worker the agent does not plan the same work again.
    if is_true(&end) {
        text = text + "\n" + &say("handoff", json!({"summary": end})).await?;
    }
    if is_true(&detail) {
        text = text + "\n" + &say("review_detail", json!({"reason": detail})).await?;
    }
    text = text + "\n\n" + &say("guidance", json!({})).await?;
    own.set("synth", text).await
}

/// Gives the news to the agent of the chat.
async fn wake(own: &Live<'_>) -> Done<()> {
    let names = [
        "is_push_adapter",
        "synth",
        "session_key",
        "wake_diagnostic",
        "sub_profile",
    ];
    let [is_push, text, chat, is_diagnostic, profile] = attributes(own, names).await?;
    let app = own.part("adapter").await?;
    let kind = if is_true(&is_diagnostic) {
        "diagnostic"
    } else {
        "result"
    };
    let mut message = json!({"text": text, "session_id": chat, "notification_category": kind});
    let deliver = own.other(DELIVER);
    if !is_true(&is_push) {
        // The work stays in this program and in the profile of the subscriber, which can have no key for the API.
        let scope = own.part_of("_owner_scope", ()).await?;
        message["profile"] = own.call("_served_wake_profile", ()).await?;
        scope
            .hold("", deliver.make_named("", [app], message))
            .await?;
        return tell(own, "_log_woke", ()).await;
    }
    let sub: Dictionary = own.field("sub").await?;
    let source = source_of(own, &app, &sub, &profile).await?;
    if is_true(&profile) && serves_many(own).await? && !exists(own, &profile).await? {
        let line = format!("Kanban wake profile {} no longer exists", repr(&profile));
        return Err(HermesError::new("builtins:RuntimeError", line));
    }
    let run = own.part("runner").await?;
    let home = "_resolve_profile_home_for_source";
    let home = run.make(home, [&source]).await?;
    let text = str_of(&text);
    message["display_text"] = text.split('\n').next().into();
    message["source"] = json!(source);
    let work = deliver.make_named("", [app], message);
    own.other(SCOPE).within("", [home], work).await?;
    tell(own, "_log_woke", ()).await
}

async fn exists(near: &Live<'_>, profile: &Value) -> Done<bool> {
    near.other(EXISTS).says("", [profile]).await
}

/// The chat that subscribed, with the kind of the chat. With a wrong kind the wake would open a new conversation.
async fn source_of<'a>(
    own: &Live<'a>,
    app: &Live<'_>,
    sub: &Dictionary,
    profile: &Value,
) -> Done<Live<'a>> {
    let metadata = metadata_of(sub);
    let kind = sub.some("chat_type").or_else(|| metadata.some("chat_type"));
    let kind = kind.map_or_default(str_of);
    let kind = Some(strip(&kind)).filter(|kind| !kind.is_empty());
    let named = json!({
        "platform": inside(own, "plat"),
        "chat_id": sub.value("chat_id"),
        "chat_type": kind.unwrap_or("group"),
        "thread_id": sub.some("thread_id"),
        "user_id": sub.value("user_id"),
        "user_id_alt": sub.value("user_id_alt"),
        "profile": some(profile),
        "scope_id": workspace_of(Some(app), sub).await?,
        "parent_chat_id": metadata.value("parent_chat_id"),
    });
    let source = own.other(SOURCE).part_of_named("", (), named).await?;
    let app = made("weakref:ref", &[app]);
    source.set("_transport_adapter_ref", app).await?;
    Ok(source)
}

/// Sends one message, and the files of a task that is done. The answer is no when the settings switch it off.
async fn send(own: &Live<'_>, event: &Live<'_>, text: Value) -> Done<bool> {
    let sub: Dictionary = own.field("sub").await?;
    let (app, chat) = (own.part("adapter").await?, sub.value("chat_id"));
    let mut metadata = metadata_of(&sub);
    if let Some(thread) = sub.some("thread_id")
        && metadata.some("thread_id").is_none()
    {
        metadata.put("thread_id", thread.clone());
    }
    let words = Event::of(event).await?;
    let [task, name, board] = attributes(own, ["task_id", "platform_str", "board_slug"]).await?;
    let results = own.other("builtins:list").part_of("", ()).await?;
    let known = json!({
        "adapter": app, "chat": chat, "text": text, "metadata": metadata, "results": results,
    });
    let ping = own.callback(PING, known, &[]).await?;
    let show = own.other("gateway.warning_notifications:present_notification");
    let named = json!({"platform": name, "diagnostic": words.is_diagnostic()});
    if !show.call_named("", [ping], named).await? {
        return Ok(false);
    }
    if let Some(sent) = results.item(0).await? {
        let [is_sent, error] = attributes(&sent, ["success", "error"]).await?;
        if is_sent == false {
            let error = some(&error).map_or_else(|| "unknown error".to_owned(), str_of);
            let line = format!("adapter send() reported failure: {error}");
            return Err(HermesError::new("builtins:RuntimeError", line));
        }
    }
    tracing::debug!(
        "kanban notifier: delivered {} event for {} to {}/{} on board {}",
        words.kind,
        str_of(&task),
        str_of(&name),
        str_of(&chat),
        str_of(&board)
    );
    if ["completed", "review_requested"].contains(&words.kind.as_str()) {
        let run = own.part("runner").await?;
        let named = json!({
            "adapter": app,
            "chat_id": chat,
            "metadata": metadata,
            "event_payload": words.payload,
            "task": inside(own, "task"),
        });
        let sent = run.make_named("_deliver_kanban_artifacts", (), named).await;
        if let Err(error) = except(sent)? {
            tracing::debug!(
                "kanban notifier: artifact delivery for {} failed: {}",
                str_of(&task),
                error.text()
            );
        }
    }
    Ok(true)
}

/// Sends all messages. The answer is no after an error, and then the news waits for the next look.
async fn send_all(own: &Live<'_>) -> Done<bool> {
    let names = [
        "is_push_adapter",
        "wake_agent",
        "send_passive",
        "platform_str",
        "task_id",
    ];
    let [is_push, is_wake, is_passive, app, task] = attributes(own, names).await?;
    let sub: Dictionary = own.field("sub").await?;
    let last = sub.named("last_ping_event_id").and_then(Value::as_i64);
    for event in events_of(own).await? {
        let text: Value = own.call("format_event", [&event]).await?;
        if text.is_null() {
            continue;
        }
        if !is_true(&is_push) && is_true(&is_wake) {
            // This app cannot send, and says so with an error. The wake is the message.
            tracing::debug!(
                "kanban notifier: adapter {} has no push channel; skipping text ping for {}, \
                 relying on wake self-post instead",
                str_of(&app),
                str_of(&task)
            );
            continue;
        }
        if !is_true(&is_passive) {
            continue;
        }
        let id: i64 = event.field("id").await?;
        if id <= last.unwrap_or_default() {
            continue;
        }
        let ping = async {
            if !own.says("_send_event", (&event, text)).await? {
                return Ok(());
            }
            let save = [
                inside(own, "runner._kanban_sub_op"),
                inside(own, "board_slug"),
                "record_notify_ping".into(),
                inside(own, "sub"),
            ];
            let save = json!({(NEW.as_str()): "functools:partial", "args": save, "named": {"event_id": id}});
            own.other(OFF_LOOP).make("", [save]).await?;
            tell(own, "clear_failures", ()).await
        };
        if let Err(error) = except(ping.await)? {
            let line = "kanban notifier: send failed for %s on %s (attempt %d/%d): %s";
            let drop = "kanban notifier: dropping subscription %s on %s after %d consecutive send \
                failures";
            let prefix = Tuple { items: (task, app) };
            tell(own, "delivery_failed", (line, prefix, drop, error, false)).await?;
            return Ok(false);
        }
    }
    Ok(true)
}

async fn deliver(own: &Live<'_>) -> Done<()> {
    let [name, profile, task] = attributes(own, ["platform_str", "sub_profile", "task_id"]).await?;
    let platform = match own.part_of("platform_cls", [&name]).await {
        Err(error) if is_a(own, &error, &["builtins:ValueError"]).await? => {
            return tell(own, "advance", ()).await;
        }
        platform => platform?,
    };
    own.set("plat", &platform).await?;
    // The settings and the apps can change after the look at the boards, so the check comes again.
    let find = "gateway.kanban_watchers_notifier:_adapter_for_subscription";
    let (run, sub) = (inside(own, "runner"), inside(own, "sub"));
    let args = (Object::name(find), run, platform, sub, some(&profile));
    let Some(app) = own.other("asyncio:to_thread").make("", args).await? else {
        tracing::debug!(
            "kanban notifier: adapter {} disconnected before delivery for {}; rewinding claim",
            str_of(&name),
            str_of(&task)
        );
        return tell(own, "rewind", ()).await;
    };
    own.set("adapter", &app).await?;
    let is_push = own.other("gateway.wake:adapter_supports_push");
    let is_push = is_push.says("", [app]).await?;
    own.set("is_push_adapter", is_push).await?;
    let rejected = "gateway.profile_routing:ProfileRouteRejected";
    let scope = match own.part_of("_owner_scope", ()).await {
        Err(error) if is_a(own, &error, &[rejected]).await? => {
            // A profile that sleeps can come back. A deleted one cannot.
            if exists(own, &profile).await? {
                return tell(own, "rewind", ()).await;
            }
            let line = "kanban notifier: profile of %s on %s is not served (attempt %d/%d): %s";
            let drop = "kanban notifier: dropping subscription %s on %s after %d refusals";
            let prefix = Tuple {
                items: (task, name),
            };
            return tell(own, "delivery_failed", (line, prefix, drop, error, false)).await;
        }
        scope => scope?,
    };
    let Some(wakes) = scope.hold("", pings_and_wakes(own, &name)).await? else {
        return Ok(());
    };
    if !wakes.is_empty() {
        let wake = async {
            for wake in wakes {
                set_all(own, &wake).await?;
                tell(own, "wake", ()).await?;
            }
            tell(own, "clear_failures", ()).await
        };
        if let Err(error) = except(wake.await)? {
            if is_a(own, &error, &["gateway.wake:WakeNotAccepted"]).await? {
                // The gateway starts or has too much work now. The chat is not gone.
                return tell(own, "rewind", ()).await;
            }
            let line = if is_push {
                "kanban notifier: wake-only delivery failed for %s (attempt %d/%d): %s"
            } else {
                "kanban notifier: wake self-post failed for %s (attempt %d/%d): %s"
            };
            return tell(own, "_wake_failed", (line, error)).await;
        }
    }
    tell(own, "advance", ()).await?;
    if !is_push {
        tell(own, "clear_failures", ()).await?;
    }
    // A task that is done can open again, so only the archive ends the subscription.
    if let Some(task) = own.child("task").await?
        && task.field::<Value>("status").await? == "archived"
    {
        tell(own, "unsub", ()).await?;
    }
    Ok(())
}

type Wake = [(&'static str, Value); 3];

/// Sends the messages, and makes the texts that wake the agent. Nothing means that a message did not go out.
async fn pings_and_wakes(own: &Live<'_>, app: &Value) -> Done<Option<Vec<Wake>>> {
    if !own.says("_send_pings", ()).await? {
        return Ok(None);
    }
    let news = own.part("d").await?;
    let events = events_of(own).await?;
    let is_loud = own.other("gateway.warning_notifications:warning_notifications_enabled");
    let groups = if is_loud.says("", [app]).await? {
        vec![events]
    } else {
        // The settings can hide trouble of the program, so it gets a text of its own.
        let mut groups = vec![Vec::new(), Vec::new()];
        for event in events {
            let is_diagnostic = Event::of(&event).await?.is_diagnostic();
            groups[usize::from(!is_diagnostic)].push(event);
        }
        groups
    };
    let mut wakes = Vec::new();
    for events in groups.into_iter().filter(|events| !events.is_empty()) {
        let part =
            json!({(NEW.as_str()): "builtins:dict", "args": [news], "named": {"events": events}});
        let rows = [
            ("d", part),
            ("wake_handoff", "".into()),
            ("wake_review_detail", "".into()),
        ];
        set_all(own, &rows).await?;
        for event in &events {
            own.make("format_event", [event]).await?;
        }
        tell(own, "build_wake_text", ()).await?;
        let names = ["synth", "wake_diagnostic", "wake_kinds"];
        let [text, is_diagnostic, kinds] = attributes(own, names).await?;
        if is_true(&kinds) {
            wakes.push([
                (names[0], text),
                (names[1], is_diagnostic),
                (names[2], kinds),
            ]);
        }
    }
    own.set("d", news).await?;
    Ok(Some(wakes))
}
