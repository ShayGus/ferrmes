//! Saves a change of a chat, and then tells the running chat about it.
//!
//! The database keeps the answer to each request. When a client sends a request a second time, it gets the same
//! answer, and only the part in memory is done again.

use serde_json::{Map, Value, json};

use super::{
    mutate::{METADATA, POLICY, TO_THREAD},
    step::{Step, except, refusal},
};
use crate::gateway::rules::{Answer, Call, Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_mutations:_runtime_owns_authority",
        |call| {
            let authority = Live::argument(&call, "authority");
            has_both_stores(&authority).await
        }
    ),
    function!("gateway.session_onboarding:ending_run_on_delete", |call| {
        let (store, commit) = (Live::argument(&call, "db"), Live::argument(&call, "commit"));
        let handle = Live::optional(&call, "persistence");
        delete_and_end(&store, &call.get::<String>("session_id")?, &commit, handle).await
    }),
    function!(DELETE, |call| {
        let (receipt, commit) = (
            Live::argument(&call, "receipt"),
            Live::argument(&call, "commit"),
        );
        is_gone(&receipt, &call.get::<String>("session_id")?, &commit).await
    }),
    function!("gateway.session_mutations:write_mutation", |call| {
        let work = Write::of(&call, call.get("params")?);
        let servers = Live::optional(&call, "editor_servers");
        let lock = Live::optional(&call, "commit_lock");
        work.run(servers, lock).await
    })
    .in_step(),
    function!(
        "gateway.session_mutations:write_mutation.<locals>.prepare_only",
        |call| {
            let work = Write::of(&call, call.get("params")?);
            let snapshot = work.snapshot(call.get("fields")?).await;
            snapshot.map(Value::Object)
        }
    )
    .in_step(),
    Rule::flow(
        "gateway.session_mutations:write_mutation.<locals>.commit",
        &[],
        |call| {
            Box::pin(async move {
                let work = Write::of(&call, call.get("params")?);
                match work.commit(call.get("fields")?).await {
                    Ok(outcome) => Answer::of(&outcome),
                    Err(error) => Some(Answer::raises(error)),
                }
            })
        },
    ),
    function!("gateway.session_mutations:_project_result", |call| {
        let work = Write::of(&call, call.get("params")?);
        let servers = Live::optional(&call, "editor_servers");
        let (result, is_new) = (call.get("result")?, call.get("applied")?);
        let live = Live::optional(&call, "live");
        let done = work.tell(live, &result, servers, is_new).await;
        done.map(|()| Value::Null)
    })
    .in_step(),
    function!("gateway.session_mutations:_project_committed", |call| {
        let params = Map::from_iter([("operation".to_owned(), call.get("operation")?)]);
        let work = Write::of(&call, params);
        let done = work.publish(&call.get("result")?).await;
        done.map(|()| Value::Null)
    }),
];

const DELETE: &str = "gateway.session_onboarding:ending_run_on_delete.<locals>.delete";

/// Deletes the chat, and ends the setup of Hermes if the person did it in this chat.
async fn delete_and_end(
    store: &Live<'_>,
    chat: &str,
    commit: &Live<'_>,
    handle: Option<Live<'_>>,
) -> Step<Value> {
    let receipt = store.other("builtins:list").part_of("", ()).await?;
    let known = json!({"receipt": receipt, "session_id": chat, "commit": commit});
    let delete = store.callback(DELETE, known, &[]).await?;
    store
        .other("agent.onboarding_record:delete_chat")
        .call_named::<Value>("", (store, chat, delete), json!({"persistence": handle}))
        .await?;
    Ok(json!(receipt.part_of("__getitem__", [0]).await?))
}

async fn is_gone(receipt: &Live<'_>, chat: &str, commit: &Live<'_>) -> Step<bool> {
    let outcome = commit.part_of("", ()).await?;
    receipt.call::<Value>("append", [&outcome]).await?;
    let result: Value = outcome.field("result").await?;
    let gone = result["deleted_ids"].as_array();
    Ok(gone.is_some_and(|gone| gone.iter().any(|id| id == chat)))
}

/// These make the model read the whole chat again.
const FORGETS_CACHE: [&str; 3] = ["model", "reset", "compress"];

