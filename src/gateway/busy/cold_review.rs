//! `/review` and `/refine` in a chat whose agent is not in memory any more. They read the saved conversation.

use serde_json::{Value, json};

use super::Step;
use crate::gateway::{
    commands::step::except,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Tuple, is_true},
    },
};

const LOAD: &str = "gateway.session_cold_review:cold_review_history.<locals>.load";
const DELIVER: &str = "gateway.session_cold_review:start_cold_refine.<locals>.deliver";
const BODY: &str = "gateway.session_cold_review:start_cold_refine.<locals>.body";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_cold_review:cold_review_history",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let source = Live::argument(call, "source");
            let find = gateway.other("gateway.session_refine:_local_session");
            let found = find.part_of("", (&gateway, &source)).await?;
            if found.item(1).await?.is_some() {
                let known = json!({"authority": found.item(0).await?, "source": source});
                let load = gateway.callback(LOAD, known, &[]).await?;
                return own(&gateway, "asyncio.to_thread").make("", [load]).await;
            }
            let store = gateway.part("async_session_store").await?;
            let entry = store.part_of("get_or_create_session", [source]).await?;
            let id: Value = entry.field("session_id").await?;
            let items = (&id, store.make("load_transcript", [&id]).await?);
            gateway
                .other("builtins:tuple")
                .make("", [json!([items.0, items.1])])
                .await
        }
    ),
    inner!(LOAD, |call| async {
        let owner = Live::argument(call, "authority");
        let known = (
            owner.field::<Value>("profile_id").await?,
            owner.given("source").field::<Value>("chat_id").await?,
        );
        let near = owner
            .other("gateway.session_contract:SessionRef")
            .part_of("", known)
            .await?;
        let target = owner.other("gateway.session_local_recovery:transcript_target");
        let target: Value = target.call("", (&owner, near)).await?;
        let store = owner.other("gateway.session_persistence:authority_persistence");
        let store = store.part_of("", [&owner]).await?;
        let wanted = owner.other("persistence.conversation.messages:ConversationRequest");
        let wanted = wanted
            .part_of_named("", (), json!({"include_lineage": true}))
            .await?;
        let rows = store
            .part_of("messages.read_conversation", (&target, wanted))
            .await?;
        let mut lines = Vec::new();
        for row in rows.items().await? {
            lines.push(row.part_of("as_openai_message", ()).await?);
        }
        Ok(Tuple {
            items: (target, lines),
        })
    }),
    flow!(
        "gateway.session_cold_review:stored_transcript",
        |call, session_key: Value| async {
            let store = Live::argument(call, "runner")
                .part("async_session_store")
                .await?;
            let id: Value = store.call("peek_session_id", [session_key]).await?;
            if !is_true(&id) {
                return Ok(Tuple {
                    items: (id, json!([])),
                });
            }
            let history = store.part_of("load_transcript", [&id]).await?;
            let mut has_talk = false;
            for line in history.items().await? {
                let role: Value = line.call("get", ["role"]).await?;
                if role == "user" || role == "assistant" {
                    has_talk = true;
                    break;
                }
            }
            if !has_talk {
                return Ok(Tuple {
                    items: (id, json!([])),
                });
            }
            let copy = history
                .other("builtins:list")
                .part_of("", [history])
                .await?;
            Ok(Tuple {
                items: (id, json!(copy)),
            })
        }
    ),
    flow!(
        "gateway.session_cold_review:start_cold_refine",
        |call| async { start_refine(call).await }
    )
    .keeps(&["history", "media"]),
    inner!(DELIVER, |call| async {
        let Some(app) = Live::optional(call, "adapter") else {
            return Ok(());
        };
        let text = app
            .function::<String>("builtins:str", [app.given("message")])
            .await?;
        let chat: Value = app.given("source").field("chat_id").await?;
        let named = json!({"metadata": app.given("metadata")});
        let send = app.later_named("send", (chat, text), named).await?;
        let named = json!({
            "logger": own(&app, "logger"), "log_level": 30,
            "log_message": "cold /refine summary delivery scheduling failed",
        });
        app.other("agent.async_utils:safe_schedule_threadsafe")
            .later_named("", (send, app.given("loop")), named)
            .await
            .map(drop)
    }),
    inner!(BODY, |call| async {
        let gateway = Live::argument(call, "runner");
        let started = Live::argument(call, "started");
        let Err(error) = except(refine(&gateway, &started).await)? else {
            return Ok(());
        };
        if started.call("done", ()).await? {
            tracing::warn!("cold /refine failed after it started: {}", error.text());
            return Ok(());
        }
        started.call("set_exception", [error]).await
    })
    .keeps(&["history", "media"]),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_cold_review:{name}"))
}

