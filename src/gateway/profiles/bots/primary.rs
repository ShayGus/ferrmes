//! The changes of the bots of the first profile, and the answers for each profile.

use serde_json::{Map, Value, json};

use super::{
    PRINTS, UNREADABLE, apps_in, gateway, get, keys,
    ledger::{receipt, unreadable, unserved},
    module, name_of, names_of, of_profile, own,
    plan::{Plan, prints},
};
use crate::gateway::{
    profiles::{
        http::{ask, made, part_of, text_of},
        served::{
            SERVED, SIGNATURE, TO_THREAD, dict_in, dict_or_new, first_profile, is_set, method,
            served_homes,
        },
    },
    python::{repr, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, members},
    },
};

const PLAN: &str = "_primary_platform_plan";
/// The apps that a check left out because their packages are missing, with the reason.
const BLOCKED: &str = "_primary_blocked_platforms";
const PLANS: &str = "_profile_platform_plans";
const INSTALLS: &str = "_profile_installs";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("reconcile_profile_platforms"), &[], |call| {
        Box::pin(async move {
            let args = [Object::argument("profile_name")];
            let why = json!({"reason": Object::argument("reason")});
            let own = own(&call);
            let done = own.call_named::<Value>("_reconcile_platforms", args, why);
            Some(Answer::result(done.await))
        })
    })
    .in_step(),
    Rule::flow(gateway!("answer_platform_reconcile"), &[], |call| {
        Box::pin(async move {
            let args = [Object::argument("profile_name")];
            let why = json!({"reason": "control-socket"});
            let own = own(&call);
            let done = own.call_named::<Value>("reconcile_profile_platforms", args, why);
            Some(Answer::result(done.await))
        })
    })
    .in_step(),
    Rule::flow(gateway!("platform_change_ledger"), &[], |call| {
        Box::pin(async move {
            let (own, field) = (own(&call), "_platform_change_ledger");
            let ledger = async {
                if let Some(ledger) = own.child(field).await? {
                    return Ok(ledger);
                }
                let ledger = own
                    .other(module!("PlatformChangeLedger"))
                    .part_of("", ())
                    .await?;
                own.set(field, &ledger).await?;
                Ok(ledger)
            };
            Some(Answer::result(ledger.await.map(|ledger| json!(ledger))))
        })
    }),
    Rule::flow(gateway!("_reconcile_platforms"), &[], |call| {
        Box::pin(async move { Some(Answer::result(reconcile(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_reconcile_primary_locked"), &[], |call| {
        Box::pin(async move { Some(Answer::result(reconcile_first(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_recorded"), &[], |call| {
        Box::pin(async move {
            let receipt = json!(Object::argument("receipt"));
            let own = own(&call);
            let done = own.call::<Value>("platform_change_ledger.record", [&receipt]);
            Some(Answer::result(done.await.map(|_| receipt)))
        })
    }),
    Rule::flow(gateway!("_reconcile_secondary_locked"), &[], |call| {
        Box::pin(async move { Some(Answer::result(reconcile_other(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_profile_installs"), &[], |call| {
        Box::pin(async move {
            let dict = dict_in(&own(&call), "_profile_installs_pending").await;
            Some(Answer::result(dict.map(|dict| json!(dict))))
        })
    }),
    Rule::flow(gateway!("_note_profile_installs"), &[], |call| {
        Box::pin(async move { Some(Answer::result(note_installs(&call).await)) })
    }),
    Rule::flow(gateway!("_open_profile_receipts"), &[], |call| {
        Box::pin(async move { Some(Answer::result(open(&call).await)) })
    }),
    Rule::flow(gateway!("_close_profile_receipts"), &[], |call| {
        Box::pin(async move { Some(Answer::result(close(&call).await)) })
    }),
    Rule::flow(gateway!("platform_plan_in_flight"), &[], |call| {
        Box::pin(async move {
            let own = own(&call);
            let plan = match call.get::<String>("profile_name") {
                None => own.child(PLAN).await,
                Some(profile) => of_profile(&own, PLANS, &profile).await,
            };
            Some(Answer::result(plan.map(|plan| json!(plan))))
        })
    }),
    Rule::flow(gateway!("_refresh_explicit_plugins"), &[], |call| {
        Box::pin(async move { Some(Answer::result(refresh_plugins(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_apply_primary_platform_plan"), &[], |call| {
        Box::pin(async move { Some(Answer::result(apply(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_primary_claim_refused"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_refused(&call).await)) })
    }),
    Rule::flow(gateway!("_retire_primary_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(retire(&call).await)) })
    })
    .in_step(),
];

/// Takes over the changes of one profile now.
async fn reconcile(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let first = first_profile(&own).await?;
    if !is_set(&own, "_running").await? {
        return Ok(json!({
            "applied": false,
            "pending": true,
            "error": "gateway is not running yet",
        }));
    }
    let only_chats = "gateway.run_sessions_only:runner_sessions_only";
    let Truth(only_chats) = ask(call, only_chats, json!([own])).await?;
    if only_chats {
        let why = Object::name("gateway.run_sessions_only:SESSIONS_ONLY_RECONCILE_ERROR");
        return Ok(json!({"applied": false, "error": why}));
    }
    let reason = Object::argument("reason");
    if let Some(profile) = call
        .get::<String>("profile_name")
        .filter(|name| *name != first)
    {
        if served_homes(&own)
            .await?
            .get(&profile)
            .is_none_or(Value::is_null)
        {
            let error = format!("profile '{profile}' is not served by this gateway");
            return Ok(json!({"applied": false, "error": error}));
        }
        let work = own.call::<Value>("_reconcile_secondary_locked", json!([profile, reason]));
        return own.within("_reconcile_lock", (), work).await;
    }
    let work = async {
        // Before the read, so the next check sees a change that comes now.
        let home: Value = own.call("_primary_platform_home", ()).await?;
        let state = Live::name(call, TO_THREAD);
        let state = state
            .make("", json!([Object::name(SIGNATURE), home]))
            .await?;
        let args = json!([first, state, reason]);
        own.call::<Value>("_reconcile_primary_locked", args).await
    };
    own.within("_reconcile_lock", (), work).await
}

async fn reconcile_first(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let done = change_first(&own).await;
    own.set(PLAN, Value::Null).await?;
    let first: String = call.get("primary").unwrap_or_default();
    let known = async || own.part("_unreadable_platform_configs").await;
    let (plan, installed, written) = match done {
        Err(error) if error.is(UNREADABLE) => {
            // The next change that can be read is a change as always.
            let note = json!([first, Object::argument("signature"), error]);
            own.call::<Value>("_note_unreadable_platform_config", note)
                .await?;
            let states: Value = own.call("_primary_platform_states", ()).await?;
            let answer = unreadable(&first, &text_of(call, &error).await, &states, &json!([]));
            return own.call("_recorded", [answer]).await;
        }
        done => done?,
    };
    let mut state: Value = call.get("signature").unwrap_or_default();
    // The install of a plugin writes to the settings too. That is no change by a person.
    if !written.is_null()
        && let Some(first) = state["$tuple"].get_mut(0)
    {
        *first = written;
    }
    own.set("_primary_platform_signature", state).await?;
    known()
        .await?
        .call::<Value>("pop", json!([first, null]))
        .await?;
    let states: Value = own.call("_primary_platform_states", ()).await?;
    let blocked = dict_or_new(&own, BLOCKED).await?;
    let apps = [&plan.start[..], &plan.restart, &plan.stop];
    let blocked = made("builtins:dict", json!([blocked]));
    let answer = receipt(&json!(first), apps, states, blocked, installed);
    own.call("_recorded", [answer]).await
}

async fn change_first(own: &Live<'_>) -> Result<(Plan, Value, Value), HermesError> {
    let reason = [Object::argument("reason")];
    let Truth(has_files) = own.call("_primary_config_is_file_backed", ()).await?;
    if !has_files {
        let plan = own.call("_refresh_explicit_plugins", reason).await?;
        return Ok((of_python(&plan)?, json!([]), Value::Null));
    }
    let done: Tuple<(Value, Value, Value)> =
        own.call("_apply_primary_platform_plan", reason).await?;
    let (plan, installed, written) = done.items;
    let installed = json!(members(&installed).cloned().unwrap_or_default());
    Ok((of_python(&plan)?, installed, written))
}

/// The plan in the object of Python.
fn of_python(plan: &Value) -> Result<Plan, HermesError> {
    serde_json::from_value(plan["f"].clone())
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

async fn reconcile_other(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile: String = call.get("profile_name").unwrap_or_default();
    let served = dict_or_new(&own, SERVED).await?;
    let served = made("builtins:dict", json!([served]));
    let args = json!([served, [], [], [profile]]);
    let why = json!({"reason": Object::argument("reason")});
    let done = own.part_of_named("_apply_profile_diff", args, why).await?;
    let receipts = done.part_of("__getitem__", [1]).await?;
    receipts.call("__getitem__", [profile]).await
}

async fn note_installs(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile = Object::argument("profile_name");
    let list = own
        .part_of("_profile_installs.setdefault", json!([profile, []]))
        .await?;
    list.call("extend", [Object::argument("installed")]).await
}

/// What runs for each of these profiles before a change. A profile that the gateway serves again begins with nothing.
async fn open(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let names = async |list: &str| {
        ask::<Vec<String>>(call, "builtins:list", json!([Object::argument(list)])).await
    };
    let (added, changed) = (names("added").await?, names("changed").await?);
    for profile in &added {
        own.call::<Value>("platform_change_ledger.forget", [profile])
            .await?;
    }
    let plans = own.child(PLANS).await?;
    let mut before = Map::new();
    for profile in added.into_iter().chain(changed) {
        if let Some(plans) = &plans {
            plans.call::<Value>("pop", json!([profile, null])).await?;
        }
        let forget = format!("{INSTALLS}.pop");
        own.call::<Value>(&forget, json!([profile, null])).await?;
        let running = own.call("_secondary_running_platforms", [&profile]).await?;
        before.insert(profile, running);
    }
    Ok(Value::Object(before))
}

/// The answer for each profile after a change.
async fn close(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let before: Map<String, Value> = call.get("before").unwrap_or_default();
    let bad: Map<String, Value> = call.get("unreadable").unwrap_or_default();
    let served = served_homes(&own).await?;
    let plans = own.child(PLANS).await?;
    let mut receipts = Map::new();
    for (profile, was) in before {
        let was = members(&was).cloned().unwrap_or_default();
        let args = json!([profile, null]);
        let plan: Value = match &plans {
            Some(plans) => plans.call("pop", args).await?,
            None => Value::Null,
        };
        let plan = if plan.is_null() {
            Plan::default()
        } else {
            of_python(&plan)?
        };
        let args = json!([profile, []]);
        let installed: Value = own.call(&format!("{INSTALLS}.pop"), args).await?;
        let receipt = if served.contains_key(&profile) {
            let states: Value = own.call("_secondary_platform_states", [&profile]).await?;
            if let Some(error) = bad.get(&profile) {
                unreadable(&profile, &str_of(error), &states, &installed)
            } else {
                let now: Value = own.call("_secondary_running_platforms", [&profile]).await?;
                let is_new = |app: &&Value| !was.contains(app) && !plan.restart.contains(app);
                let started = members(&now).into_iter().flatten().filter(is_new);
                let started: Vec<_> = started.cloned().collect();
                let apps = [&started[..], &plan.restart, &plan.stop];
                receipt(&json!(profile), apps, states, json!({}), installed)
            }
        } else {
            unserved(&profile, &was)
        };
        let receipt = own.call("_recorded", [receipt]).await?;
        receipts.insert(profile, receipt);
    }
    Ok(Value::Object(receipts))
}

/// With settings that did not come from the home, only the code of a plugin can change.
async fn refresh_plugins(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let nothing = Plan::default();
    let reason: String = call.get("reason").unwrap_or_default();
    let Some(config) = own.child("config").await? else {
        return Ok(nothing.to_python());
    };
    if !["plugin-reloaded", "reload-plugins"].contains(&reason.as_str()) {
        return Ok(nothing.to_python());
    }
    let built = dict_or_new(&own, PRINTS).await?;
    let built: Value = built.field("").await?;
    let mut items = Vec::new();
    let mut plan = nothing;
    for (app, old) in prints(&built).unwrap_or_default() {
        let settings = config.make("platforms.get", [&app]).await?;
        let Some(settings) = settings.filter(|_| !old.plugin.is_empty()) else {
            continue;
        };
        let read = json!([method("_primary_build_print"), app, settings]);
        let new: Value = ask(call, TO_THREAD, read).await?;
        let plugin = new["f"]["plugin"].as_str().unwrap_or_default();
        if !plugin.is_empty() && plugin != old.plugin {
            plan.restart.push(app.clone());
            items.push(Tuple {
                items: (app, settings, new),
            });
        }
    }
    if plan.has_work() {
        own.set(PLAN, plan.to_python()).await?;
        for app in &plan.restart {
            own.call::<Value>("_retire_primary_platform", [app]).await?;
        }
        own.call::<Value>("_hot_start_primary_platforms", [items])
            .await?;
    }
    Ok(plan.to_python())
}

/// The result is the plan, the plugins that came first, and the state of the settings after their install.
async fn apply(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let load = [method("_load_primary_platforms_now")];
    let done = own.part_of("_run_housekeeping_in_executor", load).await?;
    let part = |place: usize| made("operator:getitem", json!([done, place]));
    let (fresh, wanted) = (
        done.part_of("__getitem__", [0]).await?,
        done.part_of("__getitem__", [1]).await?,
    );
    own.set(BLOCKED, part(2)).await?;
    let built = dict_in(&own, PRINTS).await?;
    let mut live = apps_in(&own, "adapters").await?;
    live.extend(apps_in(&own, "_failed_platforms").await?);
    let new = made("operator:itemgetter", json!([1]));
    let values = made("operator:call", json!([part_of(&wanted, "values")]));
    let new = made(
        "builtins:zip",
        json!([wanted, made("builtins:map", json!([new, values]))]),
    );
    let new: Value = ask(call, "builtins:dict", json!([new])).await?;
    let old: Value = built.field("").await?;
    let bots = |dict: &Value| prints(dict).unwrap_or_default();
    let plan = Plan::find(&bots(&new), &bots(&old), &live);
    for app in &plan.forget {
        built.call::<Value>("pop", json!([app, null])).await?;
    }
    let config = own.part("config").await?;
    let settings = config.part("platforms").await?;
    let new = fresh.part("platforms").await?;
    let publish = module!("publish_runner_owned_settings");
    ask::<Value>(call, publish, json!([settings, new])).await?;
    let result = json!(Tuple {
        items: (plan.to_python(), part(3), part(4))
    });
    if !plan.has_work() {
        return Ok(result);
    }
    own.set(PLAN, plan.to_python()).await?;
    let reason: String = call.get("reason").unwrap_or_default();
    let [starts, restarts, stops] =
        [&plan.start, &plan.restart, &plan.stop].map(|apps| repr(&json!(names_of(apps))));
    tracing::info!("Platform reconcile ({reason}): start={starts} restart={restarts} stop={stops}");
    for app in plan.stop.iter().chain(&plan.restart) {
        own.call::<Value>("_retire_primary_platform", [app]).await?;
    }
    let known = keys(&new).await?;
    for app in &plan.stop {
        built.call::<Value>("pop", json!([app, null])).await?;
        if known.contains(app) {
            let new = made("operator:getitem", json!([new, app]));
            config
                .call::<Value>("platforms.__setitem__", json!([app, new]))
                .await?;
        } else {
            config
                .call::<Value>("platforms.pop", json!([app, null]))
                .await?;
        }
    }
    let mut items = Vec::new();
    for app in plan.restart.iter().chain(&plan.start) {
        let bot = wanted.part_of("__getitem__", [app]).await?;
        items.push(Tuple {
            items: (app, bot.item(0).await?, bot.item(1).await?),
        });
    }
    own.call::<Value>("_hot_start_primary_platforms", [items])
        .await?;
    Ok(result)
}

/// Whether another profile has this bot already. Two programs must not read the messages of one bot.
async fn is_refused(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    let first = first_profile(&own).await?;
    let app = Object::argument("platform");
    let owners = own.part_of("_current_claim_owners", ()).await?;
    let others = Live::name(call, "builtins:dict").part_of("", ()).await?;
    let all = owners.part_of("items", ()).await?;
    let all = Live::name(call, "builtins:list").part_of("", [all]).await?;
    for place in 0..all.length().await? {
        if let Some(pair) = all.item(place).await?
            && pair.value::<Value>(1).await? != first
        {
            others.call::<Value>("update", [[pair]]).await?;
        }
    }
    let claims = json!([app, Object::argument("adapter")]);
    let claims = own.part_of("_adapter_claims", claims).await?;
    for (place, kind) in ["credential", "listener"].into_iter().enumerate() {
        let Some(claim) = claims.item(place).await? else {
            continue;
        };
        let args = json!([claim, others, first, app, kind]);
        let Truth(is_refused) = own.call("_refuse_duplicate_claim", args).await?;
        if is_refused {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes one bot down after its answers are out. A connection that starts now finds its place gone and stops.
async fn retire(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let app: Value = call.get("platform").unwrap_or_default();
    if let Some(waiting) = own.child("_failed_platforms").await? {
        waiting.call::<Value>("pop", json!([app, null])).await?;
    }
    let bots = own.part("adapters").await?;
    let Some(bot) = get(&bots, &app).await? else {
        return Ok(Value::Null);
    };
    own.call::<Value>("_await_adapter_turns", json!([app, bot]))
        .await?;
    let bots = own.part("adapters").await?;
    if let Some(now) = get(&bots, &app).await?
        && now.same(&bot).await?
    {
        bots.call::<Value>("pop", json!([app, null])).await?;
    }
    own.call::<Value>("_bounded_adapter_teardown", json!([bot, app]))
        .await?;
    say_disabled(&own, name_of(&app)).await
}

/// The state of the bot for other programs.
pub(super) async fn say_disabled(own: &Live<'_>, name: &str) -> Result<Value, HermesError> {
    let state = json!({"platform_state": "disabled", "error_code": null, "error_message": null});
    own.call_named("_update_platform_runtime_status", [name], state)
        .await
}
