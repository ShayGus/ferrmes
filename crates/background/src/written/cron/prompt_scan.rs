//! `cron.prompt_scan` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.prompt_scan:_zwj_has_emoji_neighbour`
fn zwj_has_emoji_neighbour(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let idx = locals.take("idx");
        let mut left = op(world, Op::Sub, &idx, &Val::Int(1)).await?;
        while (ordered(world, &left, &Val::Int(0), std::cmp::Ordering::is_ge).await?)
            && (equal(
                world,
                &call(
                    world,
                    "builtins:ord",
                    Args::new([item(world, &text_, &left).await?]),
                )
                .await?,
                &world
                    .look_up("cron.prompt_scan:_VARIATION_SELECTOR_CP")
                    .await?,
            )
            .await?)
        {
            left = change(world, Op::Sub, &left, &Val::Int(1)).await?;
        }
        let mut right = op(world, Op::Add, &idx, &Val::Int(1)).await?;
        while (ordered(
            world,
            &right,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && (equal(
                world,
                &call(
                    world,
                    "builtins:ord",
                    Args::new([item(world, &text_, &right).await?]),
                )
                .await?,
                &world
                    .look_up("cron.prompt_scan:_VARIATION_SELECTOR_CP")
                    .await?,
            )
            .await?)
        {
            right = change(world, Op::Add, &right, &Val::Int(1)).await?;
        }
        if (ordered(world, &left, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
            || (ordered(
                world,
                &right,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = true;
            let mut each_3 = Each::of(world, &Val::tuple([left.clone(), right.clone()])).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let pos = thing_4;
                if !({
                    let mut found_5 = false;
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .look_up("cron.prompt_scan:_EMOJI_NEIGHBOUR_CP_RANGES")
                            .await?,
                    )
                    .await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let lo = part_9;
                        let hi = part_10;
                        if 'compare: {
                            let side_13 = lo.clone();
                            let side_11 = call(
                                world,
                                "builtins:ord",
                                Args::new([item(world, &text_, &pos).await?]),
                            )
                            .await?;
                            if !(ordered(world, &side_13, &side_11, std::cmp::Ordering::is_le)
                                .await?)
                            {
                                break 'compare false;
                            }
                            let side_12 = hi.clone();
                            if !(ordered(world, &side_11, &side_12, std::cmp::Ordering::is_le)
                                .await?)
                            {
                                break 'compare false;
                            }
                            true
                        } {
                            found_5 = true;
                            break 'search_6;
                        }
                    }
                    found_5
                }) {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `cron.prompt_scan:_strip_invisible_unicode`
fn strip_invisible_unicode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt = locals.take("prompt");
        if !world.is_true(&prompt).await? {
            return Ok(Val::tuple([prompt.clone(), list(vec![])]));
        }
        let removed = call(world, "builtins:set", Args::default()).await?;
        let cleaned = list(vec![]);
        let flag_tags = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("cron.prompt_scan:_EMOJI_TAG_SEQUENCE_RE")
                            .await?,
                        "finditer",
                        Args::new([prompt.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &world.call(&m, "start", Args::default()).await?,
                                &Val::Int(1),
                            )
                            .await?,
                            world.call(&m, "end", Args::default()).await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let i = thing_5;
                    all_1.push(i.clone());
                }
            }
            all_1
        })
        .await?;
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([prompt.clone()])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let idx = part_8;
            let ch = part_9;
            if contains(world, &flag_tags, &idx).await? {
                world
                    .call(&cleaned, "append", Args::new([ch.clone()]))
                    .await?;
                continue;
            }
            if (contains(
                world,
                &world
                    .look_up("cron.prompt_scan:_CRON_INVISIBLE_CHARS")
                    .await?,
                &ch,
            )
            .await?)
                && !((equal(world, &ch, &text("\u{200d}")).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.prompt_scan:_zwj_has_emoji_neighbour",
                                Args::new([prompt.clone(), idx.clone()]),
                            )
                            .await?,
                        )
                        .await?)
            {
                world
                    .call(
                        &removed,
                        "add",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("U+");
                            shown_10 += &shown(
                                world,
                                &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                                ' ',
                                "04X",
                            )
                            .await?;
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
                continue;
            }
            world
                .call(&cleaned, "append", Args::new([ch.clone()]))
                .await?;
        }
        Ok(Val::tuple([
            world
                .call(&text(""), "join", Args::new([cleaned.clone()]))
                .await?,
            call(world, "builtins:sorted", Args::new([removed.clone()])).await?,
        ]))
    })
}

