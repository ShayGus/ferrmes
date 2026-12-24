//! The live voice of Grok in a voice channel: a microphone from what people say there, a speaker through the mixer, and
//! who speaks. `gateway.voice_realtime.calls` owns the call itself.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    id,
    tasks::{inner, is_on, log, set_all},
};
use crate::{
    commands::{
        function,
        loose::Float,
        step::{Step, except, new},
    },
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner as inside},
        values::{Bytes, Truth, Tuple},
    },
};

const SPEAKER: &str = "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.open_speaker.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let lock = me.made_by("threading:Lock", ()).await?;
                let empty = || json!({});
                set_all(
                    &me,
                    &[
                        ("_adapter", json!(me.given("adapter"))),
                        ("_mics", empty()),
                        ("last_speaker", empty()),
                        ("_utterance_audio", empty()),
                        ("_audio_lock", json!(lock)),
                        ("_drain_errors", new("builtins:set", (), empty())),
                    ],
                )
                .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.open_mic",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let make = "plugins.platforms.discord.voice.grok_audio:DiscordMicBridge";
                let mic = me.other(make).part_of("", [me.given("on_frame")]).await?;
                me.put("_mics", me.given("guild_id"), &mic).await?;
                Step::Ok(mic)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.open_speaker",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let adapter = me.part("_adapter").await?;
                let gain: Value = adapter
                    .call("_voice_fx_cfg.get", ("speech_gain", 1.0))
                    .await?;
                let Float(gain) = me.function("builtins:float", [gain]).await?;
                let known = json!({"adapter": adapter, "guild_id": me.given("guild_id")});
                let mixer = inner(&me, SPEAKER, known, &[]).await?;
                me.other("plugins.platforms.discord.voice.grok_audio:MixerPlayoutSink")
                    .part_of_named("", [mixer], json!({"gain": gain}))
                    .await
            }
            .await
        }
    ),
    inside!(SPEAKER, |call| async {
        let server = [Live::argument(call, "guild_id")];
        Live::argument(call, "adapter")
            .make("_voice_mixers.get", server)
            .await
    }),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.forget",
        |call| {
            let me = Live::argument(&call, "self");
            let server: Value = call.get("guild_id")?;
            async {
                for field in ["_mics", "last_speaker"] {
                    me.call::<IgnoredAny>(&format!("{field}.pop"), (&server, None::<()>))
                        .await?;
                }
                let drop_sound =
                    me.call::<IgnoredAny>("_utterance_audio.pop", (&server, None::<()>));
                me.hold("_audio_lock", drop_sound).await?;
                me.call::<IgnoredAny>("_drain_errors.discard", [&server])
                    .await
                    .map(drop)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.feed",
        |call| {
            let me = Live::argument(&call, "self");
            let server: Value = call.get("guild_id")?;
            async {
                let Some(mic) = me.make("_mics.get", [&server]).await? else {
                    return Ok(());
                };
                let Err(error) = except(feed(&me, &server, &mic).await)? else {
                    return Ok(());
                };
                let known: bool = me.call("_drain_errors.__contains__", [&server]).await?;
                if known {
                    return Ok(());
                }
                me.call::<IgnoredAny>("_drain_errors.add", [&server])
                    .await?;
                let text = format!("Grok Voice drain failed (guild={server}); keep listening");
                log(&me, "warning", &text, &error).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.utterance_started",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let forget = me.put("_utterance_audio", me.given("guild_id"), json!({}));
                me.hold("_audio_lock", forget).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.utterance_speaker",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let server = me.given("guild_id");
                let read = async {
                    match me.make("_utterance_audio.get", [&server]).await? {
                        Some(counts) => {
                            counts
                                .function("builtins:list", [counts.part_of("items", ()).await?])
                                .await
                        }
                        None => Ok(Vec::new()),
                    }
                };
                let counts: Vec<Tuple<(Value, u64)>> = me.hold("_audio_lock", read).await?;
                // The first of those who said the most, as `max` of Python.
                let most = counts.iter().rev().max_by_key(|count| count.items.1);
                match most {
                    Some(most) => Ok(most.items.0.clone()),
                    None => me.call::<Value>("speaker_id", [server]).await,
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.speaker_id",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let server = me.given("guild_id");
                let last: Value = me.call("last_speaker.get", [&server]).await?;
                if is_true(&last) {
                    return me.function("builtins:int", [last]).await;
                }
                let source: Value = me.call("_adapter._voice_sources.get", [&server]).await?;
                let user = source.get("user_id").filter(|user| is_true(user)).cloned();
                let user = user.unwrap_or_else(|| 0.into());
                let user = me.function::<Value>("builtins:int", [user]).await;
                Step::Ok(except(user)?.unwrap_or_else(|_| 0.into()))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.human_count",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let info: Value = me
                    .call("_adapter.get_voice_channel_info", [me.given("guild_id")])
                    .await?;
                let members = info["members"].as_array().into_iter().flatten();
                Step::Ok(members.filter(|member| !is_true(&member["is_bot"])).count())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.bot_name",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let user = match me.child("_adapter._client").await? {
                    Some(client) if client.is_true().await? => client.child("user").await?,
                    _ => None,
                };
                if let Some(user) = user {
                    for field in ["display_name", "name"] {
                        let name: Option<Value> = user.known_field(field).await?;
                        if let Some(name) = name.filter(is_true) {
                            return Ok(name);
                        }
                    }
                }
                Step::Ok("".into())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.touch",
        |call| {
            Live::argument(&call, "self")
                .call::<IgnoredAny>(
                    "_adapter._reset_voice_timeout",
                    [Live::argument(&call, "guild_id")],
                )
                .await
                .map(drop)
        }
    ),
    flow!(
        "plugins.platforms.discord.voice.grok_voice:DiscordVoiceCallTransport.post_line",
        |call, guild_id: Value, text: String| async {
            let me = Live::argument(call, "self");
            let place: Value = me
                .call("_adapter._voice_text_channels.get", [&guild_id])
                .await?;
            let client = me.child("_adapter._client").await?;
            let (true, Some(client)) = (is_true(&place), client) else {
                return Ok(());
            };
            let post = async {
                let Some(channel) = client.make("get_channel", [&place]).await? else {
                    return Ok(());
                };
                let text = text
                    .replace("@everyone", "@\u{200b}everyone")
                    .replace("@here", "@\u{200b}here");
                let text: String = text.chars().take(2000).collect();
                channel.call::<IgnoredAny>("send", [text]).await.map(drop)
            };
            if let Err(error) = except(post.await)? {
                log(&me, "debug", "Grok Voice line post failed", &error).await?;
            }
            Step::Ok(())
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:mix_pcm16",
        |call| {
            let chunks: Vec<Option<Bytes>> = call.get("chunks")?;
            let chunks: Vec<Vec<u8>> = chunks.into_iter().flatten().map(|chunk| chunk.0).collect();
            Step::Ok(Bytes(mix(&chunks)))
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:downsample_48k_stereo_to_16k_mono",
        |call| {
            let Bytes(sound) = call.get("pcm")?;
            let (sound, rest) = to_microphone(&sound);
            Step::Ok(Tuple {
                items: (Bytes(sound), Bytes(rest)),
            })
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:upsample_24k_mono_to_48k_stereo",
        |call| {
            let Bytes(sound) = call.get("pcm")?;
            Step::Ok(Bytes(from_speech(&sound)))
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:DiscordMicBridge.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            let fields = [
                ("_on_frame", json!(me.given("on_frame"))),
                ("_carry", json!(Bytes(Vec::new()))),
                ("_closed", false.into()),
            ];
            set_all(&me, &fields).await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:DiscordMicBridge.feed",
        |call| {
            let me = Live::argument(&call, "self");
            let chunks: Vec<Option<Bytes>> = call.get("chunks")?;
            async {
                if is_on(&me, "_closed").await? {
                    return Ok(());
                }
                let chunks: Vec<_> = chunks.into_iter().flatten().map(|chunk| chunk.0).collect();
                let mixed = mix(&chunks);
                if mixed.is_empty() {
                    return Ok(());
                }
                let Bytes(mut sound) = me.field("_carry").await?;
                sound.extend(mixed);
                let (frame, rest) = to_microphone(&sound);
                me.set("_carry", Bytes(rest)).await?;
                if !frame.is_empty() {
                    me.call::<IgnoredAny>("_on_frame", [Bytes(frame)]).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:DiscordMicBridge.close",
        |call| {
            let me = Live::argument(&call, "self");
            let fields = [
                ("_closed", true.into()),
                ("_carry", json!(Bytes(Vec::new()))),
            ];
            set_all(&me, &fields).await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:MixerPlayoutSink.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let Float(gain) = me.function("builtins:float", [me.given("gain")]).await?;
                let fields = [
                    ("_mixer_getter", json!(me.given("mixer_getter"))),
                    ("_gain", gain.into()),
                    ("_child", Value::Null),
                ];
                set_all(&me, &fields).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:MixerPlayoutSink.write",
        |call| {
            let me = Live::argument(&call, "self");
            let Bytes(chunk) = call.get("chunk")?;
            async {
                let Some(mixer) = me.make("_mixer_getter", ()).await? else {
                    return Ok(());
                };
                let known = match me.child("_child").await? {
                    Some(known) if !is_on(&known, "finished").await? => Some(known),
                    _ => None,
                };
                let child = if let Some(known) = known {
                    known
                } else {
                    let make = "plugins.platforms.discord.voice.grok_audio:StreamSpeechChild";
                    let gain: Value = me.field("_gain").await?;
                    let child = me
                        .other(make)
                        .part_of_named("", ["realtime-speech"], json!({"gain": gain}))
                        .await?;
                    me.set("_child", &child).await?;
                    child
                };
                child
                    .call::<IgnoredAny>("feed", [Bytes(from_speech(&chunk))])
                    .await?;
                mixer
                    .call::<IgnoredAny>("attach_speech_stream", [child])
                    .await
                    .map(drop)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:MixerPlayoutSink.clear",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                if let Some(child) = me.child("_child").await? {
                    child.call::<IgnoredAny>("clear", ()).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:MixerPlayoutSink.pending",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                match me.child("_child").await? {
                    Some(child) => Ok(child.field::<u64>("buffered_bytes").await? > 0),
                    None => Step::Ok(false),
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:MixerPlayoutSink.set_active",
        |_call| Step::Ok(())
    ),
    function!(
        "plugins.platforms.discord.voice.grok_audio:MixerPlayoutSink.close",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let child = me.child("_child").await?;
                me.set("_child", Value::Null).await?;
                if let Some(child) = child {
                    child.call::<IgnoredAny>("end", ()).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
];

/// Gives what people said since the last time to the microphone.
async fn feed(me: &Live<'_>, server: &Value, mic: &Live<'_>) -> Step<()> {
    let adapter = me.part("_adapter").await?;
    let guild = match adapter.child("_client").await? {
        Some(client) => client.make("get_guild", [server]).await?,
        None => None,
    };
    let all: Vec<Tuple<(Value, Bytes)>> = me.given("receiver").call("drain_pending", ()).await?;
    let mut heard = Vec::new();
    for Tuple { items } in all {
        let named = json!({"guild": guild, "is_dm": false});
        let speaker = id(Some(&items.0));
        let is_allowed: Truth = adapter
            .call_named("_is_allowed_user", [speaker], named)
            .await?;
        if is_allowed.0 {
            heard.push(items);
        }
    }
    let Some((most, _)) = heard.iter().rev().max_by_key(|(_, sound)| sound.0.len()) else {
        return Ok(());
    };
    me.put("last_speaker", server, most).await?;
    let count = async {
        let counts = me
            .part_of("_utterance_audio.setdefault", (server, Map::new()))
            .await?;
        for (speaker, sound) in &heard {
            let before: u64 = counts.call("get", (speaker, 0)).await?;
            let now = before + u64::try_from(sound.0.len()).unwrap_or_default();
            counts.put("", speaker, now).await?;
        }
        Step::Ok(())
    };
    me.hold("_audio_lock", count).await?;
    let sounds: Vec<Bytes> = heard.into_iter().map(|(_, sound)| sound).collect();
    mic.call::<IgnoredAny>("feed", [sounds]).await.map(drop)
}

fn samples(sound: &[u8]) -> impl Iterator<Item = i16> + '_ {
    let (pairs, _) = sound.as_chunks::<2>();
    pairs.iter().map(|pair| i16::from_le_bytes(*pair))
}

fn bytes(samples: impl IntoIterator<Item = i16>) -> Vec<u8> {
    samples.into_iter().flat_map(i16::to_le_bytes).collect()
}

/// A sample without the part after the point.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the part after the point goes away"
)]
const fn whole(sample: f32) -> i16 {
    sample as i16
}

/// The sum of what people say at the same time. All pieces end now, so a short piece belongs to the end.
fn mix(pieces: &[Vec<u8>]) -> Vec<u8> {
    let pieces: Vec<Vec<i16>> = pieces
        .iter()
        .map(|piece| samples(piece).collect())
        .collect();
    let longest = pieces.iter().map(Vec::len).max().unwrap_or_default();
    let mut sum = vec![0_i32; longest];
    for piece in &pieces {
        for (total, sample) in sum[longest - piece.len()..].iter_mut().zip(piece) {
            *total += i32::from(*sample);
        }
    }
    bytes(sum.into_iter().map(|total| {
        let end = if total < 0 { i16::MIN } else { i16::MAX };
        i16::try_from(total).unwrap_or(end)
    }))
}

/// Sound of Discord for a microphone: one ear, 16,000 samples in a second. The second part is the rest for next time.
fn to_microphone(sound: &[u8]) -> (Vec<u8>, Vec<u8>) {
    // Three samples of both ears become one sample.
    let (groups, rest) = sound.as_chunks::<12>();
    let sound = groups.iter().map(|group| {
        let both: Vec<f32> = samples(group).map(f32::from).collect();
        let (ears, _) = both.as_chunks::<2>();
        let sum: f32 = ears.iter().map(|[left, right]| (left + right) / 2.0).sum();
        whole(sum / 3.0)
    });
    (bytes(sound), rest.to_vec())
}

/// Speech with one ear and 24,000 samples in a second, for Discord. Between two samples comes the middle of them.
fn from_speech(sound: &[u8]) -> Vec<u8> {
    let speech: Vec<f32> = samples(sound).map(f32::from).collect();
    let next = speech.iter().skip(1).chain(speech.last());
    let sound = speech.iter().zip(next).flat_map(|(this, next)| {
        let middle = whole(f32::midpoint(*this, *next));
        [whole(*this), whole(*this), middle, middle]
    });
    bytes(sound)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(samples: &[i16]) -> Vec<u8> {
        bytes(samples.iter().copied())
    }

    /// The numbers are from `voice/grok_audio.py` of Hermes.
    #[test]
    fn people_who_speak_together_are_one_sound() {
        let short = sound(&[30000, -30000]);
        let long = sound(&[1, 2, 10000, -10000]);
        assert_eq!(mix(&[short, long]), sound(&[1, 2, 32767, -32768]));
        assert_eq!(mix(&[]), [] as [u8; 0]);
    }

    #[test]
    fn a_microphone_hears_the_middle_of_three_samples() {
        let mut both = sound(&[3, 6, 9, 12, 15, 19, -7, -8, -9, -10, -11, -14]);
        both.extend([1, 2, 3]);
        assert_eq!(to_microphone(&both), (sound(&[10, -9]), vec![1, 2, 3]));
    }

    #[test]
    fn speech_gets_samples_in_the_middle() {
        assert_eq!(
            from_speech(&sound(&[10, 21, -5])),
            sound(&[10, 10, 15, 15, 21, 21, 8, 8, -5, -5, -5, -5])
        );
        assert_eq!(from_speech(&[1]), [] as [u8; 0]);
    }
}
