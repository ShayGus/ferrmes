//! A person picks a model or a level while the agent answers. The gateway keeps the pick in the database, and the next
//! answer uses it.

use serde_json::{Map, Value, json};

use super::super::{
    discard::storage,
    loose::text,
    step::{Step, except, is_a, new, read, reason},
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_deferred_pick:defer_pick", |call| {
        let authority = Live::argument(&call, "authority");
        let actor = Live::argument(&call, "actor");
        let chat = Live::argument(&call, "ref");
        keep(&authority, &actor, &chat, &call.get("params")?).await
    }),
    function!("gateway.session_deferred_pick:reask_on_attach", |call| {
        let boundary = Boundary::given(&call);
        boundary.ask_again().await.map(|()| Value::Null)
    })
    .in_step(),
    function!(COMMIT, |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let operation: String = call.get("operation")?;
        commit(&authority, &chat, &call.get("entry")?, &operation).await
    })
    .in_step(),
    function!("gateway.session_deferred_pick:_commit_level", |call| {
        let boundary = Boundary::given(&call);
        let mut pick: Pick = call.get("pick")?;
        boundary.level(call.get("raw")?, &mut pick).await
    })
    .in_step(),
    function!(
        "gateway.session_deferred_pick:apply_deferred_pick",
        |call| {
            let boundary = Boundary::given(&call);
            boundary.apply().await.map(|()| Value::Null)
        }
    )
    .in_step(),
];

type Pick = Map<String, Value>;

const COMMIT: &str = "gateway.session_deferred_pick:_commit";

/// Keeps the pick of a person who can change the chat. A second request with the same id gets the same answer.
async fn keep(
    authority: &Live<'_>,
    actor: &Live<'_>,
    chat: &Live<'_>,
    params: &Pick,
) -> Step<Value> {
    let given = |name: &str| params.get(name).cloned().unwrap_or_default();
    let operation = params.get("operation").cloned();
    let operation = operation.unwrap_or_else(|| "model".into());
    let payload = given("payload");
    let of_runtime = |name: &str| authority.other(&format!("persistence.authority.runtime:{name}"));
    let check = of_runtime("parse_mutation");
    check.make("", (&operation, &payload)).await?;
    let mut shown = Value::Null;
    if operation == "model" {
        let is_reset = "gateway.session_mutation_model:is_model_reset";
        if is_true(&authority.function(is_reset, [&payload]).await?) {
            // The person sees the name of the model, and not the word "reset".
            let default = "gateway.session_mutation_model:configured_default";
            let default: Tuple<Vec<Value>> = authority.function(default, [authority]).await?;
            shown = default.items.first().cloned().unwrap_or_default();
        }
    }
    let person: Value = actor.field("subject").await?;
    let id: Value = chat.field("session_id").await?;
    let named = json!({
        "operation": operation, "payload": payload, "expected_revision": given("expected_revision"),
        "expected_generation": given("expected_generation"),
    });
    let request = given("request_id");
    let key = of_runtime("mutation_receipt_key");
    let args = (&person, &id, &request);
    let key: Tuple<(Value, Value)> = key.call_named("", args, named).await?;
    let (key, digest) = key.items;
    let pick = json!({
        "operation": operation, "principal_id": person, "request_id": request, "payload": payload, "shown": shown,
    });
    let pick = new("persistence.authority.runtime:DeferredPick", (), pick);
    let named = json!({"key": key, "digest": digest, "session_id": id, "pick": pick});
    let epoch: Value = authority.field("epoch").await?;
    let store = storage(authority).await?;
    let kept = store.make_named("runtime.defer_model_pick", [epoch], named);
    Ok(json!(kept.await?))
}

