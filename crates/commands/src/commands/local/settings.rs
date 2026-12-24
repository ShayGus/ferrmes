//! The settings of a chat of this computer, for example in the terminal, and the reports that only it has.
//!
//! Such a chat keeps its settings for itself. A command that changes a setting for a chat app changes it here too.

use serde_json::{Value, json};
use uuid::Uuid;

use super::super::{
    loose::{is_local, to_text},
    step::{Step, except, reason, refusal},
};
use crate::{
    commands::step::storage,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_setting_commands:local_live", |call| {
        let runner = Live::argument(&call, "runner");
        let found = of_source(&runner, Live::optional(&call, "source")).await;
        found.map(|found| json!(found.map(|(_, live)| live)))
    }),
    function!("gateway.session_setting_commands:local_policy", |call| {
        let runner = Live::argument(&call, "runner");
        let policy = policy(&runner, Live::optional(&call, "source")).await;
        policy.map(|policy| json!(policy))
    }),
    function!(
        "gateway.session_setting_commands:session_busy_mode",
        |call| {
            let runner = Live::argument(&call, "runner");
            when_busy(&runner, &Live::argument(&call, "live")).await
        }
    ),
    function!(
        "gateway.session_setting_commands:local_live_for_route",
        |call| {
            let runner = Live::argument(&call, "runner");
            let found = of_route(&runner, call.get("session_key")?).await;
            found.map(|found| json!(found))
        }
    ),
    function!(
        "gateway.session_setting_commands:local_authority_live",
        |call| {
            let runner = Live::argument(&call, "runner");
            let found = of_source(&runner, Live::optional(&call, "source")).await;
            let pair = |items| json!(Tuple::<(Option<Live<'_>>, Option<Live<'_>>)> { items });
            found.map(|found| pair(found.map_or((None, None), |(one, two)| (Some(one), Some(two)))))
        }
    ),
    function!(
        "gateway.session_setting_commands:commit_reasoning_command",
        |call| {
            let choice = Choice {
                authority: Live::argument(&call, "authority"),
                chat: Live::argument(&call, "ref"),
            };
            let value: String = call.get("value")?;
            let is_global: Value = call.get("persist_global")?;
            let written = choice.write(&value, is_true(&is_global)).await;
            written.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.session_setting_commands:apply_pending_reasoning",
        |call| {
            let choice = Choice {
                authority: Live::argument(&call, "authority"),
                chat: Live::argument(&call, "ref"),
            };
            let live = Live::argument(&call, "live");
            let written = choice.write_waiting(&live).await;
            written.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.session_setting_commands:defer_local_model_pick",
        |call| {
            let authority = Live::argument(&call, "authority");
            let kept = keep_model(&authority, call.get("effort")?).await;
            kept.map(|()| Value::Null)
        }
    ),
    function!("gateway.session_info_reads:owner_lines", |call| {
        let authority = Live::argument(&call, "authority");
        let offload = Live::optional(&call, "offload");
        report(&authority, &authority.given("lines"), offload).await
    })
    .in_step(),
    function!(BUILD, |call| {
        let authority = Live::argument(&call, "authority");
        let scope = authority.other("gateway.session_authorities:owner_scope");
        let build = async {
            let lines = authority.given("lines").part_of("", ()).await?;
            let lines: Vec<String> = authority.function("builtins:list", [lines]).await?;
            Ok(lines.join("\n").trim_matches('\n').to_owned())
        };
        scope.within("", [&authority], build).await
    }),
    function!("gateway.session_info_reads:run_info_read", |call| {
        let authority = Live::argument(&call, "authority");
        let name: String = call.get("name")?;
        let known = async {
            let find = "gateway.session_policy:policy_for_source";
            let runner = authority.child("runner").await?;
            let source = authority.given("live").child("source").await?;
            let policy = authority.made_by(find, (runner, source)).await?;
            let known = json!({"authority": authority, "policy": policy, "name": name});
            let lines = authority.callback(LINES, known, &[]).await?;
            let lines = lines.ok_or_else(|| refusal("invalid_params"))?;
            report(&authority, &lines, None).await
        };
        known.await
    })
    .in_step(),
    function!(LINES, |call| {
        let authority = Live::argument(&call, "authority");
        let name: String = call.get("name")?;
        lines(&authority, Live::optional(&call, "policy"), &name).await
    }),
];

const BUILD: &str = "gateway.session_info_reads:owner_lines.<locals>.build";
const LINES: &str = "gateway.session_info_reads:run_info_read.<locals>.<lambda>";

// ---- Which chat it is ----

async fn all<'a>(any: &Live<'a>, things: impl serde::Serialize) -> Step<Vec<Live<'a>>> {
    let things = any.other("builtins:list").part_of("", [things]).await?;
    let mut all = Vec::new();
    for index in 0..things.length().await? {
        all.extend(things.item(index).await?);
    }
    Ok(all)
}

