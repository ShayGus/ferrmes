//! `/loop`: a prompt that comes again after some time, or after each answer.

use serde_json::{Value, json};

use super::{
    super::{tools::bound, wakes::rows::active},
    KEPT,
    after::TICK,
    beats::is_paused,
    managers::{LOOP, manager},
};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{attributes, inside, or_nothing, quiet, set_all, sleep, some, tell},
};

/// The database gets a message right after its round starts. A younger round is never given up.
const YOUNG: f64 = 30.0;
/// The apps need this time to connect.
const FIRST_WAIT: u8 = 5;
const RELEASE: &str =
    "gateway.run_goals:GatewayGoalsMixin._release_dropped_queued_tick.<locals>.release";
const SCAN: &str =
    "gateway.run_goals:GatewayGoalsMixin._loop_wakeup_watcher.<locals>._scan_one_store";
const PASS: &str = "gateway.run_goals:GatewayGoalsMixin._loop_wakeup_watcher.<locals>._pass";
const MARKS: [&str; 6] = [
    "platform",
    "chat_id",
    "chat_type",
    "thread_id",
    "user_id",
    "user_name",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._release_dropped_queued_tick",
        |call, sid: Value, now: f64| async {
            let run = Live::argument(call, "self");
            let state = Live::argument(call, "state");
            let [claim, time] = attributes(&state, ["queued_turn", "last_fired_at"]).await?;
            if !is_true(&claim) || now - time.as_f64().unwrap_or_default() <= YOUNG {
                return Ok(());
            }
            let Some(owner) = active(&run).await? else {
                return Ok(());
            };
            let find = "gateway.session_persistence:authority_persistence";
            let Some(store) = owner.made_by(find, [&owner]).await? else {
                return Ok(());
            };
            let known = json!({"authority": owner, "store": store, "sid": sid, "turn_id": claim});
            let release = run.callback(RELEASE, known, &[]).await?;
            tell(&run, "_run_in_executor_with_context", [release]).await
        }
    )
    .keeps(KEPT),
    inner!(RELEASE, |call, sid: Value, turn_id: Value| async {
        let store = Live::argument(call, "store");
        let owner = "gateway.session_authorities:admission_owner";
        let owner = made(owner, &(Object::argument("authority"), &sid));
        let named = json!({"session_id": owner});
        let rows = store.part_of_named("admissions.list", (), named).await?;
        let ids = made("operator:attrgetter", &["request_id"]);
        let ids = made("builtins:map", &(ids, rows));
        let claim = Object::name("gateway.run_goals:claim_of_identity");
        let claims = made("builtins:map", &(claim, ids));
        let claims: Vec<Value> = store.function("builtins:list", [claims]).await?;
        if claims.contains(&turn_id) {
            // It still waits or runs.
            return Ok(());
        }
        let mgr = manager(&store, LOOP, &sid).await?;
        if mgr.says("owns_tick", [turn_id]).await? {
            mgr.make("abandon_tick", ()).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._loop_queues_behind_busy",
        |call| async {
            let state = Live::argument(call, "state");
            let mode: Value = state.field("mode").await?;
            if mode != "interval" {
                return Ok(false);
            }
            let prompt: String = state.field("prompt").await?;
            let run = Live::argument(call, "self");
            Ok(!is_command(&prompt) && run.child("session_authority").await?.is_some())
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._loop_route_source",
        |call, route: Dictionary, profile: Value| async {
            place_of(&Live::argument(call, "self"), &route, &profile).await
        }
    ),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._orphaned_loop_source",
        |call, sid: Value, profile: Value| async {
            let found = orphan(&Live::argument(call, "self"), &sid, &profile).await?;
            let (source, key) = found.unzip();
            Ok(Tuple {
                items: (source, key),
            })
        }
    ),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._loop_tick_event",
        |call, wakeup: Value, claim: Value, sid: Value, quiet: Value| async {
            let run = Live::argument(call, "self");
            let args = (Object::argument("source"), wakeup);
            let named = json!({"internal": true});
            let event = run
                .part_of_named("_synthetic_prompt_event", args, named)
                .await?;
            let mut marks = Vec::new();
            if !claim.is_null() {
                let [data] = attributes(&event, ["metadata"]).await?;
                let mut data = Dictionary::or_empty(Some(&data));
                data.put(TICK, claim.clone());
                marks.push(("metadata", data.into()));
            }
            if is_true(&claim) {
                marks.push(("_loop_session_id", sid.clone()));
            }
            if is_true(&quiet) {
                // The person sees no sign of typing and no notes, as with a heartbeat.
                marks.push(("_heartbeat_session_id", sid));
            }
            if !marks.is_empty() {
                set_all(&event, &marks).await?;
            }
            Ok(event)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._loop_wakeup_fire_one",
        |call, sid: Value, now: f64, profile: Value| async {
            let run = Live::argument(call, "self");
            fire(&run, &sid, now, &profile).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._loop_wakeup_watcher",
        |call, interval: Value| async {
            let run = Live::argument(call, "self");
            sleep(&run, FIRST_WAIT).await?;
            let warned = run.other("builtins:set").part_of("", NONE).await?;
            let known = json!({"self": run, "warned_no_route": warned});
            let pass = must(run.callback(PASS, known, &[]).await?)?;
            while run.is_on("_running").await? {
                // Each pass is a call of its own, so Python can forget its objects at the end of the pass.
                if let Err(error) = except(tell(&pass, "", ()).await)? {
                    tracing::debug!("loop wakeup watcher error: {}", error.text());
                }
                sleep(&run, &interval).await?;
            }
            Ok(())
        }
    ),
    flow!(PASS, |call| async {
        let run = Live::argument(call, "self");
        let known = json!({"self": run, "warned_no_route": Object::argument("warned_no_route")});
        let scan = must(run.callback(SCAN, known, &["profile_name"]).await?)?;
        let homes = "gateway.run:_resolve_handoff_watch_scopes";
        let homes = run.other(homes).part_of("", [&run]).await?;
        for row in homes.items().await? {
            let name: Value = row.value(0).await?;
            let work = tell(&scan, "", [name]);
            let Some(home) = row.item(1).await? else {
                let own =
                    "tui_gateway.launch_profile_policy:async_launch_profile_scope_if_multiplexed";
                run.other(own).within("", (), work).await?;
                continue;
            };
            let has_loop = Object::name("gateway.run_idle_gates:profile_has_active_loop");
            if run
                .says("_run_in_executor_with_context", (has_loop, &home))
                .await?
            {
                let scope = run.other("gateway.run:_async_profile_runtime_scope");
                scope.within("", [home], work).await?;
            }
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(SCAN, |call, profile_name: Value| async {
        let run = Live::argument(call, "self");
        // The first look opens the database, and this takes time.
        tell(&run, "_warm_goals_session_db", ["loop wakeup"]).await?;
        let list = Object::name("hermes_cli.loops:list_active_loops");
        let all = run.part_of("_run_in_executor_with_context", [list]).await?;
        let now: f64 = run.function("time:time", ()).await?;
        for row in all.items().await? {
            let chat: Value = row.value(0).await?;
            let warned = Object::argument("warned_no_route");
            let args = (chat, row.item(1).await?, now, warned, &profile_name);
            tell(&run, "_loop_wakeup_fire_one", args).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
];

fn is_command(prompt: &str) -> bool {
    prompt
        .trim_start_matches(crate::gateway::python::is_space)
        .starts_with('/')
}

/// The chat of a prompt that the gateway repeats, and its key.
async fn place_of<'a>(
    run: &Live<'a>,
    route: &Dictionary,
    profile: &Value,
) -> Done<Tuple<(Option<Live<'a>>, Value)>> {
    let mut row = Dictionary::default();
    row.put("session_key", "");
    for name in MARKS {
        row.put(
            name,
            route.named(name).cloned().unwrap_or_else(|| "".into()),
        );
    }
    let find = "_build_process_event_source";
    let Some(source) = run.make(find, [Value::from(row.clone())]).await? else {
        return Ok(Tuple {
            items: (None, Value::Null),
        });
    };
    set_profile(&source, profile).await?;
    let key = quiet(
        run.call::<Value>("_session_key_for_source", [&source])
            .await,
    )?;
    let key = key.unwrap_or_default();
    if is_true(&key) {
        // The saved place of the chat knows more than the route.
        row.put("session_key", key.clone());
        let saved = run.make(find, [Value::from(row)]).await?;
        return Ok(Tuple {
            items: (Some(saved.unwrap_or(source)), key),
        });
    }
    Ok(Tuple {
        items: (Some(source), key),
    })
}

/// The turn runs with the settings of this profile, if the source names no other one.
async fn set_profile(source: &Live<'_>, profile: &Value) -> Done<()> {
    if is_true(profile) && !source.is_on("profile").await? {
        source.set("profile", profile).await?;
    }
    Ok(())
}

/// The open chat of a prompt that the terminal program repeated until it closed.
async fn orphan<'a>(
    run: &Live<'a>,
    chat: &Value,
    profile: &Value,
) -> Done<Option<(Live<'a>, Value)>> {
    let Some(store) = run.child("session_store").await? else {
        return Ok(None);
    };
    let Some(entry) = store.make("lookup_by_session_id", [chat]).await? else {
        return Ok(None);
    };
    if entry.is_on("suspended").await? {
        return Ok(None);
    }
    let Some(source) = run.make("_restored_source", [&entry]).await? else {
        return Ok(None);
    };
    let open = "hermes_cli.goals.manager:_get_session_db";
    let Some(store) = run.made_by(open, ()).await? else {
        return Ok(None);
    };
    let id = made("persistence.core.identity:SessionId", &[chat]);
    let Some(row) = store.make("sessions.get", [id]).await? else {
        return Ok(None);
    };
    if row.child("ended_at").await?.is_some() {
        // A closed chat stays quiet.
        return Ok(None);
    }
    let is_theirs = run.other("gateway.session_viewer_automation:viewer_driven");
    let args = (active(run).await?, inside(&source, "chat_id"));
    if is_theirs.says("", args).await? {
        return Ok(None);
    }
    set_profile(&source, profile).await?;
    Ok(Some((source, entry.field("session_key").await?)))
}

/// Starts the turn of a prompt that is due, if the chat has time for it.
async fn fire(run: &Live<'_>, chat: &Value, now: f64, profile: &Value) -> Done<()> {
    let state = run.given("state");
    let [waits, due, route] =
        attributes(&state, ["awaiting_response", "next_due_at", "route"]).await?;
    let waits = is_true(&waits);
    if !waits && due.as_f64().is_some_and(|due| now < due) {
        return Ok(());
    }
    let route = Dictionary::or_empty(Some(&route));
    let place = if route.some("platform").is_some() && route.some("chat_id").is_some() {
        let profile = route.some("profile").unwrap_or(profile);
        run.part_of("_loop_route_source", (Value::from(route.clone()), profile))
            .await?
    } else {
        let find = inside(run, "_orphaned_loop_source");
        run.part_of("_run_in_executor_with_context", (find, chat, profile))
            .await?
    };
    let (source, key): (_, Value) = (place.item(0).await?, place.value(1).await?);
    let Some(source) = source else {
        return Ok(());
    };
    let is_busy =
        async || Done::Ok(is_true(&key) && run.says("_running_agents.__contains__", [&key]).await?);
    if waits {
        // The turn of this round waits or runs. It can also be lost, and then the round ends here.
        if !is_busy().await? {
            tell(run, "_release_dropped_queued_tick", (chat, state, now)).await?;
        }
        return Ok(());
    }
    let Some(app) = run.make("_delivery_adapter_for", [&source]).await? else {
        let warned = run.given("warned_no_route");
        if !warned.says("__contains__", [chat]).await? {
            tell(&warned, "add", [chat]).await?;
            tracing::debug!(
                "loop wakeup: no adapter for platform {} (session {}, profile {})",
                or_nothing(&app_name(&source).await?),
                str_of(chat),
                str_of(profile)
            );
        }
        return Ok(());
    };
    let is_blocked = run.other("hermes_cli.loops:goal_blocks_loop_tick");
    if is_blocked.says("", [chat]).await? {
        return Ok(());
    }
    let mgr = manager(run, LOOP, chat).await?;
    if !mgr.says("is_due", [now]).await? {
        return Ok(());
    }
    let is_busy = is_busy().await?;
    if is_busy
        && !run
            .says("_loop_queues_behind_busy", [inside(&mgr, "state")])
            .await?
    {
        return Ok(());
    }
    if is_paused(run, "loop").await? {
        return Ok(());
    }
    // It writes to the database, so it runs in another thread.
    let write = inside(&mgr, "fire_tick");
    let prompt: Value = run.call("_run_in_executor_with_context", [write]).await?;
    let Some(prompt) = some(&prompt) else {
        return Ok(());
    };
    let wake = Wake {
        run,
        app,
        source: &source,
        mgr: &mgr,
        chat,
        prompt,
        is_busy,
    };
    wake.start().await?;
    // The window shows that the prompt runs now.
    tell(run, "_publish_local_control", [&source]).await
}

async fn app_name(source: &Live<'_>) -> Done<Value> {
    let [app] = attributes(source, ["platform"]).await?;
    Ok(match source.known_field::<Value>("platform.value").await? {
        Some(name) => name,
        None => app,
    })
}

/// One round of a prompt that comes again.
struct Wake<'a, 'b> {
    run: &'b Live<'a>,
    app: Live<'a>,
    source: &'b Live<'a>,
    mgr: &'b Live<'a>,
    chat: &'b Value,
    prompt: &'b Value,
    is_busy: bool,
}

impl Wake<'_, '_> {
    async fn start(&self) -> Done<()> {
        let [claim, quiet_mark] = match self.mgr.child("state").await? {
            Some(state) => attributes(&state, ["queued_turn", "quiet"]).await?,
            None => [Value::Null, Value::Null],
        };
        // The claim names the turn of this round, so that no other turn can end the round.
        let claim = some(&claim).cloned().unwrap_or_default();
        tell(self.run, "_prime_revived_route", (&self.app, self.source)).await?;
        let sent = self.send(&claim, is_true(&quiet_mark)).await;
        if let Err(error) = except(sent)? {
            tracing::warn!(
                "loop wakeup injection failed for {}: {}",
                str_of(self.chat),
                error.text()
            );
            quiet(self.mgr.make("abandon_tick", ()).await)?;
        }
        Ok(())
    }

    async fn send(&self, claim: &Value, is_quiet: bool) -> Done<()> {
        let (run, source, mgr) = (self.run, self.source, self.mgr);
        let is_command = is_command(&str_of(self.prompt));
        let count: Option<Value> = mgr.known_field("state.ticks_fired").await?;
        let [place, topic] = attributes(source, ["chat_id", "thread_id"]).await?;
        tracing::info!(
            "loop wakeup #{} — injecting for {} chat={} thread={}",
            count.as_ref().map_or_else(|| "?".to_owned(), str_of),
            str_of(&app_name(source).await?),
            str_of(&place),
            str_of(&topic)
        );
        if !is_command && self.admit(claim, is_quiet).await? {
            return Ok(());
        }
        if self.is_busy {
            // The chat has no message of a person yet, so the prompt waits until the chat is quiet.
            return mgr.make("abandon_tick", ()).await.map(drop);
        }
        let may = vec![json!(source), "loop".into(), self.chat.clone()];
        let may = bound(run, "_revived_sender_authorized", may);
        if !run
            .says("_authorize_source_prepared", (source, may))
            .await?
        {
            return mgr.make("abandon_tick", ()).await.map(drop);
        }
        // The round of a command ends below, before its turn. So this turn has no round that it could end.
        let claim = if is_command { &"".into() } else { claim };
        let args = (source, self.prompt, claim, self.chat, is_quiet);
        let event = run.part_of("_loop_tick_event", args).await?;
        self.app.make("handle_message", [event]).await?;
        if is_command {
            let args = (inside(mgr, "complete_tick"), "");
            run.make("_run_in_executor_with_context", args).await?;
        }
        Ok(())
    }

    /// Puts the prompt into the queue of the database.
    async fn admit(&self, claim: &Value, is_quiet: bool) -> Done<bool> {
        let named = json!({
            "request_id": claim,
            "heartbeat_session_id": is_quiet.then_some(self.chat),
        });
        let admit = self
            .run
            .other("gateway.session_automation:admit_route_wake");
        let args = (self.run, &self.app, self.source, self.prompt, "loop-tick");
        Ok(is_true(&admit.call_named("", args, named).await?))
    }
}
