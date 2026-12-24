//! `speech.voice_mode_transcript` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `speech.voice_mode_transcript:_voice_config`
fn voice_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "speech.voice_mode_transcript:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let voice_cfg = world
                .call(
                    &world
                        .call(&load_config, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([text("voice"), NewDict::default().done()]),
                )
                .await?;
            return Ok(Flow::Return(
                if world
                    .is_instance(&voice_cfg, &world.name("builtins:dict")?)
                    .await?
                {
                    voice_cfg.clone()
                } else {
                    NewDict::default().done()
                },
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(NewDict::default().done())
    })
}

/// `speech.voice_mode_transcript:is_whisper_hallucination`
fn is_whisper_hallucination(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transcript = locals.take("transcript");
        let cleaned = world
            .call(
                &world.call(&transcript, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let first_2 = Val::Bool(!world.is_true(&cleaned).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        contains(
                            world,
                            &world
                                .look_up("speech.voice_mode_transcript:WHISPER_HALLUCINATIONS")
                                .await?,
                            &world
                                .call(&cleaned, "rstrip", Args::new([text(".!")]))
                                .await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &world
                                        .look_up(
                                            "speech.voice_mode_transcript:_HALLUCINATION_REPEAT_RE",
                                        )
                                        .await?,
                                    "match",
                                    Args::new([cleaned.clone()]),
                                )
                                .await?]),
                        )
                        .await?
                    }
                }
            }
        })
    })
}

/// `speech.voice_mode_transcript:_load_voice_stop_phrases`
fn load_voice_stop_phrases(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "speech.voice_mode_transcript:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut raw = world
                .call(
                    &call(
                        world,
                        "speech.voice_mode_transcript:_voice_config",
                        Args::default(),
                    )
                    .await?,
                    "get",
                    Args::new([
                        text("stop_phrases"),
                        world
                            .look_up("speech.voice_mode_transcript:DEFAULT_VOICE_STOP_PHRASES")
                            .await?,
                    ]),
                )
                .await?;
            if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
            {
                raw = list(vec![raw.clone()]);
            }
            if world
                .is_instance(
                    &raw,
                    &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                )
                .await?
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(world, &raw).await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let p = thing_5;
                                if !(world
                                    .is_instance(
                                        &p,
                                        &Val::tuple([
                                            world.name("builtins:str")?,
                                            world.name("builtins:int")?,
                                            world.name("builtins:float")?,
                                        ]),
                                    )
                                    .await?
                                    && world
                                        .is_true(
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([p.clone()]),
                                                    )
                                                    .await?,
                                                    "strip",
                                                    Args::default(),
                                                )
                                                .await?,
                                        )
                                        .await?)
                                {
                                    continue;
                                }
                                all_3.push(
                                    world
                                        .call(
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([p.clone()]),
                                                    )
                                                    .await?,
                                                    "strip",
                                                    Args::default(),
                                                )
                                                .await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                );
                            }
                            all_3
                        })]),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .look_up("speech.voice_mode_transcript:DEFAULT_VOICE_STOP_PHRASES")
            .await
    })
}

