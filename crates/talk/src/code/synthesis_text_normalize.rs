//! `speech.synthesis.text_normalize` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `speech.synthesis.text_normalize:strip_markdown_for_tts`
fn strip_markdown_for_tts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(text(""));
        }
        text_ = call(
            world,
            "html:unescape",
            Args::new([call(world, "builtins:str", Args::new([text_.clone()])).await?]),
        )
        .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_CODE_BLOCK_RE")
                    .await?,
                "sub",
                Args::new([text(" "), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_IMAGE_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "speech.synthesis.text_normalize:strip_markdown_for_tts.<locals>.<lambda>",
                        &[],
                        strip_markdown_for_tts_lambda,
                        vec![Param {
                            name: "m",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_LINK_RE")
                    .await?,
                "sub",
                Args::new([text("\\1"), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_URL_RE")
                    .await?,
                "sub",
                Args::new([text(""), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MEDIA_PATH_RE")
                    .await?,
                "sub",
                Args::new([text(" "), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_INLINE_CODE_RE")
                    .await?,
                "sub",
                Args::new([text("\\1"), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_BOLD_RE")
                    .await?,
                "sub",
                Args::new([text("\\1"), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_UNDERSCORE_BOLD_RE")
                    .await?,
                "sub",
                Args::new([text("\\1"), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_ITALIC_RE")
                    .await?,
                "sub",
                Args::new([text("\\1"), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_UNDERSCORE_ITALIC_RE")
                    .await?,
                "sub",
                Args::new([text("\\1"), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_STRIKE_RE")
                    .await?,
                "sub",
                Args::new([text("\\1"), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_HEADING_LINE_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "speech.synthesis.text_normalize:strip_markdown_for_tts.<locals>.<lambda>",
                        &[],
                        strip_markdown_for_tts_lambda_2,
                        vec![Param {
                            name: "m",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_BLOCKQUOTE_RE")
                    .await?,
                "sub",
                Args::new([text(""), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_LIST_ITEM_RE")
                    .await?,
                "sub",
                Args::new([text(""), text_.clone()]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_HR_RE")
                    .await?,
                "sub",
                Args::new([text(""), text_.clone()]),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_MD_TABLE_PIPE_RE")
                    .await?,
                "sub",
                Args::new([text("; "), text_.clone()]),
            )
            .await
    })
}

/// `speech.synthesis.text_normalize:strip_markdown_for_tts.<locals>.<lambda>`
fn strip_markdown_for_tts_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(
            if world
                .is_true(&world.call(&m, "group", Args::new([Val::Int(1)])).await?)
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" ");
                    shown_1 += &shown(
                        world,
                        &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" ");
                    Val::from(shown_1)
                }
            } else {
                text(" ")
            },
        )
    })
}

/// `speech.synthesis.text_normalize:strip_markdown_for_tts.<locals>.<lambda>`
fn strip_markdown_for_tts_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(op(
            world,
            Op::Add,
            &world
                .call(
                    &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                    "rstrip",
                    Args::default(),
                )
                .await?,
            &world
                .look_up("speech.synthesis.text_normalize:_HEAD")
                .await?,
        )
        .await?)
    })
}

/// `speech.synthesis.text_normalize:_normalize_temperature_ranges`
fn normalize_temperature_ranges(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        let number = text("([-+\\u2212]?\\d+(?:\\.\\d+)?)");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("speech.synthesis.text_normalize:_DEGREE_UNITS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let unit = part_3;
            let word = part_4;
            text_ = call(world, "re:sub", Args::new([op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &text("(?<!\\w)"), &number).await?, &text("\\s*[\\u2013\\u2014-]\\s*")).await?, &number).await?, &text("\\s*°\\s*")).await?, &unit).await?, &text("\\b")).await?, world.closure("speech.synthesis.text_normalize:_normalize_temperature_ranges.<locals>.<lambda>", &[], normalize_temperature_ranges_lambda, vec![Param { name: "m", kind: "", default: None }, Param { name: "w", kind: "", default: Some(word.clone()) }], &[]), text_.clone()]).with("flags", world.look_up("re:IGNORECASE").await?)).await?;
        }
        Ok(text_.clone())
    })
}

/// `speech.synthesis.text_normalize:_normalize_temperature_ranges.<locals>.<lambda>`
fn normalize_temperature_ranges_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let w = locals.take("w");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                        "replace",
                        Args::new([
                            call(world, "builtins:chr", Args::new([Val::Int(8722)])).await?,
                            text("-"),
                        ]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" to ");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                        "replace",
                        Args::new([
                            call(world, "builtins:chr", Args::new([Val::Int(8722)])).await?,
                            text("-"),
                        ]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" degrees ");
            shown_1 += &shown(world, &w, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `speech.synthesis.text_normalize:normalize_symbols_for_tts`
fn normalize_symbols_for_tts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(text(""));
        }
        text_ = call(
            world,
            "re:sub",
            Args::new([
                text("[\u{a0}\u{2007}\u{202f}]"),
                text(" "),
                call(world, "builtins:str", Args::new([text_.clone()])).await?,
            ]),
        )
        .await?;
        text_ = world
            .call(
                &world
                    .call(&text_, "replace", Args::new([text("−"), text("-")]))
                    .await?,
                "replace",
                Args::new([text("…"), text("...")]),
            )
            .await?;
        text_ = call(
            world,
            "speech.synthesis.text_normalize:_normalize_temperature_ranges",
            Args::new([text_.clone()]),
        )
        .await?;
        let mut unit = Val::None;
        let mut word = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("speech.synthesis.text_normalize:_DEGREE_UNITS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            unit = part_3;
            word = part_4;
            text_ = call(
                world,
                "re:sub",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("(?<!\\w)([-+]?\\d+(?:\\.\\d+)?)\\s*°\\s*"),
                            &unit,
                        )
                        .await?,
                        &text("\\b"),
                    )
                    .await?,
                    op(world, Op::Add, &text("\\1 degrees "), &word).await?,
                    text_.clone(),
                ])
                .with("flags", world.look_up("re:IGNORECASE").await?),
            )
            .await?;
        }
        let mut each_5 = Each::of(
            world,
            &world
                .look_up("speech.synthesis.text_normalize:_DEGREE_UNITS")
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            unit = part_7;
            word = part_8;
            text_ = call(
                world,
                "re:sub",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &text("°\\s*"), &unit).await?,
                        &text("\\b"),
                    )
                    .await?,
                    op(world, Op::Add, &text("degrees "), &word).await?,
                    text_.clone(),
                ])
                .with("flags", world.look_up("re:IGNORECASE").await?),
            )
            .await?;
        }
        text_ = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("(?<!\\w)([-+]?\\d+(?:\\.\\d+)?)\\s*°"),
                        text("\\1 degrees"),
                        text_.clone(),
                    ]),
                )
                .await?,
                "replace",
                Args::new([text("°"), text(" degrees")]),
            )
            .await?;
        let mut each_9 = Each::of(
            world,
            &world
                .look_up("speech.synthesis.text_normalize:_UNIT_WORDS")
                .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let [part_11, part_12] = unpack(world, &thing_10).await?;
            let pattern = part_11;
            word = part_12;
            text_ = call(
                world,
                "re:sub",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &text("(?<=\\d)\\s*"), &pattern).await?,
                        &text("\\b"),
                    )
                    .await?,
                    op(world, Op::Add, &text(" "), &word).await?,
                    text_.clone(),
                ])
                .with("flags", world.look_up("re:IGNORECASE").await?),
            )
            .await?;
        }
        text_ = call(
            world,
            "re:sub",
            Args::new([
                text("(?<=\\d)\\s*/\\s*(?=[A-Za-z])"),
                text(" per "),
                text_.clone(),
            ]),
        )
        .await?;
        let mut symbol = Val::None;
        let mut each_13 = Each::of(
            world,
            &world
                .look_up("speech.synthesis.text_normalize:_CURRENCY_WORDS")
                .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16, part_17] = unpack(world, &thing_14).await?;
            symbol = part_15;
            word = part_16;
            let flags = part_17;
            text_ = call(
                world,
                "re:sub",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &symbol,
                        &text("\\s*([\\d,]*\\d(?:\\.\\d+)?)"),
                    )
                    .await?,
                    op(world, Op::Add, &text("\\1 "), &word).await?,
                    text_.clone(),
                ])
                .with("flags", flags.clone()),
            )
            .await?;
        }
        text_ = call(
            world,
            "re:sub",
            Args::new([text("(?<=\\d)\\s*%"), text(" percent"), text_.clone()]),
        )
        .await?;
        text_ = call(
            world,
            "re:sub",
            Args::new([
                text("[•◦▪▫]"),
                text(" "),
                world
                    .call(&text_, "replace", Args::new([text("&"), text(" and ")]))
                    .await?,
            ]),
        )
        .await?;
        let mut each_18 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("→"), text(" to ")]),
                Val::tuple([text("⇒"), text(" to ")]),
                Val::tuple([text("≈"), text(" about ")]),
                Val::tuple([text("~"), text(" about ")]),
            ]),
        )
        .await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let [part_20, part_21] = unpack(world, &thing_19).await?;
            symbol = part_20;
            word = part_21;
            text_ = world
                .call(&text_, "replace", Args::new([symbol.clone(), word.clone()]))
                .await?;
        }
        world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_EMOJI_RE")
                    .await?,
                "sub",
                Args::new([
                    text(""),
                    world
                        .call(
                            &world
                                .look_up("speech.synthesis.text_normalize:_VARIATION_SELECTOR_RE")
                                .await?,
                            "sub",
                            Args::new([text(""), text_.clone()]),
                        )
                        .await?,
                ]),
            )
            .await
    })
}

