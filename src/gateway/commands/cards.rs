//! The cards of a goal and of a loop, with their buttons. Each client that has the chat open shows them.

use serde_json::{Map, Value, json};

use super::{
    command::text,
    discard::storage,
    loose::to_text,
    step::{Step, is_a, read, refusal, wrong},
    typed::PROFILE,
};
use crate::gateway::{
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_control_actions:control", |call| {
        let client = Live::argument(&call, "connection");
        let pressed = press(&client, &call.get("params")?).await;
        pressed.map(|reply| json!(reply))
    })
    .in_step(),
    function!("gateway.session_control_actions:has_running_goal", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        is_running(&authority, &chat).await
    }),
    function!(PAUSE, |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        pause(&authority, &chat, call.get("interrupted_at")?).await
    }),
    function!(
        "gateway.session_control_actions:pause_interrupted_goal",
        |call| {
            let authority = Live::argument(&call, "authority");
            let chat = Live::argument(&call, "ref");
            let at = call.get("interrupted_at")?;
            let paused = settle(&authority, &chat, at).await;
            paused.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!("gateway.session_control_actions:publish", |call| {
        let which = Which {
            if_present: call.get("only_if_present")?,
            if_changed: call.get("only_if_changed")?,
        };
        let authority = Live::optional(&call, "authority");
        let shown = show(authority, &call.get("session_id")?, which, false).await;
        shown.map(|()| Value::Null)
    }),
    function!("gateway.session_control_actions:publish_async", |call| {
        let which = Which {
            if_present: call.get("only_if_present")?,
            if_changed: call.get("only_if_changed")?,
        };
        let authority = Live::optional(&call, "authority");
        let shown = show(authority, &call.get("session_id")?, which, true).await;
        shown.map(|()| Value::Null)
    })
    .in_step(),
    function!(READ, |call| {
        let authority = Live::argument(&call, "authority");
        let snapshot = snapshot(&authority, call.get("session_id")?, call.get("scoped")?);
        snapshot.await.map(|snapshot| json!(snapshot))
    }),
];

const PAUSE: &str = "gateway.session_control_actions:_pause_current_goal";
const READ: &str = "gateway.session_control_actions:_read_control_snapshot";

type Params = Map<String, Value>;

/// What a button does.
#[derive(Clone, Copy)]
enum Button {
    /// The same as this command of a person.
    Command(&'static str, &'static str),
    /// A change of the goal or of its smaller goals.
    Goal(Change),
    /// A change of a loop from before `/loop`.
    Heartbeat(&'static str),
}

#[derive(Clone, Copy)]
enum Change {
    Edit,
    Add,
    Remove,
    Clear,
}

fn button(action: &str) -> Option<Button> {
    Some(match action {
        "goal.pause" => Button::Command("goal", "pause"),
        "goal.resume" => Button::Command("goal", "resume"),
        "goal.clear" => Button::Command("goal", "clear"),
        "goal.unwait" => Button::Command("goal", "unwait"),
        "loop.pause" => Button::Command("loop", "pause"),
        "loop.resume" => Button::Command("loop", "resume"),
        "loop.stop" => Button::Command("loop", "stop"),
        "goal.edit" => Button::Goal(Change::Edit),
        "subgoal.add" => Button::Goal(Change::Add),
        "subgoal.remove" => Button::Goal(Change::Remove),
        "subgoal.clear" => Button::Goal(Change::Clear),
        "heartbeat.pause" => Button::Heartbeat("pause"),
        "heartbeat.resume" => Button::Heartbeat("resume"),
        "heartbeat.clear" => Button::Heartbeat("stop"),
        _ => return None,
    })
}

/// Whether the button has all that it needs.
fn is_good(button: Button, args: &Params) -> bool {
    let has_text = || {
        let text = args.get("text").and_then(Value::as_str);
        text.is_some_and(|text| !strip(text).is_empty())
    };
    if let Button::Goal(Change::Edit) = button {
        let title = args.get("expected_title");
        return args.len() == 2 && title.is_some_and(Value::is_string) && has_text();
    }
    let is_known = |name: &String| ["text", "index"].contains(&name.as_str());
    args.keys().all(is_known)
        && match button {
            Button::Goal(Change::Remove) => {
                let index = args.get("index").and_then(Value::as_i64);
                index.is_some_and(|index| index >= 1)
            }
            Button::Goal(Change::Add) => has_text(),
            _ => true,
        }
}

async fn press(client: &Live<'_>, params: &Params) -> Step<Params> {
    let chat = client.given("ref");
    let id: Value = chat.field("session_id").await?;
    let is_known = |name: &String| {
        let names = ["session_id", "profile", "action", "args"];
        names.contains(&name.as_str())
    };
    let action = params.get("action").and_then(Value::as_str).map(strip);
    let args = match params.get("args") {
        None | Some(Value::Null) => Some(Params::new()),
        Some(args) => args.as_object().cloned(),
    };
    let (Some(button), Some(args), true) = (
        action.and_then(button),
        args,
        is_true(&id) && params.keys().all(is_known),
    ) else {
        return Err(refusal("invalid_params"));
    };
    if !is_good(button, &args) {
        return Err(refusal("invalid_params"));
    }
    if !client
        .call("authority.sessions.__contains__", [&id])
        .await?
    {
        return Err(refusal("not_found"));
    }
    let mut scope = params.clone();
    scope.retain(|name, _| name == "session_id" || name == "profile");
    let show = "gateway.session_control_actions:publish";
    let done: Value = match button {
        Button::Command(name, arg) => {
            // It shows the cards again by itself.
            let mut command = scope.clone();
            command.insert("name".to_owned(), name.into());
            command.insert("arg".to_owned(), arg.into());
            let run = client.other("gateway.session_commands:execute_command");
            let named = json!({"dispatch": true});
            run.call_named("", (client, &chat, command), named).await?
        }
        Button::Goal(change) => {
            let done = Pressed::new(client, &chat, &id, &scope).await?;
            let done = done.in_profile(change_goal(&done, change, &args)).await?;
            let authority = client.part("authority").await?;
            client.function::<Value>(show, (authority, &id)).await?;
            done
        }
        Button::Heartbeat(word) => {
            let done = Pressed::new(client, &chat, &id, &scope).await?;
            let done = done.in_profile(change_heartbeat(&done, word)).await?;
            let authority = client.part("authority").await?;
            client.function::<Value>(show, (authority, &id)).await?;
            done
        }
    };
    let read = client.other("gateway.session_ancillary:read");
    let kind = json!({"kind": "control"});
    let reply = read.call_named("", (client, chat, scope), kind);
    let mut reply: Params = reply.await?;
    let get = |name: &str| done.get(name).cloned().unwrap_or_default();
    let parts = ["type", "output", "notice", "message", "display"];
    let parts = parts.map(|name| (name.to_owned(), get(name)));
    reply.insert("dispatch".to_owned(), Params::from_iter(parts).into());
    let resume = get("goal_resume");
    if is_true(&resume) {
        reply.insert("goal_resume".to_owned(), resume);
    }
    Ok(reply)
}

/// A button that a client may press.
struct Pressed<'a> {
    runner: Live<'a>,
    /// Where the chat is.
    source: Option<Live<'a>>,
    profile: Value,
}

impl<'a> Pressed<'a> {
    /// The same checks as for a command that a person types.
    async fn new(client: &Live<'a>, chat: &Live<'a>, id: &Value, scope: &Params) -> Step<Self> {
        let check = "gateway.session_busy_controls:authorize";
        let args = (client, chat, scope, "session:control");
        client.function::<Value>(check, args).await?;
        let authority = client.part("authority").await?;
        let live = authority.part_of("sessions.__getitem__", [id]).await?;
        let source = live.child("source").await?;
        let runner = authority.part("runner").await?;
        let check = "gateway.session_local:authorize_local_source";
        let may: Value = client.function(check, (&runner, &source)).await?;
        if may != true {
            return Err(refusal("permission_denied"));
        }
        let check = "_require_admission_open";
        authority.call::<Value>(check, ()).await?;
        Ok(Self {
            runner,
            source,
            profile: authority.field("profile_id").await?,
        })
    }

    async fn in_profile(&self, work: impl Future<Output = Step<Value>>) -> Step<Value> {
        let home = self.runner.other("pathlib:Path");
        let home = home.part_of("", [&self.profile]).await?;
        let scope = self.runner.other(PROFILE);
        scope.within("", [home], work).await
    }

    /// The part of Hermes that has the goal or the loop of the chat, and the entry of the chat. `command` tells which.
    async fn manager(
        &self,
        find: &str,
        command: &str,
    ) -> Step<(Option<Live<'a>>, Option<Live<'a>>)> {
        let event = self.runner.other("gateway.platforms.base:MessageEvent");
        let named = json!({"text": command, "source": self.source});
        let event = event.part_of_named("", (), named).await?;
        let found = self.runner.part_of(find, [event]).await?;
        Ok((found.item(0).await?, found.item(1).await?))
    }
}

/// A loop from before `/loop` has only these buttons, and no command.
async fn change_heartbeat(on: &Pressed<'_>, word: &str) -> Step<Value> {
    let find = "_get_heartbeat_manager_for_event";
    let (manager, entry) = on.manager(find, "/loop").await?;
    let manager = match manager {
        Some(manager) if is_true(&manager.call("has_heartbeat", ()).await?) => manager,
        _ => return Ok(json!({"type": "exec", "output": "No active loop."})),
    };
    let runner = &on.runner;
    let change = "hermes_cli.loops:heartbeat_control_output";
    let output: Value = runner.function(change, (manager, word)).await?;
    let source = &on.source;
    let key: Value = runner.call("_session_key_for_source", [source]).await?;
    if word == "resume" {
        let id: Value = match entry {
            Some(entry) => entry.field("session_id").await?,
            None => Value::Null,
        };
        let watch = "_register_heartbeat_watch";
        runner.call::<Value>(watch, (key, source, id)).await?;
    } else if word == "stop" {
        let forget = "_unregister_heartbeat_watch";
        runner.call::<Value>(forget, [key]).await?;
    }
    Ok(json!({"type": "exec", "output": output}))
}

/// The card shows a refusal when the goal or the smaller goal is gone.
async fn change_goal(on: &Pressed<'_>, change: Change, args: &Params) -> Step<Value> {
    let any = &on.runner;
    let (manager, _) = on.manager("_get_goal_manager_for_event", "/goal").await?;
    let Some(goal) = manager else {
        let why = text(any, "gateway.goal.unavailable", json!({})).await?;
        return Err(refusal("command_unavailable").with("detail", why));
    };
    if !is_true(&goal.call("has_goal", ()).await?) {
        let why = text(any, "gateway.subgoal.no_goal", json!({})).await?;
        return Err(refusal("goal_not_active").with("detail", why));
    }
    let output = match changed(&goal, change, args).await {
        Ok(Some(output)) => output,
        Ok(None) => return Ok(json!({"type": "exec"})),
        Err(error) if is_a(any, &error, &["builtins:IndexError"]).await? => {
            return Err(wrong("index").with("detail", error.text()).because(&error));
        }
        Err(error)
            if is_a(
                any,
                &error,
                &["builtins:RuntimeError", "builtins:ValueError"],
            )
            .await? =>
        {
            let why = error.text();
            return Err(refusal("invalid_params")
                .with("detail", why)
                .because(&error));
        }
        Err(error) => return Err(error),
    };
    Ok(json!({"type": "exec", "output": output}))
}

async fn changed(goal: &Live<'_>, change: Change, args: &Params) -> Step<Option<String>> {
    let (key, values) = match change {
        Change::Edit => {
            let edit = goal.call_named::<Value>("edit", (), args.clone().into());
            edit.await?;
            return Ok(None);
        }
        Change::Add => {
            let words = args.get("text").and_then(Value::as_str);
            let words = [strip(words.unwrap_or_default())];
            let added: Value = goal.call("add_subgoal", words).await?;
            let count = goal.part("state.subgoals").await?.length().await?;
            ("added", json!({"index": count, "text": added}))
        }
        Change::Remove => {
            let index = args.get("index");
            let removed: Value = goal.call("remove_subgoal", [index]).await?;
            ("removed", json!({"index": index, "text": removed}))
        }
        Change::Clear => {
            let count: i64 = goal.call("clear_subgoals", ()).await?;
            let key = match count {
                0 => "none_to_clear",
                1 => "cleared_one",
                _ => "cleared_other",
            };
            let values = if count == 0 {
                json!({})
            } else {
                json!({"count": count})
            };
            (key, values)
        }
    };
    let key = format!("gateway.subgoal.{key}");
    text(goal, &key, values).await.map(Some)
}

// ---- The goal in the database ----

/// The errors of a goal that cannot be read.
const OF_GOAL: [&str; 3] = [
    "persistence.core.errors:PersistenceError",
    "builtins:KeyError",
    "builtins:ValueError",
];

async fn is_of_goal(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    is_a(any, error, &OF_GOAL).await
}

/// The place of the goal of this chat, and the goal with its text there.
type Goal<'a> = (String, Option<(String, Live<'a>)>);

