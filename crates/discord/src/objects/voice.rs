//! The bot in a voice channel, what it plays there, and what it hears.

use super::{bot::counter, id_of, no_method, not_made, same};
use crate::{
    model::{Channel, Id},
    voice::{
        audio::{self, CHANNELS, SAMPLE_RATE},
        client::VoiceClient,
        mixer::{Gains, Mixer, Stream},
        play::{File, Source, Volume},
        receiver::Receiver,
    },
};
use ferrmes_objects::{Args, Error, Key, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use std::{
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

const SOURCE: &str = "discord:AudioSource";
const RECEIVER: &str = "plugins.platforms.discord.voice.receiver:VoiceReceiver";
const MIXER: &str = "plugins.platforms.discord.voice_mixer:VoiceMixer";
const STREAM: &str = "plugins.platforms.discord.voice_mixer:StreamSpeechChild";

pub const NAMES: Names = &[
    (
        "discord:VoiceClient",
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    (
        SOURCE,
        Native::Class {
            bases: &[],
            make: not_made,
        },
    ),
    ("discord.player:AudioSource", Native::Same(SOURCE)),
    (
        "discord:FFmpegPCMAudio",
        Native::Class {
            bases: &[SOURCE],
            make: open_file,
        },
    ),
    (
        "discord:PCMVolumeTransformer",
        Native::Class {
            bases: &[SOURCE],
            make: |args, _| {
                Box::pin(async move {
                    let source = source_of(args.need(0, "original")?)?;
                    let volume = args.get(1, "volume").and_then(Val::number).unwrap_or(1.0);
                    let class = "discord:PCMVolumeTransformer";
                    let source = Arc::new(Volume { source, volume });
                    Ok(Val::object(Sound { class, source }))
                })
            },
        },
    ),
    (
        MIXER,
        Native::Class {
            bases: &[SOURCE],
            make: |args, _| {
                Box::pin(async move {
                    let usual = Gains::default();
                    let gain =
                        |name, usual| args.named(name).and_then(Val::number).unwrap_or(usual);
                    let gains = Gains {
                        ambient: gain("ambient_gain", usual.ambient),
                        duck: gain("duck_gain", usual.duck),
                        speech: gain("speech_gain", usual.speech),
                    };
                    let release = count(args.named("duck_release_ms")).unwrap_or(400);
                    Ok(Val::object(MixerObject(Arc::new(Mixer::new(
                        gains, release,
                    )))))
                })
            },
        },
    ),
    (
        STREAM,
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    let gain = args.named("gain").and_then(Val::number).unwrap_or(1.0);
                    let fade = count(args.named("fade_in_ms")).unwrap_or(40);
                    let stream = Stream::new(args.text(0, "name")?, gain, fade);
                    Ok(Val::object(StreamObject(Arc::new(stream))))
                })
            },
        },
    ),
    (
        "plugins.platforms.discord.voice_mixer:decode_to_pcm",
        Native::Function(|args, world| {
            Box::pin(async move {
                let limit = args.named("timeout").and_then(Val::number).unwrap_or(30.0);
                let sound = decode(world, &args.need(0, "path")?.to_text(), limit).await?;
                Ok(sound.filter(|sound| !sound.is_empty()).into())
            })
        }),
    ),
    (
        "plugins.platforms.discord.voice_mixer:synth_ambient_pcm",
        Native::Function(|args, _| {
            Box::pin(async move {
                let seconds = args.get(0, "seconds").and_then(Val::number);
                Ok(audio::ambient(seconds.unwrap_or(4.0)).into())
            })
        }),
    ),
    (
        RECEIVER,
        Native::Class {
            bases: &[],
            make: new_receiver,
        },
    ),
    (
        "plugins.platforms.discord.voice.receiver:VoiceReceiver.pcm_to_wav",
        Native::Function(|args, world| {
            Box::pin(async move {
                let sound = args.need(0, "pcm_data")?.bytes().unwrap_or_default();
                to_wav(world, sound, args.text(1, "output_path")?).await?;
                Ok(Val::None)
            })
        }),
    ),
];