/// Makes the change. `None` means that something still works in the chat, so the pick waits for the next time.
async fn commit(
    authority: &Live<'_>,
    chat: &Live<'_>,
    entry: &Pick,
    operation: &str,
) -> Step<Value> {
    let given = |name: &str| entry.get(name).cloned().unwrap_or_default();
    let (person, request) = (given("principal_id"), given("application_id"));
    let id: Value = chat.field("session_id").await?;
    let store = storage(authority).await?;
    let is_done = store.call("aio.runtime.has_mutation_receipt", (&person, &id, &request));
    if is_true(&is_done.await?) {
        // The gateway ended after the change and before the pick went away.
        return Ok(json!({"status": "replayed"}));
    }
    let row = store.part_of("aio.sessions.get", [&id]).await?;
    let now: Tuple<(Value, Value)> =
        read(&row, &["runtime_revision", "runtime_generation"]).await?;
    let (revision, generation) = now.items;
    let params = json!({
        "session_id": id, "request_id": request, "expected_revision": revision, "expected_generation": generation,
        "operation": operation, "payload": given("payload"),
    });
    let write = authority.other("gateway.session_mutations:write_mutation");
    let args = (authority, chat, params, Value::Null);
    let named = json!({"principal_id": person});
    let error = match except(write.make_named("", args, named).await)? {
        Ok(result) => return Ok(json!(result)),
        Err(error) => error,
    };
    let guards = ["persistence.core.errors:MUTATION_GUARD_REFUSALS"];
    if is_a(authority, &error, &guards).await? {
        return Ok(Value::Null);
    }
    let refused = json!({"session_id": id, "operation": operation, "status": "refused"});
    Ok(match reason(&error) {
        Some("session_busy") => Value::Null,
        Some(why) => with_reason(refused, &error, why),
        None => {
            // An error here must not stop the chat, because the same pick would come again and again.
            tracing::error!(
                "Deferred {operation} pick on {} failed to resolve: {}",
                text(&id),
                error.text()
            );
            let mut refused = refused;
            refused["reason"] = format!("{operation}_resolution_failed").into();
            refused
        }
    })
}

/// What the clients can show about the refusal.
fn with_reason(mut refused: Value, error: &HermesError, why: &str) -> Value {
    refused["reason"] = why.into();
    let (field, detail) = (error.field("field"), error.field("detail"));
    if why == "provider_reauth_required" && is_true(field) {
        refused["field"] = field.clone();
    }
    let is_about_pick = field == "payload.effort"
        || ["provider_reauth_required", "model_resolution_failed"].contains(&why);
    if is_true(detail) && is_about_pick {
        refused["detail"] = detail.clone();
    }
    refused
}

/// A chat between two answers.
struct Boundary<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    live: Live<'a>,
}

impl<'a> Boundary<'a> {
    fn given(call: &'a crate::gateway::rules::Call) -> Self {
        Self {
            authority: Live::argument(call, "authority"),
            chat: Live::argument(call, "ref"),
            live: Live::argument(call, "live"),
        }
    }

    async fn id(&self) -> Step<Value> {
        self.chat.field("session_id").await
    }

    /// A client that opens the chat sees the open question about an expensive model too.
    async fn ask_again(&self) -> Step<()> {
        let store = storage(&self.authority).await?;
        let kept = store.make("aio.runtime.deferred_pick", [self.id().await?]);
        let Some(kept) = kept.await? else {
            return Ok(());
        };
        let pick: Pick = kept.field("pick").await?;
        if pick.contains_key("awaiting_confirm") {
            self.live.set("reask_pick", true).await?;
            self.authority
                .call::<Value>("_schedule", [&self.chat])
                .await?;
        }
        Ok(())
    }

    /// Makes one change, by way of Python because a test of Hermes can replace the function.
    async fn commit(&self, entry: &Value, operation: &str) -> Step<Option<Pick>> {
        let args = (&self.authority, &self.chat, entry, operation);
        self.authority.function(COMMIT, args).await
    }

    async fn tell(&self, id: &Value, frame: Pick) -> Step<()> {
        let named = json!({"event_type": "session.updated"});
        let publish = "event_stream.publish";
        self.live
            .call_named::<Value>(publish, (id, frame), named)
            .await
            .map(drop)
    }

