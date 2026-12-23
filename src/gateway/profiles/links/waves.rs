//! The start of the bots of all other profiles. Bots that could take the token or the port from each other start one
//! after the other, and the rest starts at the same time.

use serde_json::{Value, json};

use super::{HEALERS, HELD, OTHERS, Seconds, gateway, has, healer, name_of, of_app, own, recovery};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of},
        links::limits::in_scope,
        served::{and_then_always, quiet, says},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, members},
    },
};

const ONE: &str = healer!("_connect_profile_adapter_wave.<locals>._run_one");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(healer!("_connect_staged_profile_adapters"), &[], |call| {
        Box::pin(async move { Some(Answer::result(connect_all(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_connect_profile_adapter_wave"), &[], |call| {
        Box::pin(async move { Some(Answer::result(connect_wave(&call).await)) })
    })
    .in_step(),
    Rule::flow(ONE, &[], |call| {
        Box::pin(async move { Some(Answer::result(connect_one(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_cancel_and_drain_wave_tasks"), &[], |call| {
        Box::pin(async move { Some(Answer::result(cancel(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_cleanup_abandoned_staged"), &[], |call| {
        Box::pin(async move { Some(Answer::result(clean(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_connect_prepared_profile_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(connect(&call).await)) })
    })
    .in_step(),
];

/// A bot that is ready for its connection.
struct Item<'a> {
    object: Live<'a>,
    profile: String,
    home: Value,
    app: Value,
    bot: Live<'a>,
}

impl<'a> Item<'a> {
    async fn of(object: Live<'a>) -> Result<Self, HermesError> {
        Ok(Self {
            profile: object.field("profile_name").await?,
            home: object.field("profile_home").await?,
            app: object.field("platform").await?,
            bot: object.part("adapter").await?,
            object,
        })
    }

    async fn all(list: &Live<'a>) -> Result<Vec<Self>, HermesError> {
        let mut all = Vec::new();
        for place in 0..list.length().await? {
            if let Some(item) = list.item(place).await? {
                all.push(Self::of(item).await?);
            }
        }
        Ok(all)
    }

    /// The number of the bot in the lists of the ones that started or ended.
    fn number(&self) -> Value {
        made("builtins:id", json!([self.bot]))
    }

    async fn is_in(&self, set: &Live<'_>) -> Result<bool, HermesError> {
        let Truth(is_there) = set.call("__contains__", [self.number()]).await?;
        Ok(is_there)
    }

    async fn free(&self, own: &Live<'_>) -> Result<(), HermesError> {
        let args = json!([self.profile, self.app, self.bot]);
        own.call::<Value>("_release_secondary_claims", args).await?;
        Ok(())
    }

    /// Ends the bot in the scope of its profile.
    async fn end(&self, call: &Call, own: &Live<'_>) -> Result<(), HermesError> {
        let args = json!([self.bot, self.app]);
        let end = own.call::<Value>("_safe_adapter_disconnect", args);
        in_scope(call, &self.home, end).await?;
        Ok(())
    }
}

/// Starts round after round, until each bot is connected or refused.
async fn connect_all(call: &Call) -> Result<i64, HermesError> {
    let own = own(call);
    let batch = Live::argument(call, "batch");
    let (claimed, failed) = (
        Object::argument("claimed"),
        Object::argument("transient_failed"),
    );
    let mut count = 0;
    while says(&batch, "has_work").await? {
        let wave = batch.part_of("take_wave", ()).await?;
        if wave.is_true().await? {
            let args = json!([wave, claimed, failed]);
            count += own
                .call::<i64>("_connect_profile_adapter_wave", args)
                .await?;
        }
        let rest = batch.part_of("take_deferred", ()).await?;
        if !rest.is_true().await? {
            break;
        }
        let stage = async {
            for item in Item::all(&rest).await? {
                let (profile, app) = (&item.profile, &item.app);
                let bots = json!([profile, made("builtins:dict", json!([]))]);
                let bots = own.part_of(&format!("{OTHERS}.setdefault"), bots).await?;
                let key = Tuple {
                    items: (profile, app),
                };
                if bots.call::<Truth>("__contains__", [app]).await?.0
                    || of_app(&own, HEALERS, profile, app).await?.is_some()
                    || has(&own, HELD, key).await?
                {
                    continue;
                }
                let args = json!([item.object, claimed, batch]);
                own.call::<Value>("_stage_or_defer_adapter", args).await?;
            }
            Ok(())
        };
        if let Err(error) = stage.await {
            let free = part_of(&own, "_release_secondary_claims");
            batch.call::<Value>("rollback", [free]).await?;
            return Err(error);
        }
    }
    Ok(count)
}

/// Connects the bots of one round at the same time. Each one has its own task, so it also has its own scope.
async fn connect_wave(call: &Call) -> Result<i64, HermesError> {
    let own = own(call);
    let wave = Live::argument(call, "wave");
    if !wave.is_true().await? {
        return Ok(0);
    }
    let set = Live::name(call, "builtins:set");
    let (started, ended) = (set.part_of("", ()).await?, set.part_of("", ()).await?);
    let mut tasks: Vec<Live<'_>> = Vec::new();
    let clean = async || {
        let args = json!([wave, started, ended]);
        own.call::<Value>("_cleanup_abandoned_staged", args).await
    };
    let work = async {
        let mut apps: Vec<Value> = Vec::new();
        let count = wave.length().await?;
        for place in 0..count {
            apps.push(
                wave.part_of("__getitem__", [place])
                    .await?
                    .field("platform")
                    .await?,
            );
        }
        let slowest: Value = own.call("_max_boot_timeout_platform", [apps]).await?;
        let known = json!({
            "self": own,
            "claimed": Object::argument("claimed"),
            "transient_failed": Object::argument("transient_failed"),
            "started": started,
            "disconnected": ended,
            "boot_platform": slowest,
        });
        let start = own.callback(ONE, known, &["item"]).await?;
        let item = |place: usize| made("operator:getitem", json!([wave, place]));
        if count == 1 {
            return Ok(vec![
                ask(call, "operator:call", json!([start, item(0)])).await?,
            ]);
        }
        let create = Live::name(call, "asyncio:create_task");
        for place in 0..count {
            let work = later(&start, "__call__", json!([item(place)]), json!({}));
            tasks.extend(create.later("", [work]).await?);
        }
        let gather = Live::name(call, "asyncio:gather");
        let results = gather
            .call_named::<Vec<Value>>("", &tasks, json!({"return_exceptions": true}))
            .await?;
        Ok(results)
    };
    let work = work.await;
    let results = match work {
        Ok(results) => results,
        Err(error) => {
            own.call::<Value>("_cancel_and_drain_wave_tasks", [&tasks])
                .await?;
            clean().await?;
            return Err(error);
        }
    };
    let first = results.iter().find(|result| result.is_object());
    if let Some(error) = first {
        let error = serde_json::from_value(error.clone())
            .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
        clean().await?;
        return Err(error);
    }
    Ok(results.iter().filter_map(Value::as_i64).sum())
}

async fn connect_one(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let item = Live::argument(call, "item");
    let given = Object::argument;
    let named = json!({
        "started": given("started"),
        "disconnected": given("disconnected"),
        "boot_platform": given("boot_platform"),
    });
    let args = json!([item, given("claimed")]);
    let done = own.call_named("_connect_prepared_profile_adapter", args, named);
    match (done.await, Live::optional(call, "transient_failed")) {
        (Err(error), Some(failed)) if !error.is_cancel() => {
            let profile: String = item.field("profile_name").await?;
            let kind = error.class_name();
            tracing::error!("Failed to start adapters for profile '{profile}': {kind}");
            failed.call::<Value>("add", [profile]).await?;
            Ok(json!(0))
        }
        (done, _) => done,
    }
}

async fn cancel(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let list = Live::argument(call, "tasks");
    let mut tasks = Vec::new();
    for place in 0..list.length().await? {
        tasks.extend(list.item(place).await?);
    }
    if tasks.is_empty() {
        return Ok(Value::Null);
    }
    for task in &tasks {
        if !says(task, "done").await? {
            task.call::<Value>("cancel", ()).await?;
        }
    }
    let Seconds(timeout) = own.call("_adapter_disconnect_timeout_secs", ()).await?;
    if timeout <= 0.0 {
        let gather = Live::name(call, "asyncio:gather");
        gather
            .call_named::<Value>("", &tasks, json!({"return_exceptions": true}))
            .await?;
        return Ok(Value::Null);
    }
    let wait = Live::name(call, "asyncio:wait");
    wait.call_named::<Value>("", [&list], json!({"timeout": Seconds(timeout)}))
        .await?;
    for task in &tasks {
        if !says(task, "done").await? {
            let read = Object::name(recovery!("consume_detached_task_result"));
            task.call::<Value>("add_done_callback", [read]).await?;
        } else if !says(task, "cancelled").await? {
            // Python complains about an error that nobody read.
            task.make("exception", ()).await?;
        }
    }
    Ok(Value::Null)
}

/// Ends the bots of a round that somebody stopped, if they started and nobody has them.
async fn clean(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (started, ended) = (
        Live::argument(call, "started"),
        Live::argument(call, "disconnected"),
    );
    for item in Item::all(&Live::argument(call, "wave")).await? {
        item.free(&own).await?;
        if !item.is_in(&started).await? || item.is_in(&ended).await? {
            continue;
        }
        if let Some(bot) = of_app(&own, OTHERS, &item.profile, &item.app).await?
            && bot.same(&item.bot).await?
        {
            continue;
        }
        ended.call::<Value>("add", [item.number()]).await?;
        quiet(item.end(call, &own), |error| {
            let (name, profile, kind) = (name_of(&item.app), &item.profile, error.class_name());
            tracing::debug!("Cancelled {name} disconnect failed (profile: {profile}) ({kind})");
        })
        .await?;
    }
    Ok(Value::Null)
}

/// Connects one bot in the scope of its profile.
async fn connect(call: &Call) -> Result<i64, HermesError> {
    let own = own(call);
    let item = Item::of(Live::argument(call, "item")).await?;
    let (profile, app) = (&item.profile, &item.app);
    let name = name_of(app);
    let bots = json!([profile, made("builtins:dict", json!([]))]);
    let bots = own.part_of(&format!("{OTHERS}.setdefault"), bots).await?;
    let ended = async || {
        if let Some(ended) = Live::optional(call, "disconnected") {
            ended.call::<Value>("add", [item.number()]).await?;
        }
        item.end(call, &own).await
    };
    let work = async {
        let slowest: Value = call.get("boot_platform").unwrap_or_default();
        let slowest = if slowest.is_null() { app } else { &slowest };
        own.call::<Value>("_extend_systemd_boot_for", [slowest])
            .await?;
        let start = async {
            if let Some(started) = Live::optional(call, "started") {
                started.call::<Value>("add", [item.number()]).await?;
            }
            let args = json!([item.bot, app]);
            let connect = own.call::<Truth>("_connect_initial_adapter_with_timeout", args);
            let Truth(is_connected) = in_scope(call, &item.home, connect).await?;
            if !is_connected {
                tracing::warn!("✗ {name} failed to connect (profile: {profile})");
            }
            Ok::<_, HermesError>(is_connected)
        };
        let is_connected = match start.await {
            Err(error) if error.is_cancel() => {
                ended().await?;
                return Err(error);
            }
            Err(error) => {
                let kind = error.class_name();
                tracing::error!("✗ {name} error (profile: {profile}): {kind}");
                false
            }
            Ok(is_connected) => is_connected,
        };
        if !is_connected {
            ended().await?;
            let args = json!([profile, app, item.bot]);
            own.call::<Value>("_schedule_secondary_profile_startup_reconnect", args)
                .await?;
            return Ok(false);
        }
        bots.call::<Value>("__setitem__", json!([app, item.bot]))
            .await?;
        Ok(true)
    };
    if !and_then_always(work, item.free(&own)).await? {
        return Ok(0);
    }
    own.call::<Value>("_sync_voice_mode_state_to_adapter", [&item.bot])
        .await?;
    let claims: Value = item.object.field("non_none_claims").await?;
    let claimed = Live::argument(call, "claimed");
    for claim in members(&claims).into_iter().flatten() {
        claimed
            .call::<Value>("__setitem__", json!([claim, profile]))
            .await?;
    }
    tracing::info!("✓ {name} connected (profile: {profile})");
    Ok(1)
}
