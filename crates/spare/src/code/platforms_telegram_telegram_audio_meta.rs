//! `plugins.platforms.telegram.telegram_audio_meta` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_audio_meta:_probe_voice_duration_seconds`
fn probe_voice_duration_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut secs = Val::None;
        if equal(
            world,
            &world
                .call(
                    &item(
                        world,
                        &call(world, "posixpath:splitext", Args::new([path.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text(".wav"),
        )
        .await?
        {
            let mut done_1 = block(async {
let wave = world.look_up("wave").await?;
let scope_2 = world.call(&wave, "open", Args::new([path.clone(), text("rb")])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let wf = entered_4;
let rate = { let first_5 = world.call(&wf, "getframerate", Args::default()).await?;
if world.is_true(&first_5).await? { first_5 } else { Val::Int(0) } };
secs = if world.is_true(&rate).await? { call(world, "plugins.platforms.telegram.telegram_audio_meta:_coerce_duration_seconds", Args::new([op(world, Op::Div, &world.call(&wf, "getnframes", Args::default()).await?, &call(world, "builtins:float", Args::new([rate.clone()])).await?).await?])).await? } else { Val::None };
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if !secs.is_none() {
return Ok(Flow::Return(secs.clone()));
}
Ok(Flow::Next)
}).await;
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_7 = block(async {
            let mutagen = world.look_up("mutagen").await?;
            secs = call(
                world,
                "plugins.platforms.telegram.telegram_audio_meta:_coerce_duration_seconds",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world
                                    .call(&mutagen, "File", Args::new([path.clone()]))
                                    .await?,
                                text("info"),
                                Val::None,
                            ]),
                        )
                        .await?,
                        text("length"),
                        Val::None,
                    ]),
                )
                .await?]),
            )
            .await?;
            if !secs.is_none() {
                return Ok(Flow::Return(secs.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_9 = block(async {
let shutil = world.look_up("shutil").await?;
let subprocess = world.look_up("subprocess").await?;
if world.is_true(&world.call(&shutil, "which", Args::new([text("ffprobe")])).await?).await? {
let proc = world.call(&subprocess, "run", Args::new([list(vec![text("ffprobe"), text("-v"), text("error"), text("-show_entries"), text("format=duration"), text("-of"), text("default=noprint_wrappers=1:nokey=1"), path.clone()])]).with("stdin", world.get(&subprocess, "DEVNULL").await?).with("capture_output", Val::Bool(true)).with("text", Val::Bool(true)).with("encoding", text("utf-8")).with("errors", text("replace")).with("timeout", Val::Int(5)).with("check", Val::Bool(false))).await?;
if equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.telegram_audio_meta:_coerce_duration_seconds", Args::new([world.call(&world.get(&proc, "stdout").await?, "strip", Args::default()).await?])).await?));
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_9 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_audio_meta:audio_player_fields`
fn audio_player_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_true(&call(world, "shutil:which", Args::new([text("ffprobe")])).await?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let fields = NewDict::default().done();
        let mut blob = Val::None;
        let mut done_1 = block(async {
            let proc = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("ffprobe"),
                    text("-v"),
                    text("error"),
                    text("-show_entries"),
                    text("format_tags=artist,title:stream=codec_type"),
                    text("-of"),
                    text("json"),
                    path.clone(),
                ])])
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", Val::Int(10))
                .with("check", Val::Bool(false)),
            )
            .await?;
            blob = if equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
                call(
                    world,
                    "json:loads",
                    Args::new([{
                        let first_2 = world.get(&proc, "stdout").await?;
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
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.telegram_audio_meta:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[Telegram] audio tag probe failed for %s"),
                                path.clone(),
                            ])
                            .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let tags = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_7 = world
                                .call(
                                    &{
                                        let first_8 = world
                                            .call(&blob, "get", Args::new([text("format")]))
                                            .await?;
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("tags")]),
                                )
                                .await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_6).await?;
                let k = part_9;
                let v = part_10;
                new_4.put(
                    world.call(&k, "lower", Args::default()).await?,
                    world
                        .call(
                            &call(world, "builtins:str", Args::new([v.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
            }
            new_4.done()
        };
        let mut each_11 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("artist"), text("performer")]),
                Val::tuple([text("title"), text("title")]),
            ]),
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            let tag = part_13;
            let field = part_14;
            if world
                .is_true(&world.call(&tags, "get", Args::new([tag.clone()])).await?)
                .await?
            {
                put_item(
                    world,
                    &fields,
                    &field,
                    item(
                        world,
                        &item(world, &tags, &tag).await?,
                        &slice(world, Val::None, Val::Int(256), Val::None).await?,
                    )
                    .await?,
                )
                .await?;
            }
        }
        let has_cover = Val::Bool({
            let mut found_15 = false;
            let mut each_17 = Each::of(world, &{
                let first_19 = world
                    .call(&blob, "get", Args::new([text("streams")]))
                    .await?;
                if world.is_true(&first_19).await? {
                    first_19
                } else {
                    list(vec![])
                }
            })
            .await?;
            'search_16: while let Some(thing_18) = each_17.next(world).await? {
                let s = thing_18;
                if (equal(
                    world,
                    &world
                        .call(&s, "get", Args::new([text("codec_type")]))
                        .await?,
                    &text("video"),
                )
                .await?)
                {
                    found_15 = true;
                    break 'search_16;
                }
            }
            found_15
        });
        if world.is_true(&has_cover).await? {
            let cover = call(
                world,
                "plugins.platforms.telegram.telegram_audio_meta:_extract_cover_jpeg",
                Args::new([path.clone()]),
            )
            .await?;
            if world.is_true(&cover).await? {
                put_item(world, &fields, &text("thumbnail_path"), cover.clone()).await?;
            }
        }
        Ok(fields.clone())
    })
}

/// `plugins.platforms.telegram.telegram_audio_meta:_probe_video_geometry`
fn probe_video_geometry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            let shutil = world.look_up("shutil").await?;
            let subprocess = world.look_up("subprocess").await?;
            if !(world
                .is_true(
                    &world
                        .call(&shutil, "which", Args::new([text("ffprobe")]))
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(NewDict::default().done()));
            }
            let proc = world
                .call(
                    &subprocess,
                    "run",
                    Args::new([list(vec![
                        text("ffprobe"),
                        text("-v"),
                        text("error"),
                        text("-select_streams"),
                        text("v:0"),
                        text("-show_entries"),
                        text("stream=width,height"),
                        text("-show_entries"),
                        text("format=duration"),
                        text("-of"),
                        text("json"),
                        path.clone(),
                    ])])
                    .with("stdin", world.get(&subprocess, "DEVNULL").await?)
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(20))
                    .with("check", Val::Bool(false)),
                )
                .await?;
            if !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
                return Ok(Flow::Return(NewDict::default().done()));
            }
            let blob = call(
                world,
                "json:loads",
                Args::new([{
                    let first_2 = world.get(&proc, "stdout").await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("{}")
                    }
                }]),
            )
            .await?;
            let streams = {
                let first_3 = world
                    .call(&blob, "get", Args::new([text("streams")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    list(vec![])
                }
            };
            if !world.is_true(&streams).await? {
                return Ok(Flow::Return(NewDict::default().done()));
            }
            let geometry = {
                let new_4 = NewDict::default();
                new_4.put(
                    text("width"),
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(
                            world,
                            &item(world, &streams, &Val::Int(0)).await?,
                            &text("width"),
                        )
                        .await?]),
                    )
                    .await?,
                );
                new_4.put(
                    text("height"),
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(
                            world,
                            &item(world, &streams, &Val::Int(0)).await?,
                            &text("height"),
                        )
                        .await?]),
                    )
                    .await?,
                );
                new_4.done()
            };
            let duration = call(
                world,
                "plugins.platforms.telegram.telegram_audio_meta:_coerce_duration_seconds",
                Args::new([world
                    .call(
                        &{
                            let first_5 = world
                                .call(&blob, "get", Args::new([text("format")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("duration")]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&duration).await? {
                put_item(world, &geometry, &text("duration"), duration.clone()).await?;
            }
            return Ok(Flow::Return(geometry.clone()));
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.telegram_audio_meta:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[Telegram] video geometry probe failed for %s"),
                                path.clone(),
                            ])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `plugins.platforms.telegram.telegram_audio_meta:_video_thumbnail_jpeg`
fn video_thumbnail_jpeg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let duration = locals.take("duration");
        call(
            world,
            "plugins.platforms.telegram.telegram_audio_meta:fit_thumbnail_jpeg",
            Args::new([path.clone()])
                .with(
                    "seek",
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(1),
                            call(
                                world,
                                "builtins:int",
                                Args::new([op(
                                    world,
                                    Op::Mul,
                                    &{
                                        let first_1 = duration.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            Val::Int(3)
                                        }
                                    },
                                    &Val::Float(0.25),
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .with("timeout", Val::Int(30)),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_audio_meta:_probe_voice_duration_seconds",
        probe_voice_duration_seconds
    ),
    code!(
        "plugins.platforms.telegram.telegram_audio_meta:audio_player_fields",
        audio_player_fields
    ),
    code!(
        "plugins.platforms.telegram.telegram_audio_meta:_probe_video_geometry",
        probe_video_geometry
    ),
    code!(
        "plugins.platforms.telegram.telegram_audio_meta:_video_thumbnail_jpeg",
        video_thumbnail_jpeg
    ),
];