    /// Makes the change of the level. The result is the rest of the kept pick, or `None` when nothing is left or when
    /// the level must wait.
    async fn level(&self, kept: Value, pick: &mut Pick) -> Step<Value> {
        let entry = pick.shift_remove("reasoning").unwrap_or_default();
        let Some(result) = self.commit(&entry, "reasoning").await? else {
            return Ok(Value::Null);
        };
        let id = self.id().await?;
        if result
            .get("status")
            .is_some_and(|status| status == "refused")
        {
            let why = result.get("reason").map_or_else(String::new, text);
            tracing::warn!(
                "Deferred reasoning pick on {} not applied: {why}",
                text(&id)
            );
            self.tell(&id, result).await?;
        }
        let store = storage(&self.authority).await?;
        let mut named = json!({"stored": kept});
        if !pick.contains_key("application_id") {
            let forget = "aio.runtime.forget_deferred_pick";
            store.make_named(forget, [id], named).await?;
            return Ok(Value::Null);
        }
        named["pick"] = pick.clone().into();
        let replace = "aio.runtime.replace_deferred_pick";
        let kept = store.make_named(replace, [id], named).await?;
        Ok(json!(kept))
    }

    /// Makes the kept changes before the next answer starts.
    async fn apply(&self) -> Step<()> {
        let store = storage(&self.authority).await?;
        let id = self.id().await?;
        let find = "aio.runtime.deferred_pick";
        let Some(kept) = store.make(find, [&id]).await? else {
            return Ok(());
        };
        let mut raw: Value = kept.field("stored").await?;
        let mut pick: Pick = kept.field("pick").await?;
        // The level `persistent` needs the new model, so the model comes first.
        let level = pick
            .get("reasoning")
            .map(|level| &level["payload"]["effort"]);
        let is_model_first =
            pick.contains_key("application_id") && level.is_some_and(|level| level == "persistent");
        if pick.contains_key("reasoning") && !is_model_first {
            raw = self.level(raw, &mut pick).await?;
            if raw.is_null() {
                return Ok(());
            }
        }
        if pick.contains_key("awaiting_confirm") {
            if !is_true(&self.live.field("reask_pick").await?) {
                return Ok(());
            }
            pick.shift_remove("awaiting_confirm");
        }
        self.live.set("reask_pick", false).await?;
        let Some(result) = self.commit(&json!(pick), "model").await? else {
            return Ok(());
        };
        let status = result.get("status").and_then(Value::as_str);
        if status == Some("confirmation_required") {
            // A person must say yes first. The pick stays, and all clients of the chat show the question.
            let named = json!({"stored": raw, "confirm": result.get("confirm")});
            let mark = "aio.runtime.mark_deferred_pick_asked";
            store.make_named(mark, [&id], named).await?;
            let (model, provider) = self.now(&store, &id).await?;
            let mut frame = result;
            frame.insert("payload".to_owned(), pick["payload"].clone());
            frame.insert("committed_model".to_owned(), model);
            if is_true(&provider) {
                frame.insert("committed_provider".to_owned(), provider);
            }
            return self.tell(&id, frame).await;
        }
        let is_refused = status == Some("refused");
        if is_model_first && !is_refused {
            let left = store.make(find, [&id]).await?;
            if let Some(left) = left {
                let mut now: Pick = left.field("pick").await?;
                if now.get("reasoning") == pick.get("reasoning") {
                    self.level(left.field("stored").await?, &mut now).await?;
                }
            }
            return Ok(());
        }
        let forget = "aio.runtime.forget_deferred_pick";
        let named = json!({"stored": raw});
        store.make_named(forget, [&id], named).await?;
        if is_refused {
            let why = result.get("reason").map_or_else(String::new, text);
            tracing::warn!("Deferred model pick on {} not applied: {why}", text(&id));
            // The clients already show the new model, so they need the name of the old one.
            let (model, provider) = self.now(&store, &id).await?;
            let mut frame = result;
            frame.insert("target_model".to_owned(), pick["payload"]["model"].clone());
            frame.insert("model".to_owned(), model);
            if is_true(&provider) {
                frame.insert("provider".to_owned(), provider);
            }
            self.tell(&id, frame).await?;
        }
        Ok(())
    }

    /// The model and the provider that the chat has now.
    async fn now(&self, store: &Live<'_>, id: &Value) -> Step<(Value, Value)> {
        let Some(row) = store.make("aio.sessions.get", [id]).await? else {
            return Ok((Value::Null, Value::Null));
        };
        let known: Tuple<(Value, Value)> = read(&row, &["model", "model_config"]).await?;
        let (model, config) = known.items;
        Ok((model, config["provider"].clone()))
    }
}
