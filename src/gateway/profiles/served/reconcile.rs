//! Compares the profiles of this computer with the ones that the gateway serves, and brings the gateway up to date.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    Homes, SERVED, SIGNATURE, SIGNATURES, TO_THREAD, dict_or_new, first_profile, installed, is_set,
    may_pass, own, pairs, path, says, served_homes, signatures,
};
use crate::gateway::{
    profiles::http::{ask, is_a, later, made, text_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

macro_rules! gateway {
    ($name:literal) => {
        concat!(
            "gateway.run_profile_reconcile:GatewayProfileReconcileMixin.",
            $name
        )
    };
}
const UNREADABLE: &str = "_unreadable_signatures";
/// The profiles for which the log already says that another gateway serves them, or that the check took too long.
const WARNED: [&str; 2] = [
    "_profile_own_gateway_warned",
    "_profile_probe_timeout_warned",
];
/// The parts of the answer that have names of profiles.
const LISTS: [&str; 4] = ["added", "removed", "rescanned", "parked"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.run_profile_reconcile:record_served_profiles_off_loop",
        &[],
        |call| Box::pin(async move { Some(Answer::result(record(&call).await)) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.run_profile_reconcile:_profiles_to_serve_off_loop",
        &[],
        |call| {
            Box::pin(async move {
                let mut flags: Homes = call.get("flags")?;
                flags.insert("multiplex".to_owned(), json!(true));
                let list = [Object::name("hermes_cli.profiles:profiles_to_serve")];
                let read = Live::name(&call, TO_THREAD);
                let all = read.call_named::<Value>("", list, json!(flags)).await;
                Some(Answer::result(all))
            })
        },
    )
    .in_step(),
    Rule::flow(gateway!("_reconcile_lock"), &[], |call| {
        Box::pin(async move { Some(Answer::result(lock(&call).await)) })
    }),
    Rule::flow(gateway!("served_profile_names"), &[], |call| {
        Box::pin(async move {
            let own = own(&call);
            let names = async { Ok((served_homes(&own).await?, first_profile(&own).await?)) };
            Some(Answer::result(
                names
                    .await
                    .map(|(homes, first)| json!(served_names(&homes, first))),
            ))
        })
    }),
    Rule::flow(gateway!("_note_served_profiles"), &[], |call| {
        Box::pin(async move { Some(Answer::result(note(&call).await)) })
    }),
    Rule::flow(gateway!("_profile_reconcile_watcher"), &[], |call| {
        Box::pin(async move { Some(Answer::result(watch(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("reconcile_served_profiles"), &[], |call| {
        Box::pin(async move { Some(Answer::result(reconcile(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_apply_profile_changes"), &[], |call| {
        Box::pin(async move {
            let args = json!([
                Object::argument("current"),
                Object::argument("added"),
                Object::argument("removed"),
                Object::argument("changed"),
            ]);
            let named = json!({
                "reason": Object::argument("reason"),
                "live": Object::argument("live"),
                "result": Object::argument("result"),
            });
            let own = own(&call);
            let done = own.part_of_named("_apply_profile_diff", args, named);
            Some(Answer::result(match done.await {
                Ok(done) => done.value::<Value>(0).await,
                Err(error) => Err(error),
            }))
        })
    })
    .in_step(),
    Rule::flow(gateway!("_apply_profile_diff"), &[], |call| {
        Box::pin(async move { Some(Answer::result(apply(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_drop_stale_platform_verdicts"), &[], |call| {
        Box::pin(async move { Some(Answer::result(drop_old_states(&call).await)) })
    }),
    Rule::flow(gateway!("_parked_profile_names"), &[], |call| {
        Box::pin(async move {
            let parked = made(
                "gateway.run_runtime:parked_profile_map",
                json!([Object::argument("self")]),
            );
            let parked = ask::<Value>(&call, "builtins:list", json!([parked]));
            Some(Answer::result(parked.await))
        })
    }),
];

/// The names, with the profile that started the gateway first.
fn served_names(homes: &Homes, first: String) -> Vec<String> {
    let mut rest: Vec<_> = homes
        .keys()
        .filter(|name| **name != first)
        .cloned()
        .collect();
    rest.sort();
    let has_first = homes.is_empty() || homes.contains_key(&first);
    let first = has_first.then_some(first);
    first.into_iter().chain(rest).collect()
}

async fn lock(call: &Call) -> Result<Value, HermesError> {
    let (own, name) = (own(call), "_profile_reconcile_lock");
    if own.child(name).await?.is_none() {
        let lock = Live::name(call, "asyncio:Lock").part_of("", ()).await?;
        own.set(name, lock).await?;
    }
    Ok(json!(own.part(name).await?))
}

/// Reads each state that is missing in a worker thread first, so that the event loop reads no file.
async fn record(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let given: Vec<Tuple<(Value, Value)>> = ask(
        call,
        "builtins:list",
        json!([Object::argument("profile_homes")]),
    )
    .await?;
    let known = known_states(&runner).await?;
    let mut missing = Vec::new();
    for Tuple {
        items: (name, home),
    } in &given
    {
        let name: String = ask(call, "builtins:str", json!([name])).await?;
        if !has_state(known.as_ref(), &name).await? {
            missing.push((name, path(home)));
        }
    }
    if !missing.is_empty() {
        let homes: Vec<_> = missing.iter().map(|(_, home)| home).collect();
        let fresh = signatures(call, &homes).await?;
        let all = Live::name(call, "builtins:dict");
        let all = all
            .part_of("", known.as_ref().map(|known| [known]).as_slice())
            .await?;
        for ((name, _), state) in missing.iter().zip(fresh) {
            all.call::<Value>("__setitem__", json!([name, state]))
                .await?;
        }
        runner.set(SIGNATURES, all).await?;
    }
    let args = json!([Object::argument("active"), given]);
    runner
        .call::<Value>("_record_served_profiles", args)
        .await?;
    Ok(Value::Null)
}

async fn known_states<'a>(runner: &Live<'a>) -> Result<Option<Live<'a>>, HermesError> {
    match runner.child(SIGNATURES).await? {
        Some(known) if known.is_one_of(&["builtins:dict"]).await? => Ok(Some(known)),
        _ => Ok(None),
    }
}

async fn has_state(known: Option<&Live<'_>>, name: &str) -> Result<bool, HermesError> {
    let Some(known) = known else {
        return Ok(false);
    };
    let Truth(has_state) = known.call("get", [name]).await?;
    Ok(has_state)
}

/// Keeps the served profiles and the state of their settings.
async fn note(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let given: Vec<Tuple<(Value, Value)>> = ask(
        call,
        "builtins:list",
        json!([Object::argument("profile_homes")]),
    )
    .await?;
    let known = known_states(&own).await?;
    let (homes, states) = (
        own.other("builtins:dict").part_of("", ()).await?,
        own.other("builtins:dict").part_of("", ()).await?,
    );
    let mut all = Homes::new();
    for Tuple {
        items: (name, home),
    } in given
    {
        let name: String = ask(call, "builtins:str", json!([name])).await?;
        all.insert(name, path(home));
    }
    for (name, home) in &all {
        homes
            .call::<Value>("__setitem__", json!([name, home]))
            .await?;
    }
    own.set(SERVED, homes).await?;
    for (name, home) in &all {
        let state = match &known {
            Some(known) if has_state(Some(known), name).await? => known.call("get", [name]).await?,
            _ => ask::<Value>(call, SIGNATURE, json!([home])).await?,
        };
        states
            .call::<Value>("__setitem__", json!([name, state]))
            .await?;
    }
    own.set(SIGNATURES, states).await?;
    Ok(Value::Null)
}

/// Looks for changes again and again. A program that makes a profile also says so at once, and this check finds what
/// nobody said.
async fn watch(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    own.call::<Value>("_start_primary_platform_watch", ())
        .await?;
    while is_set(&own, "_running").await? {
        ask::<Value>(call, "asyncio:sleep", json!([Object::argument("interval")])).await?;
        if !is_set(&own, "_running").await? {
            break;
        }
        match check(&own).await {
            // A server for settings that does not answer is no reason to stop.
            Err(error) if may_pass(&error) => {
                let kind = error.class_name();
                tracing::warn!("Served-profile reconcile failed; retrying next cycle: {kind}");
            }
            done => done?,
        }
    }
    Ok(Value::Null)
}

async fn check(own: &Live<'_>) -> Result<(), HermesError> {
    let steps = [
        "_sync_hooks_on_consent_change",
        "_reconcile_primary_platforms_if_changed",
        "_reconcile_cron_scheduler",
    ];
    for step in steps {
        own.call::<Value>(step, ()).await?;
    }
    if serves_more(own).await? {
        let why = json!({"reason": "watcher"});
        own.call_named::<Value>("reconcile_served_profiles", (), why)
            .await?;
    }
    Ok(())
}

/// Whether the gateway serves more than one profile. A gateway that started when there was only one can begin with it
/// here.
async fn serves_more(own: &Live<'_>) -> Result<bool, HermesError> {
    Ok(says(own, "_multiplex_on").await? || says(own, "_multiplex_for_added_profile").await?)
}

async fn reconcile(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let reason: String = call.get("reason").unwrap_or_default();
    let mut result = json!({"added": [], "removed": [], "rescanned": [], "parked": []});
    result["reason"] = json!(reason);
    own.call::<Value>("_reconcile_cron_scheduler", ()).await?;
    let why_not = if !serves_more(&own).await? {
        Some(("multiplex", false))
    } else if !is_set(&own, "_running").await? || own.child(SERVED).await?.is_none() {
        // The start of the gateway finds the profiles itself.
        Some(("pending", true))
    } else {
        None
    };
    if let Some((name, value)) = why_not {
        result[name] = json!(value);
        result["served_profiles"] = own.call("served_profile_names", ()).await?;
        return Ok(result);
    }
    let work = async {
        let first = first_profile(&own).await?;
        let mut live = installed(&own, json!({})).await?;
        // A profile that the check below leaves out still exists, so it stays parked.
        let all: HashSet<String> = live.keys().cloned().collect();
        let known = served_homes(&own).await?;
        skip_owned(&own, &first, &known, &mut live).await?;
        let changes = Changes::find(call, &own, &first, &known, &all, &live, &reason).await?;
        let is_known = |name: &str| known.contains_key(name) || name == first;
        let current = live.iter().filter(|(name, _)| is_known(name));
        let current: Homes = current
            .map(|(name, home)| (name.clone(), home.clone()))
            .collect();
        let args = json!([current, changes.added, changes.removed, changes.changed]);
        let named = json!({"reason": reason, "live": live, "result": result});
        own.call_named::<Value>("_apply_profile_changes", args, named)
            .await
    };
    own.within("_reconcile_lock", (), work).await
}

/// Leaves out each new profile that still has a gateway of its own. The check can wait for an answer of that gateway for
/// ever, so it has its own thread and a limit.
async fn skip_owned(
    own: &Live<'_>,
    first: &str,
    known: &Homes,
    live: &mut Homes,
) -> Result<(), HermesError> {
    let mut warned = [HashSet::new(), HashSet::new()];
    for (names, field) in warned.iter_mut().zip(WARNED) {
        let list = made(
            "builtins:list",
            json!([own.child(field).await?.map_or(json!([]), |set| json!(set))]),
        );
        *names = own
            .function::<HashSet<String>>("builtins:list", [list])
            .await?;
    }
    let [warned, warned_late] = warned;
    let (mut owned, mut late) = (Vec::new(), Vec::new());
    let new = live
        .keys()
        .filter(|name| *name != first && !known.contains_key(*name));
    for name in new.cloned().collect::<Vec<_>>() {
        let ask_it = json!([
            Object::name("gateway.status:live_gateway_pid_for_home"),
            live[&name]
        ]);
        let ask_it = later(own, "_run_housekeeping_in_executor", ask_it, json!({}));
        let limit = Object::name("gateway.run_profile_reconcile:_OWN_GATEWAY_PROBE_TIMEOUT_SECS");
        let wait = own.other("asyncio:wait_for");
        match wait
            .call_named::<Value>("", [ask_it], json!({"timeout": limit}))
            .await
        {
            Ok(Value::Null) => continue,
            Ok(_) => {
                if !warned.contains(&name) {
                    tracing::warn!(
                        "[MULTIPLEX] Profile '{name}' still runs its own gateway; stop it before the host can serve this profile"
                    );
                }
                owned.push(name.clone());
            }
            // This proves nothing, so the log says it only one time.
            Err(error) if error.class_name() == "TimeoutError" => {
                let text = format!(
                    "[MULTIPLEX] Own-gateway probe for profile '{name}' timed out; not serving it this cycle"
                );
                if warned_late.contains(&name) {
                    tracing::debug!("{text}");
                } else {
                    tracing::warn!("{text}");
                }
                late.push(name.clone());
            }
            Err(error) => return Err(error),
        }
        live.shift_remove(&name);
    }
    for (names, field) in [owned, late].into_iter().zip(WARNED) {
        own.set(field, json!({"$set": names, "frozen": false}))
            .await?;
    }
    Ok(())
}

/// What a check found.
struct Changes {
    added: Vec<String>,
    removed: Vec<String>,
    changed: Vec<String>,
}

impl Changes {
    async fn find(
        call: &Call,
        own: &Live<'_>,
        first: &str,
        known: &Homes,
        all: &HashSet<String>,
        live: &Homes,
        reason: &str,
    ) -> Result<Self, HermesError> {
        let parked: Vec<String> = own.call("_parked_profile_names", ()).await?;
        for name in parked.iter().filter(|name| !all.contains(*name)) {
            let forget = "gateway.run_runtime:unpark_profile";
            ask::<Value>(call, forget, json!([own, name])).await?;
        }
        let parked: Vec<String> = own.call("_parked_profile_names", ()).await?;
        // The regular check does not try a parked profile again. A person who asks for it does.
        let may_try = |name: &String| reason == "control-socket" || !parked.contains(name);
        let is_new = |name: &&String| *name != first && !known.contains_key(*name) && may_try(name);
        let added: Vec<_> = live.keys().filter(is_new).cloned().collect();
        let is_gone = |name: &&String| *name != first && !live.contains_key(*name);
        let removed = known.keys().filter(is_gone).cloned().collect();
        let is_served = |(name, _): &(&String, &Value)| known.contains_key(*name) && *name != first;
        let (names, homes): (Vec<_>, Vec<_>) = live.iter().filter(is_served).unzip();
        let states = dict_or_new(own, SIGNATURES).await?;
        let unreadable = dict_or_new(own, UNREADABLE).await?;
        let mut changed = Vec::new();
        for (name, state) in names.into_iter().zip(signatures(call, &homes).await?) {
            let old: Value = states.call("get", [name]).await?;
            let bad: Value = unreadable.call("get", [name]).await?;
            if state != old && state != bad {
                changed.push(name.clone());
            }
        }
        Ok(Self {
            added,
            removed,
            changed,
        })
    }
}

/// Adds the name to a part of the answer.
fn say(result: &mut Value, part: &str, name: &str) {
    if let Some(names) = result[part].as_array_mut() {
        names.push(json!(name));
    }
}

/// The answer of the caller, or a new one.
fn begin(call: &Call) -> Value {
    let mut result: Value = call.get("result").unwrap_or_default();
    if result.as_object().is_none_or(Homes::is_empty) {
        result = json!({});
        for list in LISTS {
            result[list] = json!([]);
        }
        result["reason"] = json!(Object::argument("reason"));
    }
    if result.get("parked").is_none() {
        result["parked"] = json!([]);
    }
    result
}

/// Gives each new profile its storage. The result has the ones that got it.
async fn serve(
    call: &Call,
    added: Vec<String>,
    live: &Homes,
    result: &mut Value,
) -> Result<Vec<String>, HermesError> {
    let own = own(call);
    let mut served = Vec::new();
    for name in added {
        let args = json!([name, path(&live[&name])]);
        let problem: Option<String> = own.call("_serve_profile_runtime", args).await?;
        if let Some(problem) = problem {
            park(call, &name, &problem).await?;
            say(result, "parked", &name);
            continue;
        }
        let forget = "gateway.run_runtime:unpark_profile";
        ask::<Value>(call, forget, json!([own, name])).await?;
        served.push(name);
    }
    Ok(served)
}

/// Brings the gateway up to date. A new profile first gets its storage. One whose home has another gateway, or whose
/// storage does not open, is parked.
async fn apply(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let names = |list: &str| call.get::<Vec<String>>(list).unwrap_or_default();
    let (added, removed, changed) = (names("added"), names("removed"), names("changed"));
    let mut current: Homes = call.get("current").unwrap_or_default();
    let live = call.get::<Option<Homes>>("live").flatten();
    let live = live.unwrap_or_else(|| current.clone());
    let mut result = begin(call);
    if added.is_empty() && removed.is_empty() && changed.is_empty() {
        result["served_profiles"] = own.call("served_profile_names", ()).await?;
        return Ok(json!(Tuple {
            items: (result, json!({}))
        }));
    }
    let known = served_homes(&own).await?;
    let states = dict_or_new(&own, SIGNATURES).await?;
    let before = own
        .make("_open_profile_receipts", json!([added, changed]))
        .await?;
    for name in &removed {
        own.call::<Value>("_unserve_profile", json!([name, path(&known[name])]))
            .await?;
        say(&mut result, "removed", name);
    }
    let mut added = serve(call, added, &live, &mut result).await?;
    let served = added.iter().map(|name| (name.clone(), live[name].clone()));
    current.extend(served);
    let first = first_profile(&own).await?;
    let claims = own.make("_live_resource_claims", [&first]).await?;
    let mut start = Start {
        call,
        own: &own,
        states,
        claims: json!(claims),
        result,
        current,
    };
    let mut failed = Vec::new();
    for name in added.clone().iter().chain(&changed) {
        match start.bots(name, changed.contains(name)).await? {
            Started::Yes => {}
            Started::Later => failed.push(name.clone()),
            Started::Parked => added.retain(|added| added != name),
        }
    }
    let Start {
        states,
        mut result,
        mut current,
        ..
    } = start;
    own.set(SIGNATURES, states).await?;
    // A profile can go while its bots connect.
    let now = installed(&own, json!({})).await?;
    let gone = current
        .keys()
        .filter(|name| !now.contains_key(*name) && **name != first);
    for name in gone.cloned().collect::<Vec<_>>() {
        let home = current.shift_remove(&name);
        own.call::<Value>("_unserve_profile", json!([name, path(home)]))
            .await?;
        say(&mut result, "removed", &name);
        added.retain(|added| *added != name);
    }
    let save = "gateway.run_profile_reconcile:record_served_profiles_off_loop";
    ask::<Value>(call, save, json!([own, first, pairs(&current)])).await?;
    for name in &failed {
        forget_failed(&own, name).await?;
    }
    let unreadable = result
        .get("unreadable")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let receipts = own
        .make("_close_profile_receipts", json!([before, unreadable]))
        .await?;
    if !added.is_empty() {
        let recover = "gateway.run_runtime:recover_served_native_rows";
        ask::<Value>(call, recover, json!([own])).await?;
        current.retain(|name, _| added.contains(name));
        own.call::<Value>("_after_profiles_added", json!([pairs(&current)]))
            .await?;
    }
    result["served_profiles"] = own.call("served_profile_names", ()).await?;
    Ok(json!(Tuple {
        items: (result, receipts)
    }))
}

async fn park(call: &Call, name: &str, problem: &str) -> Result<(), HermesError> {
    let park = json!([Object::argument("self"), name, problem]);
    ask::<Value>(call, "gateway.run_runtime:park_profile", park).await?;
    Ok(())
}

/// The next check must try a profile again whose bots did not start. So the gateway does not keep the state of its
/// settings, and no message waits for a bot that is not there.
async fn forget_failed(own: &Live<'_>, name: &str) -> Result<(), HermesError> {
    for field in [SIGNATURES, "_profile_configs"] {
        if let Some(dict) = own.child(field).await?
            && dict.is_one_of(&["builtins:dict"]).await?
        {
            dict.call::<Value>("pop", json!([name, null])).await?;
        }
    }
    Ok(())
}

/// The start of the bots of profiles.
struct Start<'a> {
    call: &'a Call,
    own: &'a Live<'a>,
    states: Live<'a>,
    claims: Value,
    result: Value,
    current: Homes,
}

enum Started {
    Yes,
    /// The next check tries it again.
    Later,
    Parked,
}

impl Start<'_> {
    async fn bots(&mut self, name: &str, is_changed: bool) -> Result<Started, HermesError> {
        let (call, own) = (self.call, self.own);
        let home = path(&self.current[name]);
        // The state from before the start. A change while the bots connect needs another check.
        let state = signatures(call, &[&home]).await?.pop().unwrap_or_default();
        if is_changed {
            own.call::<Value>("_drop_stale_platform_verdicts", [name])
                .await?;
        }
        let args = json!([name, home, self.claims]);
        let error = match own.call::<Value>("_start_one_profile_adapters", args).await {
            Ok(count) => {
                self.states
                    .call::<Value>("__setitem__", json!([name, state]))
                    .await?;
                let unreadable = dict_or_new(own, UNREADABLE).await?;
                unreadable.call::<Value>("pop", json!([name, null])).await?;
                self.report(name, &count, is_changed);
                return Ok(Started::Yes);
            }
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => error,
        };
        let is_kind = |class| is_a(call, &error, Object::name(class));
        if is_kind("gateway.run:MultiplexConfigError").await {
            // The settings are wrong, so the profile is not served without its bots.
            let problem = text_of(call, &error).await;
            tracing::error!("[MULTIPLEX] Profile '{name}' not served: {problem}");
            self.current.shift_remove(name);
            own.call::<Value>("_unserve_profile", json!([name, home]))
                .await?;
            park(call, name, &problem).await?;
            say(&mut self.result, "parked", name);
            return Ok(Started::Parked);
        }
        if is_kind("gateway.run_platform_reconcile:PlatformConfigUnreadable").await {
            // The bots go on with their old settings.
            let args = json!([name, state, error]);
            own.call::<Value>("_note_unreadable_platform_config", args)
                .await?;
            self.result["unreadable"][name] = json!(text_of(call, &error).await);
            return Ok(Started::Yes);
        }
        let kind = error.class_name();
        tracing::error!("[MULTIPLEX] Failed to start adapters for profile '{name}': {kind}");
        self.report(name, &json!(0), is_changed);
        Ok(Started::Later)
    }

    fn report(&mut self, name: &str, count: &Value, is_changed: bool) {
        let reason: String = self.call.get("reason").unwrap_or_default();
        if is_changed {
            tracing::info!(
                "[MULTIPLEX] Re-scanned profile '{name}' after config/.env change ({count} adapter(s) connected)"
            );
            say(&mut self.result, "rescanned", name);
        } else {
            tracing::info!(
                "[MULTIPLEX] Now serving profile '{name}' ({count} adapter(s) connected; {reason})"
            );
            say(&mut self.result, "added", name);
        }
    }
}

/// Before the bots of a changed profile start again, the old states of its apps go. The start writes the ones that are
/// still true.
async fn drop_old_states(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let name: String = call.get("name").unwrap_or_default();
    let mut keep = Vec::new();
    for field in ["_profile_adapters", "_profile_failed_platforms"] {
        let bots = dict_or_new(&own, field).await?;
        let bots = json!([made(
            "builtins:list",
            json!([later(bots, "get", json!([name, {}]), json!({}))])
        )]);
        let bots = own.made_by("builtins:list", bots).await?;
        let Some(bots) = bots else { continue };
        for place in 0..bots.length().await? {
            if let Some(app) = bots.item(place).await? {
                let app = json!([app, "value", app]);
                let app: Value = own.function("builtins:getattr", app).await?;
                let app: String = own.function("builtins:str", [app]).await?;
                keep.push(format!("{name}:{app}"));
            }
        }
    }
    if let Some(noted) = own.child("_unserved_secondary_platforms").await?
        && noted.is_one_of(&["builtins:set"]).await?
    {
        let noted_now = own.made_by("builtins:list", [&noted]).await?;
        for place in 0..noted.length().await? {
            let Some(all) = &noted_now else { break };
            if let Some(entry) = all.item(place).await?
                && entry.value::<Value>(0).await? == name
            {
                noted.call::<Value>("discard", [entry]).await?;
            }
        }
    }
    let write = Live::name(call, "gateway.run:_write_runtime_status_quiet");
    let named = json!({
        "drop_profile_platforms": name,
        "keep_platforms": {"$set": keep, "frozen": false},
    });
    write.call_named::<Value>("", (), named).await?;
    Ok(Value::Null)
}
