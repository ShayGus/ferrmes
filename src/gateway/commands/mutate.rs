//! The changes that a client makes to a chat: a new name, another model, an end. First comes the question who may do
//! it, and then the order of the work. `write.rs` saves the change.

use serde_json::{Map, Value, json};

use super::{
    loose::Items,
    picker::{has, is_history, is_native},
    step::{Step, is_a, reason, refusal},
};
use crate::gateway::rules::{
    Answer, Call, HermesError, Rule,
    live::Live,
    values::{Tuple, is_true, to_text},
};

pub(super) const RULES: &[Rule] = &[
    Rule::flow("gateway.session_mutations:_authorize_import", &[], |call| {
        Box::pin(async move {
            let ids = Change::of(&call)?.authorize_import().await;
            Some(Answer::result(ids.map(|items| json!(Tuple { items }))))
        })
    }),
    Rule::flow(
        "gateway.session_mutations:_authorize_control",
        &[],
        |call| {
            Box::pin(async move {
                let change = Change::of(&call)?;
                let owner = Live::optional(&call, "owner");
                Some(Answer::result(change.authorize_control(owner).await))
            })
        },
    ),
    Rule::flow("gateway.session_mutations:_owner_ref", &[], |call| {
        Box::pin(async move {
            Some(Answer::result(
                Change::of(&call)?.owner().await.map(|owner| json!(owner)),
            ))
        })
    }),
    Rule::flow("gateway.session_mutations:mutate_session", &[], |call| {
        Box::pin(async move { Some(Answer::result(Change::of(&call)?.start().await)) })
    })
    .in_step(),
    Rule::flow(
        "gateway.session_mutations:_owned_mutation_and_rehome",
        &[],
        |call| Box::pin(async move { Some(Answer::result(Change::of(&call)?.run().await)) }),
    )
    .in_step(),
    Rule::flow("gateway.session_mutations:_mutate_session", &[], |call| {
        Box::pin(async move {
            let change = Change::of(&call)?;
            let lock = Live::optional(&call, "commit_lock");
            let owner = Live::optional(&call, "owner");
            Some(Answer::result(change.make(lock, owner).await))
        })
    })
    .in_step(),
];

/// These change only what a list shows.
pub(super) const METADATA: [&str; 3] = ["rename", "archive", "sidebar"];
/// These change the rules of the next turn. They are prepared first, and then saved.
pub(super) const POLICY: [&str; 5] = [
    "model",
    "reasoning",
    "workspace",
    "editor_mcp",
    "edit_policy",
];
/// These work for a chat of an app too.
const PICKS: [&str; 2] = ["model", "reasoning"];
const FIELDS: [&str; 5] = [
    "session_id",
    "request_id",
    "expected_revision",
    "operation",
    "payload",
];
/// The name that the timed jobs have as an owner.
const TIMED_JOBS: &str = "cron-owner";

/// A change of a chat that a client wants.
pub(super) struct Change<'a> {
    pub(super) authority: Live<'a>,
    actor: Live<'a>,
    /// The chat that the client named.
    chat: Live<'a>,
    params: Map<String, Value>,
}

impl<'a> Change<'a> {
    fn of(call: &'a Call) -> Option<Self> {
        Some(Self {
            authority: Live::argument(call, "authority"),
            actor: Live::argument(call, "actor"),
            chat: Live::argument(call, "ref"),
            params: call.get("params")?,
        })
    }

    fn operation(&self) -> &str {
        let operation = self.params.get("operation").and_then(Value::as_str);
        operation.unwrap_or_default()
    }

    /// The chat and the client belong to this gateway, and the client has the right.
    async fn check(&self, right: &str) -> Step<()> {
        let profile: Value = self.authority.field("profile_id").await?;
        for of in [&self.actor, &self.chat] {
            if of.field::<Value>("profile_id").await? != profile {
                return Err(refusal("profile_mismatch"));
            }
        }
        if has(&self.actor, right).await? {
            Ok(())
        } else {
            Err(refusal("permission_denied"))
        }
    }

