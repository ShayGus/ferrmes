//! A request of the HTTP API that waits for the agent.
//!
//! These functions of `gateway/session_api_turn.py` stay in Python: the steps of an admission and the scopes, because
//! they are generators, and those that see each piece of an answer, because a way to Rust for each piece takes long.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    commands::step::refusal,
    profiles::prepared::has_loop,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true, is_word},
    },
    turn::tools::{all_of, inside, tell},
};

macro_rules! turns {
    ($name:literal) => {
        concat!("gateway.session_api_turn:", $name)
    };
}

const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";
const STEPS: &str = turns!("admit_api_steps");
const OBSERVE: &str = turns!("observe_api_turn");
const RESULT: &str = turns!("_settled_api_result");
const QUEUED: &str = turns!("AdmissionQueued");
const SINK: &str = turns!("run_api_turn.<locals>.sink");
const SWEEPS: &str = turns!("_STARTUP_SWEEPS");
const PIECES: &str = "stream_delta_callback";
const PROGRESS: &str = "tool_progress_callback";
/// What a client of the API can listen to.
const LISTENERS: [&str; 6] = [
    PIECES,
    "tool_start_callback",
    "tool_complete_callback",
    "reasoning_callback",
    "status_callback",
    "interim_assistant_callback",
];
const OF_TOOLS: [&str; 2] = ["tool_start_callback", "tool_complete_callback"];

pub(super) const RULES: &[Rule] = &[
    flow!(turns!("admit_api_turn"), |call| async {
        let adapter = Live::argument(call, "adapter");
        let named = json!(all_of(call, "kwargs").await?);
        let steps = adapter.other(STEPS).part_of_named("", [&adapter], named);
        let run = adapter.other(turns!("run_steps"));
        run.make("", [steps.await?]).await
    })
    .keeps(KEPT),
    flow!(turns!("admit_api_turn_async"), |call| async {
        let adapter = Live::argument(call, "adapter");
        let owner = "gateway.session_authorities:require_active_authority";
        let owner = adapter.other(owner);
        let owner = owner.make("", [inside(&adapter, "gateway_runner")]).await?;
        let steps = if let Some(steps) = Live::optional(call, "steps") {
            steps
        } else {
            let named = json!(all_of(call, "kwargs").await?);
            let new = adapter.other(STEPS).part_of_named("", [&adapter], named);
            new.await?
        };
        let run = adapter.other(turns!("run_steps_off_loop"));
        let named = json!({"orphaned": Object::name(turns!("schedule_orphan"))});
        run.make_named("", (owner, steps), named).await
    })
    .keeps(KEPT),
    flow!(
        turns!("run_api_turn"),
        |call, stop_on_cancel: Value| async {
            let adapter = Live::argument(call, "adapter");
            let kwargs = json!(all_of(call, "kwargs").await?);
            Box::pin(run(&adapter, kwargs, is_true(&stop_on_cancel))).await
        }
    )
    .keeps(KEPT),
    inner!(SINK, |call, event_type: Value, prompt: Dictionary| async {
        if event_type != "approval.request" {
            return Ok(());
        }
        let notify = Live::argument(call, "notify");
        tell(&notify, "", [question(prompt)?]).await
    })
    .keeps(&["notify"]),
    flow!(OBSERVE, |call| async {
        let admitted = Live::argument(call, "admitted");
        Box::pin(observe(&admitted, &Live::argument(call, "kwargs"))).await
    })
    .keeps(KEPT),
    flow!(turns!("_has_running_loop"), |call| async {
        has_loop(&Live::name(call, STEPS)).await
    }),
    flow!(
        turns!("_collect_unheld_api_images_off_loop"),
        |call| async {
            let (store, owner) = (
                Live::argument(call, "store"),
                Live::argument(call, "authority"),
            );
            let lock = store.other(turns!("_STARTUP_SWEEPS_LOCK"));
            if owner.is_on("retiring").await? {
                return Ok(());
            }
            let key = store.other("builtins:str");
            let key: String = key.call("", [inside(&store, "scope.profile_dir")]).await?;
            lock.hold("", sweep(&store, &owner, &key)).await
        }
    )
    .keeps(KEPT),
];

/// A question for a permission, as the stream of the API has it.
fn question(mut prompt: Dictionary) -> Done<Dictionary> {
    let choices = match prompt.some("choices") {
        Some(Value::Array(choices)) => choices.clone(),
        Some(_) => return Err(crate::gateway::rules::macros::for_python()),
        None => Vec::new(),
    };
    let has = |choice: &str| choices.iter().any(|known| is_word(known, choice));
    let (for_session, for_ever) = (has("session"), has("always"));
    let Some(id) = prompt.named("prompt_id").cloned() else {
        return Err(HermesError::new("builtins:KeyError", "prompt_id"));
    };
    for name in ["kind", "prompt_id", "choices"] {
        prompt.take(name);
    }
    prompt.put("request_id", id);
    prompt.put("allow_session", for_session);
    prompt.put("allow_permanent", for_ever);
    Ok(prompt)
}

