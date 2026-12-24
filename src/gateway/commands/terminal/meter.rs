//! The numbers that a terminal shows below a chat: the tokens, how full the memory of the model is, and how fast it
//! answers. A client gets them after each request to the model.

use chrono::Utc;
use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::{text, whole},
        step::{Step, except, new, read, read_each},
    },
    Params,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_usage:usage_stats", |call| {
        let any = Live::name(&call, GETATTR);
        stats(&any, Live::optional(&call, "agent").as_ref()).await
    }),
    function!("gateway.session_usage:_context", |call| {
        let any = Live::name(&call, GETATTR);
        let agent = Live::optional(&call, "agent");
        let compressor = Live::optional(&call, "compressor");
        fill(&any, agent.as_ref(), compressor.as_ref()).await
    }),
    function!("gateway.session_usage:_rate_limit", |call| {
        limits(&Live::argument(&call, "agent")).await
    }),
    function!("gateway.session_usage:_gauge_payload", |call| {
        allowance(&Live::argument(&call, "gauges")).await
    }),
    function!("gateway.session_usage:plan_gauge", |call| {
        of_plan(Live::optional(&call, "agent").as_ref()).await
    }),
    function!("gateway.session_usage:account_plan_gauge", |call| {
        of_account(&Live::name(&call, GETATTR)).await
    }),
    function!("gateway.session_usage:safe_warm_until", |call| {
        warm_until(Live::optional(&call, "agent").as_ref()).await
    }),
    function!("gateway.session_usage:status_bar_extras", |call| {
        extras(Live::optional(&call, "agent").as_ref()).await
    }),
    Rule::plain("gateway.session_usage:_finite", &[], |call| {
        let value: Value = call.get("value")?;
        Some(json!(value.as_f64().and_then(finite)).into())
    }),
    Rule::plain("gateway.session_usage:tui_usage", &[], |call| {
        Some(of_terminal(&call.get("stats")?).into())
    }),
    Rule::plain("gateway.session_usage:usage_frame", &[], |call| {
        Some(frame(&call.get("stats")?).into())
    }),
    Rule::plain("gateway.session_usage:_stored_stats", &[], |call| {
        Some(of_row(&call.get("row")?).into())
    }),
];

const GETATTR: &str = "builtins:getattr";
/// The numbers of all requests of a chat, and the fields of the agent that have them.
const COUNTERS: [(&str, &str); 9] = [
    ("input_tokens", "session_input_tokens"),
    ("output_tokens", "session_output_tokens"),
    ("cache_read_tokens", "session_cache_read_tokens"),
    ("cache_write_tokens", "session_cache_write_tokens"),
    ("prompt_tokens", "session_prompt_tokens"),
    ("completion_tokens", "session_completion_tokens"),
    ("total_tokens", "session_total_tokens"),
    ("reasoning_tokens", "session_reasoning_tokens"),
    ("api_calls", "session_api_calls"),
];

/// Some fields of an object in one step. A field that it does not have is `null`.
pub(super) async fn fields<const N: usize>(
    any: &Live<'_>,
    thing: Option<&Live<'_>>,
    names: [&str; N],
) -> Step<[Value; N]> {
    let mut values = Vec::new();
    if let Some(thing) = thing {
        let repeat = |value: Value| new("itertools:repeat", [value], json!({}));
        let args = (
            any.other(GETATTR),
            repeat(json!(thing)),
            &names[..],
            repeat(Value::Null),
        );
        let all = new("builtins:map", args, json!({}));
        values = any.function("builtins:list", [all]).await?;
    }
    let mut values = values.into_iter();
    Ok(names.map(|_| values.next().unwrap_or_default()))
}

/// The number as `round(number, digits)` gives it.
pub(super) fn rounded(number: f64, digits: usize) -> f64 {
    format!("{number:.digits$}").parse().unwrap_or(number)
}

/// A number that a person can read. A wrong or a very large one gives nothing.
fn finite(number: f64) -> Option<f64> {
    (0.0 < number && number < 1e6).then(|| rounded(number, 2))
}

