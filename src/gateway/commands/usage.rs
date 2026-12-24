//! `/usage` and `/insights`: how many tokens a chat used, and what the provider still allows.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    command::{Place, text, whole_number},
    loose::{self, clean, grouped, whole},
    status::{mark, messages, number, parts, rough_size, share, size_note, spare_model},
    step::{Step, except},
};
use crate::gateway::{
    python::words,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_usage_command",
        usage
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._declares_usage_policy",
        |call| {
            let place = Place::of_source(&call).await?;
            has_policy(&place, call.get("provider")?).await
        }
    ),
    function!(PLUGIN_LINES, |call| {
        let place = Place::of_source(&call).await?;
        let account: Account = call.get("account")?;
        let lines = account.lines(&place.gateway);
        place.in_profile(lines).await
    }),
    function!(
        "gateway.slash_commands_status:_usage_agent_stats_lines",
        |call| {
            let agent = Live::argument(&call, "agent");
            agent_lines(&agent).await
        }
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._context_breakdown_lines",
        |call| {
            let place = Place::of_source(&call).await?;
            let lines = parts_lines(&place, &Live::argument(&call, "agent")).await;
            except(lines).map(Result::unwrap_or_default)
        }
    ),
    command!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_insights_command",
        insights
    ),
    function!(RUN_INSIGHTS, |call| {
        let any = Live::argument(&call, "self");
        let args = (call.get("days")?, call.get("source")?);
        run_insights(&any, args).await
    }),
];

const PLUGIN_LINES: &str = "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_usage_command.<locals>.plugin_usage_lines";
const RUN_INSIGHTS: &str = "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_insights_command.<locals>._run_insights";

/// The account at a provider.
#[derive(Default, Deserialize, serde::Serialize)]
struct Account {
    provider: Value,
    base_url: Value,
    api_key: Value,
}

impl Account {
    /// The account that the chat uses: that of the agent, that of the last answer, or that of the next message.
    async fn find(place: &Place<'_>, agent: Option<&Live<'_>>, key: &Value) -> Step<Self> {
        let mut account = Self::default();
        if let Some(agent) = agent {
            let field =
                async |name| Step::Ok(agent.known_field::<Value>(name).await?.unwrap_or_default());
            account = Self {
                provider: field("provider").await?,
                base_url: field("base_url").await?,
                api_key: field("api_key").await?,
            };
        }
        if !is_true(&account.provider)
            && let Some(store) = place.gateway.child("persistence").await?
        {
            let saved = except(Self::saved(place, &store).await)?.unwrap_or_default();
            account.provider = saved.provider;
            account.base_url = saved.base_url;
        }
        if is_true(&account.provider) {
            return Ok(account);
        }
        // After a login there is no answer yet, but the login already has limits.
        let find = place
            .gateway
            .child("_resolve_session_agent_runtime")
            .await?;
        let named = json!({"source": place.source, "session_key": key, "fallback": false});
        let next = async {
            let route = place
                .gateway
                .other("asyncio:to_thread")
                .part_of_named("", [find], named)
                .await?;
            let route = route.item(1).await?;
            let get = async |name| match &route {
                Some(route) => route.call::<Value>("get", [name]).await,
                None => Ok(Value::Null),
            };
            Ok(Self {
                provider: get("provider").await?,
                base_url: get("base_url").await?,
                api_key: get("api_key").await?,
            })
        };
        Ok(except(next.await)?.unwrap_or_default())
    }

    /// The account of the last answer, from the database.
    async fn saved(place: &Place<'_>, store: &Live<'_>) -> Step<Self> {
        let id = place.chat().await?.id;
        let row = store.make("aio.sessions.get", [&id]).await?;
        let recent = store.make("aio.usage.recent_route", [&id]).await?;
        let mut account = Self::default();
        if let Some(recent) = recent {
            let route = recent.part("route").await?;
            account.provider = route.field("billing_provider").await?;
            if is_true(&account.provider) {
                account.base_url = route.field("billing_base_url").await?;
                return Ok(account);
            }
        }
        if let Some(row) = row {
            account.provider = row.field("billing_provider").await?;
            account.base_url = row.field("billing_base_url").await?;
        }
        Ok(account)
    }