/// Whether this program has both the chats and the list of the places where they go on. An end of a chat changes both.
async fn has_both_stores(authority: &Live<'_>) -> Step<bool> {
    let Some(runner) = authority.child("runner").await? else {
        return Ok(false);
    };
    let is_it = async |other: Option<Live<'_>>| -> Step<bool> {
        authority.function("operator:is_", (other, authority)).await
    };
    let Some(all) = runner.child("session_authorities").await? else {
        return is_it(runner.child("session_authority").await?).await;
    };
    let all = authority.made_by("builtins:list", [all]).await?;
    let all = all.ok_or_else(|| refusal("not_found"))?;
    for index in 0..all.length().await? {
        if is_it(all.item(index).await?).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A change that the client may make.
struct Write<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    params: Map<String, Value>,
}

type Fields = Map<String, Value>;

impl<'a> Write<'a> {
    fn of(call: &'a Call, params: Map<String, Value>) -> Self {
        Self {
            authority: Live::argument(call, "authority"),
            chat: Live::argument(call, "ref"),
            params,
        }
    }

    fn operation(&self) -> &str {
        let operation = self.params.get("operation").and_then(Value::as_str);
        operation.unwrap_or_default()
    }

    fn is(&self, operations: &[&str]) -> bool {
        operations.contains(&self.operation())
    }

    async fn id(&self) -> Step<Value> {
        self.chat.field("session_id").await
    }

