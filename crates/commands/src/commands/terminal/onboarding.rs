//! The first talk of a new user: `onboarding.start` and `onboarding.skip`. It is a normal chat of the app. Its record
//! in the store makes it the first talk, also after a restart: the agent gets the questions of the setup, and the first
//! message is hidden.

use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    super::step::{Explain, Step, except, is_a, lock, log_error, new, refusal},
    Params,
};
use crate::rules::{
    Call, HermesError, Rule,
    live::Live,
    macros::inner,
    values::{Dict, Plain, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    inner!(
        "gateway.session_onboarding:OnboardingRefusal.__init__",
        |call| async {
            let me = Live::argument(call, "self");
            let why = Live::argument(call, "message");
            let init = me.other("persistence.core.errors:AuthorityRefusal.__init__");
            let named = json!({"detail": why});
            init.call_named::<()>("", (&me, "onboarding_refused"), named)
                .await?;
            me.set("wire_code", Live::argument(call, "code")).await?;
            me.set("wire_message", why).await
        }
    ),
    inner!("gateway.session_onboarding:handlers", |call| async {
        let client = Live::argument(call, "connection");
        let own = super::bound(
            &client,
            &[("onboarding.start", START), ("onboarding.skip", SKIP)],
        );
        let all: Dict = client
            .function("gateway.session_setup:handlers", [&client])
            .await?;
        let mut all = Value::from(all.0);
        all["onboarding.start"] = own["onboarding.start"].clone();
        all["onboarding.skip"] = own["onboarding.skip"].clone();
        Ok(all)
    }),
    function!(
        "gateway.session_onboarding:_onboarding_connection",
        |call| { owner(Live::argument(&call, "connection")).await }
    ),
    function!(START, |call| {
        start(&Live::argument(&call, "connection"), &call).await
    })
    .in_step(),
    inner!(RETIRE, |call| async {
        let deleted = Live::argument(call, "deleted");
        let retire = "gateway.session_mutations:retire_live_sessions";
        let args = (Live::argument(call, "authority"), &deleted);
        deleted.function::<Value>(retire, args).await?;
        Ok(deleted)
    }),
    inner!(CHOOSE, |call| async {
        let store = Store::of(&Live::argument(call, "authority")).await?;
        store.choose(&Live::argument(call, "request")).await
    }),
    function!("gateway.session_onboarding:_claim_before_run", |call| {
        claim(&Live::name(&call, HERE), call.get("assume_fresh")?).await
    }),
    function!("gateway.session_onboarding:_create_chat", |call| {
        create(&Live::argument(&call, "connection")).await
    })
    .in_step(),
    inner!(
        "gateway.session_onboarding:_Discards.__init__",
        |call| async {
            let me = Live::argument(call, "self");
            me.set("lock", new("threading:Lock", (), json!({}))).await?;
            me.set("ids", new("builtins:set", (), json!({}))).await
        }
    ),
    function!("gateway.session_onboarding:_discards", |call| {
        discards(&Live::argument(&call, "authority")).await
    }),
    function!("gateway.session_onboarding:keep_from_discard", |call| {
        let id: Value = call.get("session_id")?;
        keep(&Live::argument(&call, "authority"), &id).await
    })
    .in_step(),
    function!(WAIT, |call| {
        Live::argument(&call, "discards")
            .hold("lock", async { Ok(()) })
            .await
    }),
    inner!(SETTLE, |call, stored: Value| async {
        let runs = Runs {
            store: Store::of(&Live::argument(call, "authority")).await?,
            plan: Live::argument(call, "plan"),
            chat: stored,
        };
        let request = Live::argument(call, "request");
        runs.settle(&request, &Live::argument(call, "discards"))
            .await
    }),
    function!(
        "gateway.session_onboarding:_discard_unfinished_runs",
        |call| {
            let store = Store {
                persistence: Live::argument(&call, "persistence"),
            };
            let discards = Live::argument(&call, "discards");
            let ids: Vec<Value> = call.get("stored_ids")?;
            store
                .discard(&Live::argument(&call, "db"), &ids, &discards)
                .await
        }
    ),
    function!(DELETE, |call| {
        let store = Store {
            persistence: Live::argument(&call, "persistence"),
        };
        store.delete(&call.get("old")?).await
    }),
    inner!(
        "gateway.session_onboarding:_withdraw_setup_cards",
        |call, stored_ids: Vec<Value>| async {
            let authority = Live::argument(call, "authority");
            for id in stored_ids {
                withdraw(&authority, &id).await?;
            }
            Ok(())
        }
    ),
    inner!(OPENING, |call, stored: Value| async {
        let store = Store::of(&Live::argument(call, "authority")).await?;
        store.opening(&stored).await
    }),
    inner!(RUN_ID, |call, stored: Value| async {
        let store = Store::of(&Live::argument(call, "authority")).await?;
        let record = store.record(&stored).await?;
        let id = record.and_then(|record| record.get("run_id").cloned());
        Ok(id.filter(is_true).unwrap_or_else(|| "".into()))
    }),
    function!(SKIP, |call| {
        let params: Params = call.get("params")?;
        let client = Live::argument(&call, "connection");
        skip(&client, &Live::argument(&call, "ref"), &params).await
    })
    .in_step(),
    function!("gateway.session_onboarding:arm_onboarding_turn", |call| {
        prepare_turn(&call).await
    }),
];

const HERE: &str = "gateway.session_onboarding:logger";
const START: &str = "gateway.session_onboarding:start";
const RETIRE: &str = "gateway.session_onboarding:start.<locals>.retire";
const CHOOSE: &str = "gateway.session_onboarding:_choose_run";
const WAIT: &str = "gateway.session_onboarding:keep_from_discard.<locals>.delete_finished";
const SETTLE: &str = "gateway.session_onboarding:_settle_runs";
const DELETE: &str = "gateway.session_onboarding:_discard_unfinished_runs.<locals>.delete";
const OPENING: &str = "gateway.session_onboarding:_opening_for";
const RUN_ID: &str = "gateway.session_onboarding:_run_id";
const SKIP: &str = "gateway.session_onboarding:skip";

/// The profile that has the first talk.
const PROFILE: &str = "default";
const NO_MODEL: &str = "gateway.session_onboarding:_NoModelForTheRun";
const WRITE: &str = "gateway.session_runtime_workers:tracked_write";

fn no(code: i64, why: &str) -> HermesError {
    let class = "gateway.session_onboarding:OnboardingRefusal";
    let reason = "onboarding_refused";
    HermesError::new(class, reason)
        .with("reason", reason)
        .with("field", Value::Null)
        .explain(why)
        .with("wire_code", code)
        .with("wire_message", why)
}

/// Checks the parameters of a request, as its contract says.
async fn request<'a>(any: &Live<'a>, class: &str, params: &Params) -> Step<Live<'a>> {
    let contracts = "tui_gateway.contracts.profiles_vault_complete_foreign_subagents";
    let class = any.other(&format!("{contracts}:{class}"));
    match class
        .part_of("model_validate", [Plain(json!(params))])
        .await
    {
        Err(error) if is_a(any, &error, &["pydantic:ValidationError"]).await? => {
            let why: String = any.function("builtins:str", [&error]).await?;
            Err(refusal("invalid_params").explain(why))
        }
        request => request,
    }
}