/// All numbers of the agent of a chat. A chat without an agent has zeros.
pub(super) async fn stats(any: &Live<'_>, agent: Option<&Live<'_>>) -> Step<Params> {
    let counts = fields(any, agent, COUNTERS.map(|(_, field)| field)).await?;
    let counts = COUNTERS
        .iter()
        .zip(&counts)
        .map(|((name, _), count)| ((*name).to_owned(), whole(count).into()));
    let mut stats: Params = counts.collect();
    let names = [
        "_viewer_turn_output_base",
        "model",
        "provider",
        "_fallback_activated",
    ];
    let [base, model, provider, has_other_model] = fields(any, agent, names).await?;
    let compressor = match agent {
        Some(agent) => agent.child("context_compressor").await?,
        None => None,
    };
    stats.extend(fill(any, agent, compressor.as_ref()).await?);
    let (latency, speed) = match agent {
        Some(agent) => except(speed(agent).await)?.unwrap_or_default(),
        None => (None, None),
    };
    let active = "agent.subagents.background:active_count";
    let active: Value = except(any.function(active, ()).await)?.unwrap_or_else(|_| 0.into());
    let written = stats.get("output_tokens").map_or(0, whole);
    let last_turn = base.as_i64().map_or(0, |base| (written - base).max(0));
    let model = text(&model);
    let other_model = Some(&model).filter(|model| has_other_model == true && !model.is_empty());
    let limits = match agent {
        Some(agent) => limits(agent).await?,
        None => Value::Null,
    };
    let more = json!({
        "avg_latency_s": latency, "tokens_per_s": speed, "last_turn_tokens": last_turn, "rate_limit": limits,
        "active_subagents": active, "model": model, "provider": text(&provider), "fallback_model": other_model,
    });
    stats.extend(more.as_object().cloned().unwrap_or_default());
    for (name, value) in [
        ("plan_gauge", of_plan(agent).await?),
        ("prompt_cache_warm_until", json!(warm_until(agent).await?)),
    ] {
        if !value.is_null() {
            stats.insert(name.to_owned(), value);
        }
    }
    Ok(stats)
}

/// How long the model needed for an answer, and how many tokens it wrote in a second.
async fn speed(agent: &Live<'_>) -> Step<(Option<f64>, Option<f64>)> {
    let numbers = async |name: &str| -> Step<Vec<f64>> {
        match agent.child(name).await? {
            Some(numbers) => agent.function("builtins:list", [numbers]).await,
            None => Ok(Vec::new()),
        }
    };
    let times = numbers("_api_latency_history").await?;
    let written = numbers("_api_output_history").await?;
    let count = times.len().min(written.len());
    if count == 0 {
        return Ok((None, None));
    }
    let of_last = |numbers: &[f64]| numbers[numbers.len() - count..].iter().sum::<f64>();
    let (time, written) = (of_last(&times), of_last(&written));
    #[expect(clippy::cast_precision_loss, reason = "the number is small")]
    let latency = finite(time / count as f64);
    let speed = if time > 0.0 {
        finite(written / time)
    } else {
        None
    };
    Ok((latency, speed))
}

/// How full the memory of the model is.
async fn fill(
    any: &Live<'_>,
    agent: Option<&Live<'_>>,
    compressor: Option<&Live<'_>>,
) -> Step<Params> {
    let Some(compressor) = compressor else {
        let none = json!({
            "last_prompt_tokens": 0, "context_tokens": 0, "context_length": null, "config_context_length": null,
            "context_source": null, "compression_count": 0,
        });
        return Ok(none.as_object().cloned().unwrap_or_default());
    };
    let last = "agent.context_breakdown:display_prompt_tokens";
    let last: Value = any.function(last, [compressor]).await?;
    let now = async {
        let Some(agent) = agent else {
            return Ok(Value::Null);
        };
        let get = |name: &str, default: Value| new(GETATTR, (agent, name, default), json!({}));
        let args = (
            get("_session_messages", json!([])),
            get("_turn_base_usage_anchor", Value::Null),
        );
        let count = any.other("agent.usage_anchor:anchored_context_tokens");
        let named = json!({"charge_stale_thinking": false});
        count.call_named("", args, named).await
    };
    let now: Step<Value> = except(now.await)?;
    let now = now.unwrap_or_default();
    let now = if whole(&now) > 0 { now } else { last.clone() };
    let names = [
        "context_length",
        "_config_context_length",
        "compression_count",
    ];
    let [size, wanted_size, count] = fields(any, Some(compressor), names).await?;
    let size = whole(&size).max(0);
    let now = if size == 0 {
        now
    } else {
        whole(&now).min(size).into()
    };
    let source = "agent.context_breakdown:context_display_source";
    let source: Value = any.function(source, [compressor]).await?;
    let count = if is_true(&count) { count } else { 0.into() };
    let fill = json!({
        "last_prompt_tokens": last, "context_tokens": now, "context_length": Some(size).filter(|size| *size != 0),
        "config_context_length": wanted_size, "context_source": source, "compression_count": count,
    });
    Ok(fill.as_object().cloned().unwrap_or_default())
}