    /// Whether this client sent the same request before. Then it gets the same answer again.
    async fn has_receipt(&self, store: &Live<'_>, chat: &Live<'_>) -> Step<bool> {
        let subject: Value = self.actor.field("subject").await?;
        let id: Value = chat.field("session_id").await?;
        let request = self.param("request_id")?;
        let receipt: Value = store
            .call("runtime.has_mutation_receipt", (subject, id, request))
            .await?;
        Ok(is_true(&receipt))
    }

    fn param(&self, name: &str) -> Step<&Value> {
        let missing = || HermesError::new("builtins:KeyError", name);
        self.params.get(name).ok_or_else(missing)
    }

    /// The names of the chats that an import brings.
    async fn authorize_import(&self) -> Step<Vec<Value>> {
        self.check("session:create").await?;
        let payload = self.param("payload")?;
        self.authority
            .function::<Value>(
                "persistence.authority.runtime:parse_mutation",
                ("import", payload),
            )
            .await?;
        let read = self
            .authority
            .made_by(
                "session_rules.imports:validate_import_payload",
                [&payload["sessions"]],
            )
            .await?
            .ok_or_else(|| refusal("invalid_params"))?;
        if is_true(&read.value(1).await?) {
            return Err(refusal("invalid_params"));
        }
        let chats: Items<Value> = read.value(0).await?;
        let id = |chat: Value| chat["session"]["id"].clone();
        Ok(chats.into_vec().into_iter().map(id).collect())
    }

    /// Checks that the client may change the chat. The answer is `true` when the chat is an old one that the change
    /// must take over first. `owner` is the answer of [`Self::owner`] when the caller has it.
    async fn authorize_control(&self, owner: Option<Live<'a>>) -> Step<bool> {
        self.check("session:control").await?;
        let store = self.authority.part("persistence").await?;
        // The answer to an earlier request is only for the client that sent it. The change checks the rest again.
        if self.has_receipt(&store, &self.chat).await? {
            return Ok(false);
        }
        let chat = match owner {
            Some(owner) => owner,
            None => self.owner().await?,
        };
        let id: Value = chat.field("session_id").await?;
        let is_running: bool = self.authority.call("sessions.__contains__", [&id]).await?;
        if !is_running && self.takes_old_chat(&store, &id).await? {
            return Ok(true);
        }
        let operation = self.operation();
        // A chat that is only open for reading can still go away, to the archive or to another place in the list.
        let is_for_old = ["delete", "archive", "sidebar"].contains(&operation);
        if is_for_old {
            // This opens a chat that is not open yet, and the checks below see what it is.
            self.authorize(&chat, "session:read").await?;
        }
        if operation == "delete" {
            let check = "gateway.session_history_mount:require_history_leaf";
            self.authority
                .function::<Value>(check, (&self.authority, &id))
                .await?;
        }
        if is_for_old {
            let live = self.authority.make("sessions.__getitem__", [&id]).await?;
            if let Some(live) = live
                && is_history(&live).await?
            {
                return Ok(false);
            }
        }
        self.authorize(&chat, "session:control").await?;
        Ok(false)
    }

    async fn authorize(&self, chat: &Live<'_>, right: &str) -> Step<()> {
        self.authority
            .call::<Value>("authorize", (&self.actor, chat, right))
            .await
            .map(drop)
    }