/// `cron.prompt_scan:_first_pattern_error`
fn first_pattern_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let pattern_sets = locals.take("pattern_sets");
        let mut pattern = Val::None;
        let mut pid = Val::None;
        let mut each_1 = Each::of(world, &pattern_sets).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let patterns = thing_2;
            let mut each_3 = Each::of(world, &patterns).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                pattern = part_5;
                pid = part_6;
                if world
                    .is_true(
                        &call(
                            world,
                            "re:search",
                            Args::new([
                                pattern.clone(),
                                if equal(world, &pid, &text("forget_rules")).await? {
                                    call(
                                        world,
                                        "cron.prompt_scan:mask_negated_forget",
                                        Args::new([text_.clone()]),
                                    )
                                    .await?
                                } else {
                                    text_.clone()
                                },
                                world.look_up("re:IGNORECASE").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return op(world, Op::Add, &{ let mut shown_7 = String::new();
shown_7.push_str("Blocked: prompt matches threat pattern '");
shown_7 += &shown(world, &pid, ' ', "").await?;
shown_7.push_str("'. Cron prompts must not contain injection or exfiltration payloads.");
Val::from(shown_7) }, &world.call(&world.look_up("cron.prompt_scan:_CRON_PATTERN_REMEDIES").await?, "get", Args::new([pid.clone(), text("")])).await?).await;
                }
            }
        }
        Ok(text(""))
    })
}

/// `cron.prompt_scan:_scan_cron_prompt`
fn scan_cron_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt = locals.take("prompt");
        let removed = call(
            world,
            "builtins:set",
            Args::new([item(
                world,
                &call(
                    world,
                    "cron.prompt_scan:_strip_invisible_unicode",
                    Args::new([prompt.clone()]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("cron.prompt_scan:_CRON_INVISIBLE_CHARS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let char = thing_2;
            if contains(world, &removed, &{
                let mut shown_4 = String::new();
                shown_4.push_str("U+");
                shown_4 += &shown(
                    world,
                    &call(world, "builtins:ord", Args::new([char.clone()])).await?,
                    ' ',
                    "04X",
                )
                .await?;
                Val::from(shown_4)
            })
            .await?
            {
                return Ok({
                    let mut shown_3 = String::new();
                    shown_3.push_str("Blocked: prompt contains invisible unicode U+");
                    shown_3 += &shown(
                        world,
                        &call(world, "builtins:ord", Args::new([char.clone()])).await?,
                        ' ',
                        "04X",
                    )
                    .await?;
                    shown_3.push_str(" (possible injection).");
                    Val::from(shown_3)
                });
            }
        }
        call(
            world,
            "cron.prompt_scan:_first_pattern_error",
            Args::new([
                prompt.clone(),
                world
                    .look_up("cron.prompt_scan:_CRON_THREAT_PATTERNS")
                    .await?,
                world
                    .look_up("cron.prompt_scan:_CRON_EXFIL_COMMAND_PATTERNS")
                    .await?,
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.prompt_scan:_zwj_has_emoji_neighbour",
        zwj_has_emoji_neighbour
    ),
    code!(
        "cron.prompt_scan:_strip_invisible_unicode",
        strip_invisible_unicode
    ),
    code!("cron.prompt_scan:_first_pattern_error", first_pattern_error),
    code!("cron.prompt_scan:_scan_cron_prompt", scan_cron_prompt),
];
