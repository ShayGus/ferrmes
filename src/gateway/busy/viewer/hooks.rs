//! Tells plugins that a chat has a question for a person, and that the question ended. A plugin cannot change it.

use serde_json::{Value, json};

use crate::gateway::{
    busy::Step,
    delivery::caught,
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Object, is_true},
    },
};

const SETTLE: &str = "gateway.session_prompt_hooks:_settle";
const TELL: &str = "gateway.session_prompt_hooks:_enqueue";
const CLASS: &str = "gateway.session_prompt_hooks:_Opened";

/// The questions that a person answers. All others are for a window.
const FOR_PERSON: [&str; 6] = [
    "sudo",
    "secret",
    "clarify",
    "vault.unlock_prompt",
    "vault.code",
    "vault.save_login",
];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    Rule::plain("gateway.session_prompt_hooks:_Opened.__init__", &[], |_| {
        let names = [
            "authority",
            "session_id",
            "kind",
            "prompt_id",
            "execution_generation",
        ];
        let answer = Answer::from(Value::Null);
        Some(names.into_iter().fold(answer, |answer, name| {
            answer.changes(&format!("self.{name}"), Object::argument(name))
        }))
    }),
    plain!(
        "gateway.session_prompt_hooks:_Opened.payload",
        &["session_id", "kind", "prompt_id", "execution_generation"],
        |call| {
            let need = |name| call.need::<Value>(name);
            json!({
                "session_id": need("session_id")?, "kind": need("kind")?,
                "prompt_id": need("prompt_id")?,
                "execution_generation": need("execution_generation")?,
            })
        }
    ),
    Rule::plain(
        "gateway.session_prompt_hooks:PromptTable.__init__",
        &[],
        |_| Some(Answer::from(Value::Null).changes("self.observed", json!({}))),
    ),
    flow!(
        "gateway.session_prompt_hooks:PromptTable.__delitem__",
        |call, prompt_id: Value| async {
            let table = Live::argument(call, "self");
            let plain = table.other("builtins:dict");
            plain
                .call::<()>("__delitem__", (&table, &prompt_id))
                .await?;
            end(&table, &prompt_id).await
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:PromptTable.pop",
        |call, prompt_id: Value, default: Items<Value>| async {
            let table = Live::argument(call, "self");
            let has: bool = table.call("__contains__", [&prompt_id]).await?;
            let mut known = vec![json!(&table), prompt_id.clone()];
            known.extend(default.0);
            let plain = table.other("builtins:dict");
            let value = plain.make("pop", known).await?;
            if has {
                end(&table, &prompt_id).await?;
            }
            Ok(value)
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:PromptTable.__copy__",
        |call| async {
            let table = Live::argument(call, "self");
            table.made_by("builtins:dict", [&table]).await
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:PromptTable.__deepcopy__",
        |call| async {
            let table = Live::argument(call, "self");
            let copy = table.made_by("builtins:dict", [&table]).await?;
            table
                .made_by("copy:deepcopy", (copy, Live::argument(call, "memo")))
                .await
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:control_opened",
        |call, session_id: Value, prompt_id: Value| async {
            let table = Live::argument(call, "controls").part("pending").await?;
            let seen = table.part("observed").await?;
            let Some(held) = table.make("get", [&prompt_id]).await? else {
                return Ok(());
            };
            if seen.call("__contains__", [&prompt_id]).await? {
                return Ok(());
            }
            let owner = Live::argument(call, "authority");
            let prompt = held.part_of("__getitem__", [1]).await?;
            let kind: Value = prompt.call("__getitem__", ["kind"]).await?;
            let turn: Value = prompt.call("get", ["execution_generation"]).await?;
            let known = (&owner, session_id, kind, &prompt_id, turn);
            let opened = owner.other(CLASS).part_of("", known).await?;
            seen.put("", &prompt_id, &opened).await?;
            tell_opened(&opened, Some(&owner), &prompt).await
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:request_opened",
        |call, session_id: Value, request_id: Value, method: Value, replay: Value| async {
            let is_for_person = method
                .as_str()
                .is_some_and(|name| FOR_PERSON.contains(&name));
            if !is_true(&replay) || !is_for_person {
                return Ok(None);
            }
            let events = Live::argument(call, "events");
            let owner = "gateway.session_prompt_hooks:_frame_owner";
            let owner = events.made_by(owner, (&events, &session_id)).await?;
            let known = (&owner, session_id, method, request_id, Value::Null);
            let opened = events.other(CLASS).part_of("", known).await?;
            tell_opened(&opened, owner.as_ref(), &Live::argument(call, "params")).await?;
            Ok(Some(opened))
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:request_settled",
        |call| async {
            let known = (
                Live::optional(call, "opened"),
                Live::argument(call, "reason"),
            );
            Live::name(call, SETTLE).call::<()>("", known).await
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:_settle",
        |call, reason: Value| async {
            let Some(opened) = Live::optional(call, "opened") else {
                return Ok(());
            };
            let mut told: Value = opened.call("payload", ()).await?;
            told["reason"] = reason;
            let known = (
                "on_session_prompt_settled",
                opened.child("authority").await?,
                told,
            );
            opened.function(TELL, known).await
        }
    ),
    flow!(
        "gateway.session_prompt_hooks:_frame_owner",
        |call, session_id: Value| async {
            let events = Live::argument(call, "events");
            let api = events
                .other("sys:modules")
                .make("get", ["gateway.run_api"])
                .await?;
            let gateway = match api {
                Some(api) => api.child("_ACTIVE_RUNNER").await?,
                None => None,
            };
            let Some(gateway) = gateway else {
                return Ok(None);
            };
            let all = "gateway.session_authorities:all_authorities";
            let all = events.other(all).part_of("", [gateway]).await?;
            for owner in all.items().await? {
                let is_own = "gateway.session_server_requests:owned_by";
                if events
                    .function(is_own, (&owner, &session_id, &events))
                    .await?
                {
                    return Ok(Some(owner));
                }
            }
            Ok(None)
        }
    ),
    flow!("gateway.session_prompt_hooks:_dispatch", |call| async {
        tell(call).await
    }),
    flow!(
        "gateway.session_prompt_hooks:_redacted",
        |call, value: Value| async {
            let any = Live::name(call, "agent.redact:redact_approval_display");
            Box::pin(without_secrets(&any, value)).await
        }
    ),
];

/// A question left the table.
async fn end(table: &Live<'_>, id: &Value) -> Step<()> {
    let opened = table.make("observed.pop", (id, Value::Null)).await?;
    table.function(SETTLE, (opened, "settled")).await
}

/// Tells the plugins that a question is open. They get a copy of it.
async fn tell_opened(opened: &Live<'_>, owner: Option<&Live<'_>>, question: &Live<'_>) -> Step<()> {
    let told = opened.part_of("payload", ()).await?;
    let copy = opened.made_by("copy:deepcopy", [question]).await?;
    told.put("", "params", copy).await?;
    opened
        .function(TELL, ("on_session_prompt", owner, told))
        .await
}

/// Calls the plugins in the profile of the chat. A plugin that fails changes nothing.
async fn tell(call: &Call) -> Step<()> {
    let hook = Live::argument(call, "hook_name");
    let told = Live::argument(call, "payload");
    let work = async {
        let mut named: Dict = told.function("builtins:dict", [&told]).await?;
        if let Some(question) = named.0.get("params") {
            // In the profile of the chat, so its own secrets become stars too.
            let clean = "gateway.session_prompt_hooks:_redacted";
            let clean: Value = told.function(clean, [question]).await?;
            named.0.insert("params".to_owned(), clean);
        }
        let run = told.other("hermes_cli.lifecycle:invoke_hook");
        run.call_named::<Value>("", [hook], named.0.into())
            .await
            .map(drop)
    };
    let done = match Live::optional(call, "authority") {
        Some(owner) => {
            let scope = owner.other("gateway.session_authorities:owner_scope");
            scope.within("", [&owner], work).await
        }
        None => work.await,
    };
    let is_config = "hermes_cli.config_backend:ConfigBackendUnavailable";
    if let Err(error) = done {
        if error.is_cancel() && !error.is(is_config) {
            return Err(error);
        }
        let name: String = call.get("hook_name").unwrap_or_default();
        tracing::debug!("{name} dispatch failed");
    }
    Ok(())
}

/// The same value with stars in place of secrets. A text that fails is left out.
async fn without_secrets(any: &Live<'_>, value: Value) -> Step<Value> {
    Ok(match value {
        Value::String(text) => {
            let clean = any.call_named("", [text], json!({"force": true})).await;
            if let Ok(clean) = caught(clean)? {
                clean
            } else {
                tracing::debug!("session prompt hook redaction failed");
                "".into()
            }
        }
        Value::Array(items) => {
            let mut clean = Vec::with_capacity(items.len());
            for item in items {
                clean.push(Box::pin(without_secrets(any, item)).await?);
            }
            clean.into()
        }
        Value::Object(items) => {
            // A tuple becomes a list, as in Hermes.
            let items = items.into_iter();
            let mut clean = serde_json::Map::new();
            for (name, item) in items {
                clean.insert(name, Box::pin(without_secrets(any, item)).await?);
            }
            clean.into()
        }
        value => value,
    })
}
