//! Messages with buttons: a question, a request for permission, the choice of a model. And what happens when a person
//! presses one.

use std::{future::Future, sync::OnceLock};

use serde::{Serialize, de::IgnoredAny};
use serde_json::{Map, Value, json};

use super::{
    HERE, broken, event,
    inbound::installed,
    kit::for_slack,
    not_sent, sent,
    state::{keep_short, marker},
};
use crate::{
    apps::text::{length, text_of},
    commands::{
        function,
        loose::{dict, to_text},
        step::{Step, except, read},
    },
    python::{first_letters, is_true, repr, str_of, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._post_interactive_blocks",
        |call| {
            let (chat, text, blocks): (Value, Value, Vec<Value>) =
                (call.get("chat_id")?, call.get("text")?, call.get("blocks")?);
            let (is_clean, is_scoped): (bool, bool) =
                (call.get("sanitize")?, call.get("team_scoped")?);
            let me = Live::argument(&call, "self");
            let metadata = me.given("metadata");
            let answer = post(&me, &chat, &text, blocks, &metadata, is_clean, is_scoped).await;
            answer.map(|answer| json!(answer))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._send_interactive_prompt",
        |call| {
            let me = Live::argument(&call, "self");
            let label: String = call.get("label")?;
            let kind = Kind {
                label: &label,
                is_scoped: call.get("team_scoped_key")?,
                is_clean: call.get("sanitize")?,
            };
            let build = me.given("build");
            let card = async {
                let card: Tuple<(Value, Vec<Value>)> = build.call("", ()).await?;
                Step::Ok(card.items)
            };
            let result = ask(
                &me,
                &me.given("chat_id"),
                &me.given("metadata"),
                card,
                &kind,
            )
            .await;
            async {
                let posted = match result? {
                    Ok(posted) => posted,
                    Err(result) => return Ok(result),
                };
                if let (Some(key), Some(marks)) = (&posted.key, me.given_or_none("resolved")) {
                    marks.call::<()>("__setitem__", (key, false)).await?;
                    me.call::<()>(
                        "_trim_oldest_dict_entries",
                        (marks, me.given("resolved_max")),
                    )
                    .await?;
                }
                Step::Ok(posted.result())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._EA_HEADER",
        |call| {
            let me = Live::argument(&call, "self");
            say(&me, "gateway.exec_approval.header", json!({}))
                .await
                .map(|text| format!(":warning: *{text}*\n"))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._EA_SMART_DENY_LINE",
        |call| {
            let me = Live::argument(&call, "self");
            let line = say(&me, "gateway.exec_approval.smart_deny_line", json!({})).await;
            line.map(|line| match line.split_once(':') {
                Some((label, rest)) => format!("\n*{label}:*{rest}"),
                None => format!("\n{line}"),
            })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._send_exec_approval_prompt",
        |call| {
            may_run(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "prompt"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_slash_confirm",
        |call| {
            let me = Live::argument(&call, "self");
            let (title, message): (Option<String>, String) =
                (call.get("title")?, call.get("message")?);
            let value = format!(
                "{}|{}",
                str_of(&call.get("session_key")?),
                str_of(&call.get("confirm_id")?)
            );
            let card = confirm(&me, title.unwrap_or_default(), &message, &value);
            let kind = Kind {
                label: "send_slash_confirm",
                is_scoped: true,
                is_clean: true,
            };
            let done = ask(
                &me,
                &me.given("chat_id"),
                &me.given("metadata"),
                card,
                &kind,
            )
            .await;
            done.map(|done| done.map_or_else(|result| result, |posted| posted.result()))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._build_model_picker_provider_blocks",
        |call| {
            let providers: Vec<Value> = call.get("providers")?;
            let (model, name): (Value, Value) =
                (call.get("current_model")?, call.get("provider_label")?);
            providers_card(&Live::argument(&call, "self"), &providers, &model, &name).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._build_model_picker_model_blocks",
        |call| {
            let providers: Vec<Value> = call.get("providers")?;
            models_card(
                &Live::argument(&call, "self"),
                &providers,
                &call.get("provider_slug")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_model_picker",
        |call| { choose_model(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._update_picker_message",
        |call| {
            let me = Live::argument(&call, "self");
            let (channel, team): (Value, Value) = (call.get("channel_id")?, call.get("team_id")?);
            let picker = Picker {
                me: &me,
                channel,
                team,
                time: call.get("msg_ts")?,
            };
            picker.close(&call.get::<String>("section_text")?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_model_picker_action",
        |call| {
            let (body, action): (Value, Value) = (call.get("body")?, call.get("action")?);
            model_pressed(&Live::argument(&call, "self"), &body, dict(&action)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_clarify",
        |call| {
            let (choices, question): (Option<Vec<Value>>, Option<String>) =
                (call.get("choices")?, call.get("question")?);
            let choices = choices.unwrap_or_default();
            question_for(
                &Live::argument(&call, "self"),
                &question.unwrap_or_default(),
                &choices,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._is_interactive_user_authorized",
        |call| {
            let (user, channel, name): (Value, Value, Value) = (
                call.get("user_id")?,
                call.get("channel_id")?,
                call.get("user_name")?,
            );
            may_press(
                &Live::argument(&call, "self"),
                &user,
                &channel,
                &name,
                &call.get("team_id")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._begin_interaction",
        |call| {
            let (body, action): (Value, Value) = (call.get("body")?, call.get("action")?);
            let (kind, is_scoped): (String, bool) = (call.get("kind")?, call.get("team_scoped")?);
            let press = pressed(
                &Live::argument(&call, "self"),
                &body,
                dict(&action)?,
                &kind,
                is_scoped,
            )
            .await;
            press.map(|press| {
                press.map(|press| {
                    let Press {
                        team,
                        action,
                        value,
                        message,
                        time,
                        channel,
                        name,
                        user,
                    } = press;
                    json!({"$tuple": [team, action, value, message, time, channel, name, user]})
                })
            })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._finalize_interactive_message",
        |call| {
            let me = Live::argument(&call, "self");
            let (channel, time, team): (Value, Value, Value) = (
                call.get("channel_id")?,
                call.get("msg_ts")?,
                call.get("team_id")?,
            );
            let (text, decision, other): (String, String, String) = (
                call.get("original_text")?,
                call.get("decision_text")?,
                call.get("placeholder")?,
            );
            let text = if text.is_empty() { &other } else { &text };
            let end = End {
                channel: &channel,
                time: &time,
                team: &team,
                label: &call.get::<String>("label")?,
            };
            end.show(&me, text, &decision, call.get("sanitize")?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_slash_confirm_action",
        |call| {
            let (body, action): (Value, Value) = (call.get("body")?, call.get("action")?);
            confirm_pressed(&Live::argument(&call, "self"), &body, dict(&action)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_feedback_action",
        |call| {
            let (body, action): (Value, Value) = (call.get("body")?, call.get("action")?);
            let me = Live::argument(&call, "self");
            async {
                me.given("ack").call::<IgnoredAny>("", ()).await?;
                tracing::info!(
                    "[Slack] Feedback button clicked: value={} user={} channel={} ts={}",
                    text_of(action.get("value")),
                    inner(&body, "user", "id"),
                    inner(&body, "channel", "id"),
                    inner(&body, "message", "ts")
                );
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._refuse_other_requester",
        |call| {
            let (person, body): (Option<String>, Value) =
                (call.get("requester")?, call.get("body")?);
            refuse(&Live::argument(&call, "self"), person.as_deref(), &body).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_approval_action",
        |call| {
            let (body, action): (Value, Value) = (call.get("body")?, call.get("action")?);
            approval_pressed(&Live::argument(&call, "self"), &body, dict(&action)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._update_clarify_message",
        |call| {
            let me = Live::argument(&call, "self");
            let (channel, time): (Value, Value) = (call.get("channel_id")?, call.get("msg_ts")?);
            let (text, decision): (String, String) =
                (call.get("question_text")?, call.get("decision_text")?);
            answered(&me, &channel, &time, &text, &decision).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.retire_clarify_card",
        |call| {
            let (id, notice): (Value, String) = (call.get("clarify_id")?, call.get("notice")?);
            let me = Live::argument(&call, "self");
            async {
                let card: Option<Tuple<(Value, Value, String)>> =
                    me.call("_clarify_messages.pop", (id, Value::Null)).await?;
                let Some(Tuple {
                    items: (channel, time, text),
                }) = card
                else {
                    return Ok(());
                };
                // A button that somebody presses now does nothing.
                me.put("_clarify_resolved", &time, true).await?;
                answered(&me, &channel, &time, &text, &notice).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_clarify_action",
        |call| {
            let (body, action): (Value, Value) = (call.get("body")?, call.get("action")?);
            answer_pressed(&Live::argument(&call, "self"), &body, dict(&action)?).await
        }
    ),
];

/// Slack refuses a longer text of a block.
const MOST_IN_A_BLOCK: usize = 3000;
/// Slack refuses a longer text on a button.
const MOST_ON_A_BUTTON: usize = 75;

/// A text of Hermes in the language of the person.
pub(super) async fn say(me: &Live<'_>, key: &str, named: Value) -> Step<String> {
    me.other(&format!("{HERE}t"))
        .call_named("", [key], named)
        .await
}

/// `(body.get(first) or {}).get(second, "")`
fn inner(body: &Value, first: &str, second: &str) -> String {
    body.get(first)
        .and_then(|inner| inner.get(second))
        .map_or_default(str_of)
}

fn section(text: &str) -> Value {
    json!({"type": "section", "text": {"type": "mrkdwn", "text": text}})
}

/// The first letters of a text that fit on a button.
fn on_a_button(text: &str) -> &str {
    first_letters(text, MOST_ON_A_BUTTON)
}

fn button(text: &str, action: &str, value: &str, style: &str) -> Value {
    event::button(on_a_button(text), action, value, style, false)
}

/// The client of the workspace of a channel, or of the given workspace.
pub(super) async fn client<'a>(
    me: &Live<'a>,
    channel: impl Serialize,
    team: &Value,
) -> Step<Live<'a>> {
    let team = if is_true(team) { team } else { &Value::Null };
    me.part_of_named("_get_client", [channel], json!({"team_id": team}))
        .await
}

async fn post<'a>(
    me: &Live<'a>,
    chat: impl Serialize,
    text: impl Serialize,
    blocks: Vec<Value>,
    metadata: &Live<'_>,
    is_clean: bool,
    is_scoped: bool,
) -> Step<Live<'a>> {
    let blocks = if is_clean {
        for_slack(blocks)
    } else {
        blocks.into()
    };
    let mut named = json!({"channel": &chat, "text": text, "blocks": blocks});
    let thread: Value = me
        .call("_resolve_thread_ts", (Value::Null, metadata))
        .await?;
    if is_true(&thread) {
        named["thread_ts"] = thread;
    }
    let team = if is_scoped {
        me.call("_metadata_team_id", [metadata]).await?
    } else {
        Value::Null
    };
    let client = me
        .part_of_named("_get_client", [chat], json!({"team_id": team}))
        .await?;
    client.part_of_named("chat_postMessage", (), named).await
}

/// How a message with buttons goes out.
struct Kind<'k> {
    /// The function of Hermes, for the log.
    label: &'k str,
    /// Whether the key of the message has its workspace.
    is_scoped: bool,
    is_clean: bool,
}

/// A message that Slack took.
struct Posted<'a> {
    time: Value,
    /// The key of the message, by which the bot sees that somebody presses a button a second time.
    key: Option<Value>,
    answer: Live<'a>,
}

impl Posted<'_> {
    fn result(&self) -> Value {
        sent(&self.time, &self.answer)
    }
}

/// Sends a message with buttons. The inner error is the result for the caller, because a card that does not go out is
/// no error of the program.
async fn ask<'a>(
    me: &Live<'a>,
    chat: &Live<'_>,
    metadata: &Live<'_>,
    card: impl Future<Output = Step<(Value, Vec<Value>)>> + Send,
    kind: &Kind<'_>,
) -> Step<Result<Posted<'a>, Value>> {
    if !has_app(me).await? {
        return Ok(Err(not_sent("Not connected")));
    }
    let chat: Value = me.call("_dm_target", (chat, metadata)).await?;
    let send = async {
        let (text, blocks) = card.await?;
        let answer = post(
            me,
            chat,
            text,
            blocks,
            metadata,
            kind.is_clean,
            kind.is_scoped,
        )
        .await?;
        let time: Value = answer.call("get", ("ts", "")).await?;
        let key = if !is_true(&time) {
            None
        } else if kind.is_scoped {
            Some(marker(
                &me.call("_metadata_team_id", [metadata]).await?,
                &time,
            ))
        } else {
            Some(time.clone())
        };
        Step::Ok(Posted { time, key, answer })
    };
    Ok(except(send.await)?.map_err(|error| {
        let text = error.text();
        tracing::error!("[Slack] {} failed: {text}", kind.label);
        not_sent(&text)
    }))
}

async fn has_app(me: &Live<'_>) -> Step<bool> {
    match me.child("_app").await? {
        Some(app) => app.is_true().await,
        None => Ok(false),
    }
}

/// Asks a person whether a command may run.
async fn may_run(me: &Live<'_>, prompt: &Live<'_>) -> Step<Value> {
    type Fields = Tuple<(
        Vec<Tuple<(String, String, Option<String>)>>,
        String,
        String,
        String,
        Value,
    )>;
    let names = ["actions", "session_key", "text", "command", "request_id"];
    let Tuple {
        items: (actions, key, text, command, request),
    } = read::<Fields>(prompt, &names).await?;
    let card = async {
        let mut buttons = Vec::new();
        for Tuple {
            items: (label, choice, style),
        } in &actions
        {
            let action = match choice.as_str() {
                "once" => "hermes_approve_once",
                "session" => "hermes_approve_session",
                "always" => "hermes_approve_always",
                "deny" => "hermes_deny",
                _ => return Err(broken()),
            };
            buttons.push(event::button(
                label,
                action,
                &key,
                style.as_deref().unwrap_or_default(),
                false,
            ));
        }
        let short = json!({"command": first_letters(&command, 100)});
        let shown = say(me, "platform.slack.approval.fallback_text", short).await?;
        Ok((
            shown.into(),
            vec![
                section(&text),
                json!({"type": "actions", "elements": buttons}),
            ],
        ))
    };
    let kind = Kind {
        label: "send_exec_approval",
        is_scoped: true,
        is_clean: true,
    };
    let (chat, metadata) = (me.given("prompt.chat_id"), me.given("prompt.metadata"));
    let posted = match ask(me, &chat, &metadata, card, &kind).await? {
        Ok(posted) => posted,
        Err(result) => return Ok(result),
    };
    if let Some(key) = &posted.key {
        me.put("_approval_resolved", key, false).await?;
        keep_short(me, "_approval_resolved", "_APPROVAL_RESOLVED_MAX").await?;
        if is_true(&request) {
            me.put("_approval_request_ids", key, request).await?;
            keep_short(me, "_approval_request_ids", "_APPROVAL_RESOLVED_MAX").await?;
        }
    }
    Ok(posted.result())
}

/// Asks a person whether a command of the chat may run.
async fn confirm(
    me: &Live<'_>,
    title: String,
    message: &str,
    value: &str,
) -> Step<(Value, Vec<Value>)> {
    let title = if title.is_empty() {
        say(me, "platform.slack.confirm.default_title", json!({})).await?
    } else {
        title
    };
    let title = first_letters(&title, 150);
    let room = MOST_IN_A_BLOCK - length(title) - "**\n\n...".len();
    let text = if length(message) > room {
        format!("{}...", first_letters(message, room))
    } else {
        message.to_owned()
    };
    let mut buttons = Vec::new();
    for (key, action, style) in [
        ("approve_once", "hermes_confirm_once", "primary"),
        ("always_approve", "hermes_confirm_always", ""),
        ("cancel", "hermes_confirm_cancel", "danger"),
    ] {
        let label = say(me, &format!("platform.slack.confirm.{key}"), json!({})).await?;
        buttons.push(button(&label, action, value, style));
    }
    let blocks = vec![
        section(&format!("*{title}*\n\n{text}")),
        json!({"type": "actions", "elements": buttons}),
    ];
    Ok((
        format!("{title}: {}", first_letters(&text, 100)).into(),
        blocks,
    ))
}

/// Slack shows at most so many lines in a list.
const MOST_IN_A_LIST: usize = 100;
const PROVIDER: &str = "hermes_model_provider";
const MODEL: &str = "hermes_model_model";
const BACK: &str = "hermes_model_back";
const CANCEL: &str = "hermes_model_cancel";

/// A line of a list. Its value is its place, because Slack refuses a long value.
fn line(text: &str, index: usize) -> Value {
    json!({"text": {"type": "plain_text", "text": text, "emoji": true}, "value": index.to_string()})
}

fn list(text: &str, action: &str, lines: &[Value]) -> Value {
    json!({
        "type": "static_select",
        "placeholder": {"type": "plain_text", "text": first_letters(text, 150), "emoji": true},
        "action_id": action, "options": lines,
    })
}

async fn cancel_button(me: &Live<'_>) -> Step<Value> {
    let label = say(me, "platform.slack.picker.cancel", json!({})).await?;
    let label = json!({"type": "plain_text", "text": on_a_button(&label), "emoji": true});
    Ok(
        json!({"type": "button", "text": label, "style": "danger", "action_id": CANCEL, "value": "cancel"}),
    )
}

/// How many lines the list does not show.
async fn more(me: &Live<'_>, count: i64) -> Step<String> {
    if count > 0 {
        say(
            me,
            "platform.slack.picker.more_available",
            json!({"count": count.to_string()}),
        )
        .await
    } else {
        Ok(String::new())
    }
}

/// `provider.get("total_models", len(models))`
fn count_of(provider: Option<&Value>, models: usize) -> Value {
    provider
        .and_then(|provider| provider.get("total_models"))
        .cloned()
        .unwrap_or_else(|| models.into())
}

fn models_of(provider: Option<&Value>) -> &[Value] {
    provider
        .and_then(|provider| provider.get("models"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The first step to another model: who gives it.
async fn providers_card(
    me: &Live<'_>,
    providers: &[Value],
    model: &Value,
    label: &Value,
) -> Step<Vec<Value>> {
    let mut lines = Vec::new();
    for (index, provider) in providers.iter().take(MOST_IN_A_LIST).enumerate() {
        let count = count_of(Some(provider), models_of(Some(provider)).len());
        let name = provider.get("name").ok_or_else(broken)?;
        lines.push(line(
            on_a_button(&format!("{} ({} models)", str_of(name), str_of(&count))),
            index,
        ));
    }
    let rest = providers.len().saturating_sub(MOST_IN_A_LIST);
    let extra = more(me, i64::try_from(rest).unwrap_or(i64::MAX)).await?;
    let model = if is_true(model) {
        model.clone()
    } else {
        say(me, "platform.shared.unknown", json!({})).await?.into()
    };
    let named = json!({"model": model, "provider": label, "extra": extra});
    let text = say(me, "platform.slack.picker.provider_header", named).await?;
    let hint = say(me, "platform.slack.picker.choose_provider", json!({})).await?;
    Ok(vec![
        section(first_letters(&text, MOST_IN_A_BLOCK)),
        json!({"type": "actions", "elements": [list(&hint, PROVIDER, &lines), cancel_button(me).await?]}),
    ])
}

fn provider_of<'p>(providers: &'p [Value], slug: &Value) -> Option<&'p Value> {
    providers
        .iter()
        .find(|provider| provider.get("slug") == Some(slug))
}

/// The second step: which model.
async fn models_card(me: &Live<'_>, providers: &[Value], slug: &Value) -> Step<Vec<Value>> {
    let provider = provider_of(providers, slug);
    let name = provider
        .and_then(|provider| provider.get("name"))
        .unwrap_or(slug);
    let models = models_of(provider);
    let models = &models[..models.len().min(MOST_IN_A_LIST)];
    let labels = provider
        .and_then(|provider| provider.get("model_labels"))
        .and_then(dict);
    let mut lines = Vec::new();
    for (index, model) in models.iter().enumerate() {
        let model = str_of(model);
        let short = model.rsplit('/').next().unwrap_or_default();
        let note = text_of(labels.and_then(|labels| labels.get(&model)));
        lines.push(if note.is_empty() {
            line(on_a_button(short), index)
        } else {
            let room = MOST_ON_A_BUTTON.saturating_sub(length(&note) + 3);
            line(&format!("{} · {note}", first_letters(short, room)), index)
        });
    }
    let count = count_of(provider, models.len())
        .as_i64()
        .ok_or_else(broken)?;
    let shown = i64::try_from(models.len()).unwrap_or(i64::MAX);
    let extra = more(me, count - shown).await?;
    let plan = provider
        .and_then(|provider| provider.get("plan_line"))
        .filter(|plan| is_true(plan));
    let plan = plan.map_or_default(|plan| format!("⚠️ {}\n", str_of(plan)));
    let named = json!({"provider": name, "extra": extra});
    let text = plan + &say(me, "platform.slack.picker.model_header", named).await?;
    let hint = say(
        me,
        "platform.slack.picker.choose_model",
        json!({"provider": name}),
    )
    .await?;
    let mut elements = vec![list(&hint, MODEL, &lines)];
    if is_true(slug) {
        let label = say(me, "platform.slack.picker.back", json!({})).await?;
        let label = json!({"type": "plain_text", "text": on_a_button(&label), "emoji": true});
        elements.push(json!({"type": "button", "text": label, "action_id": BACK, "value": slug}));
    }
    elements.push(cancel_button(me).await?);
    let text = first_letters(&text, MOST_IN_A_BLOCK);
    Ok(vec![
        section(text),
        json!({"type": "actions", "elements": elements}),
    ])
}

/// The name of the one who gives a model.
async fn label_of(me: &Live<'_>, slug: &Value) -> Step<Value> {
    let label = me.function("hermes_cli.providers:get_label", [slug]).await;
    Ok(except(label)?.unwrap_or_else(|_| slug.clone()))
}

/// Shows the lists by which a person changes the model.
async fn choose_model(me: &Live<'_>) -> Step<Value> {
    if !has_app(me).await? {
        return Ok(not_sent("Not connected"));
    }
    let metadata = me.given("metadata");
    let team: Value = me.call("_metadata_team_id", [&metadata]).await?;
    let named = json!({"team_id": team});
    let chat: Value = me
        .call_named("_ensure_dm_conversation", [me.given("chat_id")], named)
        .await?;
    let send = async {
        let thread: Value = me
            .call("_resolve_thread_ts", (Value::Null, &metadata))
            .await?;
        let provider: Value = me.given("current_provider").field("").await?;
        let label = label_of(me, &provider).await?;
        let providers: Vec<Value> = me.given("providers").field("").await?;
        if providers.is_empty() {
            return Ok(not_sent("No providers available"));
        }
        let model: Value = me.given("current_model").field("").await?;
        let blocks = providers_card(me, &providers, &model, &label).await?;
        let text = say(me, "platform.slack.picker.fallback_provider", json!({})).await?;
        let mut named = json!({"channel": chat, "text": text, "blocks": for_slack(blocks)});
        if is_true(&thread) {
            named["thread_ts"] = thread;
        }
        let client = me
            .part_of_named("_get_client", [&chat], json!({"team_id": team}))
            .await?;
        let answer = client.part_of_named("chat_postMessage", (), named).await?;
        let time: Value = answer.call("get", ("ts", "")).await?;
        if !is_true(&time) {
            return Ok(not_sent("No message timestamp returned"));
        }
        let state = json!({
            "providers": me.given("providers"), "session_key": me.given("session_key"), "chat_id": chat,
            "team_id": team, "current_model": model, "current_provider": provider,
            "on_model_selected": me.given("on_model_selected"), "stage": "provider", "selected_provider_slug": "",
        });
        me.put("_model_picker_state", marker(&team, &time), state)
            .await?;
        keep_short(me, "_model_picker_state", "_MODEL_PICKER_STATE_MAX").await?;
        Step::Ok(sent(&time, &answer))
    };
    match except(send.await)? {
        Ok(result) => Ok(result),
        Err(error) => {
            let text = error.text();
            tracing::error!("[Slack] send_model_picker failed: {text}");
            Ok(not_sent(&text))
        }
    }
}

/// The message with the lists for another model.
struct Picker<'p, 'a> {
    me: &'p Live<'a>,
    channel: Value,
    team: Value,
    time: Value,
}

impl Picker<'_, '_> {
    async fn update(&self, text: &str, blocks: Vec<Value>, problem: &str) -> Step<()> {
        let update = async {
            let named = json!({
                "channel": self.channel, "ts": self.time, "text": text, "blocks": for_slack(blocks),
            });
            let client = client(self.me, &self.channel, &self.team).await?;
            client
                .call_named::<IgnoredAny>("chat_update", (), named)
                .await
        };
        if let Err(error) = except(update.await)? {
            tracing::warn!(
                "[Slack] Failed to update model picker {problem}: {}",
                error.text()
            );
        }
        Ok(())
    }

    /// Shows only a text, without the lists.
    async fn close(&self, text: &str) -> Step<()> {
        let text = first_letters(text, MOST_IN_A_BLOCK);
        self.update(text, vec![section(text)], "message").await
    }

    async fn expire(&self) -> Step<()> {
        self.close(&say(self.me, "platform.shared.model_picker_expired", json!({})).await?)
            .await
    }

    async fn forget(&self, key: &Value) -> Step<()> {
        self.me
            .call::<IgnoredAny>("_model_picker_state.pop", (key, Value::Null))
            .await
            .map(|_| ())
    }
}

/// The thing in a list that a person chose. Python counts `-1` from the end, but here it is no choice.
fn chosen<'l>(list: &'l [Value], token: &Value) -> Option<&'l Value> {
    whole_number(token)
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| list.get(index))
}

async fn is_allowed(me: &Live<'_>, user: &Value, named: Value) -> Step<bool> {
    Ok(me
        .function(&format!("{HERE}authorization_ready"), [me])
        .await?
        && me
            .call_named("_is_interactive_user_authorized", [user], named)
            .await?)
}

async fn model_pressed(me: &Live<'_>, body: &Value, action: &Map<String, Value>) -> Step<()> {
    me.given("ack").call::<IgnoredAny>("", ()).await?;
    let team = Value::from(event::workspace(&json!({}), body, &installed(me).await?));
    let [sort, _, message, time, channel, name, user] =
        event::press(dict(body).ok_or_else(broken)?, action).ok_or_else(broken)?;
    let named = json!({"channel_id": channel, "user_name": name, "team_id": team});
    if !is_allowed(me, &user, named).await? {
        tracing::warn!(
            "[Slack] Unauthorized model picker click by {} - ignoring",
            str_of(&user)
        );
        return Ok(());
    }
    let states = me.part("_model_picker_state").await?;
    // The bot can have kept the message without its workspace.
    let key = if states.call("__contains__", [&time]).await? {
        time.clone()
    } else {
        marker(&team, &time)
    };
    let picker = Picker {
        me,
        channel,
        team,
        time,
    };
    let state = states.make("get", [&key]).await?;
    let state = match state {
        Some(state) if state.is_true().await? => state,
        _ => {
            tracing::debug!(
                "[Slack] Model picker state not found for marker={}",
                str_of(&key)
            );
            return picker.expire().await;
        }
    };
    let on_choice = state.make("get", ["on_model_selected"]).await?;
    let named = json!({"extra": me.given("self.config.extra")});
    let refusal = me.other("gateway.approval_actor:picker_refusal");
    let owner: Value = refusal.call_named("", (&on_choice, &user), named).await?;
    if is_true(&owner) {
        let text: Value = me
            .function("gateway.approval_actor:refusal_text", [owner])
            .await?;
        let thread = message.get("thread_ts").unwrap_or(&Value::Null);
        let named =
            json!({"channel": picker.channel, "user": user, "text": text, "thread_ts": thread});
        let client = client(me, &picker.channel, &picker.team).await?;
        return client
            .call_named::<IgnoredAny>("chat_postEphemeral", (), named)
            .await
            .map(|_| ());
    }
    if sort == CANCEL {
        picker.forget(&key).await?;
        return picker
            .close(&say(me, "platform.slack.picker.cancelled", json!({})).await?)
            .await;
    }
    let providers: Vec<Value> = state.call("get", ("providers", json!([]))).await?;
    let token = action
        .get("selected_option")
        .and_then(|option| option.get("value"))
        .cloned();
    let token = token.unwrap_or_else(|| "".into());
    let read = async |name: &str| state.call::<Value>("get", (name, "")).await;
    match sort.as_str() {
        Some(PROVIDER) => provider_chosen(&picker, &state, &key, &providers, &token).await,
        Some(BACK) => {
            state
                .call::<()>(
                    "update",
                    [json!({"stage": "provider", "selected_provider_slug": ""})],
                )
                .await?;
            let label = label_of(me, &read("current_provider").await?).await?;
            let blocks =
                providers_card(me, &providers, &read("current_model").await?, &label).await?;
            let text = say(me, "platform.slack.picker.fallback_provider", json!({})).await?;
            picker.update(&text, blocks, "(back)").await
        }
        Some(MODEL) if read("stage").await? == "model" => {
            let slug = read("selected_provider_slug").await?;
            let models = models_of(provider_of(&providers, &slug));
            let model = chosen(models, &token);
            if model.is_none() {
                tracing::warn!("[Slack] Invalid model picker index token: {}", repr(&token));
            }
            picker.forget(&key).await?;
            match (model, on_choice) {
                (Some(model), Some(on_choice)) if on_choice.is_true().await? => {
                    let chat: Value = state.call("__getitem__", ["chat_id"]).await?;
                    change_model(&picker, &on_choice, &chat, model, &slug).await
                }
                _ => picker.expire().await,
            }
        }
        _ => Ok(()),
    }
}

async fn provider_chosen(
    picker: &Picker<'_, '_>,
    state: &Live<'_>,
    key: &Value,
    providers: &[Value],
    token: &Value,
) -> Step<()> {
    let Some(provider) = chosen(providers, token).filter(|provider| !provider.is_null()) else {
        tracing::warn!(
            "[Slack] Invalid provider picker index token: {}",
            repr(token)
        );
        picker.forget(key).await?;
        return picker.expire().await;
    };
    let slug = provider.get("slug").cloned().unwrap_or_else(|| "".into());
    if models_of(Some(provider)).is_empty() {
        let text = say(
            picker.me,
            "platform.slack.picker.no_models_for_provider",
            json!({"provider": slug}),
        )
        .await?;
        picker.close(&text).await?;
        return picker.forget(key).await;
    }
    state
        .call::<()>(
            "update",
            [json!({"stage": "model", "selected_provider_slug": slug})],
        )
        .await?;
    let blocks = models_card(picker.me, providers, &slug).await?;
    let named = json!({"provider": provider.get("name").unwrap_or(&slug)});
    let text = say(picker.me, "platform.slack.picker.fallback_model", named).await?;
    picker.update(&text, blocks, "(provider→model)").await
}

async fn change_model(
    picker: &Picker<'_, '_>,
    on_choice: &Live<'_>,
    chat: &Value,
    model: &Value,
    slug: &Value,
) -> Step<()> {
    let me = picker.me;
    picker
        .close(
            &say(
                me,
                "platform.slack.picker.switching",
                json!({"model": model}),
            )
            .await?,
        )
        .await?;
    let (text, has_failed) = match except(on_choice.call::<Value>("", (chat, model, slug)).await)? {
        Ok(text) => {
            let text = str_of(&text);
            // The gateway tells of some errors with a text, in the language of the person.
            let start = except(say(me, "gateway.model.error_prefix", json!({"error": ""})).await)?;
            let start = start.unwrap_or_else(|_| "Error:".to_owned());
            let start = strip(&start);
            let has_failed = !start.is_empty() && text.starts_with(start);
            (text, has_failed)
        }
        Err(error) => {
            let error = error.text();
            tracing::error!("[Slack] Model picker callback failed: {error}");
            (
                say(
                    me,
                    "platform.slack.picker.switch_failed",
                    json!({"error": error}),
                )
                .await?,
                true,
            )
        }
    };
    let head = if has_failed {
        "switch_failed_header"
    } else {
        "switched_header"
    };
    let head = say(me, &format!("platform.slack.picker.{head}"), json!({})).await?;
    picker.close(&format!("{head}\n\n{text}")).await
}

/// The text of a question of the agent, and the parts of its card.
async fn card_of(
    me: &Live<'_>,
    id: &Value,
    question: &str,
    choices: &[Value],
) -> Step<(Value, Vec<Value>)> {
    // The same signs as in Slack: the question stays as it is, also with `<` in it.
    let escape = me.other("functools:partial");
    let escape = escape
        .part_of_named("", [me.other("html:escape")], json!({"quote": false}))
        .await?;
    let head = format!(
        "❓ {}",
        question
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    );
    // Slack cuts a long text on a button. So a long answer stands in the message, and its button has the number.
    let named = json!({"limit": MOST_IN_A_BLOCK, "max_label_cols": 48, "escape": escape});
    let write = me.other(&format!("{HERE}clarify_text_with_choices"));
    let Tuple {
        items: (text, has_numbers),
    } = write
        .call_named::<Tuple<(String, bool)>>("", (head, choices), named)
        .await?;
    let mut buttons = Vec::new();
    let value = str_of(id);
    for (index, choice) in choices.iter().enumerate() {
        let number = (index + 1).to_string();
        let choice = to_text(choice);
        let label = match strip(&choice) {
            _ if has_numbers => number,
            "" => say(me, "platform.slack.clarify.option_n", json!({"n": number})).await?,
            choice => choice.to_owned(),
        };
        let action = format!("hermes_clarify_choice_{index}");
        buttons.push(event::button(
            on_a_button(&label),
            &action,
            &format!("{value}|{index}"),
            "",
            true,
        ));
    }
    let label = say(me, "platform.slack.clarify.other", json!({})).await?;
    buttons.push(event::button(
        on_a_button(&label),
        "hermes_clarify_other",
        &format!("{value}|other"),
        "",
        true,
    ));
    let mut blocks = vec![section(&text)];
    blocks.extend(
        buttons
            .chunks(5)
            .map(|buttons| json!({"type": "actions", "elements": buttons})),
    );
    Ok((text.into(), blocks))
}

/// Asks a person a question of the agent, with a button for each answer.
async fn question_for(me: &Live<'_>, question: &str, choices: &[Value]) -> Step<Value> {
    if choices.is_empty() {
        let keys = [
            "chat_id",
            "question",
            "choices",
            "clarify_id",
            "session_key",
            "metadata",
        ];
        let named: Map<_, _> = keys
            .iter()
            .map(|name| ((*name).to_owned(), json!(me.given(name))))
            .collect();
        let base = me.other("gateway.platforms.base:BasePlatformAdapter.send_clarify");
        return Ok(json!(base.part_of_named("", [me], named.into()).await?));
    }
    let id: Value = me.given("clarify_id").field("").await?;
    // The text of the card stays, because the bot writes it again under the answer.
    let shown = OnceLock::new();
    let card = async {
        let (text, blocks) = card_of(me, &id, question, choices).await?;
        Step::Ok((shown.get_or_init(|| text).clone(), blocks))
    };
    let kind = Kind {
        label: "send_clarify",
        is_scoped: false,
        is_clean: false,
    };
    let chat = me.given("chat_id");
    let posted = match ask(me, &chat, &me.given("metadata"), card, &kind).await? {
        Ok(posted) => posted,
        Err(result) => return Ok(result),
    };
    if let Some(time) = &posted.key {
        me.put("_clarify_resolved", time, false).await?;
        keep_short(me, "_clarify_resolved", "_CLARIFY_RESOLVED_MAX").await?;
        let mut place: Value = posted.answer.call("get", ["channel"]).await?;
        if !is_true(&place) {
            place = chat.field("").await?;
        }
        me.put(
            "_clarify_messages",
            &id,
            json!({"$tuple": [to_text(&place), time, shown.get()]}),
        )
        .await?;
        keep_short(me, "_clarify_messages", "_CLARIFY_MESSAGE_MAX").await?;
    }
    Ok(posted.result())
}

/// Whether a person may press the buttons.
async fn may_press(
    me: &Live<'_>,
    user: &Value,
    channel: &Value,
    name: &Value,
    team: &Value,
) -> Step<bool> {
    let user = text_of(Some(user));
    let user = strip(&user);
    if user.is_empty() {
        return Ok(false);
    }
    let channel = text_of(Some(channel));
    let kind = if channel.starts_with('D') {
        "dm"
    } else {
        "group"
    };
    if me.child("_authorization_check").await?.is_some() {
        let known: Value = me
            .call("_is_sender_authorized", (user, kind, &channel))
            .await?;
        if !known.is_null() {
            return Ok(is_true(&known));
        }
    }
    if let Some(check) = me.make("_runner_auth_fn", ()).await?
        && check.function("builtins:callable", [&check]).await?
    {
        let ask = async {
            let name = Some(name)
                .filter(|name| is_true(name))
                .map(|name| strip(&to_text(name)).to_owned());
            let source = json!({
                "platform": Object::name("gateway.config:Platform.SLACK"),
                "chat_id": if channel.is_empty() { user } else { &channel }, "chat_type": kind, "user_id": user,
                "user_name": name, "scope_id": is_true(team).then(|| to_text(team)),
            });
            let source = me
                .other("gateway.session:SessionSource")
                .part_of_named("", (), source)
                .await?;
            check.call::<Value>("", [source]).await
        };
        match except(ask.await)? {
            Ok(allowed) => return Ok(is_true(&allowed)),
            Err(_) => {
                tracing::debug!(
                    "[Slack] Falling back to env-only interactive auth for user {user}"
                );
            }
        }
    }
    let read = async |name: &str| {
        me.function::<String>(&format!("{HERE}_scoped_gate_env"), [name])
            .await
    };
    let is_on = |value: &str| ["true", "1", "yes"].contains(&value.to_lowercase().as_str());
    if is_on(&read("SLACK_ALLOW_ALL_USERS").await?) {
        return Ok(true);
    }
    let known = read("SLACK_ALLOWED_USERS").await? + "," + &read("GATEWAY_ALLOWED_USERS").await?;
    let known: Vec<&str> = known
        .split(',')
        .map(strip)
        .filter(|id: &&str| !id.is_empty())
        .collect();
    if !known.is_empty() {
        return Ok(known.contains(&"*") || known.contains(&user));
    }
    Ok(is_on(&read("GATEWAY_ALLOW_ALL_USERS").await?))
}

/// A button that a person pressed who may do it.
struct Press {
    team: Value,
    action: Value,
    value: Value,
    message: Value,
    time: Value,
    channel: Value,
    name: Value,
    user: Value,
}

async fn pressed(
    me: &Live<'_>,
    body: &Value,
    action: &Map<String, Value>,
    kind: &str,
    is_scoped: bool,
) -> Step<Option<Press>> {
    me.given("ack").call::<IgnoredAny>("", ()).await?;
    let team = Value::from(event::workspace(&json!({}), body, &installed(me).await?));
    let [action, value, message, time, channel, name, user] =
        event::press(dict(body).ok_or_else(broken)?, action).ok_or_else(broken)?;
    let mut named = json!({"channel_id": channel, "user_name": name});
    if is_scoped {
        named["team_id"] = team.clone();
    }
    if !is_allowed(me, &user, named).await? {
        tracing::warn!(
            "[Slack] Unauthorized {kind} click by {} - ignoring",
            str_of(&user)
        );
        return Ok(None);
    }
    Ok(Some(Press {
        team,
        action,
        value,
        message,
        time,
        channel,
        name,
        user,
    }))
}

/// A message with buttons that gets its last form, without them.
struct End<'e> {
    channel: &'e Value,
    time: &'e Value,
    team: &'e Value,
    label: &'e str,
}

impl End<'_> {
    async fn show(&self, me: &Live<'_>, text: &str, decision: &str, is_clean: bool) -> Step<()> {
        let blocks = vec![
            section(text),
            json!({"type": "context", "elements": [{"type": "mrkdwn", "text": decision}]}),
        ];
        let blocks = if is_clean {
            for_slack(blocks)
        } else {
            blocks.into()
        };
        let update = async {
            let named = json!({"channel": self.channel, "ts": self.time, "text": decision, "blocks": blocks});
            let client = me
                .part_of_named("_get_client", [self.channel], json!({"team_id": self.team}))
                .await?;
            client
                .call_named::<IgnoredAny>("chat_update", (), named)
                .await
        };
        if let Err(error) = except(update.await)? {
            tracing::warn!(
                "[Slack] Failed to update {} message: {}",
                self.label,
                error.text()
            );
        }
        Ok(())
    }
}

/// `value or None`
fn or_none(value: &Value) -> &Value {
    if is_true(value) { value } else { &Value::Null }
}

/// The text of the card that a person pressed a button on. Slack makes it longer than it was, so it loses its end.
fn text_of_card(message: &Value, limit: Option<usize>) -> Step<String> {
    event::section(dict(message).ok_or_else(broken)?, limit).ok_or_else(broken)
}

/// The two parts of the value of a button.
fn parts_of(value: &Value) -> Option<(&str, &str)> {
    value.as_str()?.split_once('|')
}

/// Why the gateway refuses the person who pressed the button. It is the name of the one who may.
async fn owner(
    me: &Live<'_>,
    check: &str,
    args: impl Serialize,
    mut named: Value,
) -> Step<Option<String>> {
    named["extra"] = json!(me.given("self.config.extra"));
    me.other(&format!("{HERE}{check}"))
        .call_named("", args, named)
        .await
}

/// Tells only the person who pressed the button that the card is for another one.
async fn refuse(me: &Live<'_>, person: Option<&str>, body: &Value) -> Step<bool> {
    let Some(person) = person.filter(|person| !person.is_empty()) else {
        return Ok(false);
    };
    let (channel, user) = (inner(body, "channel", "id"), inner(body, "user", "id"));
    let team = event::workspace(&json!({}), body, &[]);
    let text: Value = me
        .function(&format!("{HERE}refusal_text"), [person])
        .await?;
    let thread = body
        .get("message")
        .and_then(|message| message.get("thread_ts"));
    let named = json!({"channel": channel, "user": user, "text": text, "thread_ts": thread});
    let client = client(me, &channel, &team.into()).await?;
    client
        .call_named::<IgnoredAny>("chat_postEphemeral", (), named)
        .await?;
    Ok(true)
}

async fn confirm_pressed(me: &Live<'_>, body: &Value, action: &Map<String, Value>) -> Step<()> {
    let Some(press) = pressed(me, body, action, "slash-confirm", true).await? else {
        return Ok(());
    };
    let Some((key, id)) = parts_of(&press.value) else {
        tracing::warn!(
            "[Slack] Malformed slash-confirm value: {}",
            str_of(&press.value)
        );
        return Ok(());
    };
    let person = owner(
        me,
        "slash_confirm_refusal",
        (key, id, &press.user),
        json!({}),
    )
    .await?;
    if refuse(me, person.as_deref(), body).await? {
        return Ok(());
    }
    let (choice, text) = match press.action.as_str() {
        Some("hermes_confirm_once") => ("once", "platform.slack.approval.resolved_once"),
        Some("hermes_confirm_always") => ("always", "platform.slack.confirm.resolved_always"),
        _ => ("cancel", "platform.slack.confirm.resolved_cancel"),
    };
    let decision = say(me, text, json!({"user": press.name})).await?;
    let (time, message) = (&press.time, &press.message);
    let text = text_of_card(message, Some(MOST_IN_A_BLOCK))?;
    let text = if text.is_empty() {
        "Confirmation prompt"
    } else {
        &text
    };
    let end = End {
        channel: &press.channel,
        time,
        team: or_none(&press.team),
        label: "slash-confirm",
    };
    end.show(me, text, &decision, true).await?;
    let run = async {
        let text: Value = me
            .function("approval.slash_confirm:resolve", (key, id, choice))
            .await?;
        if is_true(&text) {
            let mut named = json!({"channel": press.channel, "text": text});
            let thread = message
                .get("thread_ts")
                .filter(|thread| is_true(thread))
                .unwrap_or(time);
            if is_true(thread) {
                named["thread_ts"] = thread.clone();
            }
            let client = client(me, &press.channel, &press.team).await?;
            client
                .call_named::<IgnoredAny>("chat_postMessage", (), named)
                .await?;
        }
        Step::Ok(())
    };
    match except(run.await)? {
        Ok(()) => tracing::info!(
            "Slack button resolved slash-confirm for session {key} (choice={choice}, user={})",
            str_of(&press.user)
        ),
        Err(error) => tracing::error!(
            "Failed to resolve slash-confirm from Slack button: {}",
            error.text()
        ),
    }
    Ok(())
}

async fn approval_pressed(me: &Live<'_>, body: &Value, action: &Map<String, Value>) -> Step<()> {
    let Some(press) = pressed(me, body, action, "approval", true).await? else {
        return Ok(());
    };
    let (choice, text) = match press.action.as_str() {
        Some("hermes_approve_once") => ("once", "resolved_once"),
        Some("hermes_approve_session") => ("session", "resolved_session"),
        Some("hermes_approve_always") => ("always", "resolved_always"),
        _ => ("deny", "resolved_deny"),
    };
    let (key, user) = (&press.value, &press.user);
    // The bot can have kept the message without its workspace.
    let is_bare = me
        .call("_approval_resolved.__contains__", [&press.time])
        .await?;
    let card = if is_bare {
        press.time.clone()
    } else {
        marker(&press.team, &press.time)
    };
    let request: Value = me.call("_approval_request_ids.get", [&card]).await?;
    let named = json!({"request_id": request, "choice": choice});
    let person = owner(me, "approval_refusal", (key, user), named).await?;
    if refuse(me, person.as_deref(), body).await? {
        return Ok(());
    }
    // `True` is a card that somebody has answered, or one that the bot does not know.
    if is_true(&me.call("_approval_resolved.pop", (&card, true)).await?) {
        return Ok(());
    }
    let request: Value = me
        .call("_approval_request_ids.pop", (&card, Value::Null))
        .await?;
    // The agent goes on first. Then the card can show whether the answer came in time.
    let named = json!({"actor_id": user, "extra": me.given("self.config.extra")});
    let resolve = me.other("approval.gate:resolve_gateway_approval_card");
    let count = match except(
        resolve
            .call_named::<i64>("", (key, choice, request), named)
            .await,
    )? {
        Ok(count) => {
            tracing::info!(
                "Slack button resolved {count} approval(s) for session {} (choice={choice}, user={})",
                str_of(key),
                str_of(user)
            );
            count
        }
        Err(error) => {
            tracing::error!(
                "Failed to resolve gateway approval from Slack button: {}",
                error.text()
            );
            0
        }
    };
    let decision = if count == 0 {
        say(me, "platform.shared.approval_expired", json!({})).await?
    } else {
        say(
            me,
            &format!("platform.slack.approval.{text}"),
            json!({"user": press.name}),
        )
        .await?
    };
    let deadline: String = me.call("_ea_deadline_line", ()).await?;
    let mut text = text_of_card(&press.message, Some(MOST_IN_A_BLOCK))?;
    if !deadline.is_empty() {
        text = text.replace(&deadline, "");
    }
    let text = if text.is_empty() {
        "Command approval request"
    } else {
        &text
    };
    let end = End {
        channel: &press.channel,
        time: &press.time,
        team: or_none(&press.team),
        label: "approval",
    };
    end.show(me, text, &decision, true).await
}

/// Shows the answer to a question under it.
async fn answered(
    me: &Live<'_>,
    channel: &Value,
    time: &Value,
    text: &str,
    decision: &str,
) -> Step<()> {
    let text = if text.is_empty() {
        "Clarification"
    } else {
        text
    };
    End {
        channel,
        time,
        team: &Value::Null,
        label: "clarify",
    }
    .show(me, text, decision, false)
    .await
}

async fn answer_pressed(me: &Live<'_>, body: &Value, action: &Map<String, Value>) -> Step<()> {
    let Some(press) = pressed(me, body, action, "clarify", false).await? else {
        return Ok(());
    };
    let Some((id, token)) = parts_of(&press.value) else {
        tracing::warn!("[Slack] Malformed clarify value: {}", str_of(&press.value));
        return Ok(());
    };
    let person = owner(me, "clarify_refusal", (id, &press.user), json!({})).await?;
    if refuse(me, person.as_deref(), body).await? {
        return Ok(());
    }
    if is_true(
        &me.call("_clarify_resolved.pop", (&press.time, true))
            .await?,
    ) {
        return Ok(());
    }
    let text = text_of_card(&press.message, None)?;
    let show =
        async |decision: &str| answered(me, &press.channel, &press.time, &text, decision).await;
    let forget = async || {
        me.call::<IgnoredAny>("_clarify_messages.pop", (id, Value::Null))
            .await
            .map(|_| ())
    };
    let named = json!({"user": press.name});
    let expired = say(me, "platform.slack.clarify.expired", named.clone()).await?;
    if press.action == "hermes_clarify_other" || token == "other" {
        // The next message of the person is the answer.
        if !is_true(
            &me.function("approval.clarify_gateway:mark_awaiting_text", [id])
                .await?,
        ) {
            forget().await?;
            return show(&expired).await;
        }
        return show(&say(me, "platform.slack.clarify.awaiting", named).await?).await;
    }
    let Some(index) = whole_number(&token.into()) else {
        tracing::warn!("[Slack] Invalid clarify choice token: {token}");
        return Ok(());
    };
    forget().await?;
    let (answer, shown) =
        if let Some(choice) = except(choice_at(me, id, index).await)?.ok().flatten() {
            (choice.clone(), choice)
        } else {
            let number = (index + 1).to_string();
            let shown = say(me, "platform.slack.clarify.choice_n", json!({"n": number})).await?;
            (format!("choice {number}"), shown)
        };
    if is_true(
        &me.function(
            "approval.clarify_gateway:resolve_gateway_clarify",
            (id, &answer),
        )
        .await?,
    ) {
        let named = json!({"user": press.name, "choice": shown});
        show(&say(me, "platform.slack.clarify.resolved", named).await?).await?;
        // The answer can hold private things, so the usual log does not have it.
        tracing::info!(
            "Slack button resolved clarify (id={id}, choice_index={index}, user={})",
            str_of(&press.user)
        );
        let answer = repr(&answer.into());
        tracing::debug!(
            "Slack clarify choice text (id={id}): {}",
            first_letters(&answer, 100)
        );
    } else {
        show(&expired).await?;
        tracing::warn!("[Slack] clarify resolve returned False (id={id}) — expired/reset");
    }
    Ok(())
}

/// The text of an answer that the agent waits for.
async fn choice_at(me: &Live<'_>, id: &str, index: i64) -> Step<Option<String>> {
    let Some(entry) = me
        .other("approval.clarify_gateway:_entries")
        .make("get", [id])
        .await?
    else {
        return Ok(None);
    };
    let choices: Option<Vec<Value>> = entry.field("choices").await?;
    let index = usize::try_from(index).ok();
    Ok(index.and_then(|index| choices?.get(index).map(to_text)))
}
