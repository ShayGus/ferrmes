//! The work of a chat: it takes the messages of the queue one after the other, and runs a turn for each one.

use serde_json::{Value, json};

use super::{REFUSED, bring_back, near_of, open_chat, release, rows_of, setting, written};
use crate::gateway::{
    busy::{Step, made, partial, session_of, storage, tracked_write, values},
    commands::step::{except, is_a, reason, refusal},
    delivery::{objects::shown, owner::is_store_failure},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true, is_word},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_authority:SessionAuthority._schedule",
        |call| async {
            schedule(&Live::argument(call, "self"), &Live::argument(call, "ref")).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority.wake_after_worker",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "self");
            let logical: Value = owner.call("logical_owner", [&session_id]).await?;
            let mut chats = vec![session_id];
            if logical != chats[0] {
                chats.push(logical);
            }
            for chat in chats {
                if owner.call("sessions.__contains__", [&chat]).await? {
                    let near = near_of(&owner, &chat).await?;
                    owner.call::<Value>("_schedule", [near]).await?;
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._pause",
        |call, reason: String| async {
            let owner = Live::argument(call, "self");
            let named = json!({"session_id": session_of(&Live::argument(call, "ref")).await?});
            let store = storage(&owner).await?;
            let rows = store.part_of_named("admissions.list", (), named).await?;
            let get = made("operator:attrgetter", &["admission_id"]);
            let ids = made("builtins:map", &(get, rows));
            let ids: Vec<Value> = owner.function("builtins:list", [ids]).await?;
            for id in ids {
                // This reason ends soon, and then the turn runs. So only the chat apps get a notice.
                if reason == "session_busy"
                    && !owner
                        .call::<bool>("native_waiters.__contains__", [&id])
                        .await?
                {
                    continue;
                }
                owner.call::<()>("native_waiters.discard", [&id]).await?;
                release(&owner, &id, &reason).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._claim_next",
        |call| async {
            let live = Live::argument(call, "live");
            let work = live.hold("mutation_lock", claim_next(call));
            live.hold("claim_gate", work).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._return_claim",
        |call| async { return_claim(call).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._stamp_claim",
        |call| async { stamp(call).await }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_authority:SessionAuthority._drain_stopping",
        |call| async {
            let owner = Live::argument(call, "self");
            let near = Live::argument(call, "ref");
            let stops = if owner.is_on("runner._draining").await? || owner.is_on("retiring").await?
            {
                true
            } else {
                let now = made("operator:attrgetter", &["sessions"]);
                let now = made("operator:call", &(now, &owner));
                let session = session_of(&near).await?;
                let now = made(
                    "operator:call",
                    &(made("operator:attrgetter", &["get"]), now),
                );
                let now = made("operator:call", &(now, session));
                !owner
                    .function::<bool>("operator:is_", (now, owner.given("live")))
                    .await?
            };
            if stops {
                owner
                    .call::<Value>("_pause", (near, "runtime_draining"))
                    .await?;
            }
            Ok(stops)
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._refuse_head",
        |call, admission_id: Value, reason: String| async {
            refuse_head(call, &admission_id, &reason).await
        }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._claim_with_retry",
        |call| async { Claims::of(call).next().await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._execute_claimed",
        |call| async { execute(call).await }
    )
    .keeps(&["row", "resume"]),
    flow!(
        "gateway.session_authority:SessionAuthority._drain",
        |call| async { drain(call).await }
    ),
    flow!(
        "gateway.session_authority:SessionAuthority._run_claimed",
        |call| async {
            let owner = Live::argument(call, "self");
            let known = (
                &owner,
                owner.given("ref"),
                owner.given("live"),
                owner.given("row"),
            );
            let named = json!({"resume": owner.given("resume")});
            let run = "gateway.session_settlement_recovery:run_claimed_admission";
            owner.other(run).make_named("", known, named).await
        }
    )
    .keeps(&["row", "resume"]),
    flow!(
        "gateway.session_authority:SessionAuthority._run_deferred_reset",
        |call, route: Value| async {
            if let Some(reset) = Live::optional(call, "reset")
                && let Err(error) = except(reset.call::<Value>("", ()).await)?
            {
                let (route, error) = (shown(&route), error.text());
                tracing::error!("Deferred auto-reset of {route} failed: {error}");
            }
            Ok(())
        }
    ),
];

/// Starts the work of a chat, or tells the running work to look at the queue again.
async fn schedule(owner: &Live<'_>, near: &Live<'_>) -> Step<()> {
    let session = session_of(near).await?;
    bring_back(owner, &session).await?;
    let live = open_chat(owner, &session).await?;
    live.set("rescan", true).await?;
    if owner
        .call("detached_resume_slots.__contains__", [&session])
        .await?
    {
        let start = "gateway.run_runtime:_start_detached_resumes";
        let gateway = owner.part("runner").await?;
        return owner
            .function::<Value>(start, (gateway, owner))
            .await
            .map(drop);
    }
    if live.child("background_wait").await?.is_some() {
        let wake = "gateway.run_plugin_injection:wake_background_wait";
        owner.function::<Value>(wake, (owner, near)).await?;
    }
    if let Some(task) = live.child("task").await?
        && !task.call::<bool>("done", ()).await?
    {
        return Ok(());
    }
    let work = owner.later("_drain", [near]).await?;
    let start = owner.other("gateway.session_authority:asyncio.create_task");
    let Some(task) = start.later("", [work]).await? else {
        return Ok(());
    };
    live.set("task", &task).await?;
    let log = Object::name("gateway.session_authority:_log_drain_failure");
    task.call::<()>("add_done_callback", [log]).await?;
    let count = owner.other("gateway.session_runtime_workers:persist_work_count");
    let count = partial(owner, (count, owner), json!({})).await?;
    task.call("add_done_callback", [count]).await
}

/// The states of the messages in the queue.
async fn states(rows: &Live<'_>) -> Step<Vec<Value>> {
    let get = made("operator:itemgetter", &["status"]);
    let all = made("builtins:map", &(get, rows));
    rows.function("builtins:list", [all]).await
}

/// Whether the message still waits. A cancel can come while the gateway asks somebody else.
async fn still_waits(store: &Live<'_>, id: &Value) -> Step<bool> {
    let named = json!({"admission_id": id});
    Ok(
        match store.make_named("aio.admissions.get", (), named).await? {
            Some(row) => is_word(&row.field("status").await?, "queued"),
            None => false,
        },
    )
}

/// The next message, and the turn for it when it can start now.
async fn claim_next(call: &Call) -> Step<Value> {
    let owner = Live::argument(call, "self");
    let (near, live) = (Live::argument(call, "ref"), Live::argument(call, "live"));
    let store = storage(&owner).await?;
    let named = json!({"session_id": session_of(&near).await?});
    let rows = store
        .part_of_named("aio.admissions.list", (), named)
        .await?;
    let pending = rows_of(&rows).await?;
    if states(&pending)
        .await?
        .iter()
        .any(|state| is_word(state, "unknown"))
    {
        return Err(refusal("unknown_execution"));
    }
    let next = "gateway.session_authority:session_queue_hold.next_queued";
    let first = owner.made_by(next, [&pending]).await?;
    let answer = |row: Value| {
        json!(Tuple {
            items: (row, &first)
        })
    };
    let holds = owner.other("gateway.session_authority:session_queue_hold.drain_holds_head");
    if holds.says("", (&owner, &near, &live, &first)).await? {
        return Ok(answer("held".into()));
    }
    let app: Value = live.field("source.platform").await?;
    let is_local = is_word(&app, "local");
    let known = (&owner, &near, &live);
    if is_local {
        // What a person changed during the last turn counts from here.
        for apply in [
            "gateway.session_setting_commands:apply_pending_reasoning",
            "gateway.session_mutation_policy:apply_pending_workspace",
            "gateway.session_deferred_pick:apply_deferred_pick",
        ] {
            owner.function::<Value>(apply, known).await?;
        }
        if first.is_some() {
            let restore = "gateway.session_local_recovery:restore_local_session";
            owner
                .function::<Value>(restore, (&owner, session_of(&near).await?))
                .await?;
        }
    }
    let batch = owner.other("gateway.session_queue_batch:ready_batch");
    let batch = batch.make("", (&owner, &near, &live, pending)).await?;
    let compile = "gateway.session_queue_batch:compile_claim";
    let prepared = owner.made_by(compile, (&first, &batch)).await?;
    if let Some(first) = &first {
        let checks = Checks {
            owner: &owner,
            near: &near,
            live: &live,
            store: &store,
            first,
        };
        if !checks
            .run(is_local, is_word(&app, "api_server"), prepared.as_ref())
            .await?
        {
            return Ok(answer(false.into()));
        }
        // A turn of another way can have the chat now. This message waits for its end.
        let route: Value = live.field("route").await?;
        if owner.says("_classic_turn_holds", [route]).await? {
            return Ok(answer("classic_busy".into()));
        }
    }
    owner.call::<()>("_require_admission_open", ()).await?;
    let claim = "gateway.session_queue_batch:claim_ready";
    let known = (&owner, &store, &near, &live, prepared, batch);
    let row = owner.made_by(claim, known).await?;
    if row.is_none() && live.is_on("rescan").await? {
        // A message came after the look at the queue.
        return Ok(answer(false.into()));
    }
    Ok(answer(json!(row)))
}

/// The checks of the next message, right before its turn.
struct Checks<'b, 'a> {
    owner: &'b Live<'a>,
    near: &'b Live<'a>,
    live: &'b Live<'a>,
    store: &'b Live<'a>,
    first: &'b Live<'a>,
}

impl Checks<'_, '_> {
    /// It is false when the message does not wait any more.
    async fn run(&self, is_local: bool, is_api: bool, prepared: Option<&Live<'_>>) -> Step<bool> {
        let Self {
            owner,
            near,
            live,
            store,
            first,
        } = *self;
        let payload = first.part_of("__getitem__", ["payload"]).await?;
        let [id]: [Value; 1] = values(first, &["admission_id"]).await?;
        if is_local && !self.local(&payload, &id, prepared).await? {
            return Ok(false);
        }
        if payload.call("__contains__", ["native_text_v1"]).await? {
            let place: Value = owner.call("physical_target", [near]).await?;
            let source = live.child("source").await?;
            let gateway = owner.part("runner").await?;
            let app = gateway.make("_adapter_for_source", [&source]).await?;
            let check = owner.other("gateway.session_envelope:check_native_route");
            let known = (gateway, &payload, place, source, app);
            check.make("", known).await?;
            if !still_waits(store, &id).await? {
                return Ok(false);
            }
        }
        if is_api {
            let check = "gateway.session_api_turn:check_api_turn";
            owner
                .function::<Value>(check, (owner, near, payload))
                .await?;
            self.reopen("gateway.session_api:reopen_api_session")
                .await?;
        } else if live.is_on("detached").await? {
            let is_note = owner.other("gateway.session_completion_notes:noted_completion");
            if !is_note.says("", [first]).await? {
                let reopen = "gateway.session_completion_notes:reopen_for_turn";
                owner.function::<Value>(reopen, (owner, near)).await?;
            }
        }
        Ok(true)
    }

    /// The checks of a message of the terminal or of the app on this computer.
    async fn local(
        &self,
        payload: &Live<'_>,
        id: &Value,
        prepared: Option<&Live<'_>>,
    ) -> Step<bool> {
        let Self {
            owner,
            near,
            live,
            store,
            first,
        } = *self;
        let [request]: [Value; 1] = values(first, &["request_id"]).await?;
        if request
            .as_str()
            .is_some_and(|request| request.starts_with("hosted:"))
        {
            let to_thread = owner.other("gateway.session_authority:asyncio.to_thread");
            let check = "gateway.session_hosted_transport:check_remote_hosted_admission";
            let check = owner.other(check);
            if !to_thread.says("", (check, owner, near, first)).await? {
                let Some(rooms) = owner.child("hosted_room_service").await? else {
                    return Err(refusal("permission_denied"));
                };
                let check = rooms.part("check_admission").await?;
                to_thread.call::<Value>("", (check, near, first)).await?;
            }
            if !still_waits(store, id).await? {
                return Ok(false);
            }
        }
        let check = if payload
            .call("__contains__", ["local_automation_v1"])
            .await?
        {
            "gateway.session_automation:check_local_automation"
        } else {
            "gateway.session_operator:check_local_input"
        };
        owner.other(check).make("", (owner, near, first)).await?;
        let tools = "gateway.session_local_mcp:refreeze_editor_mcp";
        owner.function::<Value>(tools, (owner, near, live)).await?;
        // A note leaves a closed chat closed, and so does a message that a timed job will refuse.
        let is_note = owner.other("gateway.session_completion_notes:noted_completion");
        let refuses = owner.other("gateway.session_cron:refuses_input");
        if !is_note.says("", [prepared]).await?
            && !refuses.says("", (owner, near, prepared)).await?
        {
            self.reopen("gateway.session_local_recovery:reopen_local_session")
                .await?;
        }
        Ok(true)
    }

    async fn reopen(&self, function: &str) -> Step<()> {
        let Self {
            owner, near, store, ..
        } = *self;
        let write = partial(owner, (owner.other(function), owner, near), json!({})).await?;
        let named = json!({"runner": store.part("aio.call").await?});
        written(owner, write, named).await.map(drop)
    }
}

/// Puts a message back into the queue when its turn did not start. It tries again until this works.
async fn return_claim(call: &Call) -> Step<()> {
    let owner = Live::argument(call, "self");
    let store = Live::argument(call, "store");
    let claimed = Live::argument(call, "claimed");
    let mut named = json!({"epoch": owner.field::<Value>("epoch").await?});
    for name in ["admission_id", "generation", "queued_owner_epoch"] {
        named[name] = claimed.field(name).await?;
    }
    if claimed.is_on("batch").await? {
        let batch = claimed.part("batch").await?;
        let get = made(
            "operator:attrgetter",
            &["admission_id", "queued_owner_epoch"],
        );
        named["batch"] = made("builtins:dict", &[made("builtins:map", &(get, batch))]);
    }
    let back = partial(
        &owner,
        [store.part("admissions.return_claim").await?],
        named,
    )
    .await?;
    loop {
        match store.call::<Value>("aio.call", [&back]).await {
            Err(error) if is_store_failure(&error) => {
                let sleep = "gateway.session_authority:asyncio.sleep";
                owner.function::<Value>(sleep, [1.0]).await?;
            }
            done => return done.map(drop),
        }
    }
}

/// Marks the turn as running, and tells the viewers.
async fn stamp(call: &Call) -> Step<Live<'_>> {
    let owner = Live::argument(call, "self");
    let (near, live) = (Live::argument(call, "ref"), Live::argument(call, "live"));
    let row = Live::argument(call, "row");
    if !row.is_true().await? {
        return Ok(row);
    }
    let [turn, id]: [Value; 2] = values(&row, &["generation", "admission_id"]).await?;
    let session = session_of(&near).await?;
    let epoch: Value = owner.field("epoch").await?;
    let work = async {
        let now =
            json!({"authority_epoch": epoch, "execution_generation": turn, "admission_id": id});
        live.set("event_stream.execution", now).await?;
        owner.put("executing", &session, &turn).await?;
        let parts = owner
            .other("tui_gateway.stream_segments:TurnSegments")
            .part_of("", ())
            .await?;
        let items = (&turn, &parts);
        live.set("event_stream.turn_segments", Tuple { items })
            .await?;
        live.set("event_stream.settled_turn", Value::Null).await?;
        let payload = row.make("get", ["payload"]).await?;
        let payload = match payload {
            Some(payload) if payload.is_true().await? => json!(payload),
            _ => json!({}),
        };
        let display = owner.other("gateway.session_automation:admission_display");
        let display = display.make("", [payload]).await?;
        let stamp = owner.other("tui_gateway.stream_segments:stamp_reply_frame");
        let start = stamp.make("", (parts, "message.start", display)).await?;
        let named = json!({"event_type": "message.start"});
        live.call_named::<Value>("event_stream.publish", (&session, start), named)
            .await
    };
    live.hold("event_stream.lock", work).await?;
    owner.call::<Value>("_publish_pending", [near]).await?;
    Ok(row)
}

/// Ends a message that a check refused. The one who waits for it gets the reason, and the next message gets its turn.
async fn refuse_head(call: &Call, id: &Value, reason: &str) -> Step<bool> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let store = storage(&owner).await?;
    let named = json!({"admission_id": id});
    if let Some(before) = store.make_named("admissions.get", (), named).await?
        && is_word(&before.field("status").await?, "queued")
    {
        // When the database fails after the write, the next try must still tell the others.
        owner.call::<()>("cancel_obligations.add", [id]).await?;
    }
    let named = json!({"epoch": owner.field::<Value>("epoch").await?, "admission_id": id});
    let write = partial(&owner, [store.part("admissions.cancel").await?], named).await?;
    let row = match written(&owner, write, json!({})).await {
        Err(error) if is_a(&owner, &error, REFUSED).await? => None,
        row => row?,
    };
    let is_cancelled = match &row {
        Some(row) => {
            is_word(&row.field("status").await?, "terminal")
                && is_word(&row.field("outcome").await?, "cancelled")
        }
        None => false,
    };
    if !is_cancelled {
        owner.call::<()>("cancel_obligations.discard", [id]).await?;
        return Ok(false);
    }
    if owner.call("cancel_obligations.__contains__", [id]).await? {
        release(&owner, id, reason).await?;
        owner.call::<Value>("_settle_cancelled", (near, id)).await?;
    }
    let clean = owner.other("gateway.session_ingress_media:release_admission_media");
    let to_thread = "gateway.session_authority:asyncio.to_thread";
    owner
        .function::<Value>(to_thread, (clean, store, id))
        .await?;
    Ok(true)
}

/// What one look at the queue gave.
enum Claim<'a> {
    /// Look again at once.
    Again,
    /// The work of the chat must end.
    Stop,
    /// A row or a word, and the first message of the queue.
    Found(Live<'a>),
}

/// The looks at the queue, until there is a turn or the work must end.
struct Claims<'a> {
    owner: Live<'a>,
    near: Live<'a>,
    live: Live<'a>,
    /// The message that a check refused one time.
    conflicted: Option<Value>,
    /// The message that gets its end now, with the reason.
    refusing: Option<(Value, String)>,
    is_rechecked: Value,
    /// The seconds between two tries.
    wait: f64,
    full_wait: f64,
    has_warned: bool,
}

impl<'a> Claims<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            owner: Live::argument(call, "self"),
            near: Live::argument(call, "ref"),
            live: Live::argument(call, "live"),
            conflicted: None,
            refusing: None,
            is_rechecked: false.into(),
            wait: 0.0,
            full_wait: 0.0,
            has_warned: false,
        }
    }

    async fn next(mut self) -> Step<Option<Live<'a>>> {
        loop {
            let found = match self.claim().await {
                Ok(Claim::Again) => continue,
                Ok(Claim::Stop) => return Ok(None),
                Ok(Claim::Found(found)) => found,
                Err(error) => {
                    if self.waits(error).await? {
                        continue;
                    }
                    return Ok(None);
                }
            };
            (self.wait, self.full_wait, self.has_warned) = (0.0, 0.0, false);
            let row = found.item(0).await?;
            let word = match &row {
                Some(row) if row.is_one_of(&["builtins:str"]).await? => row.field("").await?,
                _ => Value::Null,
            };
            if word == "held" {
                // The person can lift the stop while the claim goes back.
                let first = found.item(1).await?;
                let holds = "gateway.session_authority:session_queue_hold.holds_head";
                if self
                    .owner
                    .other(holds)
                    .says("", (&self.live, first))
                    .await?
                {
                    return Ok(None);
                }
                continue;
            }
            if word != "classic_busy" {
                return Ok(Some(found));
            }
            if self.stops().await? {
                return Ok(None);
            }
            self.sleep(setting(&self.owner, "_CLAIM_RETRY_MIN_S").await?)
                .await?;
        }
    }

    async fn stops(&self) -> Step<bool> {
        self.owner
            .says("_drain_stopping", (&self.near, &self.live))
            .await
    }

    async fn sleep(&self, seconds: f64) -> Step<()> {
        let sleep = "gateway.session_authority:asyncio.sleep";
        self.owner
            .function::<Value>(sleep, [seconds])
            .await
            .map(drop)
    }

    async fn claim(&mut self) -> Step<Claim<'a>> {
        if self.refusing.is_some() {
            self.refuse().await?;
        }
        match self
            .owner
            .part_of("_claim_next", (&self.near, &self.live))
            .await
        {
            Ok(found) => Ok(Claim::Found(found)),
            Err(error) if is_a(&self.owner, &error, REFUSED).await? => self.refused(error).await,
            Err(error) => Err(error),
        }
    }

    /// Gives the message its end. An error of the database leaves it for the next try.
    async fn refuse(&mut self) -> Step<bool> {
        let Some((id, reason)) = &self.refusing else {
            return Ok(false);
        };
        let done = self
            .owner
            .says("_refuse_head", (&self.near, id, reason))
            .await?;
        self.refusing = None;
        Ok(done)
    }

    async fn refused(&mut self, error: HermesError) -> Step<Claim<'a>> {
        let (owner, near) = (&self.owner, &self.near);
        let why = reason(&error).unwrap_or_default().to_owned();
        match why.as_str() {
            "queue_held" => {
                let restore = "gateway.session_authority:session_queue_hold.restore";
                owner
                    .function::<Value>(restore, (owner, near, &self.live))
                    .await?;
                return Ok(Claim::Again);
            }
            "unknown_execution" => {
                // A turn that nobody waits for ends here. A turn of a person waits for the person.
                let clear = "gateway.session_unattended_unknown:unknown_refusal_cleared";
                let known = (owner, near, &self.is_rechecked);
                let done: Tuple<(Value, Value)> = owner.function(clear, known).await?;
                let (is_clear, is_rechecked) = done.items;
                self.is_rechecked = is_rechecked;
                if is_true(&is_clear) {
                    return Ok(Claim::Again);
                }
            }
            "admission_conflict" | "stale_hosted_task" => {
                // Only the same message that fails two times gets an end.
                let pending = owner.make("_pending_rows", [near]).await?;
                let next = "gateway.session_authority:session_queue_hold.next_queued";
                if let Some(first) = owner.made_by(next, [pending]).await?
                    && first.is_true().await?
                {
                    let [head]: [Value; 1] = values(&first, &["admission_id"]).await?;
                    if !head.is_null() && self.conflicted.as_ref() != Some(&head) {
                        self.conflicted = Some(head);
                        return Ok(Claim::Again);
                    }
                    if !head.is_null() {
                        self.refusing = Some((head, why.clone()));
                        if self.refuse().await? {
                            return Ok(Claim::Again);
                        }
                    }
                }
            }
            _ => {}
        }
        let (owner, near) = (&self.owner, &self.near);
        let check = "gateway.session_local_recovery:_refused_check";
        let check: Value = owner.function(check, [&error]).await?;
        let session = shown(&session_of(near).await?);
        tracing::warn!("Session {session} paused: {}", shown(&check));
        owner.call::<Value>("_pause", (near, why)).await?;
        Ok(Claim::Stop)
    }

    /// Waits when the database cannot work now. It is false when the work of the chat must end.
    async fn waits(&mut self, error: HermesError) -> Step<bool> {
        let broken = ["CorruptStoreError", "StoreReplaced"];
        let broken = broken.map(|name| format!("persistence.core.errors:{name}"));
        let owner = &self.owner;
        if is_a(owner, &error, &broken.each_ref().map(String::as_str)).await? {
            return Err(error);
        }
        let passes = ["builtins:OSError", "sqlite3:OperationalError"];
        if !is_store_failure(&error) && !is_a(owner, &error, &passes).await? {
            return Err(error);
        }
        if self.stops().await? {
            return Ok(false);
        }
        let session = shown(&session_of(&self.near).await?);
        let is_full = "gateway.session_authority:is_disk_full_error";
        if owner.function::<bool>(is_full, [&error]).await? {
            let wait = "gateway.session_settlement_recovery:_next_disk_full_wait";
            self.full_wait = owner.function(wait, [self.full_wait]).await?;
            let wait = self.full_wait;
            if self.has_warned {
                tracing::debug!(
                    "Session {session} still waiting on a full disk; retrying in {wait:.1}s"
                );
            } else {
                self.has_warned = true;
                let most =
                    owner.other("gateway.session_settlement_recovery:_FULL_DISK_RETRY_MAX_S");
                let most: f64 = most.call("__float__", ()).await?;
                tracing::warn!(
                    "Session {session} cannot start a turn: the state volume is full; retrying in {wait:.1}s \
                     (backing off to {most:.0}s)"
                );
            }
        } else {
            let least = setting(owner, "_CLAIM_RETRY_MIN_S").await?;
            let most = setting(owner, "_CLAIM_RETRY_MAX_S").await?;
            self.wait = (self.wait * 2.0).max(least).min(most);
            let error: String = owner.function("builtins:repr", [&error]).await?;
            let wait = self.wait;
            tracing::warn!(
                "Session {session} claim deferred by storage ({error}); retrying in {wait:.1}s"
            );
            return self.sleep(wait).await.map(|()| true);
        }
        self.sleep(self.full_wait).await.map(|()| true)
    }
}