async fn authorities<'a>(runner: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let find = "gateway.session_authorities:all_authorities";
    all(runner, runner.made_by(find, [runner]).await?).await
}

async fn is_here(source: &Live<'_>) -> Step<bool> {
    let app: Option<Value> = source.known_field("platform").await?;
    Ok(app.is_some_and(|app| is_local(&app)))
}

/// The part of the gateway that has the chat, and the chat.
type Found<'a> = Option<(Live<'a>, Live<'a>)>;

async fn of_source<'a>(runner: &Live<'a>, source: Option<Live<'a>>) -> Step<Found<'a>> {
    let Some(source) = source else {
        return Ok(None);
    };
    if !is_here(&source).await? {
        return Ok(None);
    }
    for authority in authorities(runner).await? {
        let Some(chats) = authority.child("sessions").await? else {
            continue;
        };
        let id: Value = source.field("chat_id").await?;
        if let Some(live) = chats.make("get", [&id]).await?
            && is_here(&live.part("source").await?).await?
        {
            return Ok(Some((authority, live)));
        }
    }
    Ok(None)
}

async fn of_route<'a>(runner: &Live<'a>, route: Value) -> Step<Option<Live<'a>>> {
    if !is_true(&route) {
        return Ok(None);
    }
    for authority in authorities(runner).await? {
        let Some(chats) = authority.child("sessions").await? else {
            continue;
        };
        for live in all(runner, chats.make("values", ()).await?).await? {
            if live.field::<Value>("route").await? == route
                && let Some(source) = live.child("source").await?
                && is_here(&source).await?
            {
                return Ok(Some(live));
            }
        }
    }
    Ok(None)
}

/// The settings that a chat of this computer keeps from its start.
async fn policy<'a>(runner: &Live<'a>, source: Option<Live<'a>>) -> Step<Option<Live<'a>>> {
    let find = "gateway.session_policy:policy_for_source";
    if of_source(runner, source.clone()).await?.is_none() {
        return Ok(None);
    }
    runner.made_by(find, (runner, source)).await
}

/// What happens with a new message while the agent works.
async fn when_busy(runner: &Live<'_>, live: &Live<'_>) -> Step<Value> {
    let is_known = |value: &Value| {
        let value = value.as_str();
        value.is_some_and(|value| ["interrupt", "steer", "queue"].contains(&value))
    };
    let own: Option<Value> = live.known_field("busy_input_mode").await?;
    if let Some(own) = own.filter(is_known) {
        return Ok(own);
    }
    let source = live.child("source").await?;
    let find = "gateway.session_policy:policy_for_source";
    let Some(policy) = runner.made_by(find, (runner, &source)).await? else {
        return runner.call("_effective_busy_input_mode", [source]).await;
    };
    // In the terminal a person writes the next message while the agent answers. A stop there loses the work of the
    // agent.
    let kind: Option<Value> = policy.known_field("source").await?;
    let usual = if kind.is_some_and(|kind| kind == "tui") {
        "queue"
    } else {
        "interrupt"
    };
    let config = policy.part_of("config", ()).await?;
    let display: Value = config.call("get", ["display"]).await?;
    let value = display.get("busy_input_mode").cloned();
    let value = value.filter(is_known);
    Ok(value.unwrap_or_else(|| usual.into()))
}

