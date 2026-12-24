//! `hermes_cli.suggestions_cmd` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.suggestions_cmd:_fmt_pending`
fn fmt_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pending = locals.take("pending");
        if !world.is_true(&pending).await? {
            return Ok(text(
                "No suggested automations right now.\nTry `/suggestions catalog` to see the curated starter set, or install a blueprint skill to get one.",
            ));
        }
        let lines = list(vec![text(
            "Suggested automations — `/suggestions accept N` or `dismiss N`:\n",
        )]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([pending.clone(), Val::Int(1)]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let s = part_4;
            let sched = world
                .call(
                    &{
                        let first_5 = world
                            .call(
                                &s,
                                "get",
                                Args::new([text("job_spec"), NewDict::default().done()]),
                            )
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("schedule"), text("?")]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("  ");
                        shown_6 += &shown(world, &i, ' ', "").await?;
                        shown_6.push_str(". ");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(&s, "get", Args::new([text("title"), text("(untitled)")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str("  [");
                        shown_6 += &shown(world, &sched, ' ', "").await?;
                        shown_6.push_str("]  (");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(&s, "get", Args::new([text("source"), text("?")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            let desc = world
                .call(
                    &world
                        .call(&s, "get", Args::new([text("description"), text("")]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&desc).await? {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("     ");
                            shown_7 += &shown(world, &desc, ' ', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
            }
        }
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `hermes_cli.suggestions_cmd:_resolve_origin`
fn resolve_origin(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let origin_from_env = world.look_up("cron.job_args:_origin_from_env").await?;
            return Ok(Flow::Return(
                world
                    .call(&origin_from_env, "__call__", Args::default())
                    .await?,
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.suggestions_cmd:_accept`
fn accept(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let rest = locals.take("rest");
        let origin = locals.take("origin");
        let surface = locals.take("surface");
        if !world.is_true(&rest).await? {
            return Ok(text("Usage: /suggestions accept <number|id>"));
        }
        let cronschedulerregistrationerror = world
            .look_up("cron.scheduler:CronSchedulerRegistrationError")
            .await?;
        let mut job = Val::None;
        let mut done_1 = block(async {
            job = world
                .call(
                    &store,
                    "accept_suggestion",
                    Args::new([rest.clone()]).with("origin", origin.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &cronschedulerregistrationerror).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world.call(&e, "user_message", Args::default()).await?,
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
        if job.is_none() {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("No pending suggestion matches '");
                shown_3 += &shown(world, &rest, ' ', "").await?;
                shown_3.push_str("'. Run /suggestions to list them.");
                Val::from(shown_3)
            });
        }
        let sched = {
            let first_5 = world
                .call(&job, "get", Args::new([text("schedule_display")]))
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                world
                    .call(
                        &{
                            let first_4 = world
                                .call(
                                    &job,
                                    "get",
                                    Args::new([text("job_spec"), NewDict::default().done()]),
                                )
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("schedule"), text("")]),
                    )
                    .await?
            }
        };
        let name = world
            .call(&job, "get", Args::new([text("name"), text("automation")]))
            .await?;
        let manage = if equal(world, &surface, &text("cli")).await? {
            text("Manage it with /cron.")
        } else {
            text("Ask me to list, pause, or remove it any time.")
        };
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &{
                    let mut shown_6 = String::new();
                    shown_6.push_str("Scheduled '");
                    shown_6 += &shown(world, &name, ' ', "").await?;
                    shown_6.push_str("'");
                    Val::from(shown_6)
                },
                &if world.is_true(&sched).await? {
                    {
                        let mut shown_7 = String::new();
                        shown_7.push_str(" (");
                        shown_7 += &shown(world, &sched, ' ', "").await?;
                        shown_7.push_str(")");
                        Val::from(shown_7)
                    }
                } else {
                    text("")
                },
            )
            .await?,
            &{
                let mut shown_8 = String::new();
                shown_8.push_str(". ");
                shown_8 += &shown(world, &manage, ' ', "").await?;
                Val::from(shown_8)
            },
        )
        .await
    })
}

/// `hermes_cli.suggestions_cmd:_dismiss`
fn dismiss(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let rest = locals.take("rest");
        if !world.is_true(&rest).await? {
            return Ok(text("Usage: /suggestions dismiss <number|id>"));
        }
        if world
            .is_true(
                &world
                    .call(&store, "dismiss_suggestion", Args::new([rest.clone()]))
                    .await?,
            )
            .await?
        {
            return Ok(text("Dismissed. Won't suggest that again."));
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("No pending suggestion matches '");
            shown_1 += &shown(world, &rest, ' ', "").await?;
            shown_1.push_str("'.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.suggestions_cmd:_catalog`
fn catalog(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut created = Val::None;
        let mut done_1 = block(async {
            let seed_catalog_suggestions = world
                .look_up("cron.suggestion_catalog:seed_catalog_suggestions")
                .await?;
            created = world
                .call(&seed_catalog_suggestions, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.suggestions_cmd:logger").await?,
                            "debug",
                            Args::new([text("catalog seed failed: %s"), e.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(text("Couldn't load the catalog.")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&created).await? {
            return Ok(text(
                "No new catalog automations to add (already offered, dismissed, or your suggestion list is full). Run /suggestions to see pending.",
            ));
        }
        let added = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &created).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let c = thing_5;
                        all_3.push(
                            world
                                .call(&c, "get", Args::new([text("title"), text("?")]))
                                .await?,
                        );
                    }
                    all_3
                })]),
            )
            .await?;
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str("Added ");
            shown_6 += &shown(
                world,
                &call(world, "builtins:len", Args::new([created.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(" suggestion(s): ");
            shown_6 += &shown(world, &added, ' ', "").await?;
            shown_6.push_str(".\nRun /suggestions to review.");
            Val::from(shown_6)
        })
    })
}

/// `hermes_cli.suggestions_cmd:_clear`
fn clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Cleared ");
            shown_1 += &shown(
                world,
                &world
                    .call(&store, "clear_resolved", Args::default())
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" resolved suggestion record(s).");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.suggestions_cmd:<lambda>:86`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        Ok(call(
            world,
            "hermes_cli.suggestions_cmd:_fmt_pending",
            Args::new([world.call(&store, "list_pending", Args::default()).await?]),
        )
        .await?)
    })
}

/// `hermes_cli.suggestions_cmd:handle_suggestions_command`
fn handle_suggestions_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut origin = locals.take("origin");
        let surface = locals.take("surface");
        if origin.is_none() {
            origin = call(
                world,
                "hermes_cli.suggestions_cmd:_resolve_origin",
                Args::default(),
            )
            .await?;
        }
        let mut store = Val::None;
        let mut done_1 = block(async {
            store = world.look_up("cron.suggestions").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.suggestions_cmd:logger").await?,
                            "debug",
                            Args::new([text("suggestions store import failed: %s"), e.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(text(
                        "Suggestions are unavailable in this build.",
                    )));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let parts = world
            .call(
                &world
                    .call(
                        &{
                            let first_3 = args_.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "split",
                Args::default(),
            )
            .await?;
        let handler = world
            .call(
                &world
                    .look_up("hermes_cli.suggestions_cmd:_SUBCOMMANDS")
                    .await?,
                "get",
                Args::new([if world.is_true(&parts).await? {
                    world
                        .call(
                            &item(world, &parts, &Val::Int(0)).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?
                } else {
                    text("")
                }]),
            )
            .await?;
        if handler.is_none() {
            return world.look_up("hermes_cli.suggestions_cmd:_USAGE").await;
        }
        world
            .call(
                &handler,
                "__call__",
                Args::new([
                    store.clone(),
                    world
                        .call(
                            &world
                                .call(
                                    &text(" "),
                                    "join",
                                    Args::new([item(
                                        world,
                                        &parts,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    origin.clone(),
                    surface.clone(),
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.suggestions_cmd:_fmt_pending", fmt_pending),
    code!("hermes_cli.suggestions_cmd:_resolve_origin", resolve_origin),
    code!("hermes_cli.suggestions_cmd:_accept", accept),
    code!("hermes_cli.suggestions_cmd:_dismiss", dismiss),
    code!("hermes_cli.suggestions_cmd:_catalog", catalog),
    code!("hermes_cli.suggestions_cmd:_clear", clear),
    code!("hermes_cli.suggestions_cmd:<lambda>:86", lambda),
    code!(
        "hermes_cli.suggestions_cmd:handle_suggestions_command",
        handle_suggestions_command
    ),
];