/// Runs a function in a thread, because it reads or writes files.
async fn in_thread<'a>(
    any: &Live<'a>,
    name: &str,
    args: impl serde::Serialize,
) -> Step<Option<Live<'a>>> {
    let function = new("functools:partial", (any.other(name),), json!({}));
    let mut all = vec![function];
    if let Value::Array(args) = json!(args) {
        all.extend(args);
    }
    any.other("asyncio:to_thread").make("", all).await
}

/// The connection of the same client to the profile that has the first talk.
async fn owner(client: Live<'_>) -> Step<Live<'_>> {
    let owner = client.make("_sibling_for", [PROFILE]).await?;
    Ok(owner.unwrap_or(client))
}

async fn start(client: &Live<'_>, call: &Call) -> Step<Value> {
    let params: Params = call
        .get("params")
        .ok_or_else(|| refusal("invalid_params"))?;
    let wish = request(client, "OnboardingStartParams", &params).await?;
    let own = owner(client.clone()).await?;
    if !own.same(client).await? {
        // The request came in with the settings of the other profile.
        let scope = client.other("gateway.session_authorities:owner_scope");
        let again = async {
            let start = client.other(START);
            start
                .call("", (&own, client.given("ref"), Plain(json!(params))))
                .await
        };
        return scope
            .within("", [own.part("authority").await?], again)
            .await;
    }
    if !client
        .call::<bool>("actor.capabilities.__contains__", ["session:create"])
        .await?
    {
        return Err(refusal("permission_denied"));
    }
    let authority = client.part("authority").await?;
    // Two windows that start at the same time get one chat with one first message.
    let lock = lock(&authority, "_onboarding_start_lock").await?;
    lock.hold("", begin(client, &authority, &wish)).await
}

async fn begin(client: &Live<'_>, authority: &Live<'_>, wish: &Live<'_>) -> Step<Value> {
    authority.set("_sessionless_setup_migrated", false).await?;
    let plan = in_thread(authority, CHOOSE, (authority, wish)).await?;
    let plan = plan.ok_or_else(|| refusal("invalid_params"))?;
    let known: Value = plan.call("get", ["stored"]).await?;
    let is_old = is_true(&known);
    let id: Value = if is_old {
        known
    } else {
        client
            .function("gateway.session_onboarding:_create_chat", [client])
            .await?
    };
    let replaced: Vec<Value> = plan.call("get", ["replaced"]).await?;
    let all = discards(authority).await?;
    if wish.field("fresh_launch").await? {
        let mut unseen = Vec::new();
        for id in &replaced {
            let live = authority.make("sessions.get", [id]).await?;
            let is_seen = match live {
                Some(live) => is_true(&live.field("subscribers").await?),
                None => false,
            };
            if !is_seen {
                unseen.push(id);
            }
        }
        all.call::<()>("ids.update", [unseen]).await?;
    }
    let settle = (authority.other(SETTLE), authority, wish, &plan, &id, &all);
    let settle = new("functools:partial", settle, json!({}));
    let retire = authority
        .callback(RETIRE, json!({"authority": authority}), &["deleted"])
        .await?;
    let deleted = authority
        .function::<Vec<Value>>(WRITE, (authority, settle, retire))
        .await;
    all.call::<()>("ids.difference_update", [&replaced]).await?;
    let deleted = deleted?;
    if !plan.call::<Value>("get", ["claimed"]).await?.is_null() {
        in_thread(
            authority,
            "hermes_cli.free_tier_bootstrap:refresh_record",
            (),
        )
        .await?;
    }
    let kept: Vec<_> = replaced.iter().filter(|id| !deleted.contains(id)).collect();
    let close = "gateway.session_onboarding:_withdraw_setup_cards";
    authority.function::<()>(close, (authority, kept)).await?;
    let chat = (authority.field::<Value>("profile_id").await?, &id);
    let chat = new("gateway.session_contract:SessionRef", chat, json!({}));
    client.call::<Value>("resume", (&chat, json!({}))).await?;
    let read = async |name| match in_thread(authority, name, (authority, &id)).await? {
        Some(text) => text.field::<Value>("").await,
        None => Ok(Value::Null),
    };
    let opening = if is_old {
        plan.call("get", ["opening"]).await?
    } else {
        read(OPENING).await?
    };
    if !opening.is_null() {
        let run = read(RUN_ID).await?;
        let run = if is_true(&run) { &run } else { &id };
        let run = run.as_str().unwrap_or_default();
        let message = json!({
            "session_id": id, "text": opening, "display_kind": "hidden",
            "submission_id": format!("onboarding-opening:{run}"),
        });
        client.call::<Value>("submit", (chat, message)).await?;
    }
    let run = read(RUN_ID).await?;
    Ok(json!({"session_id": id, "stored_session_id": id, "resumed": is_old, "run_id": run}))
}

/// Puts the wish of the app for a run on the disk before it takes the free trial. So the first talk comes also when the
/// gateway ends in between.
async fn claim<'a>(any: &Live<'a>, is_fresh: Value) -> Step<Option<Live<'a>>> {
    let no_model = |why: &str| Err(HermesError::new(NO_MODEL, why));
    let is = async |name| {
        any.function::<Value>(name, ())
            .await
            .map(|answer| is_true(&answer))
    };
    if !is("hermes_cli.anon_auth:on_local_desktop_backend").await? {
        return no_model("First-run onboarding starts only in the Desktop app on this machine.");
    }
    any.function::<Value>("hermes_cli.onboarding_run:set_run", [true])
        .await?;
    let take = any.other("hermes_cli.welcome_trial:claim_desktop_free_tier");
    let claimed = take
        .make_named("", (), json!({"assume_fresh": is_fresh}))
        .await?;
    if claimed.is_none()
        && !is("hermes_cli.anon_auth:free_inference_active").await?
        && !is("hermes_cli.welcome_trial:provider_configured").await?
    {
        return no_model("The welcome trial is not available here, and no provider is set up.");
    }
    Ok(claimed)
}

