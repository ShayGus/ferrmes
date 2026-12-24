//! `hermes_cli.blueprint_cmd` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.blueprint_cmd:_resolve_origin`
fn resolve_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let explicit = locals.take("explicit");
        if !explicit.is_none() {
            return Ok(explicit.clone());
        }
        let mut done_1 = block(async {
            let get_session_env = world
                .look_up("gateway.session_context:get_session_env")
                .await?;
            let platform = world
                .call(
                    &get_session_env,
                    "__call__",
                    Args::new([text("HERMES_SESSION_PLATFORM")]),
                )
                .await?;
            let chat_id = world
                .call(
                    &get_session_env,
                    "__call__",
                    Args::new([text("HERMES_SESSION_CHAT_ID")]),
                )
                .await?;
            if world.is_true(&platform).await? && world.is_true(&chat_id).await? {
                return Ok(Flow::Return({
                    let new_2 = NewDict::default();
                    new_2.put(text("platform"), platform.clone());
                    new_2.put(text("chat_id"), chat_id.clone());
                    new_2.put(text("chat_name"), {
                        let first_3 = world
                            .call(
                                &get_session_env,
                                "__call__",
                                Args::new([text("HERMES_SESSION_CHAT_NAME")]),
                            )
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::None
                        }
                    });
                    new_2.put(text("thread_id"), {
                        let first_4 = world
                            .call(
                                &get_session_env,
                                "__call__",
                                Args::new([text("HERMES_SESSION_THREAD_ID")]),
                            )
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::None
                        }
                    });
                    new_2.done()
                }));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.blueprint_cmd:_parse_kv`
fn parse_kv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tokens = locals.take("tokens");
        let values = NewDict::default().done();
        let leftovers = list(vec![]);
        let mut each_1 = Each::of(world, &tokens).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let tok = thing_2;
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(&tok, "partition", Args::new([text("=")]))
                    .await?,
            )
            .await?;
            let k = part_3;
            let sep = part_4;
            let v = part_5;
            if world.is_true(&sep).await?
                && world
                    .is_true(&world.call(&k, "strip", Args::default()).await?)
                    .await?
            {
                let new_6 = world.call(&v, "strip", Args::default()).await?;
                put_item(
                    world,
                    &values,
                    &world.call(&k, "strip", Args::default()).await?,
                    new_6,
                )
                .await?;
            } else {
                world
                    .call(&leftovers, "append", Args::new([tok.clone()]))
                    .await?;
            }
        }
        Ok(Val::tuple([values.clone(), leftovers.clone()]))
    })
}

/// `hermes_cli.blueprint_cmd:_pick`
fn pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidates = locals.take("candidates");
        if equal(
            world,
            &call(world, "builtins:len", Args::new([candidates.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            return Ok(Val::tuple([
                item(world, &candidates, &Val::Int(0)).await?,
                list(vec![]),
            ]));
        }
        if world.is_true(&candidates).await? {
            return Ok(Val::tuple([Val::None, candidates.clone()]));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.blueprint_cmd:match_blueprint`
fn match_blueprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        let list_blueprints = world
            .look_up("cron.blueprint_catalog:list_blueprints")
            .await?;
        let q = Shared::of(
            world
                .call(
                    &world
                        .call(
                            &{
                                let first_1 = query.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        );
        if !world.is_true(&q.get()).await? {
            return Ok(Val::tuple([Val::None, list(vec![])]));
        }
        let catalog = Shared::of(
            world
                .call(&list_blueprints, "__call__", Args::default())
                .await?,
        );
        let by_key = Shared::of({
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(world, &catalog.get()).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                new_2.put(
                    world
                        .call(&world.get(&r, "key").await?, "lower", Args::default())
                        .await?,
                    r.clone(),
                );
            }
            new_2.done()
        });
        let exact = world
            .call(&by_key.get(), "get", Args::new([q.get()]))
            .await?;
        if !exact.is_none() {
            return Ok(Val::tuple([exact.clone(), list(vec![])]));
        }
        let keys = Shared::of(world.closure(
            "hermes_cli.blueprint_cmd:match_blueprint.<locals>._keys",
            &[],
            match_blueprint_keys,
            vec![Param {
                name: "r",
                kind: "",
                default: None,
            }],
            &[],
        ));
        let passes = Val::tuple([
            world.closure(
                "hermes_cli.blueprint_cmd:match_blueprint.<locals>.<lambda>",
                &[],
                match_blueprint_lambda,
                vec![],
                &[("_keys", &keys), ("catalog", &catalog), ("q", &q)],
            ),
            world.closure(
                "hermes_cli.blueprint_cmd:match_blueprint.<locals>.<lambda>",
                &[],
                match_blueprint_lambda_2,
                vec![],
                &[("catalog", &catalog), ("q", &q)],
            ),
            world.closure(
                "hermes_cli.blueprint_cmd:match_blueprint.<locals>.<lambda>",
                &[],
                match_blueprint_lambda_3,
                vec![],
                &[("by_key", &by_key), ("q", &q)],
            ),
        ]);
        let mut each_5 = Each::of(world, &passes).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let candidates = thing_6;
            let picked = call(
                world,
                "hermes_cli.blueprint_cmd:_pick",
                Args::new([world.call(&candidates, "__call__", Args::default()).await?]),
            )
            .await?;
            if !picked.is_none() {
                return Ok(picked.clone());
            }
        }
        Ok(Val::tuple([Val::None, list(vec![])]))
    })
}