fn count(value: Option<&Val>) -> Option<u32> {
    u32::try_from(value?.int()?).ok()
}

/// The program `ffmpeg`, where Hermes finds it.
async fn ffmpeg(world: &World) -> Result<String> {
    let find = "plugins.platforms.discord.ffmpeg_utils:resolve_ffmpeg_executable";
    let find = world.look_up(find).await?;
    Ok(world.run(&find, Args::default()).await?.to_text())
}

/// The sound of a file as Discord needs it. `None` when `ffmpeg` cannot read it.
async fn decode(world: &World, file: &str, limit: f64) -> Result<Option<Vec<u8>>> {
    let done = Command::new(ffmpeg(world).await?)
        .args(["-y", "-loglevel", "error", "-i", file, "-f", "s16le"])
        .args([
            "-ar",
            &SAMPLE_RATE.to_string(),
            "-ac",
            &CHANNELS.to_string(),
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let done = match timeout(crate::seconds(limit), done).await {
        Ok(Ok(done)) => done,
        Ok(Err(error)) => {
            tracing::warn!("decode_to_pcm failed for {file}: {error}");
            return Ok(None);
        }
        Err(_) => {
            tracing::warn!("decode_to_pcm failed for {file}: no end after {limit} seconds");
            return Ok(None);
        }
    };
    if done.status.success() {
        return Ok(Some(done.stdout));
    }
    let said: String = String::from_utf8_lossy(&done.stderr)
        .chars()
        .take(200)
        .collect();
    tracing::warn!("ffmpeg decode failed for {file} ({}): {said}", done.status);
    Ok(None)
}

/// Writes what somebody said into a file for the program that makes text from it: one ear, 16,000 samples in a second.
async fn to_wav(world: &World, sound: &[u8], file: &str) -> Result<()> {
    let program = ffmpeg(world).await?;
    let wrong = |error: std::io::Error| Error::new("builtins:OSError", error.to_string());
    let mut child = Command::new(&program)
        .args(["-y", "-loglevel", "error", "-f", "s16le"])
        .args([
            "-ar",
            &SAMPLE_RATE.to_string(),
            "-ac",
            &CHANNELS.to_string(),
            "-i",
            "pipe:0",
        ])
        .args(["-ar", "16000", "-ac", "1", file])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(wrong)?;
    let input = child.stdin.take();
    let work = async {
        if let Some(mut input) = input
            && let Err(error) = input.write_all(sound).await
        {
            // The program ended early. Its own error says more.
            tracing::debug!("ffmpeg does not read any more: {error}");
        }
        child.wait_with_output().await
    };
    let limit = Duration::from_secs(10);
    let done = timeout(limit, work).await.map_err(|_| {
        let text = format!(
            "Command '{program}' timed out after {} seconds",
            limit.as_secs()
        );
        Error::new("subprocess:TimeoutExpired", text)
    })?;
    let done = done.map_err(wrong)?;
    if done.status.success() {
        return Ok(());
    }
    let code = done.status.code().unwrap_or(-1);
    let text = format!("Command '{program}' returned non-zero exit status {code}.");
    Err(Error::new("subprocess:CalledProcessError", text).with("stderr", done.stderr))
}

fn open_file(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let program = args.named("executable").map(Val::to_text);
        let options = args.named("options").map(Val::to_text).unwrap_or_default();
        let options: Vec<&str> = options.split_whitespace().collect();
        let program = program.as_deref().unwrap_or("ffmpeg");
        let file = File::open(program, &args.need(0, "source")?.to_text(), &options);
        let file = file.map_err(|error| {
            let text = format!("{program} was not found or cannot start: {error}");
            Error::new("discord.errors:ClientException", text)
        })?;
        Ok(Val::object(Sound {
            class: "discord:FFmpegPCMAudio",
            source: Arc::new(file),
        }))
    })
}

/// What the bot can play.
struct Sound {
    class: &'static str,
    source: Arc<dyn Source>,
}

impl Object for Sound {
    fn class(&self) -> &str {
        self.class
    }
}

