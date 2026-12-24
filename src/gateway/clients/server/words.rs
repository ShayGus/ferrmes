//! Texts of the older server around a turn: the files of a message, the task that repairs a preview, the word that
//! ends a talk, and the mark of a turn that did not end.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::own;
use crate::gateway::{
    busy::NONE,
    commands::step::{Step, except, is_a},
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{HermesPath, Items, Plain, Tuple},
    },
};

const NOTE: &str = "tui_gateway.methods_prompt:_PREVIEW_RESTART_HISTORY_NOTE";
const REPAIR: &str = "tui_gateway.methods_prompt:_PREVIEW_RESTART_RULES";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.prompt_turn:_media_ref_notes",
        &[],
        |call, audio: Vec<String>, video: Vec<String>| notes(&audio, &video)
    ),
    plain!(
        "tui_gateway.prompt_turn:_media_ref_text",
        &[],
        |call, prompt: Value, audio: Vec<String>, video: Vec<String>| {
            let notes = notes(&audio, &video);
            match prompt.as_str().unwrap_or_default() {
                "" => format!("{notes}\n\nWhat's in this attachment?"),
                text => format!("{notes}\n\n{text}"),
            }
        }
    ),
    flow!("tui_gateway.prompt_turn:_route_turn_images", |call| async {
        route(&Live::argument(call, "agent")).await
    })
    .keeps(&["prompt"]),
    plain!(
        "tui_gateway.methods_prompt:_final_response_text",
        &[],
        |call, result: Plain| {
            let Plain(result) = result;
            match result.get("final_response") {
                Some(text) => text.clone(),
                None => str_of(&result).into(),
            }
        }
    ),
    plain!(
        "tui_gateway.methods_prompt:_preview_restart_prompt",
        &[NOTE, REPAIR],
        |call, url: String, cwd: String, context: String, has_history: bool| {
            let folder = if cwd.is_empty() { "(unknown)" } else { &cwd };
            let mut lines = vec![
                "The desktop preview pane cannot load a local server URL.".to_owned(),
                format!("Preview URL: {}", strip(&url)),
                format!("Current working directory: {folder}"),
            ];
            if !context.is_empty() {
                lines.push(format!("Preview console:\n{context}"));
            }
            if has_history {
                lines.push(call.need(NOTE)?);
            }
            let Items(rules): Items<String> = call.need(REPAIR)?;
            lines.extend(rules);
            lines.retain(|line| !line.is_empty());
            lines.join("\n")
        }
    ),
    flow!(
        "tui_gateway.methods_prompt:_validated_preview_cwd",
        |call, cwd: String| async {
            if cwd.is_empty() {
                return Ok(String::new());
            }
            let any = Live::argument(call, "cwd");
            let find = async {
                let folder: String = any.function("os.path:expanduser", [cwd]).await?;
                any.function::<String>("os.path:abspath", [folder]).await
            };
            match find.await {
                Err(error)
                    if is_a(&any, &error, &["builtins:OSError", "builtins:ValueError"]).await? =>
                {
                    Ok(String::new())
                }
                folder => {
                    let folder = folder?;
                    let is_folder = Path::new(&folder).is_dir();
                    Ok(Some(folder).filter(|_| is_folder).unwrap_or_default())
                }
            }
        }
    ),
    flow!(
        "tui_gateway.methods_prompt:_consume_typed_stop_phrase",
        |call, text: Value, emit: bool| async {
            let Value::String(text) = text else {
                return Ok(false);
            };
            let any = Live::name(call, "tui_gateway.server:logger");
            let chat: Value = call.get("sid").ok_or_else(for_python)?;
            let talks = own(&any, "_session_voice_enabled");
            if !talks.part_of("", [&chat]).await?.is_true().await? {
                return Ok(false);
            }
            let is_stop = async {
                let is_stop = any.other("speech.voice_mode_transcript:is_voice_stop_phrase");
                is_stop.part_of("", [text]).await?.is_true().await
            };
            match except(is_stop.await)? {
                Ok(true) => {}
                Ok(false) => return Ok(false),
                Err(error) => {
                    // Settings that nobody can read never take a message away.
                    let line = "typed stop-phrase check failed; submitting the text";
                    any.call_named::<()>("debug", [line], json!({"exc_info": error}))
                        .await?;
                    return Ok(false);
                }
            }
            let both = json!({"stop_loop": true, "stop_tts": true});
            own(&any, "_end_session_voice_chat")
                .call_named::<Value>("", [chat], both)
                .await?;
            if emit {
                let event = json!({"stop_phrase": true, "typed": true});
                own(&any, "_voice_emit")
                    .call::<Value>("", ("voice.transcript", event))
                    .await?;
            }
            let line = "prompt.submit: typed stop phrase — voice chat ended";
            any.call::<()>("info", [line]).await?;
            Ok(true)
        }
    ),
    plain!("tui_gateway.turn_marker:_marker_path", &[], |call| {
        let home: Option<HermesPath> = call.get("home");
        let home = match home {
            Some(HermesPath { path }) => path,
            None => PathBuf::from(call.get::<String>("home")?),
        };
        HermesPath {
            path: home.join("desktop/interrupted_turns.json"),
        }
    }),
    flow!("tui_gateway.turn_marker:_store", |call| async {
        let path = Live::argument(call, "path");
        let entries = path.given("entries");
        if !entries.is_true().await? {
            return path
                .call_named("unlink", NONE, json!({"missing_ok": true}))
                .await;
        }
        let named = json!({"indent": null, "mode": 0o600});
        path.other("tui_gateway.turn_marker:atomic_json_write")
            .call_named::<()>("", (&path, entries), named)
            .await
    }),
    flow!(
        "tui_gateway.turn_marker:marker_writer_state",
        |call, entry: Value| async {
            // The mark proves that a turn began. It does not prove that its program is gone.
            let program = entry.get("writer_pid").and_then(Value::as_i64);
            let Some(program) = program.filter(|program| *program > 0) else {
                return Ok("unknown");
            };
            let any = Live::name(call, "hermes_cli.active_sessions:_pid_liveness");
            let lives = any.call::<Value>("", (program, entry.get("writer_start_time")));
            Ok(match except(lives.await)? {
                Ok(Value::Null) | Err(_) => "unknown",
                Ok(lives) if is_true(&lives) => "alive",
                Ok(_) => "dead",
            })
        }
    ),
];

