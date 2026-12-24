//! `agent.media_input` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.media_input:_coerce_mode`
fn coerce_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mode = if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(
                    &world.call(&raw, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        Ok(
            if contains(
                world,
                &world.look_up("agent.media_input:_VALID_MODES").await?,
                &mode,
            )
            .await?
            {
                mode.clone()
            } else {
                text("auto")
            },
        )
    })
}

/// `agent.media_input:_main_scoped_cfg`
fn main_scoped_cfg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let provider = locals.shared("provider");
        let model = locals.take("model");
        let requested_provider = locals.take("requested_provider");
        let canonical_provider = world
            .look_up("agent.image_routing:_canonical_provider")
            .await?;
        let model_cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&cfg, "get", Args::new([text("model")])).await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?)
            || !({
                let mut found_1 = false;
                let mut each_3 =
                    Each::of(world, &Val::tuple([text("supports_audio"), text("audio")])).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let k = thing_4;
                    if (contains(world, &model_cfg, &k).await?) {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(cfg.clone());
        }
        let normalize_model_for_provider = Shared::of(
            world
                .look_up("hermes_cli.model_normalize:normalize_model_for_provider")
                .await?,
        );
        let main_model = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = world
                            .call(&model_cfg, "get", Args::new([text("default")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let main_provider = Shared::of(
            world
                .call(
                    &canonical_provider,
                    "__call__",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = world
                                .call(&model_cfg, "get", Args::new([text("provider")]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?]),
                )
                .await?,
        );
        let norm = world.closure(
            "agent.media_input:_main_scoped_cfg.<locals>._norm",
            &[],
            main_scoped_cfg_norm,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[
                ("main_provider", &main_provider),
                (
                    "normalize_model_for_provider",
                    &normalize_model_for_provider,
                ),
                ("provider", &provider),
            ],
        );
        let same_model = Val::Bool(
            !world.is_true(&main_model).await?
                || (equal(
                    world,
                    &world
                        .call(&norm, "__call__", Args::new([main_model.clone()]))
                        .await?,
                    &world
                        .call(
                            &norm,
                            "__call__",
                            Args::new([{
                                let first_7 = model.clone();
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                )
                .await?),
        );
        let same_provider = Val::Bool(
            !world.is_true(&main_provider.get()).await?
                || (contains(
                    world,
                    &set(world, {
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(
                            world,
                            &Val::tuple([provider.get(), requested_provider.clone()]),
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let p = thing_10;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_8.push(
                                world
                                    .call(&canonical_provider, "__call__", Args::new([p.clone()]))
                                    .await?,
                            );
                        }
                        all_8
                    })
                    .await?,
                    &main_provider.get(),
                )
                .await?),
        );
        if world.is_true(&same_model).await? && world.is_true(&same_provider).await? {
            return Ok(cfg.clone());
        }
        Ok({
            let new_11 = NewDict::default();
            new_11.all(&cfg, world).await?;
            new_11.put(text("model"), {
                let new_12 = NewDict::default();
                let mut each_13 = Each::of(
                    world,
                    &world.call(&model_cfg, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let [part_15, part_16] = unpack(world, &thing_14).await?;
                    let k = part_15;
                    let v = part_16;
                    if !(!contains(
                        world,
                        &Val::tuple([text("supports_audio"), text("audio")]),
                        &k,
                    )
                    .await?)
                    {
                        continue;
                    }
                    new_12.put(k.clone(), v.clone());
                }
                new_12.done()
            });
            new_11.done()
        })
    })
}

/// `agent.media_input:_main_scoped_cfg.<locals>._norm`
fn main_scoped_cfg_norm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let main_provider = locals.shared("main_provider");
        let normalize_model_for_provider = locals.shared("normalize_model_for_provider");
        let provider = locals.shared("provider");
        world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = world
                                .call(
                                    &normalize_model_for_provider.get(),
                                    "__call__",
                                    Args::new([name.clone(), {
                                        let first_2 = main_provider.get();
                                        if world.is_true(&first_2).await? {
                                            first_2
                                        } else {
                                            provider.get()
                                        }
                                    }]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                name.clone()
                            }
                        },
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

/// `agent.media_input:lookup_supports_audio`
fn lookup_supports_audio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let model = locals.take("model");
        let cfg = locals.take("cfg");
        let requested_provider = locals.take("requested_provider");
        let ir = world.look_up("agent.image_routing").await?;
        let override_ = world
            .call(
                &ir,
                "_supports_vision_override",
                Args::new([
                    call(
                        world,
                        "agent.media_input:_main_scoped_cfg",
                        Args::new([
                            cfg.clone(),
                            provider.clone(),
                            model.clone(),
                            requested_provider.clone(),
                        ]),
                    )
                    .await?,
                    provider.clone(),
                    model.clone(),
                ])
                .with("requested_provider", requested_provider.clone())
                .with("keys", Val::tuple([text("supports_audio"), text("audio")])),
            )
            .await?;
        if !override_.is_none() {
            return Ok(override_.clone());
        }
        let canonical = world
            .call(&ir, "_canonical_provider", Args::new([provider.clone()]))
            .await?;
        if !world.is_true(&canonical).await? || !world.is_true(&model).await? {
            return Ok(Val::None);
        }
        if equal(world, &canonical, &text("nous")).await? {
            let nous_model_accepts = world
                .look_up("hermes_cli.models_reasoning_caps:nous_model_accepts")
                .await?;
            return world
                .call(
                    &nous_model_accepts,
                    "__call__",
                    Args::new([model.clone(), text("audio")]).with("allow_fetch", Val::Bool(true)),
                )
                .await;
        }
        let strip_codex_context_variant_suffix = world
            .look_up("agent.model_metadata:strip_codex_context_variant_suffix")
            .await?;
        let get_model_info = world.look_up("agent.models_dev:get_model_info").await?;
        let info = world
            .call(
                &get_model_info,
                "__call__",
                Args::new([
                    canonical.clone(),
                    if equal(world, &canonical, &text("openai-codex")).await? {
                        world
                            .call(
                                &strip_codex_context_variant_suffix,
                                "__call__",
                                Args::new([model.clone()]),
                            )
                            .await?
                    } else {
                        model.clone()
                    },
                ]),
            )
            .await?;
        Ok(if info.is_none() {
            Val::None
        } else {
            world
                .call(&info, "supports_audio_input", Args::default())
                .await?
        })
    })
}

/// `agent.media_input:decide_media_input_mode`
fn decide_media_input_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let provider = locals.take("provider");
        let model = locals.take("model");
        let cfg = locals.take("cfg");
        let requested_provider = locals.take("requested_provider");
        let api_mode = locals.take("api_mode");
        let agent_cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&cfg, "get", Args::new([text("agent")])).await?
        } else {
            Val::None
        };
        let configured = call(
            world,
            "agent.media_input:_coerce_mode",
            Args::new([
                if world
                    .is_instance(&agent_cfg, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(
                            &agent_cfg,
                            "get",
                            Args::new([{
                                let mut shown_1 = String::new();
                                shown_1 += &shown(world, &kind, ' ', "").await?;
                                shown_1.push_str("_input_mode");
                                Val::from(shown_1)
                            }]),
                        )
                        .await?
                } else {
                    Val::None
                },
            ]),
        )
        .await?;
        if (equal(world, &api_mode, &text("codex_app_server")).await?)
            || ((equal(world, &kind, &text("audio")).await?)
                && (!contains(
                    world,
                    &world.look_up("agent.media_input:_AUDIO_API_MODES").await?,
                    &{
                        let first_2 = api_mode.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    },
                )
                .await?))
        {
            return Ok(text("text"));
        }
        if !equal(world, &configured, &text("auto")).await? {
            return Ok(configured.clone());
        }
        if equal(world, &kind, &text("video")).await? {
            let lookup_supports_vision = world
                .look_up("agent.image_routing:_lookup_supports_vision")
                .await?;
            let extra = if world.is_true(&requested_provider).await? {
                {
                    let new_3 = NewDict::default();
                    new_3.put(text("requested_provider"), requested_provider.clone());
                    new_3.done()
                }
            } else {
                NewDict::default().done()
            };
            return Ok(
                if matches!(
                    world
                        .call(
                            &lookup_supports_vision,
                            "__call__",
                            Args::new([provider.clone(), model.clone(), cfg.clone()])
                                .all_named(&extra, world)
                                .await?
                        )
                        .await?,
                    Val::Bool(true)
                ) {
                    text("native")
                } else {
                    text("text")
                },
            );
        }
        if equal(world, &kind, &text("audio")).await? {
            let verdict = call(
                world,
                "agent.media_input:lookup_supports_audio",
                Args::new([provider.clone(), model.clone(), cfg.clone()])
                    .with("requested_provider", requested_provider.clone()),
            )
            .await?;
            return Ok(if matches!(verdict.clone(), Val::Bool(true)) {
                text("native")
            } else {
                text("text")
            });
        }
        Ok(text("text"))
    })
}

