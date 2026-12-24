//! `approval.slash_confirm`: a command with a large effect asks first, such as `/reload mcp`. A person answers with a
//! button or with a word.

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use crate::{
    loose::{Float, dict},
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        macros::plain,
        values::{Tuple, is_true},
    },
    step::{Step, except, log_error},
};

const CHOICES: [&str; 3] = ["once", "always", "cancel"];
const GATE: &str = "mcp_reload_confirm";
const MODULE: &str = "approval.slash_confirm";

pub(super) const RULES: &[Rule] = &[
    function!("approval.slash_confirm:register", |call| {
        let names: [Value; 3] = [
            call.get("session_key")?,
            call.get("confirm_id")?,
            call.get("command")?,
        ];
        register(&near(&call), names).await
    }),
    function!("approval.slash_confirm:get_pending", |call| {
        let chat: Value = call.get("session_key")?;
        let near = near(&call);
        let waiting = near.other("approval.slash_confirm:_pending");
        let work = async {
            match waiting.make("get", [chat]).await? {
                Some(question) => near.other("builtins:dict").make("", [question]).await,
                None => Ok(None),
            }
        };
        near.hold("", work).await.map(|question| json!(question))
    }),
    function!("approval.slash_confirm:clear", |call| {
        let (chat, id): (Value, Value) = (call.get("session_key")?, call.get("confirm_id")?);
        let time: Float = call.get("timeout")?;
        let near = near(&call);
        let is_it = |question: &Question<'_>| id.is_null() || question.id == id;
        let work = async {
            let Some(question) = Question::take(&near, &chat, is_it).await? else {
                return Ok(false);
            };
            question.is_old(time.0).await.map(|is_old| !is_old)
        };
        near.hold("", work).await
    }),
    function!("approval.slash_confirm:clear_if_stale", |call| {
        let (chat, time): (Value, Float) = (call.get("session_key")?, call.get("timeout")?);
        let near = near(&call);
        let work = async {
            let is_old = match Question::of(&near, &chat).await? {
                Some(question) => question.is_old(time.0).await?,
                None => false,
            };
            if is_old {
                Question::take(&near, &chat, |_| true).await?;
            }
            Ok(is_old)
        };
        near.hold("", work).await
    }),
    function!("approval.slash_confirm:resolve", |call| {
        let (chat, id): (Value, Value) = (call.get("session_key")?, call.get("confirm_id")?);
        let time: Float = call.get("timeout")?;
        resolve(&near(&call), &chat, &id, time.0).await
    }),
    function!("approval.slash_confirm:approval_input_words", |call| {
        let key: String = call.get("input_key")?;
        input_words(&near(&call), &key)
            .await
            .map(|items| Tuple { items })
    }),
    function!("approval.slash_confirm:_word_choice", |call| {
        let answer: String = call.get("answer")?;
        word_choice(&near(&call), &answer).await
    }),
    function!("approval.slash_confirm:typed_choice", |call| {
        let (answer, allowed): (Value, Option<Vec<String>>) =
            (call.get("raw")?, call.get("allowed")?);
        typed_choice(&near(&call), &typed(&answer), allowed).await
    }),
    plain!(
        "approval.slash_confirm:gate_on",
        &[],
        |call, config: Value, key: String| { is_on(&config, &key) }
    ),
    function!("approval.slash_confirm:persist_opt_out", |call| {
        let key: String = call.get("key")?;
        turn_off(&near(&call), &key).await
    }),
    function!("approval.slash_confirm:mcp_reload_choice", |call| {
        let params: Map<String, Value> = call.get("params")?;
        reload_choice(&near(&call), &params).await
    }),
    function!("approval.slash_confirm:mcp_reload_refusal", |call| {
        let choice: Option<String> = call.get("choice")?;
        reload_refusal(&near(&call), choice.as_deref()).await
    }),
    function!("approval.slash_confirm:mcp_reload_opt_out", |call| {
        let choice: Option<String> = call.get("choice")?;
        reload_opt_out(&near(&call), choice.as_deref())
            .await
            .map(|items| Tuple { items })
    }),
];

/// The lock of all questions that wait for an answer.
fn near(call: &Call) -> Live<'_> {
    Live::name(call, "approval.slash_confirm:_lock")
}

async fn now(near: &Live<'_>) -> Step<f64> {
    near.function::<Float>("approval.slash_confirm:time.time", ())
        .await
        .map(|now| now.0)
}

