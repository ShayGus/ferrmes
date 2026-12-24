//! `gateway.platforms.helpers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.platforms.helpers:numbered_clarify_choices`
fn numbered_clarify_choices(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let choices = locals.take("choices");
        let max_label_cols = locals.take("max_label_cols");
        let escape = locals.take("escape");
        let max_chars = locals.take("max_chars");
        let len_fn = locals.take("len_fn");
        let texts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &choices).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let c = thing_3;
                all_1.push(
                    world
                        .call(
                            &call(world, "builtins:str", Args::new([c.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        });
        if {
            let mut found_4 = true;
            let mut each_6 = Each::of(world, &texts).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let t = thing_7;
                if !(ordered(
                    world,
                    &call(
                        world,
                        "gateway.platforms.helpers:display_width",
                        Args::new([t.clone()]),
                    )
                    .await?,
                    &max_label_cols,
                    std::cmp::Ordering::is_le,
                )
                .await?)
                {
                    found_4 = false;
                    break 'search_5;
                }
            }
            found_4
        } {
            return Ok(Val::None);
        }
        let esc = Shared::of({
            let first_8 = escape.clone();
            if world.is_true(&first_8).await? {
                first_8
            } else {
                world.closure(
                    "gateway.platforms.helpers:numbered_clarify_choices.<locals>.<lambda>",
                    &[],
                    numbered_clarify_choices_lambda,
                    vec![Param {
                        name: "s",
                        kind: "",
                        default: None,
                    }],
                    &[],
                )
            }
        });
        let render = world.closure(
            "gateway.platforms.helpers:numbered_clarify_choices.<locals>._render",
            &[],
            numbered_clarify_choices_render,
            vec![Param {
                name: "items",
                kind: "",
                default: None,
            }],
            &[("esc", &esc)],
        );
        let [part_9, part_10] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&render, "__call__", Args::new([texts.clone()]))
                    .await?,
                call(
                    world,
                    "builtins:max",
                    Args::new([call(
                        world,
                        "builtins:map",
                        Args::new([world.name("builtins:len")?, texts.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut out = part_9;
        let mut each = part_10;
        let prefix = list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(world, &texts).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let a = thing_13;
                all_11.push(list({
                    let mut all_14 = Vec::new();
                    let mut each_15 = Each::of(world, &texts).await?;
                    while let Some(thing_16) = each_15.next(world).await? {
                        let b = thing_16;
                        all_14.push(
                            call(
                                world,
                                "builtins:len",
                                Args::new([call(
                                    world,
                                    "posixpath:commonprefix",
                                    Args::new([list(vec![a.clone(), b.clone()])]),
                                )
                                .await?]),
                            )
                            .await?,
                        );
                    }
                    all_14
                }));
            }
            all_11
        });
        while !max_chars.is_none()
            && (ordered(
                world,
                &world
                    .call(&len_fn, "__call__", Args::new([out.clone()]))
                    .await?,
                &max_chars,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            && (ordered(world, &each, &Val::Int(1), std::cmp::Ordering::is_gt).await?)
        {
            each = {
                let first_17 = call(
                    world,
                    "builtins:min",
                    Args::new([
                        op(world, Op::Sub, &each, &Val::Int(1)).await?,
                        op(
                            world,
                            Op::Floor,
                            &op(world, Op::Mul, &each, &Val::Int(4)).await?,
                            &Val::Int(5),
                        )
                        .await?,
                    ]),
                )
                .await?;
                if world.is_true(&first_17).await? {
                    first_17
                } else {
                    Val::Int(1)
                }
            };
            out = world
                .call(
                    &render,
                    "__call__",
                    Args::new([call(
                        world,
                        "gateway.platforms.helpers:_distinct_shortenings",
                        Args::new([texts.clone(), each.clone(), prefix.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(out.clone())
    })
}

/// `gateway.platforms.helpers:numbered_clarify_choices.<locals>.<lambda>`
fn numbered_clarify_choices_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let s = locals.take("s");
        Ok(s.clone())
    })
}

/// `gateway.platforms.helpers:numbered_clarify_choices.<locals>._render`
fn numbered_clarify_choices_render(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let esc = locals.shared("esc");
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
                            "builtins:enumerate",
                            Args::new([items.clone()]).with("start", Val::Int(1)),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let i = part_4;
                        let t = part_5;
                        all_1.push({
                            let mut shown_6 = String::new();
                            shown_6 += &shown(world, &i, ' ', "").await?;
                            shown_6.push_str(". ");
                            shown_6 += &shown(
                                world,
                                &world
                                    .call(&esc.get(), "__call__", Args::new([t.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_6)
                        });
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `gateway.platforms.helpers:clarify_text_with_choices`
fn clarify_text_with_choices(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let head = locals.take("head");
        let choices = locals.take("choices");
        let limit = locals.take("limit");
        let max_label_cols = locals.take("max_label_cols");
        let escape = locals.take("escape");
        let len_fn = locals.take("len_fn");
        if call(
            world,
            "gateway.platforms.helpers:numbered_clarify_choices",
            Args::new([choices.clone()]).with("max_label_cols", max_label_cols.clone()),
        )
        .await?
        .is_none()
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "gateway.platforms.helpers:_clip_text",
                    Args::new([head.clone(), limit.clone(), len_fn.clone()]),
                )
                .await?,
                Val::Bool(false),
            ]));
        }
        let room = call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &op(world, Op::Sub, &limit, &Val::Int(2)).await?,
                    &world
                        .call(&len_fn, "__call__", Args::new([head.clone()]))
                        .await?,
                )
                .await?,
                op(world, Op::Floor, &limit, &Val::Int(2)).await?,
            ]),
        )
        .await?;
        let listed = call(
            world,
            "gateway.platforms.helpers:numbered_clarify_choices",
            Args::new([choices.clone()])
                .with("max_label_cols", Val::Int(0))
                .with("escape", escape.clone())
                .with("max_chars", room.clone())
                .with("len_fn", len_fn.clone()),
        )
        .await?;
        Ok(Val::tuple([
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "gateway.platforms.helpers:_clip_text",
                        Args::new([
                            head.clone(),
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Int(0),
                                    op(
                                        world,
                                        Op::Sub,
                                        &op(world, Op::Sub, &limit, &Val::Int(2)).await?,
                                        &world
                                            .call(&len_fn, "__call__", Args::new([listed.clone()]))
                                            .await?,
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                            len_fn.clone(),
                        ]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\n\n");
                shown_1 += &shown(world, &listed, ' ', "").await?;
                Val::from(shown_1)
            },
            Val::Bool(true),
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.platforms.helpers:numbered_clarify_choices",
        numbered_clarify_choices
    ),
    code!(
        "gateway.platforms.helpers:clarify_text_with_choices",
        clarify_text_with_choices
    ),
];
