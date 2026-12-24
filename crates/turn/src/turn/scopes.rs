//! The parts around a turn: what Hermes sets before the work of the caller, and takes back after it.

use serde_json::{Value, json};

use crate::{
    access::{ask::Done, dictionary::Dictionary},
    busy::{NONE, made},
    python::{is_true, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple},
    },
};

use super::tools::{
    CANCELLED, attributes, error_of, give, give_this, give_with, given, inside, new, or_log,
    refusal, refusal_with, set_variables, tell, with_all,
};

macro_rules! guard {
    ($name:literal) => {
        concat!("gateway.run_turn_setup_guard:", $name)
    };
}

macro_rules! ingress {
    ($name:literal) => {
        concat!("gateway.session_ingress:", $name)
    };
}

macro_rules! context {
    ($name:literal) => {
        concat!("gateway.session_ingress_context:", $name)
    };
}

macro_rules! finite {
    ($name:literal) => {
        concat!("gateway.session_finite:", $name)
    };
}

const ITEM: &str = "operator:getitem";

pub(super) const RULES: &[Rule] = &[
    // How the clients show the text of this turn, such as a text that no client shows.
    flow!(
        "gateway.session_display:display_turn_scope",
        |call, committed: Value| async {
            let pair = json!(Tuple {
                items: (given("admission_id"), given("committed")),
            });
            let value = if is_true(&committed) {
                pair
            } else {
                Value::Null
            };
            give_with(call, &[("gateway.session_display:_display_turn", value)]).await
        }
    ),
    // The id that the client gave to the text. A client that lost its connection finds the text by it.
    flow!(
        "gateway.session_display:submission_turn_scope",
        |call, submission_id: Value, submission_ids: Value| async {
            let about = if is_true(&submission_ids) {
                let first = made(ITEM, &(given("submission_ids"), 0));
                json!({"submission_id": first, "submission_ids": given("submission_ids")})
            } else {
                json!({"submission_id": submission_id})
            };
            let pair = json!(Tuple {
                items: (given("admission_id"), about),
            });
            let value = if is_true(&submission_id) {
                pair
            } else {
                Value::Null
            };
            give_with(call, &[("gateway.session_display:_submission_turn", value)]).await
        }
    ),
    flow!("gateway.run:_profile_runtime_scope", |call| {
        profile_scope(call)
    }),
    flow!("gateway.run:_async_profile_runtime_scope", |call| async {
        let scope = Live::name(
            call,
            "gateway.profile_scope_prefetch:prepared_profile_runtime_scope",
        );
        scope.within("", [given("profile_home")], give(call)).await
    }),
    flow!(
        "gateway.run:GatewayRunner._session_env_scope",
        |call| async {
            let this = Live::argument(call, "self");
            let set = this.make("_set_session_env", [given("context")]).await?;
            let done = give(call).await;
            tell(&this, "_clear_session_env", [set]).await?;
            done
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._follow_up_turn_event",
        |call| follow_up(call)
    ),
    flow!(
        "gateway.run_plugin_injection:_waiting_turn",
        |call| waiting(call)
    ),
    inner!(
        "gateway.run_plugin_injection:_waiting_turn.<locals>.ends_wait",
        |call| async {
            let queued = Live::argument(call, "person_queued");
            if is_true(&queued.call("is_set", ()).await?) {
                return Ok(true.into());
            }
            let owner = Live::argument(call, "authority");
            let is_ending: Value = owner.field("runner._draining").await?;
            if is_true(&is_ending) {
                return Ok(is_ending);
            }
            owner.field::<Value>("retiring").await
        }
    ),
    flow!("gateway.run_turn_runner:_cause_chain", |call| async {
        let mut seen = Vec::<Value>::new();
        let mut link = Live::optional(call, "exc");
        while let Some(error) = link {
            let id = error.function("builtins:id", [&error]).await?;
            if seen.contains(&id) {
                break;
            }
            seen.push(id);
            give_this(call, &error).await?;
            link = match error.child("__cause__").await? {
                None => error.child("__context__").await?,
                cause => cause,
            };
        }
        Ok(())
    }),
    flow!(guard!("preagent_setup_guard"), |call| setup_guard(call)),
    inner!(guard!("preagent_setup_guard.<locals>.stop"), |call| {
        end_setup(call, "stopped")
    }),
    inner!(
        guard!("preagent_setup_guard.<locals>._fire"),
        |call| async {
            or_log(late(call).await, "the stacks of a slow turn")?;
            end_setup(call, "timeout").await.map(drop)
        }
    ),
    flow!("gateway.session_authority:keyed_turn", |call| keyed(call)),
    flow!(
        "gateway.session_authority:SessionAuthority._route_turn",
        |call| { route_turn(call) }
    ),
    inner!(
        "gateway.session_authority:SessionAuthority._route_turn.<locals>.fence",
        |call, arrived: Value, relay_arrival: Value| async {
            let owner = Live::argument(call, "self");
            fence(&owner, given("key"), arrived, relay_arrival).await
        }
    ),
    inner!(
        "gateway.session_authority:SessionAuthority._route_turn.<locals>.queued",
        |call| async {
            // Its place behind the earlier input is fixed now.
            if let Some(ingress) = Live::optional(call, "ingress")
                && ingress.is_one_of(&["asyncio:Future"]).await?
                && !ingress.call::<bool>("done", ()).await?
            {
                tell(&ingress, "set_result", [Value::Null]).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.session_cli_turn:cli_turn_scope",
        |call, committed: Value| async {
            // Also a turn with no such values has it: `/moa` in the text puts its models there.
            let committed = if is_true(&committed) {
                given("committed")
            } else {
                json!({})
            };
            let turn = json!(Tuple {
                items: (given("admission_id"), committed)
            });
            give_with(call, &[("gateway.session_cli_turn:_cli_turn", turn)]).await
        }
    ),
    flow!("gateway.session_envelope:_role_checked_scopes", |call| {
        role_checked(call)
    }),
    flow!(finite!("finite_turn_scope"), |call| finite_turn(call)),
    flow!(ingress!("_admission_scope"), |call| admission(call)),
    flow!(ingress!("_wait_evidence"), |call, row: Dictionary| {
        wait_evidence(call, &row)
    }),
    flow!(ingress!("_wait_evidence.<locals>.bound"), |call| give_with(
        call,
        &[("agent.turn_wait_evidence:admission_wait", given("binding"))]
    )),
    inner!(ingress!("_wait_evidence.<locals>.owns"), |call| owns_wait(
        call
    )),
    inner!(
        ingress!("_wait_evidence.<locals>.record"),
        |call, claim: Value| async {
            let store = Live::argument(call, "store");
            let time =
                json!({"first_observed_at": given("first"), "deadline_at": given("deadline")});
            store
                .call_named::<Value>("admissions.record_wait", (), with_all(claim, time))
                .await
        }
    ),
    inner!(
        ingress!("_wait_evidence.<locals>.clear"),
        |call, claim: Value| async {
            Live::argument(call, "store")
                .call_named::<Value>("admissions.clear_wait", (), claim)
                .await
        }
    ),
    flow!(ingress!("_execution_scope"), |call| execution(call)),
    inner!(ingress!("_execution_scope.<locals>.load"), |call| {
        load_homes(call)
    }),
    flow!(ingress!("_execution_scope.<locals>.bound"), |call| async {
        let prepared = |place| made("operator:getitem", &(given("prepared"), place));
        let terminal = json!({"prepared_terminal_scope": prepared(1)});
        let home = given("scope_home");
        let remember = Live::name(call, "agent.prepared_scopes:remember_prepared");
        let work = remember.within(
            "",
            (&home, given("prepared"), given("generation")),
            give(call),
        );
        let scope = Live::name(call, "gateway.run:_profile_runtime_scope");
        scope
            .within_named("", (&home, prepared(0)), terminal, work)
            .await
    }),
    flow!(context!("relay_callback"), |call| async {
        let event = Live::argument(call, "event");
        let arrival = match Live::optional(call, "arrival") {
            Some(_) => given("arrival"),
            None => made(
                "builtins:next",
                &[Object::name("gateway.session_authority:route_order")],
            ),
        };
        event.set("_relay_arrival", arrival).await?;
        let proof = json!(Tuple {
            items: (given("transport"), &event)
        });
        give_with(call, &[(context!("_relay_callback"), proof)]).await
    }),
    flow!(context!("relay_passthrough_event"), |call| async {
        // The reader gave its proof to the raw message. The message that comes out of it gets the same proof.
        let proof = Live::name(call, context!("_relay_callback"))
            .make("get", ())
            .await?;
        let raw = Live::argument(call, "forward");
        let is_proven = match proof {
            Some(proof) => {
                is_item(&proof, 0, &Live::argument(call, "transport")).await?
                    && is_item(&proof, 1, &raw).await?
            }
            None => false,
        };
        if !is_proven {
            return give(call).await;
        }
        let arrival = json!({"arrival": inside(&raw, "_relay_arrival")});
        let scope = Live::name(call, context!("relay_callback"));
        scope
            .within_named(
                "",
                (given("transport"), given("event")),
                arrival,
                give(call),
            )
            .await
    }),
    flow!(context!("native_callback"), |call| async {
        if Live::optional(call, "transport_home").is_none() {
            let runner = Live::argument(call, "runner");
            if runner.child("session_authority").await?.is_some() {
                return Err(refusal("profile_mismatch"));
            }
            return give(call).await;
        }
        let home = made("pathlib:Path", &[given("transport_home")]);
        let home = made(
            "operator:call",
            &[made("builtins:getattr", &(home, "resolve"))],
        );
        let proof = Tuple {
            items: (given("runner"), given("event"), home, given("profile")),
        };
        give_with(call, &[(context!("_callback"), json!(proof))]).await
    }),
    flow!(
        "gateway.session_ingress_media:capture_lease",
        |call| async {
            let new = Live::name(call, "gateway.session_ingress_media:_CaptureScope");
            let scope = new.part_of("", [given("authority")]).await?;
            let row = ("gateway.session_ingress_media:_lease_scope", json!(&scope));
            let set = set_variables(call, &[row]).await?;
            let done = give_this(call, &scope).await;
            scope
                .function::<()>("gateway.session_ingress_media:drop_capture_lease", ())
                .await?;
            set.back().await?;
            done
        }
    ),
    flow!("gateway.session_presence:receipt_time", |call| async {
        if Live::optional(call, "at").is_none() {
            return give(call).await;
        }
        let rows = [
            ("gateway.session_presence:_RECEIVED_AT", given("at")),
            ("gateway.session_presence:_RECEIVED_SEQ", given("seq")),
        ];
        give_with(call, &rows).await
    }),
    flow!("gateway.session_producer_lifecycle:producer_turn", |call| {
        producer(call)
    }),
];

/// The settings, the skills, the memory and the logins of a profile, for one turn.
async fn profile_scope(call: &Call) -> Done<()> {
    let home = made(
        "agent.runtime_scope:scope_for_profile",
        &[given("profile_home")],
    );
    let named = json!({
        "secrets": given("prepared_secret_scope"), "hydrate_secrets": given("hydrate_secrets"),
        "terminal_policy": given("prepared_terminal_scope"),
    });
    let bind = Live::name(call, "agent.runtime_scope:bind_state");
    let set = bind.part_of_named("", [home], named).await?;
    let done = give(call).await;
    tell(&set, "reset", ()).await?;
    done
}

/// The chat app and the message of a next turn that nobody has to send. The app can take the message as its own.
async fn follow_up(call: &Call) -> Done<()> {
    let this = Live::argument(call, "self");
    let adapter = this
        .make("_intake_adapter_for", [given("next_source")])
        .await?;
    let mut event = Live::optional(call, "pending_event");
    if event.is_none() {
        let args = (given("session_key"), given("source"), given("pending"));
        event = this.make("_carry_over_event", args).await?;
    }
    let class = made("builtins:type", &[&adapter]);
    let claim = made(
        "builtins:getattr",
        &(class, "claim_follow_up_event", Value::Null),
    );
    if !this.function::<bool>("builtins:callable", [&claim]).await? {
        return give_this(
            call,
            Tuple {
                items: (adapter, event),
            },
        )
        .await;
    }
    let scope = this
        .other("operator:call")
        .open("", (claim, &adapter, event), json!({}))
        .await?;
    let claimed = scope.object().ok();
    let done = give_this(
        call,
        Tuple {
            items: (adapter, claimed),
        },
    )
    .await;
    scope.leave(done).await
}

/// A turn that waits for work in the background. A new message of the person, or the end of the gateway, stops the
/// wait.
async fn waiting(call: &Call) -> Done<()> {
    let live = Live::argument(call, "live");
    let queued = new(&live, "threading:Event").await?;
    live.set("background_wait", &queued).await?;
    // A message that came before this wait has a mark.
    let wake = "gateway.run_plugin_injection:wake_background_wait";
    live.function::<()>(wake, (given("authority"), given("ref")))
        .await?;
    let name = "gateway.run_plugin_injection:_waiting_turn.<locals>.ends_wait";
    let known = json!({"person_queued": &queued, "authority": given("authority")});
    let ends = live.callback(name, known, &[]).await?;
    let scope = live.other("agent.background_review:turn_waits_for_background_work");
    let done = scope.within("", [ends], give(call)).await;
    if let Some(now) = live.child("background_wait").await?
        && now.same(&queued).await?
    {
        live.set("background_wait", Value::Null).await?;
    }
    done
}

const REASON: &str = "reason";

/// The work before the agent starts has a limit of time, and `/stop` can end it.
async fn setup_guard(call: &Call) -> Done<()> {
    let runner = Live::argument(call, "runner");
    let limit = ("HERMES_AGENT_TIMEOUT", 1800);
    let delay: Value = runner.function("gateway.run:_float_env", limit).await?;
    let task = runner.other("asyncio:current_task").later("", ()).await?;
    let turn = runner
        .part_of("_session_state", [given("session_key")])
        .await?
        .part("turn")
        .await?;
    let state = runner
        .other("builtins:dict")
        .part_of("", [json!({REASON: null, "active": true})])
        .await?;
    let known = json!({
        "state": &state, "task": &task, "session_key": given("session_key"), "delay": &delay,
    });
    let mut timer = None;
    if runner.function("operator:gt", (&delay, 0)).await? {
        let late = runner.callback(
            guard!("preagent_setup_guard.<locals>._fire"),
            known.clone(),
            &[],
        );
        let late = late.await?;
        let events = runner
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        timer = events.make("call_later", (&delay, late)).await?;
    }
    let stop = guard!("preagent_setup_guard.<locals>.stop");
    let stop = runner.callback(stop, known, &[]).await?;
    turn.set("setup_stop", &stop).await?;
    let done = give(call).await;
    let done = after_setup(&state, task.as_ref(), done).await;
    state.put("", "active", false).await?;
    if let Some(timer) = timer {
        tell(&timer, "cancel", ()).await?;
    }
    if let Some(now) = turn.child("setup_stop").await?
        && let Some(stop) = stop
        && now.same(&stop).await?
    {
        turn.set("setup_stop", Value::Null).await?;
    }
    done
}

/// How the work before the agent ended. A cancel that came from another place goes on.
async fn after_setup(state: &Live<'_>, task: Option<&Live<'_>>, done: Done<()>) -> Done<()> {
    let is_cancel = done.as_ref().is_err_and(|error| error.is(CANCELLED));
    if done.is_err() && !is_cancel {
        return done;
    }
    let reason: Option<String> = state.call("get", [REASON]).await?;
    if is_cancel {
        let cancels = match task {
            Some(task) => task.call::<u64>("cancelling", ()).await?,
            None => 0,
        };
        if reason.is_none() || cancels > 1 {
            return done;
        }
    }
    let Some(reason) = reason else {
        return Ok(());
    };
    // Also when the work ended in spite of the cancel. The cancel must not stay on this task.
    if let Some(task) = task {
        task.call::<Value>("uncancel", ()).await?;
    }
    let class = if reason == "timeout" {
        guard!("PreagentSetupTimeout")
    } else {
        guard!("PreagentSetupStopped")
    };
    Err(error_of(state, class, ()).await?)
}

/// Ends the work before the agent. It never cancels the agent itself, which runs in the same task later.
async fn end_setup(call: &Call, why: &str) -> Done<bool> {
    let state = Live::argument(call, "state");
    let now: Dictionary = state.field("").await?;
    let Some(task) = Live::optional(call, "task") else {
        return Ok(false);
    };
    let is_over = !is_true(&now.value("active")) || !now.value(REASON).is_null();
    if is_over || task.call("done", ()).await? {
        return Ok(false);
    }
    state.put("", REASON, why).await?;
    task.call::<Value>("cancel", ()).await?;
    Ok(true)
}

/// The lines of the log about a turn that did not start in time.
async fn late(call: &Call) -> Done<()> {
    let key = Live::argument(call, "session_key");
    let mut stack = String::new();
    if let Some(task) = Live::optional(call, "task") {
        let frames = task
            .make_named("get_stack", (), json!({"limit": 25}))
            .await?;
        if let Some(frames) = frames
            && frames.length().await? > 0
        {
            let last = made("operator:getitem", &(&frames, -1));
            let lines: Vec<String> = task.function("traceback:format_stack", [last]).await?;
            stack = lines.concat();
        }
    }
    let delay: f64 = key.given("delay").field("").await?;
    let name = str_of(&key.field("").await?);
    let stack = if stack.is_empty() {
        "<no asyncio stack>"
    } else {
        &stack
    };
    tracing::error!(
        "Pre-agent setup timed out for {name} after {delay:.0}s (HERMES_AGENT_TIMEOUT / agent.gateway_timeout); \
         cancelling the wedged turn:\n{stack}"
    );
    key.function::<()>("gateway.run:_dump_wedged_turn_stacks", [&key])
        .await
}

/// One turn for each key, in the order in which they came. The row of a key goes away with its last user.
async fn keyed(call: &Call) -> Done<()> {
    let table = Live::argument(call, "table");
    let key = given("key");
    let fresh = json!([made("asyncio:Lock", &NONE), 0]);
    let entry = table.part_of("setdefault", (&key, fresh)).await?;
    let count: i64 = entry.value::<i64>(1).await? + 1;
    entry.put("", 1, count).await?;
    if let Some(queued) = Live::optional(call, "queued").filter(|_| count > 1) {
        tell(&queued, "", ()).await?;
    }
    let lock = entry.item(0).await?;
    let done = match lock {
        Some(lock) => lock.hold("", give(call)).await,
        None => give(call).await,
    };
    let count: i64 = entry.value::<i64>(1).await? - 1;
    entry.put("", 1, count).await?;
    if count == 0 {
        tell(&table, "__delitem__", [&key]).await?;
    }
    done
}

/// The messages of one chat come in in the order in which they arrived. A photo needs time, and the next text waits
/// for it. Gives the check that no `/stop` or `/new` came after the message.
async fn route_turn(call: &Call) -> Done<()> {
    const FENCE: &str = "gateway.session_authority:SessionAuthority._route_turn.<locals>.fence";
    const QUEUED: &str = "gateway.session_authority:SessionAuthority._route_turn.<locals>.queued";
    let this = Live::argument(call, "self");
    let admission = this.other("gateway.session_authority:messaging_admission");
    let ingress = admission.later("get", ()).await?; // it can be a future, which must not end here
    admission.call::<Value>("set", [Value::Null]).await?; // not for the work that starts from here
    let event = this.given("event");
    let key = async {
        let source = event.part("source").await?;
        this.call::<Value>("runner.session_store._generate_session_key", [source])
            .await
    };
    let key = match key.await {
        Err(error) if error.is("builtins:AttributeError") => Value::Null, // no source, or one of a test
        key => key?,
    };
    if key.is_null() {
        return give(call).await;
    }
    let arrived: Value = this.call("route_epoch", [&key]).await?;
    let [arrival] = attributes(&event, ["_relay_arrival"]).await?;
    let queued = this
        .callback(QUEUED, json!({"ingress": &ingress}), &[])
        .await?;
    let known = json!({"self": &this, "key": &key, "arrived": &arrived, "relay_arrival": &arrival});
    let work = async {
        if ingress.is_none() {
            return give(call).await;
        }
        fence(&this, key.clone(), arrived.clone(), arrival.clone()).await?;
        // A test and the store call it with a connection, which it does not need.
        let check = this.callback(FENCE, known, &["_conn"]).await?;
        give_this(call, check).await
    };
    let table = inside(&this, "_route_turns");
    let turn = this.other("gateway.session_authority:keyed_turn");
    turn.within_named("", (table, &key), json!({"queued": queued}), work)
        .await
}

async fn fence(owner: &Live<'_>, key: Value, arrived: Value, arrival: Value) -> Done<()> {
    if !arrival.is_null() {
        return tell(owner, "check_relay_arrival", (key, arrival)).await;
    }
    if owner.call::<Value>("route_epoch", [key]).await? != arrived {
        let detail = "a /stop or /new of this chat came after this message";
        return Err(refusal_with("stale_generation", Some("route"), detail));
    }
    Ok(())
}

/// The roles of the person, checked again before the work. A new check of the chat app needs time, and then the bot
/// must still be the same.
async fn role_checked(call: &Call) -> Done<()> {
    let runner = Live::argument(call, "runner");
    let args = json!([&runner, given("source"), given("provenance")]);
    let scopes = runner.other("gateway.session_envelope:_prefetched_authorization_scopes");
    let bot = async || runner.make("_adapter_for_source", [given("source")]).await;
    let work = async {
        let check = runner.other(context!("reauthorize_roles"));
        let checked = check.part_of("", &args).await?;
        let is_consulted = is_true(&checked.value(1).await?);
        let before = bot().await?;
        let roles = made("operator:getitem", &(&checked, 0));
        if !is_consulted {
            return give_this(call, roles).await;
        }
        scopes
            .within_named("", &args, json!({"fresh": true}), give_this(call, roles))
            .await?;
        let is_same = match (before, bot().await?) {
            (Some(before), Some(now)) => before.same(&now).await?,
            (before, now) => before.is_none() && now.is_none(),
        };
        if is_same {
            Ok(())
        } else {
            Err(refusal("not_found"))
        }
    };
    scopes.within("", &args, work).await
}

/// A turn with nobody at the keyboard, such as `hermes -q`. The programs that it left open stay until its end.
async fn finite_turn(call: &Call) -> Done<()> {
    let finite: Value = Live::argument(call, "finite").field("").await?;
    let has = |name| {
        let is_both = json!([given("finite"), given(name)]);
        made("builtins:all", &[is_both])
    };
    let any = Live::name(call, finite!("_FiniteHolds"));
    let holds = if finite == Value::Bool(true) {
        Some(any.part_of("", ()).await?)
    } else {
        None
    };
    let rows = [
        (finite!("_finite_turn"), given("finite")),
        (finite!("_unattended_turn"), has("unattended")),
        (finite!("_hermes_launched_turn"), has("hermes_launched")),
        (finite!("_finite_holds"), json!(&holds)),
    ];
    let set = set_variables(call, &rows).await?;
    let done = give(call).await;
    if let Some(holds) = &holds {
        let held = any.other(finite!("_held_process_ids"));
        let close = async {
            holds.set("closed", true).await?;
            let ids: Vec<Value> = holds
                .function("builtins:list", [inside(holds, "ids")])
                .await?;
            for id in ids {
                let left: i64 = held.call::<i64>("get", (&id, 0)).await? - 1;
                if left > 0 {
                    held.put("", &id, left).await?;
                } else {
                    held.call::<Value>("pop", (&id, Value::Null)).await?;
                }
            }
            Ok(())
        };
        any.other(finite!("_holds_lock")).hold("", close).await?;
    }
    set.back().await?;
    done
}

/// The scope of the profile, inside the start and the end that the chat app wants for its message.
async fn admission(call: &Call) -> Done<()> {
    let row = Live::argument(call, "row");
    let id = made("operator:getitem", &(&row, "admission_id"));
    let any = |name| Live::name(call, name);
    let work = async {
        let scope = any(ingress!("_execution_scope"));
        let scope = scope
            .part_of("", (given("authority"), given("home")))
            .await?;
        let fence = made("agent.runtime_scope:claim_fence", &[&row]);
        let turn = any("agent.runtime_scope:bind_turn");
        let session = inside(&Live::argument(call, "ref"), "session_id");
        let rows = [("agent.reply_delivery:reply_admission", id.clone())];
        scope
            .hold(
                "",
                turn.within("", (session, &id, fence), give_with(call, &rows)),
            )
            .await
    };
    let args = (given("authority"), &row, given("event"), given("captured"));
    any("gateway.session_producer_lifecycle:producer_turn")
        .within("", args, work)
        .await
}

async fn nothing<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    new(near, "contextlib:nullcontext").await
}

/// Where the agent writes that it waits for the network. Only a Telegram message of a person gets this, and only for
/// its own agent.
async fn wait_evidence<'a>(call: &'a Call, row: &Dictionary) -> Done<Live<'a>> {
    let owner = Live::argument(call, "authority");
    let event = owner.given("event");
    let telegram = Object::name("gateway.config:Platform.TELEGRAM");
    let platform = inside(&owner.given("source"), "platform");
    let is_telegram: bool = owner.function("operator:eq", (platform, telegram)).await?;
    let generation = row.value("generation");
    let payload = row.value("payload");
    let is_native = Dictionary::of(&payload).is_some_and(|payload| payload.has("native_text_v1"));
    if !is_telegram
        || !is_native
        || is_true(&event.field("internal").await?)
        || !(generation.is_i64() || generation.is_u64() || generation.is_boolean())
    {
        return nothing(&owner).await;
    }
    let store = owner.other(ingress!("authority_persistence"));
    let store = store.part_of("", [&owner]).await?;
    let epoch: Value = owner.field("epoch").await?;
    let session: Value = owner.given("ref").field("session_id").await?;
    let claim = json!({"epoch": epoch, "admission_id": row.value("admission_id"), "generation": generation});
    let known = json!({"authority": &owner, "owner": session});
    let owns = owner
        .callback(ingress!("_wait_evidence.<locals>.owns"), known, &["agent"])
        .await?;
    let known = json!({"store": &store, "claim": claim});
    let record = ingress!("_wait_evidence.<locals>.record");
    let record = owner
        .callback(record, known.clone(), &["first", "deadline"])
        .await?;
    let clear = owner
        .callback(ingress!("_wait_evidence.<locals>.clear"), known, &[])
        .await?;
    let binding = owner.other("agent.turn_wait_evidence:WaitBinding");
    let named = json!({"owns": owns, "record": record, "clear": clear});
    let binding = binding.part_of_named("", (), named).await?;
    let bound = ingress!("_wait_evidence.<locals>.bound");
    owner.scope(bound, json!({"binding": binding})).await
}