/// Keeps the question of a chat. A new one takes the place of the one before.
async fn register(near: &Live<'_>, [chat, id, command]: [Value; 3]) -> Step<()> {
    let authority = match near.given_or_none("authority") {
        Some(authority) => Some(authority),
        None => {
            near.other("approval.context:prompt_authority")
                .make("", ())
                .await?
        }
    };
    let question = json!({
        "confirm_id": id, "command": command, "handler": near.given("handler"), "created_at": now(near).await?,
        "authority": authority,
    });
    near.hold(
        "",
        near.other("approval.slash_confirm:_pending")
            .put("", chat, question),
    )
    .await
}

struct Question<'a> {
    entry: Live<'a>,
    id: Value,
}

impl<'a> Question<'a> {
    async fn of(near: &Live<'a>, chat: &Value) -> Step<Option<Self>> {
        let waiting = near.other("approval.slash_confirm:_pending");
        let Some(entry) = waiting.make("get", [chat]).await? else {
            return Ok(None);
        };
        let id = entry.call("get", ["confirm_id"]).await?;
        Ok(Some(Self { entry, id }))
    }

    /// Takes the question away, if it is the right one.
    async fn take(
        near: &Live<'a>,
        chat: &Value,
        is_it: impl Fn(&Self) -> bool,
    ) -> Step<Option<Self>> {
        let question = Self::of(near, chat).await?.filter(is_it);
        if question.is_some() {
            let waiting = near.other("approval.slash_confirm:_pending");
            waiting.part_of("pop", (chat, Value::Null)).await?;
        }
        Ok(question)
    }

    async fn is_old(&self, time: f64) -> Step<bool> {
        let start: Option<Float> = self.entry.call("get", ["created_at"]).await?;
        Ok(now(&self.entry).await? - start.map_or(0.0, |start| start.0) > time)
    }
}

/// Gives the answer of the person to the command. A second press of the button finds no question.
async fn resolve(near: &Live<'_>, chat: &Value, id: &Value, time: f64) -> Step<Option<String>> {
    let work = async {
        let question = Question::take(near, chat, |question| question.id == *id).await?;
        match question {
            Some(question) if !question.is_old(time).await? => Ok(Some(question)),
            _ => Ok(None),
        }
    };
    let Some(question) = near.hold("", work).await? else {
        return Ok(None);
    };
    let command: String = question.entry.call("get", ("command", "?")).await?;
    let Some(handler) = question.entry.make("get", ["handler"]).await? else {
        return Ok(None);
    };
    match except(handler.call::<Value>("", [near.given("choice")]).await)? {
        Ok(Value::String(text)) => Ok(Some(text)),
        Ok(_) => Ok(None),
        Err(error) => {
            let error_text = error.text();
            let text = format!("Slash-confirm handler for /{command} raised: {error_text}");
            log_error(near, MODULE, "error", &text, &error).await?;
            Ok(Some(format!(
                "❌ Error handling confirmation: {error_text}"
            )))
        }
    }
}

/// The words for an answer: always the English ones, and those of the language of the person.
async fn input_words(near: &Live<'_>, key: &str) -> Step<Vec<String>> {
    let key = format!("approval.inputs.{key}");
    let text = near.other("approval.slash_confirm:t");
    let english = json!({"lang": near.other("approval.slash_confirm:DEFAULT_LANGUAGE")});
    let lists: [String; 2] = [
        text.call_named("", [&key], english).await?,
        text.call("", [&key]).await?,
    ];
    let mut words = Vec::new();
    // A text that no language has comes back as its key.
    for word in lists
        .iter()
        .filter(|list| **list != key)
        .flat_map(|list| list.split(','))
    {
        let word = strip(word).to_lowercase();
        if !word.is_empty() && !words.contains(&word) {
            words.push(word);
        }
    }
    Ok(words)
}

/// What a person wrote, without the space around it and in small letters.
fn typed(answer: &Value) -> String {
    strip(answer.as_str().unwrap_or_default()).to_lowercase()
}

