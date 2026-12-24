//! `agent.terminal_image` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.terminal_image:_is_wezterm`
fn is_wezterm(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "os:environ.get",
                                Args::new([text("TERM_PROGRAM"), text("")]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &text("wezterm"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([
                        call(world, "os:environ.get", Args::new([text("WEZTERM_PANE")])).await?,
                    ]),
                )
                .await?
            }
        })
    })
}

/// `agent.terminal_image:detect_terminal_graphics`
fn detect_terminal_graphics(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let term = world
            .call(
                &call(world, "os:environ.get", Args::new([text("TERM"), text("")])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let term_program = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("TERM_PROGRAM"), text("")]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if equal(world, &term_program, &text("vscode")).await? {
            return Ok(text("unicode"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("KITTY_WINDOW_ID")]),
                )
                .await?,
            )
            .await?
            || (contains(world, &term, &text("kitty")).await?)
            || (contains(world, &term, &text("ghostty")).await?)
            || (equal(world, &term_program, &text("ghostty")).await?)
            || world
                .is_true(&call(world, "agent.terminal_image:_is_wezterm", Args::default()).await?)
                .await?
        {
            return Ok(text("kitty"));
        }
        if (equal(world, &term_program, &text("iterm.app")).await?)
            || world
                .is_true(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("ITERM_SESSION_ID")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text("iterm"));
        }
        if (equal(world, &term_program, &text("mintty")).await?)
            || (contains(world, &term, &text("foot")).await?)
            || (contains(world, &term, &text("mlterm")).await?)
            || (contains(world, &term, &text("sixel")).await?)
        {
            return Ok(text("sixel"));
        }
        Ok(text("unicode"))
    })
}

/// `agent.terminal_image:supports_iterm_images`
fn supports_iterm_images(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(
            world,
            &world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("TERM_PROGRAM"), text("")]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("vscode"),
        )
        .await?
        {
            return Ok(Val::Bool(matches!(
                world.look_up("agent.terminal_image:_VSCODE_IMAGES").await?,
                Val::Bool(true)
            )));
        }
        Ok({
            let first_2 = Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "agent.terminal_image:detect_terminal_graphics",
                        Args::default(),
                    )
                    .await?,
                    &text("iterm"),
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 =
                        call(world, "agent.terminal_image:_is_wezterm", Args::default()).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Bool(
                            contains(
                                world,
                                &world.look_up("os:environ").await?,
                                &text("KONSOLE_VERSION"),
                            )
                            .await?,
                        )
                    }
                }
            }
        })
    })
}