/// `agent.media_input:_resolve_ffmpeg_tool`
fn resolve_ffmpeg_tool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let locate_command = world
            .look_up("hermes_platform.resolver:locate_command")
            .await?;
        let cmd = world
            .get(
                &world
                    .call(&locate_command, "__call__", Args::new([name.clone()]))
                    .await?,
                "command",
            )
            .await?;
        Ok(if world.is_true(&cmd).await? {
            item(world, &cmd, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `agent.media_input:_run`
fn run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd = locals.take("cmd");
        let timeout = locals.take("timeout");
        let build_subprocess_env = world
            .look_up("terminal_backends.local:build_subprocess_env")
            .await?;
        call(
            world,
            "subprocess:run",
            Args::new([cmd.clone()])
                .with("check", Val::Bool(false))
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("capture_output", Val::Bool(true))
                .with("timeout", timeout.clone())
                .with(
                    "env",
                    world
                        .call(&build_subprocess_env, "__call__", Args::default())
                        .await?,
                ),
        )
        .await
    })
}

/// `agent.media_input:_probe`
fn probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let ffprobe = call(
            world,
            "agent.media_input:_resolve_ffmpeg_tool",
            Args::new([text("ffprobe")]),
        )
        .await?;
        let suffix = world
            .call(&world.get(&path, "suffix").await?, "lower", Args::default())
            .await?;
        let guess = call(
            world,
            "agent.media_input:_Probe",
            Args::new([
                Val::None,
                Val::Bool(
                    (contains(
                        world,
                        &world.look_up("agent.media_input:VIDEO_EXTENSIONS").await?,
                        &suffix,
                    )
                    .await?)
                        && (!equal(world, &suffix, &text(".webm")).await?),
                ),
                Val::Bool(
                    contains(
                        world,
                        &world.look_up("agent.media_input:AUDIO_EXTENSIONS").await?,
                        &suffix,
                    )
                    .await?,
                ),
            ]),
        )
        .await?;
        if !world.is_true(&ffprobe).await? {
            return Ok(guess.clone());
        }
        let mut data = Val::None;
        let mut done_1 = block(async {
            let proc = call(
                world,
                "agent.media_input:_run",
                Args::new([list(vec![
                    ffprobe.clone(),
                    text("-v"),
                    text("error"),
                    text("-show_entries"),
                    text("format=duration:stream=codec_type:stream_disposition=attached_pic"),
                    text("-of"),
                    text("json"),
                    call(world, "builtins:str", Args::new([path.clone()])).await?,
                ])])
                .with("timeout", Val::Float(20.0)),
            )
            .await?;
            data = if equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
                call(
                    world,
                    "json:loads",
                    Args::new([{
                        let first_2 = world
                            .call(
                                &world.get(&proc, "stdout").await?,
                                "decode",
                                Args::new([text("utf-8"), text("replace")]),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("{}")
                        }
                    }]),
                )
                .await?
            } else {
                NewDict::default().done()
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(guess.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let streams = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &{
                let first_7 = world
                    .call(&data, "get", Args::new([text("streams")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let s = thing_6;
                if !(world.is_instance(&s, &world.name("builtins:dict")?).await?) {
                    continue;
                }
                all_4.push(s.clone());
            }
            all_4
        });
        if !world.is_true(&streams).await? {
            return Ok(guess.clone());
        }
        let video = Val::Bool({
            let mut found_8 = false;
            let mut each_10 = Each::of(world, &streams).await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let s = thing_11;
                if ((equal(
                    world,
                    &world
                        .call(&s, "get", Args::new([text("codec_type")]))
                        .await?,
                    &text("video"),
                )
                .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &{
                                        let first_12 = world
                                            .call(&s, "get", Args::new([text("disposition")]))
                                            .await?;
                                        if world.is_true(&first_12).await? {
                                            first_12
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("attached_pic")]),
                                )
                                .await?,
                        )
                        .await?))
                {
                    found_8 = true;
                    break 'search_9;
                }
            }
            found_8
        });
        let mut duration = Val::None;
        let mut done_13 = block(async {
            duration = {
                let first_14 = call(
                    world,
                    "builtins:float",
                    Args::new([{
                        let first_15 = world
                            .call(
                                &{
                                    let first_16 = world
                                        .call(&data, "get", Args::new([text("format")]))
                                        .await?;
                                    if world.is_true(&first_16).await? {
                                        first_16
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("duration")]),
                            )
                            .await?;
                        if world.is_true(&first_15).await? {
                            first_15
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
                if world.is_true(&first_14).await? {
                    first_14
                } else {
                    Val::None
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_13 {
            let error_17 = error_17.clone();
            if takes(
                world,
                &error_17,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_13 = block(async {
                    duration = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_13? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "agent.media_input:_Probe",
            Args::new([
                duration.clone(),
                video.clone(),
                Val::Bool({
                    let mut found_18 = false;
                    let mut each_20 = Each::of(world, &streams).await?;
                    'search_19: while let Some(thing_21) = each_20.next(world).await? {
                        let s = thing_21;
                        if (equal(
                            world,
                            &world
                                .call(&s, "get", Args::new([text("codec_type")]))
                                .await?,
                            &text("audio"),
                        )
                        .await?)
                        {
                            found_18 = true;
                            break 'search_19;
                        }
                    }
                    found_18
                }),
            ]),
        )
        .await
    })
}

/// `agent.media_input:media_kind`
fn media_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let p = call(world, "agent.media_input:Path", Args::new([path.clone()])).await?;
        let suffix = world
            .call(&world.get(&p, "suffix").await?, "lower", Args::default())
            .await?;
        if !contains(
            world,
            &op(
                world,
                Op::Or,
                &world.look_up("agent.media_input:AUDIO_EXTENSIONS").await?,
                &world.look_up("agent.media_input:VIDEO_EXTENSIONS").await?,
            )
            .await?,
            &suffix,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if (contains(
            world,
            &world
                .look_up("agent.media_input:_AMBIGUOUS_EXTENSIONS")
                .await?,
            &suffix,
        )
        .await?)
            && world
                .is_true(&world.call(&p, "is_file", Args::default()).await?)
                .await?
        {
            let probe = call(world, "agent.media_input:_probe", Args::new([p.clone()])).await?;
            if world
                .is_true(&world.get(&probe, "has_video").await?)
                .await?
            {
                return Ok(text("video"));
            }
            if world
                .is_true(&world.get(&probe, "has_audio").await?)
                .await?
            {
                return Ok(text("audio"));
            }
        }
        Ok(
            if contains(
                world,
                &world.look_up("agent.media_input:AUDIO_EXTENSIONS").await?,
                &suffix,
            )
            .await?
            {
                text("audio")
            } else {
                text("video")
            },
        )
    })
}

/// `agent.media_input:split_media_paths`
fn split_media_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let other = list(vec![]);
        let audio = list(vec![]);
        let video = list(vec![]);
        let mut each_1 = Each::of(world, &paths).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw = thing_2;
            let kind = call(
                world,
                "agent.media_input:media_kind",
                Args::new([raw.clone()]),
            )
            .await?;
            world
                .call(
                    &if equal(world, &kind, &text("audio")).await? {
                        audio.clone()
                    } else {
                        if equal(world, &kind, &text("video")).await? {
                            video.clone()
                        } else {
                            other.clone()
                        }
                    },
                    "append",
                    Args::new([raw.clone()]),
                )
                .await?;
        }
        Ok(Val::tuple([other.clone(), audio.clone(), video.clone()]))
    })
}

/// `agent.media_input:_fmt_duration`
fn fmt_duration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seconds = locals.take("seconds");
        if seconds.is_none() {
            return Ok(text("length unknown"));
        }
        let s = call(world, "builtins:round", Args::new([seconds.clone()])).await?;
        Ok(
            if ordered(world, &seconds, &Val::Int(60), std::cmp::Ordering::is_lt).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &seconds, ' ', ".1f").await?;
                    shown_1.push_str("s");
                    Val::from(shown_1)
                }
            } else {
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &op(world, Op::Floor, &s, &Val::Int(60)).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("m");
                    shown_2 += &shown(
                        world,
                        &op(world, Op::Mod, &s, &Val::Int(60)).await?,
                        ' ',
                        "02d",
                    )
                    .await?;
                    shown_2.push_str("s");
                    Val::from(shown_2)
                }
            },
        )
    })
}

