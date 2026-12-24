//! `hermes_cli.working_diff` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.working_diff:_run`
fn run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let timeout = locals.take("timeout");
        let base = call(
            world,
            "hermes_cli.working_diff:selected_git_env",
            Args::default(),
        )
        .await?;
        let mut command = call(
            world,
            "hermes_cli.working_diff:resolve_usable_git",
            Args::new([base.clone()]),
        )
        .await?;
        if command.is_none() {
            return Ok(Val::tuple([Val::Int(127), text("")]));
        }
        let guarded = call(
            world,
            "hermes_cli.working_diff:workspace_git",
            Args::new([cwd.clone(), base.clone()]),
        )
        .await?;
        if guarded.is_none() {
            return Ok(Val::tuple([
                world.look_up("hermes_cli.working_diff:_REFUSED").await?,
                text(""),
            ]));
        }
        let [part_1, part_2] = unpack(world, &guarded).await?;
        command = part_1;
        let env = part_2;
        let proc = call(
            world,
            "hermes_cli.working_diff:run_git",
            Args::new([list({
                let mut all_3 = Vec::new();
                all_3.push(text("-c"));
                all_3.push(text("core.quotePath=false"));
                all_3.extend(
                    world
                        .items(
                            &call(
                                world,
                                "hermes_cli.working_diff:harden_git_argv",
                                Args::new([args_.clone()]),
                            )
                            .await?,
                        )
                        .await?,
                );
                all_3
            })])
            .with("cwd", cwd.clone())
            .with("env", env.clone())
            .with("timeout", timeout.clone())
            .with("git", command.clone()),
        )
        .await?;
        Ok(Val::tuple([
            world.get(&proc, "returncode").await?,
            world.get(&proc, "stdout").await?,
        ]))
    })
}

/// `hermes_cli.working_diff:_untracked_files`
fn untracked_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.working_diff:_run",
                Args::new([
                    list(vec![
                        text("ls-files"),
                        text("--others"),
                        text("--exclude-standard"),
                    ]),
                    cwd.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let code_ = part_1;
        let out = part_2;
        Ok(if equal(world, &code_, &Val::Int(0)).await? {
            list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world.call(&out, "splitlines", Args::default()).await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let line = thing_5;
                    if !(world
                        .is_true(&world.call(&line, "strip", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_3.push(line.clone());
                }
                all_3
            })
        } else {
            list(vec![])
        })
    })
}

