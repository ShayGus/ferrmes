//! Voice messages that Hermes wrote down already. The gateway can see one voice message more than once, and the speech
//! engine costs money, so the gateway keeps the last texts.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Read as _},
};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::Clip;
use crate::gateway::{
    delivery::{Result, objects::shown, values::is_true},
    rules::{
        Rule,
        live::Live,
        values::{Bytes, Tuple},
    },
};

/// The texts that the search for the name of the bot in a group made, by profile and by content.
const HEARD: &str = "gateway.run_inbound_transcription:_GATE_TRANSCRIPTS";
/// The texts of messages that came while the agent worked, by message and by content.
const HANDED_OFF: &str = "gateway.run_inbound_transcription:_HANDED_OFF";
const LOCK: &str = "gateway.run_inbound_transcription:_GATE_TRANSCRIPTS_LOCK";
const MOST: &str = "gateway.run_inbound_transcription:_GATE_TRANSCRIPTS_MAX";
const KEY: &str = "gateway.run_inbound_transcription:_gate_key";
const MESSAGE_KEY: &str = "gateway.run_inbound_transcription:_echo_key";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_inbound_transcription:_dedupe_audio_paths",
        &[],
        |_call, audio_paths: Vec<String>| only_once(audio_paths)
    ),
    plain!(
        "gateway.run_inbound_transcription:_clip_digest",
        &[],
        |_call, path: String| digest(&path).ok().map(Bytes)
    ),
    flow!(KEY, &[], |call, path: String| async {
        let Ok(digest) = digest(&path) else {
            return Ok(None);
        };
        let home: Value = Live::name(call, "hermes_constants:hermes_home_key")
            .call("", ())
            .await?;
        Ok(Some(Tuple {
            items: (home, Bytes(digest)),
        }))
    }),
    flow!(
        "gateway.run_inbound_transcription:remember_gate_transcript",
        &[],
        |call, path: Value| async {
            let heard = Live::name(call, HEARD);
            let Some(key) = heard.made_by(KEY, [path]).await? else {
                return Ok(());
            };
            let keep = async {
                heard
                    .run("__setitem__", (key, heard.given("transcript")))
                    .await?;
                shorten(&heard).await
            };
            heard.other(LOCK).hold("", keep).await
        }
    ),
    flow!(
        "gateway.run_inbound_transcription:_take_gate_transcript",
        &[],
        |call, path: Value| async {
            let heard = Live::name(call, HEARD);
            if !heard.is_true().await? {
                return Ok(Value::Null);
            }
            let Some(key) = heard.made_by(KEY, [path]).await? else {
                return Ok(Value::Null);
            };
            heard
                .other(LOCK)
                .hold("", heard.call("pop", (key, ())))
                .await
        }
    ),
    flow!(MESSAGE_KEY, &[], |call, path: Value| async {
        let event = Live::argument(call, "event");
        let number: Option<Value> = event.known_field("message_id").await?;
        let (Some(source), Some(number)) = (event.child("source").await?, number.filter(is_true))
        else {
            return Ok(None);
        };
        let key: Option<Tuple<(Value, Value)>> = event.function(KEY, [path]).await?;
        let Some(Tuple {
            items: (home, digest),
        }) = key
        else {
            return Ok(None);
        };
        let app: Option<Value> = source.known_field("platform.value").await?;
        let chat = shown(&source.field("chat_id").await?);
        Ok(Some(Tuple {
            items: (home, app, chat, shown(&number), digest),
        }))
    }),
    flow!(
        "gateway.run_inbound_transcription:hand_prepared_voice_to_turn",
        &[],
        |call| async { hand_over(&Live::argument(call, "event")).await }
    ),
    flow!(
        "gateway.run_inbound_transcription:take_handed_off_clips",
        &[],
        |call, paths: Vec<String>| async { take(&Live::argument(call, "event"), paths).await }
    ),
];

fn digest(path: &str) -> io::Result<Vec<u8>> {
    let (mut file, mut hash) = (File::open(path)?, Sha256::new());
    let mut part = vec![0; 1 << 16];
    loop {
        let size = file.read(&mut part)?;
        if size == 0 {
            return Ok(hash.finalize().to_vec());
        }
        hash.update(&part[..size]);
    }
}

