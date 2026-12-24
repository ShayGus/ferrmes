//! `plugins.platforms.signal.signal_format` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.signal.signal_format:markdown_to_signal`
fn markdown_to_signal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        text_ = call(
            world,
            "plugins.platforms.signal.signal_format:_fence_tables",
            Args::new([call(
                world,
                "plugins.platforms.signal.signal_format:_normalize_bullet_markers",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "re:sub",
                            Args::new([text("\\n{3,}"), text("\n\n"), text_.clone()]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await?;
        let mut styles = list(vec![]);
        let mut code_blocks = list(vec![]);
        let [part_1, part_2] = unpack(world, &Val::tuple([text(""), Val::Int(0)])).await?;
        let mut unwrapped = part_1;
        let mut last = part_2;
        let mut match_ = Val::None;
        let mut inner = Val::None;
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("plugins.platforms.signal.signal_format:_CODE_BLOCK_RE")
                        .await?,
                    "finditer",
                    Args::new([text_.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            match_ = thing_4;
            inner = world
                .call(
                    &world
                        .call(&match_, "group", Args::new([Val::Int(2)]))
                        .await?,
                    "rstrip",
                    Args::new([text("\n")]),
                )
                .await?;
            unwrapped = change(
                world,
                Op::Add,
                &unwrapped,
                &item(
                    world,
                    &text_,
                    &slice(
                        world,
                        last.clone(),
                        world.call(&match_, "start", Args::default()).await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            world
                .call(
                    &styles,
                    "append",
                    Args::new([Val::tuple([
                        call(world, "builtins:len", Args::new([unwrapped.clone()])).await?,
                        call(world, "builtins:len", Args::new([inner.clone()])).await?,
                        text("MONOSPACE"),
                    ])]),
                )
                .await?;
            world
                .call(
                    &code_blocks,
                    "append",
                    Args::new([Val::tuple([
                        call(world, "builtins:len", Args::new([unwrapped.clone()])).await?,
                        op(
                            world,
                            Op::Add,
                            &call(world, "builtins:len", Args::new([unwrapped.clone()])).await?,
                            &call(world, "builtins:len", Args::new([inner.clone()])).await?,
                        )
                        .await?,
                    ])]),
                )
                .await?;
            unwrapped = change(world, Op::Add, &unwrapped, &inner).await?;
            last = world.call(&match_, "end", Args::default()).await?;
        }
        text_ = op(
            world,
            Op::Add,
            &unwrapped,
            &item(
                world,
                &text_,
                &slice(world, last.clone(), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        let [part_5, part_6] = unpack(world, &Val::tuple([text(""), Val::Int(0)])).await?;
        let mut new_text = part_5;
        let mut last_end = part_6;
        let heading_removals = Shared::of(list(vec![]));
        let heading_styles = list(vec![]);
        let mut ms = Val::None;
        let mut me = Val::None;
        let mut each_7 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("plugins.platforms.signal.signal_format:_HEADING_RE")
                        .await?,
                    "finditer",
                    Args::new([text_.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            match_ = thing_8;
            let [part_9, part_10] = unpack(
                world,
                &Val::tuple([
                    world.call(&match_, "start", Args::default()).await?,
                    world.call(&match_, "end", Args::default()).await?,
                ]),
            )
            .await?;
            ms = part_9;
            me = part_10;
            if {
                let mut found_11 = false;
                let mut each_13 = Each::of(world, &code_blocks).await?;
                'search_12: while let Some(thing_14) = each_13.next(world).await? {
                    let [part_15, part_16] = unpack(world, &thing_14).await?;
                    let cs = part_15;
                    let ce = part_16;
                    if ('compare: {
                        let side_19 = cs.clone();
                        let side_17 = ms.clone();
                        if !(ordered(world, &side_19, &side_17, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_18 = ce.clone();
                        if !(ordered(world, &side_17, &side_18, std::cmp::Ordering::is_lt).await?) {
                            break 'compare false;
                        }
                        true
                    }) {
                        found_11 = true;
                        break 'search_12;
                    }
                }
                found_11
            } {
                continue;
            }
            new_text = change(
                world,
                Op::Add,
                &new_text,
                &item(
                    world,
                    &text_,
                    &slice(world, last_end.clone(), ms.clone(), Val::None).await?,
                )
                .await?,
            )
            .await?;
            let mut eol = world
                .call(&text_, "find", Args::new([text("\n"), me.clone()]))
                .await?;
            if equal(world, &eol, &Val::Int(-1)).await? {
                eol = call(world, "builtins:len", Args::new([text_.clone()])).await?;
            }
            let heading_text = item(
                world,
                &text_,
                &slice(world, me.clone(), eol.clone(), Val::None).await?,
            )
            .await?;
            world
                .call(
                    &heading_styles,
                    "append",
                    Args::new([Val::tuple([
                        call(world, "builtins:len", Args::new([new_text.clone()])).await?,
                        call(world, "builtins:len", Args::new([heading_text.clone()])).await?,
                        text("BOLD"),
                    ])]),
                )
                .await?;
            new_text = change(world, Op::Add, &new_text, &heading_text).await?;
            world
                .call(
                    &heading_removals.get(),
                    "append",
                    Args::new([Val::tuple([
                        ms.clone(),
                        op(world, Op::Sub, &me, &ms).await?,
                    ])]),
                )
                .await?;
            last_end = eol.clone();
        }
        if world.is_true(&heading_removals.get()).await? {
            text_ = op(
                world,
                Op::Add,
                &new_text,
                &item(
                    world,
                    &text_,
                    &slice(world, last_end.clone(), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            let adjust_heading = world.closure("plugins.platforms.signal.signal_format:markdown_to_signal.<locals>._adjust_heading", &[], markdown_to_signal_adjust_heading, vec![Param { name: "pos", kind: "", default: None }], &[("heading_removals", &heading_removals)]);
            code_blocks = list({
                let mut all_20 = Vec::new();
                let mut each_21 = Each::of(world, &code_blocks).await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let [part_23, part_24] = unpack(world, &thing_22).await?;
                    let s = part_23;
                    let e = part_24;
                    all_20.push(Val::tuple([
                        world
                            .call(&adjust_heading, "__call__", Args::new([s.clone()]))
                            .await?,
                        world
                            .call(&adjust_heading, "__call__", Args::new([e.clone()]))
                            .await?,
                    ]));
                }
                all_20
            });
            let adjusted_monospace = list({
                let mut all_25 = Vec::new();
                let mut each_26 = Each::of(world, &styles).await?;
                while let Some(thing_27) = each_26.next(world).await? {
                    let [part_28, part_29, part_30] = unpack(world, &thing_27).await?;
                    let s = part_28;
                    let l = part_29;
                    let st = part_30;
                    if !(equal(world, &st, &text("MONOSPACE")).await?) {
                        continue;
                    }
                    all_25.push(Val::tuple([
                        world
                            .call(&adjust_heading, "__call__", Args::new([s.clone()]))
                            .await?,
                        op(
                            world,
                            Op::Sub,
                            &world
                                .call(
                                    &adjust_heading,
                                    "__call__",
                                    Args::new([op(world, Op::Add, &s, &l).await?]),
                                )
                                .await?,
                            &world
                                .call(&adjust_heading, "__call__", Args::new([s.clone()]))
                                .await?,
                        )
                        .await?,
                        st.clone(),
                    ]));
                }
                all_25
            });
            styles = op(world, Op::Add, &adjusted_monospace, &heading_styles).await?;
        } else {
            world
                .call(&styles, "extend", Args::new([heading_styles.clone()]))
                .await?;
        }
        let all_matches = list(vec![]);
        let occupied = call(world, "builtins:list", Args::new([code_blocks.clone()])).await?;
        let bounds = list({
            let mut all_31 = Vec::new();
            all_31.push(Val::Int(0));
            all_31.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_32 = Vec::new();
                                let mut each_33 = Each::of(
                                    world,
                                    &call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([code_blocks.clone()]),
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_34) = each_33.next(world).await? {
                                    let block_ = thing_34;
                                    let mut each_35 = Each::of(world, &block_).await?;
                                    while let Some(thing_36) = each_35.next(world).await? {
                                        let b = thing_36;
                                        all_32.push(b.clone());
                                    }
                                }
                                all_32
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_31.push(call(world, "builtins:len", Args::new([text_.clone()])).await?);
            all_31
        });
        let gaps = list({
            let mut all_37 = Vec::new();
            let mut each_38 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:len", Args::new([bounds.clone()])).await?,
                        Val::Int(2),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_39) = each_38.next(world).await? {
                let i = thing_39;
                if !(ordered(
                    world,
                    &item(world, &bounds, &i).await?,
                    &item(world, &bounds, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                {
                    continue;
                }
                all_37.push(Val::tuple([
                    item(world, &bounds, &i).await?,
                    item(world, &bounds, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?,
                ]));
            }
            all_37
        });
        let mut style = Val::None;
        let mut each_40 = Each::of(
            world,
            &world
                .look_up("plugins.platforms.signal.signal_format:_INLINE_PATTERNS")
                .await?,
        )
        .await?;
        while let Some(thing_41) = each_40.next(world).await? {
            let [part_42, part_43] = unpack(world, &thing_41).await?;
            let pattern = part_42;
            style = part_43;
            let mut each_44 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_46 = Vec::new();
                        let mut each_47 = Each::of(world, &gaps).await?;
                        while let Some(thing_48) = each_47.next(world).await? {
                            let [part_49, part_50] = unpack(world, &thing_48).await?;
                            let gs = part_49;
                            let ge = part_50;
                            let mut each_51 = Each::of(
                                world,
                                &world
                                    .call(
                                        &pattern,
                                        "finditer",
                                        Args::new([text_.clone(), gs.clone(), ge.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_52) = each_51.next(world).await? {
                                let m = thing_52;
                                all_46.push(m.clone());
                            }
                        }
                        all_46
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_45) = each_44.next(world).await? {
                match_ = thing_45;
                let [part_53, part_54] = unpack(
                    world,
                    &Val::tuple([
                        world.call(&match_, "start", Args::default()).await?,
                        world.call(&match_, "end", Args::default()).await?,
                    ]),
                )
                .await?;
                ms = part_53;
                me = part_54;
                if !({
                    let mut found_55 = false;
                    let mut each_57 = Each::of(world, &occupied).await?;
                    'search_56: while let Some(thing_58) = each_57.next(world).await? {
                        let [part_59, part_60] = unpack(world, &thing_58).await?;
                        let os = part_59;
                        let oe = part_60;
                        if ((ordered(world, &ms, &oe, std::cmp::Ordering::is_lt).await?)
                            && (ordered(world, &me, &os, std::cmp::Ordering::is_gt).await?))
                        {
                            found_55 = true;
                            break 'search_56;
                        }
                    }
                    found_55
                }) {
                    world
                        .call(
                            &all_matches,
                            "append",
                            Args::new([Val::tuple([
                                ms.clone(),
                                me.clone(),
                                world
                                    .call(&match_, "start", Args::new([Val::Int(1)]))
                                    .await?,
                                world.call(&match_, "end", Args::new([Val::Int(1)])).await?,
                                style.clone(),
                            ])]),
                        )
                        .await?;
                    world
                        .call(
                            &occupied,
                            "append",
                            Args::new([Val::tuple([ms.clone(), me.clone()])]),
                        )
                        .await?;
                }
            }
        }
        world.call(&all_matches, "sort", Args::default()).await?;
        let [part_61, part_62] = unpack(world, &Val::tuple([text(""), Val::Int(0)])).await?;
        let mut result = part_61;
        last_end = part_62;
        let removals = Shared::of(list(vec![]));
        let inline_styles = list(vec![]);
        let mut each_63 = Each::of(world, &all_matches).await?;
        while let Some(thing_64) = each_63.next(world).await? {
            let [part_65, part_66, part_67, part_68, part_69] = unpack(world, &thing_64).await?;
            ms = part_65;
            me = part_66;
            let g1s = part_67;
            let g1e = part_68;
            style = part_69;
            if ordered(world, &g1s, &ms, std::cmp::Ordering::is_gt).await? {
                world
                    .call(
                        &removals.get(),
                        "append",
                        Args::new([Val::tuple([
                            ms.clone(),
                            op(world, Op::Sub, &g1s, &ms).await?,
                        ])]),
                    )
                    .await?;
            }
            if ordered(world, &me, &g1e, std::cmp::Ordering::is_gt).await? {
                world
                    .call(
                        &removals.get(),
                        "append",
                        Args::new([Val::tuple([
                            g1e.clone(),
                            op(world, Op::Sub, &me, &g1e).await?,
                        ])]),
                    )
                    .await?;
            }
            result = change(
                world,
                Op::Add,
                &result,
                &item(
                    world,
                    &text_,
                    &slice(world, last_end.clone(), ms.clone(), Val::None).await?,
                )
                .await?,
            )
            .await?;
            inner = item(
                world,
                &text_,
                &slice(world, g1s.clone(), g1e.clone(), Val::None).await?,
            )
            .await?;
            world
                .call(
                    &inline_styles,
                    "append",
                    Args::new([Val::tuple([
                        call(world, "builtins:len", Args::new([result.clone()])).await?,
                        call(world, "builtins:len", Args::new([inner.clone()])).await?,
                        style.clone(),
                    ])]),
                )
                .await?;
            result = change(world, Op::Add, &result, &inner).await?;
            last_end = me.clone();
        }
        world.call(&removals.get(), "sort", Args::default()).await?;
        let adjust = world.closure(
            "plugins.platforms.signal.signal_format:markdown_to_signal.<locals>._adjust",
            &[],
            markdown_to_signal_adjust,
            vec![Param {
                name: "pos",
                kind: "",
                default: None,
            }],
            &[("removals", &removals)],
        );
        let adjusted_prior = list({
            let mut all_70 = Vec::new();
            let mut each_71 = Each::of(world, &styles).await?;
            while let Some(thing_72) = each_71.next(world).await? {
                let [part_73, part_74, part_75] = unpack(world, &thing_72).await?;
                let start = part_73;
                let length = part_74;
                let style_2 = part_75;
                if !(ordered(
                    world,
                    &world
                        .call(
                            &adjust,
                            "__call__",
                            Args::new([op(world, Op::Add, &start, &length).await?]),
                        )
                        .await?,
                    &world
                        .call(&adjust, "__call__", Args::new([start.clone()]))
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                {
                    continue;
                }
                all_70.push(Val::tuple([
                    world
                        .call(&adjust, "__call__", Args::new([start.clone()]))
                        .await?,
                    op(
                        world,
                        Op::Sub,
                        &world
                            .call(
                                &adjust,
                                "__call__",
                                Args::new([op(world, Op::Add, &start, &length).await?]),
                            )
                            .await?,
                        &world
                            .call(&adjust, "__call__", Args::new([start.clone()]))
                            .await?,
                    )
                    .await?,
                    style_2.clone(),
                ]));
            }
            all_70
        });
        text_ = op(
            world,
            Op::Add,
            &result,
            &item(
                world,
                &text_,
                &slice(world, last_end.clone(), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        let style_strings = list(vec![]);
        let mut u16_start = Val::None;
        let mut u16_len = Val::None;
        let mut each_76 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([op(world, Op::Add, &adjusted_prior, &inline_styles).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_77) = each_76.next(world).await? {
            let [part_78, part_79, part_80] = unpack(world, &thing_77).await?;
            let cp_start = part_78;
            let cp_len = part_79;
            let style_type = part_80;
            if (ordered(world, &Val::Int(0), &cp_start, std::cmp::Ordering::is_le).await?)
                && (ordered(
                    world,
                    &op(world, Op::Add, &cp_start, &cp_len).await?,
                    &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                let [part_81, part_82] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "plugins.platforms.signal.signal_format:_utf16_len",
                            Args::new([item(
                                world,
                                &text_,
                                &slice(world, Val::None, cp_start.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                        call(
                            world,
                            "plugins.platforms.signal.signal_format:_utf16_len",
                            Args::new([item(
                                world,
                                &text_,
                                &slice(
                                    world,
                                    cp_start.clone(),
                                    op(world, Op::Add, &cp_start, &cp_len).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                u16_start = part_81;
                u16_len = part_82;
                world
                    .call(
                        &style_strings,
                        "append",
                        Args::new([{
                            let mut shown_83 = String::new();
                            shown_83 += &shown(world, &u16_start, ' ', "").await?;
                            shown_83.push_str(":");
                            shown_83 += &shown(world, &u16_len, ' ', "").await?;
                            shown_83.push_str(":");
                            shown_83 += &shown(world, &style_type, ' ', "").await?;
                            Val::from(shown_83)
                        }]),
                    )
                    .await?;
            }
        }
        Ok(Val::tuple([text_.clone(), style_strings.clone()]))
    })
}

/// `plugins.platforms.signal.signal_format:markdown_to_signal.<locals>._adjust_heading`
fn markdown_to_signal_adjust_heading(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pos = locals.take("pos");
        let heading_removals = locals.shared("heading_removals");
        let mut shift = Val::Int(0);
        let mut each_1 = Each::of(world, &heading_removals.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let r_pos = part_3;
            let r_len = part_4;
            if ordered(world, &r_pos, &pos, std::cmp::Ordering::is_ge).await? {
                break;
            }
            shift = change(
                world,
                Op::Add,
                &shift,
                &call(
                    world,
                    "builtins:min",
                    Args::new([r_len.clone(), op(world, Op::Sub, &pos, &r_pos).await?]),
                )
                .await?,
            )
            .await?;
        }
        op(world, Op::Sub, &pos, &shift).await
    })
}

/// `plugins.platforms.signal.signal_format:markdown_to_signal.<locals>._adjust`
fn markdown_to_signal_adjust(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pos = locals.take("pos");
        let removals = locals.shared("removals");
        let mut shift = Val::Int(0);
        let mut each_1 = Each::of(world, &removals.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let remove_pos = part_3;
            let remove_len = part_4;
            if ordered(world, &remove_pos, &pos, std::cmp::Ordering::is_ge).await? {
                break;
            }
            shift = change(
                world,
                Op::Add,
                &shift,
                &call(
                    world,
                    "builtins:min",
                    Args::new([
                        remove_len.clone(),
                        op(world, Op::Sub, &pos, &remove_pos).await?,
                    ]),
                )
                .await?,
            )
            .await?;
        }
        op(world, Op::Sub, &pos, &shift).await
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.signal.signal_format:markdown_to_signal",
    markdown_to_signal
)];
