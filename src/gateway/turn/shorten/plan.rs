//! Whether a chat needs a summary before this turn.

use serde_json::{Value, json};

use super::super::tools::quiet;
use crate::gateway::{
    access::ask::Done,
    busy::{NONE, fields},
    commands::loose::grouped,
    python::{number, str_of, whole_number},
    rules::{Rule, live::Live},
};

const ESTIMATE: &str = "agent.model_metadata:estimate_messages_tokens_rough";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_plan",
        |call, session_key: Value| async {
            let given = |name| Live::argument(call, name);
            let (run, settings) = (given("self"), given("hs"));
            let (history, entry) = (given("history"), given("session_entry"));
            let session: Value = entry.field("session_id").await?;
            let (share, most_messages): (f64, usize) =
                fields(&settings, &["threshold_pct", "hard_msg_limit"]).await?;
            let size = size_of(&settings).await?;
            let part_of_size = |part: f64| whole_number(&(size * part).into());
            let limit = part_of_size(share).unwrap_or_default();
            let count = history.length().await?;
            let (tokens, kind) = Box::pin(tokens(&run, &settings, &history, &entry)).await?;
            let mut needs = tokens >= limit || count >= most_messages;
            if needs && let Some(rest) = pause_of(&run, &session).await? {
                tracing::info!(
                    "Session hygiene: skipping compression for {}; previous failure cooldown active for {rest:.1}s",
                    str_of(&session)
                );
                needs = false;
            }
            let is_at_work = "_session_has_compression_in_flight";
            if needs && run.says(is_at_work, [session_key]).await? {
                tracing::info!(
                    "Session hygiene: skipping compression for {}; another compression is already in flight",
                    str_of(&session)
                );
                needs = false;
            }
            if needs {
                let share = whole_number(&(share * 100.0).into()).unwrap_or_default();
                tracing::info!(
                    "Session hygiene: {count} messages, ~{} tokens ({kind}) — auto-compressing (threshold: \
                     {share}% of {} = {} tokens)",
                    grouped(tokens),
                    grouped(whole_number(&size.into()).unwrap_or_default()),
                    grouped(limit)
                );
            }
            let args = (needs, tokens, count, part_of_size(0.95));
            run.make("_HygienePlan", args).await
        }
    )
    .keeps(&["hs", "history", "session_entry"]),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._bound_hygiene_payload",
        |call| async {
            let history = Live::argument(call, "history");
            let most: Value = Live::argument(call, "hs").field("hard_msg_limit").await?;
            let cut = "gateway.run_turn:bound_model_input_without_hygiene";
            let short = history.made_by(cut, (&history, &most)).await?;
            if let Some(short) = &short
                && !short.same(&history).await?
            {
                let entry = Live::argument(call, "session_entry");
                tracing::info!(
                    "Session hygiene did not land for {}: bounding the model payload to {} of {} messages (hard \
                     limit {}) — the stored transcript is unchanged",
                    str_of(&entry.field("session_id").await?),
                    short.length().await?,
                    history.length().await?,
                    str_of(&most)
                );
            }
            Ok(short)
        }
    )
    .keeps(&["hs", "history", "session_entry"]),
];

/// How many tokens the model can take.
async fn size_of(settings: &Live<'_>) -> Done<f64> {
    let (model, address, key, size, provider): (
        Value,
        Option<String>,
        Option<Value>,
        Value,
        Value,
    ) = fields(
        settings,
        &[
            "model",
            "base_url",
            "api_key",
            "config_context_length",
            "provider",
        ],
    )
    .await?;
    let named = json!({
        "base_url": address.unwrap_or_default(),
        "api_key": key.unwrap_or_else(|| "".into()),
        "config_context_length": size,
        "provider": if provider.is_null() { "".into() } else { provider },
    });
    let find = "agent.model_metadata:get_model_context_length_async";
    let size: Value = settings.other(find).call_named("", [model], named).await?;
    Ok(number(&size).unwrap_or_default())
}

/// The tokens of the chat, and how Hermes knows the number. The number of the provider is the best one, and a guess
/// comes last.
async fn tokens(
    run: &Live<'_>,
    settings: &Live<'_>,
    history: &Live<'_>,
    entry: &Live<'_>,
) -> Done<(i64, &'static str)> {
    let route: (Value, Value) = fields(settings, &["model", "base_url"]).await?;
    let cost = "agent.image_token_cost:learned_image_token_cost";
    let cost: Value = run.function(cost, route).await?;
    let (known, session): (i64, Value) =
        fields(entry, &["last_prompt_tokens", "session_id"]).await?;
    let work = async {
        if known > 0 {
            return Ok((known, "actual"));
        }
        let store = run.child("persistence").await?;
        let saved = run.other("agent.usage_anchor:persisted_anchor_tokens");
        let named = json!({"persistence": store});
        let args = (store, session, history);
        if let Some(saved) = saved.call_named("", args, named).await? {
            return Ok((saved, "anchored"));
        }
        Ok((run.function(ESTIMATE, [history]).await?, "estimated"))
    };
    let scope = run.other("agent.image_token_cost:image_cost_context");
    scope.within("", [cost], work).await
}

/// The seconds until Hermes may try again after a failure. The database has them, so a restart does not forget them.
async fn pause_of(run: &Live<'_>, session: &Value) -> Done<Option<f64>> {
    let Some(store) = run.child("persistence").await? else {
        return Ok(None);
    };
    let now: f64 = run
        .function("gateway.run_turn_hygiene:time.time", NONE)
        .await?;
    let pause = store.make("messages.read_compression_cooldown", (session, now));
    let Some(pause) = quiet(pause.await)?.flatten() else {
        return Ok(None);
    };
    let rest = pause.field::<f64>("until").await? - now;
    Ok(Some(rest).filter(|rest| *rest > 0.0))
}
