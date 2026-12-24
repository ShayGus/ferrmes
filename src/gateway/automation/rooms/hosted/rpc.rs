//! The way to a member of a room in this program: a chat with a name that only the room knows. The threads of the
//! rooms call it, and the work itself runs in the loop of the gateway.

use serde_json::{Value, json};

use super::{super::driver::receipt::MOST_IN_TEXT, IDENTITY, wrong};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
    },
    automation::{
        rooms::{checks::is_name, log::hash},
        tools::{bound, off_loop, refusal, storage, tracked_write},
    },
    busy::{made, partial},
    python::{json_dumps, json_dumps_compact, parse, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Object, Record, Tuple, is_true, is_word},
    },
    turn::tools::{attributes, inside, is_dict, set_all, tell},
};

const ROW: &str = "gateway.session_authority:admission_row";
const SAME_OWNER: &str = "gateway.owner_identity:same_owner";
/// The start of the name of each request of a room.
const MARK: &str = "hosted:";
/// The most letters of the receipts in one answer. The socket between two programs takes 512 KiB in a line.
const MOST_IN_ANSWER: usize = 384 * 1024;
/// The states of a turn that is not over.
const OPEN: [&str; 3] = ["started", "unknown", "queued"];
/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "attachments",
    "authority",
    "authorize",
    "future",
    "hosted_guard",
    "loop",
    "on_terminal",
    "principal",
    "prompt",
    "task",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.__init__",
        |call, room_id: Value, member_id: Value, profile: Value, timeout: Value| async {
            let seat = (room_id, member_id, profile);
            Rpc::of(call).start(&seat, timeout).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._call",
        |call, operation: String| async { Rpc::of(call).ask(&operation).await }
    )
    .keeps(&["params"]),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._dispatch",
        |call, operation: String| async {
            let rpc = Rpc::of(call);
            let owner = rpc.owner().await?;
            let scope = rpc.0.other("gateway.session_authorities:owner_scope");
            let params = Live::argument(call, "params");
            let work = rpc.0.make("_dispatch_owned", (operation, params));
            scope.within("", [owner], work).await
        }
    )
    .keeps(&["params"]),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._dispatch_owned",
        |call, operation: String, params: Dictionary| async {
            let rpc = Rpc::of(call);
            rpc.check(&operation, &params).await?;
            let params = [Live::argument(call, "params")];
            rpc.0.make(&format!("_{operation}"), params).await
        }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._resolve_exact",
        |call| async {
            let rpc = Rpc::of(call);
            if rpc.has_chat().await? {
                return rpc.resume().await.map(Some);
            }
            Ok(None)
        }
    )
    .keeps(&["params"]),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._create",
        |call| async {
            let rpc = Rpc::of(call);
            if !rpc.has_chat().await? {
                rpc.create().await?;
            }
            rpc.resume().await
        }
    )
    .keeps(&["params"]),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._resume",
        |call| async { Rpc::of(call).resume().await }
    )
    .keeps(&["params"]),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._rows",
        |call| async {
            let rows = Rpc::of(call).rows().await?.into_iter();
            let rows = rows.map(|turn| Tuple {
                items: (turn.row, turn.task, turn.attempt),
            });
            Ok(rows.collect::<Vec<_>>())
        }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._terminal",
        |call, row: Dictionary, task: Record<Dictionary>, generation: i64, notify: bool| async {
            let turn = Turn {
                row,
                task,
                attempt: generation,
            };
            Rpc::of(call).end(&turn, notify).await
        }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._submit",
        |call, params: Dictionary| async { Rpc::of(call).submit(&params).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._completed",
        |call, admission_id: Value| async {
            let done = Live::argument(call, "future");
            Rpc::of(call).completed(&admission_id, &done).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._history",
        |call| async { Rpc::of(call).history().await }
    )
    .keeps(&["params"]),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._results",
        |call, params: Dictionary| async {
            let wanted = params.value("admission_ids");
            Rpc::of(call).results(&wanted).await
        }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._info",
        |call| async { Rpc::of(call).info().await }
    )
    .keeps(&["params"]),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._interrupt",
        |call, params: Dictionary| async { Rpc::of(call).interrupt(&params).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._withdraw",
        |call, params: Dictionary| async { Rpc::of(call).withdraw(&params).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._discard",
        |call, params: Dictionary| async { Rpc::of(call).discard(&params).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC._approve",
        |call, params: Dictionary| async { Rpc::of(call).approve(&params).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.resolve_exact",
        |call| async { pass(call, "resolve_exact", &["profile", "title", "source"]).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.create",
        |call| async { pass(call, "create", &["profile", "title", "source"]).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.resume",
        |call| async { pass(call, "resume", &PLACE).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.submit",
        |call, member_id: Value| async {
            let own: Value = Rpc::of(call).0.field("member_id").await?;
            if !member_id.is_null() && member_id != own {
                // The turn is for somebody else.
                return Err(refusal("permission_denied"));
            }
            let names = [
                "profile",
                "session_id",
                "source",
                "prompt",
                "task",
                "execution_generation",
                "on_terminal",
                "attachments",
            ];
            pass(call, "submit", &names).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.history",
        |call| async { pass(call, "history", &PLACE).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.results",
        |call| async {
            let names = ["profile", "session_id", "source", "admission_ids"];
            pass(call, "results", &names).await
        }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.info",
        |call| async { pass(call, "info", &PLACE).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.interrupt",
        |call| async { pass(call, "interrupt", &ATTEMPT[..4]).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.discard",
        |call| async { pass(call, "discard", &ATTEMPT).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.withdraw",
        |call| async { pass(call, "withdraw", &ATTEMPT).await }
    ),
    flow!(
        "gateway.session_hosted_rpc:HostedRoomAuthorityRPC.approve",
        |call| async { pass(call, "approve", &["session_id", "request_id", "choice"]).await }
    ),
];

const PLACE: [&str; 3] = ["profile", "session_id", "source"];
const ATTEMPT: [&str; 5] = [
    "profile",
    "session_id",
    "source",
    "expected_task_id",
    "execution_generation",
];

/// Gives the arguments to `_call`. The way to another program has its own one.
async fn pass<'a>(call: &'a Call, operation: &str, params: &[&str]) -> Done<Option<Live<'a>>> {
    let mut named = Dictionary::default();
    for name in params {
        named.put(name, json!(Live::argument(call, name)));
    }
    let rpc = Live::argument(call, "self");
    rpc.make_named("_call", [operation], named.into()).await
}

/// `gateway.session_hosted_rpc:HostedRoomAuthorityRPC` of Hermes.
struct Rpc<'a>(Live<'a>);

/// A turn of the room in the queue of the member.
struct Turn {
    row: Dictionary,
    /// The names of the turn, as `HostedTaskIdentity` of Hermes.
    task: Record<Dictionary>,
    attempt: i64,
}

impl Turn {
    /// The turn of a row. `None` is a wrong name of the request.
    fn of(row: Dictionary, room: &Value) -> Option<Self> {
        let name = str_of(&row.value("request_id"));
        let known = parse(name.strip_prefix(MARK)?).ok()?;
        let [task, attempt] = known.as_array()?.as_slice() else {
            return None;
        };
        let task = identity(&Dictionary::of(task)?)?;
        if task.fields.value("room_id") != *room {
            return None;
        }
        Some(Self {
            row,
            task,
            attempt: attempt.as_i64()?,
        })
    }

    fn id(&self) -> Value {
        self.row.value("admission_id")
    }

    fn is(&self, status: &str) -> bool {
        is_word(&self.row.value("status"), status)
    }

    fn is_open(&self) -> bool {
        OPEN.iter().any(|status| self.is(status))
    }

    fn is_of(&self, task: &Value) -> bool {
        self.task.fields.value("task_id") == *task
    }
}

/// `HostedTaskIdentity(**names)`. It has four names, and each of them is a short word.
pub(super) fn identity(names: &Dictionary) -> Option<Record<Dictionary>> {
    let keys = ["room_id", "task_id", "thread_id", "turn_id"];
    if names.0.len() != keys.len() {
        return None;
    }
    let mut fields = Dictionary::default();
    for key in keys {
        let name = names.named(key)?.as_str()?;
        let name = Some(strip(name)).filter(|name| name.len() <= 128 && is_name(name));
        fields.put(key, name?);
    }
    Some(Record {
        class: IDENTITY.to_owned(),
        fields,
    })
}

impl<'a> Rpc<'a> {
    fn of(call: &'a Call) -> Self {
        Self(Live::argument(call, "self"))
    }

    async fn owner(&self) -> Done<Live<'a>> {
        self.0.part("authority").await
    }

    async fn chat(&self) -> Done<Value> {
        self.0.field("ref.session_id").await
    }

    async fn title(&self) -> Done<String> {
        let room: Value = self.0.field("room_id").await?;
        Ok(format!("Group: {}", str_of(&room)))
    }

    async fn start(&self, seat: &(Value, Value, Value), timeout: Value) -> Done<()> {
        let (room, member, profile) = seat;
        let given = |name: &str| json!(self.0.given(name));
        let text = json_dumps_compact(&[room, member, profile]);
        let text = text.map_err(|error| wrong(&error))?;
        let request = format!("{MARK}{}", hash(&text));
        let [own, actor] = ["authority", "principal"].map(|name| self.0.given(name));
        let own: Value = own.field("profile_id").await?;
        let actor: Value = actor.field("subject").await?;
        let id = "persistence.authority.bindings:local_session_id";
        let id: Value = self.0.function(id, (&own, actor, &request)).await?;
        let place = made("gateway.session_contract:SessionRef", &(own, id));
        let rows = [
            ("authority", given("authority")),
            ("loop", given("loop")),
            ("room_id", room.clone()),
            ("member_id", member.clone()),
            ("profile", profile.clone()),
            ("principal", given("principal")),
            ("authorizer", given("authorize")),
            ("timeout", timeout),
            ("hosted_guard", given("hosted_guard")),
            ("callbacks", json!({})),
            ("creation_id", request.into()),
            ("ref", place),
        ];
        set_all(&self.0, &rows).await
    }

    /// Does the work in the loop of the gateway, and waits for it in the thread of the room.
    async fn ask(&self, operation: &str) -> Done<Option<Live<'a>>> {
        let own = self.0.part("loop").await?;
        let running = self.0.made_by("asyncio:_get_running_loop", ()).await?;
        if let Some(running) = running
            && running.same(&own).await?
        {
            return Err(refusal("invalid_params"));
        }
        if !own.call::<bool>("is_running", ()).await? {
            return Err(refusal("runtime_draining"));
        }
        let work = self
            .0
            .later("_dispatch", (operation, self.0.given("params")));
        let work = work.await?;
        let start = self.0.other("asyncio:run_coroutine_threadsafe");
        let work = start.later("", (work, own)).await?;
        let work = must(work)?;
        // After the time is over, nobody knows if the member has the turn. So the work goes on.
        let timeout = inside(&self.0, "timeout");
        work.make("result", [timeout]).await
    }

    /// Whether the room can do this with this chat now.
    async fn check(&self, operation: &str, params: &Dictionary) -> Done<()> {
        let names = ["profile", "room_id", "authorizer", "hosted_guard"];
        let [profile, room, ..] = attributes(&self.0, names).await?;
        let own: Value = self.0.field("authority.profile_id").await?;
        let is = |name: &str, own: &Value| params.named(name).is_none_or(|value| value == own);
        if !is("profile", &profile) || self.0.field::<Value>("principal.profile_id").await? != own {
            return Err(refusal("profile_mismatch"));
        }
        let title = format!("Group: {}", str_of(&room)).into();
        if !is("source", &"bot_room".into())
            || !is("session_id", &self.chat().await?)
            || !is("title", &title)
        {
            return Err(refusal("permission_denied"));
        }
        let (task, attempt) = (params.value("task"), params.value("execution_generation"));
        if operation == "submit" {
            let is_task = task["$"] == IDENTITY && task["f"]["room_id"] == room;
            if !is_task || attempt.as_i64().is_none_or(|attempt| attempt < 1) {
                return Err(refusal("invalid_params"));
            }
        }
        if self.may(operation, &task, &attempt).await? {
            Ok(())
        } else {
            Err(refusal("permission_denied"))
        }
    }

    async fn may(&self, operation: &str, task: &Value, attempt: &Value) -> Done<bool> {
        let args = (operation, task, attempt);
        let may: Value = self.0.call("authorizer", args).await?;
        Ok(may == true)
    }

    async fn has_chat(&self) -> Done<bool> {
        let store = storage(&self.owner().await?).await?;
        let chat = store.make("sessions.get", [self.chat().await?]).await?;
        Ok(chat.is_some())
    }

    async fn resume(&self) -> Done<Dictionary> {
        let args = [inside(&self.0, "principal"), inside(&self.0, "ref")];
        self.0.make("authority.resolve", args).await?;
        let mut chat = Dictionary::default();
        chat.put("session_id", self.chat().await?);
        chat.put("title", self.title().await?);
        Ok(chat)
    }

    /// Makes the chat of the member. The members ask in the room, because nobody sees a question in this chat.
    async fn create(&self) -> Done<()> {
        let near = &self.0;
        let load = near.other("gateway.run:_load_gateway_config");
        let copy = near.other("builtins:dict");
        let config = copy.part_of("", [load.part_of("", ()).await?]).await?;
        let agent: Dictionary = {
            let agent = config.make("get", ["agent"]).await?;
            match agent {
                Some(agent) if agent.is_true().await? => {
                    near.function("builtins:dict", [agent]).await?
                }
                _ => Dictionary::default(),
            }
        };
        let read = "agent.skill_utils:parse_config_string_list";
        let off = near.function(read, [agent.value("disabled_toolsets")]);
        let Items(mut off) = off.await?;
        add(&mut off, "clarify");
        let mut agent = agent;
        agent.put("disabled_toolsets", json!(off));
        config.put("", "agent", agent).await?;
        let secrets = near.other("builtins:dict").part_of("", ()).await?;
        let build = near.other("gateway.session_policy:build_policy");
        let named = json!({"private_secrets": secrets});
        let policy = build.part_of_named("", (json!({"source": "gui"}), config), named);
        let policy = policy.await?;
        let mut model: Value = policy.field("model").await?;
        if !is_true(&model) {
            let config = policy.make("config", ()).await?;
            let find = "gateway.run:_resolve_gateway_model";
            model = near.function(find, [config]).await?;
        }
        let Items(mut tools): Items<String> = policy.field("toolsets").await?;
        add(&mut tools, "bot_room");
        let changes = json!({
            "source": "bot_room", "platform": "bot_room", "model": model,
            "toolsets": Tuple { items: tools },
        });
        let replace = near.other("dataclasses:replace");
        let policy = replace.part_of_named("", [policy], changes).await?;
        let owner = self.owner().await?;
        let request = json!({"request_id": inside(near, "creation_id")});
        let args = (&owner, inside(near, "principal"), request);
        let named = json!({"trusted_policy": policy, "trusted_secrets": secrets});
        let stage = near.other("gateway.session_local:stage_local_session");
        let staged = stage.part_of_named("", args, named).await?;
        // Another request can make the same chat at the same time. Both get the same one.
        let store = storage(&owner).await?;
        let epoch: Value = owner.field("epoch").await?;
        if is_dict(&staged).await? {
            let commit = Object::name("gateway.session_local:commit_local_session");
            let named = json!({"epoch": epoch, "receipt": staged});
            let write = partial(&owner, (commit, &store), named).await?;
            tracked_write(&owner, json!(write), json!({})).await?;
            let id = staged.part_of("__getitem__", ["session_id"]).await?;
            let restore = near.other("gateway.session_local_recovery:restore_local_session");
            restore.make("", (&owner, id)).await?;
        }
        let named = json!({
            "epoch": epoch, "session_id": self.chat().await?, "title": self.title().await?,
        });
        let label = inside(&store, "hosted_rooms.label_room_session");
        let write = partial(&owner, [label], named).await?;
        tracked_write(&owner, json!(write), json!({})).await?;
        Ok(())
    }

    /// All turns of the room in the queue of the member.
    async fn rows(&self) -> Done<Vec<Turn>> {
        let args = json!([
            inside(&self.0, "principal"),
            inside(&self.0, "ref"),
            "session:read"
        ]);
        tell(&self.0, "authority.authorize", args).await?;
        let owner = self.owner().await?;
        let store = storage(&owner).await?;
        let named = json!({"session_id": self.chat().await?, "pending_only": false});
        let rows = store.make_named("admissions.list", (), named).await?;
        let rows = made("builtins:map", &(Object::name(ROW), rows));
        let rows: Vec<Dictionary> = self.0.function("builtins:list", [rows]).await?;
        let [subject, room] = [
            self.0.field("principal.subject").await?,
            self.0.field::<Value>("room_id").await?,
        ];
        let mut turns = Vec::new();
        let mut owners = Dictionary::default();
        for row in rows {
            if !str_of(&row.value("request_id")).starts_with(MARK) {
                continue;
            }
            let person = row.value("principal_id");
            let is_own = if let Some(is_own) = owners.get(&person) {
                is_true(is_own)
            } else {
                let is_own = self.0.function(SAME_OWNER, (&person, &subject)).await?;
                owners.set(person, Value::Bool(is_own));
                is_own
            };
            if is_own {
                let turn = Turn::of(row, &room);
                turns.push(turn.ok_or_else(|| refusal("storage_unavailable"))?);
            }
        }
        Ok(turns)
    }

    /// The receipt of a turn that is over. The room gets it one time, if it waits for it.
    async fn end(&self, turn: &Turn, is_told: bool) -> Done<Dictionary> {
        let store = storage(&self.owner().await?).await?;
        let read = "gateway.session_results:admission_result";
        let id = turn.id();
        let saved: Option<Dictionary> = self.0.function(read, (store, &id)).await?;
        let outcome = turn.row.value("outcome");
        let outcome = |word: &str| is_word(&outcome, word);
        // A turn that somebody took back never ran, so it has no result.
        let is_empty = outcome("interrupted") || outcome("cancelled");
        if saved.is_none() && !is_empty {
            return Err(refusal("storage_unavailable"));
        }
        let result = saved.map_or_default(|saved| saved.part("result"));
        let status = match () {
            () if outcome("completed") => "settled",
            () if is_empty => "cancelled",
            () => "failed",
        };
        let text = result.named("final_response").cloned();
        let mut receipt = Dictionary::default();
        receipt.put("status", status);
        receipt.put("text", text.unwrap_or_else(|| "".into()));
        receipt.put("message_id", id.clone());
        receipt.put("settlement_id", id.clone());
        receipt.put("task_id", turn.task.fields.value("task_id"));
        receipt.put("execution_generation", turn.attempt);
        if let Some(live) = self.live().await? {
            let generation = [turn.row.value("generation")];
            let tools: Tuple<(Value, Value)> = live
                .call("event_stream.tool_records_for", generation)
                .await?;
            let (tools, more) = tools.items;
            // The room shows the tools below the answer. A model never sees them.
            if is_true(&tools) {
                receipt.put("tools", tools);
                if is_true(&more) {
                    receipt.put("tools_omitted", more);
                }
            }
        }
        let waits = self.0.make("callbacks.pop", (id, Value::Null)).await?;
        if let Some(waits) = waits.filter(|_| is_told) {
            tell(&waits, "", [&receipt]).await?;
        }
        Ok(receipt)
    }

    /// The chat, while it is in the memory.
    async fn live(&self) -> Done<Option<Live<'a>>> {
        let chat = [self.chat().await?];
        self.0.make("authority.sessions.get", chat).await
    }

    async fn submit(&self, params: &Dictionary) -> Done<Option<Live<'a>>> {
        let task = params.value("task");
        let attempt = params.value("execution_generation");
        let request = json_dumps_compact(&(&task["f"], &attempt));
        let request = format!("{MARK}{}", request.map_err(|error| wrong(&error))?);
        // This check comes first, because the queue goes on with each new turn.
        if self.rows().await?.iter().any(|turn| turn.is("unknown")) {
            return Err(refusal("unknown_execution"));
        }
        let work = async {
            let prepare = made(
                "functools:partial",
                &(
                    Object::name("gateway.session_hosted_attachments:submission_payload"),
                    &self.0,
                    params.value("prompt"),
                    params.value("attachments"),
                ),
            );
            let first = "gateway.session_hosted_attachments:prepare_before_submit";
            let payload = off_loop(&self.0, first, vec![prepare]).await?;
            let hosted = match self.0.child("hosted_guard").await? {
                Some(guard) => guard.make("", (&task, &attempt)).await?,
                None => None,
            };
            let turn = made(
                "gateway.session_contract:Submission",
                &(request, inside(&self.0, "ref"), payload, "queue"),
            );
            let args = (inside(&self.0, "principal"), turn);
            let named = json!({"hosted": hosted});
            self.0.part_of_named("authority.submit", args, named).await
        };
        // The text names the files of the turn, and no other turn may take them away before the queue has this one.
        let lease = self.0.other("gateway.session_ingress_media:capture_lease");
        let receipt = lease.within("", (), work).await?;
        let [id, status] = attributes(&receipt, ["admission_id", "status"]).await?;
        self.0
            .put("callbacks", &id, params.value("on_terminal"))
            .await?;
        if is_word(&status, "queued") || is_word(&status, "started") {
            let waiter = self.waiter(&id).await?;
            let done = bound(&self.0, "_completed", vec![id.clone()]);
            tell(&waiter, "add_done_callback", [done]).await?;
        }
        if is_word(&status, "terminal") {
            for turn in self.rows().await? {
                if turn.id() == id {
                    self.end(&turn, true).await?;
                }
            }
        }
        self.0.made_by("dataclasses:asdict", [receipt]).await
    }

    /// The future that ends with the turn.
    async fn waiter(&self, id: &Value) -> Done<Live<'a>> {
        let waiters = self.0.part("authority.waiters").await?;
        // A call that waits for the future would wait for the turn.
        if let Some(waiter) = waiters.later("get", [id]).await? {
            return Ok(waiter);
        }
        let waiter = self.0.later("loop.create_future", ()).await?;
        let waiter = must(waiter)?;
        waiters.put("", id, &waiter).await?;
        Ok(waiter)
    }

    async fn completed(&self, id: &Value, done: &Live<'_>) -> Done<()> {
        if done.call::<bool>("cancelled", ()).await?
            || !self.0.call("callbacks.__contains__", [id]).await?
            // The queue waits for a person now. A later look finds the end of the turn.
            || done.make("exception", ()).await?.is_some()
        {
            return Ok(());
        }
        if !self.may("terminal", &Value::Null, &Value::Null).await? {
            return tell(&self.0, "callbacks.pop", (id, Value::Null)).await;
        }
        for turn in self.rows().await? {
            if turn.id() == *id && turn.is("terminal") {
                self.end(&turn, true).await?;
            }
        }
        Ok(())
    }

    /// The messages of the chat, and then the receipts of all turns that are over.
    async fn history(&self) -> Done<Option<Live<'a>>> {
        // Somebody can delete the chat while this function waits, so the right comes first and again after it.
        let [actor, place] = ["principal", "ref"].map(|name| inside(&self.0, name));
        let args = json!([actor, place, "session:read"]);
        tell(&self.0, "authority.authorize", args).await?;
        let owner = self.owner().await?;
        let prepare = "gateway.session_local_recovery:prepare_history";
        let prepared = self.0.made_by(prepare, (&owner, &place)).await?;
        let turns = self.rows().await?;
        let read = Object::name("gateway.session_local_recovery:local_history");
        let read = made("functools:partial", &(read, &owner, &place, prepared));
        let history = owner.make("unless_deleted", (&place, read)).await?;
        let history = self.0.other("builtins:list").part_of("", [history]).await?;
        for turn in turns.iter().filter(|turn| turn.is("terminal")) {
            let mut receipt = self.end(turn, true).await?;
            receipt.put("role", "assistant");
            receipt.put("content", receipt.value("text"));
            tell(&history, "append", [receipt]).await?;
        }
        Ok(Some(history))
    }

    /// Only the receipts, in one answer that is not too long. The newest ones win, and the next question gets the rest.
    async fn results(&self, wanted: &Value) -> Done<Vec<Dictionary>> {
        let is_name = |id: &Value| id.as_str().is_some_and(|id| !id.is_empty());
        let wanted = match wanted {
            Value::Null => None,
            Value::Array(ids) if ids.len() <= 256 && ids.iter().all(is_name) => Some(ids),
            _ => return Err(refusal("invalid_params")),
        };
        let (mut receipts, mut size) = (Vec::new(), 0);
        for turn in self.rows().await?.iter().rev() {
            let is_wanted = wanted.is_none_or(|ids| ids.contains(&turn.id()));
            if !turn.is("terminal") || !is_wanted {
                continue;
            }
            let mut receipt = self.end(turn, true).await?;
            if let Some(text) = receipt.value("text").as_str()
                && text.len() > MOST_IN_TEXT
            {
                // This is longer than what the room keeps, so the room still cuts it and says so.
                let end = text.floor_char_boundary(MOST_IN_TEXT + 4);
                receipt.put("text", &text[..end]);
            }
            let line = json_dumps(&Value::from(receipt.clone()));
            size += line.map_err(|error| wrong(&error))?.len();
            if !receipts.is_empty() && size > MOST_IN_ANSWER {
                break;
            }
            receipts.push(receipt);
        }
        receipts.reverse();
        Ok(receipts)
    }

    /// What the member does now.
    async fn info(&self) -> Done<Dictionary> {
        let turns = self.rows().await?;
        for turn in turns.iter().filter(|turn| turn.is("terminal")) {
            self.end(turn, true).await?;
        }
        let now = turns.iter().find(|turn| turn.is_open());
        let mut info = Dictionary::default();
        info.put("active", now.is_some_and(|turn| !turn.is("unknown")));
        info.put("task_id", now.map(|turn| turn.task.fields.value("task_id")));
        info.put("execution_generation", now.map(|turn| turn.attempt));
        let status = now.map(|turn| turn.row.value("status"));
        info.put("status", status.unwrap_or_else(|| "idle".into()));
        if let Some(turn) = now.filter(|turn| turn.is("started"))
            && let Some(live) = self.live().await?
        {
            let generation = [turn.row.value("generation")];
            let step: Dictionary = live.call("event_stream.progress_for", generation).await?;
            info.update(step);
        }
        let (_, prompts) = self.prompts().await?;
        if let Some(mut prompt) = prompts.into_iter().find(is_approval) {
            info.put("status", "waiting_for_approval");
            prompt.put("request_id", prompt.value("prompt_id"));
            let Items(mut choices): Items<Value> =
                serde_json::from_value(prompt.value("choices")).unwrap_or(Items(Vec::new()));
            choices.retain(|choice| choice == "once" || choice == "deny");
            prompt.put("choices", choices);
            info.put("pending_approval", prompt);
        }
        Ok(info)
    }

    /// The questions that the member asks now, and the picture of the chat with them.
    async fn prompts(&self) -> Done<(Live<'a>, Vec<Dictionary>)> {
        let args = [inside(&self.0, "principal"), inside(&self.0, "ref")];
        let named = json!({"history": false});
        let seen = self
            .0
            .part_of_named("authority.attach", args, named)
            .await?;
        let Items(prompts) = seen.field("prompts").await?;
        Ok((seen, prompts))
    }

    /// Takes a turn out of the queue. It gives the row of a turn that began in the meantime.
    async fn cancel(&self, turn: &Turn) -> Done<Option<Dictionary>> {
        let args = json!([
            inside(&self.0, "principal"),
            inside(&self.0, "ref"),
            turn.id()
        ]);
        self.0.call("authority.cancel_or_claimed", args).await
    }

    async fn interrupt(&self, params: &Dictionary) -> Done<Value> {
        let turns = self.rows().await?;
        let now = turns.iter().find(|turn| turn.is_open());
        let now = now.filter(|turn| turn.is_of(&params.value("expected_task_id")));
        let now = now.ok_or_else(|| refusal("stale_generation"))?;
        if now.is("unknown") {
            return Err(refusal("unknown_execution"));
        }
        let row = if now.is("queued") {
            self.cancel(now).await?
        } else {
            Some(now.row.clone())
        };
        if let Some(row) = row {
            let [actor, place] = ["principal", "ref"].map(|name| inside(&self.0, name));
            let args = json!([actor, place, row.value("generation")]);
            self.0.make("authority.interrupt", args).await?;
        }
        Ok(json!({"interrupted": true, "status": "interrupted"}))
    }

    /// The room took the turn back before it ran, so it also leaves the queue of the member. A turn that began is
    /// left to its stop.
    async fn withdraw(&self, params: &Dictionary) -> Done<Value> {
        let attempt = attempt_in(params)?;
        let task = params.value("expected_task_id");
        if !task.is_string() {
            return Err(refusal("invalid_params"));
        }
        let mut count = 0;
        for turn in self.rows().await? {
            let is_it = turn.is("queued") && turn.is_of(&task) && turn.attempt == attempt;
            if is_it && self.cancel(&turn).await?.is_none() {
                count += 1;
            }
        }
        Ok(json!({"withdrawn": count}))
    }

    async fn discard(&self, params: &Dictionary) -> Done<Dictionary> {
        let attempt = attempt_in(params)?;
        let task = params.value("expected_task_id");
        // The same request can come again after its answer got lost. It gets the same receipt.
        let mut turns = self.rows().await?;
        turns.retain(|turn| {
            (turn.is("unknown") || turn.is("terminal"))
                && turn.is_of(&task)
                && turn.attempt == attempt
        });
        let mut turns = turns.into_iter();
        let (Some(mut turn), None) = (turns.next(), turns.next()) else {
            return Err(refusal("stale_generation"));
        };
        if turn.is("unknown") {
            let [actor, place] = ["principal", "ref"].map(|name| inside(&self.0, name));
            let args = json!([actor, place, turn.id(), turn.row.value("generation")]);
            self.0.make("authority.resolve_unknown", args).await?;
            // The member can have an answer that it kept, and then the turn ends with this answer.
            let mut now = self.rows().await?.into_iter();
            let now = now.find(|now| now.id() == turn.id());
            turn.row = now.ok_or_else(stopped)?.row;
        }
        // The room ends the turn with this answer. A second message about the end would come too much.
        let mut receipt = self.end(&turn, false).await?;
        receipt.put("discarded", true);
        Ok(receipt)
    }

    async fn approve(&self, params: &Dictionary) -> Done<Option<Live<'a>>> {
        let choice = params.value("choice");
        if choice != "once" && choice != "deny" {
            return Err(refusal("invalid_params"));
        }
        let (seen, prompts) = self.prompts().await?;
        let id = params.value("request_id");
        let is_it = |prompt: &Dictionary| prompt.value("prompt_id") == id && is_approval(prompt);
        if !prompts.iter().any(is_it) {
            return Err(refusal("stale_generation"));
        }
        let [actor, place] = ["principal", "ref"].map(|name| inside(&self.0, name));
        let generation = inside(&seen, "handle.execution_generation");
        let args = json!([actor, place, generation, id, {"choice": choice}]);
        self.0.make("authority.respond", args).await
    }
}

