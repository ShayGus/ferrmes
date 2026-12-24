//! A timed job asks for its run at the program that owns the profile. The job gives only its name, and never its rules.

use serde_json::{Value, json};

use super::super::tools::{bound, has_only, off_loop, refusal, storage, text_of, tracked_write};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::{Dictionary, field},
    },
    busy::{NONE, made},
    python::{json_dumps, parse, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Set, Tuple, is_true, is_word},
    },
    turn::tools::{attributes, inside, tell},
};

const OWNERS: &str = "gateway.session_cron:_owners";
const EXECUTION: &str = "gateway.session_cron:_execution";
const SUBJECT: &str = "gateway.session_cron:CRON_PRINCIPAL_ID";
const ACTOR: &str = "gateway.session_cron:SessionActor";
const REQUEST: &str = "gateway.session_cron:cron_request_id";
const CHAT_ID: &str = "persistence.authority.bindings:local_session_id";
const RESTORE: &str = "gateway.session_local_recovery:restore_local_session";
const SAME_OWNER: &str = "gateway.owner_identity:same_owner";
const READ: &str = "gateway.session_cron:_read_admission";
const OPERATION: &str = "gateway.session_cron:operation";
const LOCAL_APPS: &str = "gateway.session_local_recovery:local_adapter_map";
const LOCAL: &str = "gateway.config:Platform.LOCAL";
/// The small function that Python calls in the thread for the database.
const ADMIT: &str = "gateway.session_cron:operation.<locals>.<lambda>";
const JOB: &[&str] = &["job_id", "request_id", "extra_prompt"];
const RIGHTS: [&str; 3] = ["session:create", "session:submit", "session:control"];
const OWN: &[&str] = &[
    "authority",
    "actor",
    "store",
    "connection",
    "source",
    "policy",
    "ref",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!("gateway.session_cron:bind_owner", |call| async {
        let owner = Live::argument(call, "authority");
        let program = made("gateway.session_cron:os.getpid", &NONE);
        let r#loop = made("asyncio:get_running_loop", &NONE);
        let row = Tuple {
            items: (program, &owner, r#loop),
        };
        owner
            .other(OWNERS)
            .put("", home_of(&owner).await?, row)
            .await
    })
    .keeps(OWN),
    flow!("gateway.session_cron:unbind_owner", |call| async {
        let owner = Live::argument(call, "authority");
        let (home, all) = (home_of(&owner).await?, owner.other(OWNERS));
        let Some(known) = all.make("get", [&home]).await? else {
            return Ok(());
        };
        if must(known.item(1).await?)?.same(&owner).await? {
            tell(&all, "__delitem__", [home]).await?;
        }
        Ok(())
    })
    .keeps(OWN),
    flow!(
        "gateway.session_cron:owner_for_home",
        |call, home: Value| async {
            let all = Live::name(call, OWNERS);
            let path = all.other("pathlib:Path").part_of("", [home]).await?;
            let path: Value = path.call("resolve", ()).await?;
            let Some(known) = all.make("get", [path]).await? else {
                return Ok(None);
            };
            // After a fork the entry belongs to the other program.
            let own: Value = all.function("gateway.session_cron:os.getpid", ()).await?;
            if known.call::<Value>("__getitem__", [0]).await? != own {
                return Ok(None);
            }
            let [owner, r#loop] = [known.item(1).await?, known.item(2).await?];
            let r#loop = must(r#loop)?;
            let is_over: bool = r#loop.call("is_closed", ()).await?;
            Ok((!is_over).then_some(Tuple {
                items: (owner, r#loop),
            }))
        }
    ),
    flow!(
        "gateway.session_cron:_admit_local_delivery",
        |call, chat_id: Value, text: Value, metadata: Value| async {
            let owner = Live::argument(call, "authority");
            let scope = owner.other("gateway.session_authorities:owner_scope");
            let chat = Delivery {
                owner: &owner,
                chat: &chat_id,
            };
            scope.within("", [&owner], chat.admit(text, metadata)).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_cron:deliver_to_local_chat",
        |call, home: Value, chat_id: Value, text: Value, diagnostic: Value| async {
            deliver(
                &Live::name(call, OWNERS),
                home,
                &chat_id,
                text,
                is_true(&diagnostic),
            )
            .await
        }
    ),
    flow!("gateway.session_cron:current_execution", |call| async {
        Live::name(call, EXECUTION).make("get", ()).await
    }),
    flow!(
        "gateway.session_cron:bind_execution",
        |call, session_id: Value, job_id: Value, execution_id: Value| async {
            let owner = Object::argument("authority");
            let row = Tuple {
                items: (owner, session_id, job_id, execution_id),
            };
            Live::name(call, EXECUTION).make("set", [row]).await
        }
    )
    .keeps(OWN),
    flow!("gateway.session_cron:_actor", |call| async {
        let owner = Live::argument(call, "authority");
        actor_of(&owner, Live::optional(call, "actor")).await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_cron:_create",
        |call, params: Dictionary| async {
            let (owner, actor) = (
                Live::argument(call, "authority"),
                Live::argument(call, "actor"),
            );
            create(&owner, &actor, params).await
        }
    )
    .keeps(OWN),
    flow!(OPERATION, |call, name: Value, params: Dictionary| async {
        let owner = Live::argument(call, "authority");
        let actor = must(actor_of(&owner, Live::optional(call, "actor")).await?)?;
        // A program that gave the profile away must not touch it.
        let serves = "gateway.session_authorities:require_serving";
        owner.function::<Value>(serves, [&owner]).await?;
        let step = Operation {
            owner: &owner,
            actor: &actor,
        };
        match name.as_str() {
            Some("recover") => step.recover(params).await.map(|state| json!(state)),
            Some("submit") => step.submit(params).await,
            name => step.look(name, params).await,
        }
    })
    .keeps(OWN),
    inner!(ADMIT, |call,
                   prompt: Value,
                   subject: Value,
                   request_id: Value| async {
        let owner = Live::argument(call, "authority");
        let store = Live::argument(call, "store");
        let named = json!({
            "epoch": inside(&owner, "epoch"),
            "principal_id": subject,
            "session_id": Object::argument("ref.session_id"),
            "request_id": request_id,
            "payload": {"text": prompt},
            "gate": owner.make("gate_refusal", ()).await?,
        });
        let row = store.part_of_named("admissions.admit", (), named).await?;
        let shape = "gateway.session_authority:admission_row";
        owner.made_by(shape, [row.item(0).await?]).await
    })
    .keeps(OWN),
    flow!(
        READ,
        |call, admission_id: Value, with_result: Value| async {
            let store = Live::argument(call, "store");
            let row = json!({"admission_id": admission_id});
            let row = store.make_named("admissions.get", (), row).await?;
            let shape = "gateway.session_authority:admission_row";
            let row: Option<Dictionary> = store.function(shape, [row]).await?;
            let is_over = |row: &Dictionary| is_word(&row.value("status"), "terminal");
            let saved = if is_true(&with_result) && row.as_ref().is_some_and(is_over) {
                let read = "gateway.session_results:admission_result";
                store.made_by(read, (&store, admission_id)).await?
            } else {
                None
            };
            Ok(Tuple {
                items: (row, saved),
            })
        }
    )
    .keeps(OWN),
    flow!("gateway.session_cron:_cancellations", |call| async {
        cancellations(&Live::argument(call, "authority")).await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_cron:rpc",
        |call, name: Value, params: Value| async {
            let connection = Live::argument(call, "connection");
            let [owner, actor] = ["authority", "actor"].map(|name| inside(&connection, name));
            let args = (owner, name, params, actor);
            Live::name(call, OPERATION).call::<Value>("", args).await
        }
    )
    .keeps(OWN),
];

/// The folder of the profile that this owner serves.
async fn home_of(owner: &Live<'_>) -> Done<Value> {
    storage(owner).await?.field("scope.profile_dir").await
}

/// The stops that people asked for. A stop can come before the run is ready for it.
pub(super) async fn cancellations<'a>(owner: &Live<'a>) -> Done<Live<'a>> {
    const NAME: &str = "_cron_cancellations";
    if let Some(all) = owner.child(NAME).await? {
        return Ok(all);
    }
    let all = owner.other("builtins:dict").part_of("", ()).await?;
    owner.set(NAME, &all).await?;
    Ok(all)
}

/// Who asks. The jobs belong to the profile, so the same run from two places counts once.
async fn actor_of<'a>(owner: &Live<'a>, actor: Option<Live<'a>>) -> Done<Option<Live<'a>>> {
    let profile: Value = owner.field("profile_id").await?;
    let (rights, transport) = match actor {
        None => {
            let rights = RIGHTS.into_iter().chain(["session:read"]);
            let items = rights.map(Value::from).collect();
            (
                Set {
                    items,
                    is_frozen: true,
                },
                "cron-ticker".into(),
            )
        }
        Some(actor) => {
            if actor.field::<Value>("profile_id").await? != profile {
                return Err(refusal("profile_mismatch"));
            }
            let rights: Set<Value> = actor.field("capabilities").await?;
            if !RIGHTS
                .iter()
                .all(|right| rights.items.iter().any(|own| own == right))
            {
                return Err(refusal("permission_denied"));
            }
            (rights, actor.field::<Value>("transport_id").await?)
        }
    };
    let new = (Object::name(SUBJECT), profile, rights, transport);
    owner.made_by(ACTOR, new).await
}

/// A result that goes into a chat of the desktop or the terminal.
struct Delivery<'a, 'b> {
    owner: &'b Live<'a>,
    chat: &'b Value,
}

/// Whether a chat is one of the desktop or the terminal, and not one of an app.
async fn is_local(source: Option<&Live<'_>>) -> Done<bool> {
    let Some(source) = source else {
        return Ok(true);
    };
    Ok(is_word(&source.field("platform").await?, "local"))
}

impl Delivery<'_, '_> {
    /// Opens the chat if it is closed, and puts the result into its queue.
    async fn admit(&self, text: Value, metadata: Value) -> Done<Value> {
        let Self { owner, chat } = self;
        let route = |name: &str| owner.other(&format!("gateway.session_route_recovery:{name}"));
        let live = owner.make("sessions.get", [chat]).await?;
        let source = match &live {
            Some(live) => live.child("source").await?,
            None => None,
        };
        if live.is_none() && route("mountable").says("", (owner, chat)).await? {
            // The chat of an app is not open after a restart.
            tell(&route("restore_routed_session"), "", (owner, chat)).await?;
        } else if is_local(source.as_ref()).await? {
            tell(&owner.other(RESTORE), "", (owner, chat)).await?;
        }
        let open = owner.part_of("sessions.__getitem__", [chat]).await?;
        let source = open.child("source").await?;
        let run = owner.part("runner").await?;
        let adapter = if is_local(source.as_ref()).await? {
            made(
                "operator:getitem",
                &(made(LOCAL_APPS, &[owner]), Object::name(LOCAL)),
            )
        } else {
            json!(run.make("_adapter_for_source", [&source]).await?)
        };
        let admit = "gateway.session_automation:admit_route_wake";
        let args = (&run, adapter, &source, text, "cron", metadata);
        owner.function(admit, args).await
    }
}

/// Puts the result of a job into the history of a local chat. The text says why it did not work.
async fn deliver(
    near: &Live<'_>,
    home: Value,
    chat: &Value,
    text: Value,
    is_check: bool,
) -> Done<Option<String>> {
    let find = "gateway.session_cron:owner_for_home";
    let shown = str_of(chat);
    let Some(known) = near.made_by(find, [home]).await? else {
        return Ok(Some(format!(
            "local chat {shown}: no gateway in this process owns its session"
        )));
    };
    let named = if is_check {
        json!({"notification_category": "diagnostic"})
    } else {
        json!({})
    };
    let (owner, r#loop) = (known.item(0).await?, known.item(1).await?);
    let admit = "gateway.session_cron:_admit_local_delivery";
    let work = async {
        let admit = near.other(admit);
        let work = admit.later("", (owner, chat, text, named)).await?;
        let start = near.other("asyncio:run_coroutine_threadsafe");
        let done = must(start.later("", (work, r#loop)).await?)?;
        done.call_named::<Value>("result", (), json!({"timeout": 60}))
            .await
    };
    let refused = &[
        "persistence.core.errors:AuthorityRefusal",
        "builtins:KeyError",
        "builtins:TimeoutError",
    ];
    match work.await {
        Err(error) if is_a(near, &error, refused).await? => {
            let error: String = near.function("builtins:repr", [&error]).await?;
            Ok(Some(format!(
                "local chat {shown}: delivery not confirmed: {error}"
            )))
        }
        taken => Ok((!is_true(&taken?)).then(|| {
            format!("local chat {shown}: delivery refused: the chat has no committed route")
        })),
    }
}

/// The questions of the program that starts a job.
struct Operation<'a, 'b> {
    owner: &'b Live<'a>,
    actor: &'b Live<'a>,
}

/// What a job must send: its name, the id of this run and more words for the agent.
struct Ask {
    job: String,
    run: String,
    prompt: Value,
}

impl Ask {
    fn of(values: &Dictionary) -> Done<Self> {
        let prompt = values.value("extra_prompt");
        let parts = (text_of(values, "job_id"), text_of(values, "request_id"));
        match parts {
            (Some(job), Some(run))
                if has_only(values, JOB) && (prompt.is_null() || prompt.is_string()) =>
            {
                Ok(Self { job, run, prompt })
            }
            _ => Err(refusal("invalid_params")),
        }
    }
}

impl<'a> Operation<'a, '_> {
    /// The run of a job, for a program that lost the answer to its first question.
    async fn recover(&self, params: Dictionary) -> Done<Dictionary> {
        let Self { owner, actor } = self;
        let ask = Ask::of(&params)?;
        let request: Value = owner.function(REQUEST, (&ask.job, &ask.run)).await?;
        let subject: Value = actor.field("subject").await?;
        let ids = (Object::argument("authority.profile_id"), &subject, &request);
        let chat: Value = owner.function(CHAT_ID, ids).await?;
        let list = storage(owner).await?.part("admissions.list").await?;
        let named = json!({"session_id": chat, "pending_only": false});
        let rows = owner
            .other("asyncio:to_thread")
            .part_of_named("", [list], named)
            .await?;
        let mut found = None;
        for row in rows.items().await? {
            let [id, principal] = attributes(&row, ["request_id", "principal_id"]).await?;
            if id == request && owner.function(SAME_OWNER, (principal, &subject)).await? {
                found = Some(row.field::<Value>("admission_id").await?);
                break;
            }
        }
        let Some(admission) = found else {
            return self.missing(&ask).await;
        };
        let place = json!({"session_id": chat, "admission_id": admission});
        let args = (owner, "status", place, actor);
        let mut state: Dictionary = owner.other(OPERATION).call("", args).await?;
        tell(&owner.other(RESTORE), "", (owner, &chat)).await?;
        let app = (made(LOCAL_APPS, &[owner]), Object::name(LOCAL));
        let app = must(owner.made_by("operator:getitem", app).await?)?;
        let policy = app.part_of("policies.__getitem__", [&chat]).await?;
        let frozen = request_of(&policy).await?;
        if frozen.value("extra_prompt") != ask.prompt {
            return Err(refusal("admission_conflict"));
        }
        state.put("job", frozen.value("cron_job"));
        state.put("session_id", chat);
        state.put("admission_id", admission);
        Ok(state)
    }

    /// The answer for a run that nobody admitted. The word in the file of the job proves that this owner sees the same
    /// files as the program that asks.
    async fn missing(&self, ask: &Ask) -> Done<Dictionary> {
        let mut state = Dictionary::default();
        state.put("status", "missing");
        state.put("result", Value::Null);
        let path = "cron.scheduler_authority:journal_path";
        let path = self
            .owner
            .other(path)
            .part_of("", (&ask.job, &ask.run))
            .await?;
        let path = path.part_of("with_suffix", [".pregate"]).await?;
        let read = json!({"encoding": "utf-8-sig"});
        match path.call_named::<String>("read_text", (), read).await {
            Err(error) if is_a(self.owner, &error, &["builtins:OSError"]).await? => {}
            word => {
                let word = word?;
                if !word.is_empty() {
                    state.put("consumes_prepared", word);
                }
            }
        }
        Ok(state)
    }

    /// Takes a new run into the queue of its chat.
    async fn submit(&self, params: Dictionary) -> Done<Value> {
        let Self { owner, actor } = self;
        owner.call::<Value>("_require_admission_open", ()).await?;
        // The job and the settings belong to the profile of the owner.
        let scope = owner.other("gateway.session_authorities:owner_scope");
        let prompt = params.some("extra_prompt").cloned();
        let create = owner.made_by("gateway.session_cron:_create", (owner, actor, params));
        let made = must(scope.within("", [owner], create).await?)?;
        let request: Value = made.call("__getitem__", [1]).await?;
        let mut place = must(made.item(0).await?)?;
        let class = Object::name("builtins:dict");
        if owner
            .function("builtins:isinstance", (&place, class))
            .await?
        {
            let store = storage(owner).await?;
            let commit = json!({
                (NEW.as_str()): "functools:partial",
                "args": [Object::name("gateway.session_local:commit_local_session"), store],
                "named": {"epoch": inside(owner, "epoch"), "receipt": place},
            });
            tracked_write(owner, commit, json!({})).await?;
            let chat: Value = place.call("__getitem__", ["session_id"]).await?;
            place = must(owner.made_by(RESTORE, (owner, chat)).await?)?;
        }
        let known = json!({
            "authority": owner,
            "store": storage(owner).await?,
            "ref": place,
            "prompt": prompt.unwrap_or_else(|| "".into()),
            "subject": actor.field::<Value>("subject").await?,
            "request_id": request,
        });
        let admit = owner.callback(ADMIT, known, &[]).await?;
        let named = json!({
            "then": bound(owner, "_admitted", vec![json!(place), Value::Null]),
            "ordered": true,
            "after": bound(owner, "_schedule_admitted", vec![json!(place)]),
        });
        let receipt = must(tracked_write(owner, json!(admit), named).await?)?;
        Ok(json!({
            "session_id": place.field::<Value>("session_id").await?,
            "admission_id": receipt.field::<Value>("admission_id").await?,
        }))
    }

    /// The state of a run, or its stop.
    async fn look(&self, name: Option<&str>, params: Dictionary) -> Done<Value> {
        let Self { owner, actor } = self;
        let is_stop = name == Some("cancel");
        let is_known = is_stop || name == Some("status");
        if !has_only(&params, &["session_id", "admission_id"]) || !is_known {
            return Err(refusal("invalid_params"));
        }
        let new = owner.other("gateway.session_cron:SessionRef");
        let place = (inside(owner, "profile_id"), params.value("session_id"));
        let place = new.part_of("", place).await?;
        tell(owner, "authorize", (actor, &place, "session:submit")).await?;
        let args = vec![
            json!(storage(owner).await?),
            params.value("admission_id"),
            (!is_stop).into(),
        ];
        let found = must(off_loop(owner, READ, args).await?)?;
        let row: Option<Dictionary> = found.call("__getitem__", [0]).await?;
        let subject: Value = actor.field("subject").await?;
        let chat: Value = place.field("session_id").await?;
        let row = row.filter(|row| row.value("target_session_id") == chat);
        let Some(row) = row else {
            return Err(refusal("permission_denied"));
        };
        let both = (row.value("principal_id"), subject);
        if !owner.function::<bool>(SAME_OWNER, both).await? {
            return Err(refusal("permission_denied"));
        }
        if is_stop {
            return self.stop(&place, row).await;
        }
        let (mut result, mut flags) = (Value::Null, json!({}));
        if is_word(&row.value("status"), "terminal") {
            if let Some(saved) = found.item(1).await? {
                let saved: Value = saved.call("__getitem__", ["result"]).await?;
                let saved = Dictionary::or_empty(Some(&saved));
                result = saved.value("cron_result");
                flags = saved.some("cron_job_flags").cloned().unwrap_or(flags);
            }
            if result.is_null() {
                let end = row.some("outcome").cloned();
                let end = end.unwrap_or_else(|| "unknown_execution".into());
                result = json!([false, "", "", end]);
            }
        }
        let request = str_of(&row.value("request_id"));
        let run = request.rsplit(':').next().unwrap_or_default();
        let progress = owner.other("cron.scheduler_liveness:owner_progress");
        Ok(json!({
            "status": row.value("status"),
            "result": result,
            "job_flags": flags,
            "progress_at": progress.call::<Value>("get", [run]).await?,
        }))
    }

    async fn stop(&self, place: &Live<'a>, row: Dictionary) -> Done<Value> {
        let Self { owner, actor } = self;
        let mut row = row;
        if is_word(&row.value("status"), "queued") {
            let args = (actor, place, row.value("admission_id"));
            let claimed: Option<Dictionary> = owner.call("cancel_or_claimed", args).await?;
            let claimed = claimed.filter(|claimed| !claimed.0.is_empty());
            row = claimed.unwrap_or_default();
        }
        if is_word(&row.value("status"), "started") {
            // The run is not ready for the stop yet, so the stop waits here for it.
            let all = cancellations(owner).await?;
            let event = made("threading:Event", &NONE);
            let event = all
                .part_of("setdefault", (row.value("admission_id"), event))
                .await?;
            tell(&event, "set", ()).await?;
        }
        Ok(json!({"ok": true}))
    }
}

/// The request in the rules of a chat, as the job was at its start.
pub(super) async fn request_of(policy: &Live<'_>) -> Done<Dictionary> {
    let text: String = policy.field("request_json").await?;
    let request = parse(&text).map_err(|_| {
        HermesError::new("builtins:ValueError", "the request of the job is not JSON")
    })?;
    Ok(Dictionary::or_empty(Some(&request)))
}

/// Makes the chat for a run, or opens the one that is there. The rules of the chat come from the job in the settings of
/// the profile, and the caller cannot change them.
async fn create(owner: &Live<'_>, actor: &Live<'_>, params: Dictionary) -> Done<Value> {
    const LONGEST: usize = 256;
    let ask = Ask::of(&params)?;
    if ask.run.chars().count() > LONGEST {
        return Err(refusal("invalid_params"));
    }
    let request: Value = owner.function(REQUEST, (&ask.job, &ask.run)).await?;
    let subject: Value = actor.field("subject").await?;
    let profile = Object::argument("authority.profile_id");
    let chat: Value = owner
        .function(CHAT_ID, (&profile, &subject, &request))
        .await?;
    let store = storage(owner).await?;
    if store.make("sessions.get", [&chat]).await?.is_some() {
        let open = owner.made_by(RESTORE, (owner, &chat)).await?;
        return Ok(json!(Tuple {
            items: (open, request)
        }));
    }
    if ask.run.contains(':') {
        // The id of a run is split at this sign later.
        return Err(refusal("invalid_params"));
    }
    let job: Option<Value> = owner.function("cron.jobs:get_job", [&ask.job]).await?;
    let job = job.filter(|job| field(job, "no_agent").is_none_or(|no_agent| !is_true(no_agent)));
    let Some(job) = job else {
        return Err(refusal("not_found"));
    };
    let config = owner.other("gateway.run:_load_gateway_config");
    let config = config.part_of("", ()).await?;
    let private = owner.other("builtins:dict").part_of("", ()).await?;
    let mut launch = json!({"source": "cli", "request_id": request, "toolsets": []});
    if let Some(folder) = field(&job, "workdir").filter(|folder| is_true(folder)) {
        launch["cwd"] = folder.clone();
    }
    let policy = owner.other("gateway.session_policy:build_policy");
    let policy = policy.part_of_named("", (launch, config), json!({"private_secrets": private}));
    let policy = policy.await?;
    let name = field(&job, "name").filter(|name| is_true(name));
    let name = name.cloned().unwrap_or_else(|| ask.job.as_str().into());
    let settings = owner.other("cron.scheduler:_load_cron_job_config");
    let settings = settings.part_of("", (&job, &ask.job, name)).await?;
    let content = json!({"cron_job": job, "extra_prompt": ask.prompt, "request_id": request});
    let content = json_dumps(&content)
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    let policy = json!({
        (NEW.as_str()): "dataclasses:replace",
        "args": [policy],
        "named": {
            "source": "cron",
            "platform": "cron",
            "model": settings.field::<Value>("model").await?,
            "request_json": content,
        },
    });
    let bind = owner.other("gateway.session_policy:bind_launch_key");
    let named = json!({"config_secrets": private});
    let policy = bind
        .part_of_named("", (owner, &chat, policy, Value::Null), named)
        .await?;
    let source = owner.other("gateway.session_local_recovery:local_source");
    let source = source.part_of("", (owner, &chat, &subject)).await?;
    let route = "runner.session_store._generate_session_key";
    let route: Value = owner.call(route, [&source]).await?;
    let now: Value = owner.function("gateway.session_lifecycle:_now", ()).await?;
    let entry = owner.other("gateway.session:SessionEntry");
    let named = json!({"origin": source, "platform": Object::name(LOCAL)});
    let entry = entry
        .part_of_named("", (&route, &chat, &now, &now), named)
        .await?;
    let receipt = json!({
        "profile_id": profile,
        "principal_id": subject,
        "request_id": request,
        "session_id": chat,
        "route": route,
        "entry": entry.call::<Value>("to_dict", ()).await?,
        "policy": made("dataclasses:asdict", &[policy]),
    });
    Ok(json!(Tuple {
        items: (receipt, request)
    }))
}