/// `speech.voice_mode_transcript:is_voice_stop_phrase`
fn is_voice_stop_phrase(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transcript = locals.take("transcript");
        let stop_phrases = locals.take("stop_phrases");
        let cleaned = if world.is_true(&transcript).await? {
            world
                .call(
                    &world
                        .call(
                            &world.call(&transcript, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "strip",
                    Args::new([text(".,!?;: \t\n\"'")]),
                )
                .await?
        } else {
            text("")
        };
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([cleaned.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &if stop_phrases.is_none() {
                            call(
                                world,
                                "speech.voice_mode_transcript:_load_voice_stop_phrases",
                                Args::default(),
                            )
                            .await?
                        } else {
                            stop_phrases.clone()
                        },
                        &cleaned,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `speech.voice_mode_transcript:_normalize_for_echo_compare`
fn normalize_for_echo_compare(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "re:sub",
                            Args::new([text("\\s+"), text(" "), text_.clone()]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await
    })
}

/// `speech.voice_mode_transcript:is_tts_echo`
fn is_tts_echo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transcript = locals.take("transcript");
        let spoken_text = locals.take("spoken_text");
        let threshold = locals.shared("threshold");
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "speech.voice_mode_transcript:_normalize_for_echo_compare",
                    Args::new([{
                        let first_1 = transcript.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                call(
                    world,
                    "speech.voice_mode_transcript:_normalize_for_echo_compare",
                    Args::new([{
                        let first_2 = spoken_text.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            ]),
        )
        .await?;
        let a = part_3;
        let b = part_4;
        if !world.is_true(&a).await? || !world.is_true(&b).await? {
            return Ok(Val::Bool(false));
        }
        let similar = world.closure(
            "speech.voice_mode_transcript:is_tts_echo.<locals>._similar",
            &[],
            is_tts_echo_similar,
            vec![
                Param {
                    name: "x",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "y",
                    kind: "",
                    default: None,
                },
            ],
            &[("threshold", &threshold)],
        );
        if world
            .is_true(
                &world
                    .call(&similar, "__call__", Args::new([a.clone(), b.clone()]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([a.clone()])).await?,
            &world
                .look_up("speech.voice_mode_transcript:MIN_FRAGMENT_LENGTH_FOR_ECHO")
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([a.clone()])).await?,
                &call(world, "builtins:len", Args::new([b.clone()])).await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_5 = false;
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:len", Args::new([b.clone()])).await?,
                            &call(world, "builtins:len", Args::new([a.clone()])).await?,
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let start = thing_8;
                if world
                    .is_true(
                        &world
                            .call(
                                &similar,
                                "__call__",
                                Args::new([
                                    a.clone(),
                                    item(
                                        world,
                                        &b,
                                        &slice(
                                            world,
                                            start.clone(),
                                            op(
                                                world,
                                                Op::Add,
                                                &start,
                                                &call(
                                                    world,
                                                    "builtins:len",
                                                    Args::new([a.clone()]),
                                                )
                                                .await?,
                                            )
                                            .await?,
                                            Val::None,
                                        )
                                        .await?,
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    found_5 = true;
                    break 'search_6;
                }
            }
            found_5
        }))
    })
}

/// `speech.voice_mode_transcript:is_tts_echo.<locals>._similar`
fn is_tts_echo_similar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        let y = locals.take("y");
        let threshold = locals.shared("threshold");
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "difflib:SequenceMatcher",
                            Args::new([Val::None, x.clone(), y.clone()]),
                        )
                        .await?,
                        "ratio",
                        Args::default(),
                    )
                    .await?,
                &threshold.get(),
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ))
    })
}

/// `speech.voice_mode_transcript:voice_stop_hint`
fn voice_stop_hint(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let phrases = call(
            world,
            "speech.voice_mode_transcript:_load_voice_stop_phrases",
            Args::default(),
        )
        .await?;
        Ok(if world.is_true(&phrases).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("Say \"");
                shown_1 +=
                    &shown(world, &item(world, &phrases, &Val::Int(0)).await?, ' ', "").await?;
                shown_1.push_str("\" to end the voice chat.");
                Val::from(shown_1)
            }
        } else {
            text("")
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("speech.voice_mode_transcript:_voice_config", voice_config),
    code!(
        "speech.voice_mode_transcript:is_whisper_hallucination",
        is_whisper_hallucination
    ),
    code!(
        "speech.voice_mode_transcript:_load_voice_stop_phrases",
        load_voice_stop_phrases
    ),
    code!(
        "speech.voice_mode_transcript:is_voice_stop_phrase",
        is_voice_stop_phrase
    ),
    code!(
        "speech.voice_mode_transcript:_normalize_for_echo_compare",
        normalize_for_echo_compare
    ),
    code!("speech.voice_mode_transcript:is_tts_echo", is_tts_echo),
    code!(
        "speech.voice_mode_transcript:is_tts_echo.<locals>._similar",
        is_tts_echo_similar
    ),
    code!(
        "speech.voice_mode_transcript:voice_stop_hint",
        voice_stop_hint
    ),
];