/// What the provider says about its limits for this key.
async fn limits(agent: &Live<'_>) -> Step<Value> {
    let read = async {
        match agent.make("get_rate_limit_state", ()).await? {
            Some(state) => agent.function("dataclasses:asdict", [state]).await,
            None => Ok(Value::Null),
        }
    };
    // Python cannot make a dictionary of another object, and then there are no limits.
    Ok(except(read.await)?.unwrap_or_default())
}

/// How much of a plan with a limit for each day is used. A full limit wins over that of today.
async fn allowance(gauges: &Live<'_>) -> Step<Value> {
    let most = gauges.made_by("agent.usage_gauges:binding_gauge", [gauges]);
    let most = most.await?;
    let is_full = match &most {
        Some(most) => is_true(&most.field("full").await?),
        None => false,
    };
    let mut gauge = most;
    if !is_full {
        let all: Vec<Tuple<(Value, Value)>> = read_each(gauges, &["id", "scope"]).await?;
        let of_today = all
            .iter()
            .position(|gauge| gauge.items.0 == "day" && gauge.items.1 == "all");
        if let Some(index) = of_today {
            let all = gauges.other("builtins:list").part_of("", [gauges]).await?;
            gauge = all.item(index).await?;
        }
    }
    let Some(gauge) = gauge else {
        return Ok(Value::Null);
    };
    let names = ["id", "label", "used_bp", "resets_at_ms"];
    let gauge: Tuple<(Value, Value, Value, Value)> = read(&gauge, &names).await?;
    let (id, label, used, end) = gauge.items;
    let is_over = |end: i64| end > 0 && end <= Utc::now().timestamp_millis();
    if end.as_i64().is_some_and(is_over) {
        return Ok(Value::Null);
    }
    Ok(json!({"id": id, "label": label, "used_bp": whole(&used), "resets_at_ms": end}))
}

/// The same from the last answer of the provider.
pub(super) async fn of_plan(agent: Option<&Live<'_>>) -> Step<Value> {
    let read = async {
        let Some(agent) = agent else {
            return Ok(Value::Null);
        };
        let Some(state) = agent.child("_credits_state").await? else {
            return Ok(Value::Null);
        };
        let has_plan: Option<Value> = state.known_field("is_usage_window").await?;
        if has_plan != Some(true.into()) {
            return Ok(Value::Null);
        }
        allowance(&state.part("gauges").await?).await
    };
    Ok(except(read.await)?.unwrap_or_default())
}

/// The same from what the program knows about the account already. It asks nobody.
pub(super) async fn of_account(any: &Live<'_>) -> Step<Value> {
    let read = async {
        let account = any.other("hermes_cli.nous_account:cached_nous_portal_account_info");
        let account = account.make_named("", (), json!({"any_age": true})).await?;
        let plan = match account {
            Some(account) => account.child("usage_window").await?,
            None => None,
        };
        let known = "agent.credits_tracker:_window_seed_fields";
        let Some(known) = any.made_by(known, [plan]).await? else {
            return Ok(Value::Null);
        };
        allowance(&known.part_of("__getitem__", ["gauges"]).await?).await
    };
    Ok(except(read.await)?.unwrap_or_default())
}

/// The time at which the provider forgets the start of the chat. After that the next request costs more.
pub(super) async fn warm_until(agent: Option<&Live<'_>>) -> Step<Option<f64>> {
    let read = async {
        match agent {
            Some(agent) => {
                let end = "agent.prompt_cache_clock:prompt_cache_warm_until";
                agent.function::<Option<f64>>(end, [agent]).await
            }
            None => Ok(None),
        }
    };
    let end = except(read.await)?.unwrap_or_default();
    Ok(end.map(|end| rounded(end, 3)))
}

async fn extras(agent: Option<&Live<'_>>) -> Step<Value> {
    let mut extras = Params::new();
    let plan = of_plan(agent).await?;
    if !plan.is_null() {
        extras.insert("plan_gauge".to_owned(), plan);
    }
    if let Some(end) = warm_until(agent).await? {
        extras.insert("cache_warm_until".to_owned(), end.into());
    }
    Ok(extras.into())
}