/// Lines with the paths of the sounds and videos that the model cannot take itself. The agent can use a tool for them.
fn notes(audio: &[String], video: &[String]) -> String {
    let audio = audio
        .iter()
        .map(|path| format!("[The user attached an audio file at: {path}]"));
    let video = video
        .iter()
        .map(|path| format!("[The user attached a video at: {path}]"));
    audio.chain(video).collect::<Vec<_>>().join("\n")
}

/// How the model gets each kind of file: `native` in the message, or `text` with its path.
struct Ways {
    image: String,
    audio: String,
    video: String,
}

impl Ways {
    fn text() -> Self {
        let text = || "text".to_owned();
        Self {
            image: text(),
            audio: text(),
            video: text(),
        }
    }

    async fn of(agent: &Live<'_>, ways: &mut Self) -> Step<()> {
        let Tuple {
            items: (provider, model),
        }: Tuple<(Value, Value)> = own(agent, "_active_image_routing_identity")
            .call("", [agent])
            .await?;
        let settings = agent.other("hermes_cli.config:load_config");
        let settings = settings.part_of("", NONE).await?;
        let or_empty = |value: Option<Value>| match value {
            Some(value) if is_true(&value) => value,
            _ => "".into(),
        };
        let wanted = or_empty(agent.known_field("requested_provider").await?);
        let api = or_empty(agent.known_field("api_mode").await?);
        ways.image = agent
            .other("agent.image_routing:decide_image_input_mode")
            .call_named(
                "",
                (&provider, &model, &settings),
                json!({"requested_provider": wanted}),
            )
            .await?;
        let decide = agent.other("agent.media_input:decide_media_input_mode");
        let named = json!({"requested_provider": wanted, "api_mode": api});
        for (kind, way) in [("audio", &mut ways.audio), ("video", &mut ways.video)] {
            let known = (kind, &provider, &model, &settings);
            *way = decide.call_named("", known, named.clone()).await?;
        }
        if api == "codex_app_server" {
            *ways = Self::text();
        }
        Ok(())
    }
}

/// A line for the error output of the program.
async fn report(any: &Live<'_>, line: String) -> Step<()> {
    let named = json!({"file": any.other("sys:stderr")});
    any.other("builtins:print")
        .call_named("", [line], named)
        .await
}