async fn create(client: &Live<'_>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let transport = client.part("transport").await?;
    let is_app = transport.known_field::<Value>("desktop_local").await?;
    let named = json!({
        "client_local": client.child("native_owner").await?, "desktop_local": is_app.unwrap_or(false.into()),
    });
    let wish = json!({"source": "gui", "request_id": Uuid::new_v4().simple().to_string()});
    let stage = authority.other("gateway.session_local:stage_local_session");
    let args = (&authority, client.child("actor").await?, wish);
    let staged = stage.part_of_named("", args, named).await?;
    let policy = staged.make("get", ["policy"]).await?;
    let model = match policy {
        Some(policy) if policy.is_true().await? => policy.call("get", ["model"]).await?,
        _ => Value::Null,
    };
    if !is_true(&model) {
        return Err(no(5080, "No model is set up to run onboarding on."));
    }
    let store = Store::of(&authority).await?;
    let named = json!({"epoch": authority.field::<Value>("epoch").await?, "receipt": staged});
    let commit = (
        authority.other("gateway.session_local:commit_local_session"),
        store.persistence,
    );
    let commit = new("functools:partial", commit, named);
    authority
        .function::<Value>(WRITE, (&authority, commit))
        .await?;
    let id: Value = staged.call("__getitem__", ["session_id"]).await?;
    let restore = "gateway.session_local_recovery:restore_local_session";
    let live = authority
        .other(restore)
        .part_of("", (&authority, id))
        .await?;
    live.field("session_id").await
}

