//! The plugins that want to know about each command. They hear of a command before it runs.
//!
//! A plugin can hang. So each chat has its own row of deliveries, and each delivery has its own thread.

use serde_json::{Value, json};

use super::super::step::{Step, except, is_a};
use crate::gateway::rules::{Rule, live::Live, values::Tuple};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_commands:_on_own_thread", |call| {
        on_own_thread(&Live::argument(&call, "fn")).await
    })
    .in_step(),
    function!(RUN, |call| { run(&Live::argument(&call, "fn")).await }),
    function!(THREAD_SETTLE, |call| {
        let done = Live::argument(&call, "done");
        settle_thread(&done).await
    }),
    function!("gateway.session_commands:_pre_command", |call| {
        let command = Observed {
            authority: Live::argument(&call, "authority"),
            chat: Live::argument(&call, "ref"),
            canonical: call.get("canonical")?,
            alias: call.get("alias")?,
            arg: call.get("arg")?,
        };
        command.queue().await.map(|task| json!(task))
    }),
    function!("gateway.session_commands:_pre_command_before", |call| {
        let command = Observed {
            authority: Live::argument(&call, "authority"),
            chat: Live::argument(&call, "ref"),
            canonical: call.get("canonical")?,
            alias: call.get("alias")?,
            arg: call.get("arg")?,
        };
        command.wait().await.map(|()| Value::Null)
    })
    .in_step(),
    function!(FIRE, |call| {
        fire(&Live::argument(&call, "live"), call.get("home")?).await
    }),
    function!(DELIVER, |call| {
        let fire = Live::argument(&call, "fire");
        deliver(&fire, Live::optional(&call, "previous")).await
    })
    .in_step(),
    function!(SETTLE, |call| {
        let done = Live::argument(&call, "done");
        settle(&done, call.get("key")?).await
    }),
];

const RUN: &str = "gateway.session_commands:_on_own_thread.<locals>.run";
const THREAD_SETTLE: &str = "gateway.session_commands:_on_own_thread.<locals>.settle";
const FIRE: &str = "gateway.session_commands:_pre_command.<locals>.fire";
const DELIVER: &str = "gateway.session_commands:_pre_command.<locals>.deliver";
const SETTLE: &str = "gateway.session_commands:_pre_command.<locals>.settle";
/// The last delivery of each chat, and how many wait: `(profile, chat) -> (task, number)`.
const TAILS: &str = "gateway.session_commands:_PRE_COMMAND_TAILS";
/// A chat with more deliveries loses the new ones.
const MOST: u64 = 32;

/// Runs the function in a thread that nobody else uses, and waits for it.
async fn on_own_thread(function: &Live<'_>) -> Step<Value> {
    let events = function.other("asyncio:get_running_loop");
    let events = events.part_of("", ()).await?;
    let make = events.later("create_future", ()).await?;
    let done = json!({"done": make});
    let settle = function.callback(THREAD_SETTLE, done, &[]).await?;
    let known = json!({"fn": function, "loop": events, "settle": settle});
    let run = function.callback(RUN, known, &[]).await?;
    let spawn = function.other("agent.memory_provider:spawn_context_thread");
    let started = async {
        let named = json!({"name": "hermes-pre-command"});
        let thread = spawn.part_of_named("", [run], named).await?;
        thread.call::<Value>("start", ()).await
    };
    if let Err(error) = started.await {
        if !is_a(function, &error, &["builtins:RuntimeError"]).await? {
            return Err(error);
        }
        tracing::warn!("pre_command delivery skipped: {}", error.text());
        return Ok(Value::Null);
    }
    match make {
        Some(done) => done.field("").await,
        None => Ok(Value::Null),
    }
}

async fn run(function: &Live<'_>) -> Step<Value> {
    let done = except(function.call::<Value>("", ()).await);
    if let Ok(Err(error)) = &done {
        tracing::error!("pre_command delivery failed: {}", error.text());
    }
    let events = function.given("loop");
    let told = events.call::<Value>("call_soon_threadsafe", [function.given("settle")]);
    if let Err(error) = told.await
        // The gateway stops, and nobody waits any more.
        && !is_a(function, &error, &["builtins:RuntimeError"]).await?
    {
        return Err(error);
    }
    done.map(|_| Value::Null)
}

async fn settle_thread(done: &Live<'_>) -> Step<Value> {
    // The delivery can be cancelled before.
    if done.call("done", ()).await? {
        return Ok(Value::Null);
    }
    done.call("set_result", [Value::Null]).await
}

/// A command that the plugins hear of.
pub(super) struct Observed<'a> {
    pub(super) authority: Live<'a>,
    pub(super) chat: Live<'a>,
    pub(super) canonical: String,
    /// The name that the person typed.
    pub(super) alias: String,
    pub(super) arg: String,
}

