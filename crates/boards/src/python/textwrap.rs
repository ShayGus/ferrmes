//! `textwrap` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `textwrap:TextWrapper.__init__`
fn text_wrapper_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let width = locals.take("width");
        let initial_indent = locals.take("initial_indent");
        let subsequent_indent = locals.take("subsequent_indent");
        let expand_tabs = locals.take("expand_tabs");
        let replace_whitespace = locals.take("replace_whitespace");
        let fix_sentence_endings = locals.take("fix_sentence_endings");
        let break_long_words = locals.take("break_long_words");
        let drop_whitespace = locals.take("drop_whitespace");
        let break_on_hyphens = locals.take("break_on_hyphens");
        let tabsize = locals.take("tabsize");
        let max_lines = locals.take("max_lines");
        let placeholder = locals.take("placeholder");
        world.set(&this, "width", width.clone()).await?;
        world
            .set(&this, "initial_indent", initial_indent.clone())
            .await?;
        world
            .set(&this, "subsequent_indent", subsequent_indent.clone())
            .await?;
        world.set(&this, "expand_tabs", expand_tabs.clone()).await?;
        world
            .set(&this, "replace_whitespace", replace_whitespace.clone())
            .await?;
        world
            .set(&this, "fix_sentence_endings", fix_sentence_endings.clone())
            .await?;
        world
            .set(&this, "break_long_words", break_long_words.clone())
            .await?;
        world
            .set(&this, "drop_whitespace", drop_whitespace.clone())
            .await?;
        world
            .set(&this, "break_on_hyphens", break_on_hyphens.clone())
            .await?;
        world.set(&this, "tabsize", tabsize.clone()).await?;
        world.set(&this, "max_lines", max_lines.clone()).await?;
        world.set(&this, "placeholder", placeholder.clone()).await?;
        Ok(Val::None)
    })
}

/// `textwrap:TextWrapper._munge_whitespace`
fn text_wrapper_munge_whitespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut text_ = locals.take("text");
        if world
            .is_true(&world.get(&this, "expand_tabs").await?)
            .await?
        {
            text_ = world
                .call(
                    &text_,
                    "expandtabs",
                    Args::new([world.get(&this, "tabsize").await?]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&this, "replace_whitespace").await?)
            .await?
        {
            text_ = world
                .call(
                    &text_,
                    "translate",
                    Args::new([world.get(&this, "unicode_whitespace_trans").await?]),
                )
                .await?;
        }
        Ok(text_.clone())
    })
}

/// `textwrap:TextWrapper._split`
fn text_wrapper_split(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let mut chunks = Val::None;
        if matches!(world.get(&this, "break_on_hyphens").await?, Val::Bool(true)) {
            chunks = world
                .call(
                    &world.get(&this, "wordsep_re").await?,
                    "split",
                    Args::new([text_.clone()]),
                )
                .await?;
        } else {
            chunks = world
                .call(
                    &world.get(&this, "wordsep_simple_re").await?,
                    "split",
                    Args::new([text_.clone()]),
                )
                .await?;
        }
        chunks = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &chunks).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let c = thing_3;
                if !world.is_true(&c).await? {
                    continue;
                }
                all_1.push(c.clone());
            }
            all_1
        });
        Ok(chunks.clone())
    })
}