async fn goal<'a>(authority: &Live<'a>, chat: &Live<'a>) -> Step<Goal<'a>> {
    let store = storage(authority).await?;
    let id = "gateway.session_ancillary:physical_target";
    let id: Value = authority.function(id, (authority, chat)).await?;
    let tip: Value = store.call("lineage.tip", [id]).await?;
    let key = format!("goal:{}", to_text(&tip));
    let raw: Option<String> = store.call("state_meta.get", [&key]).await?;
    let Some(raw) = raw.filter(|raw| !raw.is_empty()) else {
        return Ok((key, None));
    };
    let make = authority.other("hermes_cli.goals:GoalState.from_json");
    let state = make.part_of("", [&raw]).await?;
    Ok((key, Some((raw, state))))
}

async fn is_running(authority: &Live<'_>, chat: &Live<'_>) -> Step<bool> {
    let status = async {
        let (_, goal) = goal(authority, chat).await?;
        match goal {
            Some((_, state)) => state.field("status").await,
            None => Ok(Value::Null),
        }
    };
    match status.await {
        // The person's words must reach the agent also when the database is away.
        Err(error) if is_of_goal(authority, &error).await? => Ok(false),
        status => status.map(|status| status == "active"),
    }
}

/// Stops the goal that ran at this time. Another part can change the goal in between, so there are three tries.
async fn pause(authority: &Live<'_>, chat: &Live<'_>, at: f64) -> Step<Value> {
    for _ in 0..3 {
        let (key, goal) = goal(authority, chat).await?;
        let Some((raw, state)) = goal else {
            return Ok(Value::Null);
        };
        let names = ["status", "created_at", "resumed_at"];
        let Tuple {
            items: (status, made, resumed),
        }: Tuple<(Value, f64, f64)> = read(&state, &names).await?;
        if status != "active" || made.max(resumed) > at {
            return Ok(Value::Null);
        }
        state.set("status", "paused").await?;
        let why = "Interrupted by user. Use /goal resume to continue.";
        state.set("paused_reason", why).await?;
        state.call::<Value>("clear_wait", ()).await?;
        let new: String = state.call("to_json", ()).await?;
        let store = storage(authority).await?;
        let is_written = store.call("state_meta.replace", (key, raw, new));
        if is_true(&is_written.await?) {
            let key = "gateway.run_goals:goal_round_key";
            return authority.function(key, [state]).await;
        }
    }
    Err(refusal("storage_unavailable"))
}

