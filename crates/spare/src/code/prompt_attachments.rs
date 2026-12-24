//! `tui_gateway.prompt_attachments` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `tui_gateway.prompt_attachments:_b64_payload`
fn b64_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let data_url_re = locals.take("data_url_re");
        let flags = locals.take("flags");
        let max_bytes = locals.take("max_bytes");
        let label = locals.take("label");
        let base64 = world.look_up("base64").await?;
        let re = world.look_up("re").await?;
        let mut cleaned = world
            .call(
                &{
                    let first_1 = raw.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let mut m = Val::None;
        if world
            .is_true(&{
                m = world
                    .call(
                        &re,
                        "match",
                        Args::new([data_url_re.clone(), cleaned.clone(), flags.clone()]),
                    )
                    .await?;
                m.clone()
            })
            .await?
        {
            cleaned = world.call(&m, "group", Args::new([Val::Int(1)])).await?;
        }
        cleaned = world
            .call(
                &re,
                "sub",
                Args::new([text("\\s+"), text(""), cleaned.clone()]),
            )
            .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
            &op(
                world,
                Op::Mul,
                &Val::Int(4),
                &op(
                    world,
                    Op::Floor,
                    &op(world, Op::Add, &max_bytes, &Val::Int(2)).await?,
                    &Val::Int(3),
                )
                .await?,
            )
            .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let padding = op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .call(&cleaned, "rstrip", Args::new([text("=")]))
                        .await?]),
                )
                .await?,
            )
            .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OverflowError",
                    Args::new([call(
                        world,
                        "tui_gateway.prompt_attachments:_too_large",
                        Args::new([
                            label.clone(),
                            op(
                                world,
                                Op::Sub,
                                &op(
                                    world,
                                    Op::Floor,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &call(world, "builtins:len", Args::new([cleaned.clone()]))
                                            .await?,
                                        &Val::Int(3),
                                    )
                                    .await?,
                                    &Val::Int(4),
                                )
                                .await?,
                                &padding,
                            )
                            .await?,
                            max_bytes.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        let payload = world
            .call(
                &base64,
                "b64decode",
                Args::new([cleaned.clone()]).with("validate", Val::Bool(true)),
            )
            .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([payload.clone()])).await?,
            &max_bytes,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OverflowError",
                    Args::new([call(
                        world,
                        "tui_gateway.prompt_attachments:_too_large",
                        Args::new([
                            label.clone(),
                            call(world, "builtins:len", Args::new([payload.clone()])).await?,
                            max_bytes.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(payload.clone())
    })
}

/// `tui_gateway.prompt_attachments:_decode_attach_base64`
fn decode_attach_base64(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mime_prefix = locals.take("mime_prefix");
        let max_bytes = locals.take("max_bytes");
        let label = locals.take("label");
        let re = world.look_up("re").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "tui_gateway.prompt_attachments:_b64_payload",
                    Args::new([
                        raw.clone(),
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("^data:");
                            shown_2 += &shown(
                                world,
                                &world
                                    .call(&re, "escape", Args::new([mime_prefix.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_2.push_str("[a-zA-Z0-9.+-]*;base64,(.*)$");
                            Val::from(shown_2)
                        },
                        world.get(&re, "DOTALL").await?,
                    ])
                    .with("max_bytes", max_bytes.clone())
                    .with("label", label.clone()),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OverflowError")?).await? {
                done_1 = block(async {
                    return Err(error_3.clone());
                })
                .await;
            } else if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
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

/// `tui_gateway.prompt_attachments:stage_image_bytes`
fn stage_image_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut directory = locals.take("directory");
        let img_bytes = locals.take("img_bytes");
        let ext = locals.take("ext");
        let prefix = locals.take("prefix");
        let os = world.look_up("os").await?;
        let path = world.look_up("pathlib:Path").await?;
        let tempfile = world.look_up("tempfile").await?;
        directory = world
            .call(&path, "__call__", Args::new([directory.clone()]))
            .await?;
        world
            .call(
                &directory,
                "mkdir",
                Args::default()
                    .with("mode", Val::Int(448))
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &tempfile,
                    "mkstemp",
                    Args::default()
                        .with("dir", directory.clone())
                        .with("prefix", op(world, Op::Add, &prefix, &text("_")).await?)
                        .with("suffix", ext.clone()),
                )
                .await?,
        )
        .await?;
        let fd = part_1;
        let name = part_2;
        let path_2 = world
            .call(&path, "__call__", Args::new([name.clone()]))
            .await?;
        let mut done_3 = block(async {
            let scope_4 = world
                .call(&os, "fdopen", Args::new([fd.clone(), text("wb")]))
                .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let output = entered_6;
                world
                    .call(&output, "write", Args::new([img_bytes.clone()]))
                    .await?;
                world.call(&output, "flush", Args::default()).await?;
                world
                    .call(
                        &os,
                        "fsync",
                        Args::new([world.call(&output, "fileno", Args::default()).await?]),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_3 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:BaseException")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &path_2,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    return Err(error_7.clone());
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(path_2.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("tui_gateway.prompt_attachments:_b64_payload", b64_payload),
    code!(
        "tui_gateway.prompt_attachments:_decode_attach_base64",
        decode_attach_base64
    ),
    code!(
        "tui_gateway.prompt_attachments:stage_image_bytes",
        stage_image_bytes
    ),
];
