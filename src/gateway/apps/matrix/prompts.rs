//! Questions of the bot in Matrix. Matrix has no buttons, so a person answers with a reaction. The bot puts each sign
//! under its question first.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::HERE;
use crate::gateway::{
    apps::{
        text::text_of,
        things::{failed, fields, say},
    },
    commands::{
        function,
        loose::{Float, Items},
        step::{Step, except, new},
    },
    python::{is_true, str_of},
    rules::{Rule, live::Live, values::Object},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._EA_HEADER",
        |call| {
            let me = Live::argument(&call, "self");
            say(&me, "gateway.exec_approval.header", json!({}))
                .await
                .map(|title| format!("⚠️ **{title}**\n"))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_reaction_prompt",
        |call| {
            let question = Question {
                chat: call.get("chat_id")?,
                text: call.get("text")?,
                metadata: call.get("metadata")?,
                label: call.get("label")?,
            };
            let me = Live::argument(&call, "self");
            async {
                let signs: Vec<String> = me.function("builtins:list", [me.given("emojis")]).await?;
                let make = async |id: &Value, person: Option<String>, end: f64| {
                    me.given("make_prompt").part_of("", (id, person, end)).await
                };
                ask(&me, &question, &me.given("registry"), &signs, make).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_exec_approval_prompt",
        |call| {
            ask_for_a_command(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "prompt"),
            )
            .await
        }
    ),
    function!(KEEP, |call| {
        let choices: Vec<String> = call.get("choices")?;
        keep(&Live::argument(&call, "self"), &choices).await
    }),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_model_picker",
        |call| {
            let providers: Option<Vec<Map<String, Value>>> = call.get("providers")?;
            let (model, provider): (Value, Value) =
                (call.get("current_model")?, call.get("current_provider")?);
            let (chat, metadata): (Value, Value) = (call.get("chat_id")?, call.get("metadata")?);
            let about = Models {
                providers: providers.unwrap_or_default(),
                model,
                provider,
            };
            models(&Live::argument(&call, "self"), chat, metadata, &about).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_picker",
        |call| {
            let lines: Vec<String> = call.get("lines")?;
            let question = Question {
                chat: call.get("chat_id")?,
                text: lines.join("\n"),
                metadata: call.get("metadata")?,
                label: call.get("label")?,
            };
            let me = Live::argument(&call, "self");
            let choices: Map<String, Value> = call.get("choices")?;
            list(
                &me,
                &question,
                &me.given("registry"),
                choices,
                &me.given("on_selected"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_choice_picker",
        |call| {
            let (title, choices): (String, Vec<Map<String, Value>>) =
                (call.get("title")?, call.get("choices")?);
            let (chat, metadata): (Value, Value) = (call.get("chat_id")?, call.get("metadata")?);
            choose(
                &Live::argument(&call, "self"),
                chat,
                metadata,
                title,
                &choices,
            )
            .await
        }
    ),
];

/// Makes the question in the memory of the bot, after Matrix has it.
const KEEP: &str =
    "plugins.platforms.matrix.adapter:MatrixAdapter._send_exec_approval_prompt.<locals>._make";
/// The signs for the entries of a list. A list of models has only the first ten.
const SIGNS: [&str; 12] = [
    "1\u{fe0f}\u{20e3}",
    "2\u{fe0f}\u{20e3}",
    "3\u{fe0f}\u{20e3}",
    "4\u{fe0f}\u{20e3}",
    "5\u{fe0f}\u{20e3}",
    "6\u{fe0f}\u{20e3}",
    "7\u{fe0f}\u{20e3}",
    "8\u{fe0f}\u{20e3}",
    "9\u{fe0f}\u{20e3}",
    "\u{1f51f}",
    "\u{1f170}\u{fe0f}",
    "\u{1f171}\u{fe0f}",
];
const MOST_MODELS: usize = 10;

/// A question for a room.
struct Question {
    chat: Value,
    text: String,
    metadata: Value,
    label: String,
}

/// Sends a question, keeps it until a person answers, and puts the signs under it.
async fn ask<'a>(
    me: &Live<'a>,
    question: &Question,
    registry: &Live<'a>,
    signs: &[impl AsRef<str>],
    make: impl AsyncFnOnce(&Value, Option<String>, f64) -> Step<Live<'a>>,
) -> Step<Value> {
    let named = json!({"metadata": question.metadata});
    let sent = me
        .part_of_named("send", (&question.chat, &question.text), named)
        .await?;
    let id: Value = sent.field("message_id").await?;
    if !sent.field::<bool>("success").await? || !is_true(&id) {
        return Ok(json!(sent));
    }
    let person = text_of(question.metadata.get("requester_user_id"));
    let person = Some(person).filter(|person| !person.is_empty());
    let now: Float = me.function(&format!("{HERE}time.monotonic"), ()).await?;
    let time: f64 = me.field("_approval_timeout_seconds").await?;
    let prompt = make(&id, person, now.0 + time.max(0.0)).await?;
    registry.put("", &id, &prompt).await?;
    for sign in signs {
        let sign = sign.as_ref();
        let work = async {
            let reaction: Value = me
                .call("_send_reaction", (&question.chat, &id, sign))
                .await?;
            if is_true(&reaction) {
                prompt
                    .put("bot_reaction_events", sign, str_of(&reaction))
                    .await?;
            }
            Step::Ok(())
        };
        if let Err(error) = except(work.await)? {
            tracing::debug!(
                "Matrix: failed to add {} reaction {sign}: {}",
                question.label,
                error.text()
            );
        }
    }
    Ok(json!(sent))
}

/// Asks whether the agent may run a command.
async fn ask_for_a_command(me: &Live<'_>, prompt: &Live<'_>) -> Step<Value> {
    if !super::send::is_connected(me).await? {
        return Ok(failed("Not connected"));
    }
    let choices: Items<String> = prompt.field("choices").await?;
    let choices = choices.into_vec();
    let has = |choice: &str| choices.iter().any(|known| known == choice);
    let is_denied: bool = prompt.field("smart_denied").await?;
    let about = fields(
        prompt,
        &["text", "chat_id", "metadata", "session_key", "request_id"],
    )
    .await?;
    let tier = if is_denied {
        "once"
    } else {
        ["always", "session"]
            .into_iter()
            .find(|tier| has(tier))
            .unwrap_or("once")
    };
    // A question that does not show the whole command says nothing about how to allow it.
    let hint = if has("once") {
        let key = format!("platform.matrix.approval.typed_hint_{tier}");
        format!("{}\n\n", say(me, &key, json!({})).await?)
    } else {
        String::new()
    };
    let intro = say(me, "platform.matrix.approval.legend_intro", json!({})).await?;
    let (mut signs, mut legend) = (Vec::new(), Vec::new());
    for choice in &choices {
        signs.push(match choice.as_str() {
            "once" => "✅",
            "session" => "🌀",
            "always" => "♾️",
            _ => "❌",
        });
        let key = format!("platform.matrix.approval.legend_{choice}");
        legend.push(say(me, &key, json!({})).await?);
    }
    let text = format!(
        "{}\n\n{hint}{intro}\n{}",
        str_of(&about[0]),
        legend.join("\n")
    );
    let known = json!({
        "self": me, "session_key": about[3], "chat_id": about[1], "request_id": about[4], "choices": choices,
    });
    let make = me
        .callback(KEEP, known, &["message_id", "requester", "expires_at"])
        .await?;
    let args = (
        &about[1],
        text,
        &about[2],
        make,
        me.part("_approval_prompts_by_event").await?,
        json!({"$tuple": signs}),
        "approval",
    );
    me.part_of("_send_reaction_prompt", args)
        .await
        .map(|sent| json!(sent))
}

/// Keeps the question until a person answers. A new question in a chat takes the place of the old one.
async fn keep(me: &Live<'_>, choices: &[String]) -> Step<Value> {
    let (key, id) = (me.given("session_key"), me.given("message_id"));
    let old: Value = me.call("_approval_prompt_by_session.get", [&key]).await?;
    if is_true(&old) {
        me.call::<IgnoredAny>("_approval_prompts_by_event.pop", (old, Value::Null))
            .await?;
    }
    me.put("_approval_prompt_by_session", &key, &id).await?;
    let named = json!({
        "session_key": key, "chat_id": me.given("chat_id"), "message_id": id,
        "requester_user_id": me.given("requester"), "expires_at": me.given("expires_at"),
        "request_id": me.given("request_id"), "offered": {"$tuple": choices},
    });
    me.other(&format!("{HERE}_MatrixApprovalPrompt"))
        .part_of_named("", (), named)
        .await
        .map(|prompt| json!(prompt))
}

/// Sends a list. `choices` has the thing for each sign.
async fn list(
    me: &Live<'_>,
    question: &Question,
    registry: &Live<'_>,
    choices: Map<String, Value>,
    chosen: &Live<'_>,
) -> Step<Value> {
    let signs: Vec<String> = choices.keys().cloned().collect();
    let make = async |id: &Value, person: Option<String>, end: f64| {
        let named = json!({
            "chat_id": question.chat, "message_id": id, "session_key": me.given("session_key"), "choices": choices,
            "on_selected": chosen, "requester_user_id": person, "expires_at": end,
        });
        me.other(&format!("{HERE}_MatrixPickerPrompt"))
            .part_of_named("", (), named)
            .await
    };
    ask(me, question, registry, &signs, make).await
}

/// The models that a person can choose from, and the one that works now.
struct Models {
    providers: Vec<Map<String, Value>>,
    model: Value,
    provider: Value,
}

/// A model in the list, the key and the name of its provider, and the last provider with this key.
type Row<'a> = (String, String, String, Option<&'a Map<String, Value>>);

async fn models(me: &Live<'_>, chat: Value, metadata: Value, about: &Models) -> Step<Value> {
    if !super::send::is_connected(me).await? {
        return Ok(failed("Not connected"));
    }
    let mut rows: Vec<Row<'_>> = Vec::new();
    for provider in &about.providers {
        let slug = text_of(provider.get("slug"));
        let name = text_of(
            provider
                .get("name")
                .filter(|name| is_true(name))
                .or_else(|| provider.get("slug")),
        );
        let same = |other: &&Map<String, Value>| text_of(other.get("slug")) == slug;
        let last = about.providers.iter().rev().find(same);
        let models = provider.get("models").and_then(Value::as_array);
        for model in models.into_iter().flatten() {
            rows.push((str_of(model), slug.clone(), name.clone(), last));
        }
    }
    rows.truncate(MOST_MODELS);
    if rows.is_empty() {
        let text = say(me, "platform.matrix.picker.no_models", json!({})).await?;
        let sent = me
            .part_of_named("send", (&chat, text), json!({"metadata": metadata}))
            .await?;
        return Ok(json!(sent));
    }
    let label = me
        .function::<Value>("hermes_cli.providers:get_label", [&about.provider])
        .await;
    let label = except(label)?.unwrap_or_else(|_| about.provider.clone());
    let unknown = say(me, "platform.shared.unknown", json!({})).await?;
    let or_unknown = |value: &Value| {
        if is_true(value) {
            value.clone()
        } else {
            unknown.as_str().into()
        }
    };
    let mut lines = vec![
        say(me, "platform.matrix.picker.title", json!({})).await?,
        say(
            me,
            "platform.matrix.picker.current_model",
            json!({"model": or_unknown(&about.model)}),
        )
        .await?,
        say(
            me,
            "platform.matrix.picker.provider",
            json!({"provider": or_unknown(&label)}),
        )
        .await?,
    ];
    let plans = about
        .providers
        .iter()
        .filter_map(|provider| provider.get("plan_line"));
    lines.extend(
        plans
            .filter(|plan| is_true(plan))
            .map(|plan| format!("⚠️ {}", str_of(plan))),
    );
    lines.push(String::new());
    lines.push(say(me, "platform.matrix.picker.react_model", json!({})).await?);
    let (tables, names): (Vec<_>, Vec<_>) = rows.iter().map(|row| (row.3, &row.0)).unzip();
    let add = Object::name("hermes_cli.model_picker_usage:picker_row_suffix");
    let ends = new("builtins:map", (add, tables, names), json!({}));
    let ends: Vec<Value> = me.function("builtins:list", [ends]).await?;
    let mut choices = Map::new();
    for ((sign, (model, slug, name, _)), end) in SIGNS.iter().zip(&rows).zip(&ends) {
        choices.insert((*sign).to_owned(), json!({"$tuple": [model, slug]}));
        let end = if is_true(end) {
            format!(" · {}", str_of(end))
        } else {
            String::new()
        };
        lines.push(format!("{sign} `{model}` — {name}{end}"));
    }
    let question = Question {
        chat,
        text: lines.join("\n"),
        metadata,
        label: "model picker".to_owned(),
    };
    let registry = me.part("_model_picker_prompts_by_event").await?;
    let chosen = me.given("on_model_selected");
    list(me, &question, &registry, choices, &chosen).await
}

/// Sends a list of other things, for example for `/fast`.
async fn choose(
    me: &Live<'_>,
    chat: Value,
    metadata: Value,
    title: String,
    entries: &[Map<String, Value>],
) -> Step<Value> {
    if !super::send::is_connected(me).await? {
        return Ok(failed("Not connected"));
    }
    let (mut lines, mut choices) = (vec![title, String::new()], Map::new());
    for (sign, entry) in SIGNS.iter().zip(entries) {
        let value = text_of(entry.get("value"));
        let mut label = text_of(entry.get("label"));
        if label.is_empty() {
            label.clone_from(&value);
        }
        if entry.get("is_current").is_some_and(is_true) {
            let named = json!({"label": label});
            label = say(me, "platform.matrix.picker.current_suffix", named).await?;
        }
        lines.push(format!("{sign} {label}"));
        choices.insert((*sign).to_owned(), value.into());
    }
    if choices.is_empty() {
        return Ok(failed("No choices"));
    }
    lines.push(String::new());
    lines.push(say(me, "platform.matrix.picker.react_choice", json!({})).await?);
    let question = Question {
        chat,
        text: lines.join("\n"),
        metadata,
        label: "choice picker".to_owned(),
    };
    let registry = me.part("_choice_picker_prompts_by_event").await?;
    let chosen = me.given("on_choice_selected");
    list(me, &question, &registry, choices, &chosen).await
}