/// A person stopped the agent, so its goal stops too. An error here never sends the person's words a second time.
async fn settle(authority: &Live<'_>, chat: &Live<'_>, at: Value) -> Step<()> {
    let id: Value = chat.field("session_id").await?;
    let Some(live) = authority.make("sessions.get", [&id]).await? else {
        return Ok(());
    };
    let stop = async {
        let to_thread = "asyncio:to_thread";
        let pause = (authority.other(PAUSE), authority, chat, at);
        let stopped: Value = authority.function(to_thread, pause).await?;
        if !is_true(&stopped) {
            return Ok(());
        }
        let show = "gateway.session_control_actions:publish_async";
        authority.function::<Value>(show, (authority, &id)).await?;
        // A next step of the goal can wait already.
        let store = storage(authority).await?;
        let find = store.part("admissions.list").await?;
        let in_thread = authority.other(to_thread);
        let named = json!({"session_id": id});
        let rows = in_thread.make_named("", [find], named).await?;
        let route: Value = live.field("route").await?;
        let waiting = "gateway.session_automation:queued_goal_wakes";
        let waiting = authority.made_by(waiting, (rows, route, stopped)).await?;
        let waiting = authority
            .other("builtins:list")
            .part_of("", [waiting])
            .await?;
        for index in 0..waiting.length().await? {
            let row = waiting.item(index).await?;
            let withdraw = "gateway.session_automation:withdraw_queued";
            authority
                .function::<Value>(withdraw, (authority, row))
                .await?;
        }
        Ok(())
    };
    let Err(error) = stop.await else {
        return Ok(());
    };
    let others = ["builtins:RuntimeError", "builtins:OSError"];
    if !is_of_goal(authority, &error).await? && !is_a(authority, &error, &others).await? {
        return Err(error);
    }
    tracing::warn!(
        "Unable to settle goal after user interruption for {}: {}",
        to_text(&id),
        error.text()
    );
    Ok(())
}