    /// Whether the chat is an old one that this client may take over. To know its name is not enough.
    async fn takes_old_chat(&self, store: &Live<'_>, id: &Value) -> Step<bool> {
        let rule = self
            .authority
            .made_by("gateway.session_persistence:owner_rule", ())
            .await?;
        let names = json!({
            "session_id": id,
            "profile_id": self.actor.field::<Value>("profile_id").await?,
            "subject": self.actor.field::<Value>("subject").await?,
            "may_create": has(&self.actor, "session:create").await?,
            "native_transport": is_native(&self.authority, &self.actor).await?,
            "owner": rule,
        });
        let answer: Step<Value> = store
            .call_named("bindings.authorize_history", (), names)
            .await;
        let error = match answer {
            Ok(answer) => return Ok(is_true(&answer)),
            Err(error) => error,
        };
        // The chat of a timed job has no person as its owner. The operator can still remove it, because that takes
        // nothing over.
        if reason(&error) != Some("permission_denied")
            || !["delete", "archive", "sidebar"].contains(&self.operation())
            || !has(&self.actor, "session:operator").await?
        {
            return Err(error);
        }
        let Some(chat) = store.make("sessions.get", [id]).await? else {
            return Err(error);
        };
        let user: Option<String> = chat.field("user_id").await?;
        let is_of_a_job = chat.field::<Value>("source").await? == "cron"
            && ["", TIMED_JOBS].contains(&user.as_deref().unwrap_or_default());
        if is_of_a_job { Ok(false) } else { Err(error) }
    }