/// Starts the review in a thread of its own. The answer is ready when the review runs, or has the error of the start.
async fn start_refine(call: &Call) -> Step<Option<Live<'_>>> {
    let gateway = Live::argument(call, "runner");
    let source = Live::argument(call, "source");
    let of_run = |name: &str| gateway.other(&format!("gateway.run:{name}"));
    let main = own(&gateway, "asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    let app = gateway.make("_delivery_adapter_for", [&source]).await?;
    let thread = gateway
        .make("_thread_metadata_for_source", [&source])
        .await?;
    let named = json!({"platform": source.child("platform").await?});
    let data = of_run("_non_conversational_metadata")
        .make_named("", [thread], named)
        .await?;
    let data = of_run("_interim_metadata").make("", [data]).await?;
    let started = own(&gateway, "concurrent.futures.Future")
        .part_of("", ())
        .await?;
    let known = json!({"adapter": app, "source": source, "metadata": data, "loop": main});
    let deliver = gateway.callback(DELIVER, known, &["message"]).await?;
    let given = |name: &str| gateway.given(name);
    let known = json!({
        "runner": gateway, "source": source, "session_key": given("session_key"), "session_id": given("session_id"),
        "history": given("history"), "focus": given("focus"), "media": given("media"),
        "started": started, "deliver": deliver,
    });
    let body = gateway.callback(BODY, known, &[]).await?;
    let thread = gateway.other("agent.memory_provider:spawn_context_thread");
    let thread = thread
        .part_of_named("", [body], json!({"name": "cold-refine"}))
        .await?;
    thread.call::<()>("start", ()).await?;
    own(&gateway, "asyncio.wrap_future")
        .later("", [started])
        .await
}

/// The review, with a new agent that only gives its settings to the review.
async fn refine(gateway: &Live<'_>, started: &Live<'_>) -> Step<()> {
    let given = |name: &str| gateway.given(name);
    let known = (
        gateway,
        given("source"),
        given("session_key"),
        given("session_id"),
    );
    let scope = own(gateway, "cold_review_parent")
        .open("", known, json!({}))
        .await?;
    let parent = scope.object()?;
    let work = async {
        parent
            .set("background_review_callback", given("deliver"))
            .await?;
        let mut named = json!({
            "messages_snapshot": given("history"), "review_memory": true, "explicit": true,
        });
        let media = given("media");
        if gateway.function("builtins:bool", [&media]).await? {
            let prepare = "agent.background_review:prepare_review_media";
            let ready = gateway.made_by(prepare, (&parent, media)).await?;
            if let Some(ready) = ready
                && ready.is_true().await?
            {
                named["media"] = json!(ready);
            }
        }
        let has_skills = match parent.child("valid_tool_names").await? {
            Some(tools) => tools.call("__contains__", ["skill_manage"]).await?,
            None => false,
        };
        named["review_skills"] = has_skills.into();
        let focus = given("focus");
        let has_focus = gateway.function("builtins:bool", [&focus]).await?;
        named["focus"] = if has_focus { json!(focus) } else { Value::Null };
        parent
            .call_named::<Value>("_spawn_background_review", (), named)
            .await?;
        started.call::<()>("set_result", [Value::Null]).await?;
        if let Some(run) = parent.child("_background_review_run").await? {
            run.call::<Value>("request_done.wait", ()).await?;
        }
        Ok(())
    };
    let done: Result<(), HermesError> = work.await;
    scope.leave(done).await
}