/// `speech.synthesis.text_normalize:_is_dense_identifier`
fn is_dense_identifier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        if (contains(world, &token, &text("@")).await?)
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("speech.synthesis.text_normalize:_DATE_TOKEN_RE")
                                .await?,
                            "fullmatch",
                            Args::new([token.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("speech.synthesis.text_normalize:_PHONE_TOKEN_RE")
                            .await?,
                        "fullmatch",
                        Args::new([token.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &token,
                        "startswith",
                        Args::new([Val::tuple([text("~/"), text("./"), text("../"), text("/")])]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if (contains(world, &token, &text("/")).await?)
            && (world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("speech.synthesis.text_normalize:_FILENAME_EXT_RE")
                                .await?,
                            "search",
                            Args::new([token.clone()]),
                        )
                        .await?,
                )
                .await?
                || {
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &token).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let char = thing_4;
                        if world
                            .is_true(&world.call(&char, "isdigit", Args::default()).await?)
                            .await?
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("speech.synthesis.text_normalize:_FILENAME_EXT_RE")
                            .await?,
                        "search",
                        Args::new([token.clone()]),
                    )
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("speech.synthesis.text_normalize:_UUID_RE")
                                .await?,
                            "search",
                            Args::new([token.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("speech.synthesis.text_normalize:_HEX_RUN_RE")
                            .await?,
                        "fullmatch",
                        Args::new([token.clone()]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(&call(world, "re:search", Args::new([text("\\d"), token.clone()])).await?)
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let digits = Val::Bool({
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &token).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let char = thing_8;
                if world
                    .is_true(&world.call(&char, "isdigit", Args::default()).await?)
                    .await?
                {
                    found_5 = true;
                    break 'search_6;
                }
            }
            found_5
        });
        if !world.is_true(&digits).await? {
            return Ok(Val::Bool(false));
        }
        let seps = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &text("_./")).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let char = thing_11;
                    all_9.push(Val::Bool(
                        ordered(
                            world,
                            &world
                                .call(&token, "count", Args::new([char.clone()]))
                                .await?,
                            &Val::Int(0),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?,
                    ));
                }
                all_9
            })]),
        )
        .await?;
        let hyphens = world.call(&token, "count", Args::new([text("-")])).await?;
        if (ordered(world, &seps, &Val::Int(2), std::cmp::Ordering::is_ge).await?)
            || (ordered(world, &hyphens, &Val::Int(2), std::cmp::Ordering::is_ge).await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_12 = Val::Bool(contains(world, &token, &text("/")).await?);
            if world.is_true(&first_12).await? {
                first_12
            } else {
                Val::Bool(
                    (ordered(world, &hyphens, &Val::Int(1), std::cmp::Ordering::is_ge).await?)
                        && (ordered(world, &seps, &Val::Int(1), std::cmp::Ordering::is_ge).await?),
                )
            }
        })
    })
}

