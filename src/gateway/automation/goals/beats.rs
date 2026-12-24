//! Heartbeats: the gateway wakes a quiet chat again and again, with the prompt that the person saved.

use serde_json::{Value, json};

use super::{
    KEPT,
    managers::{BEAT, manager},
};
use crate::gateway::{
    access::ask::{Done, except},
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{attributes, inside, set_all, sleep, spawn, tell},
};

use super::super::tools::bound;

const SETTLE: &str = "gateway.run_goals:GatewayGoalsMixin._heartbeat_poll_watch.<locals>.<lambda>";
const LOOP: &str =
    "gateway.run_goals:GatewayGoalsMixin._start_heartbeat_poller.<locals>._poll_loop";
const PASS: &str = "gateway.run_goals:GatewayGoalsMixin._start_heartbeat_poller.<locals>._pass";
const LOGGER: &str = "gateway.run_goals:logger";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._synthetic_prompt_event",
        |call, text: Value, internal: Value| async {
            let mut source = Live::argument(call, "source");
            let [message] = attributes(&source, ["message_id"]).await?;
            if is_true(&message) {
                // The prompt answers no message, so it must not quote the old one.
                let change = source.other("gateway.session_identity:replace_source");
                let named = json!({"message_id": null});
                source = change.part_of_named("", [&source], named).await?;
            }
            let named = json!({
                "text": text,
                "message_type": Object::name("gateway.platforms.event:MessageType.TEXT"),
                "source": source,
                "internal": internal,
                "inherit_channel_pin": true,
            });
            let new = source.other("gateway.platforms.event:MessageEvent");
            new.part_of_named("", (), named).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._register_heartbeat_watch",
        |call, quick_key: Value, session_id: Value| async {
            let run = Live::argument(call, "self");
            if run.child("_heartbeat_watch").await?.is_none() {
                run.set("_heartbeat_watch", json!({})).await?;
            }
            let row = Tuple {
                items: (Object::argument("source"), session_id),
            };
            run.put("_heartbeat_watch", quick_key, row).await?;
            tell(&run, "_start_heartbeat_poller", ()).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._unregister_heartbeat_watch",
        |call, quick_key: Value| async {
            let run = Live::argument(call, "self");
            if let Some(watch) = run.child("_heartbeat_watch").await? {
                watch.make("pop", (quick_key, Value::Null)).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._heartbeat_poll_once",
        |call| async {
            let run = Live::argument(call, "self");
            let watch = Live::argument(call, "watch");
            for row in watch.part_of("items", ()).await?.items().await? {
                let key: Value = row.value(0).await?;
                let place = row.part_of("__getitem__", [1]).await?;
                let source = place.part_of("__getitem__", [0]).await?;
                let chat: Value = place.value(1).await?;
                let wake = tell(&run, "_heartbeat_poll_watch", (&watch, &key, &source, chat));
                let done = run.within("_profile_scope_for_source", [&source], wake);
                if let Err(error) = except(done.await)? {
                    tracing::debug!(
                        "heartbeat poll for {} failed: {}",
                        str_of(&key),
                        error.text()
                    );
                }
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._heartbeat_poll_watch",
        |call, quick_key: Value, session_id: Value| async {
            let run = Live::argument(call, "self");
            poll(&run, &quick_key, session_id).await
        }
    )
    .keeps(KEPT),
    inner!(SETTLE, |call| async {
        let mgr = Live::argument(call, "mgr");
        let settle = "gateway.run_heartbeat_acceptance:settle_heartbeat_attempt";
        mgr.function::<()>(settle, (Object::argument("event"), &mgr))
            .await
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._revived_sender_authorized",
        |call, kind: String, session_id: Value| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            if run
                .says("_is_user_authorized_for_source", [&source])
                .await?
            {
                return Ok(true);
            }
            let fresh = made("builtins:set", &NONE);
            let args = ("_revived_unauthorized_warned", fresh);
            let warned = run.part_of("__dict__.setdefault", args).await?;
            let row = Tuple {
                items: (&kind, &session_id),
            };
            if !warned.says("__contains__", [&row]).await? {
                tell(&warned, "add", [&row]).await?;
                let app: Option<Value> = source.known_field("platform.value").await?;
                tracing::warn!(
                    "{kind} for session {} not fired: its sender is no longer authorized on {}",
                    str_of(&session_id),
                    app.as_ref().map_or_else(|| "?".to_owned(), str_of)
                );
            }
            Ok(false)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._prime_revived_route",
        |call| async {
            let app = Live::argument(call, "adapter");
            let named = json!({"text": "", "source": Object::argument("source")});
            let new = app.other("gateway.platforms.event:MessageEvent");
            let event = new.part_of_named("", (), named).await?;
            let warm = "gateway.run_goals:prime_revived_egress";
            app.made_by(warm, (&app, event)).await.map(drop)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._start_heartbeat_poller",
        |call| async { start(&Live::argument(call, "self")).await }
    ),
    flow!(LOOP, |call, seconds: Value| async {
        let run = Live::argument(call, "self");
        let pass = run.callback(PASS, json!({"self": run}), &[]).await?;
        loop {
            sleep(&run, &seconds).await?;
            // Each pass is a call of its own, so Python can forget its objects at the end of the pass.
            if let Some(pass) = &pass {
                tell(pass, "", ()).await?;
            }
        }
        #[expect(unreachable_code, reason = "the type of the endless work")]
        Ok(())
    }),
    flow!(PASS, |call| async {
        let run = Live::argument(call, "self");
        let restore = "gateway.run_heartbeat_restore:restore_heartbeat_watches";
        run.function::<()>(restore, [&run]).await?;
        if let Some(watch) = run.child("_heartbeat_watch").await?
            && watch.is_true().await?
        {
            tell(&run, "_heartbeat_poll_once", [watch]).await?;
        }
        Ok(())
    }),
];

async fn poll(run: &Live<'_>, key: &Value, mut chat: Value) -> Done<()> {
    let (watch, source) = (run.given("watch"), run.given("source"));
    tell(run, "_warm_goals_session_db", ["heartbeat poll"]).await?;
    if let Some(store) = run.child("session_store").await? {
        chat = store.call("peek_session_id", [key]).await?;
        if !is_true(&chat) {
            return watch.make("pop", (key, Value::Null)).await.map(drop);
        }
        let row = Tuple {
            items: (&source, &chat),
        };
        watch.put("", key, row).await?;
    }
    let Some(app) = run.make("_delivery_adapter_for", [&source]).await? else {
        return Ok(());
    };
    let is_local = app
        .is_one_of(&["gateway.session_local:LocalSessionAdapter"])
        .await?;
    // A chat of the desktop has no handler for messages. Its authority takes the heartbeat.
    if !is_local && !app.is_on("_message_handler").await? {
        return Ok(());
    }
    if is_local {
        let args = (
            inside(&app, "authority"),
            inside(&source, "chat_id"),
            "viewer_heartbeat",
        );
        let is_theirs = run.other("gateway.session_viewer_automation:viewer_driven");
        if is_theirs.says("", args).await? {
            // The terminal program shows only the turns that it starts, so it starts this one.
            return Ok(());
        }
    }
    tell(run, "_prime_revived_route", (&app, &source)).await?;
    let has_owner = run.child("session_authority").await?.is_some();
    if has_owner {
        let admit = "gateway.run_heartbeat_acceptance:admit_heartbeat";
        if run
            .other(admit)
            .says("", (run, &app, &source, &chat, key))
            .await?
        {
            return Ok(());
        }
        // The turn below skips the list of people who may write, so the saved sender is checked here.
        let may = vec![json!(source), "heartbeat".into(), chat.clone()];
        let may = bound(run, "_revived_sender_authorized", may);
        if !run
            .says("_authorize_source_prepared", (&source, may))
            .await?
        {
            return Ok(());
        }
    }
    if is_busy(run, &app, key).await? || is_paused(run, "heartbeat").await? {
        // The heartbeat stays due.
        return Ok(());
    }
    let beat = manager(run, BEAT, &chat).await?;
    if !beat.says("has_heartbeat", ()).await? {
        return watch.make("pop", (key, Value::Null)).await.map(drop);
    }
    let prompt: Value = beat.call("due_prompt", ()).await?;
    if !is_true(&prompt) {
        return Ok(());
    }
    let named = json!({"internal": has_owner});
    let event = run
        .part_of_named("_synthetic_prompt_event", (&source, prompt), named)
        .await?;
    event.put("metadata", "gateway_session_key", key).await?;
    let marks = [
        ("_heartbeat_execution_started", false.into()),
        ("_heartbeat_session_id", chat),
    ];
    set_all(&event, &marks).await?;
    let done = app.make("handle_message", [&event]).await;
    let task = match app.child("_session_tasks").await? {
        Some(tasks) => tasks.later("get", [key]).await?,
        None => None,
    };
    if let Some(task) = task {
        let known = json!({"event": event, "mgr": beat});
        let settle = run.callback(SETTLE, known, &["done"]).await?;
        tell(&task, "add_done_callback", [settle]).await?;
    } else if !app.says("_active_sessions.__contains__", [key]).await? {
        beat.make("abandon_fire", ()).await?;
    }
    done.map(drop)
}

async fn is_busy(run: &Live<'_>, app: &Live<'_>, key: &Value) -> Done<bool> {
    if run.says("_is_session_running", [key]).await?
        || app.says("_active_sessions.__contains__", [key]).await?
    {
        return Ok(true);
    }
    let named = json!({"adapter": app});
    let waiting: i64 = run.call_named("_queue_depth", [key], named).await?;
    Ok(waiting > 0)
}

/// Whether the person stopped all work with `hermes pause`.
pub(super) async fn is_paused(run: &Live<'_>, what: &str) -> Done<bool> {
    let check = run.other("agent.estop:check_paused");
    check.says("", (what, Object::name(LOGGER))).await
}

async fn start(run: &Live<'_>) -> Done<()> {
    if let Some(task) = run.child("_heartbeat_poll_task").await?
        && !task.says("done", ()).await?
    {
        return Ok(());
    }
    let seconds: Value = run
        .other("hermes_cli.heartbeat:POLL_SECONDS")
        .field("")
        .await?;
    let start = async {
        let known = json!({"self": run, "seconds": seconds});
        let work = run.callback(LOOP, known, &[]).await?;
        let work = crate::gateway::access::ask::must(work)?;
        let task = spawn(&work, "", ()).await?;
        run.set("_heartbeat_poll_task", &task).await?;
        // The task never ends. Without this mark the gateway would look busy forever.
        task.set("_hermes_supervised_watcher", true).await?;
        if let Some(tasks) = run.child("_background_tasks").await? {
            tell(&tasks, "add", [&task]).await?;
            let forget = inside(&tasks, "discard");
            tell(&task, "add_done_callback", [forget]).await?;
        }
        Ok(())
    };
    if except(start.await)?.is_err() {
        tracing::debug!("Failed to start heartbeat poller");
    }
    Ok(())
}
