//! What a person sees of a goal: a line below the answer, or the card of the desktop.

use serde_json::{Value, json};

use super::{super::wakes::rows::active, KEPT};
use crate::gateway::{
    access::ask::{Done, except, must},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, is_true, is_word},
    },
    turn::tools::{attributes, inside, quiet, tell},
};

const DELIVER: &str = "gateway.run_goals:GatewayGoalsMixin._defer_goal_status_notice_after_delivery.<locals>._deliver";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._goal_notice_adapter",
        |call| async {
            let source = Object::argument("source");
            let run = Live::argument(call, "self");
            let app = run.make("_delivery_adapter_for", [source]).await?;
            match app {
                Some(app) if app.is_true().await? => Ok(Some(app)),
                app => {
                    let [name] = attributes(&run.given("source"), ["platform"]).await?;
                    tracing::debug!("goal continuation: no adapter for {}", str_of(&name));
                    Ok(app)
                }
            }
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._send_goal_status_notice",
        |call, message: Value| async { send(&Live::argument(call, "self"), &message).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._defer_goal_status_notice_after_delivery",
        |call, message: Value, run_generation: Value| async {
            defer(&Live::argument(call, "self"), &message, run_generation).await
        }
    )
    .keeps(KEPT),
    flow!(DELIVER, |call, message: Value| async {
        let run = Live::argument(call, "self");
        let args = (Object::argument("source"), message);
        if let Err(error) = except(tell(&run, "_send_goal_status_notice", args).await)? {
            tracing::warn!("goal continuation: status send failed: {}", error.text());
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._publish_local_control",
        |call, only_if_present: Value| async {
            let (run, source) = (Live::argument(call, "self"), Live::argument(call, "source"));
            let [app] = attributes(&source, ["platform"]).await?;
            if !is_word(&app, "local") {
                return Ok(());
            }
            let args = (active(&run).await?, inside(&source, "chat_id"));
            let show = run.other("gateway.session_control_actions:publish_async");
            let named = json!({"only_if_present": only_if_present});
            show.make_named("", args, named).await.map(drop)
        }
    )
    .keeps(KEPT),
];

async fn send(run: &Live<'_>, message: &Value) -> Done<()> {
    let source = run.given("source");
    let [app] = attributes(&source, ["platform"]).await?;
    if is_word(&app, "local") {
        // Nothing goes out for a chat of the desktop. Its window reads the events.
        let Some(owner) = active(run).await? else {
            return Ok(());
        };
        let chat = inside(&source, "chat_id");
        if let Some(live) = owner.make("sessions.get", [&chat]).await? {
            let args = (chat, json!({"kind": "goal", "text": message}));
            let named = json!({"event_type": "status.update"});
            live.make_named("event_stream.publish", args, named).await?;
        }
        return Ok(());
    }
    let app = run.make("_goal_notice_adapter", [&source]).await?;
    let Some(app) = app else {
        return Ok(());
    };
    let place = run.make("_thread_metadata_for_source", [&source]).await;
    let named = json!({"metadata": quiet(place)?.flatten()});
    let args = (inside(&source, "chat_id"), message);
    let Some(result) = app.make_named("send", args, named).await? else {
        return Ok(());
    };
    let is_sent: Option<Value> = result.known_field("success").await?;
    if is_sent.is_some_and(|is_sent| !is_true(&is_sent)) {
        let why: Option<Value> = result.known_field("error").await?;
        let why = why
            .as_ref()
            .map_or_else(|| "unknown error".to_owned(), str_of);
        tracing::warn!("goal continuation: status send failed: {why}");
    }
    Ok(())
}

/// Sends the line after the answer, because the app sends the answer only when this function ended.
async fn defer(run: &Live<'_>, message: &Value, turn: Value) -> Done<()> {
    let source = run.given("source");
    let Some(app) = run.make("_goal_notice_adapter", [&source]).await? else {
        return Ok(());
    };
    let known = json!({"self": run, "source": source, "message": message});
    let deliver = must(run.callback(DELIVER, known, &[]).await?)?;
    let key = quiet(
        run.call::<Value>("_session_key_for_source", [&source])
            .await,
    )?;
    if let Some(key) = key.filter(is_true)
        && app
            .child("register_post_delivery_callback")
            .await?
            .is_some()
    {
        let register = async {
            let mut turn = turn;
            // A message that waited can run without a turn of the app. The number of its own turn comes first.
            if turn.is_null()
                && let Some(turns) = app.child("_active_sessions").await?
                && let Some(now) = turns.make("get", [&key]).await?
            {
                [turn] = attributes(&now, ["_hermes_run_generation"]).await?;
            }
            let named = json!({"generation": turn});
            app.make_named("register_post_delivery_callback", (&key, &deliver), named)
                .await
        };
        match except(register.await)? {
            Ok(_) => return Ok(()),
            Err(error) => tracing::debug!(
                "goal continuation: post-delivery callback registration failed: {}",
                error.text()
            ),
        }
    }
    tell(&deliver, "", ()).await
}