/// `textwrap:TextWrapper._fix_sentence_endings`
fn text_wrapper_fix_sentence_endings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chunks = locals.take("chunks");
        let mut i = Val::Int(0);
        let patsearch = world.get(&this, "sentence_end_re.search").await?;
        while ordered(
            world,
            &i,
            &op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([chunks.clone()])).await?,
                &Val::Int(1),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if (equal(
                world,
                &item(world, &chunks, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?,
                &text(" "),
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &patsearch,
                                "__call__",
                                Args::new([item(world, &chunks, &i).await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                let new_1 = text("  ");
                put_item(
                    world,
                    &chunks,
                    &op(world, Op::Add, &i, &Val::Int(1)).await?,
                    new_1,
                )
                .await?;
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
            } else {
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `textwrap:TextWrapper._handle_long_word`
fn text_wrapper_handle_long_word(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reversed_chunks = locals.take("reversed_chunks");
        let cur_line = locals.take("cur_line");
        let cur_len = locals.take("cur_len");
        let width = locals.take("width");
        let mut space_left = Val::None;
        if ordered(world, &width, &Val::Int(1), std::cmp::Ordering::is_lt).await? {
            space_left = Val::Int(1);
        } else {
            space_left = op(world, Op::Sub, &width, &cur_len).await?;
        }
        if world
            .is_true(&world.get(&this, "break_long_words").await?)
            .await?
            && (ordered(world, &space_left, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            let mut end = space_left.clone();
            let chunk = item(world, &reversed_chunks, &Val::Int(-1)).await?;
            if world
                .is_true(&world.get(&this, "break_on_hyphens").await?)
                .await?
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([chunk.clone()])).await?,
                    &space_left,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                let hyphen = world
                    .call(
                        &chunk,
                        "rfind",
                        Args::new([text("-"), Val::Int(0), space_left.clone()]),
                    )
                    .await?;
                if (ordered(world, &hyphen, &Val::Int(0), std::cmp::Ordering::is_gt).await?) && {
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &item(
                            world,
                            &chunk,
                            &slice(world, Val::None, hyphen.clone(), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let c = thing_4;
                        if !equal(world, &c, &text("-")).await? {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                } {
                    end = op(world, Op::Add, &hyphen, &Val::Int(1)).await?;
                }
            }
            world
                .call(
                    &cur_line,
                    "append",
                    Args::new([item(
                        world,
                        &chunk,
                        &slice(world, Val::None, end.clone(), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            let new_5 = item(
                world,
                &chunk,
                &slice(world, end.clone(), Val::None, Val::None).await?,
            )
            .await?;
            put_item(world, &reversed_chunks, &Val::Int(-1), new_5).await?;
        } else if !world.is_true(&cur_line).await? {
            world
                .call(
                    &cur_line,
                    "append",
                    Args::new([world.call(&reversed_chunks, "pop", Args::default()).await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `textwrap:TextWrapper._wrap_chunks`
fn text_wrapper_wrap_chunks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chunks = locals.take("chunks");
        let lines = list(vec![]);
        if ordered(
            world,
            &world.get(&this, "width").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("invalid width %r (must be > 0)"),
                        &world.get(&this, "width").await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        let mut indent = Val::None;
        if !world.get(&this, "max_lines").await?.is_none() {
            if ordered(
                world,
                &world.get(&this, "max_lines").await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                indent = world.get(&this, "subsequent_indent").await?;
            } else {
                indent = world.get(&this, "initial_indent").await?;
            }
            if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &call(world, "builtins:len", Args::new([indent.clone()])).await?,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .call(
                                &world.get(&this, "placeholder").await?,
                                "lstrip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?,
                &world.get(&this, "width").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("placeholder too large for max width")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        world.call(&chunks, "reverse", Args::default()).await?;
        let mut l = Val::None;
        let mut prev_line = Val::None;
        while world.is_true(&chunks).await? {
            let cur_line = list(vec![]);
            let mut cur_len = Val::Int(0);
            if world.is_true(&lines).await? {
                indent = world.get(&this, "subsequent_indent").await?;
            } else {
                indent = world.get(&this, "initial_indent").await?;
            }
            let width = op(
                world,
                Op::Sub,
                &world.get(&this, "width").await?,
                &call(world, "builtins:len", Args::new([indent.clone()])).await?,
            )
            .await?;
            if world
                .is_true(&world.get(&this, "drop_whitespace").await?)
                .await?
                && (equal(
                    world,
                    &world
                        .call(
                            &item(world, &chunks, &Val::Int(-1)).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &text(""),
                )
                .await?)
                && world.is_true(&lines).await?
            {
                remove_item(world, &chunks, &Val::Int(-1)).await?;
            }
            while world.is_true(&chunks).await? {
                l = call(
                    world,
                    "builtins:len",
                    Args::new([item(world, &chunks, &Val::Int(-1)).await?]),
                )
                .await?;
                if ordered(
                    world,
                    &op(world, Op::Add, &cur_len, &l).await?,
                    &width,
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    world
                        .call(
                            &cur_line,
                            "append",
                            Args::new([world.call(&chunks, "pop", Args::default()).await?]),
                        )
                        .await?;
                    cur_len = change(world, Op::Add, &cur_len, &l).await?;
                } else {
                    break;
                }
            }
            if world.is_true(&chunks).await?
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([item(world, &chunks, &Val::Int(-1)).await?]),
                    )
                    .await?,
                    &width,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world
                    .call(
                        &this,
                        "_handle_long_word",
                        Args::new([
                            chunks.clone(),
                            cur_line.clone(),
                            cur_len.clone(),
                            width.clone(),
                        ]),
                    )
                    .await?;
                cur_len = call(
                    world,
                    "builtins:sum",
                    Args::new([call(
                        world,
                        "builtins:map",
                        Args::new([world.name("builtins:len")?, cur_line.clone()]),
                    )
                    .await?]),
                )
                .await?;
            }
            if world
                .is_true(&world.get(&this, "drop_whitespace").await?)
                .await?
                && world.is_true(&cur_line).await?
                && (equal(
                    world,
                    &world
                        .call(
                            &item(world, &cur_line, &Val::Int(-1)).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &text(""),
                )
                .await?)
            {
                cur_len = change(
                    world,
                    Op::Sub,
                    &cur_len,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([item(world, &cur_line, &Val::Int(-1)).await?]),
                    )
                    .await?,
                )
                .await?;
                remove_item(world, &cur_line, &Val::Int(-1)).await?;
            }
            if world.is_true(&cur_line).await? {
                if (world.get(&this, "max_lines").await?.is_none())
                    || (ordered(
                        world,
                        &op(
                            world,
                            Op::Add,
                            &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                            &Val::Int(1),
                        )
                        .await?,
                        &world.get(&this, "max_lines").await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                    || ((!world.is_true(&chunks).await?
                        || (world
                            .is_true(&world.get(&this, "drop_whitespace").await?)
                            .await?
                            && (equal(
                                world,
                                &call(world, "builtins:len", Args::new([chunks.clone()])).await?,
                                &Val::Int(1),
                            )
                            .await?)
                            && !(world
                                .is_true(
                                    &world
                                        .call(
                                            &item(world, &chunks, &Val::Int(0)).await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?)))
                        && (ordered(world, &cur_len, &width, std::cmp::Ordering::is_le).await?))
                {
                    world
                        .call(
                            &lines,
                            "append",
                            Args::new([op(
                                world,
                                Op::Add,
                                &indent,
                                &world
                                    .call(&text(""), "join", Args::new([cur_line.clone()]))
                                    .await?,
                            )
                            .await?]),
                        )
                        .await?;
                } else {
                    let is_ended_3 = 'whole_1: {
                        while world.is_true(&cur_line).await? {
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &item(world, &cur_line, &Val::Int(-1)).await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?
                                && (ordered(
                                    world,
                                    &op(
                                        world,
                                        Op::Add,
                                        &cur_len,
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([world.get(&this, "placeholder").await?]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                                    &width,
                                    std::cmp::Ordering::is_le,
                                )
                                .await?)
                            {
                                world
                                    .call(
                                        &cur_line,
                                        "append",
                                        Args::new([world.get(&this, "placeholder").await?]),
                                    )
                                    .await?;
                                world
                                    .call(
                                        &lines,
                                        "append",
                                        Args::new([op(
                                            world,
                                            Op::Add,
                                            &indent,
                                            &world
                                                .call(
                                                    &text(""),
                                                    "join",
                                                    Args::new([cur_line.clone()]),
                                                )
                                                .await?,
                                        )
                                        .await?]),
                                    )
                                    .await?;
                                break 'whole_1 false;
                            }
                            cur_len = change(
                                world,
                                Op::Sub,
                                &cur_len,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([item(world, &cur_line, &Val::Int(-1)).await?]),
                                )
                                .await?,
                            )
                            .await?;
                            remove_item(world, &cur_line, &Val::Int(-1)).await?;
                        }
                        true
                    };
                    if is_ended_3 {
                        if world.is_true(&lines).await? {
                            prev_line = world
                                .call(
                                    &item(world, &lines, &Val::Int(-1)).await?,
                                    "rstrip",
                                    Args::default(),
                                )
                                .await?;
                            if ordered(
                                world,
                                &op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:len", Args::new([prev_line.clone()]))
                                        .await?,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([world.get(&this, "placeholder").await?]),
                                    )
                                    .await?,
                                )
                                .await?,
                                &world.get(&this, "width").await?,
                                std::cmp::Ordering::is_le,
                            )
                            .await?
                            {
                                let new_2 = op(
                                    world,
                                    Op::Add,
                                    &prev_line,
                                    &world.get(&this, "placeholder").await?,
                                )
                                .await?;
                                put_item(world, &lines, &Val::Int(-1), new_2).await?;
                                break;
                            }
                        }
                        world
                            .call(
                                &lines,
                                "append",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &indent,
                                    &world
                                        .call(
                                            &world.get(&this, "placeholder").await?,
                                            "lstrip",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?]),
                            )
                            .await?;
                    }
                    break;
                }
            }
        }
        Ok(lines.clone())
    })
}

/// `textwrap:TextWrapper._split_chunks`
fn text_wrapper_split_chunks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut text_ = locals.take("text");
        text_ = world
            .call(&this, "_munge_whitespace", Args::new([text_.clone()]))
            .await?;
        world
            .call(&this, "_split", Args::new([text_.clone()]))
            .await
    })
}

/// `textwrap:TextWrapper.wrap`
fn text_wrapper_wrap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let chunks = world
            .call(&this, "_split_chunks", Args::new([text_.clone()]))
            .await?;
        if world
            .is_true(&world.get(&this, "fix_sentence_endings").await?)
            .await?
        {
            world
                .call(&this, "_fix_sentence_endings", Args::new([chunks.clone()]))
                .await?;
        }
        world
            .call(&this, "_wrap_chunks", Args::new([chunks.clone()]))
            .await
    })
}

/// `textwrap:TextWrapper.fill`
fn text_wrapper_fill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        world
            .call(
                &text("\n"),
                "join",
                Args::new([world
                    .call(&this, "wrap", Args::new([text_.clone()]))
                    .await?]),
            )
            .await
    })
}

/// `textwrap:wrap`
fn wrap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let width = locals.take("width");
        let kwargs = locals.take("kwargs");
        let w = call(
            world,
            "textwrap:TextWrapper",
            Args::default()
                .with("width", width.clone())
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        world.call(&w, "wrap", Args::new([text_.clone()])).await
    })
}

/// `textwrap:fill`
fn fill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let width = locals.take("width");
        let kwargs = locals.take("kwargs");
        let w = call(
            world,
            "textwrap:TextWrapper",
            Args::default()
                .with("width", width.clone())
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        world.call(&w, "fill", Args::new([text_.clone()])).await
    })
}

/// `textwrap:shorten`
fn shorten(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let width = locals.take("width");
        let kwargs = locals.take("kwargs");
        let w = call(
            world,
            "textwrap:TextWrapper",
            Args::default()
                .with("width", width.clone())
                .with("max_lines", Val::Int(1))
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        world
            .call(
                &w,
                "fill",
                Args::new([world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world
                            .call(
                                &world.call(&text_, "strip", Args::default()).await?,
                                "split",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?]),
            )
            .await
    })
}

/// `textwrap:dedent`
fn dedent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut lines = Val::None;
        let mut done_1 = block(async {
            lines = world.call(&text_, "split", Args::new([text("\n")])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    let msg = {
                        let mut shown_3 = String::new();
                        shown_3.push_str("expected str object, not ");
                        shown_3 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([text_.clone()]))
                                        .await?,
                                    "__qualname__",
                                )
                                .await?,
                            'r',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    };
                    return Err(raised_from(
                        world,
                        &call(world, "builtins:TypeError", Args::new([msg.clone()])).await?,
                        &Val::None,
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
        let non_blank_lines = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &lines).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let l = thing_6;
                if !(world.is_true(&l).await?
                    && !(world
                        .is_true(&world.call(&l, "isspace", Args::default()).await?)
                        .await?))
                {
                    continue;
                }
                all_4.push(l.clone());
            }
            all_4
        });
        let l1 = call(
            world,
            "builtins:min",
            Args::new([non_blank_lines.clone()]).with("default", text("")),
        )
        .await?;
        let l2 = call(
            world,
            "builtins:max",
            Args::new([non_blank_lines.clone()]).with("default", text("")),
        )
        .await?;
        let mut margin = Val::Int(0);
        let mut each_7 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([l1.clone()])).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            margin = part_9;
            let c = part_10;
            if (!equal(world, &c, &item(world, &l2, &margin).await?).await?)
                || (!contains(world, &text(" \t"), &c).await?)
            {
                break;
            }
        }
        world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_11 = Vec::new();
                    let mut each_12 = Each::of(world, &lines).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let l = thing_13;
                        all_11.push(
                            if !(world
                                .is_true(&world.call(&l, "isspace", Args::default()).await?)
                                .await?)
                            {
                                item(
                                    world,
                                    &l,
                                    &slice(world, margin.clone(), Val::None, Val::None).await?,
                                )
                                .await?
                            } else {
                                text("")
                            },
                        );
                    }
                    all_11
                })]),
            )
            .await
    })
}