// ---- How much the model thinks ----

/// A choice for one chat.
struct Choice<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
}

/// Whether the error only says that another part uses the chat now, or that the chat changed.
async fn is_refused(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    if reason(error).is_some() {
        return Ok(true);
    }
    let guards = any.other("persistence.core.errors:MUTATION_GUARD_REFUSALS");
    any.function("builtins:isinstance", (error, guards)).await
}

fn why(error: &HermesError) -> &str {
    let reason = error.field("reason").as_str();
    reason.unwrap_or("session_busy")
}

fn must_wait(error: &HermesError) -> bool {
    ["session_busy", "unknown_execution"].contains(&why(error))
}

impl<'a> Choice<'a> {
    async fn row(&self) -> Step<Option<Live<'a>>> {
        let get = storage(&self.authority).await?;
        let get = get.part("sessions.get").await?;
        let id: Value = self.chat.field("session_id").await?;
        self.authority.made_by("asyncio:to_thread", (get, id)).await
    }

    /// The change, with the numbers that the chat has now.
    async fn change(&self, row: &Live<'_>, effort: &Value) -> Step<Value> {
        let id: Value = self.chat.field("session_id").await?;
        let number = Uuid::new_v4().simple();
        Ok(json!({
            "session_id": id, "request_id": format!("reasoning-command:{number}"),
            "expected_revision": row.field::<Value>("runtime_revision").await?,
            "expected_generation": row.field::<Value>("runtime_generation").await?,
            "operation": "reasoning", "payload": {"effort": effort},
        }))
    }

    /// Writes the choice of a person, before the command answers. While the agent works, the choice waits.
    async fn write(&self, value: &str, is_global: bool) -> Step<()> {
        const TRIES: usize = 3;
        let authority = &self.authority;
        let effort: Value = if value == "reset" {
            if is_global {
                return Ok(());
            }
            Value::Null
        } else {
            let check = "hermes_constants:parse_reasoning_effort";
            if authority.function::<Value>(check, [value]).await?.is_null() {
                return Ok(());
            }
            value.into()
        };
        let id: Value = self.chat.field("session_id").await?;
        let live = authority.part_of("sessions.__getitem__", [id]).await?;
        if !is_here(&live.part("source").await?).await? {
            return Ok(());
        }
        let actor = authority.given("actor");
        for _ in 0..TRIES {
            let row = self.row().await?.ok_or_else(|| refusal("not_found"))?;
            let change = self.change(&row, &effort).await?;
            let write = "gateway.session_mutations:mutate_session";
            let args = (authority, &actor, &self.chat, change);
            let Err(error) = authority.function::<Value>(write, args).await else {
                return Ok(());
            };
            if !is_refused(authority, &error).await? {
                return Err(error);
            }
            if why(&error) == "revision_conflict" {
                // Another client changed the chat in between. That says nothing about this choice.
                continue;
            }
            if !must_wait(&error) {
                return Err(error);
            }
            break;
        }
        let items = (actor.field::<Value>("subject").await?, effort);
        live.set("pending_reasoning", Tuple { items }).await
    }

    /// Writes the choice that waited for the end of a turn.
    async fn write_waiting(&self, live: &Live<'_>) -> Step<()> {
        let authority = &self.authority;
        let waiting: Value = live.field("pending_reasoning").await?;
        live.set("pending_reasoning", Value::Null).await?;
        let Some([person, effort]) = members(&waiting).map(Vec::as_slice) else {
            return Ok(());
        };
        let write = async {
            let row = self.row().await?.ok_or_else(|| {
                let why = "'NoneType' object has no attribute 'runtime_revision'";
                HermesError::new("builtins:AttributeError", why)
            })?;
            let change = self.change(&row, effort).await?;
            let write = authority.other("gateway.session_mutations:write_mutation");
            let args = (authority, &self.chat, change, Value::Null);
            let named = json!({"principal_id": person});
            write.call_named::<Value>("", args, named).await
        };
        // The error must not stop the messages that wait. The choice holds for this program in any case.
        let Err(error) = except(write.await)? else {
            return Ok(());
        };
        let id = to_text(&self.chat.field("session_id").await?);
        if !is_refused(authority, &error).await? {
            let error = error.text();
            tracing::error!("Reasoning command on {id} failed to commit: {error}");
        } else if must_wait(&error) {
            let newer: Value = live.field("pending_reasoning").await?;
            if !is_true(&newer) {
                live.set("pending_reasoning", &waiting).await?;
            }
        } else {
            tracing::warn!("Reasoning command on {id} not committed: {}", why(&error));
        }
        Ok(())
    }
}