/// `hermes_cli.blueprint_cmd:match_blueprint.<locals>._keys`
fn match_blueprint_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        Ok(Val::tuple([
            world
                .call(&world.get(&r, "key").await?, "lower", Args::default())
                .await?,
            item(
                world,
                &world
                    .call(
                        &world
                            .call(&world.get(&r, "key").await?, "lower", Args::default())
                            .await?,
                        "rpartition",
                        Args::new([text(":")]),
                    )
                    .await?,
                &Val::Int(2),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.blueprint_cmd:match_blueprint.<locals>.<lambda>`
fn match_blueprint_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = locals.shared("_keys");
        let catalog = locals.shared("catalog");
        let q = locals.shared("q");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &catalog.get()).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !({
                    let mut found_4 = false;
                    let mut each_6 = Each::of(
                        world,
                        &world
                            .call(&keys.get(), "__call__", Args::new([r.clone()]))
                            .await?,
                    )
                    .await?;
                    'search_5: while let Some(thing_7) = each_6.next(world).await? {
                        let k = thing_7;
                        if world
                            .is_true(&world.call(&k, "startswith", Args::new([q.get()])).await?)
                            .await?
                        {
                            found_4 = true;
                            break 'search_5;
                        }
                    }
                    found_4
                } || {
                    let mut found_8 = false;
                    let mut each_10 = Each::of(
                        world,
                        &world
                            .call(&world.get(&r, "title").await?, "split", Args::default())
                            .await?,
                    )
                    .await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let w = thing_11;
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &world.call(&w, "lower", Args::default()).await?,
                                        "startswith",
                                        Args::new([q.get()]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            found_8 = true;
                            break 'search_9;
                        }
                    }
                    found_8
                }) {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.blueprint_cmd:match_blueprint.<locals>.<lambda>`
fn match_blueprint_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let catalog = locals.shared("catalog");
        let q = locals.shared("q");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &catalog.get()).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !((contains(
                    world,
                    &world
                        .call(&world.get(&r, "key").await?, "lower", Args::default())
                        .await?,
                    &q.get(),
                )
                .await?)
                    || (contains(
                        world,
                        &world
                            .call(&world.get(&r, "title").await?, "lower", Args::default())
                            .await?,
                        &q.get(),
                    )
                    .await?)
                    || (contains(
                        world,
                        &world
                            .call(
                                &world.get(&r, "description").await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &q.get(),
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.blueprint_cmd:match_blueprint.<locals>.<lambda>`
fn match_blueprint_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let by_key = locals.shared("by_key");
        let q = locals.shared("q");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "difflib:get_close_matches",
                    Args::new([
                        q.get(),
                        call(world, "builtins:list", Args::new([by_key.get()])).await?,
                    ])
                    .with("n", Val::Int(3))
                    .with("cutoff", Val::Float(0.6)),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k = thing_3;
                all_1.push(item(world, &by_key.get(), &k).await?);
            }
            all_1
        }))
    })
}

/// `hermes_cli.blueprint_cmd:_humanize_schedule`
fn humanize_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blueprint = locals.take("blueprint");
        let h = world
            .look_up("cron.blueprint_catalog:_humanize_schedule")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&h, "__call__", Args::new([blueprint.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("on a schedule")));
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

/// `hermes_cli.blueprint_cmd:build_blueprint_seed`
fn build_blueprint_seed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blueprint = locals.take("blueprint");
        let weekday_presets = world
            .look_up("cron.blueprint_catalog:WEEKDAY_PRESETS")
            .await?;
        let lines = list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("Set up the '");
                shown_1 += &shown(world, &world.get(&blueprint, "title").await?, ' ', "").await?;
                shown_1.push_str("' automation for me (automation blueprint '");
                shown_1 += &shown(world, &world.get(&blueprint, "key").await?, ' ', "").await?;
                shown_1.push_str("'). ");
                shown_1 +=
                    &shown(world, &world.get(&blueprint, "description").await?, ' ', "").await?;
                Val::from(shown_1)
            },
            text(""),
            text(
                "Ask me for each of these, one at a time, offering the default in brackets if I don't have a preference:",
            ),
        ]);
        let mut each_2 = Each::of(world, &world.get(&blueprint, "slots").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let s = thing_3;
            let bits = list(vec![{
                let mut shown_4 = String::new();
                shown_4.push_str("- ");
                shown_4 += &shown(world, &world.get(&s, "label").await?, ' ', "").await?;
                shown_4.push_str(" (");
                shown_4 += &shown(world, &world.get(&s, "name").await?, ' ', "").await?;
                shown_4.push_str(")");
                Val::from(shown_4)
            }]);
            if world.is_true(&world.get(&s, "options").await?).await? {
                world
                    .call(
                        &bits,
                        "append",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str(" — one of: ");
                            shown_5 += &shown(
                                world,
                                &world
                                    .call(
                                        &text(", "),
                                        "join",
                                        Args::new([call(
                                            world,
                                            "builtins:map",
                                            Args::new([
                                                world.name("builtins:str")?,
                                                world.get(&s, "options").await?,
                                            ]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
            }
            if !contains(
                world,
                &Val::tuple([Val::None, text("")]),
                &world.get(&s, "default").await?,
            )
            .await?
            {
                world
                    .call(
                        &bits,
                        "append",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str(" [default: ");
                            shown_6 +=
                                &shown(world, &world.get(&s, "default").await?, ' ', "").await?;
                            shown_6.push_str("]");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
            }
            if world.is_true(&world.get(&s, "optional").await?).await? {
                world
                    .call(&bits, "append", Args::new([text(" (optional)")]))
                    .await?;
            }
            if world.is_true(&world.get(&s, "help").await?).await? {
                world
                    .call(
                        &bits,
                        "append",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str(" — ");
                            shown_7 +=
                                &shown(world, &world.get(&s, "help").await?, ' ', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
            }
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world
                        .call(&text(""), "join", Args::new([bits.clone()]))
                        .await?]),
                )
                .await?;
        }
        world.call(&lines, "append", Args::new([text("")])).await?;
        let create_options = if world
            .is_true(&world.get(&blueprint, "skills").await?)
            .await?
        {
            {
                let mut shown_8 = String::new();
                shown_8.push_str(" Include skills=");
                shown_8 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&blueprint, "skills").await?]),
                    )
                    .await?,
                    'r',
                    "",
                )
                .await?;
                shown_8.push_str(" in the create call.");
                Val::from(shown_8)
            }
        } else {
            text("")
        };
        world.call(&lines, "append", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("Once you have my answers, create the job by calling the cronjob tool with action='create'. Build the schedule as a cron expression from this template: `");
shown_9 += &shown(world, &world.get(&blueprint, "schedule_template").await?, ' ', "").await?;
shown_9.push_str("` (fill {minute}/{hour} from the chosen time, {dow} from the weekday choice using ");
shown_9 += &shown(world, &call(world, "builtins:dict", Args::new([weekday_presets.clone()])).await?, ' ', "").await?;
shown_9.push_str(", {interval_min} from any interval). Use this exact prompt for the job (substituting my answers into any {slot} placeholders): \"");
shown_9 += &shown(world, &world.get(&blueprint, "prompt_template").await?, ' ', "").await?;
shown_9.push_str("\".");
shown_9 += &shown(world, &create_options, ' ', "").await?;
shown_9.push_str(" Confirm the schedule and what it will do before you create it.");
Val::from(shown_9) }])).await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `hermes_cli.blueprint_cmd:_fmt_catalog`
fn fmt_catalog(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let list_blueprints = world
            .look_up("cron.blueprint_catalog:list_blueprints")
            .await?;
        let lines = list(vec![text(
            "Automation Blueprints — `/blueprint <name>` and I'll ask you what I need:\n",
        )]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(&list_blueprints, "__call__", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let r = thing_2;
            let source = if world.is_true(&world.get(&r, "plugin").await?).await? {
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str(" (plugin: ");
                    shown_3 += &shown(world, &world.get(&r, "plugin").await?, ' ', "").await?;
                    shown_3.push_str(")");
                    Val::from(shown_3)
                }
            } else {
                text("")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("  • ");
                        shown_4 += &shown(world, &world.get(&r, "key").await?, ' ', "").await?;
                        shown_4.push_str(" — ");
                        shown_4 += &shown(world, &world.get(&r, "title").await?, ' ', "").await?;
                        shown_4 += &shown(world, &source, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("    ");
                        shown_5 +=
                            &shown(world, &world.get(&r, "description").await?, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        world.call(&lines, "append", Args::new([text("\nTip: `/blueprint <name>` walks you through it. Power users can pass values inline, e.g. `/blueprint morning-brief time=08:00`.")])).await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `hermes_cli.blueprint_cmd:_fmt_candidates`
fn fmt_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        let candidates = locals.take("candidates");
        let lines = list(vec![{
            let mut shown_1 = String::new();
            shown_1.push_str("'");
            shown_1 += &shown(world, &query, ' ', "").await?;
            shown_1.push_str("' matches several blueprints — which one?\n");
            Val::from(shown_1)
        }]);
        world
            .call(
                &lines,
                "extend",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &candidates).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let r = thing_4;
                        all_2.push({
                            let mut shown_5 = String::new();
                            shown_5.push_str("  • ");
                            shown_5 += &shown(world, &world.get(&r, "key").await?, ' ', "").await?;
                            shown_5.push_str(" — ");
                            shown_5 +=
                                &shown(world, &world.get(&r, "title").await?, ' ', "").await?;
                            Val::from(shown_5)
                        });
                    }
                    all_2
                })]),
            )
            .await?;
        world
            .call(
                &lines,
                "append",
                Args::new([text(
                    "\nRun `/blueprint <name>` with one of the names above.",
                )]),
            )
            .await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `hermes_cli.blueprint_cmd:_fmt_no_match`
fn fmt_no_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        let list_blueprints = world
            .look_up("cron.blueprint_catalog:list_blueprints")
            .await?;
        let close = call(
            world,
            "difflib:get_close_matches",
            Args::new([
                world
                    .call(
                        &{
                            let first_1 = query.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "lower",
                        Args::default(),
                    )
                    .await?,
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .call(&list_blueprints, "__call__", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let r = thing_4;
                        all_2.push(world.get(&r, "key").await?);
                    }
                    all_2
                }),
            ])
            .with("n", Val::Int(3))
            .with("cutoff", Val::Float(0.4)),
        )
        .await?;
        let mut msg = {
            let mut shown_5 = String::new();
            shown_5.push_str("No automation blueprint matches '");
            shown_5 += &shown(world, &query, ' ', "").await?;
            shown_5.push_str("'.");
            Val::from(shown_5)
        };
        if world.is_true(&close).await? {
            msg = change(
                world,
                Op::Add,
                &msg,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text(" Did you mean: "),
                        &world
                            .call(&text(", "), "join", Args::new([close.clone()]))
                            .await?,
                    )
                    .await?,
                    &text("?"),
                )
                .await?,
            )
            .await?;
        }
        op(
            world,
            Op::Add,
            &msg,
            &text(" Run /blueprint to see the catalog."),
        )
        .await
    })
}

