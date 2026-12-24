//! Wakes a chat when work in the background ends. An app that can write by itself gets a new message for the agent. The
//! HTTP server cannot, so it asks itself for a turn in the same conversation.

use serde_json::{Value, json};

use super::tools::REFUSAL;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::made,
    python::{first_letters, repr, str_of, whole_number, words},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, is_true, is_word, members},
    },
    turn::tools::{sleep, tell},
};

const SUPPORTS: &str = "gateway.wake:adapter_supports_push";
const ADMIT: &str = "gateway.wake:admit_internal_event";
const POST: &str = "gateway.wake:_self_post_chat_completion";
const WARNING: &str = "diagnostic";
/// The longest line of a card.
const LONGEST: usize = 200;
const OWN: &[&str] = &["adapter", "event", "source", "config"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(SUPPORTS, |call| async {
        let app = Live::argument(call, "adapter");
        let own: Option<Value> = app.known_field("supports_async_delivery").await?;
        Ok(own.is_none_or(|own| is_true(&own)))
    })
    .keeps(OWN),
    flow!(
        "gateway.wake:session_owned_by_profile",
        |call, profile: Value, session_id: Value| async {
            let config = Live::name(call, "gateway.run:_multiplex_profile_homes");
            is_owned(&config, &profile, &session_id).await
        }
    )
    .keeps(OWN),
    flow!(ADMIT, |call| async {
        admit(
            &Live::argument(call, "adapter"),
            &Live::argument(call, "event"),
        )
        .await
    })
    .keeps(OWN),
    flow!("gateway.wake:_runner_draining", |call| async {
        is_ending(&Live::argument(call, "adapter")).await
    })
    .keeps(OWN),
    flow!(
        "gateway.wake:_local_receipt",
        |call, display_text: Value| async {
            let source = Live::optional(call, "source");
            let near = Live::name(
                call,
                "gateway.response_filters:INTERNAL_NOTIFICATION_DISPLAY_KIND",
            );
            card(&near, source.as_ref(), &display_text).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.wake:deliver_wake",
        |call,
         text: Value,
         session_id: Value,
         notification_category: Value,
         profile: Value,
         display_text: Value| async {
            let app = Live::argument(call, "adapter");
            if app.function(SUPPORTS, [&app]).await? {
                return push(&app, text, notification_category, &display_text).await;
            }
            if !is_true(&session_id) {
                return Err(HermesError::new(
                    "builtins:ValueError",
                    "deliver_wake: non-push adapter (supports_async_delivery=False) requires the \
                     raw session id to self-post the wake turn",
                ));
            }
            let mut named = Dictionary::default();
            named.put("text", text);
            named.put("session_id", session_id);
            if is_true(&profile) {
                named.put("profile", profile);
            }
            if notification_category == WARNING {
                named.put("notification_category", notification_category);
            }
            let post = app.other(POST);
            post.call_named::<()>("", [&app], json!(named)).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.wake:_delegation_display_metadata",
        |call, evt: Dictionary| async {
            let warns = "gateway.warning_notifications:warning_notifications_enabled";
            summary(&Live::name(call, warns), &evt).await
        }
    ),
    flow!(
        "gateway.wake:persist_delegation_delivery",
        |call, text: Value, session_id: Value, evt: Option<Dictionary>| async {
            let app = Live::argument(call, "adapter");
            save(&app, text, session_id, evt.unwrap_or_default()).await
        }
    )
    .keeps(OWN),
    flow!(POST, |call,
                 text: Value,
                 session_id: Value,
                 notification_category: Value,
                 profile: Value| async {
        let app = Live::argument(call, "adapter");
        if is_true(&profile) && str_of(&profile) != "default" {
            let Some(run) = app.method("run_internal_session_turn").await? else {
                let name = repr(&profile);
                return Err(failed(format!(
                    "wake self-post for served profile {name} requires in-process session \
                         delivery; refusing to self-post as the default profile"
                )));
            };
            let named = json!({
                "session_id": session_id,
                "text": text,
                "profile": str_of(&profile),
                "notification_category": notification_category,
            });
            return run.call_named::<Value>("", (), named).await.map(drop);
        }
        let post = Post::of(&app, &text, &session_id, &notification_category).await?;
        post.send(&app).await
    })
    .keeps(OWN),
];

fn failed(text: String) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

/// The app did not take the message. The caller keeps it and tries again.
fn not_taken(text: &str, reason: impl Into<Value>) -> HermesError {
    HermesError::new("gateway.wake:WakeNotAccepted", text)
        .with("reason", reason)
        .with("permanent", false)
}

/// Whether the conversation is in the database of this profile. When it is not sure, the answer is no.
async fn is_owned(homes: &Live<'_>, profile: &Value, chat: &Value) -> Done<bool> {
    if !is_true(chat) || !is_true(profile) {
        return Ok(false);
    }
    let (profile, chat) = (str_of(profile), str_of(chat));
    let find = async {
        let all: Value = homes.call("", [Object::argument("config")]).await?;
        let all = members(&all).cloned().unwrap_or_default();
        let mut homes = all.iter().rev().filter_map(members);
        let home = homes.find(|row| row.first().is_some_and(|name| *name == *profile));
        Ok(home.and_then(|row| row.get(1)).cloned())
    };
    let home = match except(find.await)? {
        Ok(home) => home,
        Err(error) => {
            let error = error.text();
            tracing::debug!(
                "wake: session ownership check unavailable for {profile}/{chat}: {error}"
            );
            return Ok(false);
        }
    };
    let Some(home) = home.filter(|home| !home.is_null()) else {
        return Ok(false);
    };
    let look = async {
        let open = homes.other("persistence_assembly:open_persistence_reader");
        let home = made("pathlib:Path", &[home]);
        let scope = open.open("", [home], json!({})).await?;
        let store = scope.object()?;
        let row = async {
            match store.make("sessions.get", [&chat]).await? {
                Some(row) => row.field::<Value>("profile_name").await.map(Some),
                None => Ok(None),
            }
        };
        let row = row.await;
        scope.leave(row).await
    };
    match except(look.await)? {
        // A row without a name is of the profile that has the database.
        Ok(row) => Ok(row.is_some_and(|name| !is_true(&name) || str_of(&name) == profile)),
        Err(error) => {
            let error = error.text();
            tracing::debug!("wake: session ownership lookup failed for {profile}/{chat}: {error}");
            Ok(false)
        }
    }
}

/// Whether the gateway ends now, so a new message would get no answer.
async fn is_ending(app: &Live<'_>) -> Done<bool> {
    let ends: Option<Value> = app.known_field("gateway_runner._draining").await?;
    Ok(ends == Some(Value::Bool(true)))
}

/// Gives the message to the app, and checks that the app took it. An app can give nothing back in both cases.
async fn admit(app: &Live<'_>, event: &Live<'_>) -> Done<()> {
    const ENDS: &str = "runtime_draining";
    event.set("_gateway_accepted", false).await?;
    if is_ending(app).await? {
        let text = "gateway is draining; retry after restart";
        return Err(not_taken(text, ENDS));
    }
    app.call::<Value>("handle_message", [event]).await?;
    if event.field::<Value>("_gateway_accepted").await? != true {
        let text = "internal wake not accepted by adapter";
        return Err(not_taken(text, Value::Null));
    }
    // The end of the gateway can start while the app takes the message, and then the message is lost.
    if is_ending(app).await? {
        let text = "gateway began draining during admission; retry after restart";
        return Err(not_taken(text, ENDS));
    }
    event.set("_admitted_before_drain", true).await
}

/// The line that a terminal shows when it starts a turn for this message.
async fn card(near: &Live<'_>, source: Option<&Live<'_>>, text: &Value) -> Done<Dictionary> {
    let mut row = Dictionary::default();
    let text = Some(text)
        .filter(|text| is_true(text))
        .map_or_default(str_of);
    let line = words(&text).collect::<Vec<_>>().join(" ");
    let app: Option<Value> = match source {
        Some(source) => source.known_field("platform").await?,
        None => None,
    };
    if !line.is_empty() && app.is_some_and(|app| is_word(&app, "local")) {
        row.put("display_kind", near.field::<Value>("").await?);
        row.put("display_text", first_letters(&line, LONGEST));
    }
    Ok(row)
}

/// Writes the message into the chat of an app.
async fn push(app: &Live<'_>, text: Value, category: Value, line: &Value) -> Done<()> {
    let Some(source) = app.given_or_none("source") else {
        return Err(HermesError::new(
            "builtins:ValueError",
            "deliver_wake: push-capable adapter requires a SessionSource",
        ));
    };
    if let Some(run) = app.child("gateway_runner").await? {
        let mut data = Dictionary::default();
        if category != "result" {
            data.put("notification_category", category.clone());
        }
        let kind = app.other("gateway.response_filters:INTERNAL_NOTIFICATION_DISPLAY_KIND");
        data.update(card(&kind, Some(&source), line).await?);
        let admit = "gateway.session_automation:admit_route_wake";
        let args = (run, app, &source, &text, "kanban-wake", data);
        match app.function::<Value>(admit, args).await {
            Err(error) if is_a(app, &error, &[REFUSAL]).await? => {
                let reason = error.field("reason").clone();
                return Err(not_taken(&error.text(), reason).because(&error));
            }
            taken => {
                if is_true(&taken?) {
                    // It waits in the queue of the chat, so it stops no turn.
                    return Ok(());
                }
            }
        }
    }
    let named = json!({
        "text": text,
        "message_type": Object::name("gateway.platforms.event:MessageType.TEXT"),
        "source": source,
        "internal": true,
        "metadata": {"notification_category": category},
    });
    let new = app.other("gateway.platforms.event:MessageEvent");
    let event = new.part_of_named("", (), named).await?;
    tell(&event, "set_turn_origin", ["kanban_wake"]).await?;
    app.function(ADMIT, (app, event)).await
}

/// What a person sees about the work of helper agents: how many, how many failed, and how long.
async fn summary(warns: &Live<'_>, evt: &Dictionary) -> Done<Dictionary> {
    let all = evt.value("results");
    let all: Vec<_> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Dictionary::of)
        .collect();
    let count = |words: [&str; 2]| {
        let is_one = |row: &&Dictionary| words.iter().any(|word| row.value("status") == *word);
        all.iter().filter(is_one).count()
    };
    let tasks = all.len().max(1);
    let (good, bad) = (count(["completed", "success"]), count(["failed", "error"]));
    let good = if good == 0 {
        tasks.saturating_sub(bad)
    } else {
        good
    };
    let mut row = Dictionary::default();
    row.put(
        "delegation_id",
        evt.some("delegation_id").map_or_default(str_of),
    );
    row.put("task_count", tasks);
    row.put("completed_count", good);
    row.put("failed_count", bad);
    if evt.some("task_failure_notice").is_some() {
        let task = all.first().and_then(|row| row.named("task_index"));
        row.put(
            "delivery_notice",
            format!("task_failure:{}", task.map_or_default(str_of)),
        );
        row.put("notification_category", WARNING);
        if !warns.says("", ["api_server"]).await? {
            row.put("presentation_suppressed", true);
        }
    }
    let time = evt.some("total_duration_seconds");
    let time = time
        .cloned()
        .unwrap_or_else(|| evt.value("duration_seconds"));
    if time.is_number() || time.is_boolean() {
        row.put("duration_seconds", time);
    }
    Ok(row)
}

/// Saves the result of a helper agent in a conversation of the HTTP server. It starts no turn, because the program that
/// uses the server decides about the next one.
async fn save(app: &Live<'_>, text: Value, chat: Value, evt: Dictionary) -> Done<()> {
    if !is_true(&chat) {
        return Err(HermesError::new(
            "builtins:ValueError",
            "persist_delegation_delivery: raw session id required to persist the completion on the \
             api_server session transcript",
        ));
    }
    let mut store = None;
    if let Some(open) = app.method("_ensure_store").await?
        && let Some(open) = app.made_by("asyncio:to_thread", [open]).await?
    {
        store = app.make("_store_beside", [open]).await?;
    }
    let Some(store) = store else {
        let chat = str_of(&chat);
        return Err(failed(format!(
            "persist_delegation_delivery: api_server SessionDB unavailable — cannot persist \
             completion for session {chat}"
        )));
    };
    // The conversation can be too long and go on in a new one, and then the old one takes no rows.
    let now = store
        .call::<Value>("aio.lineage.resolve_resume_target", [&chat])
        .await;
    let mut place = chat;
    match except(now)? {
        Ok(now) if is_true(&now) => place = str_of(&now).into(),
        Ok(_) => {}
        Err(error) => {
            let (chat, error) = (str_of(&place), error.text());
            tracing::debug!("delegation delivery continuation resolve failed for {chat}: {error}");
        }
    }
    let show = "gateway.wake:_delegation_display_metadata";
    let show: Value = app.function(show, [evt]).await?;
    let row = made(
        "persistence.conversation.messages:DelegationDelivery",
        &(text, show),
    );
    store
        .call::<Value>("aio.messages.append_delegation_delivery", (&place, row))
        .await?;
    let chat = str_of(&place);
    tracing::info!(
        "async delegation completion persisted as delivery row for api_server session {chat} (no \
         wake turn)"
    );
    Ok(())
}

/// A question of the gateway to its own HTTP server.
struct Post {
    url: String,
    chat: String,
    headers: Value,
    content: Value,
}

/// What one try gave.
enum Try {
    Good,
    Later(HermesError),
}

impl Post {
    async fn of(app: &Live<'_>, text: &Value, chat: &Value, category: &Value) -> Done<Self> {
        let field = async |name: &str| {
            let value: Option<Value> = app.known_field(name).await?;
            Done::Ok(value.filter(is_true))
        };
        let mut host = field("_host")
            .await?
            .as_ref()
            .map_or("127.0.0.1".into(), str_of);
        if ["0.0.0.0", "::", "*"].contains(&host.as_str()) {
            // The server listens at each address of the computer, and this one is its own.
            host = "127.0.0.1".into();
        }
        let port = field("_port")
            .await?
            .as_ref()
            .and_then(whole_number)
            .unwrap_or(8642);
        let Some(key) = field("_api_key").await? else {
            return Err(failed(
                "wake self-post requires API_SERVER_KEY: session continuation via \
                 X-Hermes-Session-Id is rejected (403) on an unauthenticated API server, so the \
                 wake cannot reach the target session"
                    .into(),
            ));
        };
        if host.contains(':') && !host.starts_with('[') {
            host = format!("[{host}]");
        }
        let model = field("_model_name").await?;
        let model = model.as_ref().map_or("hermes-agent".into(), str_of);
        let mut content = json!({
            "model": model,
            "messages": [{"role": "user", "content": text}],
            "stream": false,
        });
        if category == WARNING {
            content["hermes_notification_category"] = WARNING.into();
        }
        Ok(Self {
            url: format!("http://{host}:{port}/v1/chat/completions"),
            chat: str_of(chat),
            headers: json!({
                "Authorization": format!("Bearer {}", str_of(&key)),
                "X-Hermes-Session-Id": chat,
            }),
            content,
        })
    }

    /// Asks, and waits a bit longer after each time that the server was not ready.
    async fn send(&self, near: &Live<'_>) -> Done<()> {
        let pauses: Value = near
            .other("gateway.wake:_RETRY_DELAYS_SECONDS")
            .field("")
            .await?;
        let pauses = members(&pauses).cloned().unwrap_or_default();
        let (chat, all) = (&self.chat, pauses.len() + 1);
        let mut last = failed(String::new());
        for (index, pause) in [None]
            .into_iter()
            .chain(pauses.iter().map(Some))
            .enumerate()
        {
            if let Some(pause) = pause {
                sleep(near, pause).await?;
            }
            let number = index + 1;
            let weak = &[
                "builtins:TimeoutError",
                "aiohttp:ClientError",
                "builtins:OSError",
            ];
            match self.once(near).await {
                Ok(Try::Good) => {
                    tracing::info!(
                        "wake self-post delivered for session {chat} (attempt {number})"
                    );
                    return Ok(());
                }
                Ok(Try::Later(error)) => {
                    tracing::warn!("{}; attempt {number}/{all}", error.text());
                    last = error;
                }
                Err(error) if is_a(near, &error, weak).await? => {
                    tracing::warn!(
                        "wake self-post transient failure for session {chat} (attempt \
                         {number}/{all}): {}",
                        error.text()
                    );
                    last = error;
                }
                Err(error) => return Err(error),
            }
        }
        let text = last.text();
        Err(failed(format!(
            "wake self-post gave up for session {chat} after {all} attempts: {text}"
        ))
        .because(&last))
    }

    /// One question. It takes as long as the whole turn of the agent.
    async fn once(&self, near: &Live<'_>) -> Done<Try> {
        let longest = Object::name("gateway.wake:WAKE_TURN_TIMEOUT_SECONDS");
        let limit = near.other("aiohttp:ClientTimeout");
        let limit = limit
            .part_of_named("", (), json!({"total": longest}))
            .await?;
        let session = near.other("aiohttp:ClientSession");
        let session = session.open("", (), json!({"timeout": limit})).await?;
        let work = async {
            let http = session.object()?;
            let named = json!({"json": self.content, "headers": self.headers});
            let post = http.open("post", [&self.url], named).await?;
            let result = self.read(post.object()).await;
            post.leave(result).await
        };
        let result = work.await;
        session.leave(result).await
    }

    async fn read(&self, answer: Done<Live<'_>>) -> Done<Try> {
        let (answer, chat) = (answer?, &self.chat);
        let status: i64 = answer.field("status").await?;
        if status == 429 {
            return Ok(Try::Later(failed(format!(
                "wake self-post got HTTP 429 (concurrency cap) for session {chat}"
            ))));
        }
        if status >= 400 {
            let text: String = answer.call("text", ()).await?;
            let text = first_letters(&text, 300);
            return Err(failed(format!(
                "wake self-post failed for session {chat}: HTTP {status}: {text}"
            )));
        }
        must(answer.make("read", ()).await?)?;
        Ok(Try::Good)
    }
}