/// The chats that a new start is about to delete. A window that opens one of them takes it back.
async fn discards<'a>(authority: &Live<'a>) -> Step<Live<'a>> {
    if let Some(all) = authority.child("_onboarding_discards").await? {
        return Ok(all);
    }
    let all = authority
        .other("gateway.session_onboarding:_Discards")
        .part_of("", ())
        .await?;
    authority.set("_onboarding_discards", &all).await?;
    Ok(all)
}

/// Keeps a chat that a window opens now. A delete that already runs holds the lock, and then a thread waits for its
/// end. The answer says whether it waited: what the caller read before can be old then.
async fn keep(authority: &Live<'_>, id: &Value) -> Step<bool> {
    let Some(all) = authority.child("_onboarding_discards").await? else {
        return Ok(false);
    };
    let mut has_waited = false;
    while all.call("ids.__contains__", [id]).await? {
        if all
            .call_named("lock.acquire", (), json!({"blocking": false}))
            .await?
        {
            let kept = all.call::<()>("ids.discard", [id]).await;
            all.call::<()>("lock.release", ()).await?;
            return kept.map(|()| has_waited);
        }
        let wait = all.callback(WAIT, json!({"discards": &all}), &[]).await?;
        all.function::<Value>("asyncio:to_thread", [wait]).await?;
        has_waited = true;
    }
    Ok(has_waited)
}

