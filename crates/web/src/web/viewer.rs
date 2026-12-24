//! What the terminal on the same computer shows of a turn: the tools, the thoughts, the agents that help, the changes in
//! files.

use serde_json::{Value, json};

use super::KEPT;
use crate::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, is_true, is_word},
    },
    turn::tools::{given, inside, is_dict, or_nothing, run_in, set_all, tell},
};

macro_rules! viewer {
    ($name:literal) => {
        concat!("gateway.local_viewer_events:", $name)
    };
}

const SHOWS: &str = viewer!("show_reasoning");
const POLICY: &str = "gateway.session_policy:active_policy";
const WINDOW: &str = viewer!("_DESKTOP_UI_TOKEN");
const TODO: &str = viewer!("todo_state");
const STARTS: &str = "_local_tool_starts";
const FILES: &str = "_local_edit_snapshots";
const NOW: &str = "time:monotonic";
/// The programs that take the setting of the profile, because they never set it for a chat.
const WITH_THE_SETTING: [&str; 2] = ["tui", "gui"];

const SAY: &str = viewer!("wire.<locals>.say");
const PRINT: &str = viewer!("wire.<locals>.print_fn");

pub(super) const RULES: &[Rule] = &[
    flow!(SHOWS, |call| async {
        let turn = Live::argument(call, "turn");
        let Some(owner) = turn.child("_approval_owner").await? else {
            return Ok(false);
        };
        let owner = Owner(&owner);
        let Some(chat) = owner.chat().await? else {
            return Ok(false);
        };
        let shows = chat.known_field::<Value>("show_reasoning").await?;
        if let Some(shows) = shows.filter(|shows| !shows.is_null()) {
            return Ok(shows == true);
        }
        let standard = viewer!("launch_shows_reasoning");
        let args = (made(POLICY, &NONE), owner.part(0));
        turn.function(standard, args).await
    })
    .keeps(KEPT),
    flow!(viewer!("_config_default_launch"), |call| async {
        let policy = Live::name(call, POLICY).make("", ()).await?;
        match policy {
            Some(policy) => takes_the_setting(&policy).await,
            None => Ok(false),
        }
    }),
    flow!(viewer!("launch_shows_reasoning"), |call| async {
        let Some(policy) = Live::optional(call, "policy") else {
            return Ok(false);
        };
        if !takes_the_setting(&policy).await? {
            return Ok(false);
        }
        let owner = Live::argument(call, "authority");
        let named = json!({"secrets": false});
        let settings = policy.part_of_named("config", [owner], named).await?;
        let own = made("operator:call", &(inside(&settings, "get"), "display"));
        let shown = policy.other("gateway.display_config:local_display_config");
        let shown = shown.part_of("", [own]).await?;
        let shows: Value = shown.call("get", ("show_reasoning", true)).await?;
        Ok(is_true(&shows))
    })
    .keeps(KEPT),
    flow!(
        viewer!("_is_active_session_subagent"),
        |call, event_type: Value| async {
            let turn = Live::argument(call, "turn");
            let payload = Live::argument(call, "payload");
            belongs(&turn, &payload, &event_type).await
        }
    )
    .keeps(KEPT),
    flow!(
        viewer!("_publish_subagent"),
        |call, event_type: Value| async {
            let turn = Live::argument(call, "turn");
            of_helper(&turn, &Live::argument(call, "payload"), event_type).await
        }
    )
    .keeps(KEPT),
    flow!(
        viewer!("publish_progress"),
        |call, event_type: Value, name: Value, preview: Value| async {
            let turn = Live::argument(call, "turn");
            Box::pin(progress(&turn, event_type, name, preview)).await
        }
    )
    .keeps(KEPT),
    flow!(viewer!("restore"), |call| async {
        let Some(before) = Live::optional(call, "previous") else {
            return Ok(());
        };
        if !before.is_true().await? {
            return Ok(());
        }
        let window = (Object::name(WINDOW), Value::Null);
        if let Some(window) = before.make("pop", window).await? {
            let release = "gateway.local_desktop_ui:release";
            before.function::<Value>(release, [window]).await?;
        }
        let agent = made("itertools:repeat", &[Object::argument("agent")]);
        let rows = ["keys", "values"].map(|part| made("operator:call", &[inside(&before, part)]));
        let set = Object::name("builtins:setattr");
        let all = made("builtins:map", &(set, agent, &rows[0], &rows[1]));
        before
            .function::<Vec<()>>("builtins:list", [all])
            .await
            .map(drop)
    })
    .keeps(KEPT),
    flow!(viewer!("publish_control_if_changed"), |call| async {
        let turn = Live::argument(call, "turn");
        let owner = turn.part("_approval_owner").await?;
        let owner = Owner(&owner);
        let publish = turn.other("gateway.session_control_actions:publish_async");
        let named = json!({"only_if_changed": true});
        let work = publish.later_named("", (owner.part(0), owner.part(1)), named);
        let line = "session.control.update after a tool";
        // Nobody waits for it here: the event loop does the work.
        turn.later("_schedule", (work.await?, line)).await.map(drop)
    })
    .keeps(KEPT),
    flow!(
        viewer!("note_tool_start"),
        |call, call_id: Value, tool_name: Value| async {
            let turn = Live::argument(call, "turn");
            let key = or_nothing(&call_id);
            let starts = kept(&turn, STARTS).await?;
            starts.put("", &key, made(NOW, &NONE)).await?;
            if tool_name.is_null() {
                return Ok(());
            }
            let look = "agent.display:capture_local_edit_snapshot";
            let named = json!({"task_id": inside(&turn, "_ctx.session_id")});
            let args = (&tool_name, arguments(&turn).await?);
            let files = turn.other(look).make_named("", args, named).await;
            let files = match except(files)? {
                Ok(files) => files,
                Err(error) => {
                    let tool = str_of(&tool_name);
                    tracing::debug!("Edit snapshot capture failed for {tool}: {error}");
                    None
                }
            };
            if let Some(files) = files {
                kept(&turn, FILES).await?.put("", &key, files).await?;
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    flow!(
        viewer!("complete_fields"),
        |call, call_id: Value, tool_name: Value, is_error: Value| async {
            let turn = Live::argument(call, "turn");
            Box::pin(at_the_end(&turn, or_nothing(&call_id), tool_name, is_error)).await
        }
    )
    .keeps(KEPT),
    flow!(TODO, |call, tool_name: Value| async {
        let near = Live::name(call, "tools.todo_tool:is_todo_tool_name");
        if !is_true(&near.call("", [tool_name]).await?) {
            return Ok(None);
        }
        let result = near.given("result");
        let result = if result.is_one_of(&["builtins:str"]).await? {
            made("json:loads", &[result])
        } else {
            json!(result)
        };
        let read = "tui_gateway.tool_progress:_normalize_todo_state";
        state(&near, near.function(read, [result]).await).await
    })
    .keeps(KEPT),
    flow!(viewer!("prompt_timeout_s"), |call, kind: Value| async {
        let turn = Live::argument(call, "turn");
        let is_local = "gateway.run_turn_progress:local_viewer_turn";
        if !is_true(&turn.function(is_local, [&turn]).await?) {
            return Ok(None);
        }
        let limit = if is_word(&kind, "approval") {
            "approval.context:_get_approval_timeout"
        } else {
            "approval.clarify_gateway:get_clarify_timeout"
        };
        let limit = turn.function("builtins:int", [made(limit, &NONE)]);
        let limit: i64 = limit.await?;
        Ok(Some(limit).filter(|limit| *limit > 0))
    })
    .keeps(KEPT),
    flow!(viewer!("wire"), |call| wire(&Live::argument(call, "turn"))).keeps(KEPT),
    inner!(SAY, |call, text: Value, event: Value, key: String| async {
        // The person can switch the thoughts on and off in the middle of a turn.
        if event == "reasoning.delta" && !Live::name(call, SHOWS).call("", [given("turn")]).await? {
            return Ok(None);
        }
        let mut content = json!({});
        content[key] = or_nothing(&text).into();
        Live::argument(call, "publish")
            .make("", (event, content))
            .await
    })
    .keeps(&["publish", "turn"]),
    inner!(PRINT, |call| async {
        let named = Live::argument(call, "kwargs");
        let text = Object::name("builtins:str");
        let between = made(
            "builtins:str",
            &[run_in(&named, "get", vec!["sep".into(), " ".into()])],
        );
        let parts = made("builtins:map", &(text, given("args")));
        let content = json!({"text": made("builtins:str.join", &(between, parts))});
        let publish = Live::argument(call, "publish");
        publish.make("", ("agent.print", content)).await.map(drop)
    })
    .keeps(&["publish", "args", "kwargs"]),
];

/// Gives the agent of a turn the functions that show its work to the windows on this computer. The result has the
/// functions from before, for `restore`.
async fn wire<'a>(turn: &Live<'a>) -> Done<Live<'a>> {
    let agent = turn.given("agent");
    let names = Object::name(viewer!("_TURN_ATTRS"));
    let again = |value: Value| made("itertools:repeat", &[value]);
    let read = (
        Object::name("builtins:getattr"),
        again(json!(agent)),
        &names,
        again(Value::Null),
    );
    let rows = made("builtins:zip", &(&names, made("builtins:map", &read)));
    let previous = turn.other("builtins:dict").part_of("", [rows]).await?;
    let publish = turn.part("_publish_execution").await?;
    let say = async |event: &str, key: &str| {
        let known = json!({"publish": publish, "turn": turn, "event": event, "key": key});
        turn.callback(SAY, known, &["text"]).await
    };
    let print = turn.callback(PRINT, json!({"publish": publish}), &["*args", "**kwargs"]);
    let rows = [
        (
            "tool_gen_callback",
            json!(say("tool.generating", "name").await?),
        ),
        ("_print_fn", json!(print.await?)),
        // A line with a small face while the model thinks, and hearts. The model never sees them.
        (
            "thinking_callback",
            json!(say("thinking.delta", "text").await?),
        ),
        ("reaction_callback", json!(say("reaction", "kind").await?)),
    ];
    set_all(&agent, &rows).await?;
    if let Some(owner) = turn.child("_approval_owner").await? {
        let owner = Owner(&owner);
        let count = "gateway.session_usage:seed_compression_count";
        turn.made_by(count, (owner.chat().await?, &agent)).await?;
    }
    let shows: Value = turn.function(SHOWS, [turn]).await?;
    if is_true(&shows) || turn.function(viewer!("_config_default_launch"), ()).await? {
        // With this function, the agent asks the model for its thoughts.
        let think = say("reasoning.delta", "text").await?;
        agent.set("reasoning_callback", think).await?;
    }
    let window = turn.made_by("gateway.local_desktop_ui:wire", (turn, &agent));
    let window = window.await?;
    previous.put("", Object::name(WINDOW), window).await?;
    Ok(previous)
}

/// `(authority, chat, number of the work)`: who runs the turn.
struct Owner<'b, 'a>(&'b Live<'a>);

impl<'a> Owner<'_, 'a> {
    fn part(&self, place: usize) -> Value {
        made("operator:getitem", &(self.0, place))
    }

    /// The chat of the turn, if the gateway still has it in memory.
    async fn chat(&self) -> Done<Option<Live<'a>>> {
        let all = made("operator:attrgetter", &["sessions.get"]);
        let get = made("operator:call", &(all, self.part(0)));
        self.0.made_by("operator:call", (get, self.part(1))).await
    }
}

