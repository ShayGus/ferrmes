//! `hermes_cli.kanban_parser` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_parser:_arg`
fn arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let flags = locals.take("flags");
        let kw = locals.take("kw");
        Ok(Val::tuple([flags.clone(), kw.clone()]))
    })
}

/// `hermes_cli.kanban_parser:_cmd`
fn cmd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let args_ = locals.take("args");
        let children = locals.take("children");
        let parser_kw = locals.take("parser_kw");
        Ok(Val::tuple([
            name.clone(),
            parser_kw.clone(),
            call(world, "builtins:tuple", Args::new([args_.clone()])).await?,
            children.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_parser:_add_commands`
fn add_commands(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sub = locals.take("sub");
        let specs = locals.take("specs");
        let mut flags = Val::None;
        let mut kw = Val::None;
        let mut dest = Val::None;
        let mut child_specs = Val::None;
        let mut each_1 = Each::of(world, &specs).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let name = part_3;
            let parser_kw = part_4;
            let args_ = part_5;
            let children = part_6;
            let p = world
                .call(
                    &sub,
                    "add_parser",
                    Args::new([name.clone()])
                        .all_named(&parser_kw, world)
                        .await?,
                )
                .await?;
            let mut each_7 = Each::of(world, &args_).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                flags = part_9;
                kw = part_10;
                world
                    .call(
                        &p,
                        "add_argument",
                        Args::default()
                            .all(&flags, world)
                            .await?
                            .all_named(&kw, world)
                            .await?,
                    )
                    .await?;
            }
            if world.is_true(&children).await? {
                let [part_11, part_12] = unpack(world, &children).await?;
                dest = part_11;
                child_specs = part_12;
                call(
                    world,
                    "hermes_cli.kanban_parser:_add_commands",
                    Args::new([
                        world
                            .call(
                                &p,
                                "add_subparsers",
                                Args::default().with("dest", dest.clone()),
                            )
                            .await?,
                        child_specs.clone(),
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_parser:_json_flag`
fn json_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kw = locals.take("kw");
        call(
            world,
            "hermes_cli.kanban_parser:_arg",
            Args::new([text("--json")])
                .with("action", text("store_true"))
                .all_named(&kw, world)
                .await?,
        )
        .await
    })
}

/// `hermes_cli.kanban_parser:_reason`
fn reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let help = locals.take("help");
        call(
            world,
            "hermes_cli.kanban_parser:_arg",
            Args::new([text("--reason")]).with("help", help.clone()),
        )
        .await
    })
}

/// `hermes_cli.kanban_parser:_nonnegative_int`
fn nonnegative_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(world, "builtins:int", Args::new([value.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentTypeError",
                            Args::new([text("must be an integer")]),
                        )
                        .await?,
                        &exc,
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
        if ordered(world, &parsed, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentTypeError",
                    Args::new([text("retention days must be >= 0 (0 disables that sweep)")]),
                )
                .await?,
            )
            .await);
        }
        Ok(parsed.clone())
    })
}