async fn word_choice(near: &Live<'_>, answer: &str) -> Step<Option<&'static str>> {
    for choice in CHOICES {
        let words: Tuple<Vec<String>> = near
            .function(
                "approval.slash_confirm:approval_input_words",
                [format!("confirm_{choice}")],
            )
            .await?;
        if words.items.iter().any(|word| word == answer) {
            return Ok(Some(choice));
        }
    }
    Ok(None)
}

/// The choice of a person: one of the ids, the number of a row, or a word.
async fn typed_choice(
    near: &Live<'_>,
    answer: &str,
    allowed: Option<Vec<String>>,
) -> Step<Option<String>> {
    let word = async || {
        word_choice(near, answer)
            .await
            .map(|choice| choice.map(str::to_owned))
    };
    let Some(allowed) = allowed else {
        return word().await;
    };
    if allowed.iter().any(|id| id == answer) {
        return Ok(Some(answer.to_owned()));
    }
    let row = answer
        .parse::<usize>()
        .ok()
        .filter(|_| !answer.starts_with('+'));
    if let Some(id) = row.and_then(|row| allowed.get(row.checked_sub(1)?)) {
        return Ok(Some(id.clone()));
    }
    Ok(word().await?.filter(|choice| allowed.contains(choice)))
}

fn is_on(config: &Value, key: &str) -> bool {
    let rules = dict(config).and_then(|config| dict(config.get("approvals")?));
    rules.and_then(|rules| rules.get(key)).is_none_or(is_true)
}

/// Writes into the settings that this question must not come again.
async fn turn_off(near: &Live<'_>, key: &str) -> Step<bool> {
    let saved =
        near.function::<Value>("cli:save_config_value", (format!("approvals.{key}"), false));
    match except(saved.await)? {
        Ok(saved) if is_true(&saved) => return Ok(true),
        Ok(_) => {
            let text = format!(
                "approvals.{key}=false was not saved (config.yaml unwritable or ignored); the prompt stays on"
            );
            near.other("approval.slash_confirm:logger")
                .call::<()>("warning", ["%s", &text])
                .await?;
        }
        Err(error) => {
            let text = format!("Failed to persist approvals.{key}=false: {}", error.text());
            log_error(near, MODULE, "warning", &text, &error).await?;
        }
    }
    Ok(false)
}

async fn reload_choice(near: &Live<'_>, params: &Map<String, Value>) -> Step<Option<String>> {
    let is_set = |name: &str| params.get(name).is_some_and(|value| *value == true);
    if is_set("always") {
        return Ok(Some("always".to_owned()));
    }
    if is_set("confirm") {
        return Ok(Some("once".to_owned()));
    }
    let answer = typed(params.get("answer").unwrap_or(&Value::Null));
    if answer == "now" {
        return Ok(Some("once".to_owned()));
    }
    near.function("approval.slash_confirm:_word_choice", [answer])
        .await
}

async fn translated(near: &Live<'_>, key: &str) -> Step<String> {
    near.function("approval.slash_confirm:t", [key]).await
}

/// The answer that stops `/reload mcp`, until the person agrees.
async fn reload_refusal(near: &Live<'_>, choice: Option<&str>) -> Step<Option<Value>> {
    match choice {
        Some("cancel") => {
            let text = translated(near, "gateway.reload_mcp.cancelled").await?;
            return Ok(Some(json!({"status": "cancelled", "message": text})));
        }
        Some("once" | "always") => return Ok(None),
        _ => {}
    }
    let config = match except(
        near.function::<Value>("hermes_cli.config:load_config", ())
            .await,
    )? {
        Ok(config) => config,
        Err(error) => {
            let text = format!("Could not read approvals.{GATE}; asking before the reload");
            log_error(near, MODULE, "warning", &text, &error).await?;
            Value::Null
        }
    };
    if !is_on(&config, GATE) {
        return Ok(None);
    }
    let text: String = near
        .other("approval.slash_confirm:MCP_RELOAD_CONFIRM_MESSAGE")
        .field("")
        .await?;
    Ok(Some(json!({"status": "confirm_required", "message": text})))
}

async fn reload_opt_out(near: &Live<'_>, choice: Option<&str>) -> Step<(bool, String)> {
    if choice != Some("always") {
        return Ok((false, String::new()));
    }
    let is_saved: bool = near
        .function("approval.slash_confirm:persist_opt_out", [GATE])
        .await?;
    let key = if is_saved {
        "always_followup"
    } else {
        "always_save_failed"
    };
    Ok((
        is_saved,
        translated(near, &format!("gateway.reload_mcp.{key}")).await?,
    ))
}