/// The numbers in the form that a terminal reads. A number that nobody knows is not there.
pub(super) fn of_terminal(stats: &Params) -> Params {
    let get = |name: &str| stats.get(name).filter(|value| is_true(value));
    let first = |names: &[&str]| {
        let found = names.iter().find_map(|name| get(name));
        found.cloned().unwrap_or_else(|| 0.into())
    };
    let mut usage = Map::new();
    let mut set = |name: &str, value: Value| usage.insert(name.to_owned(), value);
    set("model", get("model").cloned().unwrap_or_else(|| "".into()));
    set("input", first(&["input_tokens", "prompt_tokens"]));
    set("output", first(&["output_tokens", "completion_tokens"]));
    set("reasoning", first(&["reasoning_tokens"]));
    set("prompt", first(&["prompt_tokens"]));
    set("completion", first(&["completion_tokens"]));
    set("total", first(&["total_tokens"]));
    set("calls", first(&["api_calls"]));
    let number = |name: &str| get(name).map_or(0, whole);
    let (used, size) = (number("last_prompt_tokens"), number("context_length"));
    if used != 0 && size != 0 {
        let used = used.min(size);
        let source = get("context_source").cloned();
        let source = source.unwrap_or_else(|| "provider_usage".into());
        set("context_used", used.into());
        set("context_max", size.into());
        set("context_percent", percent(used, size).into());
        set("context_estimated", (source != "provider_usage").into());
        set("context_source", source);
    }
    if stats.get("context_source").is_some_and(|it| !it.is_null()) {
        set("compressions", first(&["compression_count"]));
    }
    let (all, saved) = (number("prompt_tokens"), number("cache_read_tokens"));
    if all > 0 && saved > 0 {
        set("cache_hit_pct", percent(saved, all).into());
    }
    let is_number = |value: &&Value| value.is_number() || value.is_boolean();
    for (name, from) in [
        ("avg_latency_s", "avg_latency_s"),
        ("avg_tps", "tokens_per_s"),
    ] {
        if let Some(number) = stats.get(from).and_then(Value::as_f64) {
            set(name, rounded(number, 1).into());
        }
    }
    if let Some(count) = stats.get("active_subagents").filter(is_number) {
        set("active_subagents", count.clone());
    }
    if let Some(plan) = stats.get("plan_gauge").filter(|plan| plan.is_object()) {
        set("plan_gauge", plan.clone());
    }
    if let Some(end) = stats.get("prompt_cache_warm_until").filter(is_number) {
        set("cache_warm_until", end.clone());
    }
    usage
}

/// The part as a whole number from 0 to 100.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "Python does the same, and the result is from 0 to 100"
)]
pub(super) fn percent(part: i64, all: i64) -> i64 {
    let part = part as f64 / all as f64 * 100.0;
    part.round_ties_even().clamp(0.0, 100.0) as i64
}

/// What a client gets after a request: the numbers in both forms, because an old client reads only one of them.
pub(super) fn frame(stats: &Params) -> Value {
    let mut frame = Map::new();
    frame.insert("usage".to_owned(), of_terminal(stats).into());
    frame.extend(stats.clone());
    frame.into()
}

/// The numbers from the row of a stored chat.
pub(super) fn of_row(row: &Params) -> Params {
    let number = |name: &str| row.get(name).map_or(0, whole);
    let (input, output) = (number("input_tokens"), number("output_tokens"));
    let (read, written) = (number("cache_read_tokens"), number("cache_write_tokens"));
    let model = row.get("model").filter(|model| is_true(model)).cloned();
    let stats = json!({
        "input_tokens": input, "output_tokens": output, "cache_read_tokens": read, "cache_write_tokens": written,
        "reasoning_tokens": number("reasoning_tokens"), "prompt_tokens": input + read + written,
        "completion_tokens": output, "total_tokens": input + output, "api_calls": number("api_call_count"),
        "model": model.unwrap_or_else(|| "".into()),
    });
    stats.as_object().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{finite, of_row, of_terminal, rounded};

    #[test]
    fn a_number_is_rounded_as_in_python() {
        // `round(2.675, 2)` is 2.67, because the number in the computer is a little smaller.
        for (number, digits, result) in [(2.675, 2, 2.67), (0.5, 0, 0.0), (1.25, 1, 1.2)] {
            assert!((rounded(number, digits) - result).abs() < f64::EPSILON);
        }
        assert_eq!(finite(0.0), None);
        assert_eq!(finite(f64::NAN), None);
        assert_eq!(finite(2e6), None);
    }

    #[test]
    fn a_terminal_gets_only_known_numbers() {
        let row = json!({
            "input_tokens": 100, "output_tokens": 20, "cache_read_tokens": 300, "api_call_count": 2, "model": "m",
        });
        let stats = of_row(row.as_object().unwrap());
        let expected = json!({
            "model": "m", "input": 100, "output": 20, "reasoning": 0, "prompt": 400, "completion": 20, "total": 120,
            "calls": 2, "cache_hit_pct": 75,
        });
        assert_eq!(Value::from(of_terminal(&stats)), expected);
    }
}