/// `hermes_cli.working_diff:_untracked_diff`
fn untracked_diff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let files = locals.take("files");
        let chunks = list(vec![]);
        let mut _unused = Val::None;
        let mut out = Val::None;
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &files,
                &slice(
                    world,
                    Val::None,
                    world
                        .look_up("hermes_cli.working_diff:_MAX_UNTRACKED_FILES")
                        .await?,
                    Val::None,
                )
                .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let rel = thing_2;
            let scope_3 = call(
                world,
                "hermes_cli.working_diff:suppress",
                Args::new([
                    world.look_up("subprocess:TimeoutExpired").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let [part_5, part_6] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.working_diff:_run",
                        Args::new([
                            list(vec![
                                text("diff"),
                                text("--no-ext-diff"),
                                text("--no-index"),
                                text("--"),
                                world.look_up("os:devnull").await?,
                                rel.clone(),
                            ]),
                            cwd.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                _unused = part_5;
                out = part_6;
                if world
                    .is_true(&world.call(&out, "strip", Args::default()).await?)
                    .await?
                {
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([world
                                .call(&out, "rstrip", Args::new([text("\n")]))
                                .await?]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([files.clone()])).await?,
            &world
                .look_up("hermes_cli.working_diff:_MAX_UNTRACKED_FILES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("... (");
                        shown_7 += &shown(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:len", Args::new([files.clone()])).await?,
                                &world
                                    .look_up("hermes_cli.working_diff:_MAX_UNTRACKED_FILES")
                                    .await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_7.push_str(" more untracked files not shown)");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
        }
        world
            .call(&text("\n"), "join", Args::new([chunks.clone()]))
            .await
    })
}

/// `hermes_cli.working_diff:collect_working_diff`
fn collect_working_diff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let mode = locals.take("mode");
        let paths = locals.take("paths");
        if !contains(
            world,
            &world.look_up("hermes_cli.working_diff:VALID_MODES").await?,
            &mode,
        )
        .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("success"), Val::Bool(false));
                new_1.put(text("error"), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("Unknown mode '");
                    shown_2 += &shown(world, &mode, ' ', "").await?;
                    shown_2.push_str("'. Use: ");
                    shown_2 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world
                                    .look_up("hermes_cli.working_diff:VALID_MODES")
                                    .await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                });
                new_1.done()
            });
        }
        let mut code_ = Val::None;
        let mut e = Val::None;
        let mut done_3 = block(async {
            let [part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.working_diff:_run",
                    Args::new([
                        list(vec![text("rev-parse"), text("--is-inside-work-tree")]),
                        cwd.clone(),
                    ])
                    .with("timeout", Val::Int(5)),
                )
                .await?,
            )
            .await?;
            code_ = part_4;
            let _unused = part_5;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.look_up("subprocess:TimeoutExpired").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                e = Val::from(error_6.clone());
                done_3 = block(async {
                    return Ok(Flow::Return({
                        let new_7 = NewDict::default();
                        new_7.put(text("success"), Val::Bool(false));
                        new_7.put(text("error"), {
                            let mut shown_8 = String::new();
                            shown_8.push_str("git failed: ");
                            shown_8 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_8)
                        });
                        new_7.done()
                    }));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if equal(world, &code_, &Val::Int(127)).await? {
            return Ok({
                let new_9 = NewDict::default();
                new_9.put(text("success"), Val::Bool(false));
                new_9.put(text("error"), text("git is not installed or not on PATH."));
                new_9.done()
            });
        }
        if equal(
            world,
            &code_,
            &world.look_up("hermes_cli.working_diff:_REFUSED").await?,
        )
        .await?
        {
            return Ok({
                let new_10 = NewDict::default();
                new_10.put(text("success"), Val::Bool(false));
                new_10.put(
                    text("error"),
                    world
                        .look_up("hermes_cli.working_diff:_REFUSED_ERROR")
                        .await?,
                );
                new_10.done()
            });
        }
        if !equal(world, &code_, &Val::Int(0)).await? {
            return Ok({
                let new_11 = NewDict::default();
                new_11.put(text("success"), Val::Bool(false));
                new_11.put(text("error"), text("Not a git repository."));
                new_11.done()
            });
        }
        let mut base_args = list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(
                world,
                &item(
                    world,
                    &world.look_up("hermes_cli.working_diff:_MODE_ARGS").await?,
                    &mode,
                )
                .await?,
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let a = thing_14;
                if !(!equal(world, &a, &text("diff")).await?) {
                    continue;
                }
                all_12.push(a.clone());
            }
            all_12
        });
        base_args = list({
            let mut all_15 = Vec::new();
            all_15.push(text("diff"));
            all_15.push(text("--no-ext-diff"));
            all_15.extend(world.items(&base_args).await?);
            all_15
        });
        let pathspec = if world.is_true(&paths).await? {
            list({
                let mut all_16 = Vec::new();
                all_16.push(text("--"));
                all_16.extend(world.items(&paths).await?);
                all_16
            })
        } else {
            list(vec![])
        };
        let mut stat_out = Val::None;
        let mut diff_out = Val::None;
        let mut untracked = Val::None;
        let mut untracked_diff = Val::None;
        let mut done_17 = block(async {
            let [part_19, part_20] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.working_diff:_run",
                    Args::new([
                        list({
                            let mut all_18 = Vec::new();
                            all_18.extend(world.items(&base_args).await?);
                            all_18.push(text("--stat"));
                            all_18.extend(world.items(&pathspec).await?);
                            all_18
                        }),
                        cwd.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            let stat_code = part_19;
            stat_out = part_20;
            let [part_22, part_23] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.working_diff:_run",
                    Args::new([
                        list({
                            let mut all_21 = Vec::new();
                            all_21.extend(world.items(&base_args).await?);
                            all_21.extend(world.items(&pathspec).await?);
                            all_21
                        }),
                        cwd.clone(),
                    ])
                    .with(
                        "timeout",
                        op(
                            world,
                            Op::Mul,
                            &world
                                .look_up("hermes_cli.working_diff:_GIT_TIMEOUT")
                                .await?,
                            &Val::Int(2),
                        )
                        .await?,
                    ),
                )
                .await?,
            )
            .await?;
            let diff_code = part_22;
            diff_out = part_23;
            if contains(
                world,
                &Val::tuple([stat_code.clone(), diff_code.clone()]),
                &world.look_up("hermes_cli.working_diff:_REFUSED").await?,
            )
            .await?
            {
                return Ok(Flow::Return({
                    let new_24 = NewDict::default();
                    new_24.put(text("success"), Val::Bool(false));
                    new_24.put(
                        text("error"),
                        world
                            .look_up("hermes_cli.working_diff:_REFUSED_ERROR")
                            .await?,
                    );
                    new_24.done()
                }));
            }
            untracked = if (contains(world, &Val::tuple([text("working"), text("all")]), &mode)
                .await?)
                && !world.is_true(&paths).await?
            {
                call(
                    world,
                    "hermes_cli.working_diff:_untracked_files",
                    Args::new([cwd.clone()]),
                )
                .await?
            } else {
                list(vec![])
            };
            untracked_diff = if world.is_true(&untracked).await? {
                call(
                    world,
                    "hermes_cli.working_diff:_untracked_diff",
                    Args::new([cwd.clone(), untracked.clone()]),
                )
                .await?
            } else {
                text("")
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_25) = &done_17 {
            let error_25 = error_25.clone();
            if takes(
                world,
                &error_25,
                &world.look_up("subprocess:TimeoutExpired").await?,
            )
            .await?
            {
                done_17 = block(async {
                    return Ok(Flow::Return({
                        let new_26 = NewDict::default();
                        new_26.put(text("success"), Val::Bool(false));
                        new_26.put(text("error"), text("git diff timed out."));
                        new_26.done()
                    }));
                })
                .await;
            } else if takes(world, &error_25, &world.name("builtins:OSError")?).await? {
                e = Val::from(error_25.clone());
                done_17 = block(async {
                    return Ok(Flow::Return({
                        let new_27 = NewDict::default();
                        new_27.put(text("success"), Val::Bool(false));
                        new_27.put(text("error"), {
                            let mut shown_28 = String::new();
                            shown_28.push_str("git failed: ");
                            shown_28 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_28)
                        });
                        new_27.done()
                    }));
                })
                .await;
            }
        }
        match done_17? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_29, part_30] = unpack(
            world,
            &Val::tuple([
                world.call(&stat_out, "strip", Args::default()).await?,
                world.call(&diff_out, "strip", Args::default()).await?,
            ]),
        )
        .await?;
        let stat = part_29;
        let mut diff = part_30;
        if world.is_true(&untracked_diff).await? {
            diff = world
                .call(
                    &{
                        let mut shown_31 = String::new();
                        shown_31 += &shown(world, &diff, ' ', "").await?;
                        shown_31.push_str("\n");
                        shown_31 += &shown(world, &untracked_diff, ' ', "").await?;
                        Val::from(shown_31)
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
        }
        let result = {
            let new_32 = NewDict::default();
            new_32.put(text("success"), Val::Bool(true));
            new_32.put(text("stat"), stat.clone());
            new_32.put(text("diff"), diff.clone());
            new_32.put(text("untracked"), untracked.clone());
            new_32.done()
        };
        if !world.is_true(&stat).await?
            && !world.is_true(&diff).await?
            && !world.is_true(&untracked).await?
        {
            put_item(world, &result, &text("empty"), Val::Bool(true)).await?;
        }
        Ok(result.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.working_diff:_run", run),
    code!("hermes_cli.working_diff:_untracked_files", untracked_files),
    code!("hermes_cli.working_diff:_untracked_diff", untracked_diff),
    code!(
        "hermes_cli.working_diff:collect_working_diff",
        collect_working_diff
    ),
];
