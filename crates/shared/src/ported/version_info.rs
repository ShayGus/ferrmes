//! `hermes_cli.version_info` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.version_info:VersionInfo.display_version`
fn version_info_display_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.get(&this, "base_version").await?,
            &text("unknown"),
        )
        .await?
        {
            return world.get(&this, "derived_version").await;
        }
        call(
            world,
            "hermes_cli.version_info:_derived_version",
            Args::new([
                world.get(&this, "base_version").await?,
                world.get(&this, "distance").await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.version_info:_derived_version`
fn derived_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_version = locals.take("base_version");
        let distance = locals.take("distance");
        let dirty = locals.take("dirty");
        let short_commit = locals.take("short_commit");
        if world.is_true(&distance).await?
            && (ordered(world, &distance, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            let suffix = if world.is_true(&short_commit).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &distance, ' ', "").await?;
                    shown_1.push_str(".g");
                    shown_1 += &shown(world, &short_commit, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                call(world, "builtins:str", Args::new([distance.clone()])).await?
            };
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &base_version, ' ', "").await?;
                shown_2.push_str("+");
                shown_2 += &shown(world, &suffix, ' ', "").await?;
                shown_2 += &shown(
                    world,
                    &if world.is_true(&dirty).await? && world.is_true(&short_commit).await? {
                        text(".dirty")
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
        }
        if world.is_true(&dirty).await? && distance.is_none() {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &base_version, ' ', "").await?;
                shown_3.push_str("+?");
                Val::from(shown_3)
            });
        }
        Ok(base_version.clone())
    })
}

/// `hermes_cli.version_info:_git_unusable`
fn git_unusable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let git_argv0_unusable = world
            .look_up("hermes_cli._subprocess_compat:_git_argv0_unusable")
            .await?;
        world
            .call(
                &git_argv0_unusable,
                "__call__",
                Args::new([list(vec![text("git")])]).with("cwd", cwd.clone()),
            )
            .await
    })
}

/// `hermes_cli.version_info:_git`
fn git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.take("repo_dir");
        let args_ = locals.take("args");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.version_info:_git_unusable",
                    Args::new([repo_dir.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "subprocess:run",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        all_2.push(text("git"));
                        all_2.extend(world.items(&args_).await?);
                        all_2
                    })])
                    .with("capture_output", Val::Bool(true))
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(3))
                    .with(
                        "cwd",
                        call(world, "builtins:str", Args::new([repo_dir.clone()])).await?,
                    )
                    .with("check", Val::Bool(false)),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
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

/// `hermes_cli.version_info:_run_git`
fn run_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.take("repo_dir");
        let args_ = locals.take("args");
        let result = call(
            world,
            "hermes_cli.version_info:_git",
            Args::new([repo_dir.clone()]).all(&args_, world).await?,
        )
        .await?;
        if result.is_none() {
            return Ok(Val::None);
        }
        let value = world
            .call(
                &{
                    let first_1 = world.get(&result, "stdout").await?;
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
        Ok(
            if (equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
                && world.is_true(&value).await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.version_info:_resolve_repo_dir`
fn resolve_repo_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = call(
            world,
            "hermes_cli.version_info:Path",
            Args::new([call(
                world,
                "hermes_cli.version_info:project_root_str",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &repo_dir, &text(".git")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(repo_dir.clone());
        }
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        let candidate = op(
            world,
            Op::Div,
            &world
                .call(&get_process_hermes_home, "__call__", Args::default())
                .await?,
            &text("hermes-agent"),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &candidate, &text(".git")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(candidate.clone());
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.version_info:_parse_nonnegative`
fn parse_nonnegative(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_2 = value.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &parsed, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                parsed.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.version_info:_parse_describe`
fn parse_describe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let described = locals.take("described");
        if !world.is_true(&described).await? {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&described, "rsplit", Args::new([text("-"), Val::Int(2)]))
                .await?,
        )
        .await?;
        let tag = part_1;
        let count = part_2;
        let _unused = part_3;
        let distance = call(
            world,
            "hermes_cli.version_info:_parse_nonnegative",
            Args::new([count.clone()]),
        )
        .await?;
        Ok(if distance.is_none() {
            Val::None
        } else {
            Val::tuple([tag.clone(), distance.clone()])
        })
    })
}

/// `hermes_cli.version_info:_calver_release_version`
fn calver_release_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.take("repo_dir");
        let described = call(
            world,
            "hermes_cli.version_info:_parse_describe",
            Args::new([call(
                world,
                "hermes_cli.version_info:_run_git",
                Args::new([
                    repo_dir.clone(),
                    text("describe"),
                    text("--tags"),
                    text("--long"),
                    text("--match"),
                    text("v2[0-9][0-9][0-9].*"),
                    text("HEAD"),
                ]),
            )
            .await?]),
        )
        .await?;
        if described.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(world, &described).await?;
        let tag = part_1;
        let distance = part_2;
        let mut project = Val::None;
        let mut done_3 = block(async {
            project = world
                .call(
                    &call(
                        world,
                        "tomllib:loads",
                        Args::new([{
                            let first_4 = call(
                                world,
                                "hermes_cli.version_info:_run_git",
                                Args::new([repo_dir.clone(), text("show"), {
                                    let mut shown_5 = String::new();
                                    shown_5 += &shown(world, &tag, ' ', "").await?;
                                    shown_5.push_str(":pyproject.toml");
                                    Val::from(shown_5)
                                }]),
                            )
                            .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "get",
                    Args::new([text("project"), NewDict::default().done()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world.look_up("tomllib:TOMLDecodeError").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let version = world
            .call(&project, "get", Args::new([text("version")]))
            .await?;
        if !(world
            .is_instance(&version, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.version_info:STABLE_TAG_RE")
                                .await?,
                            "fullmatch",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("v");
                                shown_7 += &shown(world, &version, ' ', "").await?;
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([version.clone(), distance.clone()]))
    })
}

/// `hermes_cli.version_info:_release_key`
fn release_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&version, "split", Args::new([text(".")]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(call(world, "builtins:int", Args::new([part.clone()])).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.version_info:_stable_releases`
fn stable_releases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tags = locals.take("tags");
        let releases = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_4 = tags.clone();
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        },
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let tag = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.version_info:STABLE_TAG_RE")
                                    .await?,
                                "fullmatch",
                                Args::new([tag.clone()]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(
                    item(
                        world,
                        &tag,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                );
            }
            all_1
        });
        call(
            world,
            "builtins:sorted",
            Args::new([releases.clone()])
                .with(
                    "key",
                    world
                        .look_up("hermes_cli.version_info:_release_key")
                        .await?,
                )
                .with("reverse", Val::Bool(true)),
        )
        .await
    })
}

/// `hermes_cli.version_info:_release_with_distance`
fn release_with_distance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.take("repo_dir");
        let version = locals.take("version");
        Ok(Val::tuple([
            version.clone(),
            call(
                world,
                "hermes_cli.version_info:_parse_nonnegative",
                Args::new([call(
                    world,
                    "hermes_cli.version_info:_run_git",
                    Args::new([repo_dir.clone(), text("rev-list"), text("--count"), {
                        let mut shown_1 = String::new();
                        shown_1.push_str("v");
                        shown_1 += &shown(world, &version, ' ', "").await?;
                        shown_1.push_str("..HEAD");
                        Val::from(shown_1)
                    }]),
                )
                .await?]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.version_info:_merged_release`
fn merged_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.shared("repo_dir");
        let tags = locals.take("tags");
        let nearest = locals.take("nearest");
        let threadpoolexecutor = world
            .look_up("concurrent.futures:ThreadPoolExecutor")
            .await?;
        let releases = call(
            world,
            "hermes_cli.version_info:_stable_releases",
            Args::new([tags.clone()]),
        )
        .await?;
        let described = call(
            world,
            "hermes_cli.version_info:_parse_describe",
            Args::new([nearest.clone()]),
        )
        .await?;
        if !described.is_none()
            && (contains(
                world,
                &releases,
                &item(
                    world,
                    &item(world, &described, &Val::Int(0)).await?,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?)
        {
            let index = world
                .call(
                    &releases,
                    "index",
                    Args::new([item(
                        world,
                        &item(world, &described, &Val::Int(0)).await?,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            if ordered(
                world,
                &index,
                &world
                    .look_up("hermes_cli.version_info:_MAX_NEWER_RELEASE_CHECKS")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                let candidates = item(
                    world,
                    &releases,
                    &slice(
                        world,
                        Val::None,
                        op(world, Op::Add, &index, &Val::Int(1)).await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                let mut checks = Val::None;
                let scope_1 = world
                    .call(
                        &threadpoolexecutor,
                        "__call__",
                        Args::default().with(
                            "max_workers",
                            call(world, "builtins:len", Args::new([candidates.clone()])).await?,
                        ),
                    )
                    .await?;
                let entered_3 = enter(world, &scope_1).await?;
                let done_2 = block(async {
                    let pool = entered_3;
                    checks = call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &pool,
                                "map",
                                Args::new([
                                    world.closure(
                                        "hermes_cli.version_info:_merged_release.<locals>.<lambda>",
                                        &[],
                                        merged_release_lambda,
                                        vec![Param {
                                            name: "version",
                                            kind: "",
                                            default: None,
                                        }],
                                        &[("repo_dir", &repo_dir)],
                                    ),
                                    candidates.clone(),
                                ]),
                            )
                            .await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_1, done_2).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:zip",
                        Args::new([candidates.clone(), checks.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let version = part_6;
                    let check = part_7;
                    if check.is_none()
                        || (!contains(
                            world,
                            &Val::tuple([Val::Int(0), Val::Int(1)]),
                            &world.get(&check, "returncode").await?,
                        )
                        .await?)
                    {
                        break;
                    }
                    if equal(world, &world.get(&check, "returncode").await?, &Val::Int(0)).await? {
                        return call(
                            world,
                            "hermes_cli.version_info:_release_with_distance",
                            Args::new([repo_dir.get(), version.clone()]),
                        )
                        .await;
                    }
                }
            }
        }
        let merged = call(
            world,
            "hermes_cli.version_info:_stable_releases",
            Args::new([call(
                world,
                "hermes_cli.version_info:_run_git",
                Args::new([
                    repo_dir.get(),
                    text("tag"),
                    text("--merged"),
                    text("HEAD"),
                    text("--list"),
                    text("v[0-9]*"),
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(if world.is_true(&merged).await? {
            call(
                world,
                "hermes_cli.version_info:_release_with_distance",
                Args::new([repo_dir.get(), item(world, &merged, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.version_info:_merged_release.<locals>.<lambda>`
fn merged_release_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        let repo_dir = locals.shared("repo_dir");
        Ok(call(
            world,
            "hermes_cli.version_info:_git",
            Args::new([
                repo_dir.get(),
                text("merge-base"),
                text("--is-ancestor"),
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("refs/tags/v");
                    shown_1 += &shown(world, &version, ' ', "").await?;
                    Val::from(shown_1)
                },
                text("HEAD"),
            ]),
        )
        .await?)
    })
}

/// `hermes_cli.version_info:_resolve_stamp_file`
fn resolve_stamp_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install_stamp_path = world.look_up("pm.paths:install_stamp_path").await?;
        let repo_root = world.look_up("pm.paths:repo_root").await?;
        let p = world
            .call(
                &install_stamp_path,
                "__call__",
                Args::new([world.call(&repo_root, "__call__", Args::default()).await?]),
            )
            .await?;
        Ok(
            if world
                .is_true(&world.call(&p, "is_file", Args::default()).await?)
                .await?
            {
                p.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.version_info:_stamp_version_info`
fn stamp_version_info(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp_file = call(
            world,
            "hermes_cli.version_info:_resolve_stamp_file",
            Args::default(),
        )
        .await?;
        if stamp_file.is_none() {
            return Ok(Val::None);
        }
        let mut data = Val::None;
        let mut done_1 = block(async {
            let raw = world
                .call(
                    &stamp_file,
                    "read_text",
                    Args::default().with("encoding", text("utf-8-sig")),
                )
                .await?;
            data = call(world, "json:loads", Args::new([raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("json:JSONDecodeError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
            || (!contains(world, &data, &text("commit")).await?)
        {
            return Ok(Val::None);
        }
        if !contains(
            world,
            &world
                .look_up("hermes_cli.version_info:UPDATE_MECHANISMS")
                .await?,
            &world
                .call(&data, "get", Args::new([text("updateMechanism")]))
                .await?,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("install-stamp.json at ");
shown_3 += &shown(world, &stamp_file, ' ', "").await?;
shown_3.push_str(" is missing a valid 'updateMechanism' (one of ");
shown_3 += &shown(world, &world.call(&text(", "), "join", Args::new([world.look_up("hermes_cli.version_info:UPDATE_MECHANISMS").await?])).await?, ' ', "").await?;
shown_3.push_str("). The build lane that wrote this stamp must pass --update-mechanism to scripts/write_install_stamp.py (or bake the field directly).");
Val::from(shown_3) }])).await?).await);
        }
        if equal(
            world,
            &world
                .call(&data, "get", Args::new([text("payload")]))
                .await?,
            &text("light"),
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("install-stamp.json at ");
shown_4 += &shown(world, &stamp_file, ' ', "").await?;
shown_4.push_str(" marks this artifact as 'light' (no agent runtime). No Python process can legitimately run from a light artifact — this build is mispackaged.");
Val::from(shown_4) }])).await?).await);
        }
        let commit = {
            let first_5 = world
                .call(&data, "get", Args::new([text("commit")]))
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::None
            }
        };
        if !world.is_true(&commit).await?
            || (equal(
                world,
                &call(world, "builtins:set", Args::new([commit.clone()])).await?,
                &set(world, vec![text("0")]).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let stamp_source = call(
            world,
            "builtins:str",
            Args::new([{
                let first_6 = world
                    .call(&data, "get", Args::new([text("source")]))
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if (equal(world, &stamp_source, &text("git")).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &world.get(&stamp_file, "parent").await?,
                                &text(".git"),
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            let live_commit = call(
                world,
                "hermes_cli.version_info:_run_git",
                Args::new([
                    world.get(&stamp_file, "parent").await?,
                    text("rev-parse"),
                    text("HEAD"),
                ]),
            )
            .await?;
            if world.is_true(&live_commit).await? && (!equal(world, &live_commit, &commit).await?) {
                return Ok(Val::None);
            }
        }
        let base_version = {
            let first_7 = world
                .call(&data, "get", Args::new([text("baseVersion")]))
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                text("unknown")
            }
        };
        let display_version = {
            let first_8 = world
                .call(&data, "get", Args::new([text("displayVersion")]))
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                base_version.clone()
            }
        };
        let mut distance = world
            .call(&data, "get", Args::new([text("distance")]))
            .await?;
        if world
            .is_instance(&distance, &world.name("builtins:str")?)
            .await?
        {
            distance = call(
                world,
                "hermes_cli.version_info:_parse_nonnegative",
                Args::new([distance.clone()]),
            )
            .await?;
        }
        let source = if contains(
            world,
            &set(
                world,
                vec![
                    text("commit-build"),
                    text("ci"),
                    text("docker"),
                    text("fallback"),
                    text("git"),
                    text("local"),
                    text("nix"),
                ],
            )
            .await?,
            &stamp_source,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.version_info:cast",
                Args::new([
                    item(
                        world,
                        &world.look_up("hermes_cli.version_info:Literal").await?,
                        &Val::tuple([
                            text("build"),
                            text("commit-build"),
                            text("ci"),
                            text("docker"),
                            text("fallback"),
                            text("git"),
                            text("local"),
                            text("nix"),
                            text("unknown"),
                        ]),
                    )
                    .await?,
                    stamp_source.clone(),
                ]),
            )
            .await?
        } else {
            text("build")
        };
        let mut distribution = world
            .call(&data, "get", Args::new([text("distribution")]))
            .await?;
        if !contains(
            world,
            &set(
                world,
                vec![text("docker"), text("nix"), text("desktop-app")],
            )
            .await?,
            &distribution,
        )
        .await?
        {
            distribution = Val::None;
        }
        let mut commit_date = world
            .call(&data, "get", Args::new([text("commitDate")]))
            .await?;
        if !(world
            .is_instance(&commit_date, &world.name("builtins:int")?)
            .await?)
        {
            commit_date = Val::None;
        }
        call(
            world,
            "hermes_cli.version_info:VersionInfo",
            Args::new([
                base_version.clone(),
                display_version.clone(),
                if world
                    .is_instance(&distance, &world.name("builtins:int")?)
                    .await?
                {
                    distance.clone()
                } else {
                    Val::None
                },
                commit.clone(),
                {
                    let first_9 = world
                        .call(&data, "get", Args::new([text("branch")]))
                        .await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        Val::None
                    }
                },
                source.clone(),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.call(&data, "get", Args::new([text("dirty")])).await?]),
                )
                .await?,
                commit_date.clone(),
                distribution.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.version_info:_git_version_info`
fn git_version_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.shared("repo_dir");
        let include_untracked = locals.shared("include_untracked");
        let threadpoolexecutor = world
            .look_up("concurrent.futures:ThreadPoolExecutor")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.version_info:_git_unusable",
                    Args::new([repo_dir.get()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.version_info:VersionInfo",
                Args::new([
                    text("unknown"),
                    text("unknown"),
                    Val::None,
                    Val::None,
                    Val::None,
                    text("git"),
                    Val::Bool(false),
                    Val::None,
                ]),
            )
            .await;
        }
        let dirty_probe = world.closure(
            "hermes_cli.version_info:_git_version_info.<locals>._dirty_probe",
            &[],
            git_version_info_dirty_probe,
            vec![],
            &[
                ("include_untracked", &include_untracked),
                ("repo_dir", &repo_dir),
            ],
        );
        let mut release = Val::None;
        let mut head_lines = Val::None;
        let mut branch = Val::None;
        let mut dirty = Val::None;
        let scope_1 = world
            .call(
                &threadpoolexecutor,
                "__call__",
                Args::default().with("max_workers", Val::Int(5)),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let pool = entered_3;
            let f_head = world
                .call(
                    &pool,
                    "submit",
                    Args::new([
                        world.look_up("hermes_cli.version_info:_run_git").await?,
                        repo_dir.get(),
                        text("log"),
                        text("--no-show-signature"),
                        text("-1"),
                        text("--abbrev=7"),
                        text("--format=%H%n%h%n%ct"),
                        text("HEAD"),
                    ]),
                )
                .await?;
            let f_branch = world
                .call(
                    &pool,
                    "submit",
                    Args::new([
                        world.look_up("hermes_cli.version_info:_run_git").await?,
                        repo_dir.get(),
                        text("branch"),
                        text("--show-current"),
                    ]),
                )
                .await?;
            let f_dirty = world
                .call(&pool, "submit", Args::new([dirty_probe.clone()]))
                .await?;
            let f_tags = world
                .call(
                    &pool,
                    "submit",
                    Args::new([
                        world.look_up("hermes_cli.version_info:_run_git").await?,
                        repo_dir.get(),
                        text("tag"),
                        text("--list"),
                        text("v[0-9]*"),
                    ]),
                )
                .await?;
            let f_nearest = world
                .call(
                    &pool,
                    "submit",
                    Args::new([
                        world.look_up("hermes_cli.version_info:_run_git").await?,
                        repo_dir.get(),
                    ])
                    .all(
                        &world
                            .look_up("hermes_cli.version_info:_NEAREST_RELEASE_DESCRIBE")
                            .await?,
                        world,
                    )
                    .await?,
                )
                .await?;
            release = call(
                world,
                "hermes_cli.version_info:_merged_release",
                Args::new([
                    repo_dir.get(),
                    world.call(&f_tags, "result", Args::default()).await?,
                    world.call(&f_nearest, "result", Args::default()).await?,
                ]),
            )
            .await?;
            head_lines = world
                .call(
                    &{
                        let first_4 = world.call(&f_head, "result", Args::default()).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    },
                    "splitlines",
                    Args::default(),
                )
                .await?;
            branch = world.call(&f_branch, "result", Args::default()).await?;
            dirty = world.call(&f_dirty, "result", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let commit = if (ordered(
            world,
            &call(world, "builtins:len", Args::new([head_lines.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && world
                .is_true(&item(world, &head_lines, &Val::Int(0)).await?)
                .await?
        {
            item(world, &head_lines, &Val::Int(0)).await?
        } else {
            Val::None
        };
        let short_commit = if (ordered(
            world,
            &call(world, "builtins:len", Args::new([head_lines.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && world
                .is_true(&item(world, &head_lines, &Val::Int(1)).await?)
                .await?
        {
            item(world, &head_lines, &Val::Int(1)).await?
        } else {
            Val::None
        };
        let commit_date_raw = if ordered(
            world,
            &call(world, "builtins:len", Args::new([head_lines.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            item(world, &head_lines, &Val::Int(2)).await?
        } else {
            Val::None
        };
        let commit_date = if world.is_true(&commit_date_raw).await?
            && world
                .is_true(
                    &world
                        .call(&commit_date_raw, "isdigit", Args::default())
                        .await?,
                )
                .await?
        {
            call(world, "builtins:int", Args::new([commit_date_raw.clone()])).await?
        } else {
            Val::None
        };
        let [part_7, part_8] = unpack(world, &{
            let first_6 = release.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                {
                    let first_5 = call(
                        world,
                        "hermes_cli.version_info:_calver_release_version",
                        Args::new([repo_dir.get()]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::tuple([text("unknown"), Val::None])
                    }
                }
            }
        })
        .await?;
        let base_version = part_7;
        let distance = part_8;
        let mut display_version = Val::None;
        if (equal(world, &base_version, &text("unknown")).await?)
            && world.is_true(&short_commit).await?
        {
            display_version = {
                let mut shown_9 = String::new();
                shown_9.push_str("git.");
                shown_9 += &shown(world, &short_commit, ' ', "").await?;
                shown_9 += &shown(
                    world,
                    &if world.is_true(&dirty).await? {
                        text(".dirty")
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_9)
            };
        } else {
            display_version = call(
                world,
                "hermes_cli.version_info:_derived_version",
                Args::new([
                    base_version.clone(),
                    distance.clone(),
                    dirty.clone(),
                    short_commit.clone(),
                ]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.version_info:VersionInfo",
            Args::new([
                base_version.clone(),
                display_version.clone(),
                distance.clone(),
                commit.clone(),
                branch.clone(),
                text("git"),
                dirty.clone(),
                commit_date.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.version_info:_git_version_info.<locals>._dirty_probe`
fn git_version_info_dirty_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let include_untracked = locals.shared("include_untracked");
        let repo_dir = locals.shared("repo_dir");
        let mut done_1 = block(async {
            let status_command = list(vec![
                text("git"),
                text("--no-optional-locks"),
                text("status"),
                text("--porcelain"),
            ]);
            if !world.is_true(&include_untracked.get()).await? {
                world
                    .call(&status_command, "append", Args::new([text("-uno")]))
                    .await?;
            }
            let dirty_result = call(
                world,
                "subprocess:run",
                Args::new([status_command.clone()])
                    .with("capture_output", Val::Bool(true))
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(3))
                    .with(
                        "cwd",
                        call(world, "builtins:str", Args::new([repo_dir.get()])).await?,
                    )
                    .with("check", Val::Bool(false)),
            )
            .await?;
            return Ok(Flow::Return({
                let first_3 = Val::Bool(
                    equal(
                        world,
                        &world.get(&dirty_result, "returncode").await?,
                        &Val::Int(0),
                    )
                    .await?,
                );
                if world.is_true(&first_3).await? {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &{
                                    let first_2 = world.get(&dirty_result, "stdout").await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?
                } else {
                    first_3
                }
            }));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli.version_info:_reset_version_info_cache`
fn reset_version_info_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("hermes_cli.version_info:_RESOLVE_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            put_global(
                world,
                "hermes_cli.version_info",
                "_cached_version_info",
                Val::None,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.version_info:_stamp_or_none`
fn stamp_or_none(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.version_info:_stamp_version_info",
                    Args::default(),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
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

/// `hermes_cli.version_info:get_version_info`
fn get_version_info(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut info = Val::None;
        if !{
            info = world
                .look_up("hermes_cli.version_info:_cached_version_info")
                .await?;
            info.clone()
        }
        .is_none()
        {
            return Ok(info.clone());
        }
        let scope_1 = world
            .look_up("hermes_cli.version_info:_RESOLVE_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !{
                info = world
                    .look_up("hermes_cli.version_info:_cached_version_info")
                    .await?;
                info.clone()
            }
            .is_none()
            {
                return Ok(Flow::Return(info.clone()));
            }
            info = call(
                world,
                "hermes_cli.version_info:_stamp_or_none",
                Args::default(),
            )
            .await?;
            if info.is_none() {
                let repo_dir = call(
                    world,
                    "hermes_cli.version_info:_resolve_repo_dir",
                    Args::default(),
                )
                .await?;
                if !repo_dir.is_none() {
                    info = call(
                        world,
                        "hermes_cli.version_info:_git_version_info",
                        Args::new([repo_dir.clone()]),
                    )
                    .await?;
                }
            }
            if info.is_none() {
                info = call(
                    world,
                    "hermes_cli.version_info:VersionInfo",
                    Args::new([
                        text("unknown"),
                        text("unknown"),
                        Val::None,
                        Val::None,
                        Val::None,
                        text("unknown"),
                    ]),
                )
                .await?;
            }
            put_global(
                world,
                "hermes_cli.version_info",
                "_cached_version_info",
                info.clone(),
            )
            .await?;
            return Ok(Flow::Return(info.clone()));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.version_info:prefetch_version_info`
fn prefetch_version_info(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .look_up("hermes_cli.version_info:_cached_version_info")
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let resolve = world.closure(
            "hermes_cli.version_info:prefetch_version_info.<locals>._resolve",
            &[],
            prefetch_version_info_resolve,
            vec![],
            &[],
        );
        world
            .call(
                &call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with("target", resolve.clone())
                        .with("name", text("version-info-prefetch"))
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
                "start",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.version_info:prefetch_version_info.<locals>._resolve`
fn prefetch_version_info_resolve(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.version_info:get_version_info",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.version_info:logger").await?,
                            "debug",
                            Args::new([text("version info prefetch failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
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

/// `hermes_cli.version_info:hermes_user_agent`
fn hermes_user_agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let product = locals.take("product");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &product, ' ', "").await?;
            shown_1.push_str("/");
            shown_1 += &shown(
                world,
                &world
                    .get(
                        &call(
                            world,
                            "hermes_cli.version_info:get_version_info",
                            Args::default(),
                        )
                        .await?,
                        "base_version",
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.version_info:get_code_identity`
fn get_code_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let refresh = locals.take("refresh");
        if world.is_true(&refresh).await? {
            call(
                world,
                "hermes_cli.version_info:_reset_version_info_cache",
                Args::default(),
            )
            .await?;
        }
        let info = call(
            world,
            "hermes_cli.version_info:get_version_info",
            Args::default(),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("sha"), world.get(&info, "commit").await?);
            new_1.put(
                text("short_sha"),
                if world.is_true(&world.get(&info, "commit").await?).await? {
                    item(
                        world,
                        &world.get(&info, "commit").await?,
                        &slice(world, Val::None, Val::Int(8), Val::None).await?,
                    )
                    .await?
                } else {
                    Val::None
                },
            );
            new_1.put(text("version"), world.get(&info, "base_version").await?);
            new_1.put(text("source"), world.get(&info, "source").await?);
            new_1.put(text("commit_date"), world.get(&info, "commit_date").await?);
            new_1.done()
        })
    })
}

/// `hermes_cli.version_info:read_checkout_sha`
fn read_checkout_sha(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.version_info:_reset_version_info_cache",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.version_info:installed_commit_sha",
            Args::default(),
        )
        .await
    })
}

/// `hermes_cli.version_info:installed_commit_sha`
fn installed_commit_sha(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = call(
            world,
            "hermes_cli.version_info:_stamp_or_none",
            Args::default(),
        )
        .await?;
        if !stamp.is_none() {
            return world.get(&stamp, "commit").await;
        }
        let repo_dir = call(
            world,
            "hermes_cli.version_info:_resolve_repo_dir",
            Args::default(),
        )
        .await?;
        Ok(if !repo_dir.is_none() {
            call(
                world,
                "hermes_cli.version_info:_run_git",
                Args::new([repo_dir.clone(), text("rev-parse"), text("HEAD")]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.version_info:VersionInfo.display_version",
        version_info_display_version
    ),
    code!("hermes_cli.version_info:_derived_version", derived_version),
    code!("hermes_cli.version_info:_git_unusable", git_unusable),
    code!("hermes_cli.version_info:_git", git),
    code!("hermes_cli.version_info:_run_git", run_git),
    code!(
        "hermes_cli.version_info:_resolve_repo_dir",
        resolve_repo_dir
    ),
    code!(
        "hermes_cli.version_info:_parse_nonnegative",
        parse_nonnegative
    ),
    code!("hermes_cli.version_info:_parse_describe", parse_describe),
    code!(
        "hermes_cli.version_info:_calver_release_version",
        calver_release_version
    ),
    code!("hermes_cli.version_info:_release_key", release_key),
    code!("hermes_cli.version_info:_stable_releases", stable_releases),
    code!(
        "hermes_cli.version_info:_release_with_distance",
        release_with_distance
    ),
    code!("hermes_cli.version_info:_merged_release", merged_release),
    code!(
        "hermes_cli.version_info:_resolve_stamp_file",
        resolve_stamp_file
    ),
    code!(
        "hermes_cli.version_info:_stamp_version_info",
        stamp_version_info
    ),
    code!(
        "hermes_cli.version_info:_git_version_info",
        git_version_info
    ),
    code!(
        "hermes_cli.version_info:_reset_version_info_cache",
        reset_version_info_cache
    ),
    code!("hermes_cli.version_info:_stamp_or_none", stamp_or_none),
    code!("hermes_cli.version_info:get_version_info", get_version_info),
    code!(
        "hermes_cli.version_info:prefetch_version_info",
        prefetch_version_info
    ),
    code!(
        "hermes_cli.version_info:hermes_user_agent",
        hermes_user_agent
    ),
    code!(
        "hermes_cli.version_info:get_code_identity",
        get_code_identity
    ),
    code!(
        "hermes_cli.version_info:read_checkout_sha",
        read_checkout_sha
    ),
    code!(
        "hermes_cli.version_info:installed_commit_sha",
        installed_commit_sha
    ),
];