/// `agent.media_input:media_duration_label`
fn media_duration_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "agent.media_input:_fmt_duration",
            Args::new([world
                .get(
                    &call(
                        world,
                        "agent.media_input:_probe",
                        Args::new([call(
                            world,
                            "agent.media_input:Path",
                            Args::new([path.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    "duration",
                )
                .await?]),
        )
        .await
    })
}

/// `agent.media_input:_require_ffmpeg`
fn require_ffmpeg(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ffmpeg = call(
            world,
            "agent.media_input:_resolve_ffmpeg_tool",
            Args::new([text("ffmpeg")]),
        )
        .await?;
        if !world.is_true(&ffmpeg).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.media_input:MediaUnavailable",
                    Args::new([text(
                        "ffmpeg is not installed, so the clip could not be prepared",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(ffmpeg.clone())
    })
}

/// `agent.media_input:_encode_audio`
fn encode_audio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ffmpeg = locals.take("ffmpeg");
        let src = locals.take("src");
        let out_dir = locals.take("out_dir");
        let head = list(vec![
            ffmpeg.clone(),
            text("-v"),
            text("error"),
            text("-y"),
            text("-i"),
            call(world, "builtins:str", Args::new([src.clone()])).await?,
            text("-vn"),
            text("-ac"),
            text("1"),
        ]);
        let mut proc = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("mp3"),
                    list(vec![
                        text("-ar"),
                        text("24000"),
                        text("-b:a"),
                        text("64k"),
                        text("-f"),
                        text("mp3"),
                    ]),
                ]),
                Val::tuple([
                    text("wav"),
                    list(vec![text("-ar"), text("16000"), text("-f"), text("wav")]),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let fmt = part_3;
            let tail = part_4;
            let out = op(world, Op::Div, &out_dir, &{
                let mut shown_5 = String::new();
                shown_5.push_str("audio.");
                shown_5 += &shown(world, &fmt, ' ', "").await?;
                Val::from(shown_5)
            })
            .await?;
            let mut done_6 = block(async {
                proc = call(
                    world,
                    "agent.media_input:_run",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        all_7.extend(world.items(&head).await?);
                        all_7.push(text("-t"));
                        all_7.push(
                            call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .look_up("agent.media_input:MAX_AUDIO_SECONDS")
                                    .await?]),
                            )
                            .await?,
                        );
                        all_7.extend(world.items(&tail).await?);
                        all_7.push(call(world, "builtins:str", Args::new([out.clone()])).await?);
                        all_7
                    })]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_6 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &world.look_up("subprocess:TimeoutExpired").await?,
                )
                .await?
                {
                    exc = Val::from(error_8.clone());
                    done_6 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "agent.media_input:MediaUnavailable",
                                Args::new([text("audio conversion timed out")]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if (equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await?)
                && world
                    .is_true(&world.call(&out, "is_file", Args::default()).await?)
                    .await?
                && (ordered(
                    world,
                    &world
                        .get(&world.call(&out, "stat", Args::default()).await?, "st_size")
                        .await?,
                    &Val::Int(1024),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Ok(Val::tuple([
                    world.call(&out, "read_bytes", Args::default()).await?,
                    fmt.clone(),
                ]));
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "agent.media_input:MediaUnavailable",
                Args::new([text("ffmpeg could not decode the audio")]),
            )
            .await?,
        )
        .await);
    })
}

/// `agent.media_input:_audio_part`
fn audio_part(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let fmt = locals.take("fmt");
        let seconds = locals.take("seconds");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([raw.clone()])).await?,
            &world
                .look_up("agent.media_input:_MAX_INLINE_AUDIO_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.media_input:MediaUnavailable",
                    Args::new([text("the audio is over the 50 MiB inline limit")]),
                )
                .await?,
            )
            .await);
        }
        let part = {
            let new_1 = NewDict::default();
            new_1.put(text("type"), text("input_audio"));
            new_1.put(text("input_audio"), {
                let new_2 = NewDict::default();
                new_2.put(
                    text("data"),
                    world
                        .call(
                            &call(world, "base64:b64encode", Args::new([raw.clone()])).await?,
                            "decode",
                            Args::new([text("ascii")]),
                        )
                        .await?,
                );
                new_2.put(text("format"), fmt.clone());
                new_2.done()
            });
            new_1.done()
        };
        call(
            world,
            "agent.media_input:_remember_duration",
            Args::new([part.clone(), seconds.clone()]),
        )
        .await?;
        Ok(part.clone())
    })
}

