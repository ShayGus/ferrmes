//! Voice messages of the user. The speech engine of Hermes writes them down, and the text goes to the agent.

use serde_json::{Value, json};

use super::{Clip, clips::clips_of, has};
use crate::gateway::{
    delivery::{
        Result, caught,
        media::is_missing_module,
        objects::{in_thread, shown},
        python_text::strip,
        values::is_true,
    },
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Set, Tuple},
    },
};

const HEAR: &str = "speech.transcription.transcriber:transcribe_audio";
/// The engine on this computer, for the time when the one on the Internet fails.
const HEAR_HERE: &str = "speech.transcription.transcriber:transcribe_audio_local_fallback";
const NOTE: &str = "gateway.run_inbound_transcription:transcript_note";
const MARK: &str = "gateway.run_inbound_transcription:audio_marker";
const OWN: &str = "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin";
const HANDED_OFF: &str = "gateway.run_inbound_transcription:take_handed_off_clips";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_inbound_transcription:stt_enabled_for_turn",
        &[],
        |call| async {
            let is_on: Option<Value> = match Live::optional(call, "runner") {
                Some(runner) => runner.known_field("config.stt_enabled").await?,
                None => None,
            };
            Ok(is_on.unwrap_or(Value::Bool(true)))
        }
    ),
    flow!(NOTE, &[], |call, transcript: Value, path: Value| async {
        let mark = Live::name(call, MARK);
        let place: Value = mark.other(OWN).call("_agent_audio_path", [path]).await?;
        mark.call::<Value>("", (transcript, place)).await
    }),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._enrich_message_with_transcription",
        &[],
        |call, user_text: Option<String>, audio_paths: Value| async {
            write_down(call, user_text, audio_paths).await
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._enrich_inbound_voice",
        &[],
        |call, message_text: Value, audio_paths: Value| async {
            enrich(call, message_text, audio_paths).await
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._busy_interrupt_text",
        &[],
        |call| async {
            let (this, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
            if !event.is_on("media_urls").await? {
                return event.field("text").await;
            }
            let work = async {
                let mut text: Value = event.field("text").await?;
                if !is_true(&text) {
                    text = event
                        .function("gateway.run:_build_media_placeholder", [&event])
                        .await?;
                }
                let paths: Vec<Value> = event.field("media_urls").await?;
                let find = "gateway.run_inbound_transcription:to_agent_visible_cache_path";
                let find = event.other(find);
                for path in paths {
                    let about = json!({ "host_spill": true });
                    let place: Value = find.call_named("", [&path], about).await?;
                    if !is_true(&place) {
                        let lost = "gateway.run_inbound_transcription:unavailable_attachment";
                        text = event.function(lost, (text, path)).await?;
                    }
                }
                Ok(text)
            };
            let source = event.part("source").await?;
            this.within("_profile_scope_for_source", [source], work)
                .await
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._pending_event_audio_paths",
        &[],
        |call| async {
            let event = Live::argument(call, "event");
            let paths: Option<Vec<Value>> = event.known_field("media_urls").await?;
            let is_voice = event.other("gateway.run:_event_media_is_stt_input");
            let mut found = Vec::new();
            for (index, path) in paths.unwrap_or_default().into_iter().enumerate() {
                if is_voice.says("", (&event, index)).await? {
                    found.push(path);
                }
            }
            Ok(found)
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._transcribe_pending_audio_event_once",
        &[],
        |call, user_text: Option<Value>| async { write_down_once(call, user_text).await }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._echo_pending_stt_transcripts_once",
        &[],
        |call, transcripts: Vec<Value>| async { show_once(call, transcripts).await }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._transcribe_and_echo_pending_voice",
        &[],
        |call, text: Value, log_context: Value| async {
            let this = Live::argument(call, "self");
            let mut text = text;
            let voice: Value = this
                .call("_pending_event_audio_paths", [this.given("event")])
                .await?;
            if !is_true(&voice) {
                return Ok(Tuple {
                    items: (text, Value::Array(Vec::new())),
                });
            }
            match caught(write_and_show(&this, &mut text).await)? {
                Ok((new, texts)) => {
                    let new = if is_true(&new) { new } else { text };
                    Ok(Tuple {
                        items: (new, texts),
                    })
                }
                Err(error) => {
                    let (what, error) = (shown(&log_context), error.text());
                    tracing::warn!("{what} transcription failed: {error}");
                    Ok(Tuple {
                        items: (text, Value::Array(Vec::new())),
                    })
                }
            }
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._prepend_media_prefix",
        &[],
        |call, prefix: String, user_text: Option<String>| async {
            let nothing: String = Live::argument(call, "cls")
                .field("_EMPTY_TEXT_PLACEHOLDER")
                .await?;
            let text = user_text.unwrap_or_default();
            Ok(if text.is_empty() || strip(&text) == nothing {
                prefix
            } else {
                format!("{prefix}\n\n{text}")
            })
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._agent_audio_path",
        &[],
        |call, path: Value| async {
            let find = "gateway.run_inbound_transcription:to_agent_visible_cache_path";
            let find = Live::name(call, find);
            let path: Value = find.function("os.path:abspath", [path]).await?;
            find.call_named::<Value>("", [path], json!({ "host_spill": true }))
                .await
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._untranscribed_audio_note",
        &[],
        |call| async {
            let class = Live::argument(call, "cls");
            let place: Value = class
                .call("_agent_audio_path", [class.given("path")])
                .await?;
            class.function::<Value>(MARK, ((), place)).await
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:GatewayInboundTranscriptionMixin._transcribe_one_clip",
        &[],
        |call| async {
            let args = [
                "path",
                "transcribe_audio",
                "transcribe_audio_local_fallback",
            ];
            let args = args.map(|name| Live::argument(call, name));
            let work = "gateway.run_inbound_transcription:transcribe_one_clip";
            Live::name(call, work).call::<Value>("", args).await
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:transcribe_one_clip",
        &[],
        |call, path: String| async { hear(call, &path).await }
    ),
];

/// The texts of some files, before the text of the user. The files can be known already, see `clip_memo`.
async fn write_down(
    call: &Call,
    user_text: Option<String>,
    paths: Value,
) -> Result<Tuple<(Option<String>, Vec<String>)>> {
    let this = Live::argument(call, "self");
    let once = "gateway.run_inbound_transcription:_dedupe_audio_paths";
    let paths: Vec<String> = in_thread(call, once, json!([paths])).await?;
    let is_on = "gateway.run_inbound_transcription:stt_enabled_for_turn";
    let is_on = this.other(is_on).says("", [&this]).await?;
    let before = async |notes: &str| {
        this.call("_prepend_media_prefix", (notes, &user_text))
            .await
    };
    if !is_on {
        let mut notes = Vec::new();
        for path in paths {
            let full: String = this.function("os.path:abspath", [&path]).await?;
            let time = this.other("gateway.run:_probe_audio_duration");
            let time: Value = time.call("", [&full]).await?;
            let time = if is_true(&time) {
                format!(" (duration: {})", shown(&time))
            } else {
                String::new()
            };
            let is_there = this.says("_agent_audio_path", [path]).await?;
            let place = if is_there {
                &full
            } else {
                "unavailable in this sandbox"
            };
            notes.push(format!("[The user sent a voice message: {place}{time}]"));
        }
        let text = if notes.is_empty() {
            user_text.clone()
        } else {
            Some(before(&notes.join("\n\n")).await?)
        };
        return Ok(Tuple {
            items: (text, Vec::new()),
        });
    }
    if let Err(error) = this.other(HEAR).child("").await {
        if !is_missing_module(&error) {
            return Err(error);
        }
        let error = error.text();
        tracing::error!("Transcription module unavailable: {error}");
        let text = before("[voice message could not be transcribed]").await?;
        return Ok(Tuple {
            items: (Some(text), Vec::new()),
        });
    }
    let (mut notes, mut texts) = (Vec::new(), Vec::new());
    for path in paths {
        match caught(one_note(call, &path).await)? {
            Ok(Tuple {
                items: (text, note),
            }) => {
                texts.extend(text);
                notes.push(note);
            }
            Err(error) => {
                let error = error.text();
                tracing::error!("Transcription error: {error}");
                notes.push(this.call("_untranscribed_audio_note", [path]).await?);
            }
        }
    }
    let text = if notes.is_empty() {
        user_text.clone()
    } else {
        Some(before(&notes.join("\n\n")).await?)
    };
    Ok(Tuple {
        items: (text, texts),
    })
}

/// The text and the note of one file.
async fn one_note(call: &Call, path: &str) -> Result<Clip> {
    let this = Live::argument(call, "self");
    let known = Live::optional(call, "clip_memo");
    if let Some(known) = &known
        && known.call("__contains__", [path]).await?
    {
        return known.call("__getitem__", [path]).await;
    }
    let heard = "gateway.run_inbound_transcription:_take_gate_transcript";
    let heard: Option<String> = in_thread(call, heard, json!([path])).await?;
    let clip = if let Some(text) = heard.filter(|text| !text.is_empty()) {
        let note = this.function(NOTE, (&text, path)).await?;
        Tuple {
            items: (Some(text), note),
        }
    } else {
        tracing::info!("Transcribing user voice: {path}");
        let args = (path, this.other(HEAR), this.other(HEAR_HERE));
        this.call("_transcribe_one_clip", args).await?
    };
    if let Some(known) = known {
        known.run("__setitem__", (path, &clip)).await?;
    }
    Ok(clip)
}

/// Writes down the voice messages of a new message, and shows the texts in the chat.
async fn enrich(call: &Call, text: Value, paths: Value) -> Result<Value> {
    let this = Live::argument(call, "self");
    let (event, source) = (this.given("event"), this.given("source"));
    let (clips, told) = handed_off(call, &paths).await?;
    let work = "_enrich_message_with_transcription";
    let done: Tuple<(Value, Value)> = this.call(work, (text, paths, &clips)).await?;
    let text = done.items.0;
    let clips = clips_of(Some(&clips)).await?.into_iter();
    let new = clips.filter(|(path, _)| !told.contains(path));
    let new: Vec<String> = new.filter_map(|(_, clip)| clip.items.0).collect();
    if new.is_empty() || !this.says("_should_echo_stt_transcripts", ()).await? {
        return Ok(text);
    }
    let adapter = this.make("_delivery_adapter_for", [&source]).await?;
    if let Some(adapter) = adapter
        && adapter.is_true().await?
    {
        let answered = this.make("_reply_anchor_for_event", [event]).await?;
        let topic = this
            .make("_thread_metadata_for_source", (&source, answered))
            .await?;
        let topic = json!({ "metadata": topic });
        this.run_named("_echo_stt_transcripts", (adapter, source, new), topic)
            .await?;
    }
    Ok(text)
}

/// The texts that the gateway made when the message came during a turn, and the files of those that the chat saw.
async fn handed_off<'a>(call: &'a Call, paths: &Value) -> Result<(Live<'a>, Vec<String>)> {
    let event = Live::argument(call, "event");
    let known: Value = in_thread(call, HANDED_OFF, json!([event, paths])).await?;
    let clips = event.other("builtins:dict").part_of("", ()).await?;
    let mut told = Vec::new();
    for (path, clip) in known.as_object().into_iter().flatten() {
        let clip = serde_json::from_value::<Tuple<(String, bool)>>(clip.clone());
        let Ok(Tuple {
            items: (text, is_told),
        }) = clip
        else {
            continue;
        };
        let note: Value = event.function(NOTE, (&text, path)).await?;
        clips
            .run(
                "__setitem__",
                (
                    path,
                    Tuple {
                        items: (text, note),
                    },
                ),
            )
            .await?;
        if is_told {
            told.push(path.clone());
        }
    }
    Ok((clips, told))
}

/// The text of a message that waits. Two parts of the gateway ask for it, and the engine works only once.
async fn write_down_once(call: &Call, user_text: Option<Value>) -> Result<Tuple<(Value, Value)>> {
    let (this, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
    if has(&event, "_gateway_pending_stt_text").await? {
        let texts: Option<Value> = event
            .known_field("_gateway_pending_stt_transcripts")
            .await?;
        let texts = texts.filter(is_true).unwrap_or_else(|| json!([]));
        return Ok(Tuple {
            items: (event.field("_gateway_pending_stt_text").await?, texts),
        });
    }
    let voices = async || {
        this.call::<Value>("_pending_event_audio_paths", [&event])
            .await
    };
    let own = async || match &user_text {
        Some(text) => Ok::<_, HermesError>(Some(text.clone())),
        None => Ok(event.known_field("text").await?.filter(is_true)),
    };
    let mut paths = voices().await?;
    if !is_true(&paths) {
        return Ok(Tuple {
            items: (own().await?.unwrap_or_default(), json!([])),
        });
    }
    let mut text = own().await?.unwrap_or_else(|| "".into());
    let clips = if let Some(clips) = event.child("_gateway_pending_stt_clips").await? {
        clips
    } else {
        let (clips, _) = handed_off(call, &paths).await?;
        event.set("_gateway_pending_stt_clips", &clips).await?;
        clips
    };
    let work = "_enrich_message_with_transcription";
    loop {
        let args = (&text, &paths, &clips);
        let done: Tuple<(Value, Value)> = this.call(work, args).await?;
        // Another voice message can come while the engine works. Then its text belongs here too.
        let now = voices().await?;
        if now == paths {
            let (text, texts) = done.items;
            event.set("_gateway_pending_stt_text", &text).await?;
            event
                .set("_gateway_pending_stt_transcripts", &texts)
                .await?;
            return Ok(Tuple {
                items: (text, texts),
            });
        }
        paths = now;
        text = own().await?.unwrap_or_else(|| "".into());
    }
}

/// Shows texts in the chat that it did not see yet.
async fn show_once(call: &Call, texts: Vec<Value>) -> Result<()> {
    let (this, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
    if texts.is_empty() || !this.says("_should_echo_stt_transcripts", ()).await? {
        return Ok(());
    }
    let Some(adapter) = Live::optional(call, "adapter") else {
        return Ok(());
    };
    // The count says which ones the chat has. Two messages can have the same text, so the text does not say it.
    let count: Option<Option<usize>> = event.known_field("_gateway_pending_stt_echoed").await?;
    let count = count.flatten().unwrap_or_default();
    event
        .set("_gateway_pending_stt_echoed", count.max(texts.len()))
        .await?;
    let mut old: Vec<Value> = Vec::new();
    let name = "_gateway_pending_stt_shown";
    if let Some(list) = event.child(name).await? {
        old = event.function("builtins:list", [list]).await?;
    }
    event
        .set(
            name,
            Set {
                items: old,
                is_frozen: false,
            },
        )
        .await?;
    let list = event.part(name).await?;
    for (index, text) in texts.into_iter().enumerate().skip(count) {
        let about = json!({
            "metadata": this.given("metadata"), "log_context": this.given("log_context"),
        });
        let args = (&adapter, this.given("source"), [text]);
        let is_shown: Value = this
            .call_named("_echo_stt_transcripts", args, about)
            .await?;
        if is_true(&is_shown) {
            list.run("add", [index]).await?;
        }
    }
    Ok(())
}

/// The work of `_transcribe_and_echo_pending_voice`. The text of the user goes to `text` also when the engine fails.
async fn write_and_show(this: &Live<'_>, text: &mut Value) -> Result<(Value, Value)> {
    let (event, source) = (this.given("event"), this.given("source"));
    let place = match event.child("source").await? {
        Some(place) => place,
        None => source.clone(),
    };
    let work = async {
        let bring = "gateway.run_inbound_transcription:rehome_inbound_media";
        this.other(bring).run("", [&event]).await?;
        let own: Value = event.field("text").await?;
        *text = if is_true(&own) { own } else { "".into() };
        let work = "_transcribe_pending_audio_event_once";
        this.call::<Tuple<(Value, Value)>>(work, [&event]).await
    };
    let done = this
        .within("_async_profile_scope_for_source", [place], work)
        .await?;
    let (new, texts) = done.items;
    let mut topic = Some(this.given("metadata"));
    let unset = this.other("gateway.run_inbound_transcription:_UNSET");
    if this.given("metadata").same(&unset).await? {
        let answered = this.make("_reply_anchor_for_event", [&event]).await?;
        topic = this
            .make("_thread_metadata_for_source", (&source, answered))
            .await?;
    }
    let about = json!({ "metadata": topic, "log_context": this.given("log_context") });
    let args = (&event, this.given("adapter"), &source, &texts);
    this.run_named("_echo_pending_stt_transcripts_once", args, about)
        .await?;
    Ok((new, texts))
}

/// The text and the note of one file from the speech engine.
async fn hear(call: &Call, path: &str) -> Result<Tuple<(Value, Value)>> {
    let engine = |name: &str, own: &str| {
        let has_own = Live::optional(call, "transcribe_audio").is_some();
        if has_own {
            Live::argument(call, name)
        } else {
            Live::name(call, own)
        }
    };
    let any = Live::name(call, "asyncio:to_thread");
    let first = (engine("transcribe_audio", HEAR), path, (), "gateway");
    let mut result = any.part_of("", first).await?;
    if !is_true(&result.call("get", ["success"]).await?) {
        let second = (engine("transcribe_audio_local_fallback", HEAR_HERE), path);
        let other = any.part_of("", second).await?;
        if is_true(&other.call("get", ["success"]).await?) {
            tracing::info!("Configured STT failed for {path}; recovered with local STT");
            result = other;
        }
    }
    if !is_true(&result.call("__getitem__", ["success"]).await?) {
        let error: Value = result.call("get", ("error", "unknown error")).await?;
        let error = shown(&error);
        tracing::info!("Voice transcription failed for {path}: {error}");
        let note = any
            .other(OWN)
            .call("_untranscribed_audio_note", [path])
            .await?;
        return Ok(Tuple {
            items: (Value::Null, note),
        });
    }
    let text: Value = result.call("__getitem__", ["transcript"]).await?;
    // The agent would answer to nothing, again and again.
    if strip(text.as_str().unwrap_or_default()).is_empty() {
        let note = "[The user sent a voice message but it came through empty or inaudible — speech-to-text returned \
                    no words. Do not guess at the content; ask the user to resend or type it out.]";
        return Ok(Tuple {
            items: (Value::Null, note.into()),
        });
    }
    let note = any.function(NOTE, (&text, path)).await?;
    Ok(Tuple {
        items: (text, note),
    })
}
