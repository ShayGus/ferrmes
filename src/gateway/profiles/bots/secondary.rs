//! The changes of the bots of all profiles after the first one.

use serde_json::{Value, json};

use super::{
    HOME_SCOPE, gateway, get, keys, module, name_of, of_profile, own,
    plan::{Plan, prints},
    primary::say_disabled,
    states::running,
};
use crate::gateway::{
    profiles::{
        http::{ask, made, part_of},
        served::{TO_THREAD, and_then_always, dict_in, dict_or_new, is_set, method},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, members},
    },
};

const LATE: &str = gateway!("_retire_secondary_platform.<locals>.settled");
const PRINTS: &str = "_profile_build_prints";
const HELD: &str = "_secondary_held_claims";
const RESCAN: &str = "_rescan_on_release.add";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_note_secondary_build"), &[], |call| {
        Box::pin(async move { Some(Answer::result(note(&call).await)) })
    }),
    Rule::plain(gateway!("_secondary_build_print"), &[], |_| {
        let args = ["platform", "platform_config", "profile_home"].map(Object::argument);
        Some(made(module!("platform_build_print"), json!(args)).into())
    }),
    Rule::flow(gateway!("_retire_stale_profile_platforms"), &[], |call| {
        Box::pin(async move { Some(Answer::result(retire_old(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_disown_removed_secondary_bots"), &[], |call| {
        Box::pin(async move { Some(Answer::result(disown(&call).await)) })
    }),
    Rule::flow(gateway!("_retire_secondary_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(retire(&call).await)) })
    })
    .in_step(),
    Rule::flow(LATE, &[], |call| {
        Box::pin(async move {
            let own = own(&call);
            let args = json!([Object::argument("profile_name"), "reconnect-settled"]);
            let done = own.call::<Value>("_schedule_platform_reconcile", args);
            Some(Answer::result(done.await))
        })
    }),
];

async fn note(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let all = dict_in(&own, PRINTS).await?;
    let its = json!([Object::argument("profile_name"), {}]);
    let its = all.part_of("setdefault", its).await?;
    let print = Live::argument(call, "build_print")
        .make("built", ())
        .await?;
    its.call("__setitem__", json!([Object::argument("platform"), print]))
        .await
}

/// Takes down the bots that the profile does not want any more or that need a new start. The start of the bots of the
/// profile then makes what is missing.
async fn retire_old(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile: String = call.get("profile_name").unwrap_or_default();
    let home = json!(Object::argument("profile_home"));
    let mut live = Vec::new();
    if let Some(bots) = of_profile(&own, "_profile_adapters", &profile).await? {
        live = keys(&bots).await?;
    }
    let waiting = match of_profile(&own, "_profile_failed_platforms", &profile).await? {
        Some(waiting) => waiting,
        None => Live::name(call, "builtins:dict").part_of("", ()).await?,
    };
    live.extend(keys(&waiting).await?);
    let built = dict_or_new(&own, PRINTS).await?;
    let built = built.part_of("setdefault", json!([profile, {}])).await?;
    let new = wanted(call, &home).await?;
    let old: Value = built.field("").await?;
    let bots = |dict: &Value| prints(dict).unwrap_or_default();
    let plan = Plan::find(&bots(&new), &bots(&old), &live);
    for app in &plan.forget {
        built.call::<Value>("pop", json!([app, null])).await?;
    }
    let plans = dict_in(&own, "_profile_platform_plans").await?;
    plans
        .call::<Value>("__setitem__", json!([profile, plan.to_python()]))
        .await?;
    for app in plan.stop.iter().chain(&plan.restart) {
        let claimed = Object::argument("claimed");
        let args = json!([profile, home, app, waiting, claimed]);
        own.call::<Value>("_retire_secondary_platform", args)
            .await?;
        built.call::<Value>("pop", json!([app, null])).await?;
        let what = if plan.restart.contains(app) {
            "restarting"
        } else {
            "stopped"
        };
        tracing::info!(
            "Platform reconcile: {} {what} (profile: {profile})",
            name_of(app)
        );
    }
    own.call::<Value>("_disown_removed_secondary_bots", json!([profile, new]))
        .await?;
    Ok(Value::Null)
}

/// The apps that shall have a bot, with what each bot is made from. A worker thread with the scope of the profile reads
/// that.
async fn wanted(call: &Call, home: &Value) -> Result<Value, HermesError> {
    let settings = Live::argument(call, "current").part("platforms").await?;
    let (mut apps, mut configs) = (Vec::new(), Vec::new());
    let find = async {
        for app in keys(&settings).await? {
            let config = settings.part_of("__getitem__", [&app]).await?;
            let has_token = "gateway.run:_platform_has_bot_credential";
            if is_set(&config, "enabled").await?
                && ask::<Truth>(call, has_token, json!([app, config])).await?.0
            {
                apps.push(app);
                configs.push(config);
            }
        }
        Live::name(call, "contextvars:copy_context")
            .part_of("", ())
            .await
    };
    let scope = Live::name(call, HOME_SCOPE);
    let no_secrets = json!({"hydrate_secrets": false});
    let context = scope.within_named("", [home], no_secrets, find).await?;
    // Python makes the list only when the thread reads it.
    let print = made(
        "functools:partial",
        json!([method("_secondary_build_print"), home]),
    );
    let all = made("builtins:map", json!([print, apps, configs]));
    let all = made("builtins:zip", json!([apps, all]));
    let read = json!([part_of(&context, "run"), Object::name("builtins:dict"), all]);
    ask(call, TO_THREAD, read).await
}

/// A profile keeps its bot while the bot has no connection, so no other profile answers for it. It loses the bot only
/// when the settings do not have it any more, and when nothing of it runs.
async fn disown(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile: String = call.get("profile_name").unwrap_or_default();
    let Some(owned) = of_profile(&own, "_profile_bot_platforms", &profile).await? else {
        return Ok(Value::Null);
    };
    let owned: Value = owned.field("").await?;
    let wanted = keys(&Live::argument(call, "wanted")).await?;
    let runs = running(&own, &profile).await?;
    let mut held = Vec::new();
    if let Some(all) = own.child(HELD).await? {
        held = keys(&all).await?;
    }
    if let Some(all) = own.child("_teardown_held_claims").await? {
        let key = made("operator:itemgetter", json!([1]));
        let values = made("operator:call", json!([part_of(all, "values")]));
        let more = json!([made("builtins:map", json!([key, values]))]);
        held.extend(ask::<Vec<Value>>(call, "builtins:list", more).await?);
    }
    for app in members(&owned).into_iter().flatten() {
        if wanted.contains(app) || runs.contains(app) {
            continue;
        }
        let key = json!({"$tuple": [profile, app]});
        if held.contains(&key) {
            own.call::<Value>(RESCAN, [key]).await?;
        } else {
            own.call::<Value>("_disown_secondary_platform", json!([profile, app]))
                .await?;
        }
    }
    Ok(Value::Null)
}

/// Takes one bot of another profile down.
async fn retire(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile: String = call.get("profile_name").unwrap_or_default();
    let app: Value = call.get("platform").unwrap_or_default();
    cancel(call, &own, &profile, &app).await?;
    let its_bots = "_profile_adapters";
    let Some(bots) = of_profile(&own, its_bots, &profile).await? else {
        return Ok(Value::Null);
    };
    let Some(bot) = get(&bots, &app).await? else {
        return Ok(Value::Null);
    };
    own.call::<Value>("_await_adapter_turns", json!([app, bot]))
        .await?;
    if let Some(now) = get(&bots, &app).await?
        && now.same(&bot).await?
    {
        bots.call::<Value>("pop", json!([app, null])).await?;
    }
    let claims = own.part_of("_adapter_claims", json!([app, bot])).await?;
    let claimed = Live::argument(call, "claimed");
    for place in 0..claims.length().await? {
        if let Some(claim) = claims.item(place).await?
            && claimed.call::<Value>("get", [&claim]).await? == profile
        {
            claimed.call::<Value>("__delitem__", [claim]).await?;
        }
    }
    let hold = json!([profile, app, bot, claims]);
    own.call::<Value>("_hold_secondary_claims", hold).await?;
    let stop = own.call_named::<Value>(
        "_bounded_adapter_teardown",
        json!([bot, app]),
        json!({"profile": profile}),
    );
    let scope = Live::name(call, HOME_SCOPE);
    let home = [Object::argument("profile_home")];
    let stop = scope.within_named("", home, json!({"hydrate_secrets": false}), stop);
    and_then_always(stop, async {
        let free = json!([profile, app, bot]);
        own.call::<Value>("_release_secondary_claims", free).await?;
        Ok(())
    })
    .await?;
    say_disabled(&own, &format!("{profile}:{}", name_of(&app))).await
}

/// Ends a connection that is on its way. Its hold on the bot must be gone before a new bot starts, and if it needs too
/// long, the gateway looks at the profile again when it is over.
async fn cancel(
    call: &Call,
    own: &Live<'_>,
    profile: &str,
    app: &Value,
) -> Result<(), HermesError> {
    let task = Live::argument(call, "queued")
        .later("pop", json!([app, null]))
        .await?;
    let Some(task) = task else {
        return Ok(());
    };
    if !task.is_one_of(&["asyncio:Task"]).await? || task.call::<Truth>("done", ()).await?.0 {
        return Ok(());
    }
    task.call::<Value>("cancel", ()).await?;
    let limit: Value = own.call("_adapter_disconnect_timeout_secs", ()).await?;
    let wait = Live::name(call, "asyncio:wait");
    wait.make_named("", [[&task]], json!({"timeout": limit}))
        .await?;
    let Truth(is_over) = task.call("done", ()).await?;
    if is_over {
        return Ok(());
    }
    tracing::info!(
        "Platform reconcile: {} reconnect still settling; rebuilding when it does (profile: {profile})",
        name_of(app)
    );
    let key = Tuple {
        items: (profile, app),
    };
    let hold = match own.child(HELD).await? {
        Some(held) => held.make("get", [&key]).await?,
        None => None,
    };
    let holder = match hold {
        Some(hold) => hold.item(0).await?,
        None => None,
    };
    if let Some(holder) = holder
        && holder.same(&task).await?
    {
        own.call::<Value>(RESCAN, [key]).await?;
    } else {
        let known = json!({"self": own, "profile_name": profile});
        let settled = own.callback(LATE, known, &["task"]).await?;
        task.call::<Value>("add_done_callback", [settled]).await?;
    }
    Ok(())
}
