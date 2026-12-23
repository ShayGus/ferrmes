//! The signs in the chat for a turn that no task of the app shows: it writes, it works, it is ready or it failed.

use serde_json::{Value, json};

use crate::gateway::{
    busy::{NONE, Step, values},
    rules::{Rule, live::Live, macros::flow, values::is_word},
};

const TURNS: &str = "producer_turns";
const OBSERVED: &str = "observed_producer_turns";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_producer_lifecycle:_turns", |call| async {
        super::registry(&Live::argument(call, "authority"), TURNS).await
    }),
    flow!(
        "gateway.session_producer_lifecycle:mark_producer_admission",
        |call| async {
            let owner = Live::argument(call, "authority");
            let (event, row) = (Live::argument(call, "event"), Live::argument(call, "row"));
            if !event.is_on("_producer_delivery").await? {
                return Ok(());
            }
            let (status, id): (Value, Value) = values(&row, &["status", "admission_id"]).await?;
            if !is_word(&status, "queued") {
                // The first copy of this message has its turn already.
                return Ok(());
            }
            let turns = super::registry(&owner, TURNS).await?;
            turns
                .call::<Value>("setdefault", (&id, Value::Null))
                .await?;
            if event.is_on("_busy_observed").await? {
                observed(&owner).await?.call::<()>("add", [&id]).await?;
                event
                    .set("_observed_turn", json!({"$tuple": [owner, id]}))
                    .await?;
            }
            Ok(())
        }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_producer_lifecycle:_observed",
        |call| async { observed(&Live::argument(call, "authority")).await }
    ),
    flow!(
        "gateway.session_producer_lifecycle:_Bracket.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            let (app, event) = (
                Live::argument(call, "adapter"),
                Live::argument(call, "event"),
            );
            this.set("adapter", &app).await?;
            this.set("event", &event).await?;
            this.set("hooks", this.given("hooks")).await?;
            let base = |name: &str| this.other(&format!("gateway.platforms.base:{name}"));
            let answers_to = base("_reply_anchor_for_event").make("", [&event]).await?;
            let thread = base("_thread_metadata_for_event")
                .make("", [&event])
                .await?;
            let chat: Value = event.field("source.chat_id").await?;
            let data = this.other("gateway.platforms.helpers:typing_metadata_for_turn");
            let data = data.make("", (app, chat, answers_to, thread)).await?;
            this.set("metadata", data).await?;
            this.set("stop", own(&this, "asyncio.Event").part_of("", NONE).await?)
                .await?;
            this.set("typing", Value::Null).await?;
            this.set("closed", false).await
        }
    ),
    flow!(
        "gateway.session_producer_lifecycle:_Bracket.stop_typing",
        |call| async {
            let this = Live::argument(call, "self");
            let task = this.child("typing").await?;
            this.set("typing", Value::Null).await?;
            let Some(task) = task else {
                return Ok(());
            };
            this.call::<()>("stop.set", ()).await?;
            let chat: Value = this.field("event.source.chat_id").await?;
            let named = json!({"metadata": this.child("metadata").await?});
            this.call_named::<Value>("adapter._stop_typing_refresh", (chat, task), named)
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_producer_lifecycle:_Bracket.close",
        |call| async {
            let this = Live::argument(call, "self");
            if this.is_on("closed").await? {
                return Ok(());
            }
            this.set("closed", true).await?;
            this.call::<Value>("stop_typing", ()).await?;
            if this.is_on("hooks").await? {
                let known = (
                    "on_processing_complete",
                    this.part("event").await?,
                    this.given("outcome"),
                );
                this.call::<Value>("adapter._run_processing_hook", known)
                    .await?;
            }
            Ok(())
        }
    ),
    flow!("gateway.session_producer_lifecycle:_open", |call| async {
        let owner = Live::argument(call, "authority");
        let event = Live::argument(call, "event");
        let turns = super::registry(&owner, TURNS).await?;
        let id = Live::argument(call, "row");
        let id: Value = id.call("__getitem__", ["admission_id"]).await?;
        if !turns.call::<bool>("__contains__", [&id]).await? {
            return Ok(None);
        }
        open(&owner, &turns, &id, &event).await
    })
    .keeps(&["row"]),
    flow!(
        "gateway.session_producer_lifecycle:_executed_outcome",
        |call| async {
            let captured = Live::argument(call, "captured");
            let mut result = None;
            for name in ["terminal_result", "result"] {
                if captured.call("__contains__", [name]).await? {
                    result = captured.make("get", [name]).await?;
                    break;
                }
            }
            let Some(result) = result else {
                return Ok(outcome(&captured, "SUCCESS"));
            };
            for (name, end) in [
                ("interrupted", "CANCELLED"),
                ("failed", "FAILURE"),
                ("error", "FAILURE"),
            ] {
                if result.is_true().await? && result.says("get", [name]).await? {
                    return Ok(outcome(&captured, end));
                }
            }
            Ok(outcome(&captured, "SUCCESS"))
        }
    )
    .keeps(&["captured"]),
    flow!(
        "gateway.session_producer_lifecycle:close_producer_turn",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            close(&owner, &admission_id, owner.given("outcome")).await
        }
    ),
    flow!(
        "gateway.session_producer_lifecycle:close_settled_turn",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            if observed(&owner)
                .await?
                .call("__contains__", [&admission_id])
                .await?
            {
                return Ok(());
            }
            let end = outcome(&owner, "SUCCESS");
            own(&owner, "close_producer_turn")
                .call::<Value>("", (&owner, admission_id, end))
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_producer_lifecycle:close_observed_turn",
        |call| async {
            let event = Live::argument(call, "event");
            let Some(turn) = event.child("_observed_turn").await? else {
                return Ok(());
            };
            let Some(owner) = turn.item(0).await? else {
                return Ok(());
            };
            let id: Value = turn.value(1).await?;
            observed(&owner).await?.call::<()>("discard", [&id]).await?;
            // A turn that did not start keeps its place. Its own answer shows the end later.
            if super::registry(&owner, TURNS)
                .await?
                .make("get", [&id])
                .await?
                .is_none()
            {
                return Ok(());
            }
            let is_sent = event
                .function("builtins:bool", [event.given("delivered")])
                .await?;
            let end = outcome(&owner, if is_sent { "SUCCESS" } else { "FAILURE" });
            own(&owner, "close_producer_turn")
                .call::<Value>("", (&owner, id, end))
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_producer_lifecycle:drop_producer_turn",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            let turns = super::registry(&owner, TURNS).await?;
            let Some(turn) = turns.make("pop", (admission_id, Value::Null)).await? else {
                return Ok(());
            };
            if turn.is_on("closed").await? {
                return Ok(());
            }
            let work = turn.later("close", [outcome(&owner, "FAILURE")]).await?;
            let main = own(&owner, "asyncio.get_running_loop")
                .part_of("", ())
                .await?;
            let task = main.later("create_task", [work]).await?;
            turn.call::<()>("adapter._background_tasks.add", [&task])
                .await?;
            let forget = turn.part("adapter._background_tasks.discard").await?;
            match task {
                Some(task) => task.call("add_done_callback", [forget]).await,
                None => Ok(()),
            }
        }
    ),
];

