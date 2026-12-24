//! `/compress` for a chat of this computer: a model or a plugin writes a summary of the old messages. This part makes
//! the summary, and `write.rs` puts it into the database.

mod engine;

use serde_json::{Map, Value, json};

use super::{
    super::{
        discard::storage,
        step::{Step, except, new, read, refusal},
    },
    model::or_empty,
    policy::{of_policy, settings},
};
use crate::gateway::rules::{
    Call, Rule,
    live::Live,
    values::{Tuple, is_true},
};
use engine::{Engine, end_engine};

pub(super) const OF_ENGINE: &[Rule] = engine::RULES;
pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_mutation_compress:compress_request",
        |call| {
            let any = Live::argument(&call, "payload");
            request(&any, &call.get("payload")?)
                .await
                .map(|it| json!(it))
        }
    ),
    function!(
        "gateway.session_mutation_compress:compress_preview_fields",
        |call| {
            let lines = Live::argument(&call, "messages");
            preview(&lines, &Live::argument(&call, "request")).await
        }
    ),
    function!(
        "gateway.session_mutation_compress:prepare_compress",
        |call| {
            let authority = Live::argument(&call, "authority");
            let live = Live::argument(&call, "live");
            let payload: Params = call.get("payload")?;
            prepare(&authority, &live, &payload, &call.get("prepared")?).await
        }
    )
    .in_step(),
    function!(SUMMARIZE, |call| {
        let summary = Summary::given(&call)?;
        summary.make().await
    }),
    function!(
        "gateway.session_mutation_compress:_request_tokens",
        |call| {
            let agent = Live::optional(&call, "agent");
            let lines = Live::argument(&call, "messages");
            tokens(&lines, agent.as_ref(), call.get("row").unwrap_or_default()).await
        }
    ),
    function!(
        "gateway.session_mutation_compress:finish_compress_engine",
        |call| {
            let authority = Live::argument(&call, "authority");
            let prepared = Live::optional(&call, "prepared");
            finish(&authority, prepared, call.get("result")?)
                .await
                .map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(NOTIFY, |call| {
        let owner = Live::argument(&call, "owner");
        tell_engine(&owner, call.get("result")?)
            .await
            .map(|()| Value::Null)
    }),
    function!(
        "gateway.session_mutation_compress:fire_post_compaction_hook",
        |call| {
            let authority = Live::argument(&call, "authority");
            let prepared: Value = call.get("prepared")?;
            let counts = &prepared["post_compaction"];
            tell_plugins(&authority, counts, &call.get("result")?)
                .await
                .map(|()| Value::Null)
        }
    )
    .in_step(),
];

type Params = Map<String, Value>;

const SUMMARIZE: &str = "gateway.session_mutation_compress:prepare_compress.<locals>.summarize";
const NOTIFY: &str = "gateway.session_mutation_compress:finish_compress_engine.<locals>.notify";
const COMPRESSOR: &str = "agent.context_compressor:ContextCompressor";
/// The roles of the messages that a summary can replace.
const ROLES: [&str; 3] = ["user", "assistant", "tool"];

/// What the person asks for. The words after the command come as `focus` alone.
pub(super) async fn request<'a>(any: &Live<'a>, payload: &Params) -> Step<Live<'a>> {
    let given = |name: &str, other: Value| payload.get(name).cloned().unwrap_or(other);
    let request = if payload.keys().all(|name| name == "focus") {
        let parse = any.other("agent.conversation_compression_manual:parse_compress_args");
        parse.part_of("", [given("focus", "".into())]).await?
    } else {
        let class = any.other("agent.conversation_compression_manual:CompressRequest");
        let named = json!({
            "preview": given("preview", false.into()), "partial": given("partial", false.into()),
            "keep_last": given("keep_last", 2.into()), "focus_topic": given("focus", Value::Null),
        });
        class.part_of_named("", (), named).await?
    };
    if is_true(&request.field("aggressive").await?) {
        return Err(refusal("unsupported_compress_options"));
    }
    Ok(request)
}