/// The files of one kind, first those that go into the message, and then those with only their path.
fn sort(files: Vec<String>, way: &str) -> (Vec<String>, Vec<String>) {
    if way == "native" {
        (files, Vec::new())
    } else {
        (Vec::new(), files)
    }
}

/// The message of a turn with its files: parts of the message for the kinds that the model takes, and paths for the
/// others.
async fn route(agent: &Live<'_>) -> Step<Value> {
    let prompt = agent.given("prompt");
    let split = agent.other("agent.media_input:split_media_paths");
    let Tuple {
        items: (images, audio, video),
    }: Tuple<(Vec<String>, Vec<String>, Vec<String>)> =
        split.call("", [agent.given("attachments")]).await?;
    let mut ways = Ways::text();
    if let Err(error) = except(Ways::of(agent, &mut ways).await)? {
        let line = format!(
            "[tui_gateway] image_routing decision failed, defaulting to text: {}",
            error.text()
        );
        report(agent, line).await?;
    }
    let with_paths = |text: Value, images: &[String]| {
        let build = agent.other("tui_gateway.session_history:_build_image_ref_message");
        let images = images.to_vec();
        async move { build.call::<Value>("", (text, images)).await }
    };
    let (native_images, text_images) = sort(images.clone(), &ways.image);
    let (native_audio, text_audio) = sort(audio.clone(), &ways.audio);
    let (native_video, text_video) = sort(video.clone(), &ways.video);
    if [&native_images, &native_audio, &native_video]
        .iter()
        .any(|files| !files.is_empty())
    {
        let attach = async {
            let text = if text_audio.is_empty() && text_video.is_empty() {
                json!(prompt)
            } else {
                own(agent, "_media_ref_text")
                    .call("", (&prompt, &text_audio, &text_video))
                    .await?
            };
            let named = json!({
                "audio_paths": native_audio, "video_paths": native_video,
                "video_audio": ways.audio == "native",
            });
            let built = agent
                .other("agent.media_input:build_native_media_parts")
                .part_of_named("", (text, &native_images), named)
                .await?;
            let Items(skipped): Items<Tuple<(String, String)>> = built.value(1).await?;
            for Tuple {
                items: (path, reason),
            } in &skipped
            {
                let line = format!("[tui_gateway] native attachment skipped ({reason}): {path}");
                report(agent, line).await?;
            }
            let of_kind = |files: &[String]| -> Vec<String> {
                let paths = skipped.iter().map(|skipped| &skipped.items.0);
                paths.filter(|path| files.contains(path)).cloned().collect()
            };
            let notes = notes(&of_kind(&native_audio), &of_kind(&native_video));
            let parts = built.item(0).await?.ok_or_else(for_python)?;
            if !notes.is_empty() && parts.is_true().await? {
                let text: String = first_text(&parts).await?;
                put_text(&parts, format!("{notes}\n\n{text}").into()).await?;
            }
            for index in 0..parts.length().await? {
                let part = parts.item(index).await?.ok_or_else(for_python)?;
                if part.call::<Value>("get", ["type"]).await? == "text" {
                    continue;
                }
                if !text_images.is_empty() {
                    let text: Value = first_text(&parts).await?;
                    put_text(&parts, with_paths(text, &text_images).await?).await?;
                }
                return Ok(Some(json!(parts)));
            }
            Ok(None)
        };
        match except(attach.await)? {
            Ok(Some(parts)) => return Ok(parts),
            Ok(None) => {}
            Err(error) => {
                let line = format!(
                    "[tui_gateway] native attach failed, falling back to text: {}",
                    error.text()
                );
                report(agent, line).await?;
            }
        }
    }
    let text = if audio.is_empty() && video.is_empty() {
        json!(prompt)
    } else {
        own(agent, "_media_ref_text")
            .call("", (&prompt, audio, video))
            .await?
    };
    if images.is_empty() {
        return Ok(text);
    }
    with_paths(text, &images).await
}

async fn first_text<T: serde::de::DeserializeOwned>(parts: &Live<'_>) -> Step<T> {
    let first = parts.item(0).await?.ok_or_else(for_python)?;
    first.call("__getitem__", ["text"]).await
}

async fn put_text(parts: &Live<'_>, text: Value) -> Step<()> {
    let part = Map::from_iter([
        ("type".to_owned(), Value::from("text")),
        ("text".to_owned(), text),
    ]);
    parts.call("__setitem__", (0, part)).await
}