/// Closes the card that waits in a chat whose first talk ended.
async fn withdraw(authority: &Live<'_>, id: &Value) -> Step<()> {
    if let Some(live) = authority.make("sessions.get", [id]).await? {
        let close = "gateway.session_server_requests:withdraw";
        let events = live.child("event_stream").await?;
        authority
            .function::<Value>(close, (events, id, "setup_beat"))
            .await?;
    }
    Ok(())
}

/// The records of the first talks.
struct Store<'a> {
    persistence: Live<'a>,
}

impl<'a> Store<'a> {
    async fn of(authority: &Live<'a>) -> Step<Self> {
        let find = authority.other("gateway.session_persistence:authority_persistence");
        let persistence = find.part_of("", [authority]).await?;
        Ok(Self { persistence })
    }

    fn records(&self, name: &str) -> Live<'a> {
        self.persistence
            .other(&format!("agent.onboarding_record:{name}"))
    }

    fn named(&self) -> Value {
        json!({"persistence": self.persistence})
    }

    async fn record(&self, id: &Value) -> Step<Option<Params>> {
        let load = self.records("load");
        load.call_named("", (&self.persistence, id), self.named())
            .await
    }

    async fn facts(&self, record: &Params) -> Step<Live<'a>> {
        let facts = record.get("facts").cloned().unwrap_or_default();
        let facts_of = self
            .persistence
            .other("session_rules.onboarding_flow:Facts");
        facts_of.part_of("from_stored", [Plain(facts)]).await
    }

    async fn has_messages(&self, id: &Value) -> Step<bool> {
        match self.persistence.make("sessions.get", [id]).await? {
            Some(row) => Ok(is_true(&row.field("message_count").await?)),
            None => Ok(false),
        }
    }

    async fn first_message(&self, facts: &Live<'_>) -> Step<Value> {
        self.persistence
            .function("agent.onboarding_text:opening_prompt", [facts])
            .await
    }

    /// Goes on with the talk that is open, or makes the plan for a new one. When the trial is refused (5079) or
    /// blocked with no other model (5080), there is no chat, and the next start tries again.
    async fn choose(&self, wish: &Live<'_>) -> Step<Value> {
        let Self { persistence } = self;
        let find = self.records("open_session_ids");
        let ids = find.part_of_named("", [persistence], self.named()).await?;
        let ids: Vec<Value> = persistence.function("builtins:list", [ids]).await?;
        let is_again: bool = wish.field("rerun").await?;
        let is_new = is_again || wish.field("fresh_launch").await?;
        let known = ids.first().filter(|_| !is_new);
        if let Some(id) = known
            && let Some(record) = self.record(id).await?
        {
            let facts = self.facts(&record).await?;
            let opening = if self.has_messages(id).await? {
                Value::Null
            } else {
                self.first_message(&facts).await?
            };
            let others: Vec<_> = ids.iter().filter(|other| *other != id).collect();
            return Ok(json!({
                "stored": id, "open_ids": ids, "claimed": null, "facts": facts, "opening": opening,
                "replaced": others,
            }));
        }
        let named = json!({
            "facts_source": wish.field::<Value>("facts_source.value").await?,
            "locale": wish.field::<Value>("locale").await?,
        });
        let facts = persistence.other("agent.onboarding_facts:read_facts");
        let facts = facts.make_named("", (), named).await?;
        let claimed = if is_again {
            None
        } else {
            self.claimed(wish).await?
        };
        Ok(json!({
            "stored": null, "open_ids": ids, "claimed": claimed, "facts": facts, "opening": null, "replaced": ids,
        }))
    }

    async fn claimed(&self, wish: &Live<'_>) -> Step<Option<Live<'a>>> {
        let claim = self
            .persistence
            .other("gateway.session_onboarding:_claim_before_run");
        let named = json!({"assume_fresh": wish.field::<Value>("assume_fresh").await?});
        let error = match claim.make_named("", (), named).await {
            Err(error) => error,
            claimed => return claimed,
        };
        let why = error.text();
        let any = &self.persistence;
        if is_a(any, &error, &["hermes_cli.auth_constants:AuthError"]).await? {
            tracing::info!("onboarding.start: welcome trial not claimed: {why}");
            return Err(no(5079, &why).because(&error));
        }
        if error.is(NO_MODEL) {
            tracing::info!("onboarding.start: no chat opened: {why}");
            return Err(no(5080, &why).because(&error));
        }
        Err(error)
    }

    async fn opening(&self, id: &Value) -> Step<Value> {
        if self.has_messages(id).await? {
            return Ok(Value::Null);
        }
        match self.record(id).await? {
            Some(record) => self.first_message(&self.facts(&record).await?).await,
            None => Ok(Value::Null),
        }
    }

    /// Ends the talk of a chat for this reason.
    async fn end(&self, id: &Value, why: &str) -> Value {
        let end = new("session_rules.onboarding_flow:End", [why], json!({}));
        let args = (self.records("advance"), &self.persistence, id, end);
        new("functools:partial", args, self.named())
    }

    /// Deletes the talks that the app did not finish before it closed. A window can take a chat back, and a chat with a
    /// turn that still writes refuses the delete. Both stay, and their talks end as replaced.
    async fn discard(&self, db: &Live<'_>, ids: &[Value], discards: &Live<'_>) -> Step<Vec<Value>> {
        let mut deleted = Vec::new();
        for id in ids {
            let delete = async {
                if !discards.call::<bool>("ids.__contains__", [id]).await? {
                    return Ok(false);
                }
                let known = json!({"persistence": self.persistence, "old": id});
                let delete = self.persistence.callback(DELETE, known, &[]).await?;
                let work = self.records("delete_chat");
                let done = work
                    .call_named::<Value>("", (db, id, delete), self.named())
                    .await;
                match except(done)? {
                    Ok(done) => Ok(is_true(&done)),
                    Err(error) => {
                        let id = id.as_str().unwrap_or_default();
                        let line =
                            format!("onboarding.start could not delete unfinished chat {id}");
                        let module = "gateway.session_onboarding";
                        log_error(&self.persistence, module, "error", &line, &error).await?;
                        Ok(false)
                    }
                }
            };
            if discards.hold("lock", delete).await? {
                deleted.push(id.clone());
            }
        }
        Ok(deleted)
    }

    /// Deletes a chat, as `session.delete` does.
    async fn delete(&self, id: &Value) -> Step<bool> {
        let Self { persistence } = self;
        let home = persistence.part("scope.profile_dir").await?;
        let folder = home.part_of("__truediv__", ["sessions"]).await?;
        let media = persistence.other("gateway.session_ingress_media:native_inputs_root");
        let media = new("builtins:str", [media.part_of("", ()).await?], json!({}));
        let named = json!({"refuse_guarded": true, "media_root": media});
        let removed = persistence
            .make_named("sessions.delete", [id], named)
            .await?;
        let after = persistence.other("session_retention:after_sessions_removed");
        let named = json!({"reason": "delete", "primary": id, "sessions_dir": folder});
        after
            .call_named::<Value>("", (persistence, home, &removed), named)
            .await?;
        match removed {
            Some(removed) => removed.is_true().await,
            None => Ok(false),
        }
    }
}