/// Whether it is the agent of this turn, and not one that it started.
async fn owns_wait(call: &Call) -> Done<bool> {
    let agent = Live::argument(call, "agent");
    let names = ["platform", "_turn_origin", "_delegate_depth", "session_id"];
    let [platform, origin, depth, session] = attributes(&agent, names).await?;
    let telegram: Value = agent
        .other("gateway.config:Platform.TELEGRAM")
        .field("value")
        .await?;
    if platform != telegram || is_true(&origin) || is_true(&depth) {
        return Ok(false);
    }
    let owner: Value = agent
        .given("authority")
        .call("logical_owner", [session])
        .await?;
    let own: Value = agent.given("owner").field("").await?;
    Ok(owner == own)
}

/// The scope of the profile that owns the chat. A gateway with one profile keeps its own settings.
async fn execution(call: &Call) -> Done<Live<'_>> {
    let owner = Live::argument(call, "authority");
    let many = owner
        .known_field::<Value>("runner.config.multiplex_profiles")
        .await?;
    if Live::optional(call, "home").is_none() && !many.as_ref().is_some_and(is_true) {
        let body = owner.other(ingress!("_launch_body_if_launch_owner"));
        return body.part_of("", [&owner]).await;
    }
    let known = json!({"home": given("home"), "authority": &owner});
    let load = owner
        .callback(ingress!("_execution_scope.<locals>.load"), known, &[])
        .await?;
    let loaded = owner.other("asyncio:to_thread").part_of("", [load]).await?;
    let Some(home) = loaded.item(0).await? else {
        return nothing(&owner).await;
    };
    let known = json!({
        "scope_home": home, "prepared": loaded.item(1).await?, "generation": loaded.item(2).await?,
    });
    owner
        .scope(ingress!("_execution_scope.<locals>.bound"), known)
        .await
}