/// The files without those that are there twice. One voice message can come as two files with the same content.
fn only_once(paths: Vec<String>) -> Vec<String> {
    let mut known = HashSet::new();
    let paths: Vec<String> = paths
        .into_iter()
        .filter(|path| known.insert(path.clone()))
        .collect();
    let size = |path: &String| fs::metadata(path).ok().map(|file| file.len());
    let sizes: Vec<_> = paths.iter().map(size).collect();
    let mut counts = HashMap::new();
    for size in sizes.iter().flatten() {
        *counts.entry(*size).or_insert(0) += 1;
    }
    let mut contents = HashSet::new();
    let is_new = |(path, size): &(String, Option<u64>)| {
        // Only files of the same size can have the same content. A file that nobody can read stays.
        if !size.is_some_and(|size| counts[&size] > 1) {
            return true;
        }
        let is_new = digest(path).is_ok_and(|digest| !contents.insert(digest));
        if is_new {
            tracing::info!("Skipping duplicate audio attachment before STT: {path}");
        }
        !is_new
    };
    let paths = paths.into_iter().zip(sizes).filter(is_new);
    paths.map(|(path, _)| path).collect()
}

/// Takes the oldest entries out of a list that is too long.
async fn shorten(list: &Live<'_>) -> Result<()> {
    let most: usize = list.other(MOST).field("").await?;
    while list.length().await? > most {
        list.run_named("popitem", (), json!({ "last": false }))
            .await?;
    }
    Ok(())
}

/// Gives the texts of a message that came during a turn to the turn that this message starts later.
async fn hand_over(event: &Live<'_>) -> Result<()> {
    let clips = event.child("_gateway_pending_stt_clips").await?;
    let clips = clips_of(clips.as_ref()).await?;
    let mut told: Vec<Value> = Vec::new();
    if let Some(list) = event.child("_gateway_pending_stt_shown").await? {
        told = event.function("builtins:list", [list]).await?;
    }
    let texts = clips
        .into_iter()
        .filter_map(|(path, clip)| Some((path, clip.items.0?)));
    let mut records = Vec::new();
    for (index, (path, text)) in texts.enumerate() {
        if let Some(key) = event.made_by(MESSAGE_KEY, (event, path)).await? {
            let is_told = told.contains(&index.into());
            records.push((
                key,
                Tuple {
                    items: (text, is_told),
                },
            ));
        }
    }
    let list = event.other(HANDED_OFF);
    let keep = async {
        for record in records {
            list.run("__setitem__", record).await?;
            shorten(&list).await?;
        }
        Ok(())
    };
    event.other(LOCK).hold("", keep).await
}

/// The texts for these files of a message, and whether the chat saw them. The gateway gives each text only once.
async fn take(event: &Live<'_>, paths: Vec<String>) -> Result<Map<String, Value>> {
    let list = event.other(HANDED_OFF);
    let mut found = Map::new();
    if !list.is_true().await? {
        return Ok(found);
    }
    let mut keys = Vec::new();
    for path in paths {
        if let Some(key) = event.made_by(MESSAGE_KEY, (event, &path)).await? {
            keys.push((path, key));
        }
    }
    let search = async {
        for (path, key) in &keys {
            let text: Value = list.call("get", [key]).await?;
            if !text.is_null() {
                found.insert(path.clone(), text);
            }
        }
        for (_, key) in keys.iter().filter(|(path, _)| found.contains_key(path)) {
            list.run("pop", (key, ())).await?;
        }
        Ok(())
    };
    event.other(LOCK).hold("", search).await?;
    Ok(found)
}

/// The files and their texts in a list of Python.
pub(super) async fn clips_of(list: Option<&Live<'_>>) -> Result<Vec<(String, Clip)>> {
    let Some(list) = list else {
        return Ok(Vec::new());
    };
    let items = list.part_of("items", ()).await?;
    let items: Vec<Tuple<(String, Clip)>> = list.function("builtins:list", [items]).await?;
    Ok(items.into_iter().map(|item| item.items).collect())
}