    /// What the provider still allows.
    async fn lines(&self, any: &Live<'_>) -> Step<Vec<String>> {
        let find = any.other("gateway.slash_commands_status:fetch_account_usage");
        let named = json!({"base_url": self.base_url, "api_key": self.api_key});
        let found = find.make_named("", [&self.provider], named).await?;
        show_account(any, found).await
    }
}

async fn show_account(any: &Live<'_>, found: Option<Live<'_>>) -> Step<Vec<String>> {
    match found {
        Some(found) if found.is_true().await? => {
            let show = any.other("gateway.slash_commands_status:render_account_usage_lines");
            show.call_named("", [found], json!({"markdown": true}))
                .await
        }
        _ => Ok(Vec::new()),
    }
}

/// Whether the plugin of the provider says itself how the use of the account is read.
async fn has_policy(place: &Place<'_>, provider: Value) -> Step<bool> {
    let find = "agent.account_usage:declared_account_usage_policy";
    let find = place.gateway.made_by(find, [provider]);
    let found = place.in_profile(find).await;
    Ok(except(found)?.map_or_else(
        |_| {
            tracing::debug!("usage policy lookup failed");
            false
        },
        |policy| policy.is_some(),
    ))
}

async fn usage(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let key = place.chat_key().await?;
    let args = place.args().await?;
    let mut rest = words(&args).map(str::to_lowercase);
    let first = rest.next();
    if first.as_deref().is_some_and(|word| word != "reset") {
        let values = json!({"args": args});
        return place.text("gateway.usage.unknown_subcommand", values).await;
    }
    let agent = gateway.make("_resident_agent_for", [&key]).await?;
    let account = Account::find(place, agent.as_ref(), &key).await?;
    if first.is_some() {
        let is_forced = rest.any(|word| word == "--force");
        return reset(place, &account, is_forced).await;
    }
    let limits = limits(place, &account).await?;
    let credits = credits(place, agent.as_ref(), &account).await?;
    let mut blocks = Vec::new();
    if let Some(agent) = &agent
        && agent.child("session_total_tokens").await?.is_some()
        && number(Some(agent), "session_api_calls").await? > 0
    {
        blocks.push(agent_lines(agent).await?);
        let find = gateway.child("_context_breakdown_lines").await?;
        blocks.push(place.off_loop((find, agent, &place.source)).await?);
    } else {
        // Without an agent, the length of the messages gives a guess.
        let chat = place.chat().await?;
        match messages(place, &chat.id).await? {
            Err(answer) => return Ok(answer),
            Ok(Some(messages)) => {
                let (tokens, count) = rough_size(&messages).await?;
                let mut lines = Vec::new();
                for (key, values) in [
                    ("gateway.usage.header_session_info", json!({})),
                    ("gateway.usage.label_messages", json!({"count": count})),
                    (
                        "gateway.usage.label_estimated_context",
                        json!({"count": grouped(tokens)}),
                    ),
                    ("gateway.usage.detailed_after_first", json!({})),
                ] {
                    lines.push(place.text(key, values).await?);
                }
                blocks.push(lines);
            }
            Ok(None) if limits.is_empty() && credits.is_empty() => {
                return place.text("gateway.usage.no_data", json!({})).await;
            }
            Ok(None) => {}
        }
    }
    blocks.extend([limits, credits]);
    let blocks = blocks.into_iter().filter(|lines| !lines.is_empty());
    let blocks: Vec<_> = blocks.map(|lines| lines.join("\n")).collect();
    Ok(blocks.join("\n\n"))
}

/// Uses one of the resets of a Codex account, so that its limits begin again.
async fn reset(place: &Place<'_>, account: &Account, is_forced: bool) -> Step<String> {
    if loose::text(&account.provider).trim().to_lowercase() != "openai-codex" {
        let key = "gateway.usage.reset_wrong_provider";
        return place.text(key, json!({})).await;
    }
    let reset = "agent.account_usage:redeem_codex_reset_credit";
    let reset = place.gateway.other(reset);
    let named = json!({
        "base_url": account.base_url, "api_key": account.api_key, "force": is_forced,
    });
    let done = place
        .gateway
        .other("asyncio:to_thread")
        .part_of_named("", [reset], named)
        .await?;
    done.field("message").await
}