/// Reads the settings and the logins of the profile from its files, in another thread.
async fn load_homes(call: &Call) -> Done<Value> {
    let owner = Live::argument(call, "authority");
    let mut home = Live::optional(call, "home");
    if home.is_none() {
        let path = made("builtins:str", &[inside(&owner, "profile_id")]);
        let path = owner.other("pathlib:Path").part_of("", [path]).await?;
        // The name of a profile in a test is no folder.
        if path.call("is_absolute", ()).await? && path.call("is_dir", ()).await? {
            home = Some(path);
        }
    }
    let Some(home) = home else {
        let none = Tuple { items: (0, 0) };
        return Ok(json!(Tuple {
            items: (Value::Null, Value::Null, none)
        }));
    };
    let generation = owner
        .other("agent.prepared_scopes:scope_generation")
        .make("", ())
        .await?;
    let args = (
        &home,
        Object::name("gateway.run:_load_profile_secret_scope"),
        Object::name("gateway.run:_profile_runtime_scope"),
    );
    let prepare = owner.other("gateway.run_profile_scope:prepare_profile_runtime_scope");
    let prepared = prepare.make("", args).await?;
    Ok(json!(Tuple {
        items: (home, prepared, generation)
    }))
}

async fn is_item(tuple: &Live<'_>, place: usize, other: &Live<'_>) -> Done<bool> {
    match tuple.item(place).await? {
        Some(item) => item.same(other).await,
        None => Ok(false),
    }
}

/// The start and the end that a chat app wants for the message of a program.
async fn producer(call: &Call) -> Done<()> {
    macro_rules! life {
        ($name:literal) => {
            concat!("gateway.session_producer_lifecycle:", $name)
        };
    }
    let owner = Live::argument(call, "authority");
    let row = owner.given("row");
    let bracket = owner
        .made_by(life!("_open"), (&owner, &row, given("event")))
        .await?;
    let Some(bracket) = bracket else {
        return give(call).await;
    };
    let mut outcome = owner.other("gateway.platforms.event:ProcessingOutcome.FAILURE");
    let mut done = give(call).await;
    if done.is_ok() {
        match owner
            .other(life!("_executed_outcome"))
            .part_of("", [given("captured")])
            .await
        {
            Ok(real) => outcome = real,
            Err(error) => done = Err(error),
        }
    }
    tell(&bracket, "stop_typing", ()).await?;
    let success = owner.other("gateway.platforms.event:ProcessingOutcome.SUCCESS");
    if !outcome.same(&success).await? {
        let id = made("operator:getitem", &(&row, "admission_id"));
        owner
            .function::<()>(life!("close_producer_turn"), (&owner, id, outcome))
            .await?;
    }
    done
}
