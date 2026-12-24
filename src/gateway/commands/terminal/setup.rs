//! The first start of the desktop app, which asks a person for the settings without a chat.

use serde_json::{Value, json};

use super::{
    super::{
        discard::storage,
        picker::has,
        step::{Explain, Step, is_a, lock, new, reason, refusal},
    },
    Params, bound, in_thread,
};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_setup:handlers", |call| {
        let client = Live::argument(&call, "connection");
        let all = [("onboarding.state", STATE), ("onboarding.set_run", SET)];
        Ok(bound(&client, &all))
    }),
    function!("gateway.session_setup:_authorize", |call| {
        let client = Live::argument(&call, "connection");
        check_owner(&client).await.map(|()| Value::Null)
    }),
    function!("gateway.session_setup:_retire", |call| {
        let client = Live::argument(&call, "connection");
        end_old(&client).await.map(|()| Value::Null)
    })
    .in_step(),
    function!(READ, |call| {
        let client = Live::argument(&call, "connection");
        read(&client, call.get("assume_fresh")?).await
    }),
    function!(STATE, |call| {
        let client = Live::argument(&call, "connection");
        state(&client, &call.get("params")?).await
    })
    .in_step(),
    function!(SET, |call| {
        let client = Live::argument(&call, "connection");
        set(&client, call.get("params")?).await
    })
    .in_step(),
];

const STATE: &str = "gateway.session_setup:state";
const SET: &str = "gateway.session_setup:set_run";
const READ: &str = "gateway.session_setup:_state";
/// The older way, with a chat.
const OLD_STATE: &str = "tui_gateway.server:_run_state";
const SAVE: &str = "hermes_cli.onboarding_run:set_run";

async fn check_owner(client: &Live<'_>) -> Step<()> {
    if has(&client.part("actor").await?, "session:operator").await? {
        Ok(())
    } else {
        Err(refusal("permission_denied"))
    }
}

/// Ends the first start that an older version did in a chat. The messages of the chat stay.
async fn end_old(client: &Live<'_>) -> Step<()> {
    let main = match client.make("_sibling_for", ["default"]).await {
        Err(error) if reason(&error).is_some() => None,
        main => main?,
    };
    let authority = main.as_ref().unwrap_or(client).part("authority").await?;
    let end = async {
        let is_done: Option<Value> = authority.known_field("_sessionless_setup_migrated").await?;
        if is_done.as_ref().is_some_and(is_true) {
            return Ok(());
        }
        let store = storage(&authority).await?;
        let end = "hermes_cli.onboarding_run:retire_conversational_runs";
        let end = new(
            "functools:partial",
            (client.other(end), &store),
            json!({"persistence": store}),
        );
        let tracked = "gateway.session_runtime_workers:tracked_write";
        let ended = client.made_by(tracked, (&authority, end)).await?;
        let ended: Vec<Value> = client.function("builtins:list", [ended]).await?;
        for id in ended {
            if let Some(live) = authority.make("sessions.get", [&id]).await? {
                let withdraw = "gateway.session_server_requests:withdraw";
                let args = (live.part("event_stream").await?, id, "setup_beat");
                client.function::<Value>(withdraw, args).await?;
            }
        }
        authority.set("_sessionless_setup_migrated", true).await
    };
    let one = lock(&authority, "_onboarding_start_lock").await?;
    one.hold("", end).await
}

async fn read(client: &Live<'_>, is_fresh: Value) -> Step<Value> {
    let of_run = |name: &str| client.other(&format!("hermes_cli.onboarding_run:{name}"));
    let named = json!({"assume_fresh": is_fresh});
    let run: Value = of_run("should_run").call_named("", (), named).await?;
    let mut state = Params::from_iter([("run".to_owned(), run)]);
    state.extend(of_run("guide_progress").call::<Params>("", ()).await?);
    let is_here = client.part("transport").await?;
    let is_here: Option<Value> = is_here.known_field("desktop_local").await?;
    let is_here = is_here.as_ref().is_some_and(is_true);
    state.insert("eligible".to_owned(), is_here.into());
    Ok(state.into())
}

/// Only reads, so that a client that asks again and again changes nothing.
async fn state(client: &Live<'_>, params: &Params) -> Step<Value> {
    check_owner(client).await?;
    let is_set = |name| params.get(name).is_some_and(is_true);
    let is_fresh = is_set("assume_fresh");
    if is_set("sessionless") {
        return in_thread(client, (client.other(READ), client, is_fresh)).await;
    }
    let thread = client.other("asyncio:to_thread");
    let named = json!({"assume_fresh": is_fresh});
    thread
        .call_named("", [client.other(OLD_STATE)], named)
        .await
}

async fn set(client: &Live<'_>, params: Value) -> Step<Value> {
    check_owner(client).await?;
    let class =
        "tui_gateway.contracts.profiles_vault_complete_foreign_subagents:OnboardingSetRunParams";
    let wish = match client
        .other(class)
        .part_of("model_validate", [params])
        .await
    {
        Err(error) if is_a(client, &error, &["pydantic:ValidationError"]).await? => {
            return Err(refusal("invalid_params")
                .explain(error.text())
                .because(&error));
        }
        wish => wish?,
    };
    let get = async |name: &str| wish.field::<Value>(name).await;
    let is_without_chat = is_true(&get("sessionless").await?);
    let thread = client.other("asyncio:to_thread");
    let mut named = json!({"mark_profile_offered": get("mark_profile_offered").await?});
    if is_without_chat {
        // Only the real start ends the older one, and never a read.
        end_old(client).await?;
        named["step"] = get("step").await?;
        named["restart"] = get("restart").await?;
        named["sessionless"] = true.into();
    }
    let args = (client.other(SAVE), get("run").await?);
    thread.call_named::<Value>("", args, named).await?;
    if is_without_chat {
        return in_thread(client, (client.other(READ), client)).await;
    }
    in_thread(client, [client.other(OLD_STATE)]).await
}