fn source_of(value: &Val) -> Result<Arc<dyn Source>> {
    if let Some(sound) = value.as_object::<Sound>() {
        return Ok(Arc::clone(&sound.source));
    }
    if let Some(mixer) = value.as_object::<MixerObject>() {
        return Ok(Arc::clone(&mixer.0) as Arc<dyn Source>);
    }
    let class = value
        .class()
        .rsplit(':')
        .next()
        .unwrap_or_default()
        .to_owned();
    let text = format!("source must be an AudioSource not {class}");
    Err(Error::new("builtins:TypeError", text))
}

struct MixerObject(Arc<Mixer>);

impl Object for MixerObject {
    fn class(&self) -> &'static str {
        MIXER
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "speech_active").then(|| self.0.is_speaking().into())
    }

    fn has(&self, name: &str) -> bool {
        [
            "set_ambient",
            "play_speech",
            "attach_speech_stream",
            "stop_speech",
            "read",
            "cleanup",
            "is_opus",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let gain = args.named("gain").and_then(Val::number);
            match name {
                "set_ambient" => {
                    let sound = args.get(0, "pcm").and_then(Val::bytes);
                    self.0.set_ambient(sound, gain);
                }
                "play_speech" => {
                    let sound = args.get(0, "pcm").and_then(Val::bytes);
                    let fade = count(args.named("fade_in_ms")).unwrap_or(40);
                    self.0.play_speech(sound.unwrap_or_default(), gain, fade);
                }
                "attach_speech_stream" => {
                    let stream = args.need(0, "child")?.as_object::<StreamObject>();
                    let wrong = || Error::new("builtins:TypeError", "child is no speech stream");
                    self.0.attach(&stream.ok_or_else(wrong)?.0);
                }
                "stop_speech" => self.0.stop_speech(),
                "read" => return Ok(self.0.read().into()),
                "cleanup" => self.0.cleanup(),
                "is_opus" => return Ok(false.into()),
                _ => return no_method(MIXER, name),
            }
            Ok(Val::None)
        })
    }
}

struct StreamObject(Arc<Stream>);

impl Object for StreamObject {
    fn class(&self) -> &'static str {
        STREAM
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "name" => self.0.name.as_str().into(),
            "gain" => self.0.gain.into(),
            "is_speech" => true.into(),
            "buffered_bytes" => self.0.waiting().into(),
            "finished" => self.0.is_finished().into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["feed", "end", "clear"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "feed" => {
                    let sound = args.get(0, "pcm").and_then(Val::bytes);
                    self.0.feed(sound.unwrap_or_default());
                }
                "end" => self.0.end(),
                "clear" => self.0.clear(),
                _ => return no_method(STREAM, name),
            }
            Ok(Val::None)
        })
    }
}

impl Object for VoiceClient {
    fn class(&self) -> &'static str {
        "discord:VoiceClient"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "channel" => same(&self.channel()),
            "guild" => self.channel().guild().as_ref().map(same).into(),
            "user" => self.core()?.own_user().as_ref().map(same).into(),
            "_connection" => Val::object(Keeper),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "is_connected",
            "is_playing",
            "play",
            "stop",
            "move_to",
            "disconnect",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "is_connected" => Self::is_connected(&self).into(),
                "is_playing" => Self::is_playing(&self).into(),
                "play" => {
                    let source = source_of(args.need(0, "source")?)?;
                    let after = args.named("after").cloned();
                    let world = world.clone();
                    let after = move |error: Option<String>| {
                        if let Some(after) = after {
                            let near = world.clone();
                            let work =
                                async move { near.run(&after, Args::new([error.into()])).await };
                            world.start_on_loop(work);
                        }
                    };
                    Self::play(&self, source, Box::new(after)).await?;
                    Val::None
                }
                "stop" => {
                    Self::stop(&self);
                    Val::None
                }
                "move_to" => {
                    let wrong = || Error::new("builtins:TypeError", "channel is no voice channel");
                    let channel = args.need(0, "channel")?.as_object::<Channel>();
                    let channel = channel.ok_or_else(wrong)?;
                    world.later(async move {
                        Self::move_to(&self, &channel).await;
                        Ok(Val::None)
                    })
                }
                "disconnect" => world.later(async move {
                    Self::disconnect(&self).await;
                    Ok(Val::None)
                }),
                _ => return no_method("VoiceClient", name),
            })
        })
    }
}