struct Runs<'a> {
    store: Store<'a>,
    plan: Live<'a>,
    chat: Value,
}

impl Runs<'_> {
    /// Writes the record of the new talk, and ends all others. Only one is open at a time. The new one is there before
    /// the others end, so the note that the app needs a first talk does not go away in between.
    async fn settle(&self, wish: &Live<'_>, discards: &Live<'_>) -> Step<Vec<Value>> {
        let Self { store, plan, chat } = self;
        let persistence = &store.persistence;
        let is_new = plan.call::<Value>("get", ["stored"]).await?.is_null();
        if is_new {
            // The first turn already sees the record, and gives the agent the tools of the setup.
            let facts = plan.make("get", ["facts"]).await?;
            let args = (persistence, chat, facts);
            store
                .records("start")
                .call_named::<Value>("", args, store.named())
                .await?;
        }
        let replaced: Vec<Value> = plan.call("get", ["replaced"]).await?;
        let mut deleted: Vec<Value> = Vec::new();
        if wish.field("fresh_launch").await? {
            let discard = persistence.other("gateway.session_onboarding:_discard_unfinished_runs");
            let args = (persistence, &replaced, discards);
            deleted = discard.call_named("", args, store.named()).await?;
        }
        for id in replaced.iter().filter(|id| !deleted.contains(id)) {
            let end = store.end(id, "replaced").await;
            persistence
                .function::<Value>("operator:call", [end])
                .await?;
        }
        if is_new {
            // A new start keeps the title of the chat that it deleted.
            let title = persistence.other("agent.onboarding_text:CHAT_TITLE");
            let title: Value = persistence
                .call("sessions.next_title_in_lineage", [title])
                .await?;
            persistence
                .call::<Value>("sessions.set_title", (chat, title))
                .await?;
        }
        Ok(deleted)
    }
}