/// A name of the module `gateway.session_producer_lifecycle`. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_producer_lifecycle:{name}"))
}

fn outcome<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.platforms.event:ProcessingOutcome.{name}"))
}

/// The turns whose answer another task sends. That task also shows the end.
async fn observed<'a>(owner: &Live<'a>) -> Step<Live<'a>> {
    if let Some(found) = owner.child(OBSERVED).await? {
        return Ok(found);
    }
    let new = owner.other("builtins:set").part_of("", ()).await?;
    owner.set(OBSERVED, &new).await?;
    Ok(new)
}

async fn close(owner: &Live<'_>, id: &Value, outcome: Live<'_>) -> Step<()> {
    let turns = super::registry(owner, TURNS).await?;
    match turns.make("pop", (id, Value::Null)).await? {
        Some(turn) => turn.call::<Value>("close", [outcome]).await.map(drop),
        None => Ok(()),
    }
}

/// Shows that a turn starts. `None` is an app that shows nothing.
async fn open<'a>(
    owner: &Live<'a>,
    turns: &Live<'a>,
    id: &Value,
    event: &Live<'a>,
) -> Step<Option<Live<'a>>> {
    let source = event.part("source").await?;
    let app = owner.make("runner._adapter_for_source", [source]).await?;
    let can_type = match &app {
        Some(app) => {
            let class = owner.other("builtins:type").part_of("", [app]).await?;
            let plain = owner.other("gateway.platforms.base:BasePlatformAdapter.send_typing");
            !class.part("send_typing").await?.same(&plain).await?
        }
        None => false,
    };
    let has_hooks = "gateway.run_turn_followup_ack:_followup_processing_hooks_apply";
    let hooks = owner.made_by(has_hooks, (&app, event)).await?;
    let has_hooks = match &hooks {
        Some(hooks) => hooks.is_true().await?,
        None => false,
    };
    let forget = async || turns.make("pop", (id, Value::Null)).await.map(drop);
    let Some(app) = app.filter(|_| can_type || has_hooks) else {
        forget().await?;
        return Ok(None);
    };
    let work = async {
        let turn = own(owner, "_Bracket")
            .part_of("", (&app, event, hooks))
            .await?;
        turns.put("", id, &turn).await?;
        if can_type {
            let known = (
                event,
                turn.child("stop").await?,
                turn.child("metadata").await?,
            );
            turn.set("typing", app.later("_start_typing_refresh", known).await?)
                .await?;
        }
        if has_hooks {
            app.call::<Value>("_run_processing_hook", ("on_processing_start", event))
                .await?;
        }
        Ok(turn)
    };
    let scope = owner.other("gateway.profile_scope_prefetch:prefetched_delivery_scopes");
    match scope.within("", (&app, event), work).await {
        Ok(turn) => Ok(Some(turn)),
        Err(error) => {
            // Nobody closes this turn later, so it ends here.
            if let Some(turn) = turns.make("get", [id]).await? {
                turn.call::<()>("stop.set", ()).await?;
                if let Some(typing) = turn.child("typing").await? {
                    typing.call::<Value>("cancel", ()).await?;
                }
            }
            forget().await?;
            Err(error)
        }
    }
}
