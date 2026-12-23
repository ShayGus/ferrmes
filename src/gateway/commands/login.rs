//! `/login`: signs in to Nous from a private chat.
//!
//! The person gets a link and a code. A task of its own waits until the person used them, so the chat goes on in the
//! meantime. Only one sign-in can run at a time.

use serde_json::{Value, json};

use super::{
    command::{Place, text},
    loose::{text as text_of, to_text},
    step::{Step, except, is_a},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_login:GatewayLoginCommandsMixin._handle_login_command",
        login
    ),
    function!(
        "gateway.slash_commands_login:GatewayLoginCommandsMixin._login_registry",
        |call| {
            let running = Running::of(&Live::argument(&call, "self")).await;
            running.map(|running| {
                json!(Tuple {
                    items: (running.lock, running.attempts),
                })
            })
        }
    ),
    function!(
        "gateway.slash_commands_login:GatewayLoginCommandsMixin._run_login_blocking",
        |call| {
            let gateway = Live::argument(&call, "self");
            let result = apart(&gateway, gateway.given("func")).await;
            result.map(|result| json!(result))
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_login:GatewayLoginCommandsMixin._run_login",
        |call| {
            let gateway = Live::argument(&call, "self");
            let attempt = Live::argument(&call, "attempt");
            sign_in(&gateway, &attempt).await.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(IS_CANCELLED, |call| {
        let attempt = Live::argument(&call, "attempt");
        let is_cancelled = async { attempt.field::<Value>("cancelled").await };
        Live::argument(&call, "lock").hold("", is_cancelled).await
    }),
    function!(MAY_SAVE, |call| {
        may_save(
            &Live::argument(&call, "lock"),
            &Live::argument(&call, "attempt"),
        )
        .await
    }),
    function!(
        "gateway.slash_commands_login:GatewayLoginCommandsMixin._render_login_state",
        |call| {
            let gateway = Live::argument(&call, "self");
            let (attempt, state) = (gateway.given("attempt"), gateway.given("state"));
            show(&gateway, &attempt, &state).await.map(|()| Value::Null)
        }
    )
    .in_step(),
];

const IS_CANCELLED: &str =
    "gateway.slash_commands_login:GatewayLoginCommandsMixin._run_login.<locals>._cancelled";
const MAY_SAVE: &str =
    "gateway.slash_commands_login:GatewayLoginCommandsMixin._run_login.<locals>._persist_guard";

/// In these apps a "private" chat can be a public place. A link and a code must not go there.
const NOT_PRIVATE: [&str; 3] = ["ntfy", "raft", "a2a"];

/// The name of the only place for a sign-in.
const ONLY: &str = "login";

/// A text of `/login`, such as `LOGIN_DM_ONLY`.
async fn say(any: &Live<'_>, name: &str) -> Step<Value> {
    let text = any.other(&format!("hermes_cli.anon_auth:{name}"));
    text.field("").await
}

async fn login(place: &Place<'_>) -> Step<Value> {
    let (gateway, from) = (&place.gateway, &place.from);
    let app = match place.source.known_field("platform.value").await? {
        Some(app) => app,
        None => place.source.field::<Value>("platform").await?,
    };
    let app = to_text(&app);
    let is_direct = matches!(from.chat_type.as_deref(), Some("dm" | "private"));
    let has_id = from.chat_id.as_ref().is_some_and(|id| !id.is_empty());
    if !is_direct || !has_id || NOT_PRIVATE.contains(&app.to_lowercase().as_str()) {
        return say(gateway, "LOGIN_DM_ONLY").await;
    }
    let policy = place.policy().await?;
    if is_true(&policy.field("enabled").await?) {
        let is_admin: Value = policy.call("is_admin", [&from.user_id]).await?;
        if !is_true(&is_admin) {
            return say(gateway, "LOGIN_NOT_ALLOWED").await;
        }
    }
    let key = json!(Tuple {
        items: (
            &app,
            &from.chat_id,
            from.user_id.as_deref().unwrap_or_default(),
        ),
    });
    let running = Running::of(gateway).await?;
    // The sign-in that runs now uses the only thread. It must stop first, or the next step would wait for it.
    let is_free = running.lock.hold("", running.stop(&key)).await?;
    if !is_free {
        return say(gateway, "LOGIN_BUSY_ELSEWHERE").await;
    }
    let read = gateway.other("hermes_cli.anon_auth:current_nous_state");
    let state: Value = gateway.call("_run_login_blocking", [read]).await?;
    let is_known = "hermes_cli.anon_auth:holds_signed_in_account";
    if is_true(&place.function(is_known, [state]).await?) {
        return say(gateway, "UPGRADE_ALREADY_SIGNED_IN").await;
    }
    let begin = async {
        if !running.stop(&key).await? {
            return Ok(None);
        }
        let mut id = uuid::Uuid::new_v4().simple().to_string();
        id.truncate(8);
        let named = json!({"attempt_id": id, "key": key, "source": place.source});
        let attempt = gateway
            .other("gateway.slash_commands_login:_SignInAttempt")
            .part_of_named("", (), named)
            .await?;
        running
            .attempts
            .call::<Value>("__setitem__", (ONLY, &attempt))
            .await?;
        Ok(Some(attempt))
    };
    let Some(attempt) = running.lock.hold("", begin).await? else {
        return say(gateway, "LOGIN_BUSY_ELSEWHERE").await;
    };
    let task = gateway.later("_run_login", [attempt]).await?;
    // The answer comes now. The task goes on by itself.
    let start = gateway.other("asyncio:create_task");
    let task = start.later("", [task]).await?;
    gateway.later("_retain_background_task", [task]).await?;
    say(gateway, "UPGRADE_START").await
}

/// The sign-in that runs now, and the lock for it. The thread of the sign-in reads it too.
struct Running<'a> {
    lock: Live<'a>,
    attempts: Live<'a>,
}

impl<'a> Running<'a> {
    /// The fields of the gateway. The first use makes them.
    async fn of(gateway: &Live<'a>) -> Step<Self> {
        let field = async |field: &str, class: &str, new: &str| {
            if let Some(known) = gateway.child(field).await?
                && known.is_one_of(&[class]).await?
            {
                return Step::Ok(known);
            }
            let new = gateway.other(new).part_of("", ()).await?;
            gateway.set(field, &new).await?;
            Ok(new)
        };
        let lock = "gateway.slash_commands_login:_LOCK_TYPE";
        Ok(Self {
            lock: field("_login_lock", lock, "threading:Lock").await?,
            attempts: field("_login_attempts", "builtins:dict", "builtins:dict").await?,
        })
    }

    /// Stops the sign-in that runs now. It gives `false` when it belongs to another person or already saves the
    /// account.
    async fn stop(&self, key: &Value) -> Step<bool> {
        let Some(live) = self.attempts.make("get", [ONLY]).await? else {
            return Ok(true);
        };
        let is_own = live.field::<Value>("key").await? == *key;
        if !is_own || is_true(&live.field("saving").await?) {
            return Ok(false);
        }
        live.set("cancelled", true).await?;
        Ok(true)
    }
}

/// Does the work in the thread for sign-ins. It can take minutes, so it must not use the threads of the other work.
async fn apart<'a>(gateway: &Live<'a>, work: Live<'a>) -> Step<Option<Live<'a>>> {
    let known = gateway.child("_login_exec").await?;
    let is_usable = match &known {
        Some(threads) => {
            let is_closed: Option<Value> = threads.known_field("_shutdown").await?;
            !is_closed.as_ref().is_some_and(is_true)
        }
        None => false,
    };
    let threads = if let Some(threads) = known.filter(|_| is_usable) {
        threads
    } else {
        let named = json!({"max_workers": 1, "thread_name_prefix": "hermes-login"});
        let new = gateway
            .other("concurrent.futures:ThreadPoolExecutor")
            .part_of_named("", (), named)
            .await?;
        gateway.set("_login_exec", &new).await?;
        new
    };
    let context = gateway.other("contextvars:copy_context");
    let run = context.part_of("", ()).await?.part("run").await?;
    let events = gateway.other("asyncio:get_running_loop");
    let events = events.part_of("", ()).await?;
    events.make("run_in_executor", (threads, run, work)).await
}

/// Runs one sign-in to its end.
async fn sign_in(gateway: &Live<'_>, attempt: &Live<'_>) -> Step<()> {
    let running = Running::of(gateway).await?;
    let known = json!({"lock": running.lock, "attempt": attempt});
    let named = json!({
        "timeout_seconds": 15.0,
        "cancelled": gateway.callback(IS_CANCELLED, known.clone(), &[]).await?,
        "persist_guard": gateway.callback(MAY_SAVE, known, &[]).await?,
    });
    let states = gateway
        .other("hermes_cli.anon_auth:run_sign_in")
        .part_of_named("", (), named)
        .await?;
    let name = async || Step::Ok(text_of(&attempt.field("attempt_id").await?));
    let work = async {
        loop {
            let next = (gateway.other("builtins:next"), &states, Value::Null);
            let next = gateway.made_by("functools:partial", next).await?;
            let state = match gateway.make("_run_login_blocking", [next]).await {
                Err(error) if is_a(gateway, &error, &["builtins:RuntimeError"]).await? => {
                    let name = name().await?;
                    let error = error.text();
                    tracing::warn!("/login {name}: executor unavailable, stopping: {error}");
                    return Step::Ok(());
                }
                state => state?,
            };
            let Some(state) = state else {
                return Ok(());
            };
            gateway
                .call::<Value>("_render_login_state", (attempt, &state))
                .await?;
            if is_true(&state.field("terminal").await?) {
                return Ok(());
            }
        }
    };
    let done = async {
        match work.await {
            Err(error) if error.is_cancel() => {
                let stop = attempt.set("cancelled", true);
                running.lock.hold("", stop).await?;
                Err(error)
            }
            Err(error) => {
                let name = name().await?;
                tracing::warn!("/login attempt {name} failed: {}", error.text());
                let failed = say(gateway, "UPGRADE_NOT_COMPLETED").await?;
                push(gateway, attempt, failed).await
            }
            done => done,
        }
    };
    let done = done.await;
    let leave = async {
        if let Some(live) = running.attempts.make("get", [ONLY]).await?
            && live.same(attempt).await?
        {
            running
                .attempts
                .call::<Value>("pop", (ONLY, Value::Null))
                .await?;
        }
        Ok(())
    };
    running.lock.hold("", leave).await?;
    except(states.call::<Value>("close", ()).await)?.ok();
    done
}

/// Whether the account can be saved. After this step a new `/login` cannot stop the sign-in any more. The save itself
/// runs without the lock, because it can take long.
async fn may_save(lock: &Live<'_>, attempt: &Live<'_>) -> Step<Value> {
    let claim = async {
        if !is_true(&attempt.field("cancelled").await?) {
            attempt.set("saving", true).await?;
        }
        attempt.field::<Value>("saving").await
    };
    let may_save = lock.hold("", claim).await?;
    // The caller enters the result as a scope.
    let scope = attempt
        .made_by("contextlib:nullcontext", [may_save])
        .await?;
    Ok(json!(scope))
}

/// Sends a text to the person. When that fails, the sign-in goes on.
async fn push(gateway: &Live<'_>, attempt: &Live<'_>, text: Value) -> Step<()> {
    let send = async {
        let source = attempt.part("source").await?;
        if !show_here(gateway, &source, &text).await? {
            let send = "_deliver_platform_notice";
            gateway.call::<Value>(send, (source, &text)).await?;
        }
        Ok(())
    };
    if let Err(error) = except(send.await)? {
        let name = text_of(&attempt.field("attempt_id").await?);
        tracing::warn!("/login {name}: push failed: {}", error.text());
    }
    Ok(())
}

/// Shows the text in the clients of this computer, for a chat that runs there. It gives `false` for a chat of an app.
async fn show_here(gateway: &Live<'_>, source: &Live<'_>, text: &Value) -> Step<bool> {
    let app: Option<Value> = source.known_field("platform").await?;
    if app.is_none_or(|app| app["v"] != "local") {
        return Ok(false);
    }
    let Some(authority) = super::discard::authority(gateway).await? else {
        return Ok(false);
    };
    let id: Value = source.field("chat_id").await?;
    let Some(live) = authority.make("sessions.get", [&id]).await? else {
        return Ok(false);
    };
    let mut key = uuid::Uuid::new_v4().simple().to_string();
    key.truncate(8);
    let note = json!({
        "text": text, "level": "info", "kind": "sticky", "key": format!("login:{key}"),
    });
    let named = json!({"event_type": "notification.show"});
    live.call_named::<Value>("event_stream.publish", (id, note), named)
        .await?;
    Ok(true)
}

/// Tells the person how the sign-in goes on.
async fn show(gateway: &Live<'_>, attempt: &Live<'_>, state: &Live<'_>) -> Step<()> {
    let is = async |class: &str| {
        let class = format!("hermes_cli.anon_auth:{class}");
        state.is_one_of(&[&class]).await
    };
    if is("Code").await? {
        // The link and the code come alone, so that the person can copy them.
        for part in ["link", "code", "copy_with_wait"] {
            push(gateway, attempt, state.field(part).await?).await?;
        }
        return Ok(());
    }
    if is("Waiting").await? {
        return Ok(());
    }
    let mut answer: Value = state.field("copy").await?;
    if is("Completed").await?
        && is_true(&state.field("model_changed").await?)
        && is_true(&state.field("model").await?)
        && leave_guest_model(gateway).await? > 0
    {
        let some = text(gateway, "gateway.login.free_tier_remaining", json!({}));
        answer = format!("{}{}", to_text(&answer), some.await?).into();
    }
    push(gateway, attempt, answer).await
}

/// Moves the chats off the free model, because the account has its own now. It gives the number of the chats where the
/// choice could not be saved.
async fn leave_guest_model(gateway: &Live<'_>) -> Step<usize> {
    let guest = say(gateway, "GUEST_MODEL").await?;
    let Some(cache) = gateway.child("_agent_cache").await? else {
        return Ok(0);
    };
    let read = async {
        let entries = cache.make("items", ()).await?;
        gateway.other("builtins:list").part_of("", [entries]).await
    };
    let entries = match gateway.child("_agent_cache_lock").await? {
        Some(lock) => lock.hold("", read).await?,
        None => read.await?,
    };
    let mut keys = Vec::<Value>::new();
    for index in 0..entries.length().await? {
        let entry = entries.part_of("__getitem__", [index]).await?;
        let agent = "gateway.run_agent_cache:_first_agent";
        let agent = gateway.made_by(agent, [entry.item(1).await?]).await?;
        let Some(agent) = agent else {
            continue;
        };
        let provider: Option<Value> = agent.known_field("provider").await?;
        let model: Option<Value> = agent.known_field("model").await?;
        if provider.is_some_and(|name| name == "nous") && model.as_ref() == Some(&guest) {
            keys.push(entry.value(0).await?);
        }
    }
    let mut failed = 0;
    for key in keys {
        let choices = gateway.part("_session_model_overrides").await?;
        let choice: Value = choices.call("get", [&key]).await?;
        if choice.get("model") == Some(&guest) {
            if !forget_choice(gateway, &key).await? {
                // The saved choice would come back later, so the chat keeps it for now.
                failed += 1;
                continue;
            }
            choices.call::<Value>("pop", (&key, Value::Null)).await?;
        }
        let forget = gateway.call::<Value>("_evict_cached_agent", [&key]);
        if let Err(error) = except(forget.await)? {
            tracing::warn!(
                "/login: failed to evict free-tier session {}: {}",
                to_text(&key),
                error.text()
            );
        }
    }
    Ok(failed)
}

/// Removes the saved model of a chat. It tries two times.
async fn forget_choice(gateway: &Live<'_>, key: &Value) -> Step<bool> {
    let forget = "async_session_store.set_model_override";
    let forget = async || except(gateway.call::<Value>(forget, (key, Value::Null)).await);
    if forget().await?.is_ok() {
        return Ok(true);
    }
    let Err(error) = forget().await? else {
        return Ok(true);
    };
    tracing::warn!(
        "/login: failed to clear free-tier override for {}: {}",
        to_text(key),
        error.text()
    );
    Ok(false)
}
