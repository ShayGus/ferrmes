//! `agent.display` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.display:_display_url`
fn display_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        value = if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            {
                let first_1 = world.call(&value, "get", Args::new([text("url")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world.call(&value, "get", Args::new([text("href")])).await?
                }
            }
        } else {
            value.clone()
        };
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                world.call(&value, "strip", Args::default()).await?
            } else {
                text("")
            },
        )
    })
}

/// `agent.display:_http_url`
fn http_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(
                world,
                "agent.display:urlsplit",
                Args::new([candidate.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok(
            if (contains(
                world,
                &set(world, vec![text("http"), text("https")]).await?,
                &world
                    .call(
                        &world.get(&parsed, "scheme").await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
                && world.is_true(&world.get(&parsed, "netloc").await?).await?
            {
                candidate.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.display:_hex_rgb`
fn hex_rgb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let h = locals.take("h");
        Ok(Val::tuple([
            call(
                world,
                "builtins:int",
                Args::new([
                    item(
                        world,
                        &h,
                        &slice(world, Val::Int(1), Val::Int(3), Val::None).await?,
                    )
                    .await?,
                    Val::Int(16),
                ]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([
                    item(
                        world,
                        &h,
                        &slice(world, Val::Int(3), Val::Int(5), Val::None).await?,
                    )
                    .await?,
                    Val::Int(16),
                ]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([
                    item(
                        world,
                        &h,
                        &slice(world, Val::Int(5), Val::Int(7), Val::None).await?,
                    )
                    .await?,
                    Val::Int(16),
                ]),
            )
            .await?,
        ]))
    })
}

/// `agent.display:_fg`
fn fg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        let g = locals.take("g");
        let b = locals.take("b");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("\u{1b}[38;2;");
            shown_1 += &shown(world, &r, ' ', "").await?;
            shown_1.push_str(";");
            shown_1 += &shown(world, &g, ' ', "").await?;
            shown_1.push_str(";");
            shown_1 += &shown(world, &b, ' ', "").await?;
            shown_1.push_str("m");
            Val::from(shown_1)
        })
    })
}

/// `agent.display:_tinted_bg`
fn tinted_bg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rgb = locals.take("rgb");
        let dominant = locals.take("dominant");
        let [part_6, part_7, part_8] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(world, "builtins:enumerate", Args::new([rgb.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let i = part_4;
                        let v = part_5;
                        all_1.push(if equal(world, &i, &dominant).await? {
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    op(world, Op::Floor, &v, &Val::Int(2)).await?,
                                    Val::Int(20),
                                ]),
                            )
                            .await?
                        } else {
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    op(world, Op::Floor, &v, &Val::Int(4)).await?,
                                    Val::Int(10),
                                ]),
                            )
                            .await?
                        });
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let r = part_6;
        let g = part_7;
        let b = part_8;
        Ok({
            let mut shown_9 = String::new();
            shown_9.push_str("\u{1b}[38;2;255;255;255;48;2;");
            shown_9 += &shown(world, &r, ' ', "").await?;
            shown_9.push_str(";");
            shown_9 += &shown(world, &g, ' ', "").await?;
            shown_9.push_str(";");
            shown_9 += &shown(world, &b, ' ', "").await?;
            shown_9.push_str("m");
            Val::from(shown_9)
        })
    })
}

/// `agent.display:_diff_ansi`
fn diff_ansi(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .look_up("agent.display:_diff_colors_cached")
            .await?
            .is_none()
        {
            return world.look_up("agent.display:_diff_colors_cached").await;
        }
        let colors = op(
            world,
            Op::Or,
            &{
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("agent.display:_DIFF_FG").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let [part_6, part_7] = unpack(world, &part_5).await?;
                    let _unused = part_6;
                    let rgb = part_7;
                    new_1.put(
                        k.clone(),
                        call(
                            world,
                            "agent.display:_fg",
                            Args::default().all(&rgb, world).await?,
                        )
                        .await?,
                    );
                }
                new_1.done()
            },
            &{
                let new_8 = NewDict::default();
                let mut each_9 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("agent.display:_DIFF_BG").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let k = part_11;
                    let v = part_12;
                    new_8.put(k.clone(), item(world, &v, &Val::Int(3)).await?);
                }
                new_8.done()
            },
        )
        .await?;
        let mut done_13 = block(async {
            let skin = call(world, "agent.display:_get_skin", Args::default()).await?;
            let mut key = Val::None;
            let mut h = Val::None;
            let mut each_14 = Each::of(
                world,
                &world
                    .call(
                        &world.look_up("agent.display:_DIFF_FG").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let [part_16, part_17] = unpack(world, &thing_15).await?;
                key = part_16;
                let [part_18, part_19] = unpack(world, &part_17).await?;
                let skin_key = part_18;
                let fallback = part_19;
                h = world
                    .call(&skin, "get_color", Args::new([skin_key.clone(), text("")]))
                    .await?;
                put_item(
                    world,
                    &colors,
                    &key,
                    call(
                        world,
                        "agent.display:_fg",
                        Args::default()
                            .all(
                                &if world.is_true(&h).await?
                                    && (equal(
                                        world,
                                        &call(world, "builtins:len", Args::new([h.clone()]))
                                            .await?,
                                        &Val::Int(7),
                                    )
                                    .await?)
                                    && (equal(
                                        world,
                                        &item(world, &h, &Val::Int(0)).await?,
                                        &text("#"),
                                    )
                                    .await?)
                                {
                                    call(world, "agent.display:_hex_rgb", Args::new([h.clone()]))
                                        .await?
                                } else {
                                    fallback.clone()
                                },
                                world,
                            )
                            .await?,
                    )
                    .await?,
                )
                .await?;
            }
            let bg_hex = {
                let new_20 = NewDict::default();
                let mut each_21 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("agent.display:_DIFF_BG").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let [part_23, part_24] = unpack(world, &thing_22).await?;
                    let key_2 = part_23;
                    let [part_25, part_26, part_27, part_28] = unpack(world, &part_24).await?;
                    let skin_key_2 = part_25;
                    let default = part_26;
                    let _unused = part_27;
                    let _unused = part_28;
                    new_20.put(
                        key_2.clone(),
                        world
                            .call(
                                &skin,
                                "get_color",
                                Args::new([skin_key_2.clone(), default.clone()]),
                            )
                            .await?,
                    );
                }
                new_20.done()
            };
            let mut each_29 = Each::of(
                world,
                &world
                    .call(
                        &world.look_up("agent.display:_DIFF_BG").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_30) = each_29.next(world).await? {
                let [part_31, part_32] = unpack(world, &thing_30).await?;
                key = part_31;
                let [part_33, part_34, part_35, part_36] = unpack(world, &part_32).await?;
                let mut _unused = part_33;
                _unused = part_34;
                let dominant = part_35;
                _unused = part_36;
                h = item(world, &bg_hex, &key).await?;
                if world.is_true(&h).await?
                    && (equal(
                        world,
                        &call(world, "builtins:len", Args::new([h.clone()])).await?,
                        &Val::Int(7),
                    )
                    .await?)
                {
                    put_item(
                        world,
                        &colors,
                        &key,
                        call(
                            world,
                            "agent.display:_tinted_bg",
                            Args::new([
                                call(world, "agent.display:_hex_rgb", Args::new([h.clone()]))
                                    .await?,
                                dominant.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_37) = &done_13 {
            let error_37 = error_37.clone();
            if takes(world, &error_37, &world.name("builtins:Exception")?).await? {
                done_13 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_13? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        put_global(
            world,
            "agent.display",
            "_diff_colors_cached",
            colors.clone(),
        )
        .await?;
        Ok(colors.clone())
    })
}

/// `agent.display:get_skin_tool_prefix`
fn get_skin_tool_prefix(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skin = call(world, "agent.display:_get_skin", Args::default()).await?;
        Ok(if world.is_true(&skin).await? {
            world.get(&skin, "tool_prefix").await?
        } else {
            text("┊")
        })
    })
}

/// `agent.display:_oneline`
fn oneline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &text(" "),
                "join",
                Args::new([world.call(&text_, "split", Args::default()).await?]),
            )
            .await
    })
}

/// `agent.display:_tail_trunc`
fn tail_trunc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let limit = locals.take("limit");
        if !world.is_true(&limit).await?
            || (ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(text_.clone());
        }
        Ok(
            if ordered(world, &limit, &Val::Int(3), std::cmp::Ordering::is_le).await? {
                op(world, Op::Mul, &text("."), &limit).await?
            } else {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &text_,
                        &slice(
                            world,
                            Val::None,
                            op(world, Op::Sub, &limit, &Val::Int(3)).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("..."),
                )
                .await?
            },
        )
    })
}

/// `agent.display:_clip`
fn clip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let n = locals.take("n");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &item(
                    world,
                    &text_,
                    &slice(world, Val::None, n.clone(), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                    &n,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    text("...")
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `agent.display:_shell_basename`
fn shell_basename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let head = locals.take("head");
        Ok(if world.is_true(&head).await? {
            item(
                world,
                &world
                    .call(&head, "rsplit", Args::new([text("/"), Val::Int(1)]))
                    .await?,
                &Val::Int(-1),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `agent.display:_scan_quoted`
fn scan_quoted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut quote = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([text_.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let ch = part_4;
            if world.is_true(&quote).await? {
                locals
                    .give(Val::tuple([i.clone(), ch.clone(), Val::Bool(true)]))
                    .await?;
                if (equal(world, &ch, &quote).await?)
                    && ((equal(world, &i, &Val::Int(0)).await?)
                        || (!equal(
                            world,
                            &item(world, &text_, &op(world, Op::Sub, &i, &Val::Int(1)).await?)
                                .await?,
                            &text("\\"),
                        )
                        .await?))
                {
                    quote = Val::None;
                }
            } else if contains(world, &set(world, vec![text("'"), text("\"")]).await?, &ch).await? {
                quote = ch.clone();
                locals
                    .give(Val::tuple([i.clone(), ch.clone(), Val::Bool(true)]))
                    .await?;
            } else {
                locals
                    .give(Val::tuple([i.clone(), ch.clone(), Val::Bool(false)]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `agent.display:_split_shell_words`
fn split_shell_words(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let parts = list(vec![list(vec![])]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "agent.display:_scan_quoted",
                Args::new([segment.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let _unused = part_3;
            let ch = part_4;
            let quoted = part_5;
            if !world.is_true(&quoted).await?
                && world
                    .is_true(&world.call(&ch, "isspace", Args::default()).await?)
                    .await?
            {
                world
                    .call(&parts, "append", Args::new([list(vec![])]))
                    .await?;
            } else {
                world
                    .call(
                        &item(world, &parts, &Val::Int(-1)).await?,
                        "append",
                        Args::new([ch.clone()]),
                    )
                    .await?;
            }
        }
        Ok(list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &parts).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let p = thing_8;
                if !world.is_true(&p).await? {
                    continue;
                }
                all_6.push(
                    world
                        .call(&text(""), "join", Args::new([p.clone()]))
                        .await?,
                );
            }
            all_6
        }))
    })
}

/// `agent.display:_strip_shell_pipe_tail`
fn strip_shell_pipe_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let mut words = call(
            world,
            "agent.display:_split_shell_words",
            Args::new([segment.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([words.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let word = part_4;
            if (equal(world, &word, &text("|")).await?)
                && (contains(
                    world,
                    &world
                        .look_up("agent.display:_SHELL_PIPE_TAIL_HEADS")
                        .await?,
                    &call(
                        world,
                        "agent.display:_shell_basename",
                        Args::new([
                            if ordered(
                                world,
                                &op(world, Op::Add, &i, &Val::Int(1)).await?,
                                &call(world, "builtins:len", Args::new([words.clone()])).await?,
                                std::cmp::Ordering::is_lt,
                            )
                            .await?
                            {
                                item(world, &words, &op(world, Op::Add, &i, &Val::Int(1)).await?)
                                    .await?
                            } else {
                                text("")
                            },
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                words = item(
                    world,
                    &words,
                    &slice(world, Val::None, i.clone(), Val::None).await?,
                )
                .await?;
                break;
            }
        }
        world
            .call(
                &world
                    .call(&text(" "), "join", Args::new([words.clone()]))
                    .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `agent.display:_split_shell_compound`
fn split_shell_compound(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let raw = list(vec![list(vec![])]);
        let mut skip = Val::Bool(false);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "agent.display:_scan_quoted",
                Args::new([command.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let i = part_3;
            let ch = part_4;
            let quoted = part_5;
            if world.is_true(&skip).await? {
                skip = Val::Bool(false);
            } else if !world.is_true(&quoted).await?
                && (world
                    .is_true(
                        &world
                            .call(&command, "startswith", Args::new([text("&&"), i.clone()]))
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(&command, "startswith", Args::new([text("||"), i.clone()]))
                                .await?,
                        )
                        .await?)
            {
                world
                    .call(&raw, "append", Args::new([list(vec![])]))
                    .await?;
                skip = Val::Bool(true);
            } else if !world.is_true(&quoted).await?
                && (contains(world, &set(world, vec![text(";"), text("\n")]).await?, &ch).await?)
            {
                world
                    .call(&raw, "append", Args::new([list(vec![])]))
                    .await?;
            } else {
                world
                    .call(
                        &item(world, &raw, &Val::Int(-1)).await?,
                        "append",
                        Args::new([ch.clone()]),
                    )
                    .await?;
            }
        }
        let segments = world
            .iterator(&list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &raw).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let buf = thing_8;
                    all_6.push(
                        call(
                            world,
                            "agent.display:_strip_shell_pipe_tail",
                            Args::new([world
                                .call(
                                    &world
                                        .call(&text(""), "join", Args::new([buf.clone()]))
                                        .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    );
                }
                all_6
            }))
            .await?;
        Ok(list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &segments).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let s = thing_11;
                if !world.is_true(&s).await? {
                    continue;
                }
                all_9.push(s.clone());
            }
            all_9
        }))
    })
}

/// `agent.display:_shell_head_word`
fn shell_head_word(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let words = call(
            world,
            "agent.display:_split_shell_words",
            Args::new([segment.clone()]),
        )
        .await?;
        while world.is_true(&words).await?
            && world
                .is_true(
                    &call(
                        world,
                        "re:match",
                        Args::new([
                            text("^[A-Za-z_]\\w*="),
                            item(world, &words, &Val::Int(0)).await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            world.call(&words, "pop", Args::new([Val::Int(0)])).await?;
        }
        call(
            world,
            "agent.display:_shell_basename",
            Args::new([if world.is_true(&words).await? {
                item(world, &words, &Val::Int(0)).await?
            } else {
                text("")
            }]),
        )
        .await
    })
}

/// `agent.display:_clean_shell_segment`
fn clean_shell_segment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let words = call(
            world,
            "agent.display:_split_shell_words",
            Args::new([segment.clone()]),
        )
        .await?;
        let out = list(vec![]);
        let mut i = Val::Int(0);
        while ordered(
            world,
            &i,
            &call(world, "builtins:len", Args::new([words.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let word = item(world, &words, &i).await?;
            if world
                .is_true(
                    &call(
                        world,
                        "re:match",
                        Args::new([text("^\\d*(?:>>?|<)$"), word.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "re:match",
                        Args::new([text("^\\d*(?:>&|<&)\\d+$"), word.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
            } else {
                world
                    .call(&out, "append", Args::new([word.clone()]))
                    .await?;
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
            }
        }
        world
            .call(
                &world
                    .call(&text(" "), "join", Args::new([out.clone()]))
                    .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `agent.display:_is_shell_boundary_echo`
fn is_shell_boundary_echo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let words = call(
            world,
            "agent.display:_split_shell_words",
            Args::new([segment.clone()]),
        )
        .await?;
        if !equal(
            world,
            &call(
                world,
                "agent.display:_shell_basename",
                Args::new([if world.is_true(&words).await? {
                    item(world, &words, &Val::Int(0)).await?
                } else {
                    text("")
                }]),
            )
            .await?,
            &text("echo"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "re:search",
                Args::new([
                    text("-{2,}|_exit=|(?:^|\\s|=)\\$[?{]|PIPESTATUS"),
                    world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([item(
                                world,
                                &words,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `agent.display:summarize_shell_command`
fn summarize_shell_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let original = call(
            world,
            "agent.display:_oneline",
            Args::new([command.clone()]),
        )
        .await?;
        if !world.is_true(&original).await? {
            return Ok(text(""));
        }
        let segments = call(
            world,
            "agent.display:_split_shell_compound",
            Args::new([original.clone()]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([segments.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok({
                let first_1 = call(
                    world,
                    "agent.display:_clean_shell_segment",
                    Args::new([if world.is_true(&segments).await? {
                        item(world, &segments, &Val::Int(0)).await?
                    } else {
                        original.clone()
                    }]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    original.clone()
                }
            });
        }
        let core = list(vec![]);
        let mut each_2 = Each::of(world, &segments).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let segment = thing_3;
            let cleaned = call(
                world,
                "agent.display:_clean_shell_segment",
                Args::new([segment.clone()]),
            )
            .await?;
            if world.is_true(&cleaned).await?
                && (!contains(
                    world,
                    &world.look_up("agent.display:_SHELL_SILENT_HEADS").await?,
                    &call(
                        world,
                        "agent.display:_shell_head_word",
                        Args::new([cleaned.clone()]),
                    )
                    .await?,
                )
                .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "agent.display:_is_shell_boundary_echo",
                            Args::new([cleaned.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                world
                    .call(&core, "append", Args::new([cleaned.clone()]))
                    .await?;
            }
        }
        if !world.is_true(&core).await? {
            return Ok(original.clone());
        }
        let count = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([core.clone()])).await?,
            &Val::Int(1),
        )
        .await?;
        if !world.is_true(&count).await? {
            return item(world, &core, &Val::Int(0)).await;
        }
        call(
            world,
            "agent.display:t",
            Args::new([if equal(world, &count, &Val::Int(1)).await? {
                text("display.preview.shell_plus_one")
            } else {
                text("display.preview.shell_plus_many")
            }])
            .with("first", item(world, &core, &Val::Int(0)).await?)
            .with("count", count.clone()),
        )
        .await
    })
}

/// `agent.display:_read_file_line_label`
fn read_file_line_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&args_, "get", Args::new([text("offset")]))
                    .await?,
                world
                    .call(&args_, "get", Args::new([text("limit")]))
                    .await?,
            ]),
        )
        .await?;
        let offset = part_1;
        let limit = part_2;
        if !(world
            .is_instance(&offset, &world.name("builtins:int")?)
            .await?)
            || (ordered(world, &offset, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(text(""));
        }
        Ok(
            if world
                .is_instance(&limit, &world.name("builtins:int")?)
                .await?
                && (ordered(world, &limit, &Val::Int(1), std::cmp::Ordering::is_gt).await?)
            {
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("L");
                    shown_3 += &shown(world, &offset, ' ', "").await?;
                    shown_3.push_str("-");
                    shown_3 += &shown(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &op(world, Op::Add, &offset, &limit).await?,
                            &Val::Int(1),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                }
            } else {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("L");
                    shown_4 += &shown(world, &offset, ' ', "").await?;
                    Val::from(shown_4)
                }
            },
        )
    })
}

/// `agent.display:redact_tool_args_for_display`
fn redact_tool_args_for_display(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        if !(world
            .is_instance(&args_, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(args_.clone());
        }
        if (equal(world, &tool_name, &text("browser_type")).await?)
            && world
                .is_instance(
                    &world.call(&args_, "get", Args::new([text("text")])).await?,
                    &world.name("builtins:str")?,
                )
                .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.all(&args_, world).await?;
                new_1.put(
                    text("text"),
                    call(
                        world,
                        "agent.display:redact_sensitive_text",
                        Args::new([item(world, &args_, &text("text")).await?])
                            .with("force", Val::Bool(true)),
                    )
                    .await?,
                );
                new_1.done()
            });
        }
        if (equal(world, &tool_name, &text("browser_exec")).await?)
            && world
                .is_instance(
                    &world.call(&args_, "get", Args::new([text("code")])).await?,
                    &world.name("builtins:str")?,
                )
                .await?
        {
            let mask_typed_browser_text = world
                .look_up("agent.redact_browser_input:mask_typed_browser_text")
                .await?;
            return Ok({
                let new_2 = NewDict::default();
                new_2.all(&args_, world).await?;
                new_2.put(
                    text("code"),
                    call(
                        world,
                        "agent.display:redact_sensitive_text",
                        Args::new([world
                            .call(
                                &mask_typed_browser_text,
                                "__call__",
                                Args::new([item(world, &args_, &text("code")).await?]),
                            )
                            .await?])
                        .with("force", Val::Bool(true)),
                    )
                    .await?,
                );
                new_2.done()
            });
        }
        Ok(args_.clone())
    })
}

/// `agent.display:_delegate_task_goals`
fn delegate_task_goals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tasks = locals.take("tasks");
        let per_goal_len = locals.take("per_goal_len");
        if !(world
            .is_instance(&tasks, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let raw_goals = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &tasks).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let task = thing_3;
                    if !(world
                        .is_instance(&task, &world.name("builtins:dict")?)
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(world.call(&task, "get", Args::new([text("goal")])).await?);
                }
                all_1
            }))
            .await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &raw_goals).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let g = thing_6;
                all_4.push(
                    call(
                        world,
                        "agent.display:_tail_trunc",
                        Args::new([
                            {
                                let first_7 = if g.is_none() {
                                    text("?")
                                } else {
                                    call(
                                        world,
                                        "agent.display:_oneline",
                                        Args::new([call(
                                            world,
                                            "builtins:str",
                                            Args::new([g.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?
                                };
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("?")
                                }
                            },
                            per_goal_len.clone(),
                        ]),
                    )
                    .await?,
                );
            }
            all_4
        }))
    })
}

/// `agent.display:_browser_exec_step_label`
fn browser_exec_step_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_chars = locals.take("max_chars");
        let first = world
            .call(
                &item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_1 = world
                                                .call(
                                                    &args_,
                                                    "get",
                                                    Args::new([text("code"), text("")]),
                                                )
                                                .await?;
                                            if world.is_true(&first_1).await? {
                                                first_1
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "split",
                            Args::new([text("\n"), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let label = if world
            .is_true(
                &world
                    .call(&first, "startswith", Args::new([text("#")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &world.call(&first, "lstrip", Args::new([text("#")])).await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        if !world.is_true(&label).await? {
            return Ok(Val::None);
        }
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([label.clone()])).await?,
                &max_chars,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &label,
                        &slice(
                            world,
                            Val::None,
                            op(world, Op::Sub, &max_chars, &Val::Int(1)).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("…"),
                )
                .await?
            } else {
                label.clone()
            },
        )
    })
}

/// `agent.display:_delegate_action_preview`
fn delegate_action_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let action = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&args_, "get", Args::new([text("action")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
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
        if contains(
            world,
            &Val::tuple([text("list"), text("steer"), text("stop")]),
            &action,
        )
        .await?
        {
            return world
                .call(
                    &{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &action, ' ', "").await?;
                        shown_2.push_str(" ");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_3 = world
                                                .call(
                                                    &args_,
                                                    "get",
                                                    Args::new([text("subagent_id")]),
                                                )
                                                .await?;
                                            if world.is_true(&first_3).await? {
                                                first_3
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    },
                    "strip",
                    Args::default(),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `agent.display:_preview_browser_exec`
fn preview_browser_exec(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let label = call(
            world,
            "agent.display:_browser_exec_step_label",
            Args::new([args_.clone()]),
        )
        .await?;
        if !label.is_none() {
            return call(
                world,
                "agent.display:_tail_trunc",
                Args::new([label.clone(), max_len.clone()]),
            )
            .await;
        }
        Ok({
            let first_1 = call(
                world,
                "agent.display:_tail_trunc",
                Args::new([
                    call(
                        world,
                        "agent.display:_oneline",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(&args_, "get", Args::new([text("code"), text("")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
                    max_len.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `agent.display:_preview_delegate_task`
fn preview_delegate_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let action_preview = call(
            world,
            "agent.display:_delegate_action_preview",
            Args::new([args_.clone()]),
        )
        .await?;
        let tasks = world
            .call(&args_, "get", Args::new([text("tasks")]))
            .await?;
        if !action_preview.is_none() {
            return call(
                world,
                "agent.display:_tail_trunc",
                Args::new([action_preview.clone(), max_len.clone()]),
            )
            .await;
        }
        if world.is_true(&tasks).await?
            && world
                .is_instance(&tasks, &world.name("builtins:list")?)
                .await?
        {
            let goals = call(
                world,
                "agent.display:_delegate_task_goals",
                Args::new([tasks.clone()]).with("per_goal_len", Val::Int(40)),
            )
            .await?;
            let preview = if world.is_true(&goals).await? {
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.preview.delegate_tasks")])
                        .with(
                            "count",
                            call(world, "builtins:len", Args::new([goals.clone()])).await?,
                        )
                        .with(
                            "goals",
                            world
                                .call(&text(" | "), "join", Args::new([goals.clone()]))
                                .await?,
                        ),
                )
                .await?
            } else {
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.preview.delegate_parallel_tasks")]).with(
                        "count",
                        call(world, "builtins:len", Args::new([tasks.clone()])).await?,
                    ),
                )
                .await?
            };
            return call(
                world,
                "agent.display:_tail_trunc",
                Args::new([preview.clone(), max_len.clone()]),
            )
            .await;
        }
        let goal = world
            .call(&args_, "get", Args::new([text("goal"), text("")]))
            .await?;
        Ok(if goal.is_none() {
            Val::None
        } else {
            {
                let first_1 = call(
                    world,
                    "agent.display:_tail_trunc",
                    Args::new([
                        call(
                            world,
                            "agent.display:_oneline",
                            Args::new([
                                call(world, "builtins:str", Args::new([goal.clone()])).await?
                            ]),
                        )
                        .await?,
                        max_len.clone(),
                    ]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            }
        })
    })
}

/// `agent.display:_preview_process_manage`
fn preview_process_manage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_4, part_5, part_6, part_7] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &Val::tuple([
                            text("action"),
                            text("session_id"),
                            text("data"),
                            text("timeout"),
                        ]),
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let k = thing_3;
                        all_1.push(world.call(&args_, "get", Args::new([k.clone()])).await?);
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let action = part_4;
        let sid = part_5;
        let data = part_6;
        let timeout_val = part_7;
        let parts = list(vec![
            if world.is_true(&action).await? {
                call(world, "builtins:str", Args::new([action.clone()])).await?
            } else {
                text("")
            },
            if world.is_true(&sid).await? {
                item(
                    world,
                    &call(world, "builtins:str", Args::new([sid.clone()])).await?,
                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                )
                .await?
            } else {
                text("")
            },
            if world.is_true(&data).await? {
                {
                    let mut shown_8 = String::new();
                    shown_8.push_str("\"");
                    shown_8 += &shown(
                        world,
                        &call(
                            world,
                            "agent.display:_oneline",
                            Args::new([item(
                                world,
                                &call(world, "builtins:str", Args::new([data.clone()])).await?,
                                &slice(world, Val::None, Val::Int(20), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_8.push_str("\"");
                    Val::from(shown_8)
                }
            } else {
                text("")
            },
            if world.is_true(&timeout_val).await? && (equal(world, &action, &text("wait")).await?) {
                {
                    let mut shown_9 = String::new();
                    shown_9 += &shown(world, &timeout_val, ' ', "").await?;
                    shown_9.push_str("s");
                    Val::from(shown_9)
                }
            } else {
                text("")
            },
        ]);
        Ok({
            let first_10 = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_11 = Vec::new();
                        let mut each_12 = Each::of(world, &parts).await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let p = thing_13;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_11.push(p.clone());
                        }
                        all_11
                    })]),
                )
                .await?;
            if world.is_true(&first_10).await? {
                first_10
            } else {
                Val::None
            }
        })
    })
}

/// `agent.display:_preview_todo_list`
fn preview_todo_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let todos_arg = world
            .call(&args_, "get", Args::new([text("todos")]))
            .await?;
        let verb = call(
            world,
            "agent.display:t",
            Args::new([
                if world
                    .is_true(
                        &world
                            .call(&args_, "get", Args::new([text("merge"), Val::Bool(false)]))
                            .await?,
                    )
                    .await?
                {
                    text("display.preview.todo_verb_updating")
                } else {
                    text("display.preview.todo_verb_planning")
                },
            ]),
        )
        .await?;
        Ok(if todos_arg.is_none() {
            call(
                world,
                "agent.display:t",
                Args::new([text("display.preview.todo_reading")]),
            )
            .await?
        } else {
            call(
                world,
                "agent.display:t",
                Args::new([text("display.preview.todo_tasks")])
                    .with("verb", verb.clone())
                    .with(
                        "count",
                        call(world, "builtins:len", Args::new([todos_arg.clone()])).await?,
                    ),
            )
            .await?
        })
    })
}

/// `agent.display:_preview_shell`
fn preview_shell(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.shared("key");
        let build = world.closure(
            "agent.display:_preview_shell.<locals>._build",
            &[],
            preview_shell_build,
            vec![
                Param {
                    name: "args",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "max_len",
                    kind: "",
                    default: None,
                },
            ],
            &[("key", &key)],
        );
        Ok(build.clone())
    })
}

/// `agent.display:_preview_shell.<locals>._build`
fn preview_shell_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let key = locals.shared("key");
        let command = world.call(&args_, "get", Args::new([key.get()])).await?;
        Ok(if command.is_none() {
            Val::None
        } else {
            {
                let first_1 = call(
                    world,
                    "agent.display:_tail_trunc",
                    Args::new([
                        call(
                            world,
                            "agent.display:summarize_shell_command",
                            Args::new([call(
                                world,
                                "agent.display:sanitize_command_for_display",
                                Args::new([call(
                                    world,
                                    "builtins:str",
                                    Args::new([command.clone()]),
                                )
                                .await?]),
                            )
                            .await?]),
                        )
                        .await?,
                        max_len.clone(),
                    ]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            }
        })
    })
}

/// `agent.display:_preview_read_file`
fn preview_read_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let path = {
            let first_2 = world.call(&args_, "get", Args::new([text("path")])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world.call(&args_, "get", Args::new([text("file")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(&args_, "get", Args::new([text("filepath")]))
                            .await?
                    }
                }
            }
        };
        let label = if !path.is_none() {
            {
                let first_3 = world
                    .get(
                        &call(
                            world,
                            "agent.display:Path",
                            Args::new([world
                                .call(
                                    &call(world, "builtins:str", Args::new([path.clone()])).await?,
                                    "replace",
                                    Args::new([text("\\"), text("/")]),
                                )
                                .await?]),
                        )
                        .await?,
                        "name",
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(world, "builtins:str", Args::new([path.clone()])).await?
                }
            }
        } else {
            Val::None
        };
        Ok(if label.is_none() {
            Val::None
        } else {
            {
                let first_4 = call(
                    world,
                    "agent.display:_tail_trunc",
                    Args::new([
                        world
                            .call(
                                &{
                                    let mut shown_5 = String::new();
                                    shown_5 += &shown(world, &label, ' ', "").await?;
                                    shown_5.push_str(" ");
                                    shown_5 += &shown(
                                        world,
                                        &call(
                                            world,
                                            "agent.display:_read_file_line_label",
                                            Args::new([args_.clone()]),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_5)
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        max_len.clone(),
                    ]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::None
                }
            }
        })
    })
}

/// `agent.display:_memory_first_op`
fn memory_first_op(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let ops = world
            .call(&args_, "get", Args::new([text("operations")]))
            .await?;
        if !(world
            .is_instance(&ops, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&ops).await?
        {
            return Ok(Val::tuple([args_.clone(), text("")]));
        }
        let first = if world
            .is_instance(
                &item(world, &ops, &Val::Int(0)).await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            item(world, &ops, &Val::Int(0)).await?
        } else {
            NewDict::default().done()
        };
        Ok(Val::tuple([
            first.clone(),
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([ops.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" (");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "agent.display:t",
                            Args::new([text("cli.shared.n_more")]).with(
                                "count",
                                op(
                                    world,
                                    Op::Sub,
                                    &call(world, "builtins:len", Args::new([ops.clone()])).await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            ),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }
            } else {
                text("")
            },
        ]))
    })
}

/// `agent.display:_preview_memory`
fn preview_memory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.display:_memory_first_op",
                Args::new([args_.clone()]),
            )
            .await?,
        )
        .await?;
        let op_ = part_1;
        let more = part_2;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&op_, "get", Args::new([text("action"), text("")]))
                    .await?,
                world
                    .call(&args_, "get", Args::new([text("target"), text("")]))
                    .await?,
            ]),
        )
        .await?;
        let action = part_3;
        let target = part_4;
        if equal(world, &action, &text("add")).await? {
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("+");
                shown_5 += &shown(world, &target, ' ', "").await?;
                shown_5.push_str(": \"");
                shown_5 += &shown(
                    world,
                    &call(
                        world,
                        "agent.display:_clip",
                        Args::new([
                            call(
                                world,
                                "agent.display:_oneline",
                                Args::new([{
                                    let first_7 = world
                                        .call(&op_, "get", Args::new([text("content")]))
                                        .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        {
                                            let first_6 = world
                                                .call(&op_, "get", Args::new([text("new_text")]))
                                                .await?;
                                            if world.is_true(&first_6).await? {
                                                first_6
                                            } else {
                                                text("")
                                            }
                                        }
                                    }
                                }]),
                            )
                            .await?,
                            Val::Int(25),
                        ]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str("\"");
                shown_5 += &shown(world, &more, ' ', "").await?;
                Val::from(shown_5)
            });
        }
        if contains(
            world,
            &Val::tuple([text("replace"), text("patch"), text("remove")]),
            &action,
        )
        .await?
        {
            let old = {
                let first_8 = call(
                    world,
                    "agent.display:_oneline",
                    Args::new([{
                        let first_9 = world
                            .call(&op_, "get", Args::new([text("old_text")]))
                            .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.preview.missing_old_text")]),
                    )
                    .await?
                }
            };
            return Ok({
                let mut shown_10 = String::new();
                shown_10 += &shown(
                    world,
                    &if equal(world, &action, &text("remove")).await? {
                        text("-")
                    } else {
                        text("~")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_10 += &shown(world, &target, ' ', "").await?;
                shown_10.push_str(": \"");
                shown_10 += &shown(
                    world,
                    &item(
                        world,
                        &old,
                        &slice(world, Val::None, Val::Int(20), Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str("\"");
                shown_10 += &shown(world, &more, ' ', "").await?;
                Val::from(shown_10)
            });
        }
        Ok(action.clone())
    })
}

/// `agent.display:_preview_send_message`
fn preview_send_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        call(
            world,
            "agent.display:t",
            Args::new([text("display.preview.send_message_to")])
                .with(
                    "target",
                    world
                        .call(&args_, "get", Args::new([text("target"), text("?")]))
                        .await?,
                )
                .with(
                    "message",
                    call(
                        world,
                        "agent.display:_tail_trunc",
                        Args::new([
                            call(
                                world,
                                "agent.display:_oneline",
                                Args::new([world
                                    .call(&args_, "get", Args::new([text("message"), text("")]))
                                    .await?]),
                            )
                            .await?,
                            Val::Int(20),
                        ]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.display:_preview_skill_view`
fn preview_skill_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let name = call(
            world,
            "agent.display:_oneline",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world.call(&args_, "get", Args::new([text("name")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?]),
        )
        .await?;
        let file_path = world
            .call(&args_, "get", Args::new([text("file_path")]))
            .await?;
        let label = if world.is_true(&file_path).await? {
            if world.is_true(&name).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &name, ' ', "").await?;
                    shown_2.push_str(" → ");
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "agent.display:_oneline",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([file_path.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                }
            } else {
                call(
                    world,
                    "agent.display:_oneline",
                    Args::new([call(world, "builtins:str", Args::new([file_path.clone()])).await?]),
                )
                .await?
            }
        } else {
            name.clone()
        };
        Ok({
            let first_3 = call(
                world,
                "agent.display:_tail_trunc",
                Args::new([label.clone(), max_len.clone()]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::None
            }
        })
    })
}

/// `agent.display:_preview_clarify`
fn preview_clarify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let questions = world
            .call(&args_, "get", Args::new([text("questions")]))
            .await?;
        let first = if world
            .is_instance(&questions, &world.name("builtins:list")?)
            .await?
            && world.is_true(&questions).await?
        {
            item(world, &questions, &Val::Int(0)).await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&first, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let first_1 = call(
                world,
                "agent.display:_tail_trunc",
                Args::new([
                    call(
                        world,
                        "agent.display:_oneline",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(&first, "get", Args::new([text("question")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
                    max_len.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `agent.display:_preview_bridge_call`
fn preview_bridge_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.shared("tool_name");
        let build = world.closure(
            "agent.display:_preview_bridge_call.<locals>._build",
            &[],
            preview_bridge_call_build,
            vec![
                Param {
                    name: "args",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "max_len",
                    kind: "",
                    default: None,
                },
            ],
            &[("tool_name", &tool_name)],
        );
        Ok(build.clone())
    })
}

/// `agent.display:_preview_bridge_call.<locals>._build`
fn preview_bridge_call_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let tool_name = locals.shared("tool_name");
        let labels = call(
            world,
            "agent.display:bridge_tool_labels",
            Args::new([tool_name.get(), args_.clone()]),
        )
        .await?;
        if !world.is_true(&labels).await? {
            return call(
                world,
                "agent.display:_primary_arg_preview",
                Args::new([tool_name.get(), args_.clone(), max_len.clone()]),
            )
            .await;
        }
        let extra = if ordered(
            world,
            &call(world, "builtins:len", Args::new([labels.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" +");
                shown_1 += &shown(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([labels.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        Ok({
            let first_2 = call(
                world,
                "agent.display:_tail_trunc",
                Args::new([
                    {
                        let mut shown_3 = String::new();
                        shown_3 += &shown(
                            world,
                            &world
                                .get(&item(world, &labels, &Val::Int(0)).await?, "text")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3 += &shown(world, &extra, ' ', "").await?;
                        Val::from(shown_3)
                    },
                    max_len.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::None
            }
        })
    })
}

/// `agent.display:<lambda>:487`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        Ok(call(
            world,
            "agent.display:t",
            Args::new([text("display.preview.session_search_recall")]).with(
                "query",
                call(
                    world,
                    "agent.display:_clip",
                    Args::new([
                        call(
                            world,
                            "agent.display:_oneline",
                            Args::new([world
                                .call(&args_, "get", Args::new([text("query"), text("")]))
                                .await?]),
                        )
                        .await?,
                        Val::Int(25),
                    ]),
                )
                .await?,
            ),
        )
        .await?)
    })
}

/// `agent.display:_primary_arg_preview`
fn primary_arg_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let key = {
            let first_5 = world
                .call(
                    &world.look_up("agent.display:_PRIMARY_ARGS").await?,
                    "get",
                    Args::new([tool_name.clone()]),
                )
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let mut found_1 = None;
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .look_up("agent.display:_FALLBACK_PREVIEW_KEYS")
                            .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let k = thing_4;
                        if !(contains(world, &args_, &k).await?) {
                            continue;
                        }
                        found_1 = Some(k.clone());
                        break 'search_2;
                    }
                    match found_1 {
                        Some(found_1) => found_1,
                        None => Val::None,
                    }
                }
            }
        };
        if !world.is_true(&key).await? || (!contains(world, &args_, &key).await?) {
            return Ok(Val::None);
        }
        let value = item(world, &args_, &key).await?;
        let preview = call(
            world,
            "agent.display:_oneline",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([
                    if world
                        .is_instance(&value, &world.name("builtins:list")?)
                        .await?
                    {
                        if world.is_true(&value).await? {
                            item(world, &value, &Val::Int(0)).await?
                        } else {
                            text("")
                        }
                    } else {
                        value.clone()
                    },
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(if world.is_true(&preview).await? {
            call(
                world,
                "agent.display:_tail_trunc",
                Args::new([preview.clone(), max_len.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `agent.display:_tool_verb`
fn tool_verb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        Ok(
            if contains(
                world,
                &world.look_up("agent.display:_TOOL_VERB_TOOLS").await?,
                &tool_name,
            )
            .await?
            {
                call(
                    world,
                    "agent.display:t",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("display.verb.");
                        shown_1 += &shown(world, &tool_name, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `agent.display:bridge_generating_phrase`
fn bridge_generating_phrase(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        if !(world
            .is_true(&world.look_up("agent.display:_friendly_tool_labels").await?)
            .await?)
            || (!contains(
                world,
                &world
                    .look_up("agent.display:_BRIDGE_GENERATING_TOOLS")
                    .await?,
                &tool_name,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.display:t",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("display.bridge_generating.");
                shown_1 += &shown(world, &tool_name, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `agent.display:bridge_tool_labels`
fn bridge_tool_labels(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        Ok(
            if world
                .is_true(&world.look_up("agent.display:_friendly_tool_labels").await?)
                .await?
            {
                call(
                    world,
                    "agent.display:tool_labels_for_call",
                    Args::new([tool_name.clone(), args_.clone()]),
                )
                .await?
            } else {
                list(vec![])
            },
        )
    })
}

/// `agent.display:tool_row_emoji`
fn tool_row_emoji(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let default = locals.take("default");
        let labels = if world.is_true(&args_).await? {
            call(
                world,
                "agent.display:bridge_tool_labels",
                Args::new([tool_name.clone(), args_.clone()]),
            )
            .await?
        } else {
            list(vec![])
        };
        Ok(if world.is_true(&labels).await? {
            world
                .get(&item(world, &labels, &Val::Int(0)).await?, "emoji")
                .await?
        } else {
            call(
                world,
                "agent.display:get_tool_emoji",
                Args::new([tool_name.clone(), default.clone()]),
            )
            .await?
        })
    })
}

/// `agent.display:build_tool_label`
fn build_tool_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let max_len = locals.take("max_len");
        let labels = call(
            world,
            "agent.display:bridge_tool_labels",
            Args::new([tool_name.clone(), args_.clone()]),
        )
        .await?;
        let mut preview = Val::None;
        if world.is_true(&labels).await? {
            let label = item(world, &labels, &Val::Int(0)).await?;
            preview = call(
                world,
                "agent.display:_tail_trunc",
                Args::new([
                    world.get(&label, "preview").await?,
                    if !max_len.is_none() {
                        max_len.clone()
                    } else {
                        world.look_up("agent.display:_tool_preview_max_len").await?
                    },
                ]),
            )
            .await?;
            let extra = if ordered(
                world,
                &call(world, "builtins:len", Args::new([labels.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" +");
                    shown_1 += &shown(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:len", Args::new([labels.clone()])).await?,
                            &Val::Int(1),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }
            } else {
                text("")
            };
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &world.get(&label, "text").await?, ' ', "").await?;
                shown_2 += &shown(
                    world,
                    &if world.is_true(&preview).await? {
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str(" ");
                            shown_3 += &shown(world, &preview, ' ', "").await?;
                            Val::from(shown_3)
                        }
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(world, &extra, ' ', "").await?;
                Val::from(shown_2)
            });
        }
        let verb = call(
            world,
            "agent.display:get_tool_verb",
            Args::new([tool_name.clone()]),
        )
        .await?;
        if world.is_true(&verb).await?
            && (contains(
                world,
                &world
                    .look_up("agent.display:_TOOL_VERBS_NO_PREVIEW")
                    .await?,
                &tool_name,
            )
            .await?)
        {
            return Ok(verb.clone());
        }
        preview = call(
            world,
            "agent.display:build_tool_preview",
            Args::new([tool_name.clone(), args_.clone()]).with("max_len", max_len.clone()),
        )
        .await?;
        if !world.is_true(&verb).await? {
            return Ok(preview.clone());
        }
        Ok(if world.is_true(&preview).await? {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &verb, ' ', "").await?;
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "agent.display:tool_verb_connector",
                        Args::new([tool_name.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4 += &shown(world, &preview, ' ', "").await?;
                Val::from(shown_4)
            }
        } else {
            verb.clone()
        })
    })
}

/// `agent.display:_display_diff_path`
fn display_diff_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &world.call(&path, "resolve", Args::default()).await?,
                            "relative_to",
                            Args::new([world
                                .call(
                                    &world
                                        .call(
                                            &world.look_up("agent.display:Path").await?,
                                            "cwd",
                                            Args::default(),
                                        )
                                        .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:str", Args::new([path.clone()])).await?,
                    ));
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

/// `agent.display:_resolve_skill_manage_paths`
fn resolve_skill_manage_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let action = world
            .call(&args_, "get", Args::new([text("action")]))
            .await?;
        let name = world.call(&args_, "get", Args::new([text("name")])).await?;
        if !world.is_true(&action).await? || !world.is_true(&name).await? {
            return Ok(list(vec![]));
        }
        let find_skill = world
            .look_up("tools.skill_manager_tool:_find_skill")
            .await?;
        let resolve_skill_dir = world
            .look_up("tools.skill_manager_tool:_resolve_skill_dir")
            .await?;
        if equal(world, &action, &text("create")).await? {
            return Ok(list(vec![
                op(
                    world,
                    Op::Div,
                    &world
                        .call(
                            &resolve_skill_dir,
                            "__call__",
                            Args::new([
                                name.clone(),
                                world
                                    .call(&args_, "get", Args::new([text("category")]))
                                    .await?,
                            ]),
                        )
                        .await?,
                    &text("SKILL.md"),
                )
                .await?,
            ]));
        }
        let existing = world
            .call(&find_skill, "__call__", Args::new([name.clone()]))
            .await?;
        if !world.is_true(&existing).await? {
            return Ok(list(vec![]));
        }
        let skill_dir = call(
            world,
            "agent.display:Path",
            Args::new([item(world, &existing, &text("path")).await?]),
        )
        .await?;
        let file_path = world
            .call(&args_, "get", Args::new([text("file_path")]))
            .await?;
        if equal(world, &action, &text("delete")).await? {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([world
                            .call(&skill_dir, "rglob", Args::new([text("*")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let path = thing_3;
                    if !(world
                        .is_true(&world.call(&path, "is_file", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(path.clone());
                }
                all_1
            }));
        }
        if world.is_true(&file_path).await?
            && (contains(
                world,
                &set(
                    world,
                    vec![
                        text("edit"),
                        text("patch"),
                        text("write_file"),
                        text("remove_file"),
                    ],
                )
                .await?,
                &action,
            )
            .await?)
        {
            return Ok(list(vec![
                op(world, Op::Div, &skill_dir, &file_path).await?,
            ]));
        }
        Ok(
            if contains(
                world,
                &set(world, vec![text("edit"), text("patch")]).await?,
                &action,
            )
            .await?
            {
                list(vec![
                    op(world, Op::Div, &skill_dir, &text("SKILL.md")).await?,
                ])
            } else {
                list(vec![])
            },
        )
    })
}

/// `agent.display:_cached_env_is_local`
fn cached_env_is_local(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let localenvironment = world
            .look_up("terminal_backends.local:LocalEnvironment")
            .await?;
        let cached_env_on_backend = world
            .look_up("tools.terminal_tool:_cached_env_on_backend")
            .await?;
        let env_lock = world.look_up("tools.terminal_tool:_env_lock").await?;
        let resolve_container_task_id = world
            .look_up("tools.terminal_tool:_resolve_container_task_id")
            .await?;
        let mut env = Val::None;
        let scope_1 = env_lock.clone();
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            env = world
                .call(
                    &cached_env_on_backend,
                    "__call__",
                    Args::new([
                        world
                            .call(
                                &resolve_container_task_id,
                                "__call__",
                                Args::new([task_id.clone()]),
                            )
                            .await?,
                        call(
                            world,
                            "builtins:frozenset",
                            Args::new([set(world, vec![text("local")]).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_3 = Val::Bool(env.is_none());
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::Bool(world.is_instance(&env, &localenvironment).await?)
            }
        })
    })
}

/// `agent.display:_resolve_local_edit_paths`
fn resolve_local_edit_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let function_args = locals.take("function_args");
        let task_id = locals.take("task_id");
        if !(world
            .is_instance(&function_args, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        if equal(world, &tool_name, &text("skill_manage")).await? {
            return call(
                world,
                "agent.display:_resolve_skill_manage_paths",
                Args::new([function_args.clone()]),
            )
            .await;
        }
        let path = if contains(
            world,
            &set(world, vec![text("write_file"), text("patch")]).await?,
            &tool_name,
        )
        .await?
        {
            world
                .call(&function_args, "get", Args::new([text("path")]))
                .await?
        } else {
            Val::None
        };
        if !world.is_true(&path).await?
            || !world.is_true(&task_id).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "agent.display:edit_runs_on_local_backend",
                        Args::new([function_args.clone(), task_id.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        let resolve_path_for_task = world
            .look_up("terminal_backends.workspace_paths:_resolve_path_for_task")
            .await?;
        Ok(list(vec![
            call(
                world,
                "agent.display:Path",
                Args::new([world
                    .call(
                        &resolve_path_for_task,
                        "__call__",
                        Args::new([path.clone(), task_id.clone()]),
                    )
                    .await?]),
            )
            .await?,
        ]))
    })
}

/// `agent.display:_result_succeeded`
fn result_succeeded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let data = if world.is_true(&result).await? {
            call(
                world,
                "agent.display:safe_json_loads",
                Args::new([result.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
            || world
                .is_true(&world.call(&data, "get", Args::new([text("error")])).await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(if contains(world, &data, &text("success")).await? {
            call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(&data, "get", Args::new([text("success")]))
                    .await?]),
            )
            .await?
        } else {
            Val::Bool(true)
        })
    })
}

/// `agent.display:_diff_from_snapshot`
fn diff_from_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        if !world.is_true(&snapshot).await? {
            return Ok(Val::None);
        }
        let chunks = list(vec![]);
        let mut each_1 = Each::of(world, &world.get(&snapshot, "paths").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            if contains(
                world,
                &world.get(&snapshot, "skipped").await?,
                &call(world, "builtins:str", Args::new([path.clone()])).await?,
            )
            .await?
            {
                continue;
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(
                            &world.get(&snapshot, "before").await?,
                            "get",
                            Args::new([
                                call(world, "builtins:str", Args::new([path.clone()])).await?
                            ]),
                        )
                        .await?,
                    call(
                        world,
                        "agent.display:_snapshot_text",
                        Args::new([path.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let before = part_3;
            let after = part_4;
            if (equal(world, &before, &after).await?)
                || (after.is_none()
                    && world
                        .is_true(&world.call(&path, "exists", Args::default()).await?)
                        .await?)
            {
                continue;
            }
            let display_path = call(
                world,
                "agent.display:_display_diff_path",
                Args::new([path.clone()]),
            )
            .await?;
            let diff = world
                .call(
                    &text(""),
                    "join",
                    Args::new([call(
                        world,
                        "agent.display:unified_diff",
                        Args::new([
                            world
                                .call(
                                    &{
                                        let first_5 = before.clone();
                                        if world.is_true(&first_5).await? {
                                            first_5
                                        } else {
                                            text("")
                                        }
                                    },
                                    "splitlines",
                                    Args::default().with("keepends", Val::Bool(true)),
                                )
                                .await?,
                            world
                                .call(
                                    &{
                                        let first_6 = after.clone();
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            text("")
                                        }
                                    },
                                    "splitlines",
                                    Args::default().with("keepends", Val::Bool(true)),
                                )
                                .await?,
                        ])
                        .with("fromfile", {
                            let mut shown_7 = String::new();
                            shown_7.push_str("a/");
                            shown_7 += &shown(world, &display_path, ' ', "").await?;
                            Val::from(shown_7)
                        })
                        .with("tofile", {
                            let mut shown_8 = String::new();
                            shown_8.push_str("b/");
                            shown_8 += &shown(world, &display_path, ' ', "").await?;
                            Val::from(shown_8)
                        }),
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&diff).await? {
                world
                    .call(
                        &chunks,
                        "append",
                        Args::new([
                            if world
                                .is_true(
                                    &world
                                        .call(&diff, "endswith", Args::new([text("\n")]))
                                        .await?,
                                )
                                .await?
                            {
                                diff.clone()
                            } else {
                                op(world, Op::Add, &diff, &text("\n")).await?
                            },
                        ]),
                    )
                    .await?;
            }
        }
        Ok({
            let first_9 = world
                .call(&text(""), "join", Args::new([chunks.clone()]))
                .await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                Val::None
            }
        })
    })
}

/// `agent.display:_emit_inline_diff`
fn emit_inline_diff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let diff_text = locals.take("diff_text");
        let print_fn = locals.take("print_fn");
        if print_fn.is_none() || !world.is_true(&diff_text).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &list({
                    let mut all_4 = Vec::new();
                    all_4.push(
                        call(
                            world,
                            "agent.display:t",
                            Args::new([text("display.diff.review_header")]),
                        )
                        .await?,
                    );
                    all_4.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &world
                                            .call(&diff_text, "rstrip", Args::new([text("\n")]))
                                            .await?,
                                        "splitlines",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                world
                    .call(&print_fn, "__call__", Args::new([line.clone()]))
                    .await?;
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `agent.display:_render_inline_unified_diff`
fn render_inline_unified_diff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let diff = locals.take("diff");
        let rendered = list(vec![]);
        let value_1 = Val::None;
        let mut from_file = value_1.clone();
        let mut to_file = value_1.clone();
        let mut each_2 = Each::of(
            world,
            &world.call(&diff, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let raw_line = thing_3;
            if world
                .is_true(
                    &world
                        .call(&raw_line, "startswith", Args::new([text("--- ")]))
                        .await?,
                )
                .await?
            {
                from_file = world
                    .call(
                        &item(
                            world,
                            &raw_line,
                            &slice(world, Val::Int(4), Val::None, Val::None).await?,
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&raw_line, "startswith", Args::new([text("+++ ")]))
                        .await?,
                )
                .await?
            {
                to_file = world
                    .call(
                        &item(
                            world,
                            &raw_line,
                            &slice(world, Val::Int(4), Val::None, Val::None).await?,
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&from_file).await? || world.is_true(&to_file).await? {
                    world
                        .call(
                            &rendered,
                            "append",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4 += &shown(
                                    world,
                                    &item(
                                        world,
                                        &call(world, "agent.display:_diff_ansi", Args::default())
                                            .await?,
                                        &text("file"),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4 += &shown(
                                    world,
                                    &{
                                        let first_5 = from_file.clone();
                                        if world.is_true(&first_5).await? {
                                            first_5
                                        } else {
                                            text("a/?")
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4.push_str(" → ");
                                shown_4 += &shown(
                                    world,
                                    &{
                                        let first_6 = to_file.clone();
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            text("b/?")
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4 += &shown(
                                    world,
                                    &world.look_up("agent.display:_ANSI_RESET").await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
                }
                continue;
            }
            let color = {
                let mut found_7 = None;
                let mut each_9 = Each::of(
                    world,
                    &world.look_up("agent.display:_DIFF_LINE_COLORS").await?,
                )
                .await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let prefix = part_11;
                    let c = part_12;
                    if !(world
                        .is_true(
                            &world
                                .call(&raw_line, "startswith", Args::new([prefix.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    found_7 = Some(c.clone());
                    break 'search_8;
                }
                match found_7 {
                    Some(found_7) => found_7,
                    None => Val::None,
                }
            };
            if world.is_true(&color).await? {
                world
                    .call(
                        &rendered,
                        "append",
                        Args::new([{
                            let mut shown_13 = String::new();
                            shown_13 += &shown(
                                world,
                                &item(
                                    world,
                                    &call(world, "agent.display:_diff_ansi", Args::default())
                                        .await?,
                                    &color,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_13 += &shown(world, &raw_line, ' ', "").await?;
                            shown_13 += &shown(
                                world,
                                &world.look_up("agent.display:_ANSI_RESET").await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_13)
                        }]),
                    )
                    .await?;
            } else if world.is_true(&raw_line).await? {
                world
                    .call(&rendered, "append", Args::new([raw_line.clone()]))
                    .await?;
            }
        }
        Ok(rendered.clone())
    })
}

/// `agent.display:_split_unified_diff_sections`
fn split_unified_diff_sections(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let diff = locals.take("diff");
        let sections = list(vec![list(vec![])]);
        let mut each_1 = Each::of(
            world,
            &world.call(&diff, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("--- ")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(&item(world, &sections, &Val::Int(-1)).await?)
                    .await?
            {
                world
                    .call(&sections, "append", Args::new([list(vec![])]))
                    .await?;
            }
            world
                .call(
                    &item(world, &sections, &Val::Int(-1)).await?,
                    "append",
                    Args::new([line.clone()]),
                )
                .await?;
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &sections).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let section = thing_5;
                if !world.is_true(&section).await? {
                    continue;
                }
                all_3.push(
                    world
                        .call(&text("\n"), "join", Args::new([section.clone()]))
                        .await?,
                );
            }
            all_3
        }))
    })
}

/// `agent.display:KawaiiSpinner._skin_spinner_list`
fn kawaii_spinner_skin_spinner_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let fallback = locals.take("fallback");
        let mut done_1 = block(async {
            let skin = call(world, "agent.display:_get_skin", Args::default()).await?;
            return Ok(Flow::Return({
                let first_2 = if world.is_true(&skin).await? {
                    world
                        .call(
                            &world.get(&skin, "spinner").await?,
                            "get",
                            Args::new([key.clone(), list(vec![])]),
                        )
                        .await?
                } else {
                    Val::None
                };
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    fallback.clone()
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner.<lambda>:918`
fn kawaii_spinner_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        Ok(world
            .call(
                &cls,
                "_skin_spinner_list",
                Args::new([
                    text("waiting_faces"),
                    world.get(&cls, "KAWAII_WAITING").await?,
                ]),
            )
            .await?)
    })
}

/// `agent.display:KawaiiSpinner.<lambda>:919`
fn kawaii_spinner_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        Ok(world
            .call(
                &cls,
                "_skin_spinner_list",
                Args::new([
                    text("thinking_faces"),
                    world.get(&cls, "KAWAII_THINKING").await?,
                ]),
            )
            .await?)
    })
}

/// `agent.display:KawaiiSpinner._catalog_thinking_verbs`
fn kawaii_spinner_catalog_thinking_verbs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let verbs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "agent.display:t",
                            Args::new([text("display.thinking_verbs")]),
                        )
                        .await?,
                        "split",
                        Args::new([text(",")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let v = thing_3;
                if !(world
                    .is_true(&world.call(&v, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(world.call(&v, "strip", Args::default()).await?);
            }
            all_1
        });
        Ok(
            if world.is_true(&verbs).await?
                && (!equal(world, &verbs, &list(vec![text("display.thinking_verbs")])).await?)
            {
                verbs.clone()
            } else {
                world.get(&cls, "THINKING_VERBS").await?
            },
        )
    })
}

/// `agent.display:KawaiiSpinner.<lambda>:925`
fn kawaii_spinner_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        Ok(world
            .call(
                &cls,
                "_skin_spinner_list",
                Args::new([
                    text("thinking_verbs"),
                    world
                        .call(&cls, "_catalog_thinking_verbs", Args::default())
                        .await?,
                ]),
            )
            .await?)
    })
}

/// `agent.display:KawaiiSpinner.__init__`
fn kawaii_spinner_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let spinner_type = locals.take("spinner_type");
        let print_fn = locals.take("print_fn");
        world.set(&this, "message", message.clone()).await?;
        world
            .set(
                &this,
                "spinner_frames",
                world
                    .call(
                        &world.get(&this, "SPINNERS").await?,
                        "get",
                        Args::new([
                            spinner_type.clone(),
                            item(world, &world.get(&this, "SPINNERS").await?, &text("dots"))
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "running", Val::Bool(false)).await?;
        let value_1 = Val::None;
        world.set(&this, "thread", value_1.clone()).await?;
        world.set(&this, "start_time", value_1.clone()).await?;
        let value_2 = Val::Int(0);
        world.set(&this, "frame_idx", value_2.clone()).await?;
        world.set(&this, "last_line_len", value_2.clone()).await?;
        world.set(&this, "_print_fn", print_fn.clone()).await?;
        world
            .set(&this, "_out", world.look_up("sys:stdout").await?)
            .await?;
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner._write`
fn kawaii_spinner_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let end = locals.take("end");
        let flush = locals.take("flush");
        if !world.get(&this, "_print_fn").await?.is_none() {
            let mut done_1 = block(async {
                world
                    .call(&this, "_print_fn", Args::new([text_.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            world
                .call(
                    &world.get(&this, "_out").await?,
                    "write",
                    Args::new([op(world, Op::Add, &text_, &end).await?]),
                )
                .await?;
            if world.is_true(&flush).await? {
                world
                    .call(&world.get(&this, "_out").await?, "flush", Args::default())
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner._is_tty`
fn kawaii_spinner_is_tty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_2 = call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "_out").await?, text("isatty")]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    world
                        .call(&world.get(&this, "_out").await?, "isatty", Args::default())
                        .await?
                } else {
                    first_2
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `agent.display:KawaiiSpinner._is_patch_stdout_proxy`
fn kawaii_spinner_is_patch_stdout_proxy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            let stdoutproxy = world
                .look_up("prompt_toolkit.patch_stdout:StdoutProxy")
                .await?;
            return Ok(Flow::Return(Val::Bool(
                world
                    .is_instance(&world.get(&this, "_out").await?, &stdoutproxy)
                    .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `agent.display:KawaiiSpinner._animate`
fn kawaii_spinner_animate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tty = world.get(&this, "_is_tty").await?;
        if !world.is_true(&tty).await? {
            world
                .call(
                    &this,
                    "_write",
                    Args::new([call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.spinner.tool_line")])
                            .with("message", world.get(&this, "message").await?),
                    )
                    .await?])
                    .with("flush", Val::Bool(true)),
                )
                .await?;
        }
        if !world.is_true(&tty).await?
            || world
                .is_true(
                    &world
                        .call(&this, "_is_patch_stdout_proxy", Args::default())
                        .await?,
                )
                .await?
        {
            while world.is_true(&world.get(&this, "running").await?).await? {
                call(
                    world,
                    "time:sleep",
                    Args::new([if !world.is_true(&tty).await? {
                        Val::Float(0.5)
                    } else {
                        Val::Float(0.1)
                    }]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        let skin = call(world, "agent.display:_get_skin", Args::default()).await?;
        let wings = if world.is_true(&skin).await? {
            world
                .call(&skin, "get_spinner_wings", Args::default())
                .await?
        } else {
            list(vec![])
        };
        while world.is_true(&world.get(&this, "running").await?).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "os:getenv",
                        Args::new([text("HERMES_SPINNER_PAUSE")]),
                    )
                    .await?,
                )
                .await?
            {
                call(world, "time:sleep", Args::new([Val::Float(0.1)])).await?;
                continue;
            }
            let frame = item(
                world,
                &world.get(&this, "spinner_frames").await?,
                &op(
                    world,
                    Op::Mod,
                    &world.get(&this, "frame_idx").await?,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "spinner_frames").await?]),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            let elapsed = if !world.get(&this, "start_time").await?.is_none() {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("(");
                    shown_1 += &shown(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "time:time", Args::default()).await?,
                            &world.get(&this, "start_time").await?,
                        )
                        .await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_1.push_str("s)");
                    Val::from(shown_1)
                }
            } else {
                text("(0.0s)")
            };
            let [part_2, part_3] = unpack(
                world,
                &if world.is_true(&wings).await? {
                    item(
                        world,
                        &wings,
                        &op(
                            world,
                            Op::Mod,
                            &world.get(&this, "frame_idx").await?,
                            &call(world, "builtins:len", Args::new([wings.clone()])).await?,
                        )
                        .await?,
                    )
                    .await?
                } else {
                    Val::tuple([text(""), text("")])
                },
            )
            .await?;
            let left = part_2;
            let right = part_3;
            let line = if world.is_true(&wings).await? {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("  ");
                    shown_4 += &shown(world, &left, ' ', "").await?;
                    shown_4.push_str(" ");
                    shown_4 += &shown(world, &frame, ' ', "").await?;
                    shown_4.push_str(" ");
                    shown_4 += &shown(world, &world.get(&this, "message").await?, ' ', "").await?;
                    shown_4.push_str(" ");
                    shown_4 += &shown(world, &right, ' ', "").await?;
                    shown_4.push_str(" ");
                    shown_4 += &shown(world, &elapsed, ' ', "").await?;
                    Val::from(shown_4)
                }
            } else {
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("  ");
                    shown_5 += &shown(world, &frame, ' ', "").await?;
                    shown_5.push_str(" ");
                    shown_5 += &shown(world, &world.get(&this, "message").await?, ' ', "").await?;
                    shown_5.push_str(" ");
                    shown_5 += &shown(world, &elapsed, ' ', "").await?;
                    Val::from(shown_5)
                }
            };
            world
                .call(
                    &this,
                    "_write",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("\r");
                        shown_6 += &shown(world, &line, ' ', "").await?;
                        shown_6 += &shown(
                            world,
                            &op(
                                world,
                                Op::Mul,
                                &text(" "),
                                &call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        op(
                                            world,
                                            Op::Sub,
                                            &world.get(&this, "last_line_len").await?,
                                            &call(world, "builtins:len", Args::new([line.clone()]))
                                                .await?,
                                        )
                                        .await?,
                                        Val::Int(0),
                                    ]),
                                )
                                .await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_6)
                    }])
                    .with("end", text(""))
                    .with("flush", Val::Bool(true)),
                )
                .await?;
            world
                .set(
                    &this,
                    "last_line_len",
                    call(world, "builtins:len", Args::new([line.clone()])).await?,
                )
                .await?;
            let own_7 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_7, "frame_idx").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_7, "frame_idx", new).await?;
            call(world, "time:sleep", Args::new([Val::Float(0.12)])).await?;
        }
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner.start`
fn kawaii_spinner_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "running").await?).await? {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                Val::Bool(true),
                call(world, "time:time", Args::default()).await?,
            ]),
        )
        .await?;
        world.set(&this, "running", part_1).await?;
        world.set(&this, "start_time", part_2).await?;
        world
            .set(
                &this,
                "thread",
                call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with("target", world.get(&this, "_animate").await?)
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
        world
            .call(&world.get(&this, "thread").await?, "start", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner.update_text`
fn kawaii_spinner_update_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let new_message = locals.take("new_message");
        world.set(&this, "message", new_message.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner._clear_line_blanks`
fn kawaii_spinner_clear_line_blanks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Mul,
            &text(" "),
            &call(
                world,
                "builtins:max",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &world.get(&this, "last_line_len").await?,
                        &Val::Int(5),
                    )
                    .await?,
                    Val::Int(40),
                ]),
            )
            .await?,
        )
        .await
    })
}

/// `agent.display:KawaiiSpinner.print_above`
fn kawaii_spinner_print_above(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        world
            .call(
                &this,
                "_write",
                Args::new([
                    if world.is_true(&world.get(&this, "running").await?).await? {
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("\r");
                            shown_1 += &shown(
                                world,
                                &world
                                    .call(&this, "_clear_line_blanks", Args::default())
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str("\r  ");
                            shown_1 += &shown(world, &text_, ' ', "").await?;
                            Val::from(shown_1)
                        }
                    } else {
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("  ");
                            shown_2 += &shown(world, &text_, ' ', "").await?;
                            Val::from(shown_2)
                        }
                    },
                ])
                .with("flush", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner.stop`
fn kawaii_spinner_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let final_message = locals.take("final_message");
        world.set(&this, "running", Val::Bool(false)).await?;
        if world.is_true(&world.get(&this, "thread").await?).await? {
            world
                .call(
                    &world.get(&this, "thread").await?,
                    "join",
                    Args::default().with("timeout", Val::Float(0.5)),
                )
                .await?;
        }
        let is_tty = world.get(&this, "_is_tty").await?;
        if world.is_true(&is_tty).await? {
            world
                .call(
                    &this,
                    "_write",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("\r");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(&this, "_clear_line_blanks", Args::default())
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("\r");
                        Val::from(shown_1)
                    }])
                    .with("end", text(""))
                    .with("flush", Val::Bool(true)),
                )
                .await?;
        }
        if world.is_true(&final_message).await? {
            let elapsed = if world
                .is_true(&world.get(&this, "start_time").await?)
                .await?
            {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str(" (");
                    shown_2 += &shown(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "time:time", Args::default()).await?,
                            &world.get(&this, "start_time").await?,
                        )
                        .await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_2.push_str("s)");
                    Val::from(shown_2)
                }
            } else {
                text("")
            };
            world
                .call(
                    &this,
                    "_write",
                    Args::new([if world.is_true(&is_tty).await? {
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("  ");
                            shown_3 += &shown(world, &final_message, ' ', "").await?;
                            Val::from(shown_3)
                        }
                    } else {
                        call(
                            world,
                            "agent.display:t",
                            Args::new([text("display.spinner.done_line")])
                                .with("message", final_message.clone())
                                .with("elapsed", elapsed.clone()),
                        )
                        .await?
                    }])
                    .with("flush", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.display:KawaiiSpinner.__enter__`
fn kawaii_spinner_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "start", Args::default()).await?;
        Ok(this.clone())
    })
}

/// `agent.display:KawaiiSpinner.__exit__`
fn kawaii_spinner_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "stop", Args::default()).await?;
        Ok(Val::Bool(false))
    })
}

/// `agent.display:_trim_error`
fn trim_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut msg = locals.take("msg");
        msg = world.call(&msg, "strip", Args::default()).await?;
        if contains(world, &msg, &text("File not found:")).await? {
            let tail = world
                .call(
                    &item(
                        world,
                        &world
                            .call(&msg, "partition", Args::new([text("File not found:")]))
                            .await?,
                        &Val::Int(2),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if contains(world, &tail, &text("/")).await? {
                msg = call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.failure.file_not_found")]).with(
                        "name",
                        item(
                            world,
                            &world
                                .call(&tail, "rsplit", Args::new([text("/"), Val::Int(1)]))
                                .await?,
                            &Val::Int(-1),
                        )
                        .await?,
                    ),
                )
                .await?;
            }
        }
        call(
            world,
            "agent.display:_tail_trunc",
            Args::new([
                msg.clone(),
                world.look_up("agent.display:_ERROR_SUFFIX_MAX_LEN").await?,
            ]),
        )
        .await
    })
}

/// `agent.display:_degraded_suffix`
fn degraded_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let reason = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(&data, "get", Args::new([text("reason")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            {
                                let first_1 =
                                    world.call(&data, "get", Args::new([text("error")])).await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    call(
                                        world,
                                        "agent.display:t",
                                        Args::new([text(
                                            "display.failure.terminal_backend_unavailable",
                                        )]),
                                    )
                                    .await?
                                }
                            }
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let hint = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = world
                            .call(&data, "get", Args::new([text("retry_hint")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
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
        let text_ = if world.is_true(&hint).await? {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &reason, ' ', "").await?;
                shown_4.push_str(" — ");
                shown_4 += &shown(world, &hint, ' ', "").await?;
                Val::from(shown_4)
            }
        } else {
            reason.clone()
        };
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str(" [");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "agent.display:_tail_trunc",
                    Args::new([
                        text_.clone(),
                        world
                            .look_up("agent.display:_DEGRADED_SUFFIX_MAX_LEN")
                            .await?,
                    ]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("]");
            Val::from(shown_5)
        })
    })
}

/// `agent.display:is_neutral_failure`
fn is_neutral_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let result = locals.take("result");
        if !contains(
            world,
            &world.look_up("agent.display:NEUTRAL_FAILURE_TOOLS").await?,
            &tool_name,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let data = if world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?
        {
            result.clone()
        } else {
            call(
                world,
                "agent.display:safe_json_loads",
                Args::new([result.clone()]),
            )
            .await?
        };
        let error = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&data, "get", Args::new([text("error")])).await?
        } else {
            result.clone()
        };
        Ok(Val::Bool(
            !contains(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = error.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                &world
                    .look_up("agent.display:_UNSAFE_FAILURE_MARKER")
                    .await?,
            )
            .await?,
        ))
    })
}

/// `agent.display:_domain`
fn domain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &world
                                .call(&url, "replace", Args::new([text("https://"), text("")]))
                                .await?,
                            "replace",
                            Args::new([text("http://"), text("")]),
                        )
                        .await?,
                    "split",
                    Args::new([text("/")]),
                )
                .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `agent.display:_cute_trunc`
fn cute_trunc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        call(
            world,
            "agent.display:_tail_trunc",
            Args::new([
                call(world, "builtins:str", Args::new([s.clone()])).await?,
                world.look_up("agent.display:_tool_preview_max_len").await?,
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_path`
fn cute_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut p = locals.take("p");
        p = call(world, "builtins:str", Args::new([p.clone()])).await?;
        let limit = world.look_up("agent.display:_tool_preview_max_len").await?;
        if !world.is_true(&limit).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([p.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(p.clone());
        }
        Ok(
            if ordered(world, &limit, &Val::Int(3), std::cmp::Ordering::is_le).await? {
                op(world, Op::Mul, &text("."), &limit).await?
            } else {
                op(
                    world,
                    Op::Add,
                    &text("..."),
                    &item(
                        world,
                        &p,
                        &slice(
                            world,
                            negative(world, &op(world, Op::Sub, &limit, &Val::Int(3)).await?)
                                .await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?
            },
        )
    })
}

/// `agent.display:_CuteRow.__new__`
fn cute_row_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let text_ = locals.take("text");
        let emoji = locals.take("emoji");
        let verb = locals.take("verb");
        let detail = locals.take("detail");
        let row = world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("agent.display:_CuteRow"), cls.clone()]),
                )
                .await?,
                "__new__",
                Args::new([cls.clone(), text_.clone()]),
            )
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world.call(&emoji, "strip", Args::default()).await?,
                verb.clone(),
                detail.clone(),
            ]),
        )
        .await?;
        world.set(&row, "emoji", part_1).await?;
        world.set(&row, "verb", part_2).await?;
        world.set(&row, "detail", part_3).await?;
        Ok(row.clone())
    })
}

/// `agent.display:_CuteRow.__reduce__`
fn cute_row_reduce(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::tuple([
            world.name("builtins:str")?,
            Val::tuple([call(world, "builtins:str", Args::new([this.clone()])).await?]),
        ]))
    })
}

/// `agent.display:_cute_row`
fn cute_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let emoji = locals.take("emoji");
        let verb = locals.take("verb");
        let detail = locals.take("detail");
        let label = call(
            world,
            "agent.display:t",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("display.cute.verb.");
                shown_1 += &shown(world, &verb, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(
            world,
            "agent.display:_CuteRow",
            Args::new([
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("┊ ");
                    shown_2 += &shown(world, &emoji, ' ', "").await?;
                    shown_2.push_str(" ");
                    shown_2 += &shown(world, &label, ' ', "9").await?;
                    shown_2.push_str(" ");
                    shown_2 += &shown(world, &detail, ' ', "").await?;
                    Val::from(shown_2)
                },
                emoji.clone(),
                label.clone(),
                detail.clone(),
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_fallback_row`
fn cute_fallback_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let detail = call(
            world,
            "agent.display:_cute_trunc",
            Args::new([{
                let first_1 = call(
                    world,
                    "agent.display:build_tool_preview",
                    Args::new([tool_name.clone(), args_.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let emoji = call(
            world,
            "agent.display:get_tool_emoji",
            Args::new([tool_name.clone()]),
        )
        .await?;
        call(
            world,
            "agent.display:_CuteRow",
            Args::new([
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("┊ ");
                    shown_2 += &shown(world, &emoji, ' ', "").await?;
                    shown_2.push_str(" ");
                    shown_2 += &shown(
                        world,
                        &item(
                            world,
                            &tool_name,
                            &slice(world, Val::None, Val::Int(9), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "9",
                    )
                    .await?;
                    shown_2.push_str(" ");
                    shown_2 += &shown(world, &detail, ' ', "").await?;
                    Val::from(shown_2)
                },
                emoji.clone(),
                tool_name.clone(),
                detail.clone(),
            ]),
        )
        .await
    })
}

/// `agent.display:get_tool_row_parts`
fn get_tool_row_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let mut args_ = locals.take("args");
        let result = locals.take("result");
        let is_error = locals.take("is_error");
        let mut done_1 = block(async {
            args_ = {
                let first_3 = call(
                    world,
                    "agent.display:redact_tool_args_for_display",
                    Args::new([tool_name.clone(), args_.clone()]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    {
                        let first_2 = args_.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    }
                }
            };
            let [part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "agent.display:_detect_tool_failure",
                    Args::new([tool_name.clone(), result.clone()]),
                )
                .await?,
            )
            .await?;
            let is_failure = part_4;
            let suffix = part_5;
            let call_failure = if world.is_true(&is_failure).await? {
                suffix.clone()
            } else {
                if world.is_true(&is_error).await? {
                    text("")
                } else {
                    Val::None
                }
            };
            let labels = call(
                world,
                "agent.display:bridge_tool_labels",
                Args::new([tool_name.clone(), args_.clone()]),
            )
            .await?;
            if world.is_true(&labels).await? {
                let suffixes = call(
                    world,
                    "agent.display:_bridge_row_suffixes",
                    Args::new([
                        call(world, "builtins:len", Args::new([labels.clone()])).await?,
                        result.clone(),
                        if world.is_true(&is_failure).await? {
                            suffix.clone()
                        } else {
                            text("")
                        },
                    ]),
                )
                .await?;
                let marks = list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &suffixes).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let s = thing_8;
                        all_6.push({
                            let first_9 = s.clone();
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                Val::None
                            }
                        });
                    }
                    all_6
                });
                if !call_failure.is_none()
                    && !(world
                        .is_true(&call(world, "builtins:any", Args::new([suffixes.clone()])).await?)
                        .await?)
                {
                    let new_10 = call_failure.clone();
                    put_item(world, &marks, &Val::Int(-1), new_10).await?;
                }
                return Ok(Flow::Return(list({
                    let mut all_11 = Vec::new();
                    let mut each_12 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:zip",
                            Args::new([labels.clone(), marks.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let [part_14, part_15] = unpack(world, &thing_13).await?;
                        let lb = part_14;
                        let mark = part_15;
                        all_11.push(Val::tuple([
                            world.get(&lb, "emoji").await?,
                            call(
                                world,
                                "agent.display:_cute_trunc",
                                Args::new([world.get(&lb, "text").await?]),
                            )
                            .await?,
                            if world.is_true(&world.get(&lb, "preview").await?).await? {
                                call(
                                    world,
                                    "agent.display:_cute_trunc",
                                    Args::new([world.get(&lb, "preview").await?]),
                                )
                                .await?
                            } else {
                                text("")
                            },
                            mark.clone(),
                        ]));
                    }
                    all_11
                })));
            }
            let render = world
                .call(
                    &world.look_up("agent.display:_CUTE_LINES").await?,
                    "get",
                    Args::new([tool_name.clone()]),
                )
                .await?;
            let mut row = if world.is_true(&render).await? {
                world
                    .call(
                        &render,
                        "__call__",
                        Args::new([args_.clone(), result.clone()]),
                    )
                    .await?
            } else {
                Val::None
            };
            row = if world
                .is_instance(&row, &world.look_up("agent.display:_CuteRow").await?)
                .await?
            {
                row.clone()
            } else {
                call(
                    world,
                    "agent.display:_cute_fallback_row",
                    Args::new([tool_name.clone(), args_.clone()]),
                )
                .await?
            };
            return Ok(Flow::Return(list(vec![Val::tuple([
                world.get(&row, "emoji").await?,
                world.get(&row, "verb").await?,
                world.get(&row, "detail").await?,
                call_failure.clone(),
            ])])));
        })
        .await;
        if let Err(error_16) = &done_1 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.display:logger").await?,
                            "debug",
                            Args::new([text("Tool row parts failed for %s"), tool_name.clone()])
                                .with("exc_info", error_16.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(list(vec![Val::tuple([
                        text("⚡"),
                        call(world, "builtins:str", Args::new([tool_name.clone()])).await?,
                        text(""),
                        Val::None,
                    ])])));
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

/// `agent.display:_cute_web_extract`
fn cute_web_extract(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let urls = world
            .call(&a, "get", Args::new([text("urls"), list(vec![])]))
            .await?;
        let url = if world.is_true(&urls).await? {
            call(
                world,
                "agent.display:_display_url",
                Args::new([
                    if world
                        .is_instance(&urls, &world.name("builtins:list")?)
                        .await?
                    {
                        item(world, &urls, &Val::Int(0)).await?
                    } else {
                        urls.clone()
                    },
                ]),
            )
            .await?
        } else {
            text("")
        };
        if !world.is_true(&url).await? {
            return call(
                world,
                "agent.display:_cute_row",
                Args::new([
                    text("📄"),
                    text("fetch"),
                    call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.cute.fetch_pages")]),
                    )
                    .await?,
                ]),
            )
            .await;
        }
        let extra = if world
            .is_instance(&urls, &world.name("builtins:list")?)
            .await?
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([urls.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" +");
                shown_1 += &shown(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([urls.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        call(
            world,
            "agent.display:_cute_row",
            Args::new([text("📄"), text("fetch"), {
                let mut shown_2 = String::new();
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "agent.display:_cute_trunc",
                        Args::new([
                            call(world, "agent.display:_domain", Args::new([url.clone()])).await?,
                        ]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(world, &extra, ' ', "").await?;
                Val::from(shown_2)
            }]),
        )
        .await
    })
}

/// `agent.display:_cute_todo_list`
fn cute_todo_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let result = locals.take("result");
        let todos_arg = world.call(&a, "get", Args::new([text("todos")])).await?;
        let value_1 = Val::Int(0);
        let mut total = value_1.clone();
        let mut done = value_1.clone();
        let mut done_2 = block(async {
            let summary = if world.is_true(&result).await? {
                world
                    .call(
                        &{
                            let first_3 = call(
                                world,
                                "agent.display:safe_json_loads",
                                Args::new([result.clone()]),
                            )
                            .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("summary"), NewDict::default().done()]),
                    )
                    .await?
            } else {
                NewDict::default().done()
            };
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&summary, "get", Args::new([text("total"), Val::Int(0)]))
                        .await?,
                    world
                        .call(&summary, "get", Args::new([text("completed"), Val::Int(0)]))
                        .await?,
                ]),
            )
            .await?;
            total = part_4;
            done = part_5;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_2 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let progress = call(
            world,
            "agent.display:t",
            Args::new([text("display.cute.todo_progress")])
                .with("done", done.clone())
                .with("total", total.clone()),
        )
        .await?;
        let mut detail = Val::None;
        if todos_arg.is_none() {
            detail = if ordered(world, &total, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                progress.clone()
            } else {
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.cute.todo_reading")]),
                )
                .await?
            };
        } else if world
            .is_true(
                &world
                    .call(&a, "get", Args::new([text("merge"), Val::Bool(false)]))
                    .await?,
            )
            .await?
        {
            detail = if (ordered(world, &total, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (ordered(world, &done, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.cute.todo_update_progress")])
                        .with("done", done.clone())
                        .with("total", total.clone()),
                )
                .await?
            } else {
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.cute.todo_update_count")]).with(
                        "count",
                        call(world, "builtins:len", Args::new([todos_arg.clone()])).await?,
                    ),
                )
                .await?
            };
        } else {
            detail = if (ordered(world, &total, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (ordered(world, &done, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                progress.clone()
            } else {
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.cute.todo_count")]).with(
                        "count",
                        call(world, "builtins:len", Args::new([todos_arg.clone()])).await?,
                    ),
                )
                .await?
            };
        }
        call(
            world,
            "agent.display:_cute_row",
            Args::new([text("📋"), text("plan"), detail.clone()]),
        )
        .await
    })
}

/// `agent.display:_cute_memory`
fn cute_memory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.display:_memory_first_op",
                Args::new([a.clone()]),
            )
            .await?,
        )
        .await?;
        let op_ = part_1;
        let more = part_2;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&op_, "get", Args::new([text("action"), text("?")]))
                    .await?,
                world
                    .call(&a, "get", Args::new([text("target"), text("")]))
                    .await?,
            ]),
        )
        .await?;
        let action = part_3;
        let target = part_4;
        if equal(world, &action, &text("add")).await? {
            let content = {
                let first_6 = world
                    .call(&op_, "get", Args::new([text("content")]))
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    {
                        let first_5 = world
                            .call(&op_, "get", Args::new([text("new_text")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    }
                }
            };
            return call(
                world,
                "agent.display:_cute_row",
                Args::new([text("🧠"), text("memory"), {
                    let mut shown_7 = String::new();
                    shown_7.push_str("+");
                    shown_7 += &shown(world, &target, ' ', "").await?;
                    shown_7.push_str(": \"");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "agent.display:_cute_trunc",
                            Args::new([content.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str("\"");
                    shown_7 += &shown(world, &more, ' ', "").await?;
                    Val::from(shown_7)
                }]),
            )
            .await;
        }
        if contains(
            world,
            &Val::tuple([text("replace"), text("patch"), text("remove")]),
            &action,
        )
        .await?
        {
            let old = {
                let first_8 = world
                    .call(&op_, "get", Args::new([text("old_text")]))
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.preview.missing_old_text")]),
                    )
                    .await?
                }
            };
            return call(
                world,
                "agent.display:_cute_row",
                Args::new([text("🧠"), text("memory"), {
                    let mut shown_9 = String::new();
                    shown_9 += &shown(
                        world,
                        &if equal(world, &action, &text("remove")).await? {
                            text("-")
                        } else {
                            text("~")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9 += &shown(world, &target, ' ', "").await?;
                    shown_9.push_str(": \"");
                    shown_9 += &shown(
                        world,
                        &call(world, "agent.display:_cute_trunc", Args::new([old.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str("\"");
                    shown_9 += &shown(world, &more, ' ', "").await?;
                    Val::from(shown_9)
                }]),
            )
            .await;
        }
        call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🧠"),
                text("memory"),
                call(world, "builtins:str", Args::new([action.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_skill_view`
fn cute_skill_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&a, "get", Args::new([text("name"), text("")]))
                    .await?,
                world
                    .call(&a, "get", Args::new([text("file_path")]))
                    .await?,
            ]),
        )
        .await?;
        let mut label = part_1;
        let file_path = part_2;
        label = if world.is_true(&file_path).await? {
            if world.is_true(&label).await? {
                {
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &label, ' ', "").await?;
                    shown_3.push_str(" → ");
                    shown_3 += &shown(world, &file_path, ' ', "").await?;
                    Val::from(shown_3)
                }
            } else {
                call(world, "builtins:str", Args::new([file_path.clone()])).await?
            }
        } else {
            label.clone()
        };
        call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("📚"),
                text("skill"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([label.clone()]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_cronjob`
fn cute_cronjob(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let action = world
            .call(&a, "get", Args::new([text("action"), text("?")]))
            .await?;
        if equal(world, &action, &text("create")).await? {
            let skills = {
                let first_1 = world.call(&a, "get", Args::new([text("skills")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    if world
                        .is_true(&world.call(&a, "get", Args::new([text("skill")])).await?)
                        .await?
                    {
                        list(vec![
                            world.call(&a, "get", Args::new([text("skill")])).await?,
                        ])
                    } else {
                        list(vec![])
                    }
                }
            };
            let label = {
                let first_3 = world.call(&a, "get", Args::new([text("name")])).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    {
                        let first_2 = if world.is_true(&skills).await? {
                            item(world, &skills, &Val::Int(0)).await?
                        } else {
                            Val::None
                        };
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world
                                .call(
                                    &a,
                                    "get",
                                    Args::new([
                                        text("prompt"),
                                        call(
                                            world,
                                            "agent.display:t",
                                            Args::new([text("display.cute.cron_task_fallback")]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?
                        }
                    }
                }
            };
            return call(
                world,
                "agent.display:_cute_row",
                Args::new([
                    text("⏰"),
                    text("cron"),
                    call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.cute.cron_create")]).with(
                            "label",
                            call(
                                world,
                                "agent.display:_cute_trunc",
                                Args::new([label.clone()]),
                            )
                            .await?,
                        ),
                    )
                    .await?,
                ]),
            )
            .await;
        }
        if equal(world, &action, &text("list")).await? {
            return call(
                world,
                "agent.display:_cute_row",
                Args::new([
                    text("⏰"),
                    text("cron"),
                    call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.cute.cron_listing")]),
                    )
                    .await?,
                ]),
            )
            .await;
        }
        call(
            world,
            "agent.display:_cute_row",
            Args::new([text("⏰"), text("cron"), {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &action, ' ', "").await?;
                shown_4.push_str(" ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(&a, "get", Args::new([text("job_id"), text("")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            }]),
        )
        .await
    })
}

/// `agent.display:_cute_execute_code`
fn cute_execute_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let code_ = world
            .call(
                &world
                    .call(&a, "get", Args::new([text("code"), text("")]))
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🐍"),
                text("exec"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([if world.is_true(&code_).await? {
                        item(
                            world,
                            &world
                                .call(
                                    &code_,
                                    "split",
                                    Args::new([call(
                                        world,
                                        "builtins:chr",
                                        Args::new([Val::Int(10)]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?
                    } else {
                        text("")
                    }]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_browser_exec`
fn cute_browser_exec(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let label = call(
            world,
            "agent.display:_browser_exec_step_label",
            Args::new([a.clone()]),
        )
        .await?;
        call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🌐"),
                text("browser"),
                if label.is_none() {
                    call(
                        world,
                        "agent.display:_cute_trunc",
                        Args::new([call(
                            world,
                            "agent.display:_oneline",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = world
                                        .call(&a, "get", Args::new([text("code"), text("")]))
                                        .await?;
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?]),
                        )
                        .await?]),
                    )
                    .await?
                } else {
                    label.clone()
                },
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_delegate`
fn cute_delegate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let action_preview = call(
            world,
            "agent.display:_delegate_action_preview",
            Args::new([a.clone()]),
        )
        .await?;
        let tasks = world.call(&a, "get", Args::new([text("tasks")])).await?;
        if !action_preview.is_none() {
            return call(
                world,
                "agent.display:_cute_row",
                Args::new([
                    text("🔀"),
                    text("delegate"),
                    call(
                        world,
                        "agent.display:_cute_trunc",
                        Args::new([action_preview.clone()]),
                    )
                    .await?,
                ]),
            )
            .await;
        }
        if world.is_true(&tasks).await?
            && world
                .is_instance(&tasks, &world.name("builtins:list")?)
                .await?
        {
            let goals = call(
                world,
                "agent.display:_delegate_task_goals",
                Args::new([tasks.clone()]).with("per_goal_len", Val::Int(30)),
            )
            .await?;
            let joined = call(
                world,
                "agent.display:_cute_trunc",
                Args::new([if world.is_true(&goals).await? {
                    world
                        .call(&text(" | "), "join", Args::new([goals.clone()]))
                        .await?
                } else {
                    call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.cute.delegate_parallel")]),
                    )
                    .await?
                }]),
            )
            .await?;
            return call(
                world,
                "agent.display:_cute_row",
                Args::new([text("🔀"), text("delegate"), {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &{
                            let first_2 =
                                call(world, "builtins:len", Args::new([goals.clone()])).await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                call(world, "builtins:len", Args::new([tasks.clone()])).await?
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("x: ");
                    shown_1 += &shown(world, &joined, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await;
        }
        call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🔀"),
                text("delegate"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([world
                        .call(&a, "get", Args::new([text("goal"), text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_process_manage`
fn cute_process_manage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&a, "get", Args::new([text("action"), text("?")]))
                    .await?,
                item(
                    world,
                    &world
                        .call(&a, "get", Args::new([text("session_id"), text("")]))
                        .await?,
                    &slice(world, Val::None, Val::Int(12), Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let action = part_1;
        let sid = part_2;
        call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("⚙️ "),
                text("proc"),
                if equal(world, &action, &text("list")).await? {
                    call(
                        world,
                        "agent.display:t",
                        Args::new([text("display.cute.process_list")]),
                    )
                    .await?
                } else {
                    {
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &action, ' ', "").await?;
                        shown_3.push_str(" ");
                        shown_3 += &shown(world, &sid, ' ', "").await?;
                        Val::from(shown_3)
                    }
                },
            ]),
        )
        .await
    })
}

/// `agent.display:_cute_scroll`
fn cute_scroll(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let direction = world
            .call(&a, "get", Args::new([text("direction"), text("down")]))
            .await?;
        let label = if contains(
            world,
            &world.look_up("agent.display:_SCROLL_ARROWS").await?,
            &direction,
        )
        .await?
        {
            call(
                world,
                "agent.display:t",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("display.cute.scroll.");
                    shown_1 += &shown(world, &direction, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?
        } else {
            call(world, "builtins:str", Args::new([direction.clone()])).await?
        };
        call(
            world,
            "agent.display:_cute_row",
            Args::new([
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &world
                            .call(
                                &world.look_up("agent.display:_SCROLL_ARROWS").await?,
                                "get",
                                Args::new([direction.clone(), text("↓")]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str(" ");
                    Val::from(shown_2)
                },
                text("scroll"),
                label.clone(),
            ]),
        )
        .await
    })
}

/// `agent.display:<lambda>:1293`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🔍"),
                text("search"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([world
                        .call(&a, "get", Args::new([text("query"), text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1295`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("💻"),
                text("terminal"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "agent.display:build_tool_preview",
                            Args::new([text("terminal"), a.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world
                                .call(&a, "get", Args::new([text("command"), text("")]))
                                .await?
                        }
                    }]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1297`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("📖"),
                text("read"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "agent.display:build_tool_preview",
                            Args::new([text("read_file"), a.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world
                                .call(&a, "get", Args::new([text("path"), text("")]))
                                .await?
                        }
                    }]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1298`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("✍️ "),
                text("write"),
                call(
                    world,
                    "agent.display:_cute_path",
                    Args::new([world
                        .call(&a, "get", Args::new([text("path"), text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1299`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🔧"),
                text("patch"),
                call(
                    world,
                    "agent.display:_cute_path",
                    Args::new([world
                        .call(&a, "get", Args::new([text("path"), text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1300`
fn lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🔎"),
                if equal(
                    world,
                    &world
                        .call(&a, "get", Args::new([text("target"), text("content")]))
                        .await?,
                    &text("files"),
                )
                .await?
                {
                    text("find")
                } else {
                    text("grep")
                },
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([world
                        .call(&a, "get", Args::new([text("pattern"), text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1301`
fn lambda_8(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🌐"),
                text("navigate"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([call(
                        world,
                        "agent.display:_domain",
                        Args::new([world
                            .call(&a, "get", Args::new([text("url"), text("")]))
                            .await?]),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1302`
fn lambda_9(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("📸"),
                text("snapshot"),
                call(
                    world,
                    "agent.display:t",
                    Args::new([
                        if world
                            .is_true(&world.call(&a, "get", Args::new([text("full")])).await?)
                            .await?
                        {
                            text("display.cute.snapshot_full")
                        } else {
                            text("display.cute.snapshot_compact")
                        },
                    ]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1303`
fn lambda_10(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("👆"),
                text("click"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&a, "get", Args::new([text("ref"), text("?")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1304`
fn lambda_11(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([text("⌨️ "), text("type"), {
                let mut shown_1 = String::new();
                shown_1.push_str("\"");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "agent.display:_cute_trunc",
                        Args::new([world
                            .call(&a, "get", Args::new([text("text"), text("")]))
                            .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\"");
                Val::from(shown_1)
            }]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1306`
fn lambda_12(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([text("◀️ "), text("back")]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1307`
fn lambda_13(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("⌨️ "),
                text("press"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&a, "get", Args::new([text("key"), text("?")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1308`
fn lambda_14(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🖼️ "),
                text("images"),
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.cute.images_extracting")]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1309`
fn lambda_15(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("👁️ "),
                text("vision"),
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.cute.vision_analyzing_page")]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1311`
fn lambda_16(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([text("🔍"), text("recall"), {
                let mut shown_1 = String::new();
                shown_1.push_str("\"");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "agent.display:_cute_trunc",
                        Args::new([world
                            .call(&a, "get", Args::new([text("query"), text("")]))
                            .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\"");
                Val::from(shown_1)
            }]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1313`
fn lambda_17(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("📚"),
                text("skills"),
                call(
                    world,
                    "agent.display:t",
                    Args::new([text("display.cute.skills_list")]).with("category", {
                        let first_1 = world.call(&a, "get", Args::new([text("category")])).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            call(
                                world,
                                "agent.display:t",
                                Args::new([text("display.cute.skills_all")]),
                            )
                            .await?
                        }
                    }),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1315`
fn lambda_18(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("🎨"),
                text("create"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([world
                        .call(&a, "get", Args::new([text("prompt"), text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1316`
fn lambda_19(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(
            if world
                .is_instance(
                    &world
                        .call(&a, "get", Args::new([text("find_voices")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                call(
                    world,
                    "agent.display:_cute_row",
                    Args::new([
                        text("🗣️ "),
                        text("voices"),
                        call(
                            world,
                            "agent.display:_cute_trunc",
                            Args::new([{
                                let first_1 = world
                                    .call(
                                        &{
                                            let first_2 = world
                                                .call(&a, "get", Args::new([text("find_voices")]))
                                                .await?;
                                            if world.is_true(&first_2).await? {
                                                first_2
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        "get",
                                        Args::new([text("query")]),
                                    )
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("browse")
                                }
                            }]),
                        )
                        .await?,
                    ]),
                )
                .await?
            } else {
                call(
                    world,
                    "agent.display:_cute_row",
                    Args::new([
                        text("🔊"),
                        text("speak"),
                        call(
                            world,
                            "agent.display:_cute_trunc",
                            Args::new([world
                                .call(&a, "get", Args::new([text("text"), text("")]))
                                .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?
            },
        )
    })
}

/// `agent.display:<lambda>:1320`
fn lambda_20(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([
                text("👁️ "),
                text("vision"),
                call(
                    world,
                    "agent.display:_cute_trunc",
                    Args::new([world
                        .call(&a, "get", Args::new([text("question"), text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `agent.display:<lambda>:1321`
fn lambda_21(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        Ok(call(
            world,
            "agent.display:_cute_row",
            Args::new([text("📨"), text("send"), {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .call(&a, "get", Args::new([text("target"), text("?")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(": \"");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "agent.display:_cute_trunc",
                        Args::new([world
                            .call(&a, "get", Args::new([text("message"), text("")]))
                            .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\"");
                Val::from(shown_1)
            }]),
        )
        .await?)
    })
}

/// `agent.display:_cute_bridge_rows`
fn cute_bridge_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let labels = call(
            world,
            "agent.display:bridge_tool_labels",
            Args::new([tool_name.clone(), args_.clone()]),
        )
        .await?;
        if !world.is_true(&labels).await? {
            return Ok(Val::None);
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &labels).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let label = thing_3;
                all_1.push({
                    let mut shown_4 = String::new();
                    shown_4.push_str("┊ ");
                    shown_4 += &shown(world, &world.get(&label, "emoji").await?, ' ', "").await?;
                    shown_4.push_str(" ");
                    shown_4 += &shown(
                        world,
                        &call(
                            world,
                            "agent.display:_cute_trunc",
                            Args::new([world.get(&label, "text").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4 += &shown(
                        world,
                        &if world.is_true(&world.get(&label, "preview").await?).await? {
                            {
                                let mut shown_5 = String::new();
                                shown_5.push_str("  ");
                                shown_5 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "agent.display:_cute_trunc",
                                        Args::new([world.get(&label, "preview").await?]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_5)
                            }
                        } else {
                            text("")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_4)
                });
            }
            all_1
        }))
    })
}

/// `agent.display:_entry_failure_suffix`
fn entry_failure_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        if !(world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(text(""));
        }
        let error = world
            .call(&entry, "get", Args::new([text("error")]))
            .await?;
        if world
            .is_instance(&error, &world.name("builtins:dict")?)
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str(" [");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "agent.display:_trim_error",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = world
                                    .call(&error, "get", Args::new([text("message")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    {
                                        let first_2 = world
                                            .call(&error, "get", Args::new([text("code")]))
                                            .await?;
                                        if world.is_true(&first_2).await? {
                                            first_2
                                        } else {
                                            call(
                                                world,
                                                "agent.display:t",
                                                Args::new([text("display.failure.generic_word")]),
                                            )
                                            .await?
                                        }
                                    }
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("]");
                Val::from(shown_1)
            });
        }
        if !(world.is_true(&error).await?
            || matches!(
                world
                    .call(&entry, "get", Args::new([text("success")]))
                    .await?,
                Val::Bool(false)
            ))
        {
            return Ok(text(""));
        }
        item(
            world,
            &call(
                world,
                "agent.display:_detect_tool_failure",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 =
                                world.call(&entry, "get", Args::new([text("name")])).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    entry.clone(),
                ]),
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `agent.display:_bridge_row_suffixes`
fn bridge_row_suffixes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let result = locals.take("result");
        let call_suffix = locals.take("call_suffix");
        let suffixes = op(world, Op::Mul, &list(vec![text("")]), &rows).await?;
        let data = if world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?
        {
            result.clone()
        } else {
            call(
                world,
                "agent.display:safe_json_loads",
                Args::new([result.clone()]),
            )
            .await?
        };
        let entries = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&data, "get", Args::new([text("results")]))
                .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&entries, &world.name("builtins:list")?)
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([item(
                        world,
                        &entries,
                        &slice(world, Val::None, rows.clone(), Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let position = part_3;
                let entry = part_4;
                let suffix = call(
                    world,
                    "agent.display:_entry_failure_suffix",
                    Args::new([entry.clone()]),
                )
                .await?;
                if !world.is_true(&suffix).await? {
                    continue;
                }
                let index = world
                    .call(&entry, "get", Args::new([text("index")]))
                    .await?;
                let new_5 = suffix.clone();
                put_item(
                    world,
                    &suffixes,
                    &if world
                        .is_instance(&index, &world.name("builtins:int")?)
                        .await?
                        && ('compare: {
                            let side_8 = Val::Int(0);
                            let side_6 = index.clone();
                            if !(ordered(world, &side_8, &side_6, std::cmp::Ordering::is_le)
                                .await?)
                            {
                                break 'compare false;
                            }
                            let side_7 = rows.clone();
                            if !(ordered(world, &side_6, &side_7, std::cmp::Ordering::is_lt)
                                .await?)
                            {
                                break 'compare false;
                            }
                            true
                        })
                    {
                        index.clone()
                    } else {
                        position.clone()
                    },
                    new_5,
                )
                .await?;
            }
        }
        if world.is_true(&call_suffix).await?
            && !(world
                .is_true(&call(world, "builtins:any", Args::new([suffixes.clone()])).await?)
                .await?)
        {
            let match_ = world
                .call(
                    &world.look_up("agent.display:_BRIDGE_CALL_INDEX_RE").await?,
                    "search",
                    Args::new([call_suffix.clone()]),
                )
                .await?;
            let named = if world.is_true(&match_).await? {
                call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(&match_, "group", Args::new([Val::Int(1)]))
                        .await?]),
                )
                .await?
            } else {
                op(world, Op::Sub, &rows, &Val::Int(1)).await?
            };
            let new_9 = call_suffix.clone();
            put_item(
                world,
                &suffixes,
                &if 'compare: {
                    let side_12 = Val::Int(0);
                    let side_10 = named.clone();
                    if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_11 = rows.clone();
                    if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                } {
                    named.clone()
                } else {
                    op(world, Op::Sub, &rows, &Val::Int(1)).await?
                },
                new_9,
            )
            .await?;
        }
        Ok(suffixes.clone())
    })
}

/// `agent.display:_get_cute_tool_message`
fn get_cute_tool_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let mut args_ = locals.take("args");
        let duration = locals.take("duration");
        let result = locals.take("result");
        args_ = {
            let first_1 = call(
                world,
                "agent.display:redact_tool_args_for_display",
                Args::new([tool_name.clone(), args_.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                args_.clone()
            }
        };
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "agent.display:_detect_tool_failure",
                Args::new([tool_name.clone(), result.clone()]),
            )
            .await?,
        )
        .await?;
        let is_failure = part_2;
        let failure_suffix = part_3;
        let render = world
            .call(
                &world.look_up("agent.display:_CUTE_LINES").await?,
                "get",
                Args::new([tool_name.clone()]),
            )
            .await?;
        let mut rows = call(
            world,
            "agent.display:_cute_bridge_rows",
            Args::new([tool_name.clone(), args_.clone()]),
        )
        .await?;
        let mut suffixes = Val::None;
        if rows.is_none() {
            let body = if world.is_true(&render).await? {
                world
                    .call(
                        &render,
                        "__call__",
                        Args::new([args_.clone(), result.clone()]),
                    )
                    .await?
            } else {
                call(
                    world,
                    "agent.display:_cute_fallback_row",
                    Args::new([tool_name.clone(), args_.clone()]),
                )
                .await?
            };
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    list(vec![body.clone()]),
                    list(vec![if world.is_true(&is_failure).await? {
                        failure_suffix.clone()
                    } else {
                        text("")
                    }]),
                ]),
            )
            .await?;
            rows = part_4;
            suffixes = part_5;
        } else {
            suffixes = call(
                world,
                "agent.display:_bridge_row_suffixes",
                Args::new([
                    call(world, "builtins:len", Args::new([rows.clone()])).await?,
                    result.clone(),
                    if world.is_true(&is_failure).await? {
                        failure_suffix.clone()
                    } else {
                        text("")
                    },
                ]),
            )
            .await?;
        }
        rows = list({
            let mut all_6 = Vec::new();
            all_6.extend(
                world
                    .items(
                        &item(
                            world,
                            &rows,
                            &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?,
            );
            all_6.push({
                let mut shown_7 = String::new();
                shown_7 +=
                    &shown(world, &item(world, &rows, &Val::Int(-1)).await?, ' ', "").await?;
                shown_7.push_str("  ");
                shown_7 += &shown(world, &duration, ' ', ".1f").await?;
                shown_7.push_str("s");
                Val::from(shown_7)
            });
            all_6
        });
        let prefix = call(world, "agent.display:get_skin_tool_prefix", Args::default()).await?;
        world
            .call(
                &text("\n  "),
                "join",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:zip",
                            Args::new([rows.clone(), suffixes.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let [part_11, part_12] = unpack(world, &thing_10).await?;
                        let row = part_11;
                        let suffix = part_12;
                        all_8.push(
                            world
                                .call(
                                    &{
                                        let mut shown_13 = String::new();
                                        shown_13 += &shown(world, &row, ' ', "").await?;
                                        shown_13 += &shown(world, &suffix, ' ', "").await?;
                                        Val::from(shown_13)
                                    },
                                    "replace",
                                    Args::new([text("┊"), prefix.clone(), Val::Int(1)]),
                                )
                                .await?,
                        );
                    }
                    all_8
                })]),
            )
            .await
    })
}

/// `agent.display:get_cute_tool_message`
fn get_cute_tool_message_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let duration = locals.take("duration");
        let result = locals.take("result");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.display:_get_cute_tool_message",
                    Args::new([tool_name.clone(), args_.clone(), duration.clone()])
                        .with("result", result.clone()),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.display:logger").await?,
                            "debug",
                            Args::new([
                                text("Tool completion label failed for %s: %s"),
                                tool_name.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    let safe_name = if world
                        .is_instance(&tool_name, &world.name("builtins:str")?)
                        .await?
                        && world.is_true(&tool_name).await?
                    {
                        item(
                            world,
                            &tool_name,
                            &slice(world, Val::None, Val::Int(9), Val::None).await?,
                        )
                        .await?
                    } else {
                        call(
                            world,
                            "agent.display:t",
                            Args::new([text("display.cute.fallback_tool_name")]),
                        )
                        .await?
                    };
                    let safe_duration = if world
                        .is_instance(
                            &duration,
                            &Val::tuple([
                                world.name("builtins:int")?,
                                world.name("builtins:float")?,
                            ]),
                        )
                        .await?
                    {
                        {
                            let mut shown_3 = String::new();
                            shown_3 += &shown(world, &duration, ' ', ".1f").await?;
                            shown_3.push_str("s");
                            Val::from(shown_3)
                        }
                    } else {
                        call(
                            world,
                            "agent.display:t",
                            Args::new([text("display.cute.fallback_done")]),
                        )
                        .await?
                    };
                    return Ok(Flow::Return(
                        call(
                            world,
                            "agent.display:t",
                            Args::new([text("display.cute.completed")])
                                .with("tool", {
                                    let mut shown_4 = String::new();
                                    shown_4 += &shown(world, &safe_name, ' ', "9").await?;
                                    Val::from(shown_4)
                                })
                                .with("duration", safe_duration.clone()),
                        )
                        .await?,
                    ));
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
    code!("agent.display:_display_url", display_url),
    code!("agent.display:_http_url", http_url),
    code!("agent.display:_hex_rgb", hex_rgb),
    code!("agent.display:_fg", fg),
    code!("agent.display:_tinted_bg", tinted_bg),
    code!("agent.display:_diff_ansi", diff_ansi),
    code!("agent.display:get_skin_tool_prefix", get_skin_tool_prefix),
    code!("agent.display:_oneline", oneline),
    code!("agent.display:_tail_trunc", tail_trunc),
    code!("agent.display:_clip", clip),
    code!("agent.display:_shell_basename", shell_basename),
    code!("agent.display:_scan_quoted", scan_quoted),
    code!("agent.display:_split_shell_words", split_shell_words),
    code!(
        "agent.display:_strip_shell_pipe_tail",
        strip_shell_pipe_tail
    ),
    code!("agent.display:_split_shell_compound", split_shell_compound),
    code!("agent.display:_shell_head_word", shell_head_word),
    code!("agent.display:_clean_shell_segment", clean_shell_segment),
    code!(
        "agent.display:_is_shell_boundary_echo",
        is_shell_boundary_echo
    ),
    code!(
        "agent.display:summarize_shell_command",
        summarize_shell_command
    ),
    code!("agent.display:_read_file_line_label", read_file_line_label),
    code!(
        "agent.display:redact_tool_args_for_display",
        redact_tool_args_for_display
    ),
    code!("agent.display:_delegate_task_goals", delegate_task_goals),
    code!(
        "agent.display:_browser_exec_step_label",
        browser_exec_step_label
    ),
    code!(
        "agent.display:_delegate_action_preview",
        delegate_action_preview
    ),
    code!("agent.display:_preview_browser_exec", preview_browser_exec),
    code!(
        "agent.display:_preview_delegate_task",
        preview_delegate_task
    ),
    code!(
        "agent.display:_preview_process_manage",
        preview_process_manage
    ),
    code!("agent.display:_preview_todo_list", preview_todo_list),
    code!("agent.display:_preview_shell", preview_shell),
    code!("agent.display:_preview_read_file", preview_read_file),
    code!("agent.display:_memory_first_op", memory_first_op),
    code!("agent.display:_preview_memory", preview_memory),
    code!("agent.display:_preview_send_message", preview_send_message),
    code!("agent.display:_preview_skill_view", preview_skill_view),
    code!("agent.display:_preview_clarify", preview_clarify),
    code!("agent.display:_preview_bridge_call", preview_bridge_call),
    code!("agent.display:<lambda>:487", lambda),
    code!("agent.display:_primary_arg_preview", primary_arg_preview),
    code!("agent.display:_tool_verb", tool_verb),
    code!(
        "agent.display:bridge_generating_phrase",
        bridge_generating_phrase
    ),
    code!("agent.display:bridge_tool_labels", bridge_tool_labels),
    code!("agent.display:tool_row_emoji", tool_row_emoji),
    code!("agent.display:build_tool_label", build_tool_label),
    code!("agent.display:_display_diff_path", display_diff_path),
    code!(
        "agent.display:_resolve_skill_manage_paths",
        resolve_skill_manage_paths
    ),
    code!("agent.display:_cached_env_is_local", cached_env_is_local),
    code!(
        "agent.display:_resolve_local_edit_paths",
        resolve_local_edit_paths
    ),
    code!("agent.display:_result_succeeded", result_succeeded),
    code!("agent.display:_diff_from_snapshot", diff_from_snapshot),
    code!("agent.display:_emit_inline_diff", emit_inline_diff),
    code!(
        "agent.display:_render_inline_unified_diff",
        render_inline_unified_diff
    ),
    code!(
        "agent.display:_split_unified_diff_sections",
        split_unified_diff_sections
    ),
    code!(
        "agent.display:KawaiiSpinner._skin_spinner_list",
        kawaii_spinner_skin_spinner_list
    ),
    code!(
        "agent.display:KawaiiSpinner.<lambda>:918",
        kawaii_spinner_lambda
    ),
    code!(
        "agent.display:KawaiiSpinner.<lambda>:919",
        kawaii_spinner_lambda_2
    ),
    code!(
        "agent.display:KawaiiSpinner._catalog_thinking_verbs",
        kawaii_spinner_catalog_thinking_verbs
    ),
    code!(
        "agent.display:KawaiiSpinner.<lambda>:925",
        kawaii_spinner_lambda_3
    ),
    code!("agent.display:KawaiiSpinner.__init__", kawaii_spinner_init),
    code!("agent.display:KawaiiSpinner._write", kawaii_spinner_write),
    code!("agent.display:KawaiiSpinner._is_tty", kawaii_spinner_is_tty),
    code!(
        "agent.display:KawaiiSpinner._is_patch_stdout_proxy",
        kawaii_spinner_is_patch_stdout_proxy
    ),
    code!(
        "agent.display:KawaiiSpinner._animate",
        kawaii_spinner_animate
    ),
    code!("agent.display:KawaiiSpinner.start", kawaii_spinner_start),
    code!(
        "agent.display:KawaiiSpinner.update_text",
        kawaii_spinner_update_text
    ),
    code!(
        "agent.display:KawaiiSpinner._clear_line_blanks",
        kawaii_spinner_clear_line_blanks
    ),
    code!(
        "agent.display:KawaiiSpinner.print_above",
        kawaii_spinner_print_above
    ),
    code!("agent.display:KawaiiSpinner.stop", kawaii_spinner_stop),
    code!(
        "agent.display:KawaiiSpinner.__enter__",
        kawaii_spinner_enter
    ),
    code!("agent.display:KawaiiSpinner.__exit__", kawaii_spinner_exit),
    code!("agent.display:_trim_error", trim_error),
    code!("agent.display:_degraded_suffix", degraded_suffix),
    code!("agent.display:is_neutral_failure", is_neutral_failure),
    code!("agent.display:_domain", domain),
    code!("agent.display:_cute_trunc", cute_trunc),
    code!("agent.display:_cute_path", cute_path),
    code!("agent.display:_CuteRow.__new__", cute_row_new),
    code!("agent.display:_CuteRow.__reduce__", cute_row_reduce),
    code!("agent.display:_cute_row", cute_row),
    code!("agent.display:_cute_fallback_row", cute_fallback_row),
    code!("agent.display:get_tool_row_parts", get_tool_row_parts),
    code!("agent.display:_cute_web_extract", cute_web_extract),
    code!("agent.display:_cute_todo_list", cute_todo_list),
    code!("agent.display:_cute_memory", cute_memory),
    code!("agent.display:_cute_skill_view", cute_skill_view),
    code!("agent.display:_cute_cronjob", cute_cronjob),
    code!("agent.display:_cute_execute_code", cute_execute_code),
    code!("agent.display:_cute_browser_exec", cute_browser_exec),
    code!("agent.display:_cute_delegate", cute_delegate),
    code!("agent.display:_cute_process_manage", cute_process_manage),
    code!("agent.display:_cute_scroll", cute_scroll),
    code!("agent.display:<lambda>:1293", lambda_2),
    code!("agent.display:<lambda>:1295", lambda_3),
    code!("agent.display:<lambda>:1297", lambda_4),
    code!("agent.display:<lambda>:1298", lambda_5),
    code!("agent.display:<lambda>:1299", lambda_6),
    code!("agent.display:<lambda>:1300", lambda_7),
    code!("agent.display:<lambda>:1301", lambda_8),
    code!("agent.display:<lambda>:1302", lambda_9),
    code!("agent.display:<lambda>:1303", lambda_10),
    code!("agent.display:<lambda>:1304", lambda_11),
    code!("agent.display:<lambda>:1306", lambda_12),
    code!("agent.display:<lambda>:1307", lambda_13),
    code!("agent.display:<lambda>:1308", lambda_14),
    code!("agent.display:<lambda>:1309", lambda_15),
    code!("agent.display:<lambda>:1311", lambda_16),
    code!("agent.display:<lambda>:1313", lambda_17),
    code!("agent.display:<lambda>:1315", lambda_18),
    code!("agent.display:<lambda>:1316", lambda_19),
    code!("agent.display:<lambda>:1320", lambda_20),
    code!("agent.display:<lambda>:1321", lambda_21),
    code!("agent.display:_cute_bridge_rows", cute_bridge_rows),
    code!("agent.display:_entry_failure_suffix", entry_failure_suffix),
    code!("agent.display:_bridge_row_suffixes", bridge_row_suffixes),
    code!(
        "agent.display:_get_cute_tool_message",
        get_cute_tool_message
    ),
    code!(
        "agent.display:get_cute_tool_message",
        get_cute_tool_message_2
    ),
];