/// `agent.terminal_image:probe_vscode_images`
fn probe_vscode_images(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if (!world
            .look_up("agent.terminal_image:_VSCODE_IMAGES")
            .await?
            .is_none())
            || (!equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("TERM_PROGRAM"), text("")]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("vscode"),
            )
            .await?)
        {
            return world.look_up("agent.terminal_image:_VSCODE_IMAGES").await;
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([text("SSH_CONNECTION"), text("SSH_CLIENT"), text("SSH_TTY")]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let v = thing_4;
                if (world
                    .is_true(&call(world, "os:environ.get", Args::new([v.clone()])).await?)
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::None);
        }
        let mut select = Val::None;
        let mut sys = Val::None;
        let mut termios = Val::None;
        let mut time = Val::None;
        let mut tty = Val::None;
        let mut done_5 = block(async {
            select = world.look_up("select").await?;
            sys = world.look_up("sys").await?;
            termios = world.look_up("termios").await?;
            time = world.look_up("time").await?;
            tty = world.look_up("tty").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ImportError")?).await? {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(
                &world
                    .call(&world.get(&sys, "stdin").await?, "isatty", Args::default())
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&world.get(&sys, "stdout").await?, "isatty", Args::default())
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let fd = world
            .call(&world.get(&sys, "stdin").await?, "fileno", Args::default())
            .await?;
        let old = world
            .call(&termios, "tcgetattr", Args::new([fd.clone()]))
            .await?;
        let mut buf = Val::from(Vec::new());
        let mut left = Val::None;
        let mut chunk = Val::None;
        let done_7 = block(async {
            world
                .call(&tty, "setcbreak", Args::new([fd.clone()]))
                .await?;
            world
                .call(
                    &world.get(&sys, "stdout").await?,
                    "write",
                    Args::new([world.look_up("agent.terminal_image:_VSCODE_PROBE").await?]),
                )
                .await?;
            world
                .call(&world.get(&sys, "stdout").await?, "flush", Args::default())
                .await?;
            let deadline = op(
                world,
                Op::Add,
                &world.call(&time, "monotonic", Args::default()).await?,
                &world
                    .look_up("agent.terminal_image:_VSCODE_PROBE_TIMEOUT_S")
                    .await?,
            )
            .await?;
            while (ordered(
                world,
                &{
                    left = op(
                        world,
                        Op::Sub,
                        &deadline,
                        &world.call(&time, "monotonic", Args::default()).await?,
                    )
                    .await?;
                    left.clone()
                },
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && world
                    .is_true(
                        &item(
                            world,
                            &world
                                .call(
                                    &select,
                                    "select",
                                    Args::new([
                                        list(vec![fd.clone()]),
                                        list(vec![]),
                                        list(vec![]),
                                        left.clone(),
                                    ]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
            {
                chunk = call(world, "os:read", Args::new([fd.clone(), Val::Int(256)])).await?;
                buf = change(world, Op::Add, &buf, &chunk).await?;
                if !world.is_true(&chunk).await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("agent.terminal_image:_DA1_REPLY").await?,
                                    "search",
                                    Args::new([buf.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    break;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        let end_8 = block(async {
            let drain = op(
                world,
                Op::Add,
                &world.call(&time, "monotonic", Args::default()).await?,
                &if world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("agent.terminal_image:_DA1_REPLY").await?,
                                "search",
                                Args::new([buf.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    Val::Int(0)
                } else {
                    Val::Float(0.05)
                },
            )
            .await?;
            while (ordered(
                world,
                &{
                    left = op(
                        world,
                        Op::Sub,
                        &drain,
                        &world.call(&time, "monotonic", Args::default()).await?,
                    )
                    .await?;
                    left.clone()
                },
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && world
                    .is_true(
                        &item(
                            world,
                            &world
                                .call(
                                    &select,
                                    "select",
                                    Args::new([
                                        list(vec![fd.clone()]),
                                        list(vec![]),
                                        list(vec![]),
                                        left.clone(),
                                    ]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
            {
                chunk = call(world, "os:read", Args::new([fd.clone(), Val::Int(256)])).await?;
                buf = change(world, Op::Add, &buf, &chunk).await?;
                if !world.is_true(&chunk).await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("agent.terminal_image:_DA1_REPLY").await?,
                                    "search",
                                    Args::new([buf.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    break;
                }
            }
            world
                .call(
                    &termios,
                    "tcsetattr",
                    Args::new([
                        fd.clone(),
                        world.get(&termios, "TCSAFLUSH").await?,
                        old.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_8 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        put_global(
            world,
            "agent.terminal_image",
            "_VSCODE_IMAGES",
            Val::Bool(
                contains(
                    world,
                    &buf,
                    &world.look_up("agent.terminal_image:_SIXEL_REPLY").await?,
                )
                .await?,
            ),
        )
        .await?;
        world.look_up("agent.terminal_image:_VSCODE_IMAGES").await
    })
}

/// `agent.terminal_image:supports_kitty_placeholders`
fn supports_kitty_placeholders(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            (equal(
                world,
                &call(
                    world,
                    "agent.terminal_image:detect_terminal_graphics",
                    Args::default(),
                )
                .await?,
                &text("kitty"),
            )
            .await?)
                && !(world
                    .is_true(
                        &call(world, "agent.terminal_image:_is_wezterm", Args::default()).await?,
                    )
                    .await?),
        ))
    })
}

/// `agent.terminal_image:_png_b64`
fn png_b64(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        let buf = call(world, "io:BytesIO", Args::default()).await?;
        world
            .call(
                &image,
                "save",
                Args::new([buf.clone()]).with("format", text("PNG")),
            )
            .await?;
        world
            .call(
                &call(
                    world,
                    "base64:standard_b64encode",
                    Args::new([world.call(&buf, "getvalue", Args::default()).await?]),
                )
                .await?,
                "decode",
                Args::new([text("ascii")]),
            )
            .await
    })
}

/// `agent.terminal_image:cell_box`
fn cell_box(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        Ok(Val::tuple([
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    op(
                        world,
                        Op::Floor,
                        &world.get(&image, "width").await?,
                        &world.look_up("agent.terminal_image:CELL_W").await?,
                    )
                    .await?,
                ]),
            )
            .await?,
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    op(
                        world,
                        Op::Floor,
                        &world.get(&image, "height").await?,
                        &world.look_up("agent.terminal_image:CELL_H").await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        ]))
    })
}

/// `agent.terminal_image:_kitty_apc`
fn kitty_apc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctrl = locals.take("ctrl");
        let data = locals.take("data");
        let pieces = {
            let first_1 = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            Val::Int(0),
                            call(world, "builtins:len", Args::new([data.clone()])).await?,
                            Val::Int(4096),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let i = thing_4;
                    all_2.push(
                        item(
                            world,
                            &data,
                            &slice(
                                world,
                                i.clone(),
                                op(world, Op::Add, &i, &Val::Int(4096)).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
                }
                all_2
            });
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![text("")])
            }
        };
        let last = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([pieces.clone()])).await?,
            &Val::Int(1),
        )
        .await?;
        world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &call(world, "builtins:enumerate", Args::new([pieces.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let [part_8, part_9] = unpack(world, &thing_7).await?;
                        let i = part_8;
                        let piece = part_9;
                        all_5.push({
                            let mut shown_10 = String::new();
                            shown_10.push_str("\u{1b}_G");
                            shown_10 += &shown(
                                world,
                                &if equal(world, &i, &Val::Int(0)).await? {
                                    op(world, Op::Add, &ctrl, &text(",")).await?
                                } else {
                                    text("")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_10.push_str("m=");
                            shown_10 += &shown(
                                world,
                                &call(
                                    world,
                                    "builtins:int",
                                    Args::new([Val::Bool(!equal(world, &i, &last).await?)]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_10.push_str(";");
                            shown_10 += &shown(world, &piece, ' ', "").await?;
                            shown_10.push_str("\u{1b}\\");
                            Val::from(shown_10)
                        });
                    }
                    all_5
                })]),
            )
            .await
    })
}

/// `agent.terminal_image:encode_kitty`
fn encode_kitty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.terminal_image:cell_box",
                Args::new([image.clone()]),
            )
            .await?,
        )
        .await?;
        let cols = part_1;
        let rows = part_2;
        call(
            world,
            "agent.terminal_image:_kitty_apc",
            Args::new([
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("f=100,a=T,q=2,c=");
                    shown_3 += &shown(world, &cols, ' ', "").await?;
                    shown_3.push_str(",r=");
                    shown_3 += &shown(world, &rows, ' ', "").await?;
                    Val::from(shown_3)
                },
                call(
                    world,
                    "agent.terminal_image:_png_b64",
                    Args::new([image.clone()]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.terminal_image:kitty_color_hex`
fn kitty_color_hex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image_id = locals.take("image_id");
        op(
            world,
            Op::Mod,
            &text("#%06x"),
            &op(world, Op::And, &image_id, &Val::Int(16_777_215)).await?,
        )
        .await
    })
}

/// `agent.terminal_image:kitty_placeholder_rows`
fn kitty_placeholder_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut cols = locals.take("cols");
        let rows = locals.take("rows");
        cols = call(
            world,
            "builtins:max",
            Args::new([Val::Int(1), cols.clone()]),
        )
        .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([call(
                        world,
                        "builtins:max",
                        Args::new([Val::Int(1), rows.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(op(world, Op::Add, &op(world, Op::Add, &world.look_up("agent.terminal_image:_KITTY_PLACEHOLDER").await?, &call(world, "builtins:chr", Args::new([item(world, &world.look_up("agent.terminal_image:_ROWCOL_DIACRITICS").await?, &call(world, "builtins:min", Args::new([r.clone(), op(world, Op::Sub, &call(world, "builtins:len", Args::new([world.look_up("agent.terminal_image:_ROWCOL_DIACRITICS").await?])).await?, &Val::Int(1)).await?])).await?).await?])).await?).await?, &op(world, Op::Mul, &world.look_up("agent.terminal_image:_KITTY_PLACEHOLDER").await?, &op(world, Op::Sub, &cols, &Val::Int(1)).await?).await?).await?);
            }
            all_1
        }))
    })
}

/// `agent.terminal_image:encode_kitty_virtual`
fn encode_kitty_virtual(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        let image_id = locals.take("image_id");
        let cols = locals.take("cols");
        let rows = locals.take("rows");
        call(
            world,
            "agent.terminal_image:_kitty_apc",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("a=T,U=1,i=");
                    shown_1 += &shown(world, &image_id, ' ', "").await?;
                    shown_1.push_str(",c=");
                    shown_1 += &shown(world, &cols, ' ', "").await?;
                    shown_1.push_str(",r=");
                    shown_1 += &shown(world, &rows, ' ', "").await?;
                    shown_1.push_str(",f=100,q=2");
                    Val::from(shown_1)
                },
                call(
                    world,
                    "agent.terminal_image:_png_b64",
                    Args::new([image.clone()]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.terminal_image:encode_iterm`
fn encode_iterm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        let mut cols = locals.take("cols");
        let mut rows = locals.take("rows");
        let buf = call(world, "io:BytesIO", Args::default()).await?;
        world
            .call(
                &image,
                "save",
                Args::new([buf.clone()]).with("format", text("PNG")),
            )
            .await?;
        let payload = world
            .call(
                &call(
                    world,
                    "base64:standard_b64encode",
                    Args::new([world.call(&buf, "getvalue", Args::default()).await?]),
                )
                .await?,
                "decode",
                Args::new([text("ascii")]),
            )
            .await?;
        if cols.is_none() || rows.is_none() {
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "agent.terminal_image:cell_box",
                    Args::new([image.clone()]),
                )
                .await?,
            )
            .await?;
            cols = part_1;
            rows = part_2;
        }
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("\u{1b}]1337;File=inline=1;size=");
            shown_3 += &shown(
                world,
                &world.call(&buf, "tell", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(";preserveAspectRatio=1;width=");
            shown_3 += &shown(world, &cols, ' ', "").await?;
            shown_3.push_str(";height=");
            shown_3 += &shown(world, &rows, ' ', "").await?;
            shown_3.push_str(":");
            shown_3 += &shown(world, &payload, ' ', "").await?;
            shown_3.push_str("\u{7}");
            Val::from(shown_3)
        })
    })
}

/// `agent.terminal_image:encode_sixel`
fn encode_sixel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        let image_2 = world.look_up("PIL.Image").await?;
        let pal = world
            .call(
                &world
                    .call(&image, "convert", Args::new([text("RGB")]))
                    .await?,
                "quantize",
                Args::default()
                    .with("colors", Val::Int(255))
                    .with("method", world.get(&image_2, "MEDIANCUT").await?),
            )
            .await?;
        let palette = {
            let first_1 = world.call(&pal, "getpalette", Args::default()).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        let px = world.call(&pal, "load", Args::default()).await?;
        let alpha = world
            .call(
                &world
                    .call(&image, "getchannel", Args::new([text("A")]))
                    .await?,
                "load",
                Args::default(),
            )
            .await?;
        let [part_2, part_3] = unpack(world, &world.get(&pal, "size").await?).await?;
        let w = part_2;
        let h = part_3;
        let out = list(vec![text("\u{1b}P0;1;0q"), {
            let mut shown_4 = String::new();
            shown_4.push_str("\"1;1;");
            shown_4 += &shown(world, &w, ' ', "d").await?;
            shown_4.push_str(";");
            shown_4 += &shown(world, &h, ' ', "d").await?;
            Val::from(shown_4)
        }]);
        let used = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &call(world, "builtins:range", Args::new([h.clone()])).await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let y = thing_7;
                    let mut each_8 = Each::of(
                        world,
                        &call(world, "builtins:range", Args::new([w.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let x = thing_9;
                        all_5.push(item(world, &px, &Val::tuple([x.clone(), y.clone()])).await?);
                    }
                }
                all_5
            })
            .await?]),
        )
        .await?;
        let mut each_10 = Each::of(world, &used).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let idx = thing_11;
            let [part_15, part_16, part_17] = unpack(
                world,
                &world
                    .iterator(&list({
                        let mut all_12 = Vec::new();
                        let mut each_13 = Each::of(
                            world,
                            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
                        )
                        .await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let c = thing_14;
                            all_12.push(
                                if ordered(
                                    world,
                                    &op(
                                        world,
                                        Op::Add,
                                        &op(world, Op::Mul, &idx, &Val::Int(3)).await?,
                                        &c,
                                    )
                                    .await?,
                                    &call(world, "builtins:len", Args::new([palette.clone()]))
                                        .await?,
                                    std::cmp::Ordering::is_lt,
                                )
                                .await?
                                {
                                    item(
                                        world,
                                        &palette,
                                        &op(
                                            world,
                                            Op::Add,
                                            &op(world, Op::Mul, &idx, &Val::Int(3)).await?,
                                            &c,
                                        )
                                        .await?,
                                    )
                                    .await?
                                } else {
                                    Val::Int(0)
                                },
                            );
                        }
                        all_12
                    }))
                    .await?,
            )
            .await?;
            let r = part_15;
            let g = part_16;
            let b = part_17;
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_18 = String::new();
                        shown_18.push_str("#");
                        shown_18 += &shown(world, &idx, ' ', "d").await?;
                        shown_18.push_str(";2;");
                        shown_18 += &shown(
                            world,
                            &op(
                                world,
                                Op::Floor,
                                &op(world, Op::Mul, &r, &Val::Int(100)).await?,
                                &Val::Int(255),
                            )
                            .await?,
                            ' ',
                            "d",
                        )
                        .await?;
                        shown_18.push_str(";");
                        shown_18 += &shown(
                            world,
                            &op(
                                world,
                                Op::Floor,
                                &op(world, Op::Mul, &g, &Val::Int(100)).await?,
                                &Val::Int(255),
                            )
                            .await?,
                            ' ',
                            "d",
                        )
                        .await?;
                        shown_18.push_str(";");
                        shown_18 += &shown(
                            world,
                            &op(
                                world,
                                Op::Floor,
                                &op(world, Op::Mul, &b, &Val::Int(100)).await?,
                                &Val::Int(255),
                            )
                            .await?,
                            ' ',
                            "d",
                        )
                        .await?;
                        Val::from(shown_18)
                    }]),
                )
                .await?;
        }
        let mut color_idx = Val::None;
        let mut chars = Val::None;
        let mut runs = Val::None;
        let mut each_19 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([Val::Int(0), h.clone(), Val::Int(6)]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_20) = each_19.next(world).await? {
            let band = thing_20;
            let ys = call(
                world,
                "builtins:range",
                Args::new([
                    band.clone(),
                    call(
                        world,
                        "builtins:min",
                        Args::new([op(world, Op::Add, &band, &Val::Int(6)).await?, h.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let mut each_21 = Each::of(world, &used).await?;
            while let Some(thing_22) = each_21.next(world).await? {
                color_idx = thing_22;
                chars = list({
                    let mut all_23 = Vec::new();
                    let mut each_24 = Each::of(
                        world,
                        &call(world, "builtins:range", Args::new([w.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_25) = each_24.next(world).await? {
                        let x = thing_25;
                        all_23.push(
                            call(
                                world,
                                "builtins:chr",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &Val::Int(63),
                                    &call(
                                        world,
                                        "builtins:sum",
                                        Args::new([list({
                                            let mut all_26 = Vec::new();
                                            let mut each_27 = Each::of(world, &ys).await?;
                                            while let Some(thing_28) = each_27.next(world).await? {
                                                let y = thing_28;
                                                if !((ordered(
                                                    world,
                                                    &item(
                                                        world,
                                                        &alpha,
                                                        &Val::tuple([x.clone(), y.clone()]),
                                                    )
                                                    .await?,
                                                    &Val::Int(32),
                                                    std::cmp::Ordering::is_gt,
                                                )
                                                .await?)
                                                    && (equal(
                                                        world,
                                                        &item(
                                                            world,
                                                            &px,
                                                            &Val::tuple([x.clone(), y.clone()]),
                                                        )
                                                        .await?,
                                                        &color_idx,
                                                    )
                                                    .await?))
                                                {
                                                    continue;
                                                }
                                                all_26.push(
                                                    op(
                                                        world,
                                                        Op::Left,
                                                        &Val::Int(1),
                                                        &op(world, Op::Sub, &y, &band).await?,
                                                    )
                                                    .await?,
                                                );
                                            }
                                            all_26
                                        })]),
                                    )
                                    .await?,
                                )
                                .await?]),
                            )
                            .await?,
                        );
                    }
                    all_23
                });
                runs = world
                    .iterator(&list({
                        let mut all_29 = Vec::new();
                        let mut each_30 = Each::of(
                            world,
                            &call(
                                world,
                                "agent.terminal_image:groupby",
                                Args::new([chars.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_31) = each_30.next(world).await? {
                            let [part_32, part_33] = unpack(world, &thing_31).await?;
                            let ch = part_32;
                            let group = part_33;
                            all_29.push(Val::tuple([
                                ch.clone(),
                                call(
                                    world,
                                    "builtins:len",
                                    Args::new([call(
                                        world,
                                        "builtins:list",
                                        Args::new([group.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ]));
                        }
                        all_29
                    }))
                    .await?;
                world
                    .call(
                        &out,
                        "append",
                        Args::new([op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Add,
                                &{
                                    let mut shown_34 = String::new();
                                    shown_34.push_str("#");
                                    shown_34 += &shown(world, &color_idx, ' ', "d").await?;
                                    Val::from(shown_34)
                                },
                                &world
                                    .call(
                                        &text(""),
                                        "join",
                                        Args::new([list({
                                            let mut all_35 = Vec::new();
                                            let mut each_36 = Each::of(world, &runs).await?;
                                            while let Some(thing_37) = each_36.next(world).await? {
                                                let [part_38, part_39] =
                                                    unpack(world, &thing_37).await?;
                                                let ch = part_38;
                                                let n = part_39;
                                                all_35.push(
                                                    if ordered(
                                                        world,
                                                        &n,
                                                        &Val::Int(3),
                                                        std::cmp::Ordering::is_gt,
                                                    )
                                                    .await?
                                                    {
                                                        {
                                                            let mut shown_40 = String::new();
                                                            shown_40.push_str("!");
                                                            shown_40 +=
                                                                &shown(world, &n, ' ', "d").await?;
                                                            shown_40 +=
                                                                &shown(world, &ch, ' ', "").await?;
                                                            Val::from(shown_40)
                                                        }
                                                    } else {
                                                        op(world, Op::Mul, &ch, &n).await?
                                                    },
                                                );
                                            }
                                            all_35
                                        })]),
                                    )
                                    .await?,
                            )
                            .await?,
                            &text("$"),
                        )
                        .await?]),
                    )
                    .await?;
            }
            world.call(&out, "append", Args::new([text("-")])).await?;
        }
        op(
            world,
            Op::Add,
            &world
                .call(&text(""), "join", Args::new([out.clone()]))
                .await?,
            &text("\u{1b}\\"),
        )
        .await
    })
}

/// `agent.terminal_image:downscale_cells`
fn downscale_cells(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        let mut target_cols = locals.take("target_cols");
        let rows = locals.take("rows");
        let image_2 = world.look_up("PIL.Image").await?;
        let mut target_rows = Val::None;
        if rows.is_none() {
            target_cols = call(
                world,
                "builtins:max",
                Args::new([Val::Int(4), target_cols.clone()]),
            )
            .await?;
            target_rows = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(2),
                    op(
                        world,
                        Op::Mul,
                        &call(
                            world,
                            "builtins:round",
                            Args::new([op(
                                world,
                                Op::Mul,
                                &op(
                                    world,
                                    Op::Mul,
                                    &target_cols,
                                    &op(
                                        world,
                                        Op::Div,
                                        &world.get(&image, "height").await?,
                                        &call(
                                            world,
                                            "builtins:max",
                                            Args::new([
                                                Val::Int(1),
                                                world.get(&image, "width").await?,
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                                )
                                .await?,
                                &Val::Float(0.5),
                            )
                            .await?]),
                        )
                        .await?,
                        &Val::Int(2),
                    )
                    .await?,
                ]),
            )
            .await?;
        } else {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:max",
                        Args::new([Val::Int(1), target_cols.clone()]),
                    )
                    .await?,
                    op(
                        world,
                        Op::Mul,
                        &call(
                            world,
                            "builtins:max",
                            Args::new([Val::Int(1), rows.clone()]),
                        )
                        .await?,
                        &Val::Int(2),
                    )
                    .await?,
                ]),
            )
            .await?;
            target_cols = part_1;
            target_rows = part_2;
        }
        let px = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &image,
                                "resize",
                                Args::new([
                                    Val::tuple([target_cols.clone(), target_rows.clone()]),
                                    world.get(&image_2, "LANCZOS").await?,
                                ]),
                            )
                            .await?,
                        "convert",
                        Args::new([text("RGBA")]),
                    )
                    .await?,
                "load",
                Args::default(),
            )
            .await?;
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([Val::Int(0), target_rows.clone(), Val::Int(2)]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let y = thing_5;
                all_3.push(list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &call(world, "builtins:range", Args::new([target_cols.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let x = thing_8;
                        all_6.push(Val::tuple([
                            item(world, &px, &Val::tuple([x.clone(), y.clone()])).await?,
                            if ordered(
                                world,
                                &op(world, Op::Add, &y, &Val::Int(1)).await?,
                                &target_rows,
                                std::cmp::Ordering::is_lt,
                            )
                            .await?
                            {
                                item(
                                    world,
                                    &px,
                                    &Val::tuple([
                                        x.clone(),
                                        op(world, Op::Add, &y, &Val::Int(1)).await?,
                                    ]),
                                )
                                .await?
                            } else {
                                Val::tuple([Val::Int(0), Val::Int(0), Val::Int(0), Val::Int(0)])
                            },
                        ]));
                    }
                    all_6
                }));
            }
            all_3
        }))
    })
}