/// `speech.synthesis.text_normalize:prune_identifier_tokens_for_tts`
fn prune_identifier_tokens_for_tts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(text(""));
        }
        text_ = world
            .call(
                &world
                    .look_up("speech.synthesis.text_normalize:_HASH_PREFIX_HEX_RE")
                    .await?,
                "sub",
                Args::new([text(" "), text_.clone()]),
            )
            .await?;
        world.call(&world.look_up("speech.synthesis.text_normalize:_IDENTIFIER_TOKEN_RE").await?, "sub", Args::new([world.closure("speech.synthesis.text_normalize:prune_identifier_tokens_for_tts.<locals>.<lambda>", &[], prune_identifier_tokens_for_tts_lambda, vec![Param { name: "m", kind: "", default: None }], &[]), text_.clone()])).await
    })
}

/// `speech.synthesis.text_normalize:prune_identifier_tokens_for_tts.<locals>.<lambda>`
fn prune_identifier_tokens_for_tts_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "speech.synthesis.text_normalize:_is_dense_identifier",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(0)])).await?]),
                    )
                    .await?,
                )
                .await?
            {
                text(" ")
            } else {
                world.call(&m, "group", Args::new([Val::Int(0)])).await?
            },
        )
    })
}

/// `speech.synthesis.text_normalize:smooth_whitespace_for_tts`
fn smooth_whitespace_for_tts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(text(""));
        }
        let raw_lines = world.call(&text_, "splitlines", Args::default()).await?;
        let add_sentence_pauses = Val::Bool(ordered(world, &call(world, "builtins:sum", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &raw_lines).await?;
while let Some(thing_3) = each_2.next(world).await? {
let raw_line_2 = thing_3;
if !(world.is_true(&world.call(&world.call(&raw_line_2, "replace", Args::new([world.look_up("speech.synthesis.text_normalize:_HEAD").await?, text("")])).await?, "strip", Args::default()).await?).await?) { continue; }
all_1.push(Val::Int(1));
}
all_1 })])).await?, &Val::Int(1), std::cmp::Ordering::is_gt).await?);
        let lines = Shared::of(list(vec![]));
        let pending_heading = Shared::of(Val::None);
        let flush_pending = world.closure(
            "speech.synthesis.text_normalize:smooth_whitespace_for_tts.<locals>.flush_pending",
            &[],
            smooth_whitespace_for_tts_flush_pending,
            vec![],
            &[("lines", &lines), ("pending_heading", &pending_heading)],
        );
        let mut each_4 = Each::of(world, &raw_lines).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let raw_line = thing_5;
            let is_heading = world
                .call(
                    &world.call(&raw_line, "rstrip", Args::default()).await?,
                    "endswith",
                    Args::new([world
                        .look_up("speech.synthesis.text_normalize:_HEAD")
                        .await?]),
                )
                .await?;
            let mut line = world
                .call(
                    &world
                        .call(
                            &raw_line,
                            "replace",
                            Args::new([
                                world
                                    .look_up("speech.synthesis.text_normalize:_HEAD")
                                    .await?,
                                text(""),
                            ]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&line).await? {
                if pending_heading.get().is_none()
                    && world.is_true(&lines.get()).await?
                    && (!equal(
                        world,
                        &item(world, &lines.get(), &Val::Int(-1)).await?,
                        &text(""),
                    )
                    .await?)
                {
                    world
                        .call(&lines.get(), "append", Args::new([text("")]))
                        .await?;
                }
                continue;
            }
            if world.is_true(&is_heading).await? {
                world
                    .call(&flush_pending, "__call__", Args::default())
                    .await?;
                pending_heading.set(
                    world
                        .call(&line, "rstrip", Args::new([text(".:;,")]))
                        .await?,
                );
                continue;
            }
            if !pending_heading.get().is_none() {
                line = {
                    let mut shown_6 = String::new();
                    shown_6 += &shown(
                        world,
                        &world
                            .call(&pending_heading.get(), "rstrip", Args::new([text(".:;,")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str(", ");
                    shown_6 += &shown(world, &line, ' ', "").await?;
                    Val::from(shown_6)
                };
                pending_heading.set(Val::None);
            }
            if world.is_true(&add_sentence_pauses).await? {
                if contains(
                    world,
                    &text(":;"),
                    &item(world, &line, &Val::Int(-1)).await?,
                )
                .await?
                {
                    line = op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &world.call(&line, "rstrip", Args::new([text(":;")])).await?,
                                "rstrip",
                                Args::default(),
                            )
                            .await?,
                        &text("."),
                    )
                    .await?;
                } else if !contains(
                    world,
                    &text(".!?"),
                    &item(world, &line, &Val::Int(-1)).await?,
                )
                .await?
                {
                    line = change(world, Op::Add, &line, &text(".")).await?;
                }
            }
            world
                .call(&lines.get(), "append", Args::new([line.clone()]))
                .await?;
        }
        world
            .call(&flush_pending, "__call__", Args::default())
            .await?;
        text_ = world
            .call(&text("\n"), "join", Args::new([lines.get()]))
            .await?;
        let mut each_7 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("\\n{3,}"), text("\n\n")]),
                Val::tuple([text("[ \\t]{2,}"), text(" ")]),
                Val::tuple([text("\\s+([,.;:!?])"), text("\\1")]),
                Val::tuple([
                    text("(?<![A-Za-z0-9])[,.;:!?](?=[A-Za-z])"),
                    text("\\g<0> "),
                ]),
                Val::tuple([text("\\.{4,}"), text("...")]),
            ]),
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let pattern = part_9;
            let repl = part_10;
            text_ = call(
                world,
                "re:sub",
                Args::new([pattern.clone(), repl.clone(), text_.clone()]),
            )
            .await?;
        }
        text_ = call(
            world,
            "re:sub",
            Args::new([text("([^0-9])(?:[:;]\\s*)+$"), text("\\1."), text_.clone()]),
        )
        .await?;
        world.call(&text_, "strip", Args::default()).await
    })
}