async fn takes_the_setting(policy: &Live<'_>) -> Done<bool> {
    let source = policy.known_field::<Value>("source").await?;
    Ok(source.is_some_and(|source| WITH_THE_SETTING.iter().any(|word| is_word(&source, word))))
}

/// `turn.__dict__.setdefault(name, {})`: a turn has these only when a terminal looks at it.
async fn kept<'a>(turn: &Live<'a>, name: &str) -> Done<Live<'a>> {
    turn.part_of("__dict__.setdefault", (name, json!({}))).await
}

/// The arguments of the tool. A model can send something else than a dictionary.
async fn arguments(turn: &Live<'_>) -> Done<Value> {
    match turn.given_or_none("args") {
        Some(args) if is_dict(&args).await? => Ok(json!(args)),
        _ => Ok(json!({})),
    }
}

/// Whether the turn, or an agent that helps it, started this agent.
async fn belongs(turn: &Live<'_>, payload: &Live<'_>, event_type: &Value) -> Done<bool> {
    let id: Value = payload.call("get", ["subagent_id"]).await?;
    if id.as_str().is_none_or(str::is_empty) {
        return Ok(false);
    }
    let all = turn
        .made_by("sys:modules.get", ["agent.subagents.registry"])
        .await?;
    let holder = match turn.child("_ctx").await? {
        Some(context) => context.child("agent_holder").await?,
        None => None,
    };
    let agent = match holder {
        Some(holder) if holder.is_one_of(&["builtins:list"]).await? && holder.is_true().await? => {
            holder.item(0).await?
        }
        _ => None,
    };
    let (Some(all), Some(agent)) = (all, agent) else {
        return Ok(false);
    };
    let parent: Value = payload.call("get", ["parent_id"]).await?;
    let look = async {
        let get = "_active_subagents.get";
        let mut row = all.make(get, [&id]).await?;
        if row.is_none() && is_word(event_type, "subagent.spawn_requested") && parent.is_string() {
            // An agent that waits for its start is not in the list yet. The one that asked for it must be there.
            row = all.make(get, [&parent]).await?;
        }
        let Some(row) = row else {
            return Ok(false);
        };
        let own = made("operator:call", &(inside(&row, "get"), "agent"));
        let is = all
            .call::<Value>("_is_descendant_of", (own, &agent))
            .await?;
        Ok(is_true(&is))
    };
    all.hold("_active_subagents_lock", look).await
}

