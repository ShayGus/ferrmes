//! `hermes_cli.partial_compress` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.partial_compress:parse_partial_compress_args`
fn parse_partial_compress_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_args = locals.take("raw_args");
        let mut text_ = world
            .call(
                &{
                    let first_1 = raw_args.clone();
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
        if !world.is_true(&text_).await? {
            return Ok(Val::tuple([
                Val::Bool(false),
                world
                    .look_up("hermes_cli.partial_compress:DEFAULT_KEEP_LAST")
                    .await?,
                Val::None,
            ]));
        }
        let mut lowered = world.call(&text_, "lower", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(&lowered, "startswith", Args::new([text("up to here")]))
                    .await?,
            )
            .await?
        {
            lowered = item(
                world,
                &lowered,
                &slice(
                    world,
                    call(world, "builtins:len", Args::new([text("up to ")])).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            text_ = item(
                world,
                &text_,
                &slice(
                    world,
                    call(world, "builtins:len", Args::new([text("up to ")])).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
        }
        let tokens = world.call(&lowered, "split", Args::default()).await?;
        let head = if world.is_true(&tokens).await? {
            item(world, &tokens, &Val::Int(0)).await?
        } else {
            text("")
        };
        if equal(world, &head, &text("here")).await? {
            let keep = if ordered(
                world,
                &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.partial_compress:_coerce_keep",
                    Args::new([item(world, &tokens, &Val::Int(1)).await?]),
                )
                .await?
            } else {
                world
                    .look_up("hermes_cli.partial_compress:DEFAULT_KEEP_LAST")
                    .await?
            };
            return Ok(Val::tuple([Val::Bool(true), keep.clone(), Val::None]));
        }
        if (contains(world, &Val::tuple([text("--keep"), text("-k")]), &head).await?)
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(Val::tuple([
                Val::Bool(true),
                call(
                    world,
                    "hermes_cli.partial_compress:_coerce_keep",
                    Args::new([item(world, &tokens, &Val::Int(1)).await?]),
                )
                .await?,
                Val::None,
            ]));
        }
        if world
            .is_true(
                &world
                    .call(&head, "startswith", Args::new([text("--keep=")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::tuple([
                Val::Bool(true),
                call(
                    world,
                    "hermes_cli.partial_compress:_coerce_keep",
                    Args::new([item(
                        world,
                        &world
                            .call(&head, "split", Args::new([text("="), Val::Int(1)]))
                            .await?,
                        &Val::Int(1),
                    )
                    .await?]),
                )
                .await?,
                Val::None,
            ]));
        }
        Ok(Val::tuple([
            Val::Bool(false),
            world
                .look_up("hermes_cli.partial_compress:DEFAULT_KEEP_LAST")
                .await?,
            {
                let first_2 = text_.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::None
                }
            },
        ]))
    })
}

/// `hermes_cli.partial_compress:extract_compress_flags`
fn extract_compress_flags(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_args = locals.take("raw_args");
        let mut preview = Val::Bool(false);
        let mut aggressive = Val::Bool(false);
        let kept = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &{
                        let first_3 = raw_args.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                    "split",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let tok = thing_2;
            let low = world.call(&tok, "lower", Args::default()).await?;
            if contains(
                world,
                &Val::tuple([text("--preview"), text("--dry-run"), text("--dryrun")]),
                &low,
            )
            .await?
            {
                preview = Val::Bool(true);
            } else if equal(world, &low, &text("--aggressive")).await? {
                aggressive = Val::Bool(true);
            } else {
                world
                    .call(&kept, "append", Args::new([tok.clone()]))
                    .await?;
            }
        }
        Ok(Val::tuple([
            world
                .call(&text(" "), "join", Args::new([kept.clone()]))
                .await?,
            preview.clone(),
            aggressive.clone(),
        ]))
    })
}