const LOST: &[&str] = &["gateway.session_managed_worker:ManagedExecutionUnknown"];

/// Runs the turn. The answer comes with a word for its end.
async fn execute(call: &Call) -> Step<Value> {
    let owner = Live::argument(call, "self");
    let (near, live) = (Live::argument(call, "ref"), Live::argument(call, "live"));
    let row = Live::argument(call, "row");
    let session = session_of(&near).await?;
    let review = live.child("review._background_review_run").await?;
    let work = async {
        if let Some(resume) = Live::optional(call, "resume") {
            let run = "gateway.session_managed_worker:resume_managed";
            return owner.made_by(run, (&owner, &near, &row, resume)).await;
        }
        if let Some(review) = review
            && !review.says("request_done.is_set", ()).await?
        {
            let stop = "agent.background_review:cancel_background_review_for_live_turn";
            let to_thread = "gateway.session_authority:asyncio.to_thread";
            let known = (owner.other(stop), live.part("review").await?);
            owner.function::<Value>(to_thread, known).await?;
        }
        owner
            .function::<Value>("gateway.session_open:settled", [&near])
            .await?;
        let run = "gateway.session_finite:execute_finite_admission";
        owner.made_by(run, (&owner, &near, &row)).await
    };
    let done = work.await;
    let end = owner.make("executing.pop", (&session, Value::Null));
    live.hold("event_stream.lock", end).await?;
    let error = match done {
        Ok(answer) => {
            return Ok(json!(Tuple {
                items: (answer, "completed")
            }));
        }
        Err(error) if error.is_cancel() => return Err(error),
        Err(error) => error,
    };
    if !is_a(&owner, &error, LOST).await? {
        let [id]: [Value; 1] = values(&row, &["admission_id"]).await?;
        let (id, error) = (shown(&id), error.text());
        tracing::error!("Admitted turn {id} failed: {error}");
        let items = ("The admitted turn failed.", "failed");
        return Ok(json!(Tuple { items }));
    }
    let work = async {
        live.set("event_stream.execution", json!({})).await?;
        live.set("event_stream.turn_segments", Value::Null).await
    };
    live.hold("event_stream.lock", work).await?;
    for table in [
        "pending_stops",
        "pending_stop_causes",
        "pending_steers",
        "adopted",
    ] {
        owner
            .make(&format!("{table}.pop"), (&session, Value::Null))
            .await?;
    }
    let settle = owner.other("gateway.session_unattended_unknown:settle_unattended_unknown");
    if settle.says("", (&owner, &near)).await? {
        let items = (Value::Null, "settled_unknown");
        return Ok(json!(Tuple { items }));
    }
    owner
        .call::<Value>("_pause", (near, "unknown_execution"))
        .await?;
    Err(error)
}