/// `hermes_cli.blueprint_cmd:_manage_hint`
fn manage_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        Ok(if equal(world, &surface, &text("cli")).await? {
            text("Manage it with /cron.")
        } else {
            text("Ask me to list, pause, or remove it any time.")
        })
    })
}

/// `hermes_cli.blueprint_cmd:handle_blueprint_command`
fn handle_blueprint_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let origin = locals.take("origin");
        let surface = locals.take("surface");
        let mut fill_blueprint = Val::None;
        let mut blueprintfillerror = Val::None;
        let mut e = Val::None;
        let mut done_1 = block(async {
            fill_blueprint = world
                .look_up("cron.blueprint_catalog:fill_blueprint")
                .await?;
            blueprintfillerror = world
                .look_up("cron.blueprint_catalog:BlueprintFillError")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.blueprint_cmd:logger").await?,
                            "debug",
                            Args::new([text("blueprint catalog import failed: %s"), e.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                            Args::new([text(
                                "Automation Blueprints are unavailable in this build.",
                            )]),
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
        let mut tokens = Val::None;
        let mut done_3 = block(async {
            tokens = call(
                world,
                "shlex:split",
                Args::new([{
                    let first_4 = args_.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                done_3 = block(async {
                    tokens = world
                        .call(
                            &{
                                let first_6 = args_.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            },
                            "split",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&tokens).await? {
            return call(
                world,
                "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                Args::new([call(
                    world,
                    "hermes_cli.blueprint_cmd:_fmt_catalog",
                    Args::default(),
                )
                .await?]),
            )
            .await;
        }
        let query = item(world, &tokens, &Val::Int(0)).await?;
        let [part_7, part_8] = unpack(
            world,
            &call(
                world,
                "hermes_cli.blueprint_cmd:_parse_kv",
                Args::new([item(
                    world,
                    &tokens,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        let values = part_7;
        let _leftover = part_8;
        let [part_9, part_10] = unpack(
            world,
            &call(
                world,
                "hermes_cli.blueprint_cmd:match_blueprint",
                Args::new([query.clone()]),
            )
            .await?,
        )
        .await?;
        let blueprint = part_9;
        let candidates = part_10;
        if blueprint.is_none() {
            return call(
                world,
                "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                Args::new([if world.is_true(&candidates).await? {
                    call(
                        world,
                        "hermes_cli.blueprint_cmd:_fmt_candidates",
                        Args::new([query.clone(), candidates.clone()]),
                    )
                    .await?
                } else {
                    call(
                        world,
                        "hermes_cli.blueprint_cmd:_fmt_no_match",
                        Args::new([query.clone()]),
                    )
                    .await?
                }]),
            )
            .await;
        }
        if !world.is_true(&values).await? {
            let text_ = {
                let mut shown_11 = String::new();
                shown_11.push_str("Setting up '");
                shown_11 += &shown(world, &world.get(&blueprint, "title").await?, ' ', "").await?;
                shown_11.push_str("' (");
                shown_11 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.blueprint_cmd:_humanize_schedule",
                        Args::new([blueprint.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_11.push_str("). I'll ask you a couple of things…");
                Val::from(shown_11)
            };
            return call(
                world,
                "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                Args::new([text_.clone()]).with(
                    "agent_seed",
                    call(
                        world,
                        "hermes_cli.blueprint_cmd:build_blueprint_seed",
                        Args::new([blueprint.clone()]),
                    )
                    .await?,
                ),
            )
            .await;
        }
        let mut spec = Val::None;
        let mut done_12 = block(async {
            spec = world
                .call(
                    &fill_blueprint,
                    "__call__",
                    Args::new([blueprint.clone(), values.clone()]).with(
                        "origin",
                        call(
                            world,
                            "hermes_cli.blueprint_cmd:_resolve_origin",
                            Args::new([origin.clone()]),
                        )
                        .await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_12 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &blueprintfillerror).await? {
                e = Val::from(error_13.clone());
                done_12 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                            Args::new([{
                                let mut shown_14 = String::new();
                                shown_14.push_str("Can't set up '");
                                shown_14 +=
                                    &shown(world, &world.get(&blueprint, "title").await?, ' ', "")
                                        .await?;
                                shown_14.push_str("': ");
                                shown_14 += &shown(world, &e, ' ', "").await?;
                                shown_14.push_str("\nOr just run /blueprint ");
                                shown_14 +=
                                    &shown(world, &world.get(&blueprint, "key").await?, ' ', "")
                                        .await?;
                                shown_14.push_str(" and I'll ask you for the values.");
                                Val::from(shown_14)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_12? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let normalize_deliver_param = world
            .look_up("cron.job_args:_normalize_deliver_param")
            .await?;
        let validate_bot_chat_deliver = world
            .look_up("cron.job_args:_validate_bot_chat_deliver")
            .await?;
        let scan_cron_prompt = world.look_up("cron.prompt_scan:_scan_cron_prompt").await?;
        let guard_error = {
            let first_15 = world
                .call(
                    &scan_cron_prompt,
                    "__call__",
                    Args::new([item(world, &spec, &text("prompt")).await?]),
                )
                .await?;
            if world.is_true(&first_15).await? {
                first_15
            } else {
                world
                    .call(
                        &validate_bot_chat_deliver,
                        "__call__",
                        Args::new([world
                            .call(
                                &normalize_deliver_param,
                                "__call__",
                                Args::new([world
                                    .call(&spec, "get", Args::new([text("deliver")]))
                                    .await?]),
                            )
                            .await?]),
                    )
                    .await?
            }
        };
        if world.is_true(&guard_error).await? {
            return call(
                world,
                "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                Args::new([{
                    let mut shown_16 = String::new();
                    shown_16.push_str("Can't set up '");
                    shown_16 +=
                        &shown(world, &world.get(&blueprint, "title").await?, ' ', "").await?;
                    shown_16.push_str("': ");
                    shown_16 += &shown(world, &guard_error, ' ', "").await?;
                    Val::from(shown_16)
                }]),
            )
            .await;
        }
        let mut cronschedulerregistrationerror = Val::None;
        let mut job = Val::None;
        let mut done_17 = block(async {
            cronschedulerregistrationerror = world
                .look_up("cron.scheduler:CronSchedulerRegistrationError")
                .await?;
            let create_job_with_scheduler_registration = world
                .look_up("cron.scheduler:create_job_with_scheduler_registration")
                .await?;
            job = world
                .call(
                    &create_job_with_scheduler_registration,
                    "__call__",
                    Args::default().all_named(&spec, world).await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_18) = &done_17 {
            let error_18 = error_18.clone();
            if takes(world, &error_18, &cronschedulerregistrationerror).await? {
                e = Val::from(error_18.clone());
                done_17 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                            Args::new([world.call(&e, "user_message", Args::default()).await?]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_18.clone());
                done_17 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.blueprint_cmd:logger").await?,
                            "debug",
                            Args::new([text("blueprint create_job failed: %s"), e.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.blueprint_cmd:BlueprintCommandResult",
                            Args::new([{
                                let mut shown_19 = String::new();
                                shown_19.push_str("Failed to create the job: ");
                                shown_19 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_19)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_17? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let sched = {
            let first_20 = world
                .call(&job, "get", Args::new([text("schedule_display")]))
                .await?;
            if world.is_true(&first_20).await? {
                first_20
            } else {
                world
                    .call(&spec, "get", Args::new([text("schedule"), text("")]))
                    .await?
            }
        };
        call(
            world,
            "hermes_cli.blueprint_cmd:BlueprintCommandResult",
            Args::new([op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_21 = String::new();
                        shown_21.push_str("Scheduled '");
                        shown_21 +=
                            &shown(world, &world.get(&blueprint, "title").await?, ' ', "").await?;
                        shown_21.push_str("'");
                        Val::from(shown_21)
                    },
                    &if world.is_true(&sched).await? {
                        {
                            let mut shown_22 = String::new();
                            shown_22.push_str(" (");
                            shown_22 += &shown(world, &sched, ' ', "").await?;
                            shown_22.push_str(")");
                            Val::from(shown_22)
                        }
                    } else {
                        text("")
                    },
                )
                .await?,
                &{
                    let mut shown_23 = String::new();
                    shown_23.push_str(", delivering to ");
                    shown_23 += &shown(
                        world,
                        &world
                            .call(&spec, "get", Args::new([text("deliver"), text("origin")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_23.push_str(". ");
                    shown_23 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.blueprint_cmd:_manage_hint",
                            Args::new([surface.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_23)
                },
            )
            .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.blueprint_cmd:_resolve_origin", resolve_origin),
    code!("hermes_cli.blueprint_cmd:_parse_kv", parse_kv),
    code!("hermes_cli.blueprint_cmd:_pick", pick),
    code!("hermes_cli.blueprint_cmd:match_blueprint", match_blueprint),
    code!(
        "hermes_cli.blueprint_cmd:_humanize_schedule",
        humanize_schedule
    ),
    code!(
        "hermes_cli.blueprint_cmd:build_blueprint_seed",
        build_blueprint_seed
    ),
    code!("hermes_cli.blueprint_cmd:_fmt_catalog", fmt_catalog),
    code!("hermes_cli.blueprint_cmd:_fmt_candidates", fmt_candidates),
    code!("hermes_cli.blueprint_cmd:_fmt_no_match", fmt_no_match),
    code!("hermes_cli.blueprint_cmd:_manage_hint", manage_hint),
    code!(
        "hermes_cli.blueprint_cmd:handle_blueprint_command",
        handle_blueprint_command
    ),
];
