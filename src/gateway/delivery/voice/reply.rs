//! When the gateway speaks an answer, and how the sound goes out.

use std::fs;

use serde_json::{Map, Value, json};

use crate::gateway::{
    delivery::{
        Result, caught,
        objects::{in_thread_named, said, shown},
        values::is_true,
    },
    python::first_letters,
    rules::{Call, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._run_agent_start_streaming_tts",
        &[],
        |call| async {
            let (this, source) = (Live::argument(call, "self"), Live::argument(call, "source"));
            let Some(adapter) = this.make("_delivery_adapter_for", [&source]).await? else {
                return Ok(());
            };
            let chat: Value = source.field("chat_id").await?;
            if !is_voice(call).await? || !adapter.says("_should_auto_tts_for_chat", [chat]).await? {
                return Ok(());
            }
            if let Err(error) = caught(start(&this, &adapter, &source).await)? {
                let error = error.text();
                tracing::debug!("Could not set up streaming TTS consumer: {error}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._reply_will_be_spoken",
        &[],
        |call| async {
            let (this, source) = (Live::argument(call, "self"), Live::argument(call, "source"));
            let app: Option<Value> = source.known_field("platform.value").await?;
            // Another agent reads the answers of `a2a`, and a local program speaks its answers itself.
            if app
                .as_ref()
                .is_some_and(|app| app == "a2a" || app == "local")
            {
                return Ok(false);
            }
            if this.says("_voice_supervisor_owns_chat", [&source]).await? {
                return Ok(false);
            }
            let chat: Value = source.field("chat_id").await?;
            let key: Value = this.call("_voice_key_for_source", [&source]).await?;
            let mode: Value = match this.child("_voice_mode").await? {
                Some(modes) if modes.is_true().await? => modes.call("get", [key]).await?,
                _ => Value::Null,
            };
            let is_voice = is_voice(call).await?;
            let adapter = this.make("_delivery_adapter_for", [&source]).await?;
            let (mut speaks, mut speaks_all) = (false, true);
            if let Some(adapter) = &adapter {
                let ask = async {
                    speaks = adapter.says("_should_auto_tts_for_chat", [&chat]).await?;
                    let mode: Option<Value> = adapter.known_field("_auto_tts_mode").await?;
                    speaks_all = mode.is_none_or(|mode| mode == "all");
                    Result::Ok(())
                };
                caught(ask.await)?.ok();
            }
            let is_spoken = match mode.as_str() {
                Some("all") => true,
                Some("voice_only") => is_voice,
                _ => mode.is_null() && speaks && (speaks_all || is_voice),
            };
            if !is_spoken {
                let (mode, speaks, chat) = (shown(&mode), shown(&speaks.into()), shown(&chat));
                let app = shown(&app.unwrap_or_default());
                tracing::debug!(
                    "Auto voice reply skipped: mode={mode} adapter_auto_tts={speaks} chat={chat} platform={app}"
                );
            }
            Ok(is_spoken)
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._should_send_voice_reply",
        &[],
        |call,
         response: Option<String>,
         agent_messages: Vec<Map<String, Value>>,
         already_sent: Value| async {
            let (this, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
            let text = response.unwrap_or_default();
            if text.is_empty() || text.starts_with("Error:") {
                return Ok(false);
            }
            let about = (
                event.part("source").await?,
                event.child("message_type").await?,
            );
            if !this.says("_reply_will_be_spoken", about).await? {
                return Ok(false);
            }
            let kind: Option<Value> = event.known_field("message_type.value").await?;
            let is_voice = kind.is_some_and(|kind| kind == "voice");
            let is_user = |message: &Map<String, Value>| said(message, "role") == "user";
            let turn = agent_messages.iter().rposition(is_user).unwrap_or_default();
            let tools = "gateway.media_repair:tool_name_by_call_id";
            let tools: Map<String, Value> = this.function(tools, [&agent_messages[turn..]]).await?;
            // The agent spoke the answer itself.
            if tools.values().any(|tool| tool == "text_to_speech") {
                return Ok(false);
            }
            // The adapter speaks the answer to a voice message, but it does not see a live text.
            Ok(!is_voice || is_true(&already_sent))
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._should_echo_stt_transcripts",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let is_on: Option<Value> = this.known_field("config.stt_echo_transcripts").await?;
            Ok(is_on.is_none_or(|is_on| is_true(&is_on)))
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._send_voice_reply",
        &[],
        |call, text: String| async { speak(call, &text).await }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._deliver_voice_reply",
        &[],
        |call, audio_paths: Vec<String>| async { deliver(call, audio_paths).await }
    ),
];

/// Whether the argument `message_type` says that the user spoke. It can be a kind or its name.
async fn is_voice(call: &Call) -> Result<bool> {
    let Some(kind) = Live::optional(call, "message_type") else {
        return Ok(false);
    };
    let name = match kind.known_field::<Value>("value").await? {
        Some(name) if !name.is_null() => name,
        _ => kind.field("").await?,
    };
    Ok(shown(&name).to_lowercase() == "voice")
}

/// Starts to speak the answer while the model writes it.
async fn start(this: &Live<'_>, adapter: &Live<'_>, source: &Live<'_>) -> Result<()> {
    let settings = this.other("tools.tts_tool:_load_tts_config");
    let settings = settings.part_of("", ()).await?;
    let events = match this.child("_gateway_loop").await? {
        Some(events) => events,
        None => this.other("asyncio:get_event_loop").part_of("", ()).await?,
    };
    let about = json!({
        "adapter": adapter, "chat_id": source.child("chat_id").await?, "tts_config": settings,
        "loop": events, "metadata": this.given("_status_thread_metadata"),
    });
    let speaker = this.other("gateway.streaming_tts_consumer:StreamingTTSConsumer");
    let speaker = speaker.part_of_named("", (), about).await?;
    if speaker.is_on("active").await? {
        let holder = this.given("streaming_tts_consumer_holder");
        holder.run("__setitem__", (0, &speaker)).await?;
        speaker.run("start", ()).await?;
    }
    Ok(())
}

/// The sound files of an answer. The gateway deletes them at the end.
#[derive(Default)]
struct Sound {
    asked: Option<String>,
    made: Vec<String>,
}

/// Speaks an answer before its text goes out.
async fn speak(call: &Call, text: &str) -> Result<()> {
    let (this, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
    let source = event.part("source").await?;
    let mut sound = Sound::default();
    let done = make(call, text, &source, &mut sound).await;
    let (error, done) = match caught(done) {
        Ok(Ok(error)) => (error, Ok(())),
        Ok(Err(error)) => {
            let mut text = error.text();
            tracing::warn!("Auto voice reply failed: {text}");
            if text.is_empty() {
                text = error.class_name().into();
            }
            (Some(text), Ok(()))
        }
        Err(stop) => (None, Err(stop)),
    };
    // The chat hears about the first of more errors one after the other.
    if (error.is_some() || !sound.made.is_empty())
        && let Some(adapter) = this.make("_delivery_adapter_for", [&source]).await?
    {
        let report = this.other("gateway.run_voice:report_voice_reply");
        report.run("", (adapter, source, error)).await?;
    }
    for path in sound.asked.iter().chain(&sound.made) {
        fs::remove_file(path).ok();
    }
    done
}

/// Makes the sound and sends it. The answer is the reason why there is no sound.
async fn make(
    call: &Call,
    text: &str,
    source: &Live<'_>,
    sound: &mut Sound,
) -> Result<Option<String>> {
    let simple = "speech.synthesis.text_normalize:_strip_markdown_for_tts";
    let text: String = source.function(simple, [text]).await?;
    if text.is_empty() {
        return Ok(None);
    }
    let path = "gateway.run_voice:build_auto_tts_output_path";
    let path: String = source
        .function(path, [source.child("platform").await?])
        .await?;
    sound.asked = Some(path.clone());
    let about = json!({ "text": text, "output_path": path });
    let tool = "tools.tts_tool:text_to_speech_tool";
    let raw: Value = in_thread_named(call, tool, json!([]), about).await?;
    let answer = raw.as_str().and_then(|raw| serde_json::from_str(raw).ok());
    let Some(answer): Option<Map<String, Value>> = answer else {
        let raw = shown(&raw);
        let raw = first_letters(&raw, 200);
        tracing::warn!("Auto voice reply TTS returned invalid JSON: {raw}");
        return Ok(Some(
            "the speech engine returned an unreadable result".to_owned(),
        ));
    };
    let files = answer.get("file_paths").filter(|files| is_true(files));
    let files = files.and_then(Value::as_array).cloned().unwrap_or_else(|| {
        let one = answer.get("file_path").cloned();
        vec![one.unwrap_or_else(|| path.into())]
    });
    let mut paths = Vec::new();
    for file in files.iter().filter(|file| is_true(file)) {
        if source.function("os.path:isfile", [file]).await? {
            paths.push(shown(file));
        }
    }
    let is_made = answer.get("success").is_some_and(is_true);
    if !is_made || paths.is_empty() {
        let error = shown(answer.get("error").unwrap_or_default());
        tracing::warn!("Auto voice reply TTS failed: {error}");
        let error = said(&answer, "error");
        let nothing = || "the speech engine wrote no audio file".to_owned();
        return Ok(Some(error)
            .filter(|error| !error.is_empty())
            .or_else(|| Some(nothing())));
    }
    sound.made.clone_from(&paths);
    let (this, event) = (source.given("self"), source.given("event"));
    this.run("_deliver_voice_reply", (event, paths)).await?;
    Ok(None)
}

/// Plays the files in the voice channel, or sends them as voice messages.
async fn deliver(call: &Call, paths: Vec<String>) -> Result<()> {
    let (this, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
    let source = event.part("source").await?;
    let adapter = this.make("_delivery_adapter_for", [&source]).await?;
    let server: Value = this
        .call("_voice_call_guild_for", (&event, &source, &adapter))
        .await?;
    let Some(adapter) = adapter else {
        return Ok(());
    };
    if is_true(&server)
        && let Some(play) = adapter.method("play_in_voice_channel").await?
        && let Some(is_there) = adapter.method("is_in_voice_channel").await?
        && is_there.says("", [&server]).await?
    {
        for path in paths {
            play.run("", (&server, path)).await?;
        }
        return Ok(());
    }
    let Some(send) = adapter.method("send_voice").await? else {
        return Ok(());
    };
    let answered = this.make("_reply_anchor_for_event", [&event]).await?;
    let topic = this
        .make("_thread_metadata_for_source", (&source, &answered))
        .await?;
    // A quiet chat of Telegram lets only messages with `notify` make a sound.
    let is_loud = json!({ "notify": true });
    let make = this.other("builtins:dict");
    let topic = match topic {
        Some(topic) => make.part_of_named("", [topic], is_loud).await?,
        None => make.part_of_named("", (), is_loud).await?,
    };
    let chat = source.child("chat_id").await?;
    for path in paths {
        let about = json!({
            "chat_id": chat, "audio_path": path, "reply_to": answered, "metadata": topic,
        });
        send.run_named("", (), about).await?;
    }
    Ok(())
}
