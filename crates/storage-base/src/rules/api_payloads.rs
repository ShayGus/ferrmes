//! `session_rules.api_payloads` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.api_payloads:data_url_bytes`
fn data_url_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&url, "partition", Args::new([text(",")]))
                .await?,
        )
        .await?;
        let header = part_1;
        let _unused = part_2;
        let encoded = part_3;
        let mime = world
            .call(
                &world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &item(
                                        world,
                                        &header,
                                        &slice(
                                            world,
                                            call(world, "builtins:len", Args::new([text("data:")]))
                                                .await?,
                                            Val::None,
                                            Val::None,
                                        )
                                        .await?,
                                    )
                                    .await?,
                                    "split",
                                    Args::new([text(";"), Val::Int(1)]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.call(&url, "lower", Args::default()).await?,
                        "startswith",
                        Args::new([text("data:")]),
                    )
                    .await?,
            )
            .await?)
            || (!contains(
                world,
                &world.look_up("session_rules.api_payloads:MIME_EXT").await?,
                &mime,
            )
            .await?)
            || (!contains(
                world,
                &world.call(&header, "lower", Args::default()).await?,
                &text(";base64"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_4 = block(async {
            return Ok(Flow::Return(Val::tuple([
                mime.clone(),
                call(
                    world,
                    "base64:b64decode",
                    Args::new([encoded.clone()]).with("validate", Val::Bool(true)),
                )
                .await?,
            ])));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `session_rules.api_payloads:_compacted`
fn compacted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let media = locals.take("media");
        if !(world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&media).await?
        {
            return Ok(Val::None);
        }
        let [part_4, part_5, part_6] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:iter",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &media).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let reference = thing_3;
                            all_1.push(item(world, &reference, &text("sha256")).await?);
                        }
                        all_1
                    })]),
                )
                .await?,
                list(vec![]),
                Val::Bool(false),
            ]),
        )
        .await?;
        let digests = part_4;
        let parts = part_5;
        let mut changed = part_6;
        let mut each_7 = Each::of(world, &content).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let mut part = thing_8;
            let url = if world
                .is_instance(&part, &world.name("builtins:dict")?)
                .await?
                && (equal(
                    world,
                    &world.call(&part, "get", Args::new([text("type")])).await?,
                    &text("image_url"),
                )
                .await?)
            {
                world
                    .call(
                        &{
                            let first_9 = world
                                .call(&part, "get", Args::new([text("image_url")]))
                                .await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("url"), text("")]),
                    )
                    .await?
            } else {
                text("")
            };
            let decoded = if world.is_true(&url).await? {
                call(
                    world,
                    "session_rules.api_payloads:data_url_bytes",
                    Args::new([url.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            let digest = if !decoded.is_none() {
                call(
                    world,
                    "builtins:next",
                    Args::new([digests.clone(), Val::None]),
                )
                .await?
            } else {
                Val::None
            };
            if !decoded.is_none()
                && !digest.is_none()
                && (equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hashlib:sha256",
                                Args::new([item(world, &decoded, &Val::Int(1)).await?]),
                            )
                            .await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                    &digest,
                )
                .await?)
            {
                part = {
                    let new_10 = NewDict::default();
                    new_10.all(&part, world).await?;
                    new_10.put(text("image_url"), {
                        let new_11 = NewDict::default();
                        new_11
                            .all(&item(world, &part, &text("image_url")).await?, world)
                            .await?;
                        new_11.put(
                            text("url"),
                            op(
                                world,
                                Op::Add,
                                &world.look_up("session_rules.api_payloads:RETAINED").await?,
                                &digest,
                            )
                            .await?,
                        );
                        new_11.done()
                    });
                    new_10.done()
                };
                changed = Val::Bool(true);
            }
            world
                .call(&parts, "append", Args::new([part.clone()]))
                .await?;
        }
        Ok(if world.is_true(&changed).await? {
            parts.clone()
        } else {
            Val::None
        })
    })
}

/// `session_rules.api_payloads:_without_audio`
fn without_audio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if !(world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?)
            || !({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &content).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if world.is_instance(&p, &world.name("builtins:dict")?).await?
                        && (equal(
                            world,
                            &world.call(&p, "get", Args::new([text("type")])).await?,
                            &text("input_audio"),
                        )
                        .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(Val::None);
        }
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &content).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let p = thing_7;
                all_5.push(
                    if world.is_instance(&p, &world.name("builtins:dict")?).await?
                        && (equal(
                            world,
                            &world.call(&p, "get", Args::new([text("type")])).await?,
                            &text("input_audio"),
                        )
                        .await?)
                    {
                        call(
                            world,
                            "builtins:dict",
                            Args::new([world
                                .look_up("session_rules.api_payloads:AUDIO_OMITTED")
                                .await?]),
                        )
                        .await?
                    } else {
                        p.clone()
                    },
                );
            }
            all_5
        }))
    })
}

