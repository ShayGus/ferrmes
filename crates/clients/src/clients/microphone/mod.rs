//! The microphone and the loudspeaker of this computer: a person can speak to the agent from a terminal or the Desktop
//! app. There is one microphone, so the state belongs to the whole program and not to a chat. It is in the names of the
//! older terminal server, because all requests of a terminal see them. The engines that hear and speak are the ones of
//! Hermes.

mod listener;
mod record;
mod start;
mod talk;
mod wake;

use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    commands::step::{Step, new},
    python::strip,
    rules::{Call, HermesError, Rule, live::Live, macros::inner, values::Tuple},
    turn::tools::quiet,
};

pub(super) const RULES: [&[Rule]; 5] = [
    listener::RULES,
    record::RULES,
    talk::RULES,
    wake::RULES,
    OF_THE_FILES,
];

const OF_THE_FILES: &[Rule] = &[
    inner!("tui_gateway.methods_voice:register", |call| async {
        // The functions for the requests have no name of their own.
        let skip = Tuple { items: ("_",) };
        publish(call, "tui_gateway.methods_voice", json!({"skip": skip})).await
    }),
    inner!(
        "tui_gateway.methods_voice_listener:register",
        |call| async { publish(call, "tui_gateway.methods_voice_listener", json!({})).await }
    ),
];

/// Gives all names of a file to the older terminal server.
async fn publish(call: &Call, file: &str, named: Value) -> Step<()> {
    let server = Live::argument(call, "server");
    let names = server.other(&format!("{file}:register.__globals__"));
    let bind = server.other(&format!("{file}:bind_module"));
    bind.call_named("", (names, &server), named).await
}

const BEFORE: &str = "tui_gateway.server";
/// The lock for the chat that gets the words.
const VOICE_LOCK: &str = "_voice_sid_lock";
/// The lock for the reply that the loudspeaker reads now.
const SPEAKER_LOCK: &str = "_tts_stream_lock";
/// The lock for the owner of the microphone during an answer.
const LISTENER_LOCK: &str = "_fd_listener_lock";
const WAKE_LOCK: &str = "_wake_lock";
const STOP_RECORDING: &str = "hermes_cli.voice:stop_continuous";

/// The older terminal server, with the names that these functions share. A test of Hermes can replace each of them.
struct Server<'a>(Live<'a>);

impl<'a> Server<'a> {
    fn of(call: &'a Call) -> Self {
        Self(Live::name(call, &format!("{BEFORE}:__dict__")))
    }

    fn name(&self, name: &str) -> Live<'a> {
        self.0.other(&format!("{BEFORE}:{name}"))
    }

    /// An object in a name that can be `None`.
    async fn state(&self, name: &str) -> Step<Option<Live<'a>>> {
        self.0.make("__getitem__", [name]).await
    }

    async fn text(&self, name: &str) -> Step<String> {
        self.0.call("__getitem__", [name]).await
    }

    /// Whether a name is `True`.
    async fn is_on(&self, name: &str) -> Step<bool> {
        self.0.call("__getitem__", [name]).await
    }

    async fn number(&self, name: &str) -> Step<i64> {
        self.0.call("__getitem__", [name]).await
    }

    /// Gives names a new value, in one step.
    async fn set(&self, names: Value) -> Step<()> {
        self.0.call("update", [names]).await
    }

    /// Calls a function of the server for what it does.
    async fn tell(&self, function: &str, args: impl Serialize) -> Step<()> {
        self.name(function).call("", args).await
    }

    /// The same with arguments that have a name.
    async fn tell_named(&self, function: &str, args: impl Serialize, named: Value) -> Step<()> {
        self.name(function).call_named("", args, named).await
    }

    async fn is(&self, function: &str) -> Step<bool> {
        self.name(function).part_of("", ()).await?.is_true().await
    }

    /// A line in the log of the server. The text can have `%s` for the other arguments.
    async fn log(&self, level: &str, line: impl Serialize) -> Step<()> {
        self.name("logger").call(level, line).await
    }

    /// `os.environ.get(name, "").strip() == "1"`.
    async fn is_switch_on(&self, name: &str) -> Step<bool> {
        let value: String = self.0.function("os:environ.get", (name, "")).await?;
        Ok(strip(&value) == "1")
    }

    async fn switch(&self, name: &str, is_on: bool) -> Step<()> {
        let value = if is_on { "1" } else { "0" };
        self.0.other("os:environ").put("", name, value).await
    }

    /// Runs a function of Rust in a thread of its own that has the settings and the keys of this turn.
    async fn start(&self, name: &str, work: impl Serialize, args: Value) -> Step<()> {
        let named = json!({"name": name, "args": args});
        let spawn = self.0.other("agent.memory_provider:spawn_context_thread");
        let thread = spawn.part_of_named("", [work], named).await?;
        thread.call("start", ()).await
    }

    /// Stops the recording. It is no problem when that does not work.
    async fn stop_recording(&self) -> Step<()> {
        let stop = async { imported(&self.0, STOP_RECORDING).await?.call("", ()).await };
        quiet::<()>(stop.await).map(drop)
    }

    /// Stops the loudspeaker for a change of the mode, not for a person who speaks.
    async fn stop_speaking(&self) -> Step<()> {
        self.tell_named("_tts_stream_stop", (), json!({"user_barge": false}))
            .await
    }
}

/// `from module import name`. An engine that is not installed has no such module or no such name.
async fn imported<'a>(any: &Live<'a>, path: &str) -> Step<Live<'a>> {
    let (module, name) = path.split_once(':').unwrap_or((path, ""));
    let import = any.other("importlib:import_module");
    let found = import.part_of("", [module]).await?.child(name).await?;
    found.ok_or_else(|| {
        let text = format!("cannot import name '{name}' from '{module}'");
        HermesError::new("builtins:ImportError", text)
    })
}

/// `{**dictionary, key: value}`, as a dictionary in Python.
fn dictionary_with(dictionary: impl Serialize, more: &Value) -> Value {
    new("builtins:dict", [dictionary], more)
}

/// `str(error) or type(error).__name__`.
fn words_of(error: &HermesError) -> String {
    let text = error.text();
    if text.is_empty() {
        error.class_name().to_owned()
    } else {
        text
    }
}