/// `textwrap:indent`
fn indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let prefix = locals.take("prefix");
        let predicate = locals.take("predicate");
        let prefixed_lines = list(vec![]);
        if predicate.is_none() {
            let mut each_1 = Each::of(
                world,
                &world
                    .call(&text_, "splitlines", Args::new([Val::Bool(true)]))
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let line = thing_2;
                if !(world
                    .is_true(&world.call(&line, "isspace", Args::default()).await?)
                    .await?)
                {
                    world
                        .call(&prefixed_lines, "append", Args::new([prefix.clone()]))
                        .await?;
                }
                world
                    .call(&prefixed_lines, "append", Args::new([line.clone()]))
                    .await?;
            }
        } else {
            let mut each_3 = Each::of(
                world,
                &world
                    .call(&text_, "splitlines", Args::new([Val::Bool(true)]))
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let line = thing_4;
                if world
                    .is_true(
                        &world
                            .call(&predicate, "__call__", Args::new([line.clone()]))
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(&prefixed_lines, "append", Args::new([prefix.clone()]))
                        .await?;
                }
                world
                    .call(&prefixed_lines, "append", Args::new([line.clone()]))
                    .await?;
            }
        }
        world
            .call(&text(""), "join", Args::new([prefixed_lines.clone()]))
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("textwrap:TextWrapper.__init__", text_wrapper_init),
    code!(
        "textwrap:TextWrapper._munge_whitespace",
        text_wrapper_munge_whitespace
    ),
    code!("textwrap:TextWrapper._split", text_wrapper_split),
    code!(
        "textwrap:TextWrapper._fix_sentence_endings",
        text_wrapper_fix_sentence_endings
    ),
    code!(
        "textwrap:TextWrapper._handle_long_word",
        text_wrapper_handle_long_word
    ),
    code!(
        "textwrap:TextWrapper._wrap_chunks",
        text_wrapper_wrap_chunks
    ),
    code!(
        "textwrap:TextWrapper._split_chunks",
        text_wrapper_split_chunks
    ),
    code!("textwrap:TextWrapper.wrap", text_wrapper_wrap),
    code!("textwrap:TextWrapper.fill", text_wrapper_fill),
    code!("textwrap:wrap", wrap),
    code!("textwrap:fill", fill),
    code!("textwrap:shorten", shorten),
    code!("textwrap:dedent", dedent),
    code!("textwrap:indent", indent),
];