/// The messages that a summary can replace, as a list in Python.
pub(super) async fn countable<'a>(lines: &Live<'a>) -> Step<Live<'a>> {
    let role = new("operator:methodcaller", ("get", "role"), json!({}));
    let roles = new("builtins:map", (role, lines), json!({}));
    let roles: Vec<Value> = lines.function("builtins:list", [roles]).await?;
    let is_known = |role: &Value| role.as_str().is_some_and(|role| ROLES.contains(&role));
    let known: Vec<_> = roles.iter().map(is_known).collect();
    let lines_left = new("itertools:compress", (lines, known), json!({}));
    lines.other("builtins:list").part_of("", [lines_left]).await
}

/// What `/compress --preview` shows. It changes nothing.
pub(super) async fn preview(lines: &Live<'_>, request: &Live<'_>) -> Step<Value> {
    let wish: Tuple<Vec<Value>> = read(request, &["partial", "keep_last", "focus_topic"]).await?;
    let count = new(
        "agent.model_metadata:estimate_request_tokens_rough",
        [lines],
        json!({}),
    );
    let mut args = vec![json!(lines)];
    args.extend(wish.items);
    args.push(count);
    let make = "hermes_cli.partial_compress:summarize_compress_preview";
    let report: Value = lines.function(make, args).await?;
    Ok(json!({
        "status": "preview", "lines": report["lines"], "head_count": report["head_count"],
        "tail_count": report["tail_count"], "message_count": report["total"],
    }))
}

/// Makes the summary in another thread. The result goes to the function that writes it.
async fn prepare(
    authority: &Live<'_>,
    live: &Live<'_>,
    payload: &Params,
    prepared: &Value,
) -> Step<Value> {
    let request = request(authority, payload).await?;
    let policy = settings(authority, prepared).await?;
    let config = policy.part_of("config", [authority]).await?;
    let options: Value = config.call("get", ["compression"]).await?;
    if is_true(&options["checkpoint_required"]) {
        return Err(refusal("compression_checkpoint_required"));
    }
    let runner = authority.part("runner").await?;
    let route: Value = live.field("route").await?;
    let source = live.child("source").await?;
    let named = json!({"source": source, "session_key": route});
    let found = runner.call_named("_resolve_session_agent_runtime", (), named);
    let found: Tuple<(Value, Value)> = found.await?;
    let (model, runtime) = found.items;
    if runtime["api_mode"] == "codex_app_server" {
        return Err(refusal("runtime_coordination_required"));
    }
    let target = &prepared["snapshot"]["target"];
    let store = storage(authority).await?;
    let rows = store.make("messages.read_conversation", [target]).await?;
    let shape = new("operator:methodcaller", ["as_openai_message"], json!({}));
    let lines = new("builtins:map", (shape, rows), json!({}));
    let lines = authority
        .other("builtins:list")
        .part_of("", [lines])
        .await?;
    let lines = countable(&lines).await?;
    let mut head = lines.clone();
    let mut tail = authority.other("builtins:list").part_of("", ()).await?;
    if is_true(&request.field("partial").await?) {
        let split = "hermes_cli.partial_compress:split_history_for_partial_compress";
        let split = authority.other(split);
        let keep: Value = request.field("keep_last").await?;
        let split = split.part_of("", (&lines, keep)).await?;
        if let (Some(first), Some(last)) = (split.item(0).await?, split.item(1).await?) {
            // Without a last part, the summary takes all.
            if last.is_true().await? {
                head = first;
            }
            tail = last;
        }
    }
    if is_true(&request.field("preview").await?) {
        return preview(&lines, &request).await;
    }
    // The agent of the chat has the memory of the chat, and it can add to the summary.
    let resident = match runner.child("_cached_agent_for").await? {
        Some(find) => find.make("", [&route]).await?,
        None => None,
    };
    let owner = authority.other("types:SimpleNamespace");
    let named = json!({
        "context_compressor": null, "platform": engine::platform(source.as_ref()).await?,
        "_gateway_session_key": route,
    });
    let owner = owner.part_of_named("", (), named).await?;
    let known = json!({
        "authority": authority, "policy": policy, "config": config, "options": options, "model": model,
        "runtime": runtime, "resident": resident, "target": target, "owner": owner, "head": head, "tail": tail,
        "messages": lines, "request": request,
    });
    let work = authority.callback(SUMMARIZE, known, &[]).await?;
    let thread = authority.other("asyncio:to_thread");
    let made = thread.part_of("", [work]).await?;
    let (short, engine) = (made.item(0).await?, made.item(1).await?);
    owner.set("context_compressor", &engine).await?;
    let class = authority.other(COMPRESSOR);
    let is_own = authority
        .function("builtins:isinstance", (&engine, class))
        .await?;
    // An engine for only this summary ends after it.
    let is_owned = resident.is_none() && !is_true(&is_own);
    owner.set("owned", is_owned).await?;
    let done = Done {
        lines,
        owner,
        engine,
    };
    let Some(short) = short else {
        if is_owned {
            let end = authority.other("gateway.session_mutation_compress:_end_engine");
            let args = (end, &done.owner, target, &done.lines);
            thread.make("", args).await?;
        }
        let row = match &resident {
            Some(_) => None,
            None => store.make("sessions.get", [target]).await?,
        };
        return done.nothing(resident, row).await;
    };
    let has_plugins = !is_true(&policy.field("safe_mode").await?);
    done.with(&short, has_plugins, &options).await
}