/// `speech.synthesis.text_normalize:smooth_whitespace_for_tts.<locals>.flush_pending`
fn smooth_whitespace_for_tts_flush_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.shared("lines");
        let pending_heading = locals.shared("pending_heading");
        if !pending_heading.get().is_none() {
            world
                .call(
                    &lines.get(),
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world
                            .call(&pending_heading.get(), "rstrip", Args::new([text(".:;,")]))
                            .await?,
                        &text("."),
                    )
                    .await?]),
                )
                .await?;
            pending_heading.set(Val::None);
        }
        Ok(Val::None)
    })
}

/// `speech.synthesis.text_normalize:strip_nonspoken_blocks`
fn strip_nonspoken_blocks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(text(""));
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .look_up("speech.synthesis.text_normalize:_THINK_BLOCK_RE")
                    .await?,
                world
                    .look_up("speech.synthesis.text_normalize:_THINK_BLOCK_OPEN_RE")
                    .await?,
                world
                    .look_up("speech.synthesis.text_normalize:_VERIFIER_FOOTER_RE")
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pattern = thing_2;
            text_ = world
                .call(&pattern, "sub", Args::new([text(" "), text_.clone()]))
                .await?;
        }
        Ok(text_.clone())
    })
}

/// `speech.synthesis.text_normalize:flatten_newlines_for_payload`
fn flatten_newlines_for_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(text(""));
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("\\n{2,}"), text(". ")]),
                Val::tuple([text("(?<=[.!?;:,])\\n"), text(" ")]),
                Val::tuple([text("\\n"), text(". ")]),
                Val::tuple([text("\\.\\s*\\."), text(".")]),
                Val::tuple([text("[ \\t]{2,}"), text(" ")]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let pattern = part_3;
            let repl = part_4;
            text_ = call(
                world,
                "re:sub",
                Args::new([pattern.clone(), repl.clone(), text_.clone()]),
            )
            .await?;
        }
        text_ = call(
            world,
            "re:sub",
            Args::new([text("([^0-9])(?:[:;]\\s*)+$"), text("\\1."), text_.clone()]),
        )
        .await?;
        world.call(&text_, "strip", Args::default()).await
    })
}