fn is_approval(prompt: &Dictionary) -> bool {
    prompt.value("kind") == "approval"
}

/// The number of the attempt in a request.
fn attempt_in(params: &Dictionary) -> Done<i64> {
    let attempt = params.value("execution_generation").as_i64();
    let attempt = attempt.filter(|attempt| *attempt > 0);
    attempt.ok_or_else(|| refusal("invalid_params"))
}

fn stopped() -> HermesError {
    HermesError::new("builtins:RuntimeError", "coroutine raised StopIteration")
}

/// Puts a name into a list that has the order of the alphabet and no name two times.
fn add(names: &mut Vec<String>, name: &str) {
    names.push(name.to_owned());
    names.sort();
    names.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(request: &str) -> Dictionary {
        let mut row = Dictionary::default();
        row.put("request_id", request);
        row
    }

    #[test]
    fn the_name_of_a_request_has_the_turn() {
        let names = r#"{"room_id":"r","task_id":"t","thread_id":"h","turn_id":"u"}"#;
        let turn = Turn::of(row(&format!("hosted:[{names},2]")), &"r".into()).unwrap();
        assert!(turn.is_of(&"t".into()));
        assert_eq!(turn.attempt, 2);
        assert!(Turn::of(row(&format!("hosted:[{names},2]")), &"other".into()).is_none());
        assert!(Turn::of(row(&format!("hosted:[{names},true]")), &"r".into()).is_none());
        assert!(Turn::of(row(r#"hosted:[{"room_id":"r"},2]"#), &"r".into()).is_none());
    }
}