/// The work of a chat until its queue is empty.
async fn drain(call: &Call) -> Step<()> {
    let owner = Live::argument(call, "self");
    let near = Live::argument(call, "ref");
    let session = session_of(&near).await?;
    let live = open_chat(&owner, &session).await?;
    loop {
        let known = (&near, &live);
        let Some(claimed) = owner.make("_claim_with_retry", known).await? else {
            return Ok(());
        };
        let (row, first) = (claimed.item(0).await?, claimed.item(1).await?);
        if let Some(row) = row {
            if row.is_one_of(&["builtins:bool"]).await? && !row.is_true().await? {
                continue;
            }
            live.set("pause_notified_at", Value::Null).await?;
            if !owner.says("_run_claimed", (&near, &live, row)).await? {
                return Ok(());
            }
            continue;
        }
        if first.is_some() {
            // Work of this chat outside this queue still runs. Its end starts this work again.
            return owner
                .call::<Value>("_pause", (near, "session_busy"))
                .await
                .map(drop);
        }
        live.set("pause_notified_at", Value::Null).await?;
        let end = owner.other("gateway.session_acp_lifecycle:end_idle_acp_session");
        let end = partial(&owner, (end, &owner, &session), json!({})).await?;
        tracked_write::<Value>(&owner, end, json!({})).await?;
        if live.is_on("rescan").await? {
            continue;
        }
        let close = "gateway.session_viewer_close:settle_viewer_close";
        owner.function::<Value>(close, (&owner, &session)).await?;
        if live.is_on("rescan").await? {
            continue;
        }
        let offer = "gateway.session_prompt_suggestion:retire_or_offer_at_idle";
        return owner
            .function::<Value>(offer, (&owner, near, live))
            .await
            .map(drop);
    }
}