/// `speech.synthesis.text_normalize:prepare_spoken_text`
fn prepare_spoken_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let max_chars = locals.take("max_chars");
        let mut spoken = text_.clone();
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .look_up("speech.synthesis.text_normalize:strip_nonspoken_blocks")
                    .await?,
                world
                    .look_up("speech.synthesis.text_normalize:strip_markdown_for_tts")
                    .await?,
                world
                    .look_up("speech.synthesis.text_normalize:normalize_symbols_for_tts")
                    .await?,
                world
                    .look_up("speech.synthesis.text_normalize:prune_identifier_tokens_for_tts")
                    .await?,
                world
                    .look_up("speech.synthesis.text_normalize:smooth_whitespace_for_tts")
                    .await?,
                world
                    .look_up("speech.synthesis.text_normalize:flatten_newlines_for_payload")
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let step = thing_2;
            spoken = world
                .call(&step, "__call__", Args::new([spoken.clone()]))
                .await?;
        }
        if !max_chars.is_none()
            && (ordered(world, &max_chars, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([spoken.clone()])).await?,
                &max_chars,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            spoken = world
                .call(
                    &item(
                        world,
                        &spoken,
                        &slice(world, Val::None, max_chars.clone(), Val::None).await?,
                    )
                    .await?,
                    "rstrip",
                    Args::default(),
                )
                .await?;
        }
        Ok(spoken.clone())
    })
}