fn is_stop(error: &HermesError) -> bool {
    error.class_name() == "CancelledError"
}

/// The id of a request that the gateway took.
async fn id_of(admitted: &Live<'_>) -> Done<Value> {
    admitted
        .part_of("__getitem__", [2])
        .await?
        .value_of("admission_id")
        .await
}

impl Live<'_> {
    /// `object[key]`.
    async fn value_of(&self, key: &str) -> Done<Value> {
        self.call("__getitem__", [key]).await
    }
}

async fn run<'a>(adapter: &Live<'a>, kwargs: Value, stops: bool) -> Done<Live<'a>> {
    let admit = adapter.other(turns!("admit_api_turn_async"));
    let work = must(admit.later_named("", [adapter], kwargs.clone()).await?)?;
    let mut gone = None;
    let admitted = if stops {
        // When the client of a stream goes away, its turn stops. A request that the database takes at this moment ends
        // first, so that the row is there to stop.
        let work = adapter.other("asyncio:ensure_future").later("", [work]);
        let work = must(work.await?)?;
        match adapter.made_by("asyncio:shield", [&work]).await {
            Err(error) if is_stop(&error) => {
                gone = Some(error);
                adapter
                    .made_by("asyncio:wait_for", (&work, Value::Null))
                    .await?
            }
            admitted => admitted?,
        }
    } else {
        adapter
            .made_by("asyncio:wait_for", (&work, Value::Null))
            .await?
    };
    let admitted = must(admitted)?;
    let observe = adapter.other(OBSERVE);
    let key: Value = adapter.given("approval_session_key").field("").await?;
    let (Some(notify), true) = (
        adapter.given_or_none("approval_notify_callback"),
        is_true(&key),
    ) else {
        return observe.part_of_named("", [admitted], kwargs).await;
    };
    // The client knows its own id of the run, so an answer to a question finds the turn with it.
    let id = id_of(&admitted).await?;
    let aliases = adapter.part("_run_admission_aliases").await?;
    aliases.put("", &key, &id).await?;
    let work = async {
        if let Some(gone) = gone {
            return Err(gone);
        }
        let sink = adapter.callback(SINK, json!({"notify": notify}), &["event_type", "prompt"]);
        let sink = sink.await?;
        let controls = adapter.other(turns!("observe_api_controls"));
        let work = observe.part_of_named("", [&admitted], kwargs);
        controls.within("", (&admitted, sink), work).await
    };
    let mut done = work.await;
    if let Err(error) = &done
        && is_stop(error)
        && stops
        && let Err(error) = stop(adapter, &admitted, &id, &key).await
    {
        done = Err(error);
    }
    if aliases.call::<Value>("get", [&key]).await? == id {
        aliases.call::<Value>("pop", [&key]).await?;
    }
    done
}

/// Stops the turn of a client that went away, if no other client waits for it.
async fn stop(adapter: &Live<'_>, admitted: &Live<'_>, id: &Value, key: &Value) -> Done<()> {
    let owner = admitted.part_of("__getitem__", [0]).await?;
    if let Some(all) = owner.child("api_observers").await?
        && all.says("get", [id]).await?
    {
        return Ok(());
    }
    let stop = "gateway.platforms.api_server_authority_runs:stop_run";
    let stopped = adapter.function::<Value>(stop, (adapter, key)).await;
    if let Err(error) = stopped
        && !is_a(adapter, &error, &[REFUSAL]).await?
    {
        return Err(error);
    }
    tell(adapter, "_stopping_run_ids.discard", [key]).await
}