/// The end of the work in the other thread.
struct Done<'a> {
    lines: Live<'a>,
    owner: Live<'a>,
    engine: Option<Live<'a>>,
}

impl<'a> Done<'a> {
    /// The line about the summary, such as "Compressed: 40 → 12 messages".
    async fn report(&self, short: &Live<'a>, before: Value, after: Value) -> Step<Live<'a>> {
        let report = "agent.manual_compression_feedback:summarize_manual_compression";
        let args = (&self.lines, short, before, after);
        let named = json!({"compression_state": self.engine});
        let report = self.lines.other(report);
        report.part_of_named("", args, named).await
    }

    /// The answer when there is nothing to make shorter. A chat without an agent has its instructions in its row.
    async fn nothing(&self, resident: Option<Live<'a>>, row: Option<Live<'a>>) -> Step<Value> {
        let row = match row {
            Some(row) => {
                let known: Tuple<(Value, Value)> =
                    read(&row, &["system_prompt", "tool_pin"]).await?;
                let (prompt, pin) = known.items;
                json!({"system_prompt": prompt, "tool_names": new("json:dumps", [pin], json!({}))})
            }
            None => Value::Null,
        };
        let count = "gateway.session_mutation_compress:_request_tokens";
        let count = self.lines.other(count);
        let count: Value = count.call("", (resident, &self.lines, row)).await?;
        let report = self.report(&self.lines, count.clone(), count).await?;
        Ok(json!({"status": "noop", "summary": report}))
    }

    /// The change with the new messages in it.
    async fn with(&self, short: &Live<'a>, has_plugins: bool, options: &Value) -> Step<Value> {
        let rough = |lines: &Live<'_>| {
            let count = "agent.model_metadata:estimate_request_tokens_rough";
            new(count, [lines], json!({}))
        };
        let lines = &self.lines;
        let report = self.report(short, rough(lines), rough(short)).await?;
        let counts = if has_plugins {
            let count = "agent.model_metadata:estimate_messages_tokens_rough";
            let gone = i64::try_from(lines.length().await?).unwrap_or(i64::MAX)
                - i64::try_from(short.length().await?).unwrap_or(i64::MAX);
            json!({
                "before_tokens": new(count, [lines], json!({})), "after_tokens": new(count, [short], json!({})),
                "messages_removed": gone,
            })
        } else {
            Value::Null
        };
        let in_place = json!({"default": true});
        let named = json!({
            "messages": short, "summary": report, "post_compaction": counts, "engine_owner": self.owner,
            "in_place": new("utils:is_truthy_value", [&options["in_place"]], in_place),
        });
        // `prepared` is an argument of the function.
        let prepared = [lines.given("prepared")];
        Ok(new("builtins:dict", prepared, named))
    }
}

/// The work in the other thread.
struct Summary<'a> {
    engine: Engine<'a>,
    options: Value,
    head: Live<'a>,
    tail: Live<'a>,
    lines: Live<'a>,
    request: Live<'a>,
}