/// `voice_client._connection`. Hermes sends a silent packet through it from time to time. songbird does this itself
/// every five seconds.
struct Keeper;

impl Object for Keeper {
    fn class(&self) -> &'static str {
        "discord.voice_state:VoiceConnectionState"
    }

    fn has(&self, name: &str) -> bool {
        name == "send_packet"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "send_packet" {
                return Ok(Val::None);
            }
            no_method("VoiceConnectionState", name)
        })
    }
}

/// `VoiceReceiver`
struct Hears {
    client: Arc<VoiceClient>,
    receiver: Arc<Receiver>,
    /// Hermes takes this lock while it reads the fields. Each field here is a copy, so nothing else needs it.
    lock: Val,
}

fn new_receiver(args: Args, world: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let wrong = || Error::new("builtins:TypeError", "voice_client is no voice client");
        let client = args.need(0, "voice_client")?.as_object::<VoiceClient>();
        let client = client.ok_or_else(wrong)?;
        let people = args.get(1, "allowed_user_ids").cloned().unwrap_or_default();
        let allowed = move |id: Id| match &people {
            Val::Set(people) => {
                let people = people.items();
                people.is_empty() || people.contains_key(&Key::from(id.to_string()))
            }
            _ => true,
        };
        let make_lock = world.look_up("threading:Lock").await?;
        Ok(Val::object(Hears {
            client,
            receiver: Arc::new(Receiver::new(Box::new(allowed))),
            lock: world.run(&make_lock, Args::default()).await?,
        }))
    })
}

fn speech(all: Vec<(Id, Vec<u8>)>) -> Val {
    all.into_iter()
        .map(|(speaker, sound)| Val::tuple([speaker.into(), sound.into()]))
        .collect()
}

impl Object for Hears {
    fn class(&self) -> &'static str {
        RECEIVER
    }

    fn get(&self, name: &str) -> Option<Val> {
        let receiver = &self.receiver;
        Some(match name {
            "_running" => receiver.is_running().into(),
            "_paused" => receiver.is_paused().into(),
            "_lock" => self.lock.clone(),
            "_last_packet_time" => {
                let last = receiver.last_packets().into_iter();
                last.map(|(stream, at)| (stream, Val::from(counter(at.into()))))
                    .collect()
            }
            "_ssrc_to_user" => {
                let speakers = receiver.speakers().into_iter();
                speakers
                    .map(|(stream, id)| (stream, Val::from(id)))
                    .collect()
            }
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "start",
            "stop",
            "pause",
            "resume",
            "map_ssrc",
            "refresh_credentials",
            "check_silence",
            "drain_pending",
            "flush_pending",
            "discard_pending",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let receiver = &self.receiver;
            match name {
                "start" => {
                    self.client.give_sound_to(Some(Arc::clone(receiver)));
                    tracing::info!("VoiceReceiver started");
                }
                "stop" => {
                    self.client.give_sound_to(None);
                    receiver.stop();
                }
                "pause" => receiver.pause(),
                "resume" => receiver.resume(),
                "map_ssrc" => {
                    let stream = count(args.get(0, "ssrc")).unwrap_or_default();
                    receiver.name_speaker(stream, id_of(args.need(1, "user_id")?)?);
                }
                // songbird always has the keys of now.
                "refresh_credentials" => {}
                "check_silence" => return Ok(speech(receiver.after_silence(Instant::now()))),
                "drain_pending" => return Ok(speech(receiver.take_all())),
                "flush_pending" => return Ok(speech(receiver.flush())),
                "discard_pending" => receiver.discard(),
                _ => return no_method(RECEIVER, name),
            }
            Ok(Val::None)
        })
    }
}

/// `channel.connect()`
pub fn connect(channel: Arc<Channel>, world: &World) -> Val {
    world.later(async move { Ok(same(&VoiceClient::connect(&channel).await?)) })
}
