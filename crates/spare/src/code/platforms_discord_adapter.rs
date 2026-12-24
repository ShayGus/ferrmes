//! `plugins.platforms.discord.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.discord.adapter:DiscordAdapter._process_voice_input`
fn discord_adapter_process_voice_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let guild_id = locals.take("guild_id");
        let user_id = locals.take("user_id");
        let pcm_data = locals.take("pcm_data");
        let captured_for = locals.take("captured_for");
        let is_whisper_hallucination = world
            .look_up("speech.voice_mode_transcript:is_whisper_hallucination")
            .await?;
        let tmp_f = call(
            world,
            "tempfile:NamedTemporaryFile",
            Args::default()
                .with("suffix", text(".wav"))
                .with("prefix", text("vc_listen_"))
                .with("delete", Val::Bool(false)),
        )
        .await?;
        let wav_path = world.get(&tmp_f, "name").await?;
        world.call(&tmp_f, "close", Args::default()).await?;
        let mut done_1 = block(async {
world.wait(call(world, "asyncio:to_thread", Args::new([world.get(&world.look_up("plugins.platforms.discord.adapter:VoiceReceiver").await?, "pcm_to_wav").await?, pcm_data.clone(), wav_path.clone()])).await?).await?;
let transcribe_audio = world.look_up("speech.transcription.transcriber:transcribe_audio").await?;
let result = world.wait(call(world, "asyncio:to_thread", Args::new([transcribe_audio.clone(), wav_path.clone()])).await?).await?;
if !(world.is_true(&world.call(&result, "get", Args::new([text("success")])).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let transcript = world.call(&world.call(&result, "get", Args::new([text("transcript"), text("")])).await?, "strip", Args::default()).await?;
if !world.is_true(&transcript).await? || world.is_true(&world.call(&is_whisper_hallucination, "__call__", Args::new([transcript.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
world.call(&world.look_up("plugins.platforms.discord.adapter:logger").await?, "info", Args::new([text("Voice input from user %d (%d chars)"), user_id.clone(), call(world, "builtins:len", Args::new([transcript.clone()])).await?])).await?;
if !equal(world, &world.call(&call(world, "builtins:getattr", Args::new([this.clone(), text("_voice_text_channels"), NewDict::default().done()])).await?, "get", Args::new([guild_id.clone()])).await?, &captured_for).await? {
world.call(&world.look_up("plugins.platforms.discord.adapter:logger").await?, "info", Args::new([text("Dropping voice input from user %d: binding moved during transcription"), user_id.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
if world.is_true(&world.get(&this, "_voice_input_callback").await?).await? {
world.wait(world.call(&this, "_voice_input_callback", Args::default().with("guild_id", guild_id.clone()).with("user_id", user_id.clone()).with("transcript", transcript.clone())).await?).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    let mut ff_err = call(
                        world,
                        "builtins:getattr",
                        Args::new([e.clone(), text("stderr"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&ff_err).await? {
                        if world
                            .is_instance(&ff_err, &world.name("builtins:bytes")?)
                            .await?
                        {
                            ff_err = world
                                .call(
                                    &ff_err,
                                    "decode",
                                    Args::new([text("utf-8"), text("replace")]),
                                )
                                .await?;
                        }
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.discord.adapter:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("Voice input processing failed: %s (ffmpeg: %s)"),
                                    e.clone(),
                                    world.call(&ff_err, "strip", Args::default()).await?,
                                ])
                                .with("exc_info", error_2.clone()),
                            )
                            .await?;
                    } else {
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.discord.adapter:logger")
                                    .await?,
                                "warning",
                                Args::new([text("Voice input processing failed: %s"), e.clone()])
                                    .with("exc_info", error_2.clone()),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_3 = block(async {
            let mut done_4 = block(async {
                call(world, "os:unlink", Args::new([wav_path.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                    done_4 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_4? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.discord.adapter:DiscordAdapter._process_voice_input",
    discord_adapter_process_voice_input
)];