/// `hermes_cli.partial_compress:summarize_compress_preview`
fn summarize_compress_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let history = locals.take("history");
        let partial = locals.take("partial");
        let keep_last = locals.take("keep_last");
        let focus_topic = locals.take("focus_topic");
        let approx_tokens = locals.take("approx_tokens");
        let total = call(world, "builtins:len", Args::new([history.clone()])).await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:list", Args::new([history.clone()])).await?,
                list(vec![]),
            ]),
        )
        .await?;
        let mut head = part_1;
        let mut tail = part_2;
        let mut effective_partial = Val::Bool(false);
        if world.is_true(&partial).await? {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.partial_compress:split_history_for_partial_compress",
                    Args::new([history.clone(), keep_last.clone()]),
                )
                .await?,
            )
            .await?;
            head = part_3;
            tail = part_4;
            effective_partial = call(world, "builtins:bool", Args::new([tail.clone()])).await?;
        }
        let lines = list(vec![text("Preview — no changes made."), {
            let mut shown_5 = String::new();
            shown_5.push_str("Would compress ");
            shown_5 += &shown(
                world,
                &call(world, "builtins:len", Args::new([head.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str(" of ");
            shown_5 += &shown(world, &total, ' ', "").await?;
            shown_5.push_str(" message(s) (~");
            shown_5 += &shown(world, &approx_tokens, ' ', ",").await?;
            shown_5.push_str(" tokens currently in context).");
            Val::from(shown_5)
        }]);
        if world.is_true(&effective_partial).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("Boundary: keeping the last ");
                        shown_6 += &shown(world, &keep_last, ' ', "").await?;
                        shown_6.push_str(" exchange(s) (");
                        shown_6 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([tail.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(" message(s)) verbatim.");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
        } else if world.is_true(&partial).await? {
            world.call(&lines, "append", Args::new([text("Boundary: 'here' split would keep everything — falling back to full compression.")])).await?;
        }
        if world.is_true(&focus_topic).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("Focus topic: \"");
                        shown_7 += &shown(world, &focus_topic, ' ', "").await?;
                        shown_7.push_str("\"");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &lines,
                "append",
                Args::new([text("Run the command again without --preview to apply.")]),
            )
            .await?;
        Ok({
            let new_8 = NewDict::default();
            new_8.put(
                text("head_count"),
                call(world, "builtins:len", Args::new([head.clone()])).await?,
            );
            new_8.put(
                text("tail_count"),
                call(world, "builtins:len", Args::new([tail.clone()])).await?,
            );
            new_8.put(text("total"), total.clone());
            new_8.put(text("partial"), effective_partial.clone());
            new_8.put(text("lines"), lines.clone());
            new_8.done()
        })
    })
}

/// `hermes_cli.partial_compress:_coerce_keep`
fn coerce_keep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut n = Val::None;
        let mut done_1 = block(async {
            n = call(world, "builtins:int", Args::new([value.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .look_up("hermes_cli.partial_compress:DEFAULT_KEEP_LAST")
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
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        n.clone(),
                        world
                            .look_up("hermes_cli.partial_compress:MAX_KEEP_LAST")
                            .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.partial_compress:split_history_for_partial_compress`
fn split_history_for_partial_compress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let history = locals.take("history");
        let mut keep_last = locals.take("keep_last");
        keep_last = call(
            world,
            "builtins:max",
            Args::new([keep_last.clone(), Val::Int(1)]),
        )
        .await?;
        if !world.is_true(&history).await? {
            return Ok(Val::tuple([list(vec![]), list(vec![])]));
        }
        let mut boundary = Val::None;
        let mut seen = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([history.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    Val::Int(-1),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let idx = thing_2;
            if equal(
                world,
                &world
                    .call(
                        &item(world, &history, &idx).await?,
                        "get",
                        Args::new([text("role")]),
                    )
                    .await?,
                &text("user"),
            )
            .await?
            {
                boundary = idx.clone();
                seen = change(world, Op::Add, &seen, &Val::Int(1)).await?;
                if ordered(world, &seen, &keep_last, std::cmp::Ordering::is_ge).await? {
                    break;
                }
            }
        }
        if !world.is_true(&boundary).await? {
            return Ok(Val::tuple([
                call(world, "builtins:list", Args::new([history.clone()])).await?,
                list(vec![]),
            ]));
        }
        Ok(Val::tuple([
            item(
                world,
                &history,
                &slice(world, Val::None, boundary.clone(), Val::None).await?,
            )
            .await?,
            item(
                world,
                &history,
                &slice(world, boundary.clone(), Val::None, Val::None).await?,
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.partial_compress:rejoin_compressed_head_and_tail`
fn rejoin_compressed_head_and_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let compressed_head = locals.take("compressed_head");
        let tail = locals.take("tail");
        if !world.is_true(&tail).await? {
            return call(world, "builtins:list", Args::new([compressed_head.clone()])).await;
        }
        if !world.is_true(&compressed_head).await? {
            return call(world, "builtins:list", Args::new([tail.clone()])).await;
        }
        let head = call(world, "builtins:list", Args::new([compressed_head.clone()])).await?;
        let mut rest = call(world, "builtins:list", Args::new([tail.clone()])).await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &head, &Val::Int(-1)).await?,
                item(world, &rest, &Val::Int(0)).await?,
            ]),
        )
        .await?;
        let last = part_1;
        let first = part_2;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world.call(&last, "get", Args::new([text("role")])).await?,
                world.call(&first, "get", Args::new([text("role")])).await?,
            ]),
        )
        .await?;
        let last_role = part_3;
        let first_role = part_4;
        if (equal(world, &last_role, &first_role).await?)
            && (contains(
                world,
                &Val::tuple([text("user"), text("assistant")]),
                &last_role,
            )
            .await?)
        {
            let last_content = world
                .call(&last, "get", Args::new([text("content")]))
                .await?;
            let first_content = world
                .call(&first, "get", Args::new([text("content")]))
                .await?;
            if world
                .is_instance(&last_content, &world.name("builtins:str")?)
                .await?
                && world
                    .is_instance(&first_content, &world.name("builtins:str")?)
                    .await?
            {
                let new_7 = {
                    let new_5 = NewDict::default();
                    new_5.all(&last, world).await?;
                    new_5.put(text("content"), {
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &last_content, ' ', "").await?;
                        shown_6.push_str("\n\n");
                        shown_6 += &shown(world, &first_content, ' ', "").await?;
                        Val::from(shown_6)
                    });
                    new_5.done()
                };
                put_item(world, &head, &Val::Int(-1), new_7).await?;
                rest = item(
                    world,
                    &rest,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?;
            } else {
                world
                    .call(
                        &head,
                        "append",
                        Args::new([{
                            let new_8 = NewDict::default();
                            new_8.put(
                                text("role"),
                                if equal(world, &first_role, &text("user")).await? {
                                    text("assistant")
                                } else {
                                    text("user")
                                },
                            );
                            new_8.put(text("content"), text(""));
                            new_8.done()
                        }]),
                    )
                    .await?;
            }
        }
        op(world, Op::Add, &head, &rest).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.partial_compress:parse_partial_compress_args",
        parse_partial_compress_args
    ),
    code!(
        "hermes_cli.partial_compress:extract_compress_flags",
        extract_compress_flags
    ),
    code!(
        "hermes_cli.partial_compress:summarize_compress_preview",
        summarize_compress_preview
    ),
    code!("hermes_cli.partial_compress:_coerce_keep", coerce_keep),
    code!(
        "hermes_cli.partial_compress:split_history_for_partial_compress",
        split_history_for_partial_compress
    ),
    code!(
        "hermes_cli.partial_compress:rejoin_compressed_head_and_tail",
        rejoin_compressed_head_and_tail
    ),
];
