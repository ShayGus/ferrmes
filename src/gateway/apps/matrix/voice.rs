//! Voice messages in Matrix. An app can send the name of the bot in a second message after the voice message. So a
//! voice message without the name is kept for a short time, until the same person names the bot.

use serde_json::{Map, Value, json};

use super::HERE;
use crate::gateway::{
    apps::things::fields,
    commands::{
        function,
        loose::{Float, whole},
        step::{Step, except, new, wrong},
    },
    python::{number, strip},
    rules::{
        Rule,
        live::Live,
        values::{Bytes, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.matrix.voice_mention:has_voice_marker",
        &[],
        |call| Some(has_mark(&call.get("content")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.matrix.voice_mention:is_voice_event",
        &[],
        |call| {
            let content: Map<String, Value> = call.get("content")?;
            let is_sound = content.get("msgtype").is_some_and(|kind| kind == "m.audio");
            Some((is_sound && has_mark(&content)).into())
        },
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices._prune",
        |call| { forget_old(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.pending",
        |call| {
            let key = person(&call.get("room_id")?, &call.get("sender")?);
            has_some(&Live::argument(&call, "self"), &key).await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.mark",
        |call| {
            let me = Live::argument(&call, "self");
            me.field::<Value>("_next_seq").await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.begin",
        |call| {
            let key = person(&call.get("room_id")?, &call.get("sender")?);
            let me = Live::argument(&call, "self");
            async {
                let number: u64 = me.field("_next_seq").await?;
                let gate = me
                    .other(&format!("{FILE}VoiceGate"))
                    .part_of("", [number])
                    .await?;
                me.set("_next_seq", number + 1).await?;
                let gates = me
                    .part_of("_inflight.setdefault", (&key, json!([])))
                    .await?;
                gates.call::<Value>("append", [&gate]).await?;
                Step::Ok(json!(gate))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.release",
        |call| {
            let key = person(&call.get("room_id")?, &call.get("sender")?);
            let (me, gate) = (Live::argument(&call, "self"), Live::argument(&call, "gate"));
            async {
                gate.call::<Value>("done.set", ()).await?;
                let gates = me.make("_inflight.get", [&key]).await?;
                if let Some(gates) = gates
                    && gates.call("__contains__", [&gate]).await?
                {
                    gates.call::<Value>("remove", [&gate]).await?;
                    if gates.length().await? == 0 {
                        me.call::<Value>("_inflight.pop", [&key]).await?;
                        me.call::<Value>("_floor.pop", (&key, Value::Null)).await?;
                    }
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.settle",
        |call| {
            let key = person(&call.get("room_id")?, &call.get("sender")?);
            settle(&Live::argument(&call, "self"), &key).await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.park",
        |call| {
            let key = person(&call.get("room_id")?, &call.get("sender")?);
            park(&Live::argument(&call, "self"), &key).await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.claim",
        |call| {
            let key = person(&call.get("room_id")?, &call.get("sender")?);
            let before: i64 = call.get("before")?;
            claim(&Live::argument(&call, "self"), &key, before).await
        }
    ),
    function!("plugins.platforms.matrix.adapter:_run_media_tool", |call| {
        let any = Live::argument(&call, "cmd");
        let named = json!({
            "capture_output": true, "text": any.given("text"), "timeout": any.given("timeout"),
            "stdin": any.other("subprocess:DEVNULL"), "check": false,
        });
        any.other(&format!("{HERE}subprocess.run"))
            .part_of_named("", [&any], named)
            .await
            .map(|done| json!(done))
    }),
    function!(
        "plugins.platforms.matrix.adapter:_matrix_voice_metadata_for_file",
        |call| { measure(&Live::argument(&call, "path")).await }
    ),
];

const FILE: &str = "plugins.platforms.matrix.voice_mention:";
/// How long a voice message is kept, in seconds.
const TIME_TO_CLAIM: f64 = 120.0;
/// How long the name of the bot waits for a voice message that is not ready.
const TIME_TO_SETTLE: tokio::time::Duration = tokio::time::Duration::from_secs(5);
/// How many voice messages of one person are kept in a room.
const MOST: usize = 4;

/// The mark that makes a sound a voice message.
fn has_mark(content: &Map<String, Value>) -> bool {
    content
        .get("org.matrix.msc3245.voice")
        .is_some_and(|mark| !mark.is_null())
}

fn person(room: &Value, sender: &Value) -> Value {
    json!({"$tuple": [room, sender]})
}

async fn now(me: &Live<'_>) -> Step<f64> {
    let now: Float = me.function(&format!("{FILE}time.monotonic"), ()).await?;
    Ok(now.0)
}

/// When each kept voice message of a person came, and its number.
async fn kept(voices: &Live<'_>) -> Step<Vec<(f64, i64)>> {
    let read = new("operator:itemgetter", (0, 1), json!({}));
    let all = new("builtins:map", (read, voices), json!({}));
    let all: Vec<Tuple<(Float, i64)>> = voices.function("builtins:list", [all]).await?;
    Ok(all
        .into_iter()
        .map(|voice| (voice.items.0.0, voice.items.1))
        .collect())
}

async fn forget_old(me: &Live<'_>) -> Step<()> {
    let oldest = now(me).await? - TIME_TO_CLAIM;
    let all = me.part("_parked").await?;
    let left = me.other("builtins:dict").part_of("", ()).await?;
    for key in me.function::<Vec<Value>>("builtins:list", [&all]).await? {
        let voices = all.part_of("get", [&key]).await?;
        let mut young = Vec::new();
        for (index, voice) in kept(&voices).await?.into_iter().enumerate() {
            if voice.0 >= oldest {
                young.push(voices.item(index).await?);
            }
        }
        if !young.is_empty() {
            left.put("", key, young).await?;
        }
    }
    me.set("_parked", left).await
}

async fn has_some(me: &Live<'_>, key: &Value) -> Step<bool> {
    if me.call("_inflight.__contains__", [key]).await? {
        return Ok(true);
    }
    let oldest = now(me).await? - TIME_TO_CLAIM;
    let Some(voices) = me.make("_parked.get", [key]).await? else {
        return Ok(false);
    };
    let voices = kept(&voices).await?;
    Ok(voices.iter().any(|voice| voice.0 >= oldest))
}

/// Waits a short time until each voice message of a person is kept or dropped.
async fn settle(me: &Live<'_>, key: &Value) -> Step<()> {
    let Some(gates) = me.make("_inflight.get", [key]).await? else {
        return Ok(());
    };
    let end = tokio::time::Instant::now() + TIME_TO_SETTLE;
    let gates = me.other("builtins:tuple").part_of("", [gates]).await?;
    for index in 0..gates.length().await? {
        let gate = gates.item(index).await?.ok_or_else(|| wrong("gate"))?;
        let left = end.saturating_duration_since(tokio::time::Instant::now());
        let wait = gate.later("done.wait", ()).await?;
        let named = json!({"timeout": left.as_secs_f64()});
        let done = me
            .other("asyncio:wait_for")
            .call_named::<Value>("", [wait], named)
            .await;
        match done {
            Err(error) if error.is("builtins:TimeoutError") => return Ok(()),
            done => done?,
        };
    }
    Ok(())
}

async fn park(me: &Live<'_>, key: &Value) -> Step<()> {
    let number: i64 = me.given("gate").field("seq").await?;
    let last: i64 = me.call("_floor.get", (key, -1)).await?;
    if number <= last {
        // The person already named the bot for a newer voice message.
        return Ok(());
    }
    me.call::<Value>("_prune", ()).await?;
    let voices = me.part_of("_parked.setdefault", (key, json!([]))).await?;
    let message = Tuple {
        items: (
            me.given("event_id"),
            me.given("content"),
            me.given("relates_to"),
        ),
    };
    let place = kept(&voices)
        .await?
        .iter()
        .filter(|voice| voice.1 <= number)
        .count();
    let voice = Tuple {
        items: (now(me).await?, number, message),
    };
    voices.call::<Value>("insert", (place, voice)).await?;
    for _ in MOST..voices.length().await? {
        voices.call::<Value>("pop", [0]).await?;
    }
    Ok(())
}

/// Gives the newest voice message that came before the name of the bot, and forgets the older ones.
async fn claim(me: &Live<'_>, key: &Value, before: i64) -> Step<Option<Value>> {
    me.call::<Value>("_prune", ()).await?;
    let Some(voices) = me.make("_parked.get", [key]).await? else {
        return Ok(None);
    };
    let kept = kept(&voices).await?;
    let Some(place) = kept.iter().rposition(|voice| voice.1 < before) else {
        return Ok(None);
    };
    let number = kept[place].1;
    let voice = voices.item(place).await?.ok_or_else(|| wrong("voice"))?;
    let message = voice.item(2).await?;
    for _ in 0..=place {
        voices.call::<Value>("pop", [0]).await?;
    }
    if voices.length().await? == 0 {
        me.call::<Value>("_parked.pop", [key]).await?;
    }
    if me.call("_inflight.__contains__", [key]).await? {
        let last: i64 = me.call("_floor.get", (key, -1)).await?;
        me.put("_floor", key, last.max(number)).await?;
    }
    Ok(message.map(|message| json!(message)))
}

/// The length and the form of a voice message. Without the programs of ffmpeg it is empty.
async fn measure(any: &Live<'_>) -> Step<Value> {
    let path: String = any.function("builtins:str", [any]).await?;
    let mut about = Map::new();
    let which = format!("{HERE}shutil.which");
    let run = any.other(&format!("{HERE}_run_media_tool"));
    let program: Option<String> = any.function(&which, ["ffprobe"]).await?;
    if let Some(program) = program.filter(|program| !program.is_empty()) {
        let args = json!([[
            program,
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            path
        ]]);
        let work = async {
            let done = run
                .part_of_named("", args, json!({"timeout": 10, "text": true}))
                .await?;
            let [code, text] = &fields(&done, &["returncode", "stdout"]).await?[..] else {
                return Ok(None);
            };
            let text = strip(text.as_str().unwrap_or_default());
            if *code != 0 || text.is_empty() {
                return Ok(None);
            }
            number(&text.into())
                .map(Some)
                .ok_or_else(|| wrong("duration"))
        };
        match except(work.await)? {
            Ok(Some(seconds)) if seconds > 0.0 => {
                let time = whole(&(seconds * 1000.0).into());
                about.insert("duration".to_owned(), time.into());
            }
            Ok(_) => {}
            Err(error) => tracing::debug!(
                "Matrix: failed to probe voice duration for {path}: {}",
                error.text()
            ),
        }
    }
    let program: Option<String> = any.function(&which, ["ffmpeg"]).await?;
    if let Some(program) = program.filter(|program| !program.is_empty()) {
        let args = json!([[
            program, "-v", "error", "-i", path, "-ac", "1", "-ar", "8000", "-f", "s16le", "-"
        ]]);
        let work = async {
            let done = run.part_of_named("", args, json!({"timeout": 15})).await?;
            let code: Value = done.field("returncode").await?;
            let sound: Option<Bytes> = done.field("stdout").await?;
            Step::Ok(sound.filter(|_| code == 0))
        };
        match except(work.await)? {
            Ok(Some(sound)) if !sound.0.is_empty() && sound.0.len().is_multiple_of(2) => {
                about.insert("waveform".to_owned(), form(&sound.0).into());
            }
            Ok(_) => {}
            Err(error) => tracing::debug!(
                "Matrix: failed to build voice waveform for {path}: {}",
                error.text()
            ),
        }
    }
    Ok(about.into())
}

/// The loudness of 30 parts of a sound, each from 0 to 1024.
fn form(sound: &[u8]) -> Vec<i64> {
    const PARTS: usize = 30;
    let samples: Vec<u16> = sound
        .as_chunks()
        .0
        .iter()
        .map(|sample| i16::from_le_bytes(*sample).unsigned_abs())
        .collect();
    let count = samples.len();
    (0..PARTS)
        .map(|part| {
            let start = part * count / PARTS;
            let end = ((part + 1) * count / PARTS).max(start + 1);
            let loudest = samples[start..end].iter().max().copied();
            let loudness = f64::from(loudest.unwrap_or_default()) / 32767.0 * 1024.0;
            whole(&loudness.into()).min(1024)
        })
        .collect()
}