/// An event of an agent that helps. It can work longer than the turn that started it.
async fn of_helper(turn: &Live<'_>, payload: &Live<'_>, event_type: Value) -> Done<()> {
    let publish = async || tell(turn, "_publish_execution", (&event_type, payload)).await;
    let Some(owner) = turn.child("_approval_owner").await? else {
        return publish().await;
    };
    let owner = Owner(&owner);
    let authority = must(owner.0.item(0).await?)?;
    let running = match authority.child("executing").await? {
        Some(running) if is_dict(&running).await? => running,
        _ => return publish().await,
    };
    let (chat, number): (Value, Value) = (owner.0.value(1).await?, owner.0.value(2).await?);
    let stream = match owner.chat().await? {
        Some(chat) => chat.child("event_stream").await?,
        None => None,
    };
    let lock = match &stream {
        Some(stream) => stream.child("lock").await?,
        None => None,
    };
    // The end of the turn takes this lock too, so it cannot come between the look and the event.
    let in_turn = async {
        let now: Value = running.call("get", [&chat]).await?;
        let is_now = now == number;
        if is_now {
            publish().await?;
        }
        Ok(is_now)
    };
    let is_done = match lock {
        Some(lock) => lock.hold("", in_turn).await?,
        None => in_turn.await?,
    };
    if is_done {
        return Ok(());
    }
    let Some(stream) = stream else {
        return Ok(());
    };
    let is_own = viewer!("_is_active_session_subagent");
    let is_own: Value = turn.function(is_own, (turn, payload, &event_type)).await?;
    if is_true(&is_own) {
        let named = json!({"event_type": event_type, "execution": {}});
        stream
            .call_named::<Value>("publish", (chat, payload), named)
            .await?;
    }
    Ok(())
}