impl<'a> Summary<'a> {
    fn given(call: &'a Call) -> Option<Self> {
        Some(Self {
            engine: Engine::given(call)?,
            options: call.get("options")?,
            head: Live::argument(call, "head"),
            tail: Live::argument(call, "tail"),
            lines: Live::argument(call, "messages"),
            request: Live::argument(call, "request"),
        })
    }

    async fn make(&self) -> Step<Value> {
        let engine = &self.engine;
        let scope = of_policy(&engine.authority, "policy_scope");
        let named = json!({"authority": engine.authority});
        let work = self.summarize();
        scope.within_named("", [&engine.policy], named, work).await
    }

    /// The new messages and the engine that wrote them. Without new messages, there was nothing to do.
    async fn summarize(&self) -> Step<Value> {
        let engine = &self.engine;
        let any = &engine.authority;
        let from_memory = match &engine.resident {
            Some(agent) => {
                let ask = "agent.conversation_compression:_pre_compress_memory_context";
                any.function(ask, (agent, &self.head, false)).await?
            }
            None => Value::from(""),
        };
        let done = |short: Option<Live<'a>>, by: &Live<'a>| {
            let items = (short, by);
            json!(Tuple { items })
        };
        if let Some(plugin) = engine.of_plugin().await? {
            let compress = any.other("gateway.session_mutation_compress:_engine_compress");
            let args = (
                &plugin,
                &self.head,
                &self.tail,
                &self.lines,
                &self.request,
                from_memory,
            );
            return match compress.make("", args).await {
                Ok(short) => Ok(done(short, &plugin)),
                Err(error) => {
                    if engine.resident.is_none() {
                        end_engine(&engine.owner, &engine.target, &self.lines).await?;
                    }
                    Err(error)
                }
            };
        }
        let compressor = self.compressor().await?;
        engine.take_ready(&compressor).await?;
        let copy = new("json:dumps", [&self.head], json!({}));
        let copy = new("json:loads", [copy], json!({}));
        let named = json!({
            "force": true, "fresh_summary": self.tail.is_true().await?,
            "focus_topic": self.request.field::<Value>("focus_topic").await?, "memory_context": from_memory,
        });
        let short = compressor.part_of_named("compress", [copy], named).await?;
        let mark = new(
            "operator:methodcaller",
            ("get", "_compressed_summary"),
            json!({}),
        );
        let marks = new("builtins:map", (mark, &short), json!({}));
        if !is_true(&any.function("builtins:any", [marks]).await?) {
            return Ok(done(None, &compressor));
        }
        let join = "hermes_cli.partial_compress:rejoin_compressed_head_and_tail";
        let short = any.made_by(join, (short, &self.tail)).await?;
        Ok(done(short, &compressor))
    }

    /// The summary writer of Hermes itself, with the model of the chat.
    async fn compressor(&self) -> Step<Live<'a>> {
        let engine = &self.engine;
        let any = &engine.authority;
        let option = |name: &str, other: i64| {
            let value = self.options.get(name).cloned();
            value.unwrap_or_else(|| other.into())
        };
        let least = "agent.agent_init:_parse_config_int";
        let least: i64 = any
            .function(least, (option("min_tail_user_messages", 1), 1))
            .await?;
        let named = json!({
            "base_url": engine.of_route("base_url"), "api_key": engine.of_route("api_key"),
            "provider": engine.of_route("provider"), "api_mode": engine.of_route("api_mode"), "quiet_mode": true,
            "abort_on_summary_failure": true, "protect_first_n": option("protect_first_n", 3),
            "protect_last_n": option("protect_last_n", 20), "min_tail_user_messages": least.max(1),
            "custom_providers": engine.config.make("get", ["custom_providers"]).await?,
        });
        any.other(COMPRESSOR)
            .part_of_named("", [&engine.model], named)
            .await
    }
}