/// `speech.synthesis.text_normalize:_strip_markdown_for_tts`
fn strip_markdown_for_tts_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        call(
            world,
            "speech.synthesis.text_normalize:prepare_spoken_text",
            Args::new([text_.clone()]).with("max_chars", Val::None),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "speech.synthesis.text_normalize:strip_markdown_for_tts",
        strip_markdown_for_tts
    ),
    code!(
        "speech.synthesis.text_normalize:_normalize_temperature_ranges",
        normalize_temperature_ranges
    ),
    code!(
        "speech.synthesis.text_normalize:_normalize_temperature_ranges.<locals>.<lambda>",
        normalize_temperature_ranges_lambda
    ),
    code!(
        "speech.synthesis.text_normalize:normalize_symbols_for_tts",
        normalize_symbols_for_tts
    ),
    code!(
        "speech.synthesis.text_normalize:_is_dense_identifier",
        is_dense_identifier
    ),
    code!(
        "speech.synthesis.text_normalize:prune_identifier_tokens_for_tts",
        prune_identifier_tokens_for_tts
    ),
    code!(
        "speech.synthesis.text_normalize:prune_identifier_tokens_for_tts.<locals>.<lambda>",
        prune_identifier_tokens_for_tts_lambda
    ),
    code!(
        "speech.synthesis.text_normalize:smooth_whitespace_for_tts",
        smooth_whitespace_for_tts
    ),
    code!(
        "speech.synthesis.text_normalize:smooth_whitespace_for_tts.<locals>.flush_pending",
        smooth_whitespace_for_tts_flush_pending
    ),
    code!(
        "speech.synthesis.text_normalize:strip_nonspoken_blocks",
        strip_nonspoken_blocks
    ),
    code!(
        "speech.synthesis.text_normalize:flatten_newlines_for_payload",
        flatten_newlines_for_payload
    ),
    code!(
        "speech.synthesis.text_normalize:prepare_spoken_text",
        prepare_spoken_text
    ),
    code!(
        "speech.synthesis.text_normalize:_strip_markdown_for_tts",
        strip_markdown_for_tts_2
    ),
];