/// What the agent says about its work: the agents that help, the thoughts, and the answers of several models.
async fn progress(turn: &Live<'_>, event_type: Value, name: Value, preview: Value) -> Done<()> {
    let Some(event) = event_type.as_str() else {
        return Ok(());
    };
    let kwargs = turn.given("kwargs");
    let publish = async |payload: Value| tell(turn, "_publish_execution", (event, payload)).await;
    if event.starts_with("subagent.") {
        if event == "subagent.text" {
            return Ok(());
        }
        let shows: Value = turn.function(SHOWS, [turn]).await?;
        let payload = turn.other("tui_gateway.tool_progress:_subagent_payload");
        let args = (event, name, preview, &kwargs);
        let named = json!({"show_reasoning": shows});
        let payload = payload.part_of_named("", args, named).await?;
        let send = viewer!("_publish_subagent");
        return turn
            .function::<Value>(send, (turn, event, payload))
            .await
            .map(drop);
    }
    if event == "tool.progress" {
        let payload = made(
            "tools.context:tool_progress_payload",
            &(name, preview, &kwargs),
        );
        return publish(payload).await;
    }
    let is_thought = event == "reasoning.available";
    let renamed: &[(&str, &str)] = match event {
        "reasoning.available" | "moa.aggregating" => &[],
        "moa.reference" => &[("moa_index", "index"), ("moa_count", "count")],
        "moa.progress" => &[
            ("moa_refs_done", "refs_done"),
            ("moa_refs_total", "refs_total"),
        ],
        "moa.phase" => &[
            ("moa_phase", "phase"),
            ("moa_refs_done", "refs_done"),
            ("moa_refs_total", "refs_total"),
        ],
        _ => return Ok(()),
    };
    let is_shown = is_true(&turn.function(SHOWS, [turn]).await?)
        || !is_thought && {
            // The first terminal program shows the answers of the other models always.
            let is_first = "gateway.session_cli_turn:classic_cli_turn";
            is_true(&turn.function(is_first, [turn]).await?)
        };
    if !is_shown {
        return Ok(());
    }
    let mut payload = Dictionary::default();
    let (name, preview) = (or_nothing(&name), or_nothing(&preview));
    match event {
        "reasoning.available" => payload.put("text", preview),
        "moa.reference" => {
            payload.put("label", name);
            payload.put("text", preview);
        }
        "moa.phase" if name.is_empty() => {}
        "moa.aggregating" | "moa.phase" => payload.put("aggregator", name),
        _ => payload.put("label", name),
    }
    for (key, new) in renamed {
        let value: Value = kwargs.call("get", [key]).await?;
        if !value.is_null() {
            payload.put(new, value);
        }
    }
    let has_all = match event {
        "moa.progress" => {
            payload.named("refs_done").is_some() && payload.named("refs_total").is_some()
        }
        "moa.phase" => payload.some("phase").is_some(),
        _ => true,
    };
    if has_all {
        publish(json!(payload)).await?;
    }
    Ok(())
}