/// Keeps the model that a person chose with `/model` for the end of the turn.
async fn keep_model(authority: &Live<'_>, effort: Value) -> Step<()> {
    let (live, chosen) = (authority.given("live"), authority.given("result"));
    let id: Value = live.field("source.chat_id").await?;
    let store = storage(authority).await?;
    let receipt = store.part_of("bindings.receipt", [&id]).await?;
    let person = json!({"subject": receipt.field::<Value>("principal_id").await?});
    let owner = authority.other("types:SimpleNamespace");
    let owner = owner.part_of_named("", (), person).await?;
    // Two short names can mean one model at two addresses, so the short name goes with the choice.
    let short: Value = chosen.field("resolved_via_alias").await?;
    let model = if is_true(&short) {
        short
    } else {
        chosen.field("new_model").await?
    };
    let mut payload = json!({"model": model});
    let provider: Value = chosen.field("target_provider").await?;
    if is_true(&provider) {
        payload["provider"] = provider;
    }
    if is_true(&effort) {
        payload["reasoning"] = effort;
    }
    let profile: Value = authority.field("profile_id").await?;
    let make = authority.other("gateway.session_contract:SessionRef");
    let chat = make.part_of("", (profile, id)).await?;
    let number = Uuid::new_v4().simple();
    let request = json!({"request_id": format!("typed-model:{number}"), "payload": payload});
    let keep = "gateway.session_deferred_pick:defer_pick";
    let kept = authority.function::<Value>(keep, (authority, owner, chat, request));
    kept.await.map(|_| ())
}

// ---- Reports ----

/// `/toolsets` or `/platforms`.
async fn lines(authority: &Live<'_>, policy: Option<Live<'_>>, name: &str) -> Step<Value> {
    if name == "platforms" {
        let lines = "hermes_cli.cli_info_lines:platforms_lines";
        return authority.function(lines, ()).await;
    }
    if name != "toolsets" {
        return Err(HermesError::new("builtins:KeyError", name));
    }
    let tools: Value = match policy {
        Some(policy) => {
            let named = json!({"secrets": false});
            let config = policy.make_named("config", [authority], named).await?;
            let tools = policy.make("current_toolsets", [config]).await?;
            authority.function("builtins:list", [tools]).await?
        }
        None => json!([]),
    };
    let lines = "hermes_cli.cli_info_lines:toolsets_lines";
    authority.function(lines, [tools]).await
}

/// Makes the lines in another thread, with the settings of the profile.
async fn report<'a>(
    authority: &Live<'a>,
    lines: &Live<'a>,
    offload: Option<Live<'a>>,
) -> Step<Value> {
    let known = json!({"authority": authority, "lines": lines});
    let build = authority.callback(BUILD, known, &[]).await?;
    let in_thread = offload.unwrap_or_else(|| authority.other("asyncio:to_thread"));
    let output: Value = in_thread.call("", [build]).await?;
    Ok(json!({"type": "exec", "output": output}))
}