/// What the provider still allows. It is empty when the provider does not answer.
async fn limits(place: &Place<'_>, account: &Account) -> Step<Vec<String>> {
    let gateway = &place.gateway;
    if !is_true(&account.provider) {
        return Ok(Vec::new());
    }
    let find = gateway.child("_declares_usage_policy").await?;
    if place
        .off_loop((find, &place.source, &account.provider))
        .await?
    {
        let known = json!({"self": gateway, "source": place.source, "account": account});
        let lines = async {
            let find = gateway.callback(PLUGIN_LINES, known, &[]).await?;
            place.off_loop([find]).await
        };
        return Ok(except(lines.await)?.unwrap_or_default());
    }
    let find = gateway.other("gateway.slash_commands_status:fetch_account_usage");
    let named = json!({"base_url": account.base_url, "api_key": account.api_key});
    let found = gateway
        .other("asyncio:to_thread")
        .make_named("", (find, &account.provider), named)
        .await;
    show_account(gateway, except(found)?.unwrap_or_default()).await
}

/// The money of the account at Nous.
async fn credits(
    place: &Place<'_>,
    agent: Option<&Live<'_>>,
    account: &Account,
) -> Step<Vec<String>> {
    let state = match agent {
        Some(agent) => agent.child("_credits_state").await?,
        None => None,
    };
    let is_nous = "agent.billing_links:is_nous_inference_route";
    let or_empty = |value: &Value| Some(value.clone()).filter(is_true).unwrap_or("".into());
    let args = (or_empty(&account.provider), or_empty(&account.base_url));
    let is_nous: Value = place.function(is_nous, args).await?;
    let find = place
        .gateway
        .other("agent.account_usage_nous:nous_usage_lines");
    let named = json!({"nous_route": is_nous, "markdown": true, "credits_state": state});
    let lines: Step<Vec<String>> = place
        .gateway
        .other("asyncio:to_thread")
        .call_named("", [find], named)
        .await;
    let mut lines = except(lines)?.unwrap_or_default();
    for line in &mut lines {
        // A chat has no switch for the plan, so the text names the web page.
        let change = "agent.plan_limits:portal_wording";
        *line = place.function(change, [&*line]).await?;
    }
    Ok(lines)
}

/// The numbers of an agent.
async fn agent_lines(agent: &Live<'_>) -> Step<Vec<String>> {
    let say = async |key, values| text(agent, key, values).await;
    let count = async |name| number(Some(agent), name).await;
    let mut lines = Vec::new();
    if let Some(limit) = agent.make("get_rate_limit_state", ()).await?
        && limit.is_true().await?
        && is_true(&limit.field("has_data").await?)
    {
        let show = "agent.rate_limit_tracker:format_rate_limit_compact";
        let state: Value = agent.function(show, [limit]).await?;
        lines.push(say("gateway.usage.rate_limits", json!({"state": state})).await?);
        lines.push(String::new());
    }
    let model: Value = agent.field("model").await?;
    let spare = spare_model(agent, Some(agent), &clean(&model)).await?;
    lines.push(say("gateway.usage.header_session", json!({})).await?);
    lines.push(say("gateway.usage.label_model", json!({"model": model})).await? + &spare);
    for (key, name) in [
        ("gateway.usage.label_input_tokens", "session_input_tokens"),
        ("gateway.usage.label_output_tokens", "session_output_tokens"),
        ("gateway.usage.label_total", "session_total_tokens"),
    ] {
        let values = json!({"count": grouped(count(name).await?)});
        lines.push(say(key, values).await?);
    }
    let calls = json!({"count": count("session_api_calls").await?});
    lines.push(say("gateway.usage.label_api_calls", calls).await?);
    let memory = agent.part("context_compressor").await?;
    let used = number(Some(&memory), "last_prompt_tokens").await?;
    if used > 0 {
        let total = number(Some(&memory), "context_length").await?;
        let mark = mark(agent, Some(&memory)).await?;
        let values = json!({
            "used": format!("{mark}{}", grouped(used)), "total": grouped(total),
            "pct": format!("{mark}{:.0}", share(used, total)),
        });
        let line = say("gateway.usage.label_context", values).await?;
        lines.push(line + &size_note(Some(agent)).await?);
    }
    let times = number(Some(&memory), "compression_count").await?;
    if times != 0 {
        let values = json!({"count": times});
        lines.push(say("gateway.usage.label_compressions", values).await?);
    }
    let until: Value = agent
        .function("gateway.session_usage:safe_warm_until", [agent])
        .await?;
    let show = "agent.prompt_cache_clock:render_prompt_cache_state";
    let state: Value = agent.function(show, [until]).await?;
    if is_true(&state) {
        let values = json!({"state": state});
        lines.push(say("gateway.usage.label_prompt_cache", values).await?);
    }
    Ok(lines)
}