    async fn store(&self) -> Step<Live<'a>> {
        self.authority.part("persistence").await
    }

    async fn runner(&self) -> Step<Live<'a>> {
        self.authority.part("runner").await
    }

    async fn live(&self) -> Step<Option<Live<'a>>> {
        self.authority
            .make("sessions.get", [self.id().await?])
            .await
    }

    /// What stops the change because of this program, and not because of the chat.
    async fn guard(&self) -> Step<Option<Live<'a>>> {
        if self.is(&METADATA) || self.is(&["import"]) {
            return Ok(None);
        }
        let mut is_stopped = false;
        let runner = self.authority.child("runner").await?;
        if self.is(&["delete"])
            && let Some(runner) = &runner
            && let Some(places) = runner.child("session_store").await?
        {
            is_stopped = places.child("_routing_persistence").await?.is_none()
                || !has_both_stores(&self.authority).await?;
        }
        if self.is(&["rewind", "reset"]) {
            let evict = match &runner {
                Some(runner) => runner.child("_evict_cached_agent").await?,
                None => None,
            };
            let can_evict: bool = self
                .authority
                .function("builtins:callable", [evict])
                .await?;
            is_stopped = is_stopped || !can_evict;
        }
        if !is_stopped {
            return Ok(None);
        }
        let refusal = "persistence.authority.admissions:GateRefusal";
        let refusal = self
            .authority
            .made_by(refusal, ["runtime_coordination_required"]);
        refusal.await
    }

    /// What the database needs for each step of the change.
    async fn fields(&self, principal: Value) -> Step<Fields> {
        let get = |name| self.params.get(name).cloned().unwrap_or_default();
        let command = self
            .authority
            .made_by(
                "persistence.authority.runtime:parse_mutation",
                (self.operation(), get("payload")),
            )
            .await?;
        Ok(Map::from_iter(
            [
                ("principal_id", principal),
                ("session_id", self.id().await?),
                ("request_id", get("request_id")),
                ("expected_revision", get("expected_revision")),
                ("expected_generation", get("expected_generation")),
                ("command", json!(command)),
            ]
            .map(|(name, value)| (name.to_owned(), value)),
        ))
    }

    /// The state of the chat before the change, under `snapshot`. An old request gives its old answer.
    async fn snapshot(&self, mut fields: Fields) -> Step<Fields> {
        let store = self.store().await?;
        fields.insert("live_guard".to_owned(), json!(self.guard().await?));
        let prepare = store.part("runtime.prepare_mutation").await?;
        let epoch: Value = self.authority.field("epoch").await?;
        let snapshot = store
            .other(TO_THREAD)
            .make_named("", (prepare, epoch), fields.into())
            .await?
            .ok_or_else(|| refusal("storage_unavailable"))?;
        let outcome = store.other("persistence.authority.runtime:MutationOutcome");
        if store
            .function("builtins:isinstance", (&snapshot, outcome))
            .await?
        {
            return snapshot.field("result").await;
        }
        let state = json!({"snapshot": {
            "receipt": snapshot.field::<Value>("receipt").await?,
            "target": snapshot.field::<Value>("target").await?,
            "target_revision": snapshot.field::<Value>("target_revision").await?,
        }});
        serde_json::from_value(state).map_err(|_| refusal("storage_unavailable"))
    }

    /// The new rules of the chat, or its summary.
    async fn prepare(
        &self,
        live: Option<&Live<'a>>,
        servers: Option<&Live<'a>>,
        snapshot: Fields,
    ) -> Step<Fields> {
        let args = (&self.authority, live, &self.params["payload"], snapshot);
        let of = |name| self.authority.other(name);
        let prepare = match self.operation() {
            "model" => of("gateway.session_mutation_model:prepare_model"),
            "compress" => of("gateway.session_mutation_compress:prepare_compress"),
            "editor_mcp" => {
                let servers = json!({"servers": servers});
                let prepare = of("gateway.session_local_mcp:prepare_editor_mcp");
                return prepare.call_named("", args, servers).await;
            }
            operation => {
                let all = of("gateway.session_mutation_policy:PREPARE");
                all.part_of("__getitem__", [operation]).await?
            }
        };
        prepare.call("", args).await
    }

    /// All steps of the change. `lock` is for the last one.
    async fn run(&self, servers: Option<Live<'a>>, lock: Option<Live<'a>>) -> Step<Value> {
        let operation = self.operation();
        let live = self.live().await?;
        let authority = &self.authority;
        let principal: Value = authority.given("principal_id").field("").await?;
        let fields = self.fields(principal).await?;
        let mut servers = servers;
        let mut prepared: Option<Fields> = None;
        if operation == "branch" {
            // The new chat gets its own tool servers. They start only when the database allows the change.
            let ask = authority
                .callback(
                    "gateway.session_mutations:write_mutation.<locals>.prepare_only",
                    json!({
                        "authority": authority, "ref": self.chat, "params": self.params,
                        "fields": fields,
                    }),
                    &[],
                )
                .await?;
            let ready = authority
                .made_by(
                    "gateway.session_local_mcp:prepare_branch_editor",
                    (authority, &self.chat, &servers, ask),
                )
                .await?
                .ok_or_else(|| refusal("invalid_params"))?;
            prepared = ready.value(0).await?;
            servers = ready.item(1).await?;
        }
        if self.is(&POLICY) || operation == "compress" {
            let mut state = self.snapshot(fields.clone()).await?;
            if state.contains_key("snapshot") {
                state = self.prepare(live.as_ref(), servers.as_ref(), state).await?;
                let status = state.get("status").and_then(Value::as_str);
                let is_only_a_report = ["preview", "noop", "confirmation_required"];
                if status.is_some_and(|status| is_only_a_report.contains(&status)) {
                    let mut report = Map::new();
                    report.insert("session_id".to_owned(), self.id().await?);
                    report.insert("operation".to_owned(), operation.into());
                    report.extend(state);
                    return Ok(report.into());
                }
            }
            prepared = Some(state);
        }
        let work = self.save(live, servers, prepared, fields);
        let result = match lock {
            Some(lock) => lock.hold("", work).await?,
            None => work.await?,
        };
        if operation == "delete" {
            // The files that no other chat uses. This reads all messages, so it comes last.
            let store = self.store().await?;
            let collect = authority.other("session_retention:collect_retired_media");
            let home = store.child("scope.profile_dir").await?;
            authority
                .function::<Value>(TO_THREAD, (collect, &store, home))
                .await?;
        }
        Ok(result)
    }

    /// Saves the change and tells the running chat.
    async fn save(
        &self,
        live: Option<Live<'a>>,
        servers: Option<Live<'a>>,
        prepared: Option<Fields>,
        fields: Fields,
    ) -> Step<Value> {
        let has_snapshot = |state: &Fields| state.contains_key("snapshot");
        let (result, is_new) = match &prepared {
            // An old request: its answer is in the database. The first try can have ended before the running chat
            // knew of the change, so that part comes again.
            Some(old) if !has_snapshot(old) => (old.clone().into(), false),
            _ => self.save_new(prepared.as_ref(), fields).await?,
        };
        let told = self
            .authority
            .other("gateway.session_mutations:_project_result")
            .call_named::<Value>(
                "",
                (
                    &self.authority,
                    &self.chat,
                    live,
                    &self.params,
                    &result,
                    servers,
                ),
                json!({"applied": is_new}),
            )
            .await;
        // The change is saved. So the hook runs also when the running chat did not hear of it.
        if self.operation() == "compress"
            && is_new
            && let Some(prepared) = &prepared
            && prepared.get("post_compaction").is_some_and(is_true)
        {
            let hook = "gateway.session_mutation_compress:fire_post_compaction_hook";
            self.authority
                .function::<Value>(hook, (&self.authority, prepared, &result))
                .await?;
        }
        told?;
        Ok(result)
    }

    /// Saves a request that is not in the database yet. The answer also says if it was there after all.
    async fn save_new(&self, prepared: Option<&Fields>, fields: Fields) -> Step<(Value, bool)> {
        let Self {
            authority,
            chat,
            params,
        } = self;
        let store = self.store().await?;
        let mut fields = fields;
        fields.insert("live_guard".to_owned(), json!(self.guard().await?));
        fields.insert("history".to_owned(), json!(authority.given("history")));
        let ready = match prepared {
            Some(prepared) => {
                let mut values = prepared.clone();
                let snapshot = values.shift_remove("snapshot").unwrap_or_default();
                let snapshot = authority
                    .other("persistence.authority.runtime:LocalSnapshot")
                    .make_named("", (), snapshot)
                    .await?;
                let ready = "persistence.authority.runtime:PreparedMutation";
                authority.made_by(ready, (snapshot, values)).await?
            }
            None => None,
        };
        fields.insert("prepared".to_owned(), json!(ready));
        let known =
            json!({"authority": authority, "ref": chat, "params": params, "fields": fields});
        let commit = "gateway.session_mutations:write_mutation.<locals>.commit";
        let mut commit = authority.callback(commit, known, &[]).await?;
        if self.is(&["delete"]) {
            let ends = authority.other("gateway.session_onboarding:ending_run_on_delete");
            commit = authority
                .other("functools:partial")
                .make_named(
                    "",
                    (ends, &store, self.id().await?, commit),
                    json!({"persistence": store}),
                )
                .await?;
        }
        let work = authority.made_by(TO_THREAD, [commit]);
        let outcome = if self.is(&["branch"]) {
            let secrets = authority.other("gateway.session_policy:protect_branch_secrets");
            secrets
                .within("", (authority, self.id().await?), work)
                .await
        } else {
            work.await
        };
        let outcome = async {
            let outcome = outcome?.ok_or_else(|| refusal("storage_unavailable"))?;
            let is_old: bool = outcome.field("replayed").await?;
            Ok((outcome.field::<Value>("result").await?, !is_old))
        };
        let outcome: Step<(Value, bool)> = outcome.await;
        if self.is(&["compress"]) {
            // The program that made the summary ends before the agent of the chat does.
            let result = outcome.as_ref().ok();
            let result = result.and_then(|(result, is_new)| is_new.then_some(result));
            let finish = "gateway.session_mutation_compress:finish_compress_engine";
            authority
                .function::<Value>(finish, (authority, prepared, result))
                .await?;
        }
        outcome
    }

    /// The commit, away from the event loop: a large database or another writer can hold it up.
    async fn commit(&self, mut fields: Fields) -> Step<Live<'a>> {
        let authority = &self.authority;
        let store = self.store().await?;
        let media = if self.is(&["delete"]) {
            let folder = "gateway.session_ingress_media:native_inputs_root";
            let folder = authority.made_by(folder, ()).await?;
            authority.function("builtins:str", [folder]).await?
        } else {
            Value::Null
        };
        fields.insert("media_root".to_owned(), media);
        let rule = "gateway.session_persistence:owner_rule";
        let rule = authority.made_by(rule, ()).await?;
        fields.insert("owner".to_owned(), json!(rule));
        let epoch: Value = authority.field("epoch").await?;
        let outcome = store
            .make_named("runtime.mutate", [epoch], fields.into())
            .await?
            .ok_or_else(|| refusal("storage_unavailable"))?;
        if let Some(gone) = outcome.child("gone").await? {
            let ids = gone.child("session_ids").await?;
            let reason: Value = gone.field("reason").await?;
            authority
                .other("session_retention:emit_session_deleted")
                .call_named::<Value>(
                    "",
                    (store.child("scope.profile_dir").await?, ids),
                    json!({"reason": reason, "primary": self.id().await?}),
                )
                .await?;
        }
        Ok(outcome)
    }

    /// Brings the running chat to the saved state. It can run twice for the same change, but the event for the
    /// clients comes once.
    async fn tell(
        &self,
        live: Option<Live<'a>>,
        result: &Value,
        servers: Option<Live<'a>>,
        is_new: bool,
    ) -> Step<()> {
        let authority = &self.authority;
        let operation = self.operation();
        let id = self.id().await?;
        let row = self.store().await?.make("sessions.get", [&id]).await?;
        // A later change can be there already. Then this one must not go over it.
        let is_newest = match row {
            Some(row) => {
                let expected = self.params.get("expected_generation");
                let expected = result.get("execution_generation").or(expected);
                let generation: Value = row.field("runtime_generation").await?;
                expected.unwrap_or(&Value::Null) == &generation
            }
            None => false,
        };
        if operation == "compress" && is_new && is_newest && live.is_some() {
            // The agent that ends below holds the count.
            let note = "gateway.session_usage:note_compression";
            authority
                .function::<Value>(note, (authority, &self.chat, &live))
                .await?;
        } else if operation == "reset"
            && is_new
            && let Some(live) = &live
        {
            live.set("compression_count", 0).await?;
        }
        if let Some(servers) = &servers
            && (operation == "branch" || is_newest)
        {
            // Before the new rules, so that no turn has the rules without the servers.
            let target = result.get("branched_session_id").unwrap_or(&id);
            let install = "gateway.session_local_mcp:install_editor_mcp";
            authority
                .function::<Value>(install, (authority, target, servers))
                .await?;
            if operation == "editor_mcp" && !is_true(&servers.field("").await?) {
                let retire = authority.other("gateway.session_local_mcp:retire_editor_mcp");
                authority
                    .function::<Value>(TO_THREAD, (retire, authority, &id))
                    .await?;
            }
        }
        let needs_newest = self.is(&POLICY) || self.is(&["reset", "compress", "rewind"]);
        if !needs_newest || is_newest {
            if operation == "workspace" {
                self.leave_terminal(&id).await?;
            }
            self.publish(result).await?;
        }
        let Some(live) = live else {
            return Ok(());
        };
        if operation == "rewind" && is_newest {
            let route: Value = live.field("route").await?;
            let runner = self.runner().await?;
            runner.call::<Value>("_evict_cached_agent", [route]).await?;
        }
        if is_new {
            live.call_named::<Value>(
                "event_stream.publish",
                (&id, result),
                json!({"event_type": "session.updated"}),
            )
            .await?;
            let announce = "gateway.session_local_mcp:announce_tools_changed";
            authority
                .function::<Value>(announce, (live, id, result))
                .await?;
        }
        Ok(())
    }

    /// Ends the terminal of the old folder, so that the next command starts in the new one.
    async fn leave_terminal(&self, id: &Value) -> Step<()> {
        let authority = &self.authority;
        let drop = authority.other("gateway.session_policy_refresh:drop_session_terminal");
        let left = authority.function::<Value>(TO_THREAD, (drop, authority, &self.chat));
        if let Err(error) = except(left.await)? {
            let id = super::loose::text(id);
            tracing::warn!(%error, "Session {id} moved without dropping its terminal environment");
        }
        Ok(())
    }

    /// The part of [`Self::tell`] that gives the chat its new rules, its new entry or its end.
    async fn publish(&self, result: &Value) -> Step<()> {
        let authority = &self.authority;
        let operation = self.operation();
        let id = self.id().await?;
        if self.is(&POLICY) {
            // The rule for edits is read at each edit, so the agent stays.
            authority
                .other("gateway.session_local:publish_local_policy")
                .call_named::<Value>(
                    "",
                    (authority, &id),
                    json!({"evict": operation != "edit_policy"}),
                )
                .await?;
            // The queue can have stopped while the old rules were in memory and the new ones in the database.
            authority.call::<Value>("_schedule", [&self.chat]).await?;
        }
        if operation == "reasoning" || (operation == "model" && result.get("effort").is_some()) {
            // The new level wins over an older `/reasoning`, also over one that still waits.
            let live = authority.part_of("sessions.__getitem__", [&id]).await?;
            let route: Value = live.field("route").await?;
            let runner = self.runner().await?;
            runner
                .call::<Value>("_set_session_reasoning_override", (route, Value::Null))
                .await?;
            live.set("pending_reasoning", Value::Null).await?;
        }
        if operation == "workspace" {
            let live = authority.part_of("sessions.__getitem__", [&id]).await?;
            live.set("pending_workspace", Value::Null).await?;
        }
        if self.is(&["model", "reasoning", "workspace", "edit_policy"]) {
            let show = "gateway.session_local:publish_local_session_info";
            authority
                .function::<Value>(show, (authority, &self.chat))
                .await?;
        }
        let restore = authority.other("gateway.session_local_recovery:restore_local_session");
        if operation == "branch" {
            let new = result.get("branched_session_id");
            restore.call::<Value>("", (authority, new)).await?;
        }
        if self.is(&["reset", "compress"]) {
            restore.call::<Value>("", (authority, &id)).await?;
            self.renew(&id, result).await?;
        }
        if operation == "delete" {
            // By way of Python, because the tests of Hermes replace the function.
            authority
                .other("gateway.session_mutations:retire_live_sessions")
                .call_named::<Value>(
                    "",
                    (authority, result.get("deleted_ids")),
                    json!({"require_fence": true}),
                )
                .await?;
        }
        if self.is(&FORGETS_CACHE)
            && let Some(live) = self.live().await?
        {
            let cold = "gateway.session_usage:publish_cold_cache";
            authority.function::<Value>(cold, (live, id)).await?;
        }
        Ok(())
    }

    /// After a new start or a summary, the chat gets a new agent and its new entry in the list of the places.
    async fn renew(&self, id: &Value, result: &Value) -> Step<()> {
        let authority = &self.authority;
        let runner = self.runner().await?;
        let live = authority.part_of("sessions.__getitem__", [id]).await?;
        let route: Value = live.field("route").await?;
        let store = self.store().await?;
        if self.is(&["reset"]) {
            // A summary that is ready must not come into the new chat. An agent that is gone saved it under the old
            // name of the chat.
            let agent = "gateway.run:_cached_agent_for_hygiene";
            let agent = authority.made_by(agent, (&runner, &route)).await?;
            let forget = "agent.prepared_compaction:forget_for_agent";
            authority.function::<Value>(forget, [agent]).await?;
            let old = result.get("previous_target_session_id");
            let old = old.unwrap_or(&Value::Null);
            let ids = if old == id { vec![id] } else { vec![old, id] };
            for id in ids {
                let forget = "agent.prepared_compaction:forget_saved";
                authority.function::<Value>(forget, (&store, id)).await?;
            }
        }
        // The chat ends here for the parts that keep a memory, so they hear of it first.
        let at_end = runner.child("_evict_cached_agent_at_boundary").await?;
        let evict = match at_end {
            Some(evict) => evict,
            None => runner.part("_evict_cached_agent").await?,
        };
        evict.call::<Value>("", [route]).await?;
        let receipt = store.part_of("bindings.receipt", [id]).await?;
        let entry = authority
            .other("gateway.session:SessionEntry")
            .part_of("from_dict", [receipt.child("entry").await?])
            .await?;
        entry.set("origin", live.child("source").await?).await?;
        runner
            .call::<Value>("session_store.publish_external_route", [entry])
            .await
            .map(drop)
    }
}
