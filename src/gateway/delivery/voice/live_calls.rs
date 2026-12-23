//! The live calls of one bot with a voice model, one for each server of Discord.
//!
//! With more people in the channel, the model gives work to Hermes only if somebody said the name of Hermes. The words of
//! a person arrive later than the work, so the work waits a short time for them. The model calls some of these functions
//! from its own thread.

use serde_json::{Map, Value, json};

use crate::gateway::{
    delivery::{
        Result, caught,
        objects::{said, shown},
        python_text::{len, strip},
        values::is_true,
    },
    rules::{Rule, live::Live, values::Tuple},
};

const TRANSCRIPT: &str = "gateway.voice_realtime.calls:GrokVoiceCalls.start.<locals>.<lambda>";
const TIMEOUT: &str =
    "gateway.voice_realtime.calls:GrokVoiceCalls._gate_function_call.<locals>._timeout";
/// So long the words of a person decide about the work that they caused, in seconds.
const VALID: &str = "gateway.voice_realtime.calls:WAKE_DECISION_TTL_S";
/// So long work waits for these words, in seconds.
const WAIT: &str = "gateway.voice_realtime.calls:WAKE_DECISION_WAIT_S";

/// Work that waits: the name of the tool, the number of the call, its arguments, and the person.
type Held = Tuple<(Value, Value, Value, Value)>;
/// A server and the words of a person there.
type Words = Tuple<(Value, Value)>;
/// Whether these words had the name of Hermes, and when they came.
type Decision = Tuple<(Value, f64)>;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.voice_realtime.calls:voice_channel_config",
        &[],
        |call| async {
            let own = Live::argument(call, "voice_cfg");
            let read = own.other("gateway.voice_realtime.calls:load_surface_config");
            let settings = read.part_of("", [own]).await?;
            if !settings.is_on("discord").await? {
                return Ok(None);
            }
            // The bot does not hear itself there, and Discord ends a quiet call by its own rule.
            let about = json!({ "full_duplex": true, "idle_pause_seconds": 0.0 });
            settings
                .other("dataclasses:replace")
                .make_named("", [&settings], about)
                .await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls.__init__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.set("transport", this.given("transport")).await?;
            this.set("_on_function_call", this.given("on_function_call"))
                .await?;
            for name in [
                "_sessions",
                "_utterance",
                "_utterance_speaker",
                "_dispatch_speaker",
                "_wake_decisions",
                "_pending_asks",
            ] {
                this.set(name, json!({})).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls.load_config",
        &[],
        |call| async {
            let read = Live::name(call, "gateway.voice_realtime.calls:load_config_readonly");
            let own = match read.make("", ()).await? {
                Some(all) => all.make("get", ["voice"]).await?,
                None => None,
            };
            let settings = read.other("gateway.voice_realtime.calls:voice_channel_config");
            settings.make("", [own]).await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls.session",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let session = this.make("_sessions.get", [this.given("guild_id")]).await?;
            match session {
                Some(session) if session.is_on("alive").await? => Ok(Some(session)),
                _ => Ok(None),
            }
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls.has_session",
        &[],
        |call, guild_id: Value| async {
            let this = Live::argument(call, "self");
            this.call::<bool>("_sessions.__contains__", [guild_id])
                .await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls.start",
        &[],
        |call, guild_id: Value| async {
            let calls = Calls {
                this: Live::argument(call, "self"),
                server: guild_id,
            };
            if caught(calls.start().await)?.is_ok() {
                return Ok(true);
            }
            let server = shown(&calls.server);
            tracing::warn!("Grok Voice failed to start (guild={server})");
            calls.this.run("stop", [&calls.server]).await?;
            Ok(false)
        }
    ),
    inner!(TRANSCRIPT, &[], |call| async {
        let this = Live::argument(call, "self");
        let words = ["guild_id", "text", "utterance"].map(|name| this.given(name));
        let work = this.later("_on_transcript", words).await?;
        let start = this.other("asyncio:run_coroutine_threadsafe");
        start.make("", (work, this.given("loop"))).await
    }),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls.stop",
        &[],
        |call, guild_id: Value| async {
            let calls = Calls {
                this: Live::argument(call, "self"),
                server: guild_id,
            };
            calls.stop().await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls.speaker_id",
        &[],
        |call, guild_id: Value| async {
            let this = Live::argument(call, "self");
            let mut person = Value::from(0);
            for find in [
                "_dispatch_speaker.get",
                "_utterance_speaker.get",
                "transport.speaker_id",
            ] {
                let found: Value = this.call(find, [&guild_id]).await?;
                if is_true(&found) {
                    person = found;
                    break;
                }
            }
            this.function::<Value>("builtins:int", [person]).await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._on_speech_started",
        &[],
        |call, guild_id: Value| async {
            let this = Live::argument(call, "self");
            this.run("transport.utterance_started", [&guild_id]).await?;
            let touch = this.part("transport.touch").await?;
            this.given("loop")
                .run("call_soon_threadsafe", (touch, guild_id))
                .await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._on_speech_stopped",
        &[],
        |call, guild_id: Value| async {
            let this = Live::argument(call, "self");
            let words = (&guild_id, this.given("utterance"));
            this.run("_utterance.__setitem__", words).await?;
            let person: Value = this
                .call("transport.utterance_speaker", [&guild_id])
                .await?;
            this.run("_utterance_speaker.__setitem__", (guild_id, person))
                .await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._on_state",
        &[],
        |call, guild_id: Value, state: String, detail: Value| async {
            let (this, server, detail) = (
                Live::argument(call, "self"),
                shown(&guild_id),
                shown(&detail),
            );
            if state != "dead" {
                tracing::info!("Grok Voice {state} (guild={server}) {detail}");
                return Ok(());
            }
            tracing::warn!(
                "Grok Voice session died (guild={server}): {detail}; falling back to classic transcription"
            );
            let line = "gateway.voice_realtime.calls:t";
            let line: Value = this
                .function(line, ["platform.discord.voice.realtime_lost"])
                .await?;
            let work = this.later("transport.post_line", (guild_id, line)).await?;
            let start = this.other("asyncio:run_coroutine_threadsafe");
            start.run("", (work, this.given("loop"))).await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._policy",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            match this.make("session", [this.given("guild_id")]).await? {
                Some(session) => session.field("config.require_wake_name").await,
                None => Ok(Value::from("auto")),
            }
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._wake_names",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let mut names: Vec<Value> = Vec::new();
            if let Some(session) = this.make("session", [this.given("guild_id")]).await? {
                let own = session.part("config.wake_names").await?;
                names = this.function("builtins:list", [own]).await?;
            }
            names.push(this.call("transport.bot_name", ()).await?);
            let all = "gateway.voice_realtime.calls:default_wake_names";
            this.function::<Vec<Value>>(all, names).await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._wake_gate",
        &[],
        |call, guild_id: Value, text: String| async {
            let this = Live::argument(call, "self");
            let policy: Value = this.call("_policy", [&guild_id]).await?;
            let people: Value = this.call("transport.human_count", [&guild_id]).await?;
            let names: Value = this.call("_wake_names", [&guild_id]).await?;
            let about = json!({ "policy": policy, "human_count": people, "names": names });
            let gate = this.other("gateway.voice_realtime.calls:apply_wake_gate");
            let found: Tuple<(Value, Value)> = gate.call_named("", [text], about).await?;
            Ok(found.items.0)
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._ignore_on",
        &[],
        |call| async {
            let session = Live::argument(call, "session");
            let answer = session.other("gateway.voice_realtime.calls:_NOT_ADDRESSED");
            let args = (session.given("call_id"), answer);
            let about = json!({ "respond": false });
            session
                .run_named("send_function_output", args, about)
                .await?;
            session.run("cancel_response", ()).await
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._ignore",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if let Some(session) = this.make("_sessions.get", [this.given("guild_id")]).await? {
                this.run("_ignore_on", (session, this.given("call_id")))
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._fire",
        &[],
        |call, guild_id: Value, speaker: Value| async {
            let this = Live::argument(call, "self");
            if is_true(&speaker) {
                this.run("_dispatch_speaker.__setitem__", (&guild_id, speaker))
                    .await?;
            }
            let work = ["guild_id", "name", "call_id", "args_json"].map(|name| this.given(name));
            let done = caught(this.run("_on_function_call", work).await);
            this.run("_dispatch_speaker.pop", (guild_id, ())).await?;
            if done?.is_err() {
                tracing::warn!("Grok Voice hand-off dispatch failed");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._gate_function_call",
        &[],
        |call, guild_id: Value, name: Value, call_id: Value, args_json: Value| async {
            let calls = Calls {
                this: Live::argument(call, "self"),
                server: guild_id,
            };
            calls.check(name, call_id, args_json).await
        }
    ),
    inner!(TIMEOUT, &[], |call, guild_id: Value| async {
        let calls = Calls {
            this: Live::argument(call, "self"),
            server: guild_id,
        };
        calls.end_wait().await
    }),
    flow!(
        "gateway.voice_realtime.calls:GrokVoiceCalls._on_transcript",
        &[],
        |call, guild_id: Value, transcript: Option<String>, utterance: Value| async {
            let calls = Calls {
                this: Live::argument(call, "self"),
                server: guild_id,
            };
            let text = transcript.unwrap_or_default();
            calls.hear(strip(&text), utterance).await
        }
    ),
];

struct Calls<'a> {
    this: Live<'a>,
    server: Value,
}

impl Calls<'_> {
    async fn start(&self) -> Result<()> {
        let Self { this, server } = self;
        let events = this
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        // The threads of an old call would go on.
        if this.call("_sessions.__contains__", [server]).await? {
            this.run("stop", [server]).await?;
        }
        let known = json!({ "self": this, "guild_id": server, "loop": events });
        let hear = this
            .callback(TRANSCRIPT, known, &["text", "utterance"])
            .await?;
        let place = [json!(server)];
        let session = this.other("gateway.voice_realtime.calls:GrokVoiceSession");
        let about = json!({
            "on_transcript": hear,
            "on_speech_started": self.bound("_on_speech_started", &events).await?,
            "on_speech_stopped": self.with("_on_speech_stopped", &place, json!({})).await?,
            "on_state": self.bound("_on_state", &events).await?,
            "on_function_call": self.bound("_gate_function_call", &events).await?,
            "mic_factory": self.with("transport.open_mic", &place, json!({})).await?,
            "playout_sink_factory": self.with("transport.open_speaker", &place, json!({})).await?,
            "require_local_audio": false,
        });
        let session = session
            .part_of_named("", [this.given("cfg")], about)
            .await?;
        this.run("_sessions.__setitem__", (server, &session))
            .await?;
        session.run("start", ()).await?;
        session.run("set_armed", [true]).await?;
        let server = shown(server);
        tracing::info!("Grok Voice session started (guild={server})");
        Ok(())
    }

    /// `functools.partial(method, server, loop=events)`.
    async fn bound(&self, method: &str, events: &Live<'_>) -> Result<Value> {
        self.with(method, &[json!(self.server)], json!({ "loop": events }))
            .await
    }

    async fn with(&self, method: &str, args: &[Value], named: Value) -> Result<Value> {
        let mut all = vec![json!(self.this.part(method).await?)];
        all.extend_from_slice(args);
        let bound = self.this.other("functools:partial");
        Ok(json!(bound.part_of_named("", all, named).await?))
    }

    async fn stop(&self) -> Result<()> {
        let Self { this, server } = self;
        let session = this.make("_sessions.pop", (server, ())).await?;
        this.run("transport.forget", [server]).await?;
        for name in ["_utterance", "_utterance_speaker", "_dispatch_speaker"] {
            this.run(&format!("{name}.pop"), (server, ())).await?;
        }
        for key in self.words_of("_wake_decisions").await? {
            this.run("_wake_decisions.__delitem__", [key]).await?;
        }
        for key in self.words_of("_pending_asks").await? {
            let held: Held = this.call("_pending_asks.pop", [key]).await?;
            if let Some(session) = &session {
                this.run("_ignore_on", (session, held.items.1)).await?;
            }
        }
        if let Some(session) = session
            && caught(session.run("stop", ()).await)?.is_err()
        {
            tracing::debug!("Grok Voice session stop failed");
        }
        Ok(())
    }

    /// The words in this server for which a list has an entry.
    async fn words_of(&self, list: &str) -> Result<Vec<Words>> {
        let list = self.this.part(list).await?;
        let mut words: Vec<Words> = self.this.function("builtins:list", [list]).await?;
        words.retain(|words| words.items.0 == self.server);
        Ok(words)
    }

    /// Whether the server has so many people that work needs the name of Hermes.
    async fn needs_name(&self) -> Result<bool> {
        let Self { this, server } = self;
        let policy: Value = this.call("_policy", [server]).await?;
        let people: Value = this.call("transport.human_count", [server]).await?;
        let gate = this.other("gateway.voice_realtime.calls:wake_gate_active");
        gate.says("", (policy, people)).await
    }

    async fn check(&self, name: Value, number: Value, args: Value) -> Result<()> {
        let Self { this, server } = self;
        let person: Value = this.call("_utterance_speaker.get", (server, 0)).await?;
        let ask: Value = this
            .other("gateway.voice_realtime.calls:ASK_TOOL")
            .field("")
            .await?;
        if name != ask || !self.needs_name().await? {
            return this
                .run("_fire", (server, name, number, args, person))
                .await;
        }
        let words: Value = this.call("_utterance.get", (server, "")).await?;
        let has_words = is_true(&words);
        let key = Tuple {
            items: (server, words),
        };
        let mut decided = None;
        if has_words {
            decided = this
                .call::<Option<Decision>>("_wake_decisions.get", [&key])
                .await?;
        }
        if let Some(Tuple {
            items: (is_meant, time),
        }) = decided
            && self.now().await? - time <= self.seconds(VALID).await?
        {
            return if is_true(&is_meant) {
                this.run("_fire", (server, name, number, args, person))
                    .await
            } else {
                this.run("_ignore", (server, number)).await
            };
        }
        let old: Option<Held> = this.call("_pending_asks.get", [&key]).await?;
        if let Some(old) = old {
            this.run("_ignore", (server, old.items.1)).await?;
        }
        let held = Tuple {
            items: (name, number, args, person),
        };
        this.run("_pending_asks.__setitem__", (&key, held)).await?;
        let held = this.make("_pending_asks.get", [&key]).await?;
        let known = json!({ "self": this, "guild_id": server, "key": key, "held_ask": held });
        let end = this.callback(TIMEOUT, known, &[]).await?;
        let events = this.given("loop");
        let wait = events.part("call_later").await?;
        let seconds = self.seconds(WAIT).await?;
        events
            .run("call_soon_threadsafe", (wait, seconds, end))
            .await
    }

    /// The words did not come in time. Now the work itself must have the name.
    async fn end_wait(&self) -> Result<()> {
        let Self { this, server } = self;
        let (key, held) = (this.given("key"), this.given("held_ask"));
        let is_mine = match this.make("_pending_asks.get", [&key]).await? {
            Some(now) => now.same(&held).await?,
            None => false,
        };
        if !is_mine {
            return Ok(());
        }
        let held: Held = this.call("_pending_asks.pop", [key]).await?;
        let (name, number, args, person) = held.items;
        let about = args
            .as_str()
            .and_then(|args| serde_json::from_str(args).ok());
        let about: Map<String, Value> = about.unwrap_or_default();
        if this
            .says("_wake_gate", (server, said(&about, "request")))
            .await?
        {
            this.run("_fire", (server, name, number, args, person))
                .await
        } else {
            this.run("_ignore", (server, number)).await
        }
    }

    /// Somebody said something. The model heard it already, so this only decides about work that waits for the words.
    async fn hear(&self, text: &str, words: Value) -> Result<()> {
        let Self { this, server } = self;
        if text.is_empty() {
            return Ok(());
        }
        let is_meant: Value = this.call("_wake_gate", (server, text)).await?;
        let (now, valid) = (self.now().await?, self.seconds(VALID).await?);
        let decided = this.part_of("_wake_decisions.items", ()).await?;
        let decided: Vec<Tuple<(Words, Decision)>> =
            this.function("builtins:list", [decided]).await?;
        for Tuple {
            items: (key, decision),
        } in decided
        {
            if now - decision.items.1 > valid {
                this.run("_wake_decisions.__delitem__", [key]).await?;
            }
        }
        let has_words = is_true(&words);
        let mut held: Option<Held> = None;
        if has_words {
            let key = Tuple {
                items: (server, &words),
            };
            let decision = Tuple {
                items: (&is_meant, now),
            };
            this.run("_wake_decisions.__setitem__", (&key, decision))
                .await?;
            held = this.call("_pending_asks.pop", (key, ())).await?;
        }
        if is_true(&is_meant) {
            if let Some(Tuple {
                items: (name, number, args, person),
            }) = held
            {
                this.run("_fire", (server, name, number, args, person))
                    .await?;
            }
            return Ok(());
        }
        let (place, size) = (shown(server), len(text));
        tracing::info!(
            "Grok Voice ignored an utterance without a wake name (guild={place}, {size} chars)"
        );
        // Late words must not stop the answer to a person who spoke after them.
        if let Some(session) = this.make("session", [server]).await?
            && (!has_words || words == this.call::<Value>("_utterance.get", [server]).await?)
        {
            session.run("cancel_response", ()).await?;
        }
        if let Some(held) = held {
            this.run("_ignore", (server, held.items.1)).await?;
        }
        Ok(())
    }

    async fn now(&self) -> Result<f64> {
        self.this.function("time:monotonic", ()).await
    }

    async fn seconds(&self, name: &str) -> Result<f64> {
        self.this.other(name).field("").await
    }
}