/// `session_rules.api_payloads:carries_audio`
fn carries_audio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let data = if world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&payload, "get", Args::new([text("api_turn_v1")]))
                .await?
        } else {
            Val::None
        };
        let history = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&data, "get", Args::new([text("history")]))
                .await?
        } else {
            Val::None
        };
        Ok({
            let first_10 = Val::Bool(
                !call(
                    world,
                    "session_rules.api_payloads:_without_audio",
                    Args::new([world
                        .call(&payload, "get", Args::new([text("text")]))
                        .await?]),
                )
                .await?
                .is_none(),
            );
            if world.is_true(&first_10).await? {
                first_10
            } else {
                {
                    let first_9 = Val::Bool(
                        world
                            .is_instance(&history, &world.name("builtins:list")?)
                            .await?,
                    );
                    if world.is_true(&first_9).await? {
                        Val::Bool({
                            let mut found_1 = false;
                            let mut each_3 = Each::of(world, &history).await?;
                            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                                let m = thing_4;
                                if world.is_instance(&m, &world.name("builtins:dict")?).await? && {
                                    let mut found_5 = false;
                                    let mut each_7 = Each::of(
                                        world,
                                        &Val::tuple([text("content"), text("api_content")]),
                                    )
                                    .await?;
                                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                                        let k = thing_8;
                                        if !call(
                                            world,
                                            "session_rules.api_payloads:_without_audio",
                                            Args::new([world
                                                .call(&m, "get", Args::new([k.clone()]))
                                                .await?]),
                                        )
                                        .await?
                                        .is_none()
                                        {
                                            found_5 = true;
                                            break 'search_6;
                                        }
                                    }
                                    found_5
                                } {
                                    found_1 = true;
                                    break 'search_2;
                                }
                            }
                            found_1
                        })
                    } else {
                        first_9
                    }
                }
            }
        })
    })
}

/// `session_rules.api_payloads:history_without_audio`
fn history_without_audio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let history = locals.take("history");
        if !(world
            .is_instance(&history, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(history.clone());
        }
        let out = list(vec![]);
        let mut changes = Val::None;
        let mut s = Val::None;
        let mut each_1 = Each::of(world, &history).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut m = thing_2;
            if world.is_instance(&m, &world.name("builtins:dict")?).await? {
                changes = {
                    let new_3 = NewDict::default();
                    let mut each_4 =
                        Each::of(world, &Val::tuple([text("content"), text("api_content")]))
                            .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let k = thing_5;
                        if !(!{
                            s = call(
                                world,
                                "session_rules.api_payloads:_without_audio",
                                Args::new([world.call(&m, "get", Args::new([k.clone()])).await?]),
                            )
                            .await?;
                            s.clone()
                        }
                        .is_none())
                        {
                            continue;
                        }
                        new_3.put(k.clone(), s.clone());
                    }
                    new_3.done()
                };
                m = if world.is_true(&changes).await? {
                    {
                        let new_6 = NewDict::default();
                        new_6.all(&m, world).await?;
                        new_6.all(&changes, world).await?;
                        new_6.done()
                    }
                } else {
                    m.clone()
                };
            }
            world.call(&out, "append", Args::new([m.clone()])).await?;
        }
        Ok(out.clone())
    })
}

/// `session_rules.api_payloads:compacted_api_payload`
fn compacted_api_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let request_id = locals.take("request_id");
        let data = item(world, &payload, &text("api_turn_v1")).await?;
        let mut text_ = call(
            world,
            "session_rules.api_payloads:_compacted",
            Args::new([
                world
                    .call(&payload, "get", Args::new([text("text")]))
                    .await?,
                world.call(&data, "get", Args::new([text("media")])).await?,
            ]),
        )
        .await?;
        text_ = {
            let first_1 = call(
                world,
                "session_rules.api_payloads:_without_audio",
                Args::new([if text_.is_none() {
                    world
                        .call(&payload, "get", Args::new([text("text")]))
                        .await?
                } else {
                    text_.clone()
                }]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text_.clone()
            }
        };
        let history = world
            .call(&data, "get", Args::new([text("history")]))
            .await?;
        let drop = {
            let first_2 = Val::Bool(
                world
                    .is_instance(&history, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(&request_id, "startswith", Args::new([text("responses:")]))
                                .await?,
                        )
                        .await?),
                )
            } else {
                first_2
            }
        };
        let mut kept = if world.is_true(&drop).await?
            || !(world
                .is_instance(&history, &world.name("builtins:list")?)
                .await?)
        {
            Val::None
        } else {
            call(
                world,
                "session_rules.api_payloads:history_without_audio",
                Args::new([history.clone()]),
            )
            .await?
        };
        if equal(world, &kept, &history).await? {
            kept = Val::None;
        }
        if text_.is_none() && !world.is_true(&drop).await? && kept.is_none() {
            return Ok(Val::None);
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.all(&payload, world).await?;
            new_3.put(
                text("text"),
                if text_.is_none() {
                    world
                        .call(&payload, "get", Args::new([text("text")]))
                        .await?
                } else {
                    text_.clone()
                },
            );
            new_3.put(
                text("api_turn_v1"),
                if world.is_true(&drop).await? {
                    {
                        let new_4 = NewDict::default();
                        new_4.all(&data, world).await?;
                        new_4.put(text("history"), Val::None);
                        new_4.done()
                    }
                } else {
                    if !kept.is_none() {
                        {
                            let new_5 = NewDict::default();
                            new_5.all(&data, world).await?;
                            new_5.put(text("history"), kept.clone());
                            new_5.done()
                        }
                    } else {
                        data.clone()
                    }
                },
            );
            new_3.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.api_payloads:data_url_bytes", data_url_bytes),
    code!("session_rules.api_payloads:_compacted", compacted),
    code!("session_rules.api_payloads:_without_audio", without_audio),
    code!("session_rules.api_payloads:carries_audio", carries_audio),
    code!(
        "session_rules.api_payloads:history_without_audio",
        history_without_audio
    ),
    code!(
        "session_rules.api_payloads:compacted_api_payload",
        compacted_api_payload
    ),
];