/// How long the tool worked, what it changed in files, and the picture that it made.
async fn at_the_end(turn: &Live<'_>, key: String, tool: Value, failed: Value) -> Done<Dictionary> {
    let mut fields = Dictionary::default();
    let started = kept(turn, STARTS).await?;
    let started: Value = started.call("pop", (&key, Value::Null)).await?;
    let duration: Value = if started.is_null() {
        Value::Null
    } else {
        turn.function("operator:sub", (made(NOW, &NONE), started))
            .await?
    };
    fields.put("duration_s", duration);
    if tool.is_null() {
        return Ok(fields);
    }
    let files = kept(turn, FILES).await?;
    let files = files.make("pop", (&key, Value::Null)).await?;
    let (args, result) = (turn.given("args"), turn.given("result"));
    let lines = turn.other("builtins:list").part_of("", ()).await?;
    let show = turn.other("agent.display:render_edit_diff_with_delta");
    let named = json!({
        "function_args": arguments(turn).await?,
        "snapshot": files,
        "print_fn": inside(&lines, "append"),
    });
    let shown = show.call_named::<Value>("", (&tool, &result), named).await;
    let has_lines = match except(shown)? {
        Ok(_) => lines.is_true().await?,
        Err(error) => {
            let tool = str_of(&tool);
            tracing::debug!("Edit diff preview failed for {tool}: {error}");
            false
        }
    };
    let changes = if has_lines {
        turn.function("builtins:str.join", ("\n", &lines)).await?
    } else {
        Value::Null
    };
    fields.put("inline_diff", changes);
    let picture = turn.other("agent.terminal_image:tool_image_path");
    let named = json!({"is_error": failed});
    let picture: Value = picture
        .call_named("", (&tool, args, &result), named)
        .await?;
    fields.put("image_path", picture);
    let list = turn.function::<Option<Dictionary>>(TODO, (tool, result));
    fields.update(list.await?.unwrap_or_default());
    Ok(fields)
}

/// The list of what to do. A result that is no such list has none.
async fn state(near: &Live<'_>, read: Done<Option<Value>>) -> Done<Option<Value>> {
    let no_list = ["builtins:TypeError", "builtins:ValueError"];
    match read {
        Err(error) if is_a(near, &error, &no_list).await? => Ok(None),
        read => read,
    }
}