/// `hermes_cli.kanban_parser:_run_state_args`
fn run_state_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let type_help = locals.take("type_help");
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.kanban_parser:_arg",
                Args::new([text("--state-type")])
                    .with("choices", Val::tuple([text("status"), text("outcome")]))
                    .with("help", {
                        let mut shown_1 = String::new();
                        shown_1.push_str("With --state-name: ");
                        shown_1 += &shown(world, &type_help, ' ', "").await?;
                        Val::from(shown_1)
                    }),
            )
            .await?,
            call(
                world,
                "hermes_cli.kanban_parser:_arg",
                Args::new([text("--state-name")])
                    .with("metavar", text("VALUE"))
                    .with(
                        "help",
                        text("With --state-type: keep runs whose column equals this value"),
                    ),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_parser:_triage_sweep_args`
fn triage_sweep_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let verb_2 = locals.take("Verb");
        let noun = locals.take("noun");
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.kanban_parser:_arg",
                Args::new([text("task_id")])
                    .with("nargs", text("?"))
                    .with("help", {
                        let mut shown_1 = String::new();
                        shown_1.push_str("Task id to ");
                        shown_1 += &shown(world, &verb, ' ', "").await?;
                        shown_1.push_str(" (required unless --all is given)");
                        Val::from(shown_1)
                    }),
            )
            .await?,
            call(
                world,
                "hermes_cli.kanban_parser:_arg",
                Args::new([text("--all")])
                    .with("dest", text("all_triage"))
                    .with("action", text("store_true"))
                    .with("help", {
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &verb_2, ' ', "").await?;
                        shown_2.push_str(" every task currently in the triage column");
                        Val::from(shown_2)
                    }),
            )
            .await?,
            call(
                world,
                "hermes_cli.kanban_parser:_arg",
                Args::new([text("--tenant")]).with(
                    "help",
                    text("When used with --all, restrict the sweep to this tenant"),
                ),
            )
            .await?,
            call(
                world,
                "hermes_cli.kanban_parser:_arg",
                Args::new([text("--author")]).with("help", {
                    let mut shown_3 = String::new();
                    shown_3.push_str(
                        "Author name recorded on the audit comment (default: $HERMES_PROFILE or '",
                    );
                    shown_3 += &shown(world, &noun, ' ', "").await?;
                    shown_3.push_str("')");
                    Val::from(shown_3)
                }),
            )
            .await?,
            call(
                world,
                "hermes_cli.kanban_parser:_json_flag",
                Args::default().with("help", text("Emit one JSON object per task on stdout")),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_parser:_bulk_ids`
fn bulk_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        call(
            world,
            "hermes_cli.kanban_parser:_arg",
            Args::new([text("--ids")])
                .with("nargs", text("+"))
                .with("help", {
                    let mut shown_1 = String::new();
                    shown_1.push_str("Additional task ids to ");
                    shown_1 += &shown(world, &verb, ' ', "").await?;
                    shown_1.push_str(" with the same reason (bulk mode)");
                    Val::from(shown_1)
                }),
        )
        .await
    })
}

/// `hermes_cli.kanban_parser:build_parser`
fn build_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parent_subparsers = locals.take("parent_subparsers");
        let kanban_parser = world.call(&parent_subparsers, "add_parser", Args::new([text("kanban")]).with("help", text("Multi-profile collaboration board (tasks, links, comments)")).with("description", text("Durable SQLite-backed task board shared across Hermes profiles. Tasks are claimed atomically, can depend on other tasks, and are executed by a named profile in an isolated workspace. See https://hermes-agent.nousresearch.com/docs/user-guide/features/kanban."))).await?;
        world.call(&kanban_parser, "add_argument", Args::new([text("--board")]).with("default", Val::None).with("metavar", text("<slug>")).with("help", text("Board slug to operate on. Defaults to the current board (set via `hermes kanban boards switch <slug>` or the HERMES_KANBAN_BOARD env var). Use `hermes kanban boards list` to see all boards."))).await?;
        call(
            world,
            "hermes_cli.kanban_parser:_add_commands",
            Args::new([
                world
                    .call(
                        &kanban_parser,
                        "add_subparsers",
                        Args::default().with("dest", text("kanban_action")),
                    )
                    .await?,
                world.look_up("hermes_cli.kanban_parser:_SPECS").await?,
            ]),
        )
        .await?;
        world
            .call(
                &kanban_parser,
                "set_defaults",
                Args::default().with("_kanban_parser", kanban_parser.clone()),
            )
            .await?;
        Ok(kanban_parser.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_parser:_arg", arg),
    code!("hermes_cli.kanban_parser:_cmd", cmd),
    code!("hermes_cli.kanban_parser:_add_commands", add_commands),
    code!("hermes_cli.kanban_parser:_json_flag", json_flag),
    code!("hermes_cli.kanban_parser:_reason", reason),
    code!("hermes_cli.kanban_parser:_nonnegative_int", nonnegative_int),
    code!("hermes_cli.kanban_parser:_run_state_args", run_state_args),
    code!(
        "hermes_cli.kanban_parser:_triage_sweep_args",
        triage_sweep_args
    ),
    code!("hermes_cli.kanban_parser:_bulk_ids", bulk_ids),
    code!("hermes_cli.kanban_parser:build_parser", build_parser),
];
