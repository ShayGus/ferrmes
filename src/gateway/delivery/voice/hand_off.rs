//! Work that a voice model gives to Hermes. It runs as a normal turn in the text channel of the call.
//!
//! The model calls these functions from its own thread. So each step goes to the event loop of the gateway, and one step
//! waits for the step before it.

use serde_json::{Value, json};

use crate::gateway::{
    delivery::{Result, caught, objects::shown, values::is_true},
    rules::{Rule, live::Live, values::is_word},
};

const LINKED: &str =
    "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner._enqueue.<locals>._linked";
const SUBMIT: &str = "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.submit.<locals>._submit";
const INTERRUPT: &str =
    "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.interrupt.<locals>._interrupt";
const WITHDRAW: &str =
    "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.withdraw.<locals>._withdraw";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.__init__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            for name in ["runner", "adapter", "guild_id", "loop"] {
                this.set(&format!("_{name}"), this.given(name)).await?;
            }
            this.set("_active_user_id", 0).await?;
            this.set("_op_tail", ()).await
        }
    ),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner._speaker_user_id",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let calls = match this.child("_adapter").await? {
                Some(adapter) => adapter.child("_voice_live_calls").await?,
                None => None,
            };
            match calls {
                Some(calls) => calls.call("speaker_id", [server(&this).await?]).await,
                None => Ok(Value::from(0)),
            }
        }
    ),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner._turn_user_id",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let person: Value = this.field("_active_user_id").await?;
            if is_true(&person) {
                return Ok(person);
            }
            this.call("_speaker_user_id", ()).await
        }
    ),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner._source",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let person: Value = this.call("_turn_user_id", ()).await?;
            if !is_true(&person) {
                return Ok(None);
            }
            let args = (this.part("_adapter").await?, server(&this).await?, person);
            this.make("_runner._voice_channel_source", args).await
        }
    ),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner._session_key",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let Some(source) = this.make("_source", ()).await? else {
                return Ok(Value::Null);
            };
            let key = this.call("_runner._session_key_for_source", [source]).await;
            Ok(caught(key)?.unwrap_or_else(|_| {
                tracing::debug!("voice turn runner: session key resolution failed");
                Value::Null
            }))
        }
    ),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner._enqueue",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let known = json!({
                "self": this, "prev": this.child("_op_tail").await?, "factory": this.given("factory"),
            });
            let Some(work) = this.callback(LINKED, known, &[]).await? else {
                return Ok(());
            };
            let work = work.later("", ()).await?;
            let start = this.other("asyncio:run_coroutine_threadsafe");
            let events = this.child("_loop").await?;
            let end = start.part_of("", (work, events)).await?;
            this.set("_op_tail", end).await
        }
    ),
    flow!(LINKED, &[], |call| async {
        let this = Live::argument(call, "self");
        if let Some(before) = Live::optional(call, "prev") {
            let wait = this.other("asyncio:wrap_future");
            let events = json!({ "loop": this.child("_loop").await? });
            wait.run_named("", [before], events).await?;
        }
        // A step that fails must not stop the ones after it.
        if caught(this.given("factory").run("", ()).await)?.is_err() {
            tracing::error!("voice turn runner: gateway op failed");
        }
        Ok(())
    }),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.submit",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let person: Value = this.call("_speaker_user_id", ()).await?;
            if !is_true(&person) {
                let server = shown(&server(&this).await?);
                tracing::warn!("voice consult dropped: no speaker context for guild {server}");
                return Ok(false);
            }
            this.set("_active_user_id", &person).await?;
            let known = json!({ "self": this, "user_id": person, "task": this.given("task") });
            let work = this.callback(SUBMIT, known, &[]).await?;
            this.run("_enqueue", [work]).await?;
            Ok(true)
        }
    ),
    flow!(SUBMIT, &[], |call| async {
        let this = Live::argument(call, "self");
        let args = (
            server(&this).await?,
            this.given("user_id"),
            this.given("task"),
        );
        let about = json!({ "consult": true, "adapter": this.part("_adapter").await? });
        this.run_named("_runner._handle_voice_channel_input", args, about)
            .await
    }),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.interrupt",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let Some(source) = this.make("_source", ()).await? else {
                return Ok(());
            };
            let key: Value = this.call("_session_key", ()).await?;
            if !is_true(&key) {
                return Ok(());
            }
            let chat = shown(&source.field("chat_id").await?);
            let known = json!({ "self": this, "session_key": key, "chat_id": chat });
            let work = this.callback(INTERRUPT, known, &[]).await?;
            this.run("_enqueue", [work]).await
        }
    ),
    flow!(INTERRUPT, &[], |call| async {
        let this = Live::argument(call, "self");
        let args = (this.given("session_key"), this.given("chat_id"));
        this.run("_adapter.interrupt_session_activity", args).await
    }),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.is_busy",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let key: Value = this.call("_session_key", ()).await?;
            if !is_true(&key) {
                return Ok(false);
            }
            let adapter = this.part("_adapter").await?;
            match adapter.child("_active_sessions").await? {
                Some(busy) => busy.call("__contains__", [key]).await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.withdraw",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let key: Value = this.call("_session_key", ()).await?;
            if !is_true(&key) {
                return Ok(());
            }
            let source = this.make("_source", ()).await?;
            let known = json!({
                "adapter": this.part("_adapter").await?, "runner": this.part("_runner").await?,
                "source": source, "session_key": key, "texts": this.given("texts"),
            });
            let work = this.callback(WITHDRAW, known, &[]).await?;
            this.run("_enqueue", [work]).await
        }
    ),
    flow!(WITHDRAW, &[], |call,
                          session_key: String,
                          texts: Vec<Value>| async {
        let adapter = Live::argument(call, "adapter");
        if let Some(waiting) = adapter.child("_pending_messages").await?
            && let Some(event) = waiting.make("get", [&session_key]).await?
            // A typed message that joined this work stays.
            && event.is_on("voice_consult").await?
            && !event.is_on("voice_text_mirror").await?
            && texts.contains(&event.field("text").await?)
        {
            waiting.run("pop", (&session_key, ())).await?;
        }
        let withdraw = "gateway.voice_realtime.bridge:_withdraw_durable_hand_offs";
        let args = (
            adapter.given("runner"),
            adapter.given("source"),
            session_key,
            texts,
        );
        adapter.other(withdraw).run("", args).await
    }),
    flow!(
        "gateway.voice_realtime.bridge:DiscordVoiceTurnRunner.is_queue_empty",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let key: Value = this.call("_session_key", ()).await?;
            if !is_true(&key) {
                return Ok(true);
            }
            let adapter = this.part("_adapter").await?;
            let Some(waiting) = adapter.child("_pending_messages").await? else {
                return Ok(true);
            };
            // An empty entry can stay behind, and it does not count.
            match waiting.make("get", [key]).await? {
                Some(event) => Ok(!event.is_true().await?),
                None => Ok(true),
            }
        }
    ),
    plain!(
        "gateway.voice_realtime.bridge:_is_spoken_hand_off",
        &[],
        |_call, payload: Value, texts: Vec<Value>| is_hand_off(&payload, &texts)
    ),
    flow!(
        "gateway.voice_realtime.bridge:_withdraw_durable_hand_offs",
        &[],
        |call, session_key: Value, texts: Vec<Value>| async {
            let runner = Live::argument(call, "runner");
            let source = Live::optional(call, "source");
            withdraw(&runner, source, &session_key, &texts).await
        }
    ),
];