/// `agent.terminal_image:half_block`
fn half_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let top = locals.take("top");
        let bottom = locals.take("bottom");
        let [part_1, part_2] = unpack(world, &Val::tuple([top.clone(), bottom.clone()])).await?;
        let [part_3, part_4, part_5, part_6] = unpack(world, &part_1).await?;
        let tr = part_3;
        let tg = part_4;
        let tb = part_5;
        let ta = part_6;
        let [part_7, part_8, part_9, part_10] = unpack(world, &part_2).await?;
        let br = part_7;
        let bg = part_8;
        let bb = part_9;
        let ba = part_10;
        if (ordered(world, &ta, &Val::Int(32), std::cmp::Ordering::is_lt).await?)
            && (ordered(world, &ba, &Val::Int(32), std::cmp::Ordering::is_lt).await?)
        {
            return Ok(text("\u{1b}[0m "));
        }
        if ordered(world, &ba, &Val::Int(32), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_11 = String::new();
                shown_11.push_str("\u{1b}[0m\u{1b}[38;2;");
                shown_11 += &shown(world, &tr, ' ', "").await?;
                shown_11.push_str(";");
                shown_11 += &shown(world, &tg, ' ', "").await?;
                shown_11.push_str(";");
                shown_11 += &shown(world, &tb, ' ', "").await?;
                shown_11.push_str("m▀");
                Val::from(shown_11)
            });
        }
        if ordered(world, &ta, &Val::Int(32), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_12 = String::new();
                shown_12.push_str("\u{1b}[0m\u{1b}[38;2;");
                shown_12 += &shown(world, &br, ' ', "").await?;
                shown_12.push_str(";");
                shown_12 += &shown(world, &bg, ' ', "").await?;
                shown_12.push_str(";");
                shown_12 += &shown(world, &bb, ' ', "").await?;
                shown_12.push_str("m▄");
                Val::from(shown_12)
            });
        }
        Ok({
            let mut shown_13 = String::new();
            shown_13.push_str("\u{1b}[38;2;");
            shown_13 += &shown(world, &tr, ' ', "").await?;
            shown_13.push_str(";");
            shown_13 += &shown(world, &tg, ' ', "").await?;
            shown_13.push_str(";");
            shown_13 += &shown(world, &tb, ' ', "").await?;
            shown_13.push_str("m\u{1b}[48;2;");
            shown_13 += &shown(world, &br, ' ', "").await?;
            shown_13.push_str(";");
            shown_13 += &shown(world, &bg, ' ', "").await?;
            shown_13.push_str(";");
            shown_13 += &shown(world, &bb, ' ', "").await?;
            shown_13.push_str("m▀");
            Val::from(shown_13)
        })
    })
}