/// `agent.media_input:_file_errors`
fn file_errors(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "agent.media_input:MediaUnavailable",
                            Args::new([text("the file could not be read")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.media_input:_wav_seconds`
fn wav_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let scope_1 = world.call(&p, "open", Args::new([text("rb")])).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let fh = entered_3;
            let head = world.call(&fh, "read", Args::new([Val::Int(12)])).await?;
            if (!equal(
                world,
                &item(
                    world,
                    &head,
                    &slice(world, Val::None, Val::Int(4), Val::None).await?,
                )
                .await?,
                &Val::from(vec![82, 73, 70, 70]),
            )
            .await?)
                || (!equal(
                    world,
                    &item(
                        world,
                        &head,
                        &slice(world, Val::Int(8), Val::Int(12), Val::None).await?,
                    )
                    .await?,
                    &Val::from(vec![87, 65, 86, 69]),
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut rate = Val::Int(0);
            let mut chunk = Val::None;
            let mut fmt = Val::None;
            let mut data = Val::None;
            while equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([{
                        chunk = world.call(&fh, "read", Args::new([Val::Int(8)])).await?;
                        chunk.clone()
                    }]),
                )
                .await?,
                &Val::Int(8),
            )
            .await?
            {
                let [part_4, part_5] = unpack(
                    world,
                    &Val::tuple([
                        item(
                            world,
                            &chunk,
                            &slice(world, Val::None, Val::Int(4), Val::None).await?,
                        )
                        .await?,
                        world
                            .call(
                                &world.name("builtins:int")?,
                                "from_bytes",
                                Args::new([
                                    item(
                                        world,
                                        &chunk,
                                        &slice(world, Val::Int(4), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                    text("little"),
                                ]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                let cid = part_4;
                let mut size = part_5;
                if equal(world, &cid, &Val::from(vec![102, 109, 116, 32])).await? {
                    fmt = world.call(&fh, "read", Args::new([size.clone()])).await?;
                    rate = if ordered(
                        world,
                        &call(world, "builtins:len", Args::new([fmt.clone()])).await?,
                        &Val::Int(12),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        world
                            .call(
                                &world.name("builtins:int")?,
                                "from_bytes",
                                Args::new([
                                    item(
                                        world,
                                        &fmt,
                                        &slice(world, Val::Int(8), Val::Int(12), Val::None).await?,
                                    )
                                    .await?,
                                    text("little"),
                                ]),
                            )
                            .await?
                    } else {
                        Val::Int(0)
                    };
                    size = change(
                        world,
                        Op::Sub,
                        &size,
                        &call(world, "builtins:len", Args::new([fmt.clone()])).await?,
                    )
                    .await?;
                } else if equal(world, &cid, &Val::from(vec![100, 97, 116, 97])).await? {
                    data = call(
                        world,
                        "builtins:min",
                        Args::new([
                            size.clone(),
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    op(
                                        world,
                                        Op::Sub,
                                        &world
                                            .get(
                                                &world.call(&p, "stat", Args::default()).await?,
                                                "st_size",
                                            )
                                            .await?,
                                        &world.call(&fh, "tell", Args::default()).await?,
                                    )
                                    .await?,
                                    Val::Int(0),
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                    return Ok(Flow::Return(
                        if ordered(world, &rate, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                            op(world, Op::Div, &data, &rate).await?
                        } else {
                            Val::None
                        },
                    ));
                }
                world
                    .call(
                        &fh,
                        "seek",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &size,
                                &op(world, Op::And, &size, &Val::Int(1)).await?,
                            )
                            .await?,
                            Val::Int(1),
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.media_input:prepare_audio`
fn prepare_audio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let p = call(world, "agent.media_input:Path", Args::new([path.clone()])).await?;
        call(
            world,
            "agent.media_input:_check_readable",
            Args::new([p.clone()]),
        )
        .await?;
        let mut duration = Val::None;
        let mut part = Val::None;
        let scope_1 = call(world, "agent.media_input:_file_errors", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            duration = world
                .get(
                    &call(world, "agent.media_input:_probe", Args::new([p.clone()])).await?,
                    "duration",
                )
                .await?;
            if duration.is_none()
                && (equal(
                    world,
                    &world
                        .call(&world.get(&p, "suffix").await?, "lower", Args::default())
                        .await?,
                    &text(".wav"),
                )
                .await?)
            {
                duration = call(
                    world,
                    "agent.media_input:_wav_seconds",
                    Args::new([p.clone()]),
                )
                .await?;
            }
            if duration.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "agent.media_input:MediaUnavailable",
                        Args::new([world.look_up("agent.media_input:_UNKNOWN_LENGTH").await?]),
                    )
                    .await?,
                )
                .await);
            }
            if ordered(
                world,
                &duration,
                &world.look_up("agent.media_input:MAX_AUDIO_SECONDS").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "agent.media_input:MediaUnavailable",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("the clip is ");
                            shown_3 += &shown(
                                world,
                                &call(
                                    world,
                                    "agent.media_input:_fmt_duration",
                                    Args::new([duration.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str(", over the model's 20-minute limit");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let fmt = world
                .call(
                    &world
                        .look_up("agent.media_input:_PASSTHROUGH_FORMATS")
                        .await?,
                    "get",
                    Args::new([world
                        .call(&world.get(&p, "suffix").await?, "lower", Args::default())
                        .await?]),
                )
                .await?;
            if world.is_true(&fmt).await?
                && (ordered(
                    world,
                    &world
                        .get(&world.call(&p, "stat", Args::default()).await?, "st_size")
                        .await?,
                    &world
                        .look_up("agent.media_input:_MAX_INLINE_AUDIO_BYTES")
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                part = call(
                    world,
                    "agent.media_input:_audio_part",
                    Args::new([
                        world.call(&p, "read_bytes", Args::default()).await?,
                        fmt.clone(),
                        duration.clone(),
                    ]),
                )
                .await?;
            } else {
                let scope_4 = call(
                    world,
                    "tempfile:TemporaryDirectory",
                    Args::default().with("prefix", text("hermes_audio_")),
                )
                .await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    let td = entered_6;
                    part = call(
                        world,
                        "agent.media_input:_audio_part",
                        Args::default()
                            .all(
                                &call(
                                    world,
                                    "agent.media_input:_encode_audio",
                                    Args::new([
                                        call(
                                            world,
                                            "agent.media_input:_require_ffmpeg",
                                            Args::default(),
                                        )
                                        .await?,
                                        p.clone(),
                                        call(
                                            world,
                                            "agent.media_input:Path",
                                            Args::new([td.clone()]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                                world,
                            )
                            .await?
                            .and(duration.clone()),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "agent.media_input:PreparedMedia",
            Args::new([
                text("audio"),
                call(world, "builtins:str", Args::new([path.clone()])).await?,
                list(vec![part.clone()]),
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str("[Audio attached at: ");
                    shown_7 += &shown(world, &path, ' ', "").await?;
                    shown_7.push_str(" | ");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "agent.media_input:_fmt_duration",
                            Args::new([duration.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str("]");
                    Val::from(shown_7)
                },
            ]),
        )
        .await
    })
}

/// `agent.media_input:_check_readable`
fn check_readable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        if !(world
            .is_true(&world.call(&p, "is_file", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.media_input:MediaUnavailable",
                    Args::new([text("the file is missing")]),
                )
                .await?,
            )
            .await);
        }
        let mut done_1 = block(async {
            let raise_if_read_blocked = world
                .look_up("agent.file_safety:raise_if_read_blocked")
                .await?;
            world
                .call(
                    &raise_if_read_blocked,
                    "__call__",
                    Args::new([call(world, "builtins:str", Args::new([p.clone()])).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "agent.media_input:MediaUnavailable",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.media_input:frame_sampling_runs`
fn frame_sampling_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ffmpeg = locals.take("ffmpeg");
        let src = locals.take("src");
        let out_dir = locals.take("out_dir");
        let duration = locals.take("duration");
        let max_frames = locals.take("max_frames");
        let max_fps = locals.take("max_fps");
        let fallback_frames = locals.take("fallback_frames");
        let fps = if !world.is_true(&duration).await? {
            max_fps.clone()
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            max_fps.clone(),
                            op(world, Op::Div, &max_frames, &duration).await?,
                        ]),
                    )
                    .await?,
                    Val::Float(1e-06),
                ]),
            )
            .await?
        };
        let head = list(vec![
            ffmpeg.clone(),
            text("-v"),
            text("error"),
            text("-y"),
            text("-i"),
            call(world, "builtins:str", Args::new([src.clone()])).await?,
            text("-vf"),
        ]);
        let tail = list(vec![
            text("-q:v"),
            text("4"),
            call(
                world,
                "builtins:str",
                Args::new([op(world, Op::Div, &out_dir, &text("frame_%04d.jpg")).await?]),
            )
            .await?,
        ]);
        Ok(Val::tuple([
            fps.clone(),
            list(vec![
                list({
                    let mut all_1 = Vec::new();
                    all_1.extend(world.items(&head).await?);
                    all_1.push({
                        let mut shown_2 = String::new();
                        shown_2.push_str("fps=");
                        shown_2 += &shown(world, &fps, ' ', ".6g").await?;
                        shown_2.push_str(",");
                        shown_2 += &shown(
                            world,
                            &world.look_up("agent.media_input:_SCALE_FILTER").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    });
                    all_1.push(text("-frames:v"));
                    all_1.push(call(world, "builtins:str", Args::new([max_frames.clone()])).await?);
                    all_1.extend(world.items(&tail).await?);
                    all_1
                }),
                list({
                    let mut all_3 = Vec::new();
                    all_3.extend(world.items(&head).await?);
                    all_3.push(world.look_up("agent.media_input:_SCALE_FILTER").await?);
                    all_3.push(text("-frames:v"));
                    all_3.push(
                        call(world, "builtins:str", Args::new([fallback_frames.clone()])).await?,
                    );
                    all_3.extend(world.items(&tail).await?);
                    all_3
                }),
            ]),
        ]))
    })
}

/// `agent.media_input:_extract_frames`
fn extract_frames(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ffmpeg = locals.take("ffmpeg");
        let src = locals.take("src");
        let out_dir = locals.take("out_dir");
        let duration = locals.take("duration");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.media_input:frame_sampling_runs",
                Args::new([
                    ffmpeg.clone(),
                    src.clone(),
                    out_dir.clone(),
                    duration.clone(),
                ])
                .with(
                    "max_frames",
                    world.look_up("agent.media_input:_MAX_FRAMES").await?,
                )
                .with(
                    "max_fps",
                    world.look_up("agent.media_input:_MAX_FPS").await?,
                )
                .with(
                    "fallback_frames",
                    world.look_up("agent.media_input:_MAX_FRAMES").await?,
                ),
            )
            .await?,
        )
        .await?;
        let fps = part_1;
        let runs = part_2;
        let mut exc = Val::None;
        let mut each_3 = Each::of(world, &runs).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let argv = thing_4;
            let mut done_5 = block(async {
                call(world, "agent.media_input:_run", Args::new([argv.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &world.look_up("subprocess:TimeoutExpired").await?,
                )
                .await?
                {
                    exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "agent.media_input:MediaUnavailable",
                                Args::new([text("frame extraction timed out")]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let frames = call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(&out_dir, "glob", Args::new([text("frame_*.jpg")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&frames).await? {
                return Ok(Val::tuple([
                    list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &frames).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let f = thing_9;
                            all_7.push({
                                let new_10 = NewDict::default();
                                new_10.put(text("type"), text("image_url"));
                                new_10.put(text("image_url"), {
                                    let new_11 = NewDict::default();
                                    new_11.put(
                                        text("url"),
                                        op(
                                            world,
                                            Op::Add,
                                            &text("data:image/jpeg;base64,"),
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "base64:b64encode",
                                                        Args::new([world
                                                            .call(&f, "read_bytes", Args::default())
                                                            .await?]),
                                                    )
                                                    .await?,
                                                    "decode",
                                                    Args::new([text("ascii")]),
                                                )
                                                .await?,
                                        )
                                        .await?,
                                    );
                                    new_11.done()
                                });
                                new_10.done()
                            });
                        }
                        all_7
                    }),
                    fps.clone(),
                ]));
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "agent.media_input:MediaUnavailable",
                Args::new([text("ffmpeg could not decode any video frames")]),
            )
            .await?,
        )
        .await);
    })
}

/// `agent.media_input:prepare_video`
fn prepare_video(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let include_audio = locals.take("include_audio");
        let p = call(world, "agent.media_input:Path", Args::new([path.clone()])).await?;
        call(
            world,
            "agent.media_input:_check_readable",
            Args::new([p.clone()]),
        )
        .await?;
        let ffmpeg = call(world, "agent.media_input:_require_ffmpeg", Args::default()).await?;
        let scope_1 = call(world, "agent.media_input:_file_errors", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.media_input:_prepare_video",
                    Args::new([
                        p.clone(),
                        path.clone(),
                        ffmpeg.clone(),
                        include_audio.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.media_input:_prepare_video`
fn prepare_video_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let path = locals.take("path");
        let ffmpeg = locals.take("ffmpeg");
        let include_audio = locals.take("include_audio");
        let probe = call(world, "agent.media_input:_probe", Args::new([p.clone()])).await?;
        let mut frames = Val::None;
        let mut fps = Val::None;
        let mut sound = Val::None;
        let mut audio = Val::None;
        let scope_1 = call(
            world,
            "tempfile:TemporaryDirectory",
            Args::default().with("prefix", text("hermes_video_")),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let td = entered_3;
            let [part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "agent.media_input:_extract_frames",
                    Args::new([
                        ffmpeg.clone(),
                        p.clone(),
                        call(world, "agent.media_input:Path", Args::new([td.clone()])).await?,
                        world.get(&probe, "duration").await?,
                    ]),
                )
                .await?,
            )
            .await?;
            frames = part_4;
            fps = part_5;
            sound = text("no soundtrack");
            audio = list(vec![]);
            if world
                .is_true(&world.get(&probe, "has_audio").await?)
                .await?
                && !world.is_true(&include_audio).await?
            {
                sound = text("soundtrack not sent (this model does not take audio)");
            } else if world
                .is_true(&world.get(&probe, "has_audio").await?)
                .await?
                && (world.get(&probe, "duration").await?.is_none())
            {
                sound = {
                    let mut shown_6 = String::new();
                    shown_6.push_str("soundtrack not sent (");
                    shown_6 += &shown(
                        world,
                        &world.look_up("agent.media_input:_UNKNOWN_LENGTH").await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str(")");
                    Val::from(shown_6)
                };
            } else if world
                .is_true(&world.get(&probe, "has_audio").await?)
                .await?
                && (ordered(
                    world,
                    &{
                        let first_7 = world.get(&probe, "duration").await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            Val::Float(0.0)
                        }
                    },
                    &world.look_up("agent.media_input:MAX_AUDIO_SECONDS").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                sound = text("soundtrack not sent (over the model's 20-minute audio limit)");
            } else if world
                .is_true(&world.get(&probe, "has_audio").await?)
                .await?
            {
                let mut done_8 = block(async {
                    audio = list(vec![
                        call(
                            world,
                            "agent.media_input:_audio_part",
                            Args::default()
                                .all(
                                    &call(
                                        world,
                                        "agent.media_input:_encode_audio",
                                        Args::new([
                                            ffmpeg.clone(),
                                            p.clone(),
                                            call(
                                                world,
                                                "agent.media_input:Path",
                                                Args::new([td.clone()]),
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                                    world,
                                )
                                .await?
                                .and(world.get(&probe, "duration").await?),
                        )
                        .await?,
                    ]);
                    sound = text("soundtrack attached as audio");
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_8 {
                    let error_9 = error_9.clone();
                    if takes(
                        world,
                        &error_9,
                        &world.look_up("agent.media_input:MediaUnavailable").await?,
                    )
                    .await?
                    {
                        let exc = Val::from(error_9.clone());
                        done_8 = block(async {
                            sound = {
                                let mut shown_10 = String::new();
                                shown_10.push_str("soundtrack not sent (");
                                shown_10 += &shown(world, &exc, ' ', "").await?;
                                shown_10.push_str(")");
                                Val::from(shown_10)
                            };
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_8? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let step = op(world, Op::Div, &Val::Float(1.0), &fps).await?;
        let last = op(
            world,
            Op::Mul,
            &op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([frames.clone()])).await?,
                &Val::Int(1),
            )
            .await?,
            &step,
        )
        .await?;
        let sampling = {
            let mut shown_11 = String::new();
            shown_11 += &shown(
                world,
                &call(world, "builtins:len", Args::new([frames.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_11.push_str(" frame");
            shown_11 += &shown(
                world,
                &if !equal(
                    world,
                    &call(world, "builtins:len", Args::new([frames.clone()])).await?,
                    &Val::Int(1),
                )
                .await?
                {
                    text("s")
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_11.push_str(" in order, one every ");
            shown_11 += &shown(world, &step, ' ', ".2g").await?;
            shown_11.push_str("s from t=0s to t=");
            shown_11 += &shown(world, &last, ' ', ".1f").await?;
            shown_11.push_str("s");
            Val::from(shown_11)
        };
        let label = {
            let new_12 = NewDict::default();
            new_12.put(text("type"), text("text"));
            new_12.put(text("text"), {
                let mut shown_13 = String::new();
                shown_13 += &shown(
                    world,
                    &world
                        .look_up("agent.media_input:VIDEO_GROUP_LABEL_PREFIX")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_13 += &shown(world, &path, ' ', "").await?;
                shown_13.push_str(" | ");
                shown_13 += &shown(world, &sampling, ' ', "").await?;
                shown_13.push_str("; ");
                shown_13 += &shown(world, &sound, ' ', "").await?;
                shown_13.push_str("]");
                Val::from(shown_13)
            });
            new_12.done()
        };
        let hint = {
            let mut shown_14 = String::new();
            shown_14.push_str("[Video attached at: ");
            shown_14 += &shown(world, &path, ' ', "").await?;
            shown_14.push_str(" | ");
            shown_14 += &shown(
                world,
                &call(
                    world,
                    "agent.media_input:_fmt_duration",
                    Args::new([world.get(&probe, "duration").await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_14.push_str("]");
            Val::from(shown_14)
        };
        call(
            world,
            "agent.media_input:PreparedMedia",
            Args::new([
                text("video"),
                call(world, "builtins:str", Args::new([path.clone()])).await?,
                list({
                    let mut all_15 = Vec::new();
                    all_15.push(label.clone());
                    all_15.extend(world.items(&frames).await?);
                    all_15.extend(world.items(&audio).await?);
                    all_15
                }),
                hint.clone(),
            ]),
        )
        .await
    })
}

/// `agent.media_input:build_native_media_parts`
fn build_native_media_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user_text = locals.take("user_text");
        let image_paths = locals.take("image_paths");
        let audio_paths = locals.take("audio_paths");
        let video_paths = locals.take("video_paths");
        let video_audio = locals.shared("video_audio");
        let image_urls = locals.take("image_urls");
        let build_native_content_parts = world
            .look_up("agent.image_routing:build_native_content_parts")
            .await?;
        let prepared = list(vec![]);
        let mut skipped = list(vec![]);
        let mut jobs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &audio_paths).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let a = thing_3;
                all_1.push(Val::tuple([
                    a.clone(),
                    world.closure(
                        "agent.media_input:build_native_media_parts.<locals>.<lambda>",
                        &[],
                        build_native_media_parts_lambda,
                        vec![Param {
                            name: "x",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ]));
            }
            all_1
        });
        jobs = change(
            world,
            Op::Add,
            &jobs,
            &list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &video_paths).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let v = thing_6;
                    all_4.push(Val::tuple([
                        v.clone(),
                        world.closure(
                            "agent.media_input:build_native_media_parts.<locals>.<lambda>",
                            &[],
                            build_native_media_parts_lambda_2,
                            vec![Param {
                                name: "x",
                                kind: "",
                                default: None,
                            }],
                            &[("video_audio", &video_audio)],
                        ),
                    ]));
                }
                all_4
            }),
        )
        .await?;
        let mut exc = Val::None;
        let mut each_7 = Each::of(world, &jobs).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let raw = part_9;
            let prep = part_10;
            let mut done_11 = block(async {
                world
                    .call(
                        &prepared,
                        "append",
                        Args::new([world
                            .call(&prep, "__call__", Args::new([raw.clone()]))
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(
                    world,
                    &error_12,
                    &world.look_up("agent.media_input:MediaUnavailable").await?,
                )
                .await?
                {
                    exc = Val::from(error_12.clone());
                    done_11 = block(async {
                        world
                            .call(
                                &skipped,
                                "append",
                                Args::new([Val::tuple([
                                    call(world, "builtins:str", Args::new([raw.clone()])).await?,
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                ])]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_11? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let [part_13, part_14] = unpack(
            world,
            &world
                .call(
                    &build_native_content_parts,
                    "__call__",
                    Args::new([
                        user_text.clone(),
                        call(world, "builtins:list", Args::new([image_paths.clone()])).await?,
                        image_urls.clone(),
                    ]),
                )
                .await?,
        )
        .await?;
        let parts = part_13;
        let bad_images = part_14;
        skipped = change(
            world,
            Op::Add,
            &skipped,
            &list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(world, &bad_images).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let p = thing_17;
                    all_15.push(Val::tuple([p.clone(), text("the image could not be read")]));
                }
                all_15
            }),
        )
        .await?;
        if !world.is_true(&prepared).await? {
            return Ok(Val::tuple([parts.clone(), skipped.clone()]));
        }
        let hints = world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_18 = Vec::new();
                    let mut each_19 = Each::of(world, &prepared).await?;
                    while let Some(thing_20) = each_19.next(world).await? {
                        let m = thing_20;
                        all_18.push(world.get(&m, "hint").await?);
                    }
                    all_18
                })]),
            )
            .await?;
        let mut rest = Val::None;
        let mut head = Val::None;
        if world.is_true(&parts).await? {
            rest = item(
                world,
                &parts,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
            let sep = if world.is_true(&rest).await? {
                text("\n")
            } else {
                text("\n\n")
            };
            head = {
                let new_21 = NewDict::default();
                new_21.put(text("type"), text("text"));
                new_21.put(text("text"), {
                    let mut shown_22 = String::new();
                    shown_22 += &shown(
                        world,
                        &item(
                            world,
                            &item(world, &parts, &Val::Int(0)).await?,
                            &text("text"),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_22 += &shown(world, &sep, ' ', "").await?;
                    shown_22 += &shown(world, &hints, ' ', "").await?;
                    Val::from(shown_22)
                });
                new_21.done()
            };
        } else {
            let [part_25, part_26] = unpack(
                world,
                &Val::tuple([
                    {
                        let new_23 = NewDict::default();
                        new_23.put(text("type"), text("text"));
                        new_23.put(text("text"), {
                            let mut shown_24 = String::new();
                            shown_24 += &shown(
                                world,
                                &world
                                    .look_up("agent.media_input:_DEFAULT_MEDIA_CAPTION")
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_24.push_str("\n\n");
                            shown_24 += &shown(world, &hints, ' ', "").await?;
                            Val::from(shown_24)
                        });
                        new_23.done()
                    },
                    list(vec![]),
                ]),
            )
            .await?;
            head = part_25;
            rest = part_26;
        }
        Ok(Val::tuple([
            list({
                let mut all_27 = Vec::new();
                all_27.push(head.clone());
                all_27.extend(world.items(&rest).await?);
                all_27.extend(
                    world
                        .items(
                            &world
                                .iterator(&list({
                                    let mut all_28 = Vec::new();
                                    let mut each_29 = Each::of(world, &prepared).await?;
                                    while let Some(thing_30) = each_29.next(world).await? {
                                        let m = thing_30;
                                        let mut each_31 =
                                            Each::of(world, &world.get(&m, "parts").await?).await?;
                                        while let Some(thing_32) = each_31.next(world).await? {
                                            let part = thing_32;
                                            all_28.push(part.clone());
                                        }
                                    }
                                    all_28
                                }))
                                .await?,
                        )
                        .await?,
                );
                all_27
            }),
            skipped.clone(),
        ]))
    })
}

/// `agent.media_input:build_native_media_parts.<locals>.<lambda>`
fn build_native_media_parts_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(call(
            world,
            "agent.media_input:prepare_audio",
            Args::new([x.clone()]),
        )
        .await?)
    })
}

/// `agent.media_input:build_native_media_parts.<locals>.<lambda>`
fn build_native_media_parts_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        let video_audio = locals.shared("video_audio");
        Ok(call(
            world,
            "agent.media_input:prepare_video",
            Args::new([x.clone()]).with("include_audio", video_audio.get()),
        )
        .await?)
    })
}

/// `agent.media_input:audio_context_tokens`
fn audio_context_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        if !(world
            .is_instance(&msg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let mut content = world
            .call(&msg, "get", Args::new([text("content")]))
            .await?;
        if world
            .is_instance(&content, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&content, "get", Args::new([text("_multimodal")]))
                        .await?,
                )
                .await?
        {
            content = world
                .call(&content, "get", Args::new([text("content")]))
                .await?;
        }
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &Val::tuple([
                        content.clone(),
                        world.call(&msg, "get", Args::new([text("output")])).await?,
                    ]),
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let parts = thing_3;
                    if !(world
                        .is_instance(&parts, &world.name("builtins:list")?)
                        .await?)
                    {
                        continue;
                    }
                    let mut each_4 = Each::of(
                        world,
                        &call(
                            world,
                            "agent.media_input:audio_parts_seconds",
                            Args::new([parts.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
                        let _unused = part_6;
                        let seconds = part_7;
                        let _unused = part_8;
                        all_1.push(
                            op(
                                world,
                                Op::Mul,
                                &call(world, "builtins:int", Args::new([seconds.clone()])).await?,
                                &world
                                    .look_up("agent.media_input:_AUDIO_CONTEXT_TOKENS_PER_SECOND")
                                    .await?,
                            )
                            .await?,
                        );
                    }
                }
                all_1
            })]),
        )
        .await
    })
}

/// `agent.media_input:_part_text`
fn part_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        if world
            .is_instance(&part, &world.name("builtins:str")?)
            .await?
        {
            return Ok(part.clone());
        }
        if world
            .is_instance(&part, &world.name("builtins:dict")?)
            .await?
            && (contains(
                world,
                &Val::tuple([text("text"), text("input_text")]),
                &world.call(&part, "get", Args::new([text("type")])).await?,
            )
            .await?)
        {
            return call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world.call(&part, "get", Args::new([text("text")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `agent.media_input:_is_audio_part`
fn is_audio_part(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&part, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &world.look_up("agent.media_input:AUDIO_PART_TYPES").await?,
                        &world.call(&part, "get", Args::new([text("type")])).await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `agent.media_input:video_group_path`
fn video_group_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let text_ = call(
            world,
            "agent.media_input:_part_text",
            Args::new([part.clone()]),
        )
        .await?;
        if text_.is_none()
            || !(world
                .is_true(
                    &world
                        .call(
                            &text_,
                            "startswith",
                            Args::new([world
                                .look_up("agent.media_input:VIDEO_GROUP_LABEL_PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &item(
                    world,
                    &world
                        .call(
                            &item(
                                world,
                                &text_,
                                &slice(
                                    world,
                                    call(
                                        world,
                                        "builtins:len",
                                        Args::new([world
                                            .look_up("agent.media_input:VIDEO_GROUP_LABEL_PREFIX")
                                            .await?]),
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "split",
                            Args::new([text(" | "), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                "rstrip",
                Args::new([text("]")]),
            )
            .await
    })
}

/// `agent.media_input:audio_part_paths`
fn audio_part_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let mut t = Val::None;
        let hints = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &parts).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world
                    .is_true(&{
                        t = call(
                            world,
                            "agent.media_input:_part_text",
                            Args::new([p.clone()]),
                        )
                        .await?;
                        t.clone()
                    })
                    .await?)
                {
                    continue;
                }
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("agent.media_input:_AUDIO_HINT_RE").await?,
                            "finditer",
                            Args::new([t.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let m = thing_5;
                    all_1.push(world.call(&m, "group", Args::new([Val::Int(1)])).await?);
                }
            }
            all_1
        });
        let paths = list(vec![]);
        let mut group = Val::None;
        let mut each_6 = Each::of(world, &parts).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let part = thing_7;
            if !call(
                world,
                "agent.media_input:_part_text",
                Args::new([part.clone()]),
            )
            .await?
            .is_none()
            {
                group = call(
                    world,
                    "agent.media_input:video_group_path",
                    Args::new([part.clone()]),
                )
                .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "agent.media_input:_is_audio_part",
                        Args::new([part.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &paths,
                        "append",
                        Args::new([if world.is_true(&group).await? {
                            group.clone()
                        } else {
                            if world.is_true(&hints).await? {
                                world.call(&hints, "pop", Args::new([Val::Int(0)])).await?
                            } else {
                                Val::None
                            }
                        }]),
                    )
                    .await?;
            }
        }
        Ok(paths.clone())
    })
}

/// `agent.media_input:_hint_seconds`
fn hint_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let m = world
            .call(
                &world.look_up("agent.media_input:_DURATION_RE").await?,
                "match",
                Args::new([world.call(&label, "strip", Args::default()).await?]),
            )
            .await?;
        Ok(if world.is_true(&m).await? {
            op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Mul,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_1 = world.call(&m, "group", Args::new([Val::Int(1)])).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                    &Val::Int(60),
                )
                .await?,
                &call(
                    world,
                    "builtins:float",
                    Args::new([world.call(&m, "group", Args::new([Val::Int(2)])).await?]),
                )
                .await?,
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `agent.media_input:audio_parts_seconds`
fn audio_parts_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let mut t = Val::None;
        let hinted = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &parts).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world
                    .is_true(&{
                        t = call(
                            world,
                            "agent.media_input:_part_text",
                            Args::new([p.clone()]),
                        )
                        .await?;
                        t.clone()
                    })
                    .await?)
                {
                    continue;
                }
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("agent.media_input:_MEDIA_HINT_RE").await?,
                            "finditer",
                            Args::new([t.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let m = thing_5;
                    new_1.put(
                        world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                        call(
                            world,
                            "agent.media_input:_hint_seconds",
                            Args::new([world.call(&m, "group", Args::new([Val::Int(2)])).await?]),
                        )
                        .await?,
                    );
                }
            }
            new_1.done()
        };
        let paths = call(
            world,
            "builtins:iter",
            Args::new([call(
                world,
                "agent.media_input:audio_part_paths",
                Args::new([parts.clone()]),
            )
            .await?]),
        )
        .await?;
        let out = list(vec![]);
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([parts.clone()])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let j = part_8;
            let part = part_9;
            if !(world
                .is_true(
                    &call(
                        world,
                        "agent.media_input:_is_audio_part",
                        Args::new([part.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let path = call(world, "builtins:next", Args::new([paths.clone()])).await?;
            let mut seconds = call(
                world,
                "agent.media_input:known_audio_part_seconds",
                Args::new([part.clone()]),
            )
            .await?;
            if seconds.is_none() && !path.is_none() {
                seconds = world
                    .call(&hinted, "get", Args::new([path.clone()]))
                    .await?;
            }
            world
                .call(
                    &out,
                    "append",
                    Args::new([if !seconds.is_none() {
                        Val::tuple([j.clone(), seconds.clone(), Val::Bool(true)])
                    } else {
                        Val::tuple([
                            j.clone(),
                            call(
                                world,
                                "agent.media_input:audio_part_seconds_estimate",
                                Args::new([part.clone()]),
                            )
                            .await?,
                            Val::Bool(false),
                        ])
                    }]),
                )
                .await?;
        }
        Ok(out.clone())
    })
}

/// `agent.media_input:_audio_payload`
fn audio_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        if !(world
            .is_instance(&part, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::tuple([text(""), text("")]));
        }
        let payload = world
            .call(&part, "get", Args::new([text("input_audio")]))
            .await?;
        if world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&payload, "get", Args::new([text("data")]))
                            .await?;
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
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(&payload, "get", Args::new([text("format")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            ]));
        }
        let url = world
            .call(&part, "get", Args::new([text("audio_url")]))
            .await?;
        if world
            .is_instance(&url, &world.name("builtins:str")?)
            .await?
        {
            return Ok(Val::tuple([
                item(
                    world,
                    &world
                        .call(&url, "split", Args::new([text(","), Val::Int(1)]))
                        .await?,
                    &Val::Int(-1),
                )
                .await?,
                if world
                    .is_true(
                        &world
                            .call(&url, "startswith", Args::new([text("data:audio/wav")]))
                            .await?,
                    )
                    .await?
                {
                    text("wav")
                } else {
                    text("mp3")
                },
            ]));
        }
        Ok(Val::tuple([text(""), text("")]))
    })
}

/// `agent.media_input:audio_payload_digest`
fn audio_payload_digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.media_input:_audio_payload",
                Args::new([part.clone()]),
            )
            .await?,
        )
        .await?;
        let mut data = part_1;
        let _unused = part_2;
        if !world.is_true(&data).await? {
            data = if world
                .is_instance(&part, &world.name("builtins:dict")?)
                .await?
            {
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = world
                            .call(&part, "get", Args::new([text("file_id")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?
            } else {
                text("")
            };
        }
        Ok(if world.is_true(&data).await? {
            world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(&data, "encode", Args::new([text("utf-8"), text("replace")]))
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        })
    })
}

/// `agent.media_input:_remember_duration`
fn remember_duration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let seconds = locals.take("seconds");
        if world.is_true(&seconds).await?
            && (ordered(world, &seconds, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            let new_1 = call(world, "builtins:float", Args::new([seconds.clone()])).await?;
            put_item(
                world,
                &world.look_up("agent.media_input:_KNOWN_DURATIONS").await?,
                &call(
                    world,
                    "agent.media_input:audio_payload_digest",
                    Args::new([part.clone()]),
                )
                .await?,
                new_1,
            )
            .await?;
            while ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.look_up("agent.media_input:_KNOWN_DURATIONS").await?]),
                )
                .await?,
                &world.look_up("agent.media_input:_CACHE_SIZE").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &world.look_up("agent.media_input:_KNOWN_DURATIONS").await?,
                        "popitem",
                        Args::default().with("last", Val::Bool(false)),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `agent.media_input:known_audio_part_seconds`
fn known_audio_part_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let digest = call(
            world,
            "agent.media_input:audio_payload_digest",
            Args::new([part.clone()]),
        )
        .await?;
        Ok(if world.is_true(&digest).await? {
            world
                .call(
                    &world.look_up("agent.media_input:_KNOWN_DURATIONS").await?,
                    "get",
                    Args::new([digest.clone()]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `agent.media_input:_estimated_bytes_per_second`
fn estimated_bytes_per_second(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let fmt = locals.take("fmt");
        let fallback = if equal(world, &fmt, &text("wav")).await? {
            Val::Int(32_000)
        } else {
            Val::Int(8000)
        };
        let mut head = Val::None;
        let mut done_1 = block(async {
            head = call(
                world,
                "base64:b64decode",
                Args::new([item(
                    world,
                    &item(
                        world,
                        &data,
                        &slice(world, Val::None, Val::Int(16_384), Val::None).await?,
                    )
                    .await?,
                    &slice(
                        world,
                        Val::None,
                        op(
                            world,
                            Op::Mul,
                            &op(
                                world,
                                Op::Floor,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([item(
                                        world,
                                        &data,
                                        &slice(world, Val::None, Val::Int(16_384), Val::None)
                                            .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                                &Val::Int(4),
                            )
                            .await?,
                            &Val::Int(4),
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(fallback.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if equal(world, &fmt, &text("wav")).await? {
            if (equal(
                world,
                &item(
                    world,
                    &head,
                    &slice(world, Val::None, Val::Int(4), Val::None).await?,
                )
                .await?,
                &Val::from(vec![82, 73, 70, 70]),
            )
            .await?)
                && (equal(
                    world,
                    &item(
                        world,
                        &head,
                        &slice(world, Val::Int(8), Val::Int(12), Val::None).await?,
                    )
                    .await?,
                    &Val::from(vec![87, 65, 86, 69]),
                )
                .await?)
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([head.clone()])).await?,
                    &Val::Int(32),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                let rate = world
                    .call(
                        &world.name("builtins:int")?,
                        "from_bytes",
                        Args::new([
                            item(
                                world,
                                &head,
                                &slice(world, Val::Int(28), Val::Int(32), Val::None).await?,
                            )
                            .await?,
                            text("little"),
                        ]),
                    )
                    .await?;
                return Ok(
                    if ordered(world, &rate, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                        rate.clone()
                    } else {
                        fallback.clone()
                    },
                );
            }
            return Ok(fallback.clone());
        }
        let mut pos = Val::Int(0);
        if (equal(
            world,
            &item(
                world,
                &head,
                &slice(world, Val::None, Val::Int(3), Val::None).await?,
            )
            .await?,
            &Val::from(vec![73, 68, 51]),
        )
        .await?)
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([head.clone()])).await?,
                &Val::Int(10),
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            pos = op(
                world,
                Op::Add,
                &Val::Int(10),
                &call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:enumerate",
                                Args::new([item(
                                    world,
                                    &head,
                                    &slice(world, Val::Int(6), Val::Int(10), Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let [part_6, part_7] = unpack(world, &thing_5).await?;
                            let i_2 = part_6;
                            let b = part_7;
                            all_3.push(
                                op(
                                    world,
                                    Op::Left,
                                    &op(world, Op::And, &b, &Val::Int(127)).await?,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &Val::Int(7),
                                        &op(world, Op::Sub, &Val::Int(3), &i_2).await?,
                                    )
                                    .await?,
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?,
            )
            .await?;
        }
        let mut each_8 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    pos.clone(),
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([head.clone()])).await?,
                        &Val::Int(3),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let i = thing_9;
            let [part_10, part_11] = unpack(
                world,
                &Val::tuple([
                    item(world, &head, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?,
                    item(world, &head, &op(world, Op::Add, &i, &Val::Int(2)).await?).await?,
                ]),
            )
            .await?;
            let b1 = part_10;
            let b2 = part_11;
            if (!equal(world, &item(world, &head, &i).await?, &Val::Int(255)).await?)
                || (!equal(
                    world,
                    &op(world, Op::And, &b1, &Val::Int(224)).await?,
                    &Val::Int(224),
                )
                .await?)
            {
                continue;
            }
            let [part_12, part_13, part_14] = unpack(
                world,
                &Val::tuple([
                    op(
                        world,
                        Op::And,
                        &op(world, Op::Right, &b1, &Val::Int(3)).await?,
                        &Val::Int(3),
                    )
                    .await?,
                    op(
                        world,
                        Op::And,
                        &op(world, Op::Right, &b1, &Val::Int(1)).await?,
                        &Val::Int(3),
                    )
                    .await?,
                    op(world, Op::Right, &b2, &Val::Int(4)).await?,
                ]),
            )
            .await?;
            let version = part_12;
            let layer = part_13;
            let index = part_14;
            if (equal(world, &version, &Val::Int(1)).await?)
                || (equal(world, &layer, &Val::Int(0)).await?)
                || (contains(world, &Val::tuple([Val::Int(0), Val::Int(15)]), &index).await?)
            {
                continue;
            }
            let kbps = item(
                world,
                &item(
                    world,
                    &world.look_up("agent.media_input:_MP3_BITRATES").await?,
                    &Val::tuple([
                        Val::Bool(equal(world, &version, &Val::Int(3)).await?),
                        layer.clone(),
                    ]),
                )
                .await?,
                &index,
            )
            .await?;
            return op(world, Op::Mul, &kbps, &Val::Int(125)).await;
        }
        Ok(fallback.clone())
    })
}

/// `agent.media_input:audio_part_seconds_estimate`
fn audio_part_seconds_estimate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let known = call(
            world,
            "agent.media_input:known_audio_part_seconds",
            Args::new([part.clone()]),
        )
        .await?;
        if !known.is_none() {
            return Ok(known.clone());
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.media_input:_audio_payload",
                Args::new([part.clone()]),
            )
            .await?,
        )
        .await?;
        let data = part_1;
        let fmt = part_2;
        if !world.is_true(&data).await? {
            return Ok(Val::Float(0.0));
        }
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(1.0),
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Floor,
                        &op(
                            world,
                            Op::Mul,
                            &call(world, "builtins:len", Args::new([data.clone()])).await?,
                            &Val::Int(3),
                        )
                        .await?,
                        &Val::Int(4),
                    )
                    .await?,
                    &call(
                        world,
                        "agent.media_input:_estimated_bytes_per_second",
                        Args::new([data.clone(), fmt.clone()]),
                    )
                    .await?,
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.media_input:audio_part_context_tokens`
fn audio_part_context_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let seconds = call(
            world,
            "agent.media_input:audio_part_seconds_estimate",
            Args::new([part.clone()]),
        )
        .await?;
        Ok(if world.is_true(&seconds).await? {
            op(
                world,
                Op::Mul,
                &call(world, "builtins:int", Args::new([seconds.clone()])).await?,
                &world
                    .look_up("agent.media_input:_AUDIO_CONTEXT_TOKENS_PER_SECOND")
                    .await?,
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.media_input:_coerce_mode", coerce_mode),
    code!("agent.media_input:_main_scoped_cfg", main_scoped_cfg),
    code!(
        "agent.media_input:lookup_supports_audio",
        lookup_supports_audio
    ),
    code!(
        "agent.media_input:decide_media_input_mode",
        decide_media_input_mode
    ),
    code!(
        "agent.media_input:_resolve_ffmpeg_tool",
        resolve_ffmpeg_tool
    ),
    code!("agent.media_input:_run", run),
    code!("agent.media_input:_probe", probe),
    code!("agent.media_input:media_kind", media_kind),
    code!("agent.media_input:split_media_paths", split_media_paths),
    code!("agent.media_input:_fmt_duration", fmt_duration),
    code!(
        "agent.media_input:media_duration_label",
        media_duration_label
    ),
    code!("agent.media_input:_require_ffmpeg", require_ffmpeg),
    code!("agent.media_input:_encode_audio", encode_audio),
    code!("agent.media_input:_audio_part", audio_part),
    code!("agent.media_input:_file_errors", file_errors),
    code!("agent.media_input:_wav_seconds", wav_seconds),
    code!("agent.media_input:prepare_audio", prepare_audio),
    code!("agent.media_input:_check_readable", check_readable),
    code!("agent.media_input:frame_sampling_runs", frame_sampling_runs),
    code!("agent.media_input:_extract_frames", extract_frames),
    code!("agent.media_input:prepare_video", prepare_video),
    code!("agent.media_input:_prepare_video", prepare_video_2),
    code!(
        "agent.media_input:build_native_media_parts",
        build_native_media_parts
    ),
    code!(
        "agent.media_input:audio_context_tokens",
        audio_context_tokens
    ),
    code!("agent.media_input:_part_text", part_text),
    code!("agent.media_input:_is_audio_part", is_audio_part),
    code!("agent.media_input:video_group_path", video_group_path),
    code!("agent.media_input:audio_part_paths", audio_part_paths),
    code!("agent.media_input:_hint_seconds", hint_seconds),
    code!("agent.media_input:audio_parts_seconds", audio_parts_seconds),
    code!("agent.media_input:_audio_payload", audio_payload),
    code!(
        "agent.media_input:audio_payload_digest",
        audio_payload_digest
    ),
    code!("agent.media_input:_remember_duration", remember_duration),
    code!(
        "agent.media_input:known_audio_part_seconds",
        known_audio_part_seconds
    ),
    code!(
        "agent.media_input:_estimated_bytes_per_second",
        estimated_bytes_per_second
    ),
    code!(
        "agent.media_input:audio_part_seconds_estimate",
        audio_part_seconds_estimate
    ),
    code!(
        "agent.media_input:audio_part_context_tokens",
        audio_part_context_tokens
    ),
];