async fn skip(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let wish = request(client, "OnboardingSkipParams", params).await?;
    if !is_true(&wish.field("session_id").await?) {
        return Err(refusal("invalid_params"));
    }
    let authority = client.part("authority").await?;
    let args = (client.child("actor").await?, chat, "session:control");
    authority.call::<Value>("authorize", args).await?;
    let store = Store::of(&authority).await?;
    let id: Value = chat.field("session_id").await?;
    let last: Value = store.persistence.call("lineage.tip", [&id]).await?;
    if store.record(&last).await?.is_none() {
        return Ok(json!({"skipped": false}));
    }
    let end = store.end(&id, "skipped").await;
    let step = authority
        .other(WRITE)
        .part_of("", (&authority, end))
        .await?;
    // The one that asked the question of the card reads the record when it wakes.
    withdraw(&authority, &id).await?;
    let is_done: Value = step.call("result.get", ["skipped_all"]).await?;
    Ok(json!({"skipped": is_true(&is_done)}))
}

/// What a turn of the first talk gets besides the message: a note about the card that is closed, and the first answer.
async fn prepare_turn(call: &Call) -> Step<Option<Live<'_>>> {
    let agent = Live::argument(call, "agent");
    let owner: Option<Tuple<Vec<Value>>> = call.get("owner");
    let session = |name: &str| agent.other(&format!("agent.onboarding_session:{name}"));
    let Some(id) = owner.and_then(|owner| owner.items.get(1).cloned()) else {
        return Ok(None);
    };
    if !session("builds_onboarding")
        .call::<bool>("", [&agent])
        .await?
    {
        return Ok(None);
    }
    let authority = agent.given("owner").item(0).await?;
    let live = match authority {
        Some(authority) => authority.make("sessions.get", [&id]).await?,
        None => None,
    };
    let is_waiting = match live {
        Some(live) => {
            let waiting = agent.other("gateway.session_server_requests:waiting");
            waiting
                .call("", (live.child("event_stream").await?, id, "setup_beat"))
                .await?
        }
        None => Value::from(false),
    };
    let history = agent.given("history");
    let is_empty = !history.is_true().await?;
    let named = json!({"history_empty": is_empty, "card_waiting": is_waiting});
    let note = session("onboarding_turn_note")
        .make_named("", [&agent], named)
        .await?;
    session("append_turn_note")
        .call::<Value>("", (&agent, note))
        .await?;
    session("onboarding_prelude")
        .make("", (agent, history))
        .await
}
