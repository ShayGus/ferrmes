//! The answers that somebody still waits for. The store has a row for each answer that was not sent, and the gateway
//! sends it after a start and after a chat app connects again.

use serde_json::{Value, json};

use super::{
    ENSURE_FUTURE, TO_THREAD, log, method,
    objects::{pairs, text_of, values, wait_for},
    quiet, word_of,
};
use crate::gateway::{
    commands::step::{Step, except},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Set, Truth, Tuple},
    },
};

const IS_ON: &str = "gateway.delivery_ledger:ledger_enabled";
const RELEASE: &str = "gateway.delivery_ledger:release_runtime_claim";
const LET_GO: &str = "gateway.run_startup:GatewayStartupMixin._redeliver_failed_obligations_for_platform.<locals>.<lambda>";
/// The error of an answer that was never sent.
const NOT_SENT: &str = "send_path_degraded";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._clear_resume_pending_for_claimed_obligations",
        |runner, claimed: Vec<Value>, require_success: Truth| async {
            let mut free = Vec::new();
            for row in claimed {
                let key = &row["session_key"];
                if is_true(key) {
                    let clear = "async_session_store.clear_resume_pending";
                    if let Err(error) = except(runner.call::<Value>(clear, [key]).await)? {
                        let key = text_of(runner, key).await?;
                        let text = format!("clear_resume_pending failed for {key}");
                        log(runner, "debug", &text, &error).await?;
                        // The turn could run again too, and the user would get two answers.
                        if require_success.0 {
                            continue;
                        }
                    }
                }
                free.push(row);
            }
            Ok::<_, HermesError>(free)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._claim_pending_obligations",
        |runner| async {
            let text = "delivery ledger sweep failed";
            let claimed = quiet(runner, "debug", text, claim_all(runner)).await?;
            let claimed = claimed.filter(is_true).unwrap_or_else(|| json!([]));
            if is_true(&claimed) {
                // These turns have their answer already, so they must not run again.
                let clear = "_clear_resume_pending_for_claimed_obligations";
                runner.call::<Value>(clear, [&claimed]).await?;
            }
            Ok::<_, HermesError>(claimed)
        }
    ),
    flow!(
        "gateway.run_startup:GatewayStartupMixin._release_runtime_claim_quiet",
        |call, obligation_id: Value, log_fmt: Value, error: Value| async {
            let near = Live::name(call, TO_THREAD);
            let release = near.other(RELEASE);
            let done = near
                .call::<Value>("", (release, &obligation_id, error))
                .await;
            if let Err(error) = except(done)? {
                let write = near.other("gateway.run_startup:logger.debug");
                write
                    .call_named::<Value>("", (log_fmt, obligation_id), json!({"exc_info": error}))
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._arm_flood_timers_for_waiting_rows",
        |runner| async {
            let waiting = runner.other("gateway.delivery_ledger:pending_retries");
            let waiting: Vec<Value> = runner.function(TO_THREAD, [waiting]).await?;
            for row in waiting {
                let named = json!({"profile": row["profile"]});
                let app = [&row["platform"]];
                runner
                    .call_named::<Value>("_schedule_flood_redelivery", app, named)
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._redeliver_claimed_obligations",
        |runner, claimed: Vec<Value>| async {
            let mut count = 0;
            for row in claimed {
                // A row with this mark has a timer, because the chat app said how long to wait.
                if !is_true(&row["adopted"]) && send(runner, &row).await? {
                    count += 1;
                }
            }
            let text = "arming flood redelivery timers failed";
            let arm = runner.call::<Value>("_arm_flood_timers_for_waiting_rows", ());
            quiet(runner, "debug", text, arm).await?;
            Ok::<_, HermesError>(count)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._redeliver_pending_obligations",
        |runner| async {
            let claimed: Value = runner.call("_claim_pending_obligations", ()).await?;
            runner
                .call::<Value>("_redeliver_claimed_obligations", [claimed])
                .await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._redeliver_failed_obligations_for_platform",
        |runner, profile: Value| async {
            let mut claim = None;
            let result = send_again(runner, profile, &mut claim).await;
            if result.as_ref().is_err_and(HermesError::is_cancel) {
                // A later look takes only failed rows. So the rows of this one go back, in one step that a second
                // cancel cannot cut.
                let owned = match &claim {
                    Some(claim) => match except(wait_for(claim).await)? {
                        Ok(Some(rows)) => rows.field("").await?,
                        _ => json!([]),
                    },
                    None => json!([]),
                };
                let release = runner
                    .callback(LET_GO, json!({"owned": owned}), &[])
                    .await?;
                runner.function::<Value>(TO_THREAD, [release]).await?;
            }
            result
        }
    ),
    inner!(LET_GO, |call, owned: Vec<Value>| async {
        let release = Live::name(call, RELEASE);
        for row in owned {
            release
                .call::<Value>("", (&row["obligation_id"], last_error(&row)))
                .await?;
        }
        Ok::<_, HermesError>(())
    }),
];

/// The error that a row had before this gateway took it.
fn last_error(row: &Value) -> Value {
    match &row["last_error"] {
        error if is_true(error) => error.clone(),
        _ => NOT_SENT.into(),
    }
}

async fn is_ledger_on(runner: &Live<'_>) -> Step<bool> {
    let is_on: Value = runner.function(TO_THREAD, [runner.other(IS_ON)]).await?;
    Ok(is_true(&is_on))
}

/// Takes the rows whose bot is connected. The row of another bot would lose one of its tries.
async fn claim_all(runner: &Live<'_>) -> Step<Value> {
    if !is_ledger_on(runner).await? {
        return Ok(json!([]));
    }
    let mut apps = Vec::new();
    let mut relayed = Vec::new();
    if let Some(adapters) = runner.child("adapters").await? {
        for app in values(&adapters).await? {
            apps.push(word_of(runner, &app).await?);
        }
        let relay = runner.other("gateway.run_startup:Platform.RELAY");
        let relay = adapters.make("get", [relay]).await?;
        let fronted = runner
            .other("gateway.run_startup:relay_fronted_platforms")
            .part_of("", [relay])
            .await?;
        for app in values(&fronted).await? {
            let find = runner.other("gateway.run_startup:relay_obligation_adapter");
            if find.make("", (runner, &app)).await?.is_some() {
                relayed.push(word_of(runner, &app).await?);
            }
        }
    }
    let mut targets: Vec<(String, Option<String>)> = Vec::new();
    let mut add = |app: String, profile: Option<String>| {
        if !targets.contains(&(app.clone(), profile.clone())) {
            targets.push((app, profile));
        }
    };
    let profiles = match runner.child("_profile_adapters").await? {
        Some(profiles) => pairs(&profiles).await?,
        None => Vec::new(),
    };
    for app in apps.into_iter().chain(relayed) {
        // An old row has no profile. With one profile it is clear which one it is.
        if profiles.is_empty() {
            add(app.clone(), None);
        }
        add(app, Some("default".to_owned()));
    }
    for (profile, adapters) in profiles {
        let Some(adapters) = adapters else {
            continue;
        };
        for app in values(&adapters).await? {
            let profile = text_of(runner, &profile).await?;
            add(word_of(runner, &app).await?, Some(profile));
        }
    }
    let set = |items| Set {
        items,
        is_frozen: false,
    };
    let mut apps: Vec<Value> = targets.iter().map(|(app, _)| json!(app)).collect();
    apps.sort_by_key(ToString::to_string);
    apps.dedup();
    let targets = targets.into_iter().map(|items| json!(Tuple { items }));
    let named = json!({
        "deliverable_platforms": set(apps), "deliverable_targets": set(targets.collect()),
    });
    let sweep = runner.other("gateway.delivery_ledger:sweep_recoverable");
    runner
        .other(TO_THREAD)
        .call_named("", (sweep, Value::Null), named)
        .await
}

/// Sends the answer of one row. Returns whether the chat app took it.
async fn send(runner: &Live<'_>, row: &Value) -> Step<bool> {
    let relay_adapter = Live::given(runner, "relay_adapter");
    let find = runner.other("gateway.run_startup:resolve_obligation_adapter");
    let named = json!({"relay_adapter": relay_adapter});
    let Some(adapter) = find.make_named("", (runner, row), named).await? else {
        return Ok(false);
    };
    let id = &row["obligation_id"];
    let app = adapter.child("platform").await?;
    let is_relayed = match app {
        Some(app) if row["platform"] != "relay" => {
            let relay = runner.other("gateway.run_startup:Platform.RELAY");
            app.same(&relay).await?
        }
        _ => false,
    };
    // The relay writes into the row whether it sent anything at all.
    let row = &(row, runner.other("builtins:dict").part_of("", [row]).await?);
    let result = match except(send_row(runner, &adapter, row, is_relayed).await)? {
        // The relay waits, and the row has its try back.
        Ok(None) if is_relayed => return Ok(false),
        Ok(result) => result,
        Err(error) => {
            let (id, error) = (str_of(id), error.text());
            tracing::warn!("obligation {id}: redelivery send raised: {error}");
            None
        }
    };
    let (row, noted) = row;
    let text = "delivery ledger update failed";
    let is_sent = quiet(runner, "debug", text, async {
        let (mut is_sent, mut error) = (Value::Null, Value::Null);
        if let Some(result) = &result {
            is_sent = result.known_field("success").await?.unwrap_or_default();
            error = result.known_field("error").await?.unwrap_or_default();
        }
        if is_true(&is_sent) {
            let record = "gateway.run_startup:record_delivered";
            runner.function::<Value>(record, [id]).await?;
            tracing::info!(
                "Redelivered recovered final response to {}:{} (obligation {}, attempt {})",
                str_of(&row["platform"]),
                str_of(&row["chat_id"]),
                str_of(id),
                str_of(&row["attempts"])
            );
            return Ok(true);
        }
        let error = if is_true(&error) {
            text_of(runner, &error).await?
        } else {
            "send failed".to_owned()
        };
        let refused = "gateway.run_startup:relay_refused_before_sending";
        let refused: Value = runner.function(refused, (&adapter, noted, &result)).await?;
        if is_true(&refused) {
            let args = (id, "failed to refund unsent relay obligation %s");
            let named = json!({"error": error});
            runner
                .call_named::<Value>("_release_runtime_claim_quiet", args, named)
                .await?;
        } else {
            let fail = runner.other("gateway.delivery_ledger:mark_failed");
            runner
                .function::<Value>(TO_THREAD, (fail, id, error))
                .await?;
        }
        Ok(false)
    });
    Ok(is_sent.await?.unwrap_or(false))
}

async fn send_row<'a>(
    runner: &Live<'a>,
    adapter: &Live<'a>,
    (row, noted): &(&Value, Live<'a>),
    is_relayed: bool,
) -> Step<Option<Live<'a>>> {
    let mut content = row["content"].clone();
    if is_true(&row["needs_marker"]) {
        let mark = if let Some(mark) = row.get("marker") {
            mark.clone()
        } else {
            let mark = "gateway.delivery_ledger:RECOVERED_MARKER";
            runner.other(mark).field("").await?
        };
        content = format!("{}{}", str_of(&mark), str_of(&content)).into();
    }
    let thread = &row["thread_id"];
    let about = is_true(thread).then(|| json!({"thread_id": thread}));
    let mut work = if is_relayed {
        let send = runner.other("gateway.run_startup:send_relay_obligation");
        send.later("", (runner, adapter, noted, content, about))
            .await?
    } else {
        let named = json!({"chat_id": row["chat_id"], "content": content, "metadata": about});
        adapter.later_named("send", (), named).await?
    };
    // The answer of a timed job goes into the conversation too.
    if let Some(key) = row["session_key"].as_str()
        && key.starts_with("cron:")
    {
        let record = runner.other("gateway.run_startup:record_replayed_cron");
        let record = runner
            .other("gateway.run_startup:partial")
            .part_of("", (record, noted))
            .await?;
        let watch = runner.other("gateway.run_startup:recording_cron_delivery");
        work = watch.later("", (work, record)).await?;
    }
    match work {
        Some(work) => wait_for(&work).await,
        None => Ok(None),
    }
}

/// Sends the failed answers of one bot after it connects again. `claim` is the step that takes the rows.
async fn send_again<'a>(
    runner: &Live<'a>,
    profile: Value,
    claim: &mut Option<Live<'a>>,
) -> Step<Value> {
    let platform = runner.given("platform");
    let relay_adapter = runner.given("relay_adapter").child("").await?;
    let app: Value = platform.field("value").await?;
    let take = async {
        if !is_ledger_on(runner).await? {
            return Ok(None);
        }
        let sweep = runner.other("gateway.delivery_ledger:sweep_failed_for_runtime");
        let named = json!({"profile": profile, "relay_reconnected": relay_adapter.is_some()});
        let work = runner
            .other(TO_THREAD)
            .later_named("", (sweep, &app), named)
            .await?;
        *claim = runner.other(ENSURE_FUTURE).later("", [work]).await?;
        // A cancel of this step must not stop the thread, or nobody would know which rows it took.
        let shield = runner.other("gateway.run_startup:asyncio.shield");
        shield.call::<Option<Vec<Value>>>("", [&*claim]).await
    };
    let claimed = match except(take.await)? {
        Ok(claimed) => claimed.unwrap_or_default(),
        Err(error) => {
            let app = str_of(&app);
            let text = format!("runtime delivery ledger sweep failed after {app} reconnect");
            log(runner, "debug", &text, &error).await?;
            return Ok(0.into());
        }
    };
    if claimed.is_empty() {
        return Ok(0.into());
    }
    let clear = "_clear_resume_pending_for_claimed_obligations";
    let free: Vec<Value> = runner
        .call_named(clear, [&claimed], json!({"require_success": true}))
        .await?;
    for row in &claimed {
        let id = &row["obligation_id"];
        if !free.iter().any(|row| row["obligation_id"] == *id) {
            let args = (id, "failed to release runtime delivery claim %s");
            let named = json!({"error": last_error(row)});
            runner
                .call_named::<Value>("_release_runtime_claim_quiet", args, named)
                .await?;
        }
    }
    let named = json!({"relay_adapter": relay_adapter});
    runner
        .call_named("_redeliver_claimed_obligations", [free], named)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_keeps_the_error_that_it_had() {
        let row = json!({"last_error": "flood_control:30"});
        assert_eq!(last_error(&row), "flood_control:30");
        assert_eq!(last_error(&json!({"last_error": null})), NOT_SENT);
        assert_eq!(last_error(&json!({})), NOT_SENT);
    }
}