/// How much each part of the memory of the model has: the rules, the tools, the skills and the messages.
async fn parts_lines(place: &Place<'_>, agent: &Live<'_>) -> Step<Vec<String>> {
    let parts = match parts(place, agent).await? {
        Ok(parts) => parts,
        Err(answer) => return Ok(vec![answer]),
    };
    let list: Option<Vec<Map<String, Value>>> = parts.call("get", ["categories"]).await?;
    let list = list.unwrap_or_default();
    let total: Option<f64> = parts.call("get", ["estimated_total"]).await?;
    let mut lines = Vec::new();
    for part in list {
        let field = |name| part.get(name).cloned().unwrap_or_default();
        let tokens = whole(&field("tokens"));
        if tokens <= 0 {
            continue;
        }
        let id = loose::text(&field("id"));
        let key = format!("breakdown_cat_{id}");
        let mut label = place
            .text(&format!("gateway.usage.{key}"), json!({}))
            .await?;
        // A key without a text comes back as it is.
        if label.ends_with(&key) {
            label = loose::text(&field("label"));
            if label.is_empty() {
                label = id;
            }
        }
        #[expect(clippy::cast_precision_loss, reason = "a count of tokens is small")]
        let share = match total {
            Some(total) if total != 0.0 => (tokens as f64 / total * 100.0).round_ties_even(),
            _ => 0.0,
        };
        let values = json!({
            "label": label, "count": grouped(tokens), "pct": format!("~{share:.0}"),
        });
        lines.push(place.text("gateway.usage.breakdown_line", values).await?);
    }
    if !lines.is_empty() {
        let head = place.text("gateway.usage.breakdown_header", json!({}));
        lines.insert(0, head.await?);
    }
    Ok(lines)
}

/// What the person did in the last days, over all chats.
async fn insights(place: &Place<'_>) -> Step<Value> {
    // A phone makes one long dash of two short ones.
    let args = place.args().await?;
    let args = ["days", "source"].iter().fold(args, |args, name| {
        args.replace(['\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}'], "\u{2012}")
            .replace(&format!("\u{2012}{name}"), &format!("--{name}"))
    });
    let (mut days, mut source) = (30, None);
    let mut args = words(&args).peekable();
    while let Some(flag) = args.next() {
        if flag == "--days"
            && let Some(value) = args.next()
        {
            let Some(count) = whole_number(value) else {
                let values = json!({"value": value});
                let answer = place.text("gateway.insights.invalid_days", values);
                return Ok(answer.await?.into());
            };
            days = count;
        } else if flag == "--source"
            && let Some(value) = args.next()
        {
            source = Some(value.to_owned());
        } else if flag.chars().all(char::is_numeric) {
            days = whole_number(flag).unwrap_or(days);
        }
    }
    let known = json!({"self": place.gateway, "days": days, "source": source});
    let answer = async {
        let run = place.gateway.callback(RUN_INSIGHTS, known, &[]).await?;
        place.ask("_run_in_executor_with_context", [run]).await
    };
    match except(answer.await)? {
        Ok(answer) => Ok(answer),
        Err(error) => {
            tracing::error!("Insights command error: {}", error.text());
            let values = json!({"error": error});
            let answer = place.text("gateway.insights.error", values);
            Ok(answer.await?.into())
        }
    }
}

/// Reads the database of the profile. A thread of its own does it.
async fn run_insights(any: &Live<'_>, (days, source): (Value, Value)) -> Step<Value> {
    let scope: Value = any
        .function("persistence_assembly:profile_scope", ())
        .await?;
    let store = any
        .other("persistence_assembly:open_persistence")
        .part_of_named("", [scope], json!({"eager": true}))
        .await?;
    let answer = async {
        let engine = any
            .other("agent.insights:InsightsEngine")
            .part_of_named("", [&store], json!({"persistence": store}))
            .await?;
        let named = json!({"days": days, "source": source});
        let found = engine.make_named("generate", (), named).await?;
        engine.call("format_gateway", [found]).await
    };
    let answer = answer.await;
    store.call::<Value>("close", ()).await?;
    answer
}