/// Waits for the result of a request, and gives the pieces of it to the client.
async fn observe<'a>(admitted: &Live<'a>, kwargs: &Live<'a>) -> Done<Option<Live<'a>>> {
    let owner = admitted.part_of("__getitem__", [0]).await?;
    let near = admitted.part_of("__getitem__", [1]).await?;
    let row = admitted.part_of("__getitem__", [2]).await?;
    let id = row.value_of("admission_id").await?;
    let store = "gateway.session_api_turn:authority_persistence";
    let store = owner.other(store).part_of("", [&owner]).await?;
    let now = async || {
        let row = store.make_named("admissions.get", (), json!({"admission_id": id}));
        let Some(row) = row.await? else {
            return Ok(None);
        };
        Done::Ok(Some(row.field::<Value>("status").await?))
    };
    // The row can be older than this moment. Nothing else runs between this look and the start of the wait.
    let status = match now().await? {
        Some(status) => status,
        None => row.value_of("status").await?,
    };
    if is_word(&status, "unknown") {
        return Err(refusal("unknown_execution"));
    }
    let result = owner.other(RESULT);
    if is_word(&status, "terminal") {
        let done = result.part_of("", (&owner, &id)).await?;
        if let Some(show) = kwargs.make("get", [PIECES]).await?
            && show.is_true().await?
        {
            let result = done.part_of("__getitem__", [0]).await?;
            let text: Value = result.call("get", ["final_response"]).await?;
            let text = if is_true(&text) { text } else { "".into() };
            tell(&show, "", [text]).await?;
        }
        return Ok(Some(done));
    }
    let now_loop = owner
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let new = made("operator:call", &[inside(&now_loop, "create_future")]);
    let waiter = must(owner.later("waiters.setdefault", (&id, new)).await?)?;
    let all = if let Some(all) = owner.child("api_observers").await? {
        all
    } else {
        let all = owner.other("builtins:dict").part_of("", ()).await?;
        owner.set("api_observers", &all).await?;
        all
    };
    let observer = observer(kwargs).await?;
    let registered = all.part_of("setdefault", (&id, NONE)).await?;
    tell(&registered, "append", [&observer]).await?;
    let wait = async {
        tell(&owner, "_publish_pending", [&near]).await?;
        tell(&owner, "_schedule", [&near]).await?;
        owner.function::<Value>("asyncio:shield", [&waiter]).await
    };
    let mut end = wait.await.map(drop);
    if let Err(error) = &end
        && is_a(&owner, error, &[REFUSAL]).await?
        && error.field("reason") == "runtime_draining"
        && now()
            .await?
            .is_some_and(|status| is_word(&status, "queued"))
    {
        // The gateway stops, but it has the message. The next start does it, so the client must not send it again.
        let queued = owner.other(QUEUED).part_of("", ()).await?;
        end = Err(HermesError::made(QUEUED, &queued).because(error));
    }
    // The turn goes on without the client. Only this client goes.
    tell(&registered, "remove", [&observer]).await?;
    if registered.length().await? == 0 {
        all.call::<Value>("pop", (&id, Value::Null)).await?;
    }
    end?;
    result.make("", (&owner, &id)).await
}

/// What this client listens to.
async fn observer<'a>(kwargs: &Live<'a>) -> Done<Live<'a>> {
    let all: Vec<_> = LISTENERS.into_iter().chain([PROGRESS]).collect();
    let get = made("builtins:map", &(inside(kwargs, "get"), &all));
    let nothing = made("itertools:repeat", &[Value::Null]);
    let given = made(
        "builtins:map",
        &(Object::name("operator:is_not"), get, nothing),
    );
    let given: Vec<bool> = kwargs.function("builtins:list", [given]).await?;
    let mut given: Vec<_> = all
        .into_iter()
        .zip(given)
        .filter(|(_, is_given)| *is_given)
        .map(|(name, _)| name)
        .collect();
    if given.iter().any(|name| OF_TOOLS.contains(name)) {
        // The other two say more about a tool.
        given.retain(|name| *name != PROGRESS);
    }
    let named = given
        .into_iter()
        .map(|name| (name.to_owned(), made("operator:getitem", &(kwargs, name))));
    let named = Value::Object(named.collect());
    kwargs
        .other("builtins:dict")
        .part_of_named("", (), named)
        .await
}

/// Looks in another thread for images that no request has any more. It reads all messages, which can take minutes.
async fn sweep(store: &Live<'_>, owner: &Live<'_>, key: &str) -> Done<()> {
    let running = store.other(SWEEPS);
    if let Some(running) = running.make("get", [key]).await?
        && running.call("is_alive", ()).await?
    {
        return Ok(());
    }
    let context = made("contextvars:copy_context", &NONE);
    let collect = Object::name("gateway.session_ingress_media:collect_unheld_api_images");
    let named = json!({
        "target": made("builtins:getattr", &(context, "run")),
        "args": Tuple { items: (collect, store) },
        "name": "api-image-startup-sweep",
        "daemon": true,
    });
    let thread = store
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    running.put("", key, &thread).await?;
    let workers = |name: &str| store.other(&format!("gateway.session_runtime_workers:{name}"));
    tell(&workers("track_owner_thread"), "", (owner, &thread)).await?;
    match thread.call::<()>("start", ()).await {
        Err(error) if is_a(store, &error, &["builtins:RuntimeError"]).await? => {
            tell(&running, "__delitem__", [key]).await?;
            tell(&workers("untrack_owner_thread"), "", (owner, &thread)).await?;
            tracing::warn!(
                "Startup API image sweep could not start; files stay for the next sweep: {error}"
            );
            Ok(())
        }
        started => started,
    }
}