    /// The chat that must allow the change.
    ///
    /// A long chat has more than one part, and a client can name a later one. A new name, the archive and an end are
    /// allowed by the first part, but they are saved in the part that the client named. The other changes stay with
    /// the named part, because the queue of the chat goes by it. For a chat of an app, the model and `/compress` go
    /// to the first part too, because the app works there.
    async fn owner(&self) -> Step<Live<'a>> {
        let operation = self.operation();
        let first_part = async || {
            let first = "gateway.session_route_recovery:messaging_owner_ref";
            let first = self.authority.made_by(first, (&self.authority, &self.chat));
            first.await?.ok_or_else(|| refusal("not_found"))
        };
        if PICKS.contains(&operation) || operation == "compress" {
            return first_part().await;
        }
        if !METADATA.contains(&operation) && operation != "delete" {
            return Ok(self.chat.clone());
        }
        let id: Value = self.chat.field("session_id").await?;
        let owner: Value = self
            .authority
            .call("persistence.bindings.lineage_owner", [&id])
            .await?;
        if owner != id {
            let profile: Value = self.chat.field("profile_id").await?;
            let chat = "gateway.session_contract:SessionRef";
            let chat = self.authority.made_by(chat, (profile, owner)).await?;
            return chat.ok_or_else(|| refusal("not_found"));
        }
        if operation == "delete" {
            return first_part().await;
        }
        Ok(self.chat.clone())
    }

    /// Makes the change. It goes on when the client goes away, and the end of the gateway waits for it.
    async fn start(&self) -> Step<Value> {
        let Self {
            authority,
            actor,
            chat,
            params,
        } = self;
        authority
            .call::<Value>("_require_admission_open", ())
            .await?;
        let work = authority
            .other("gateway.session_mutations:_owned_mutation_and_rehome")
            .later("", (authority, actor, chat, params))
            .await?;
        let task = authority
            .other("gateway.session_runtime_workers:track_mutation")
            .later("", (authority, work))
            .await?;
        authority.function("asyncio:shield", [task]).await
    }

    async fn live(&self, chat: &Live<'_>) -> Step<Option<Live<'a>>> {
        let id: Value = chat.field("session_id").await?;
        self.authority.make("sessions.get", [id]).await
    }

    /// The change in its order with the other work of the chat. A chat that goes to a project gets the folder of the
    /// project too, when its own is gone.
    async fn run(&self) -> Step<Value> {
        let payload = self.params.get("payload");
        let goes_to_project = self.operation() == "sidebar"
            && payload.is_some_and(|payload| payload.get("project_membership").is_some());
        if !goes_to_project {
            return self.run_alone().await;
        }
        let owner = self.owner().await?;
        let Some(live) = self.live(&owner).await? else {
            let result = self.run_alone().await?;
            // The change can have opened the chat.
            let folder = self.follow_project(&owner, &result);
            let moved = match self.live(&owner).await? {
                Some(live) => {
                    let moved = live.hold("mutation_lock", folder).await?;
                    if moved.is_some() {
                        self.schedule(&owner).await?;
                    }
                    moved
                }
                None => folder.await?,
            };
            return Ok(moved.unwrap_or(result));
        };
        let work = async {
            let result = self.make(None, Some(owner.clone())).await?;
            let moved = self.follow_project(&owner, &result).await?;
            Ok((result, moved))
        };
        let (result, moved) = live.hold("mutation_lock", work).await?;
        if moved.is_some() {
            self.schedule(&owner).await?;
        }
        Ok(moved.unwrap_or(result))
    }

    /// The chat goes on with the messages that wait, now under its new rules.
    async fn schedule(&self, chat: &Live<'_>) -> Step<()> {
        let done: Step<Value> = self.authority.call("_schedule", [chat]).await;
        done.map(drop)
    }

    /// Moves a chat without a folder into the folder of its project. Without a folder, the chat refuses each message.
    ///
    /// The project is the one that the database has now. The request can be an old one that comes a second time. The
    /// answer is the new state of the chat, or `None` when it did not move.
    async fn follow_project(&self, owner: &Live<'a>, result: &Value) -> Step<Option<Value>> {
        let authority = &self.authority;
        let store = authority.part("persistence").await?;
        let id: Value = owner.field("session_id").await?;
        let read = store.part("sessions.get").await?;
        let row = authority.made_by(TO_THREAD, (&read, &id)).await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let project = row.known_field::<Value>("project_id").await?;
        let Some(project) = project.filter(is_true) else {
            return Ok(None);
        };
        let receipt = store.part("bindings.receipt").await?;
        let receipt = match authority.made_by(TO_THREAD, (receipt, &id)).await {
            Ok(receipt) => receipt.ok_or_else(|| refusal("not_found"))?,
            // The chat of an app has no folder.
            Err(error) if reason(&error).is_some() => return Ok(None),
            Err(error) => return Err(error),
        };
        let policy = receipt.child("policy").await?;
        let policy = authority
            .made_by("gateway.session_policy:restore_policy", [policy])
            .await?;
        let has_folder: Value = authority
            .function("gateway.session_policy:workspace_ready", [policy])
            .await?;
        if is_true(&has_folder) {
            return Ok(None);
        }
        let find = authority.other("hermes_cli.projects_db:active_project_primary_path");
        let home = store.child("scope.profile_dir").await?;
        let folder: Value = authority.function(TO_THREAD, (find, home, project)).await?;
        if folder.is_null() {
            return Ok(None);
        }
        let revision: Value = row.field("runtime_revision").await?;
        let request = [self.param("request_id")?, &revision].map(to_text);
        let request = request.map(Option::unwrap_or_default).join(":workspace:");
        let params = json!({
            "session_id": id, "request_id": request, "expected_revision": revision,
            "expected_generation": row.field::<Value>("runtime_generation").await?,
            "operation": "workspace", "payload": {"cwd": folder},
        });
        let Value::Object(params) = params else {
            return Ok(None);
        };
        let change = Self {
            authority: authority.clone(),
            actor: self.actor.clone(),
            chat: owner.clone(),
            params,
        };
        if let Err(error) = Box::pin(change.make(None, Some(change.chat.clone()))).await {
            if !is_refused(authority, &error).await? {
                return Err(error);
            }
            let why = reason(&error).map_or_else(|| error.text(), str::to_owned);
            let names = [&id, &change.params["payload"]["cwd"]].map(super::loose::text);
            tracing::warn!(
                "Moving session {} into project folder {} refused: {why}",
                names[0],
                names[1],
            );
            return Ok(None);
        }
        // The next change of the client names this revision.
        let id: Value = self.chat.field("session_id").await?;
        let now = authority.made_by(TO_THREAD, (read, id)).await?;
        let (Some(now), Value::Object(result)) = (now, result) else {
            return Ok(None);
        };
        let mut result = result.clone();
        result.insert("revision".to_owned(), now.field("runtime_revision").await?);
        let generation = now.field("runtime_generation").await?;
        result.insert("execution_generation".to_owned(), generation);
        Ok(Some(result.into()))
    }

    /// The change without anything else that works on the same chat.
    async fn run_alone(&self) -> Step<Value> {
        let operation = self.operation();
        let is_policy = POLICY.contains(&operation);
        let is_open = self.live(&self.chat).await?.is_some();
        if (is_policy || ["compress", "reset", "rewind"].contains(&operation))
            && !is_open
            && self.params.contains_key("request_id")
        {
            self.authorize_control(None).await?;
        }
        let owner = self.owner().await?;
        let Some(live) = self.live(&owner).await? else {
            return self.make(None, Some(owner)).await;
        };
        let result = if operation == "compress" {
            // The summary takes long, and new messages can come in the meantime. So only the last step has the lock.
            let lock = live.child("mutation_lock").await?;
            let work = self.make(lock, Some(owner));
            live.hold("claim_gate", work).await?
        } else {
            let work = async {
                let error = match self.make(None, Some(owner)).await {
                    Ok(result) => return Ok(result),
                    Err(error) => error,
                };
                let is_busy = reason(&error).unwrap_or("session_busy") == "session_busy";
                if !PICKS.contains(&operation)
                    || !is_busy
                    || !is_refused(&self.authority, &error).await?
                {
                    return Err(error);
                }
                // The turn that runs keeps its model. The next one gets the new one.
                let Self {
                    authority,
                    actor,
                    chat,
                    params,
                } = self;
                let wait = authority.other("gateway.session_deferred_pick:defer_pick");
                authority
                    .function(TO_THREAD, (wait, authority, actor, chat, params))
                    .await
            };
            live.hold("mutation_lock", work).await?
        };
        let has_new_rules = is_policy || ["compress", "reset"].contains(&operation);
        if has_new_rules
            && !is_pick_of_app(&live, operation).await?
            && !is_compress_of_app(&live, operation).await?
        {
            self.schedule(&self.chat).await?;
        }
        Ok(result)
    }

    /// Checks the request and makes the change. `lock` is for the last step, and `owner` is the answer of
    /// [`Self::owner`].
    async fn make(&self, lock: Option<Live<'a>>, owner: Option<Live<'a>>) -> Step<Value> {
        let Self {
            authority,
            actor,
            chat,
            params,
        } = self;
        let id: Value = chat.field("session_id").await?;
        let has_only_known = params
            .keys()
            .all(|name| FIELDS.contains(&name.as_str()) || name == "expected_generation");
        if !has_only_known
            || !FIELDS.iter().all(|name| params.contains_key(*name))
            || params["session_id"] != id
        {
            return Err(refusal("invalid_params"));
        }
        let operation = params["operation"].as_str();
        let generation = params.get("expected_generation");
        let has_generation = generation.is_some_and(|generation| !generation.is_null());
        let Some(operation) = operation.filter(|name| has_generation || !POLICY.contains(name))
        else {
            return Err(refusal("invalid_params"));
        };
        // The secrets of a tool server stay in memory, and the database gets only a check sum.
        let split = authority
            .made_by(
                "gateway.session_local_mcp:private_mutation_payload",
                (operation, &params["payload"]),
            )
            .await?
            .ok_or_else(|| refusal("invalid_params"))?;
        let servers = split.item(1).await?;
        let mut params = params.clone();
        params.insert("payload".to_owned(), split.value(0).await?);
        let change = Self {
            authority: authority.clone(),
            actor: actor.clone(),
            chat: chat.clone(),
            params,
        };
        let (mut takes_over, mut imported) = (false, Vec::new());
        if operation == "import" {
            imported = change.authorize_import().await?;
        } else {
            takes_over = change.authorize_control(owner.clone()).await?;
        }
        if operation == "branch" && !has(actor, "session:create").await? {
            return Err(refusal("permission_denied"));
        }
        if operation == "sidebar" {
            change.check_project().await?;
        }
        authority
            .call::<Value>("_require_admission_open", ())
            .await?;
        let owner = owner.unwrap_or_else(|| chat.clone());
        let live = change.live(&owner).await?;
        let subject: Value = actor.field("subject").await?;
        if let Some(live) = &live {
            let place = (authority, chat, owner, live, &change.params);
            if is_pick_of_app(live, operation).await? {
                // The app has its own list of models and does not use the rules of the chat.
                return authority
                    .other("gateway.session_messaging_picks:apply_chat_pick")
                    .call_named("", place, json!({"principal_id": subject}))
                    .await;
            }
            if is_compress_of_app(live, operation).await? {
                return authority
                    .other("gateway.session_messaging_compress:apply_chat_compress")
                    .call_named(
                        "",
                        place,
                        json!({"principal_id": subject, "commit_lock": lock}),
                    )
                    .await;
            }
        }
        let history = if takes_over || operation == "import" {
            change.history(&subject, imported).await?
        } else {
            None
        };
        // By way of Python, because the tests of Hermes replace the function.
        authority
            .other("gateway.session_mutations:write_mutation")
            .call_named(
                "",
                (authority, chat, &change.params, servers),
                json!({"principal_id": subject, "history": history, "commit_lock": lock}),
            )
            .await
    }

    /// A chat can go only to a project that is there. An old request that comes a second time needs no check.
    async fn check_project(&self) -> Step<()> {
        let Some(project) = self.params["payload"].get("project_membership") else {
            return Ok(());
        };
        let store = self.authority.part("persistence").await?;
        if self.has_receipt(&store, &self.chat).await? {
            return Ok(());
        }
        let parse = "persistence.authority.runtime:parse_project_membership";
        let project = self.authority.made_by(parse, [project]).await?;
        let project = project.ok_or_else(|| refusal("invalid_params"))?;
        if project.field::<Value>("state").await? != "assigned" {
            return Ok(());
        }
        let id: Value = project.field("project_id").await?;
        let home = store.child("scope.profile_dir").await?;
        let is_there: Value = store
            .function("hermes_cli.projects_db:is_active_project_id", (home, &id))
            .await?;
        if is_true(&is_there) {
            return Ok(());
        }
        let id = super::loose::text(&id);
        Err(refusal("invalid_project")
            .with("field", "project_id")
            .with("detail", format!("unknown or archived project: {id}")))
    }

    /// The part of the change that takes old chats over, or that brings new ones.
    async fn history(&self, subject: &Value, imported: Vec<Value>) -> Step<Option<Live<'a>>> {
        let Self {
            authority, actor, ..
        } = self;
        let label: Value = authority
            .function("session_rules.legacy_local:login_label", [subject])
            .await?;
        let profile: Value = actor.field("profile_id").await?;
        let may_create = has(actor, "session:create").await?;
        let writer = authority
            .made_by(
                "persistence.authority.runtime:HistoryActor",
                (profile, subject, label, may_create),
            )
            .await?;
        if self.operation() == "import" {
            let ids = Tuple { items: imported };
            let import = "persistence.authority.runtime:ImportControl";
            authority.made_by(import, (writer, ids)).await
        } else {
            let claim = "persistence.authority.runtime:ClaimHistory";
            authority.made_by(claim, [writer]).await
        }
    }
}

pub(super) const TO_THREAD: &str = "asyncio:to_thread";

/// Whether the change was refused, or whether something else works on the chat.
async fn is_refused(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    let busy = "persistence.core.errors:MUTATION_GUARD_REFUSALS";
    Ok(reason(error).is_some() || is_a(any, error, &[busy]).await?)
}

async fn is_of_app(live: &Live<'_>) -> Step<bool> {
    let app: Value = live.field("source.platform.value").await?;
    Ok(app != "local")
}

async fn is_pick_of_app(live: &Live<'_>, operation: &str) -> Step<bool> {
    Ok(PICKS.contains(&operation) && is_of_app(live).await?)
}

async fn is_compress_of_app(live: &Live<'_>, operation: &str) -> Step<bool> {
    Ok(operation == "compress" && live.child("source").await?.is_some() && is_of_app(live).await?)
}