async fn server(this: &Live<'_>) -> Result<Value> {
    this.field("_guild_id").await
}

/// Whether a message in the queue is work of the voice model with one of these texts, and no typed text joined it.
fn is_hand_off(payload: &Value, texts: &[Value]) -> bool {
    let event = &payload["native_text_v1"]["event"];
    let text = payload.get("text").unwrap_or(&Value::Null);
    event["voice_consult"] == true && event["voice_text_mirror"] != true && texts.contains(text)
}

/// Takes the work out of the saved queue too. Work that already runs is stopped by the controller.
async fn withdraw(
    runner: &Live<'_>,
    source: Option<Live<'_>>,
    route: &Value,
    texts: &[Value],
) -> Result<()> {
    let mut owner = None;
    if let Some(source) = source
        && let Some(home) = runner
            .make("_resolve_profile_home_for_source", [source])
            .await?
    {
        let find = runner.other("gateway.voice_realtime.bridge:authority_for_home");
        owner = find.make("", (runner, home)).await?;
    }
    if owner.is_none() {
        let find = runner.other("gateway.voice_realtime.bridge:active_authority");
        owner = find.make("", [runner]).await?;
    }
    let Some(owner) = owner else {
        return Ok(());
    };
    let sessions = owner.part("sessions").await?;
    let names: Vec<Value> = runner.function("builtins:list", [&sessions]).await?;
    let live = sessions.part_of("values", ()).await?;
    let route_of = runner
        .other("operator:attrgetter")
        .part_of("", ["route"])
        .await?;
    let routes = runner.made_by("builtins:map", (route_of, live)).await?;
    let routes: Vec<Value> = runner.function("builtins:list", [routes]).await?;
    let read = runner.other("gateway.voice_realtime.bridge:authority_persistence");
    let to_thread = runner.other("asyncio:to_thread");
    let cancel = runner.other("gateway.voice_realtime.bridge:withdraw_queued");
    for (name, _) in names
        .into_iter()
        .zip(routes)
        .filter(|(_, own)| own == route)
    {
        let list = read.part_of("", [&owner]).await?;
        let list = list.part("admissions.list").await?;
        let rows = to_thread
            .part_of_named("", [list], json!({ "session_id": name }))
            .await?;
        for row in rows.items().await? {
            let status: Value = row.field("status").await?;
            if is_word(&status, "queued") && is_hand_off(&row.field("payload").await?, texts) {
                cancel.run("", (&owner, row)).await?;
            }
        }
    }
    Ok(())
}