// ---- Showing the cards ----

/// When a client gets the cards.
struct Which {
    /// Only when the chat has a goal or a loop.
    if_present: bool,
    /// Only when something is other than the last time.
    if_changed: bool,
}

async fn snapshot<'a>(authority: &Live<'a>, id: Value, is_scoped: bool) -> Step<Option<Live<'a>>> {
    let profile: Value = authority.field("profile_id").await?;
    let make = authority.other("gateway.session_contract:SessionRef");
    let chat = make.part_of("", (profile, id)).await?;
    let read = authority.other("gateway.session_ancillary:control_snapshot");
    let read = read.make("", (authority, chat));
    if !is_scoped {
        return read.await;
    }
    // Another thread does not know the profile.
    let scope = authority.other("gateway.session_authorities:owner_scope");
    scope.within("", [authority], read).await
}

/// Sends the cards to each client that has the chat open.
async fn show(authority: Option<Live<'_>>, id: &Value, which: Which, in_thread: bool) -> Step<()> {
    let Some(authority) = authority else {
        return Ok(());
    };
    let Some(live) = authority.make("sessions.get", [id]).await? else {
        return Ok(());
    };
    // With a number for each call, an older answer that comes late does not replace a newer one.
    let number: i64 = live.field("control_seq").await?;
    let number = number + 1;
    live.set("control_seq", number).await?;
    let read = authority.other(READ);
    let snapshot = if in_thread {
        let to_thread = authority.other("asyncio:to_thread");
        let scoped = json!({"scoped": true});
        to_thread
            .part_of_named("", (read, &authority, id), scoped)
            .await
    } else {
        read.part_of("", (&authority, id)).await
    };
    let snapshot = match snapshot {
        Err(error) if super::step::reason(&error).is_some() => {
            // The change itself is written, and the next time shows it.
            let (id, error) = (to_text(id), error.text());
            tracing::debug!("session.control.update skipped for {id}: {error}");
            return Ok(());
        }
        snapshot => snapshot?,
    };
    if in_thread {
        // The chat can be closed or opened again by now.
        let now = authority.make("sessions.get", [id]).await?;
        let is_same = match now {
            Some(now) => now.same(&live).await?,
            None => false,
        };
        if !is_same {
            return Ok(());
        }
    }
    let revision: Value = snapshot.call("__getitem__", ["revision"]).await?;
    let names = ["control_published_seq", "control_revision"];
    let Tuple {
        items: (shown, known),
    }: Tuple<(i64, Value)> = super::step::read(&live, &names).await?;
    if shown > number
        || which.if_present && !is_true(&revision)
        || which.if_changed && revision == known
    {
        return Ok(());
    }
    live.set("control_published_seq", number).await?;
    live.set("control_revision", revision).await?;
    let kind = json!({"event_type": "session.control.update"});
    let args = (id, json!({"control": snapshot}));
    let shown = live.call_named::<Value>("event_stream.publish", args, kind);
    shown.await.map(|_| ())
}
