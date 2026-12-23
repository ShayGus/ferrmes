//! The spoken answers. The speech engines are the ones of Hermes; here is only when an answer is spoken, and what the
//! chat sees when that does not work. It is `gateway/platforms/base_auto_tts.py` and
//! `gateway/platforms/base_streaming_tts.py` of Hermes, and their places in `gateway/platforms/base.py`.

use serde_json::{Value, json};

use super::{Result, caught, is_true, kept, shown, tag};
use crate::gateway::{
    delivery::{
        address::platform_name,
        objects::{method_in_thread, translated},
        pattern::Pattern,
        python_text::{after_letters, strip, words},
    },
    python::first_letters,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{AnyText, Bytes, Dict, Object, Tuple, members},
    },
};

const DONE: &str = "_streaming_tts_completed_turns";
/// The chats that know already that their voice answers do not work.
const TOLD: &str = "_voice_reply_failure_told";

type Files = Tuple<(Vec<String>, Option<String>)>;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._should_auto_tts_for_chat",
        &[
            "_auto_tts_enabled_chats",
            "_auto_tts_disabled_chats",
            "_auto_tts_default"
        ],
        |call, chat_id: Value| {
            let is_in = |name: &'static str| {
                let chats: Value = call.need(name)?;
                Some(members(&chats)?.contains(&chat_id))
            };
            // The word of the chat wins over the setting for all chats.
            is_in("_auto_tts_enabled_chats")?
                || (!is_in("_auto_tts_disabled_chats")?
                    && is_true(&call.need::<Value>("_auto_tts_default")?))
        }
    ),
    flow!(
        "gateway.platforms.base:transcode_to_ogg_opus",
        &[],
        |call, bitrate: String, timeout: Value, output_path: Option<AnyText>| async {
            let output = output_path.map(|AnyText(path)| path);
            to_opus(&Live::argument(call, "path"), &bitrate, timeout, output).await
        }
    ),
    flow!(
        "gateway.platforms.base:build_auto_tts_output_path",
        &[],
        |call| async { path_for_answer(&Live::argument(call, "platform")).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.prepare_tts_text",
        &[],
        |call, text: String| async {
            let this = Live::argument(call, "self");
            let speak = this.other("speech.synthesis.text_normalize:prepare_spoken_text");
            let spoken = speak.call_named::<Value>("", [&text], json!({"max_chars": null}));
            Ok(caught(spoken.await)?.unwrap_or_else(|_| without_signs(&text).into()))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.play_tts",
        &[],
        |call, kwargs: Dict| async {
            let this = Live::argument(call, "self");
            let Dict(mut about) = kwargs;
            for name in ["chat_id", "audio_path"] {
                about.insert(name.to_owned(), json!(Object::argument(name)));
            }
            this.make_named("send_voice", (), about.into()).await
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.supports_streaming_tts",
        &[],
        |_call| false
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.begin_streaming_tts",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.write_streaming_tts",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.finish_streaming_tts",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.abort_streaming_tts",
        &[],
        |_call| Value::Null
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._streaming_tts_turn_key",
        &[],
        |call, session_key: Value, turn_marker: Value| async {
            let event = Live::optional(call, "event");
            turn_name(&session_key, turn_marker, event.as_ref()).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._mark_streaming_tts_completed_turn",
        &[],
        |call, session_key: Value, turn_marker: Value| async {
            let this = Live::argument(call, "self");
            let event = json!({"event": Object::argument("event")});
            let name = (session_key, turn_marker);
            let name = this.call_named::<Value>("_streaming_tts_turn_key", name, event);
            let name = name.await?;
            if !name.is_null() {
                let done = kept(&this, DONE, "builtins:set").await?;
                done.run("add", [name]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._streaming_tts_turn_completed",
        &[],
        |call, session_key: Value, turn_marker: Value| async {
            let done = Live::argument(call, "self").child(DONE).await?;
            let event = Live::optional(call, "event");
            let name = turn_name(&session_key, turn_marker, event.as_ref()).await?;
            has_turn(done.as_ref(), name).await
        }
    ),
    flow!(
        "gateway.platforms.base_streaming_tts:streaming_tts_turn_key",
        &[],
        |call, session_key: Value, turn_marker: Value| async {
            let event = Live::optional(call, "event");
            turn_name(&session_key, turn_marker, event.as_ref()).await
        }
    ),
    flow!(
        "gateway.platforms.base_streaming_tts:streaming_tts_should_skip_whole_file",
        &[],
        |call, session_key: Value, turn_marker: Value| async {
            let event = Live::optional(call, "event");
            let name = turn_name(&session_key, turn_marker, event.as_ref()).await?;
            has_turn(Some(&Live::argument(call, "completed_turns")), name).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._synthesize_auto_tts",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let path = this.other("gateway.platforms.base:build_auto_tts_output_path");
            speak(&this, &this.given("text_content"), &path).await
        }
    ),
    flow!(
        "gateway.platforms.base_auto_tts:synthesize_auto_tts",
        &[],
        |call| async {
            let adapter = Live::argument(call, "adapter");
            let path = adapter.given("output_path_for");
            speak(&adapter, &adapter.given("text_content"), &path).await
        }
    ),
    flow!(
        "gateway.platforms.base_auto_tts:_profile_scope",
        &[],
        |call| async {
            let adapter = Live::argument(call, "adapter");
            match scope(&adapter).await? {
                Some(scope) => scope.make("", [adapter.given("source")]).await,
                None => adapter.made_by("contextlib:nullcontext", ()).await,
            }
        }
    ),
    flow!(
        "gateway.platforms.base_auto_tts:_synthesize",
        &[],
        |call, text: Value, output_path: Value| async {
            synthesize(&Live::argument(call, "adapter"), text, output_path).await
        }
    ),
    flow!("gateway.platforms.base_auto_tts:_attempt", &[], |call| {
        async {
            let adapter = Live::argument(call, "adapter");
            let path = adapter.given("output_path_for");
            let text = adapter.given("text_content");
            let (files, path, error) = attempt(&adapter, &text, &path).await?;
            Ok(Tuple {
                items: (files, path, error),
            })
        }
    }),
    flow!(
        "gateway.platforms.base_auto_tts:report_voice_reply",
        &[],
        |call, error: Option<String>| async {
            report(&Live::argument(call, "adapter"), error).await
        }
    ),
];

/// A name for the file of a spoken answer. Some apps show a voice message only for one kind of sound.
async fn path_for_answer(app: &Live<'_>) -> Result<String> {
    let name = platform_name(app.given("platform")).await?;
    let is_opus = app.other("tools.tts_tool:wants_opus_voice");
    let ending = if is_opus.says("", [name]).await? {
        "ogg"
    } else {
        "mp3"
    };
    let folder: String = app.function("tempfile:gettempdir", ()).await?;
    let folder = format!("{}/hermes_voice", folder.trim_end_matches('/'));
    let number: String = app
        .other("uuid:uuid4")
        .part_of("", ())
        .await?
        .field("hex")
        .await?;
    app.other("os:makedirs")
        .run_named("", [&folder], json!({"exist_ok": true}))
        .await?;
    let number = &number[..after_letters(&number, 12)];
    Ok(format!("{folder}/tts_reply_{number}.{ending}"))
}

/// The text without the thoughts of the model and without the signs of Markdown.
fn without_signs(text: &str) -> String {
    static THOUGHTS: Pattern = Pattern::new(r"<think[\s>].*?</think>", "s");
    let text = THOUGHTS.replace(text, |_| " ".to_owned());
    let text: String = text
        .chars()
        .filter(|sign| !"*_`#[]()".contains(*sign))
        .collect();
    strip(&text).to_owned()
}

/// The name of one turn. The answer of this turn is not spoken twice, and another turn of the chat stays as it is.
async fn turn_name(
    session: &Value,
    mut marker: Value,
    event: Option<&Live<'_>>,
) -> Result<Option<String>> {
    if !is_true(session) {
        return Ok(None);
    }
    if marker.is_null()
        && let Some(event) = event
    {
        let id: Option<Value> = event.known_field("message_id").await?;
        marker = id.filter(is_true).unwrap_or_default();
        if marker.is_null() {
            let id: Option<Value> = event.known_field("platform_update_id").await?;
            marker = id.unwrap_or_default();
        }
    }
    Ok((!marker.is_null()).then(|| format!("{}:{}", shown(session), shown(&marker))))
}

async fn has_turn(done: Option<&Live<'_>>, name: Option<String>) -> Result<bool> {
    match (done, name) {
        (Some(done), Some(name)) => done.says("__contains__", [name]).await,
        _ => Ok(false),
    }
}

/// The way of the gateway into the settings and keys of the profile that has the chat.
async fn scope<'a>(adapter: &Live<'a>) -> Result<Option<Live<'a>>> {
    if adapter.given("source").child("").await?.is_none() {
        return Ok(None);
    }
    let Some(runner) = adapter.child("gateway_runner").await? else {
        return Ok(None);
    };
    runner.method("_async_profile_scope_for_source").await
}

/// Makes the sound of an answer. The answer itself goes out also when this does not work, and then the chat gets one
/// text about it.
async fn speak(adapter: &Live<'_>, text: &Live<'_>, path: &Live<'_>) -> Result<Files> {
    let (mut files, mut asked) = (Vec::new(), None);
    let done = {
        let work = async {
            let (found, path, error) = attempt(adapter, text, path).await?;
            let is_news = !found.is_empty() || error.is_some();
            (files, asked) = (found, path);
            if is_news {
                let report = adapter.other("gateway.platforms.base_auto_tts:report_voice_reply");
                let about = (adapter, adapter.given("source"), error);
                report.run("", about).await?;
            }
            Result::<()>::Ok(())
        };
        match scope(adapter).await {
            Ok(Some(scope)) => scope.within("", [adapter.given("source")], work).await,
            Ok(None) => work.await,
            Err(error) => Err(error),
        }
    };
    if let Err(error) = caught(done)? {
        failed(adapter, &error).await?;
    }
    Ok(Tuple {
        items: (files, asked),
    })
}

async fn failed(adapter: &Live<'_>, error: &HermesError) -> Result<()> {
    let (tag, error) = (tag(adapter).await?, error.text());
    tracing::warn!("{tag} Auto-TTS failed: {error}");
    Ok(())
}

/// The files with the sound, the name that the first one should have, and what went wrong. An answer without a word to
/// speak gives nothing, and that is no error.
async fn attempt(
    adapter: &Live<'_>,
    text: &Live<'_>,
    path: &Live<'_>,
) -> Result<(Vec<String>, Option<String>, Option<String>)> {
    let mut asked = None;
    let work = async {
        let can_speak = adapter.other("tools.tts_tool:check_tts_requirements");
        if !can_speak.says("", ()).await? {
            let tag = tag(adapter).await?;
            tracing::warn!("{tag} Auto-TTS skipped: TTS provider requirements not met");
            let problem = "no text-to-speech provider is available".to_owned();
            return Ok((Vec::new(), Some(problem)));
        }
        let spoken: Value = adapter.call("prepare_tts_text", [text]).await?;
        if !is_true(&spoken) {
            let tag = tag(adapter).await?;
            tracing::debug!("{tag} Auto-TTS skipped: nothing speakable after markdown cleanup");
            return Ok((Vec::new(), None));
        }
        let app = adapter.part("platform").await?;
        let file: String = path.call("", [app]).await?;
        asked = Some(file.clone());
        let make = adapter.other("gateway.platforms.base_auto_tts:_synthesize");
        match method_in_thread(&make, "", json!([adapter, spoken, file])).await? {
            Some(files) => Ok(files.field::<Files>("").await?.items),
            None => Ok((Vec::new(), None)),
        }
    };
    let (files, error) = match caught(work.await)? {
        Ok(done) => done,
        Err(error) => {
            failed(adapter, &error).await?;
            let text = error.text();
            let text = if text.is_empty() {
                error.class_name().to_owned()
            } else {
                text
            };
            (Vec::new(), Some(text))
        }
    };
    Ok((files, asked, error))
}

/// Runs the speech engine. The caller does it in a thread of its own.
async fn synthesize(adapter: &Live<'_>, text: Value, path: Value) -> Result<Files> {
    let engine = adapter.other("tools.tts_tool:text_to_speech_tool");
    let about = json!({"text": text, "output_path": path});
    let answer: Value = engine.call_named("", (), about).await?;
    let answer: Value = adapter.function("json:loads", [answer]).await?;
    let get = |name: &str| answer.get(name).cloned().unwrap_or_default();
    if !answer.get("success").is_none_or(is_true) {
        let error = get("error");
        let error = if is_true(&error) {
            shown(&error)
        } else {
            "unknown tool error".to_owned()
        };
        let tag = tag(adapter).await?;
        tracing::warn!("{tag} Auto-TTS failed: {error}");
        return Ok(Tuple {
            items: (Vec::new(), Some(error)),
        });
    }
    let mut paths = members(&get("file_paths")).map_or_else(Vec::new, Vec::clone);
    if paths.is_empty() {
        paths.push(get("file_path"));
    }
    let paths = paths.iter().filter(|path| is_true(path)).map(shown);
    let files: Vec<_> = paths
        .filter(|path| std::path::Path::new(path).exists())
        .collect();
    let error = files.is_empty();
    let error = error.then(|| "the speech engine wrote no audio file".to_owned());
    Ok(Tuple {
        items: (files, error),
    })
}

/// Tells the chat once why the sound is missing. The next good one makes the text possible again.
async fn report(adapter: &Live<'_>, error: Option<String>) -> Result<()> {
    let source = adapter.given("source");
    let Some(source) = source.child("").await? else {
        return Ok(());
    };
    let chat = shown(&source.field("chat_id").await?);
    let told = kept(adapter, TOLD, "builtins:set").await?;
    let Some(error) = error else {
        return told.run("discard", [chat]).await;
    };
    if told.says("__contains__", [&chat]).await? {
        return Ok(());
    }
    told.run("add", [&chat]).await?;
    let sent = async {
        let reason = words(&error).collect::<Vec<_>>().join(" ");
        let hide = "gateway.platforms.base_auto_tts:redact_for_chat_egress";
        let reason: String = adapter.function(hide, [reason]).await?;
        let reason = &reason[..after_letters(&reason, 300)];
        let topic = "gateway.platforms.base_auto_tts:_thread_metadata_for_source";
        let topic: Option<Dict> = adapter.function(topic, [&source]).await?;
        let mut topic = topic.unwrap_or_default().0;
        topic.insert("_interim_send".to_owned(), true.into());
        let text = "gateway.voice.reply_failed";
        let text = translated(adapter, text, json!({"error": reason})).await?;
        let app = source.part("platform").await?;
        let about = json!({"metadata": topic, "logical_platform": app});
        match adapter
            .make_named("emit_warning", (&chat, text), about)
            .await?
        {
            Some(sent) => sent.is_on("success").await,
            None => Ok(true),
        }
    };
    match caught(sent.await)? {
        Ok(true) => Ok(()),
        // The next answer without sound tries it again.
        Ok(false) => told.run("discard", [chat]).await,
        Err(error) => {
            told.run("discard", [chat]).await?;
            let (tag, error) = (tag(adapter).await?, error.text());
            tracing::warn!("{tag} voice reply failure notice not delivered: {error}");
            Ok(())
        }
    }
}

/// Makes a voice message of Ogg with Opus from a sound file, with the program `ffmpeg`. `None` when that does not work.
async fn to_opus(
    path: &Live<'_>,
    bitrate: &str,
    seconds: Value,
    output: Option<String>,
) -> Result<Option<String>> {
    let program = path.other("shutil:which");
    let program: Option<String> = program.call("", ["ffmpeg"]).await?;
    let Some(program) = program.filter(|program| !program.is_empty()) else {
        return Ok(None);
    };
    let from: String = path.function("builtins:str", [path]).await?;
    let (output, is_same) = if let Some(output) = output {
        let full = path.other("os.path:abspath");
        let is_same =
            full.call::<String>("", [&from]).await? == full.call::<String>("", [&output]).await?;
        (output, is_same)
    } else {
        let new_file = path.other("tempfile:mkstemp");
        let about = json!({"prefix": "voice_transcode_", "suffix": ".ogg"});
        let made: Tuple<(i64, String)> = new_file.call_named("", (), about).await?;
        let (file, output) = made.items;
        path.other("os:close").run("", [file]).await?;
        (output, false)
    };
    // The program must not write over the file that it reads.
    let part = if is_same {
        format!("{output}.tmp.ogg")
    } else {
        output.clone()
    };
    let work = async {
        let command = json!([
            program,
            "-v",
            "error",
            "-y",
            "-i",
            from,
            "-acodec",
            "libopus",
            "-ac",
            "1",
            "-b:a",
            bitrate,
            "-vbr",
            "on",
            "-application",
            "voip",
            "-compression_level",
            "10",
            "-f",
            "ogg",
            part,
        ]);
        let about = json!({
            "capture_output": true, "timeout": seconds, "check": false,
            "stdin": path.other("subprocess:DEVNULL"),
        });
        let run = path.other("subprocess:run");
        let done = run.part_of_named("", [command], about).await?;
        let code: Value = done.field("returncode").await?;
        if code == 0 {
            let size = std::fs::metadata(&part).map_err(|error| HermesError::os(&error))?;
            if size.len() > 0 {
                if is_same {
                    std::fs::rename(&part, &output).map_err(|error| HermesError::os(&error))?;
                }
                return Ok(true);
            }
        }
        let said: Option<Bytes> = done.field("stderr").await?;
        let said = said.map_or_else(Vec::new, |Bytes(said)| said);
        let said = String::from_utf8_lossy(&said);
        let (code, said) = (shown(&code), first_letters(&said, 500));
        tracing::warn!("ffmpeg Ogg/Opus transcode of {from} failed (returncode={code}): {said}");
        Ok(false)
    };
    match caught(work.await)? {
        Ok(true) => return Ok(Some(output)),
        Ok(false) => {}
        Err(_) => tracing::warn!("voice transcode to Ogg/Opus failed for {from}"),
    }
    std::fs::remove_file(&part).ok();
    Ok(None)
}