impl<'a> Observed<'a> {
    /// Puts the delivery at the end of the row of its chat. Nobody hears of `/stop` and of an answer to a question while
    /// the agent works.
    pub(super) async fn queue(&self) -> Step<Option<Live<'a>>> {
        let authority = &self.authority;
        let id: Value = self.chat.field("session_id").await?;
        let live = authority.part("sessions").await?;
        let live = live.part_of("__getitem__", [&id]).await?;
        if ["stop", "approve", "deny"].contains(&self.canonical.as_str()) {
            let handle = authority.part_of("_handle", [&self.chat]).await?;
            if handle.field::<Value>("execution_state").await? != "idle" {
                return Ok(None);
            }
        }
        let is_local = "gateway.session_local:authorize_local_source";
        let is_local = authority.other(is_local);
        let args = (authority.part("runner").await?, live.part("source").await?);
        if is_local.call::<Value>("", args).await? != true {
            return Ok(None);
        }
        let home: Value = authority.field("profile_id").await?;
        let items = (&home, &id);
        let key = json!(Tuple { items });
        let tails = authority.other(TAILS);
        let (mut previous, mut waiting) = (None, 0);
        if let Some(tail) = tails.make("get", [&key]).await? {
            let task = tail.later("__getitem__", [0]).await?;
            if let Some(task) = task {
                let of_task = task.part_of("get_loop", ()).await?;
                let now = authority.other("asyncio:get_running_loop");
                // After a restart in the same program, the task of the old loop never ends.
                if of_task.same(&now.part_of("", ()).await?).await? {
                    (previous, waiting) = (Some(task), tail.value(1).await?);
                }
            }
        }
        if waiting >= MOST {
            tracing::warn!(
                "pre_command for /{} dropped: {waiting} deliveries already queued for this session",
                self.canonical
            );
            return Ok(None);
        }
        let known = json!({
            "live": live, "home": home, "id": id, "command": self.canonical, "alias": self.alias,
            "arg": self.arg,
        });
        let fire = authority.callback(FIRE, known, &[]).await?;
        let known = json!({"previous": previous, "fire": fire});
        let deliver = authority.callback(DELIVER, known, &[]).await?;
        let work = match deliver {
            Some(deliver) => deliver.later("", ()).await?,
            None => None,
        };
        let start = authority.other("asyncio:ensure_future");
        let Some(task) = start.later("", [work]).await? else {
            return Ok(None);
        };
        let items = (&task, waiting + 1);
        let tail = (&key, Tuple { items });
        tails.call::<Value>("__setitem__", tail).await?;
        let known = json!({"key": key});
        let settle = authority.callback(SETTLE, known, &["done"]).await?;
        let when_done = task.call::<Value>("add_done_callback", [settle]);
        when_done.await?;
        Ok(Some(task))
    }

    /// Waits until the plugins heard of the command.
    pub(super) async fn wait(&self) -> Step<()> {
        if let Some(task) = self.queue().await? {
            let wait = "asyncio:wait";
            self.authority.made_by(wait, [[task]]).await?;
        }
        Ok(())
    }
}

/// Tells the plugins. A message that a plugin adds without a name of a chat goes to the chat of the command.
async fn fire(live: &Live<'_>, home: Value) -> Step<Value> {
    let home = live.made_by("pathlib:Path", [home]).await?;
    let tell = live.other("hermes_cli.plugins:fire_pre_command_hook");
    let named = json!({
        "surface": "cli", "command": live.given("command"), "alias_used": live.given("alias"),
        "args_raw": live.given("arg"), "session_key": live.given("id"), "platform": "cli",
    });
    let route: Value = live.field("route").await?;
    let tell = tell.call_named("", (), named);
    let of_chat = live.other("gateway.session_context:scoped_session_key");
    let tell = of_chat.within("", [route], tell);
    let of_profile = live.other("gateway.run:_profile_runtime_scope");
    of_profile.within("", [home], tell).await
}

async fn deliver(fire: &Live<'_>, previous: Option<Live<'_>>) -> Step<Value> {
    if let Some(previous) = previous {
        fire.made_by("asyncio:wait", [[previous]]).await?;
    }
    let run = "gateway.session_commands:_on_own_thread";
    fire.function(run, [fire]).await
}

/// Takes a delivery that ended out of the row.
async fn settle(done: &Live<'_>, key: Value) -> Step<Value> {
    let tails = done.other(TAILS);
    let Some(tail) = tails.make("get", [&key]).await? else {
        return Ok(Value::Null);
    };
    let last = tail.later("__getitem__", [0]).await?;
    if let Some(last) = &last
        && last.same(done).await?
    {
        return tails.call("pop", [key]).await.map(|_: Value| Value::Null);
    }
    let waiting: u64 = tail.value(1).await?;
    if waiting > 0 {
        let items = (last, waiting - 1);
        let tail = (key, Tuple { items });
        tails.call::<Value>("__setitem__", tail).await?;
    }
    Ok(Value::Null)
}