/// `agent.terminal_image:encode_unicode`
fn encode_unicode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let image = locals.take("image");
        let target_cols = locals.take("target_cols");
        world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "agent.terminal_image:downscale_cells",
                            Args::new([image.clone()]).with("target_cols", target_cols.clone()),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let row = thing_3;
                        all_1.push(
                            op(
                                world,
                                Op::Add,
                                &world
                                    .call(
                                        &text(""),
                                        "join",
                                        Args::new([list({
                                            let mut all_4 = Vec::new();
                                            let mut each_5 = Each::of(world, &row).await?;
                                            while let Some(thing_6) = each_5.next(world).await? {
                                                let [part_7, part_8] =
                                                    unpack(world, &thing_6).await?;
                                                let t = part_7;
                                                let b = part_8;
                                                all_4.push(
                                                    call(
                                                        world,
                                                        "agent.terminal_image:half_block",
                                                        Args::new([t.clone(), b.clone()]),
                                                    )
                                                    .await?,
                                                );
                                            }
                                            all_4
                                        })]),
                                    )
                                    .await?,
                                &text("\u{1b}[0m"),
                            )
                            .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `agent.terminal_image:resolve_inline_mode`
fn resolve_inline_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configured = locals.take("configured");
        let graphics = locals.take("graphics");
        let overlays = locals.take("overlays");
        let detected = locals.take("detected");
        if matches!(configured.clone(), Val::Bool(false)) {
            return Ok(text("off"));
        }
        let mut mode = if contains(
            world,
            &Val::tuple([Val::None, Val::Bool(true)]),
            &configured,
        )
        .await?
        {
            text("auto")
        } else {
            world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([configured.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?
        };
        mode = if contains(
            world,
            &world
                .look_up("agent.terminal_image:_INLINE_IMAGE_MODES")
                .await?,
            &mode,
        )
        .await?
        {
            mode.clone()
        } else {
            text("auto")
        };
        if (equal(world, &mode, &text("iterm")).await?) && !world.is_true(&overlays).await? {
            mode = text("auto");
        }
        if equal(world, &mode, &text("off")).await? {
            return Ok(text("off"));
        }
        if (equal(world, &mode, &text("unicode")).await?) || !world.is_true(&graphics).await? {
            return Ok(text("unicode"));
        }
        if contains(world, &Val::tuple([text("kitty"), text("iterm")]), &mode).await? {
            return Ok(mode.clone());
        }
        if !detected.is_none() {
            return Ok(if equal(world, &detected, &text("kitty")).await? {
                text("kitty")
            } else {
                text("unicode")
            });
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("agent.terminal_image:_MULTIPLEXER_ENV")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let name = thing_4;
                if (world
                    .is_true(&call(world, "os:environ.get", Args::new([name.clone()])).await?)
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(text("unicode"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "agent.terminal_image:supports_kitty_placeholders",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("kitty"));
        }
        Ok(
            if world.is_true(&overlays).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "agent.terminal_image:supports_iterm_images",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?
            {
                text("iterm")
            } else {
                text("unicode")
            },
        )
    })
}

/// `agent.terminal_image:local_image_path`
fn local_image_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        if !(world
            .is_instance(&candidate, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&candidate, "strip", Args::default()).await?)
                .await?)
            || (contains(world, &candidate, &text("://")).await?)
            || world
                .is_true(
                    &world
                        .call(&candidate, "startswith", Args::new([text("data:")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let path = call(
            world,
            "agent.terminal_image:Path",
            Args::new([call(
                world,
                "posixpath:expanduser",
                Args::new([world.call(&candidate, "strip", Args::default()).await?]),
            )
            .await?]),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                if (contains(
                    world,
                    &world
                        .look_up("agent.terminal_image:_RENDERABLE_EXTENSIONS")
                        .await?,
                    &world
                        .call(&world.get(&path, "suffix").await?, "lower", Args::default())
                        .await?,
                )
                .await?)
                    && world
                        .is_true(&world.call(&path, "is_file", Args::default()).await?)
                        .await?
                {
                    call(world, "builtins:str", Args::new([path.clone()])).await?
                } else {
                    Val::None
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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

/// `agent.terminal_image:tool_image_path`
fn tool_image_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let mut result = locals.take("result");
        let is_error = locals.take("is_error");
        if world.is_true(&is_error).await? {
            return Ok(Val::None);
        }
        if world
            .is_instance(&result, &world.name("builtins:str")?)
            .await?
        {
            let safe_json_loads = world.look_up("utils:safe_json_loads").await?;
            result = world
                .call(&safe_json_loads, "__call__", Args::new([result.clone()]))
                .await?;
        }
        result = if world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?
        {
            result.clone()
        } else {
            NewDict::default().done()
        };
        let meta = if world
            .is_instance(
                &world
                    .call(&result, "get", Args::new([text("meta")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&result, "get", Args::new([text("meta")]))
                .await?
        } else {
            NewDict::default().done()
        };
        let sources = {
            let new_1 = NewDict::default();
            new_1.put(
                text("args"),
                if world
                    .is_instance(&args_, &world.name("builtins:dict")?)
                    .await?
                {
                    args_.clone()
                } else {
                    NewDict::default().done()
                },
            );
            new_1.put(text("result"), result.clone());
            new_1.done()
        };
        let mut candidate = Val::None;
        let mut path = Val::None;
        let mut each_2 = Each::of(
            world,
            &Val::tuple({
                let mut all_6 = Vec::new();
                all_6.extend(
                    world
                        .items(
                            &world
                                .call(
                                    &world
                                        .look_up("agent.terminal_image:_TOOL_IMAGE_FIELDS")
                                        .await?,
                                    "get",
                                    Args::new([tool_name.clone(), Val::tuple([])]),
                                )
                                .await?,
                        )
                        .await?,
                );
                all_6.extend(
                    world
                        .items(
                            &world
                                .iterator(&list({
                                    let mut all_7 = Vec::new();
                                    let mut each_8 = Each::of(
                                        world,
                                        &world
                                            .look_up("agent.terminal_image:_RESULT_IMAGE_KEYS")
                                            .await?,
                                    )
                                    .await?;
                                    while let Some(thing_9) = each_8.next(world).await? {
                                        let key_2 = thing_9;
                                        all_7.push(Val::tuple([text("result"), key_2.clone()]));
                                    }
                                    all_7
                                }))
                                .await?,
                        )
                        .await?,
                );
                all_6
            }),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let source = part_4;
            let key = part_5;
            let mut each_10 = Each::of(
                world,
                &Val::tuple([
                    world
                        .call(
                            &item(world, &sources, &source).await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    if equal(world, &source, &text("result")).await? {
                        world.call(&meta, "get", Args::new([key.clone()])).await?
                    } else {
                        Val::None
                    },
                ]),
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                candidate = thing_11;
                if world
                    .is_true(&{
                        path = call(
                            world,
                            "agent.terminal_image:local_image_path",
                            Args::new([candidate.clone()]),
                        )
                        .await?;
                        path.clone()
                    })
                    .await?
                {
                    return Ok(path.clone());
                }
            }
        }
        Ok(Val::None)
    })
}

/// `agent.terminal_image:_image_id`
fn image_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let cols = locals.take("cols");
        let rows = locals.take("rows");
        let st = world.call(&path, "stat", Args::default()).await?;
        let key = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.call(&path, "resolve", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&st, "st_mtime_ns").await?, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&st, "st_size").await?, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &cols, ' ', "").await?;
            shown_1.push_str("x");
            shown_1 += &shown(world, &rows, ' ', "").await?;
            Val::from(shown_1)
        };
        op(
            world,
            Op::Add,
            &world.look_up("agent.terminal_image:_IMAGE_ID_BASE").await?,
            &op(
                world,
                Op::Mod,
                &call(
                    world,
                    "zlib:crc32",
                    Args::new([world.call(&key, "encode", Args::default()).await?]),
                )
                .await?,
                &world.look_up("agent.terminal_image:_IMAGE_ID_SPAN").await?,
            )
            .await?,
        )
        .await
    })
}

/// `agent.terminal_image:_grid_for`
fn grid_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let width = locals.take("width");
        let height = locals.take("height");
        let max_cols = locals.take("max_cols");
        let max_rows = locals.take("max_rows");
        let mut cols = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        max_cols.clone(),
                        negative(
                            world,
                            &op(
                                world,
                                Op::Floor,
                                &negative(world, &width).await?,
                                &world.look_up("agent.terminal_image:CELL_W").await?,
                            )
                            .await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut rows = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:round",
                    Args::new([op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Mul,
                            &op(
                                world,
                                Op::Div,
                                &op(world, Op::Mul, &cols, &height).await?,
                                &width,
                            )
                            .await?,
                            &world.look_up("agent.terminal_image:CELL_W").await?,
                        )
                        .await?,
                        &world.look_up("agent.terminal_image:CELL_H").await?,
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        if ordered(world, &rows, &max_rows, std::cmp::Ordering::is_gt).await? {
            rows = max_rows.clone();
            cols = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            cols.clone(),
                            call(
                                world,
                                "builtins:round",
                                Args::new([op(
                                    world,
                                    Op::Div,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &op(
                                            world,
                                            Op::Div,
                                            &op(world, Op::Mul, &rows, &width).await?,
                                            &height,
                                        )
                                        .await?,
                                        &world.look_up("agent.terminal_image:CELL_H").await?,
                                    )
                                    .await?,
                                    &world.look_up("agent.terminal_image:CELL_W").await?,
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(Val::tuple([cols.clone(), rows.clone()]))
    })
}

/// `agent.terminal_image:_decode_preview`
fn decode_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let max_cols = locals.take("max_cols");
        let max_rows = locals.take("max_rows");
        let image = world.look_up("PIL.Image").await?;
        let imageops = world.look_up("PIL.ImageOps").await?;
        let mut cols = Val::None;
        let mut rows = Val::None;
        let mut image_2 = Val::None;
        let scope_1 = call(world, "warnings:catch_warnings", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "warnings:simplefilter",
                Args::new([
                    text("error"),
                    world.get(&image, "DecompressionBombWarning").await?,
                ]),
            )
            .await?;
            let scope_3 = world
                .call(&image, "open", Args::new([source.clone()]))
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let opened = entered_5;
                let [part_6, part_7] = unpack(world, &world.get(&opened, "size").await?).await?;
                let mut width = part_6;
                let mut height = part_7;
                if (ordered(
                    world,
                    &op(world, Op::Mul, &width, &height).await?,
                    &world
                        .look_up("agent.terminal_image:_MAX_DECODE_PIXELS")
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && (is_same(
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([opened.clone()])).await?,
                                "draft",
                            )
                            .await?,
                        &world.get(&image, "Image.draft").await?,
                    ))
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8 += &shown(world, &width, ' ', "").await?;
                                shown_8.push_str("x");
                                shown_8 += &shown(world, &height, ' ', "").await?;
                                shown_8.push_str(" is past the preview decode cap");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                let swapped = Val::Bool(
                    contains(
                        world,
                        &Val::tuple([Val::Int(5), Val::Int(6), Val::Int(7), Val::Int(8)]),
                        &world
                            .call(
                                &world.call(&opened, "getexif", Args::default()).await?,
                                "get",
                                Args::new([Val::Int(274)]),
                            )
                            .await?,
                    )
                    .await?,
                );
                if world.is_true(&swapped).await? {
                    let [part_9, part_10] =
                        unpack(world, &Val::tuple([height.clone(), width.clone()])).await?;
                    width = part_9;
                    height = part_10;
                }
                let [part_11, part_12] = unpack(
                    world,
                    &call(
                        world,
                        "agent.terminal_image:_grid_for",
                        Args::new([width.clone(), height.clone()])
                            .with("max_cols", max_cols.clone())
                            .with("max_rows", max_rows.clone()),
                    )
                    .await?,
                )
                .await?;
                cols = part_11;
                rows = part_12;
                let mut box_ = Val::tuple([
                    op(
                        world,
                        Op::Mul,
                        &op(
                            world,
                            Op::Mul,
                            &cols,
                            &world.look_up("agent.terminal_image:CELL_W").await?,
                        )
                        .await?,
                        &world
                            .look_up("agent.terminal_image:_PIXELS_PER_CELL_PIXEL")
                            .await?,
                    )
                    .await?,
                    op(
                        world,
                        Op::Mul,
                        &op(
                            world,
                            Op::Mul,
                            &rows,
                            &world.look_up("agent.terminal_image:CELL_H").await?,
                        )
                        .await?,
                        &world
                            .look_up("agent.terminal_image:_PIXELS_PER_CELL_PIXEL")
                            .await?,
                    )
                    .await?,
                ]);
                box_ = if world.is_true(&swapped).await? {
                    item(
                        world,
                        &box_,
                        &slice(world, Val::None, Val::None, Val::Int(-1)).await?,
                    )
                    .await?
                } else {
                    box_.clone()
                };
                world
                    .call(&opened, "draft", Args::new([text("RGB"), box_.clone()]))
                    .await?;
                if ordered(
                    world,
                    &op(
                        world,
                        Op::Mul,
                        &world.get(&opened, "width").await?,
                        &world.get(&opened, "height").await?,
                    )
                    .await?,
                    &world
                        .look_up("agent.terminal_image:_MAX_DECODE_PIXELS")
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_13 = String::new();
                                shown_13 +=
                                    &shown(world, &world.get(&opened, "width").await?, ' ', "")
                                        .await?;
                                shown_13.push_str("x");
                                shown_13 +=
                                    &shown(world, &world.get(&opened, "height").await?, ' ', "")
                                        .await?;
                                shown_13.push_str(" is past the preview decode cap");
                                Val::from(shown_13)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &opened,
                        "thumbnail",
                        Args::new([box_.clone(), world.get(&image, "LANCZOS").await?]),
                    )
                    .await?;
                image_2 = world
                    .call(
                        &world
                            .call(&imageops, "exif_transpose", Args::new([opened.clone()]))
                            .await?,
                        "convert",
                        Args::new([text("RGBA")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([image_2.clone(), cols.clone(), rows.clone()]))
    })
}

/// `agent.terminal_image:render_inline_image`
fn render_inline_image(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mode = locals.take("mode");
        let max_cols = locals.take("max_cols");
        let max_rows = locals.take("max_rows");
        if (!contains(
            world,
            &Val::tuple([text("kitty"), text("iterm"), text("unicode")]),
            &mode,
        )
        .await?)
            || (ordered(world, &max_cols, &Val::Int(1), std::cmp::Ordering::is_lt).await?)
            || (ordered(world, &max_rows, &Val::Int(1), std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let source = call(
                world,
                "agent.terminal_image:Path",
                Args::new([path.clone()]),
            )
            .await?;
            let [part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "agent.terminal_image:_decode_preview",
                    Args::new([source.clone()])
                        .with("max_cols", max_cols.clone())
                        .with("max_rows", max_rows.clone()),
                )
                .await?,
            )
            .await?;
            let image = part_2;
            let cols = part_3;
            let rows = part_4;
            if equal(world, &mode, &text("unicode")).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "agent.terminal_image:InlineImage",
                        Args::default()
                            .with("mode", mode.clone())
                            .with("cols", cols.clone())
                            .with("rows", rows.clone())
                            .with(
                                "cells",
                                call(
                                    world,
                                    "agent.terminal_image:downscale_cells",
                                    Args::new([image.clone()])
                                        .with("target_cols", cols.clone())
                                        .with("rows", rows.clone()),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                ));
            }
            if equal(world, &mode, &text("iterm")).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "agent.terminal_image:InlineImage",
                        Args::default()
                            .with("mode", mode.clone())
                            .with("cols", cols.clone())
                            .with("rows", rows.clone())
                            .with(
                                "transmit",
                                call(
                                    world,
                                    "agent.terminal_image:encode_iterm",
                                    Args::new([image.clone()])
                                        .with("cols", cols.clone())
                                        .with("rows", rows.clone()),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                ));
            }
            let image_id = call(
                world,
                "agent.terminal_image:_image_id",
                Args::new([source.clone(), cols.clone(), rows.clone()]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.terminal_image:InlineImage",
                    Args::default()
                        .with("mode", mode.clone())
                        .with("cols", cols.clone())
                        .with("rows", rows.clone())
                        .with(
                            "color",
                            call(
                                world,
                                "agent.terminal_image:kitty_color_hex",
                                Args::new([image_id.clone()]),
                            )
                            .await?,
                        )
                        .with(
                            "transmit",
                            call(
                                world,
                                "agent.terminal_image:encode_kitty_virtual",
                                Args::new([image.clone()])
                                    .with("image_id", image_id.clone())
                                    .with("cols", cols.clone())
                                    .with("rows", rows.clone()),
                            )
                            .await?,
                        )
                        .with(
                            "placeholder",
                            call(
                                world,
                                "agent.terminal_image:kitty_placeholder_rows",
                                Args::new([cols.clone(), rows.clone()]),
                            )
                            .await?,
                        ),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.terminal_image:logger").await?,
                            "debug",
                            Args::new([
                                text("inline image render failed (%s): %s"),
                                path.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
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

pub(super) static NAMES: Names = &[
    code!("agent.terminal_image:_is_wezterm", is_wezterm),
    code!(
        "agent.terminal_image:detect_terminal_graphics",
        detect_terminal_graphics
    ),
    code!(
        "agent.terminal_image:supports_iterm_images",
        supports_iterm_images
    ),
    code!(
        "agent.terminal_image:probe_vscode_images",
        probe_vscode_images
    ),
    code!(
        "agent.terminal_image:supports_kitty_placeholders",
        supports_kitty_placeholders
    ),
    code!("agent.terminal_image:_png_b64", png_b64),
    code!("agent.terminal_image:cell_box", cell_box),
    code!("agent.terminal_image:_kitty_apc", kitty_apc),
    code!("agent.terminal_image:encode_kitty", encode_kitty),
    code!("agent.terminal_image:kitty_color_hex", kitty_color_hex),
    code!(
        "agent.terminal_image:kitty_placeholder_rows",
        kitty_placeholder_rows
    ),
    code!(
        "agent.terminal_image:encode_kitty_virtual",
        encode_kitty_virtual
    ),
    code!("agent.terminal_image:encode_iterm", encode_iterm),
    code!("agent.terminal_image:encode_sixel", encode_sixel),
    code!("agent.terminal_image:downscale_cells", downscale_cells),
    code!("agent.terminal_image:half_block", half_block),
    code!("agent.terminal_image:encode_unicode", encode_unicode),
    code!(
        "agent.terminal_image:resolve_inline_mode",
        resolve_inline_mode
    ),
    code!("agent.terminal_image:local_image_path", local_image_path),
    code!("agent.terminal_image:tool_image_path", tool_image_path),
    code!("agent.terminal_image:_image_id", image_id),
    code!("agent.terminal_image:_grid_for", grid_for),
    code!("agent.terminal_image:_decode_preview", decode_preview),
    code!(
        "agent.terminal_image:render_inline_image",
        render_inline_image
    ),
];
