//! The timer for an answer that a chat app did not take because the bot wrote too much. Each bot has one timer, and it
//! waits as long as the app said.

use serde_json::{Value, json};

use super::{CREATE_TASK, NOW, PLATFORM, TO_THREAD, method, objects::is_on};
use crate::gateway::{
    commands::step::{Step, is_a},
    python::str_of,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

const WAIT: &str = "gateway.run_startup:GatewayStartupMixin._schedule_flood_redelivery.<locals>._redeliver_after_wait";
const TASKS: &str = "_flood_redelivery_tasks";
const WAKES: &str = "_flood_redelivery_wakes";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._schedule_flood_redelivery",
        |runner, profile: Option<String>| async {
            let given = runner.given("platform");
            let class = runner.other(PLATFORM);
            let is_app: bool = runner
                .function("builtins:isinstance", (&given, &class))
                .await?;
            let target = if is_app {
                given
            } else {
                let word: String = runner.function("builtins:str", [given]).await?;
                class.part_of("", [word]).await?
            };
            let app: Value = target.field("value").await?;
            let bot = profile.clone().filter(|profile| !profile.is_empty());
            let bot = bot.unwrap_or_else(|| "default".to_owned());
            let name = format!("flood-redelivery:{}:{bot}", str_of(&app));
            let key = Tuple { items: (app, bot) };
            if runner.child(TASKS).await?.is_none() {
                runner.set(TASKS, json!({})).await?;
                runner.set(WAKES, json!({})).await?;
            }
            let (tasks, wakes) = (runner.part(TASKS).await?, runner.part(WAKES).await?);
            if tasks.call("__contains__", [&key]).await? {
                // The timer can be in the middle of a look, and it must look again after that.
                let wake = wakes.part_of("__getitem__", [&key]).await?;
                return wake.call::<Value>("set", ()).await.map(|_| ());
            }
            let wake = runner
                .other("gateway.run_startup:asyncio.Event")
                .part_of("", ())
                .await?;
            wakes.put("", &key, &wake).await?;
            let known = json!({
                "self": runner, "wake": wake, "pending": tasks, "wakes": wakes, "key": key, "target": target,
                "profile": profile,
            });
            let Some(work) = runner.callback(WAIT, known, &[]).await? else {
                return Ok(());
            };
            let work = work.later("", ()).await?;
            let Some(task) = runner
                .other(CREATE_TASK)
                .later_named("", [work], json!({"name": name}))
                .await?
            else {
                return Ok(());
            };
            tasks.put("", &key, &task).await?;
            // The end of the gateway must stop the timer too.
            if let Some(background) = runner.child("_background_tasks").await? {
                runner.later("_track_task_in", (background, task)).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(WAIT, |call, key: Value, profile: Value| async {
        let runner = Live::argument(call, "self");
        let result = wait(&runner, &key, &profile).await;
        for all in ["pending", "wakes"] {
            let all = runner.given(all);
            all.later("pop", (&key, Value::Null)).await?;
        }
        result
    }),
];

/// Sends the answers when their time comes, until no answer waits.
async fn wait(runner: &Live<'_>, key: &Value, profile: &Value) -> Step<()> {
    let wake = runner.given("wake");
    while is_on(runner, "_running").await? {
        wake.call::<Value>("clear", ()).await?;
        let waiting = runner.other("gateway.delivery_ledger:pending_retries");
        let waiting: Vec<Value> = runner.function(TO_THREAD, [waiting]).await?;
        let times = waiting
            .iter()
            .filter(|row| json!({"$tuple": [row["platform"], row["profile"]]}) == *key)
            .filter_map(|row| row["not_before"].as_f64());
        let Some(first) = times.reduce(f64::min) else {
            if wake.call("is_set", ()).await? {
                continue;
            }
            return Ok(());
        };
        let now: f64 = runner.function(NOW, ()).await?;
        let delay = "gateway.delivery_ledger:flood_retry_delay";
        let delay: Value = runner.function(delay, [first - now]).await?;
        let sleep = wake.later("wait", ()).await?;
        let sleep = runner
            .other("gateway.run_startup:asyncio.wait_for")
            .call_named::<Value>("", [sleep], json!({"timeout": delay}))
            .await;
        match sleep {
            // Another answer can have an earlier time.
            Ok(_) => continue,
            Err(error) if is_a(runner, &error, &["builtins:TimeoutError"]).await? => {}
            Err(error) => return Err(error),
        }
        if is_on(runner, "_running").await? {
            let target = [runner.given("target")];
            let named = json!({"profile": profile});
            runner
                .call_named::<Value>("_redeliver_failed_obligations_for_platform", target, named)
                .await?;
        }
    }
    Ok(())
}