/// The size of the next request: the instructions and the tools of the agent, and the messages.
async fn tokens(lines: &Live<'_>, agent: Option<&Live<'_>>, row: Value) -> Step<Value> {
    let (prompt, tools) = match agent {
        Some(agent) => {
            let prompt = agent.known_field("_cached_system_prompt").await?;
            let tools = match agent.child("tools").await? {
                Some(tools) if tools.is_true().await? => json!(tools),
                _ => Value::Null,
            };
            (or_empty(&prompt.unwrap_or_default()), tools)
        }
        None if row.is_object() => {
            let pin = row["tool_names"].as_str().filter(|pin| !pin.is_empty());
            // Without the row of the tools, the text is no JSON.
            let pin: Value = pin
                .and_then(|pin| serde_json::from_str(pin).ok())
                .unwrap_or_default();
            let tools = lines.other("agent.tool_snapshot:pinned_tool_defs");
            let tools = match tools.make("", [pin]).await? {
                Some(tools) if tools.is_true().await? => json!(tools),
                _ => Value::Null,
            };
            (or_empty(&row["system_prompt"]), tools)
        }
        None => ("".into(), Value::Null),
    };
    let count = lines.other("agent.model_metadata:estimate_request_tokens_rough");
    let named = json!({"system_prompt": prompt, "tools": tools});
    count.call_named("", [lines], named).await
}

// ---- After the summary is in the database ----

/// Does the work with the settings of the profile. An error only goes to the log, because the summary is saved.
async fn after(authority: &Live<'_>, what: &str, work: impl Future<Output = Step<()>>) -> Step<()> {
    let home: Value = authority.field("profile_id").await?;
    let home = new("pathlib:Path", [home], json!({}));
    let scope = authority.other("gateway.run:_async_profile_runtime_scope");
    if let Err(error) = except(scope.within("", [home], work).await)? {
        tracing::warn!("{what} failed: {}", error.text());
    }
    Ok(())
}

/// Tells the engine that its summary is in the database. An engine for only this summary ends here.
async fn finish(authority: &Live<'_>, prepared: Option<Live<'_>>, result: Value) -> Step<()> {
    let Some(prepared) = prepared else {
        return Ok(());
    };
    let Some(owner) = prepared.make("get", ["engine_owner"]).await? else {
        return Ok(());
    };
    if result.is_null() && !is_true(&owner.field("owned").await?) {
        return Ok(());
    }
    let known = json!({"owner": owner, "result": result, "prepared": prepared});
    let notify = async {
        let notify = authority.callback(NOTIFY, known, &[]).await?;
        let thread = authority.other("asyncio:to_thread");
        thread.make("", [notify]).await.map(drop)
    };
    after(authority, "context engine compression notification", notify).await
}

async fn tell_engine(owner: &Live<'_>, result: Value) -> Step<()> {
    if !result.is_null() {
        let tell = "agent.conversation_compression:_notify_context_engine_compression_complete";
        let named = json!({
            "new_session_id": result["target_session_id"], "old_session_id": result["previous_target_session_id"],
        });
        owner.other(tell).make_named("", [owner], named).await?;
    }
    if is_true(&owner.field("owned").await?) {
        let prepared = owner.given("prepared");
        let target = if result.is_null() {
            let snapshot: Value = prepared.call("__getitem__", ["snapshot"]).await?;
            snapshot["target"].clone()
        } else {
            result["target_session_id"].clone()
        };
        let lines = prepared.part_of("__getitem__", ["messages"]).await?;
        end_engine(owner, &target, &lines).await?;
    }
    Ok(())
}

/// Tells the plugins how much shorter the chat is.
async fn tell_plugins(authority: &Live<'_>, counts: &Value, result: &Value) -> Step<()> {
    let (new_id, old_id) = (
        &result["target_session_id"],
        &result["previous_target_session_id"],
    );
    let old_id = if old_id == new_id {
        json!("")
    } else {
        old_id.clone()
    };
    let mut named = json!({
        "session_id": new_id, "old_session_id": old_id, "kind": "summarize", "reason": "manual",
    });
    for (name, value) in counts.as_object().into_iter().flatten() {
        named[name] = value.clone();
    }
    let tell = async {
        let fire = authority.other("agent.compaction_events:fire_post_compaction");
        let thread = authority.other("asyncio:to_thread");
        thread.make_named("", [fire], named).await.map(drop)
    };
    after(authority, "post_compaction hook delivery", tell).await
}
