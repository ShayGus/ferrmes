//! `cron.scheduler_delivery_media` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_delivery_media:_send_media_via_adapter`
fn send_media_via_adapter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let mut media_files = locals.take("media_files");
        let metadata = locals.take("metadata");
        let loop_ = locals.take("loop");
        let job = locals.take("job");
        let platform = locals.take("platform");
        let force_document = locals.take("force_document");
        let note_target_error = world
            .look_up("cron.scheduler_delivery:_note_target_error")
            .await?;
        let script = world.look_up("cron.scheduler_script").await?;
        let baseplatformadapter = world
            .look_up("gateway.platforms.base:BasePlatformAdapter")
            .await?;
        let should_send_media_as_audio = world
            .look_up("gateway.platforms.base:should_send_media_as_audio")
            .await?;
        let validate_media_delivery_path = world
            .look_up("gateway.platforms.base:validate_media_delivery_path")
            .await?;
        let safe_schedule_threadsafe = world
            .look_up("agent.async_utils:safe_schedule_threadsafe")
            .await?;
        let job_ref = {
            let new_1 = NewDict::default();
            new_1.put(
                text("id"),
                world
                    .call(&job, "get", Args::new([text("id"), text("?")]))
                    .await?,
            );
            new_1.done()
        };
        let errors = list(vec![]);
        let requested = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &{
                let first_5 = media_files.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_4).await?;
                let p = part_6;
                let v = part_7;
                all_2.push(Val::tuple([
                    call(world, "builtins:str", Args::new([p.clone()])).await?,
                    v.clone(),
                ]));
            }
            all_2
        });
        media_files = world
            .call(
                &baseplatformadapter,
                "filter_media_delivery_paths",
                Args::new([media_files.clone()]),
            )
            .await?;
        let kept = set(world, {
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &media_files).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let p = part_11;
                let _unused = part_12;
                all_8.push(p.clone());
            }
            all_8
        })
        .await?;
        let mut dropped = Val::None;
        let mut each_13 = Each::of(world, &requested).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16] = unpack(world, &thing_14).await?;
            let raw_path = part_15;
            let _v = part_16;
            let mut done_17 = block(async {
                dropped = Val::Bool(
                    !contains(
                        world,
                        &kept,
                        &world
                            .call(
                                &validate_media_delivery_path,
                                "__call__",
                                Args::new([raw_path.clone()]),
                            )
                            .await?,
                    )
                    .await?,
                );
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_18) = &done_17 {
                let error_18 = error_18.clone();
                if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
                    done_17 = block(async {
                        dropped = Val::Bool(true);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_17? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world.is_true(&dropped).await? {
                world
                    .call(
                        &errors,
                        "append",
                        Args::new([{
                            let mut shown_19 = String::new();
                            shown_19.push_str("attachment dropped by media path policy: ");
                            shown_19 += &shown(world, &raw_path, ' ', "").await?;
                            Val::from(shown_19)
                        }]),
                    )
                    .await?;
            }
        }
        let route_platform = if !platform.is_none() {
            platform.clone()
        } else {
            call(
                world,
                "builtins:getattr",
                Args::new([adapter.clone(), text("platform"), Val::None]),
            )
            .await?
        };
        let mut ext = Val::None;
        let mut method = Val::None;
        let mut path_kw = Val::None;
        let mut extra = Val::None;
        let mut coro = Val::None;
        let mut future = Val::None;
        let mut result = Val::None;
        let mut raw = Val::None;
        let mut e = Val::None;
        let mut each_20 = Each::of(world, &media_files).await?;
        while let Some(thing_21) = each_20.next(world).await? {
            let [part_22, part_23] = unpack(world, &thing_21).await?;
            let media_path = part_22;
            let is_voice = part_23;
            let mut done_24 = block(async {
                ext = world
                    .call(
                        &world
                            .get(
                                &call(
                                    world,
                                    "cron.scheduler_delivery_media:Path",
                                    Args::new([media_path.clone()]),
                                )
                                .await?,
                                "suffix",
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &should_send_media_as_audio,
                                "__call__",
                                Args::new([route_platform.clone(), ext.clone()])
                                    .with("is_voice", is_voice.clone()),
                            )
                            .await?,
                    )
                    .await?
                {
                    let [part_25, part_26] =
                        unpack(world, &Val::tuple([text("send_voice"), text("audio_path")]))
                            .await?;
                    method = part_25;
                    path_kw = part_26;
                } else if contains(
                    world,
                    &world
                        .look_up("cron.scheduler_delivery_media:_VIDEO_EXTS")
                        .await?,
                    &ext,
                )
                .await?
                {
                    let [part_27, part_28] =
                        unpack(world, &Val::tuple([text("send_video"), text("video_path")]))
                            .await?;
                    method = part_27;
                    path_kw = part_28;
                } else if (contains(
                    world,
                    &world
                        .look_up("cron.scheduler_delivery_media:_IMAGE_EXTS")
                        .await?,
                    &ext,
                )
                .await?)
                    && !world.is_true(&force_document).await?
                {
                    let [part_29, part_30] = unpack(
                        world,
                        &Val::tuple([text("send_image_file"), text("image_path")]),
                    )
                    .await?;
                    method = part_29;
                    path_kw = part_30;
                } else {
                    let [part_31, part_32] = unpack(
                        world,
                        &Val::tuple([text("send_document"), text("file_path")]),
                    )
                    .await?;
                    method = part_31;
                    path_kw = part_32;
                }
                extra = if equal(world, &method, &text("send_voice")).await? {
                    {
                        let new_33 = NewDict::default();
                        new_33.put(text("is_voice"), is_voice.clone());
                        new_33.done()
                    }
                } else {
                    NewDict::default().done()
                };
                coro = world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([adapter.clone(), method.clone()]),
                        )
                        .await?,
                        "__call__",
                        Args::default()
                            .with("chat_id", chat_id.clone())
                            .with("metadata", metadata.clone())
                            .all_named(
                                &{
                                    let new_34 = NewDict::default();
                                    new_34.put(path_kw.clone(), media_path.clone());
                                    new_34.done()
                                },
                                world,
                            )
                            .await?
                            .all_named(&extra, world)
                            .await?,
                    )
                    .await?;
                future = world
                    .call(
                        &safe_schedule_threadsafe,
                        "__call__",
                        Args::new([coro.clone(), loop_.clone()]),
                    )
                    .await?;
                if future.is_none() {
                    world
                        .call(
                            &note_target_error,
                            "__call__",
                            Args::new([
                                job_ref.clone(),
                                {
                                    let mut shown_35 = String::new();
                                    shown_35.push_str("cannot send media ");
                                    shown_35 += &shown(world, &media_path, ' ', "").await?;
                                    shown_35.push_str(": gateway loop unavailable");
                                    Val::from(shown_35)
                                },
                                errors.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(errors.clone()));
                }
                let mut done_36 = block(async {
                    result = world
                        .call(
                            &future,
                            "result",
                            Args::default().with(
                                "timeout",
                                world
                                    .call(
                                        &script,
                                        "_media_send_timeout_for",
                                        Args::new([media_path.clone()]),
                                    )
                                    .await?,
                            ),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_37) = &done_36 {
                    let error_37 = error_37.clone();
                    if takes(world, &error_37, &world.name("builtins:TimeoutError")?).await? {
                        done_36 = block(async {
                            world.call(&future, "cancel", Args::default()).await?;
                            return Err(error_37.clone());
                        })
                        .await;
                    }
                }
                match done_36? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                raw = call(
                    world,
                    "builtins:getattr",
                    Args::new([result.clone(), text("raw_response"), Val::None]),
                )
                .await?;
                if world.is_true(&result).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([result.clone(), text("success"), Val::Bool(false)]),
                            )
                            .await?,
                        )
                        .await?
                    && world
                        .is_instance(&raw, &world.name("builtins:dict")?)
                        .await?
                    && world
                        .is_true(
                            &world
                                .call(&raw, "get", Args::new([text("ambiguous")]))
                                .await?,
                        )
                        .await?
                {
                    put_item(world, &job, &text("_media_ack_lost"), Val::Bool(true)).await?;
                } else if world.is_true(&result).await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([result.clone(), text("success"), Val::Bool(true)]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    world
                        .call(
                            &note_target_error,
                            "__call__",
                            Args::new([
                                job_ref.clone(),
                                {
                                    let mut shown_38 = String::new();
                                    shown_38.push_str("media send failed for ");
                                    shown_38 += &shown(world, &media_path, ' ', "").await?;
                                    shown_38.push_str(": ");
                                    shown_38 += &shown(
                                        world,
                                        &call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([
                                                result.clone(),
                                                text("error"),
                                                text("unknown"),
                                            ]),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_38)
                                },
                                errors.clone(),
                            ]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_39) = &done_24 {
                let error_39 = error_39.clone();
                if takes(world, &error_39, &world.name("builtins:Exception")?).await? {
                    e = Val::from(error_39.clone());
                    done_24 = block(async {
                        world
                            .call(
                                &note_target_error,
                                "__call__",
                                Args::new([
                                    job_ref.clone(),
                                    {
                                        let mut shown_40 = String::new();
                                        shown_40.push_str("failed to send media ");
                                        shown_40 += &shown(world, &media_path, ' ', "").await?;
                                        shown_40.push_str(": ");
                                        shown_40 += &shown(
                                            world,
                                            &{
                                                let first_41 = call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([e.clone()]),
                                                )
                                                .await?;
                                                if world.is_true(&first_41).await? {
                                                    first_41
                                                } else {
                                                    world
                                                        .get(
                                                            &call(
                                                                world,
                                                                "builtins:type",
                                                                Args::new([e.clone()]),
                                                            )
                                                            .await?,
                                                            "__name__",
                                                        )
                                                        .await?
                                                }
                                            },
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_40)
                                    },
                                    errors.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_24? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(errors.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.scheduler_delivery_media:_send_media_via_adapter",
    send_media_via_adapter
)];
