//! `hermes_cli.banner` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.banner:_check_via_pypi`
fn check_via_pypi(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.banner:check_via_pypi`
fn check_via_pypi_2(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.banner:_quiet`
fn quiet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let default = locals.take("default");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&fn_, "__call__", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:cprint`
fn cprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.shared("text");
        let pt_print = Shared::of(world.look_up("prompt_toolkit:print_formatted_text").await?);
        let pt_ansi = Shared::of(world.look_up("prompt_toolkit.formatted_text:ANSI").await?);
        if call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([world.closure(
                "hermes_cli.banner:cprint.<locals>.<lambda>",
                &[],
                cprint_lambda,
                vec![],
                &[
                    ("_PT_ANSI", &pt_ansi),
                    ("_pt_print", &pt_print),
                    ("text", &text_),
                ],
            )]),
        )
        .await?
        .is_none()
        {
            call(world, "builtins:print", Args::new([text_.get()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:cprint.<locals>.<lambda>`
fn cprint_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pt_ansi = locals.shared("_PT_ANSI");
        let pt_print = locals.shared("_pt_print");
        let text_ = locals.shared("text");
        Ok({
            let first_1 = world
                .call(
                    &pt_print.get(),
                    "__call__",
                    Args::new([world
                        .call(&pt_ansi.get(), "__call__", Args::new([text_.get()]))
                        .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(true)
            }
        })
    })
}

/// `hermes_cli.banner:_active_skin`
fn active_skin(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_active_skin = world
            .look_up("hermes_cli.skin_engine:get_active_skin")
            .await?;
        world
            .call(&get_active_skin, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.banner:_skin_color`
fn skin_color(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.shared("key");
        let fallback = locals.shared("fallback");
        call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([
                world.closure(
                    "hermes_cli.banner:_skin_color.<locals>.<lambda>",
                    &[],
                    skin_color_lambda,
                    vec![],
                    &[("fallback", &fallback), ("key", &key)],
                ),
                fallback.get(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.banner:_skin_color.<locals>.<lambda>`
fn skin_color_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fallback = locals.shared("fallback");
        let key = locals.shared("key");
        Ok(world
            .call(
                &call(world, "hermes_cli.banner:_active_skin", Args::default()).await?,
                "get_color",
                Args::new([key.get(), fallback.get()]),
            )
            .await?)
    })
}

/// `hermes_cli.banner:_memo`
fn memo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cache_name = locals.take("cache_name");
        let compute = locals.take("compute");
        let get_hermes_home_override = world
            .look_up("hermes_constants:get_hermes_home_override")
            .await?;
        if !world
            .call(&get_hermes_home_override, "__call__", Args::default())
            .await?
            .is_none()
        {
            return world.call(&compute, "__call__", Args::default()).await;
        }
        let cached = item(
            world,
            &world
                .get(&world.name("hermes_cli.banner")?, "__dict__")
                .await?,
            &cache_name,
        )
        .await?;
        if !cached.is_none() {
            return item(world, &cached, &Val::Int(0)).await;
        }
        let value = world.call(&compute, "__call__", Args::default()).await?;
        if !is_same(&value, &world.look_up("hermes_cli.banner:_UNCACHED").await?) {
            let new_1 = Val::tuple([value.clone()]);
            put_item(
                world,
                &world
                    .get(&world.name("hermes_cli.banner")?, "__dict__")
                    .await?,
                &cache_name,
                new_1,
            )
            .await?;
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.banner:get_available_skills`
fn get_available_skills(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scan = Shared::of(world.closure(
            "hermes_cli.banner:get_available_skills.<locals>._scan",
            &[],
            get_available_skills_scan,
            vec![],
            &[],
        ));
        let compute = world.closure(
            "hermes_cli.banner:get_available_skills.<locals>._compute",
            &[],
            get_available_skills_compute,
            vec![],
            &[("_scan", &scan)],
        );
        let result = call(
            world,
            "hermes_cli.banner:_memo",
            Args::new([text("_available_skills_cache"), compute.clone()]),
        )
        .await?;
        Ok(
            if is_same(
                &result,
                &world.look_up("hermes_cli.banner:_UNCACHED").await?,
            ) {
                NewDict::default().done()
            } else {
                result.clone()
            },
        )
    })
}

/// `hermes_cli.banner:get_available_skills.<locals>._scan`
fn get_available_skills_scan(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let find_all_skills = world.look_up("tools.skills_tool:find_all_skills").await?;
        world
            .call(&find_all_skills, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.banner:get_available_skills.<locals>._compute`
fn get_available_skills_compute(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scan = locals.shared("_scan");
        let all_skills = call(world, "hermes_cli.banner:_quiet", Args::new([scan.get()])).await?;
        if all_skills.is_none() {
            return world.look_up("hermes_cli.banner:_UNCACHED").await;
        }
        let skills_by_category = NewDict::default().done();
        let mut each_1 = Each::of(world, &all_skills).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let skill = thing_2;
            world
                .call(
                    &world
                        .call(
                            &skills_by_category,
                            "setdefault",
                            Args::new([
                                {
                                    let first_3 = world
                                        .call(&skill, "get", Args::new([text("category")]))
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("general")
                                    }
                                },
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "append",
                    Args::new([item(world, &skill, &text("name")).await?]),
                )
                .await?;
        }
        Ok(skills_by_category.clone())
    })
}

/// `hermes_cli.banner:_resolve_repo_dir`
fn resolve_repo_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut repo_dir = call(
            world,
            "hermes_cli.banner:Path",
            Args::new([call(world, "hermes_cli.banner:project_root_str", Args::default()).await?]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &repo_dir, &text(".git")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            repo_dir = op(
                world,
                Op::Div,
                &call(world, "hermes_cli.banner:get_hermes_home", Args::default()).await?,
                &text("hermes-agent"),
            )
            .await?;
        }
        Ok(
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
                repo_dir.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.banner:get_git_banner_state`
fn get_git_banner_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.take("repo_dir");
        if !repo_dir.is_none() {
            return call(
                world,
                "hermes_cli.banner:_compute_git_banner_state",
                Args::new([repo_dir.clone()]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.banner:_memo",
            Args::new([
                text("_git_banner_state_cache"),
                world
                    .look_up("hermes_cli.banner:_compute_git_banner_state")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.banner:_baked_banner_state`
fn baked_banner_state(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let baked = world.closure(
            "hermes_cli.banner:_baked_banner_state.<locals>._baked",
            &[],
            baked_banner_state_baked,
            vec![],
            &[],
        );
        let baked_2 = call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([baked.clone()]),
        )
        .await?;
        Ok(if world.is_true(&baked_2).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(text("upstream"), baked_2.clone());
                new_1.put(text("local"), baked_2.clone());
                new_1.put(text("ahead"), Val::Int(0));
                new_1.done()
            }
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.banner:_baked_banner_state.<locals>._baked`
fn baked_banner_state_baked(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_code_identity = world
            .look_up("hermes_cli.version_info:get_code_identity")
            .await?;
        world
            .call(
                &world
                    .call(&get_code_identity, "__call__", Args::default())
                    .await?,
                "get",
                Args::new([text("short_sha")]),
            )
            .await
    })
}

/// `hermes_cli.banner:_compute_git_banner_state`
fn compute_git_banner_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut repo_dir = locals.take("repo_dir");
        repo_dir = {
            let first_1 = repo_dir.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.banner:_resolve_repo_dir",
                    Args::default(),
                )
                .await?
            }
        };
        if repo_dir.is_none() {
            return call(
                world,
                "hermes_cli.banner:_baked_banner_state",
                Args::default(),
            )
            .await;
        }
        let [part_5, part_6] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_2 = Vec::new();
                    let mut each_3 =
                        Each::of(world, &Val::tuple([text("origin/main"), text("HEAD")])).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let rev = thing_4;
                        all_2.push(
                            world
                                .call(
                                    &world.look_up("hermes_cli.banner:source_check").await?,
                                    "_git_stdout",
                                    Args::new([list(vec![
                                        text("rev-parse"),
                                        text("--short=8"),
                                        rev.clone(),
                                    ])])
                                    .with("cwd", repo_dir.clone()),
                                )
                                .await?,
                        );
                    }
                    all_2
                }))
                .await?,
        )
        .await?;
        let upstream = part_5;
        let local = part_6;
        if !world.is_true(&upstream).await? || !world.is_true(&local).await? {
            return call(
                world,
                "hermes_cli.banner:_baked_banner_state",
                Args::default(),
            )
            .await;
        }
        let ahead = {
            let first_7 = world
                .call(
                    &world.look_up("hermes_cli.banner:source_check").await?,
                    "_git_count",
                    Args::new([list(vec![
                        text("rev-list"),
                        text("--count"),
                        text("origin/main..HEAD"),
                    ])])
                    .with("cwd", repo_dir.clone()),
                )
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                Val::Int(0)
            }
        };
        Ok({
            let new_8 = NewDict::default();
            new_8.put(text("upstream"), upstream.clone());
            new_8.put(text("local"), local.clone());
            new_8.put(
                text("ahead"),
                call(
                    world,
                    "builtins:max",
                    Args::new([ahead.clone(), Val::Int(0)]),
                )
                .await?,
            );
            new_8.done()
        })
    })
}

/// `hermes_cli.banner:get_latest_release_tag`
fn get_latest_release_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.shared("repo_dir");
        let compute = world.closure(
            "hermes_cli.banner:get_latest_release_tag.<locals>._compute",
            &[],
            get_latest_release_tag_compute,
            vec![],
            &[("repo_dir", &repo_dir)],
        );
        call(
            world,
            "hermes_cli.banner:_memo",
            Args::new([text("_latest_release_cache"), compute.clone()]),
        )
        .await
    })
}

/// `hermes_cli.banner:get_latest_release_tag.<locals>._compute`
fn get_latest_release_tag_compute(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_dir = locals.shared("repo_dir");
        let rd = {
            let first_1 = repo_dir.get();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.banner:_resolve_repo_dir",
                    Args::default(),
                )
                .await?
            }
        };
        let tag = if world.is_true(&rd).await? {
            world
                .call(
                    &world.look_up("hermes_cli.banner:source_check").await?,
                    "_git_stdout",
                    Args::new([list(vec![
                        text("describe"),
                        text("--tags"),
                        text("--abbrev=0"),
                    ])])
                    .with("cwd", rd.clone())
                    .with("timeout", Val::Int(3)),
                )
                .await?
        } else {
            Val::None
        };
        Ok(if world.is_true(&tag).await? {
            Val::tuple([tag.clone(), {
                let mut shown_2 = String::new();
                shown_2 += &shown(
                    world,
                    &world.look_up("hermes_cli.banner:_RELEASE_URL_BASE").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("/");
                shown_2 += &shown(world, &tag, ' ', "").await?;
                Val::from(shown_2)
            }])
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.banner:format_banner_version_label`
fn format_banner_version_label(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_project_root = world.look_up("hermes_cli.config:get_project_root").await?;
        let read_install_stamp = world
            .look_up("hermes_cli.steward:read_install_stamp")
            .await?;
        let is_canary_tag = world
            .look_up("hermes_cli.update_channel:is_canary_tag")
            .await?;
        let stamp = world
            .call(
                &read_install_stamp,
                "__call__",
                Args::new([world
                    .call(&get_project_root, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        let mut channel = Val::None;
        if equal(
            world,
            &world
                .call(&stamp, "get", Args::new([text("distribution")]))
                .await?,
            &text("desktop-app"),
        )
        .await?
        {
            let label = {
                let mut shown_1 = String::new();
                shown_1.push_str("Hermes Agent v");
                shown_1 += &shown(
                    world,
                    &world
                        .get(
                            &call(world, "hermes_cli.banner:get_version_info", Args::default())
                                .await?,
                            "derived_version",
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            };
            if equal(
                world,
                &world
                    .call(&stamp, "get", Args::new([text("source")]))
                    .await?,
                &text("commit-build"),
            )
            .await?
            {
                return Ok({
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &label, ' ', "").await?;
                    shown_2.push_str(" · commit-build · ");
                    shown_2 += &shown(
                        world,
                        &item(
                            world,
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = world
                                        .call(&stamp, "get", Args::new([text("commit")]))
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            &slice(world, Val::None, Val::Int(12), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                });
            }
            if world
                .is_true(&world.call(&stamp, "get", Args::new([text("tag")])).await?)
                .await?
            {
                channel = if world
                    .is_true(
                        &world
                            .call(
                                &is_canary_tag,
                                "__call__",
                                Args::new([item(world, &stamp, &text("tag")).await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    text("canary")
                } else {
                    text("stable")
                };
                return Ok({
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &label, ' ', "").await?;
                    shown_4.push_str(" · ");
                    shown_4 += &shown(world, &channel, ' ', "").await?;
                    Val::from(shown_4)
                });
            }
            if equal(
                world,
                &world
                    .call(&stamp, "get", Args::new([text("payload")]))
                    .await?,
                &text("bootstrap"),
            )
            .await?
            {
                return Ok({
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &label, ' ', "").await?;
                    shown_5.push_str(" · installer");
                    Val::from(shown_5)
                });
            }
            return Ok(label.clone());
        }
        let base = {
            let mut shown_6 = String::new();
            shown_6.push_str("Hermes Agent v");
            shown_6 += &shown(
                world,
                &world
                    .get(
                        &call(world, "hermes_cli.banner:get_version_info", Args::default()).await?,
                        "derived_version",
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(" (");
            shown_6 += &shown(
                world,
                &world.look_up("hermes_cli.banner:RELEASE_DATE").await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(")");
            Val::from(shown_6)
        };
        let configbackendunavailable = world
            .look_up("hermes_cli.config_backend:ConfigBackendUnavailable")
            .await?;
        let user_config_ignored = world
            .look_up("hermes_cli.config_backend:user_config_ignored")
            .await?;
        let read_channel_config = world
            .look_up("hermes_cli.update_channel:read_channel_config")
            .await?;
        let resolve_update_channel = world
            .look_up("hermes_cli.update_channel:resolve_update_channel")
            .await?;
        if world
            .is_true(
                &world
                    .call(&user_config_ignored, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(base.clone());
        }
        let mut done_7 = block(async {
            channel = world
                .call(
                    &resolve_update_channel,
                    "__call__",
                    Args::new([
                        world
                            .call(&read_channel_config, "__call__", Args::default())
                            .await?,
                        world
                            .call(&get_project_root, "__call__", Args::default())
                            .await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.name("builtins:Exception")?,
                    configbackendunavailable.clone(),
                ]),
            )
            .await?
            {
                done_7 = block(async {
                    return Ok(Flow::Return(base.clone()));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !equal(world, &channel, &text("main")).await? {
            let head = world
                .call(
                    &world.look_up("hermes_cli.banner:source_check").await?,
                    "_git_stdout",
                    Args::new([list(vec![text("rev-parse"), text("HEAD")])]).with(
                        "cwd",
                        world
                            .call(&get_project_root, "__call__", Args::default())
                            .await?,
                    ),
                )
                .await?;
            return op(
                world,
                Op::Add,
                &{
                    let mut shown_9 = String::new();
                    shown_9 += &shown(world, &base, ' ', "").await?;
                    shown_9.push_str(" · ");
                    shown_9 += &shown(world, &channel, ' ', "").await?;
                    Val::from(shown_9)
                },
                &if world.is_true(&head).await? {
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str(" · local ");
                        shown_10 += &shown(
                            world,
                            &item(
                                world,
                                &head,
                                &slice(world, Val::None, Val::Int(12), Val::None).await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_10)
                    }
                } else {
                    text("")
                },
            )
            .await;
        }
        let state = call(
            world,
            "hermes_cli.banner:get_git_banner_state",
            Args::default(),
        )
        .await?;
        if !world.is_true(&state).await? {
            return Ok(base.clone());
        }
        let [part_11, part_12] = unpack(
            world,
            &Val::tuple([
                item(world, &state, &text("upstream")).await?,
                item(world, &state, &text("local")).await?,
            ]),
        )
        .await?;
        let upstream = part_11;
        let local = part_12;
        let ahead = call(
            world,
            "builtins:int",
            Args::new([{
                let first_13 = world
                    .call(&state, "get", Args::new([text("ahead")]))
                    .await?;
                if world.is_true(&first_13).await? {
                    first_13
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if (ordered(world, &ahead, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || (equal(world, &upstream, &local).await?)
        {
            return Ok({
                let mut shown_14 = String::new();
                shown_14 += &shown(world, &base, ' ', "").await?;
                shown_14.push_str(" · upstream ");
                shown_14 += &shown(world, &upstream, ' ', "").await?;
                Val::from(shown_14)
            });
        }
        Ok({
            let mut shown_15 = String::new();
            shown_15 += &shown(world, &base, ' ', "").await?;
            shown_15.push_str(" · upstream ");
            shown_15 += &shown(world, &upstream, ' ', "").await?;
            shown_15.push_str(" · local ");
            shown_15 += &shown(world, &local, ' ', "").await?;
            shown_15.push_str(" (+");
            shown_15 += &shown(world, &ahead, ' ', "").await?;
            shown_15.push_str(" carried ");
            shown_15 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.banner:_plural",
                    Args::new([ahead.clone(), text("commit")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_15.push_str(")");
            Val::from(shown_15)
        })
    })
}

/// `hermes_cli.banner:_daemon`
fn daemon(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let target = locals.shared("target");
        world
            .call(
                &call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with(
                            "target",
                            world.closure(
                                "hermes_cli.banner:_daemon.<locals>.<lambda>",
                                &[],
                                daemon_lambda,
                                vec![],
                                &[("target", &target)],
                            ),
                        )
                        .with("name", name.clone())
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

/// `hermes_cli.banner:_daemon.<locals>.<lambda>`
fn daemon_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.shared("target");
        Ok(call(world, "hermes_cli.banner:_quiet", Args::new([target.get()])).await?)
    })
}

/// `hermes_cli.banner:_skip_background_prefetch`
fn skip_background_prefetch(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            (contains(
                world,
                &world.look_up("os:environ").await?,
                &text("PYTEST_CURRENT_TEST"),
            )
            .await?)
                || (contains(world, &world.look_up("sys:modules").await?, &text("pytest")).await?),
        ))
    })
}

/// `hermes_cli.banner:prefetch_update_check`
fn prefetch_update_check(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.banner:_skip_background_prefetch",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.banner:_update_check_done")
                        .await?,
                    "set",
                    Args::default(),
                )
                .await?;
            return Ok(Val::None);
        }
        let run = world.closure(
            "hermes_cli.banner:prefetch_update_check.<locals>._run",
            &[],
            prefetch_update_check_run,
            vec![],
            &[],
        );
        call(
            world,
            "hermes_cli.banner:_daemon",
            Args::new([Val::None, run.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:prefetch_update_check.<locals>._run`
fn prefetch_update_check_run(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        put_global(
            world,
            "hermes_cli.banner",
            "_update_result",
            world
                .call(
                    &world
                        .call(
                            &world.look_up("hermes_cli.banner:source_check").await?,
                            "check_for_updates",
                            Args::default().with("passive", Val::Bool(true)),
                        )
                        .await?,
                    "get",
                    Args::new([text("behind")]),
                )
                .await?,
        )
        .await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.banner:_update_check_done")
                    .await?,
                "set",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:prefetch_banner_data`
fn prefetch_banner_data(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .look_up("hermes_cli.banner:_banner_data_prefetch_started")
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.banner:_skip_background_prefetch",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            put_global(
                world,
                "hermes_cli.banner",
                "_banner_data_prefetch_started",
                Val::Bool(true),
            )
            .await?;
            return Ok(Val::None);
        }
        put_global(
            world,
            "hermes_cli.banner",
            "_banner_data_prefetch_started",
            Val::Bool(true),
        )
        .await?;
        call(
            world,
            "hermes_cli.banner:_daemon",
            Args::new([
                text("banner-data-prefetch"),
                world.closure(
                    "hermes_cli.banner:prefetch_banner_data.<locals>.<lambda>",
                    &[],
                    prefetch_banner_data_lambda,
                    vec![],
                    &[],
                ),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:prefetch_banner_data.<locals>.<lambda>`
fn prefetch_banner_data_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    world
                        .look_up("hermes_cli.banner:get_git_banner_state")
                        .await?,
                    world
                        .look_up("hermes_cli.banner:get_latest_release_tag")
                        .await?,
                    world
                        .look_up("hermes_cli.banner:get_available_skills")
                        .await?,
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let warm = thing_3;
                all_1.push(
                    call(world, "hermes_cli.banner:_quiet", Args::new([warm.clone()])).await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.banner:get_update_result`
fn get_update_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        world
            .call(
                &world
                    .look_up("hermes_cli.banner:_update_check_done")
                    .await?,
                "wait",
                Args::default().with("timeout", timeout.clone()),
            )
            .await?;
        world.look_up("hermes_cli.banner:_update_result").await
    })
}

/// `hermes_cli.banner:_format_update_notice`
fn format_update_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let behind = locals.take("behind");
        let get_managed_update_command = world
            .look_up("hermes_cli.config:get_managed_update_command")
            .await?;
        let recommended_update_command = world
            .look_up("hermes_cli.config:recommended_update_command")
            .await?;
        if ordered(world, &behind, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("[bold yellow]⚠ ");
                shown_1 += &shown(world, &behind, ' ', "").await?;
                shown_1.push_str(" ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.banner:_plural",
                        Args::new([behind.clone(), text("commit")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" behind[/][dim yellow] — run [bold]");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&recommended_update_command, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("[/bold] to update[/]");
                Val::from(shown_1)
            });
        }
        let managed_cmd = world
            .call(&get_managed_update_command, "__call__", Args::default())
            .await?;
        let suffix = if world.is_true(&managed_cmd).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("[dim yellow] — run [bold]");
                shown_2 += &shown(world, &managed_cmd, ' ', "").await?;
                shown_2.push_str("[/bold][/]");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("[bold yellow]⚠ update available[/]");
            shown_3 += &shown(world, &suffix, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.banner:_render_markup_to_ansi`
fn render_markup_to_ansi(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let markup = locals.take("markup");
        let stringio = world.look_up("io:StringIO").await?;
        let console = world.look_up("rich.console:Console").await?;
        let buf = world.call(&stringio, "__call__", Args::default()).await?;
        world
            .call(
                &world
                    .call(
                        &console,
                        "__call__",
                        Args::default()
                            .with("file", buf.clone())
                            .with("force_terminal", Val::Bool(true))
                            .with("color_system", text("truecolor"))
                            .with("highlight", Val::Bool(false)),
                    )
                    .await?,
                "print",
                Args::new([markup.clone()]),
            )
            .await?;
        world
            .call(
                &world.call(&buf, "getvalue", Args::default()).await?,
                "rstrip",
                Args::new([text("\n")]),
            )
            .await
    })
}

/// `hermes_cli.banner:_defer_update_notice`
fn defer_update_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let max_wait = locals.shared("max_wait");
        if world
            .is_true(
                &world
                    .look_up("hermes_cli.banner:_deferred_update_notice_started")
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        put_global(
            world,
            "hermes_cli.banner",
            "_deferred_update_notice_started",
            Val::Bool(true),
        )
        .await?;
        let wait_and_print = world.closure(
            "hermes_cli.banner:_defer_update_notice.<locals>._wait_and_print",
            &[],
            defer_update_notice_wait_and_print,
            vec![],
            &[("max_wait", &max_wait)],
        );
        call(
            world,
            "hermes_cli.banner:_daemon",
            Args::new([text("update-notice"), wait_and_print.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:_defer_update_notice.<locals>._wait_and_print`
fn defer_update_notice_wait_and_print(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let max_wait = locals.shared("max_wait");
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.banner:_update_check_done")
                            .await?,
                        "wait",
                        Args::default().with("timeout", max_wait.get()),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(&world.look_up("hermes_cli.banner:_update_result").await?)
                .await?
        {
            call(
                world,
                "hermes_cli.banner:cprint",
                Args::new([call(
                    world,
                    "hermes_cli.banner:_render_markup_to_ansi",
                    Args::new([call(
                        world,
                        "hermes_cli.banner:_format_update_notice",
                        Args::new([world.look_up("hermes_cli.banner:_update_result").await?]),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:_plural`
fn plural(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        let word = locals.take("word");
        Ok(if equal(world, &n, &Val::Int(1)).await? {
            word.clone()
        } else {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &word, ' ', "").await?;
                shown_1.push_str("s");
                Val::from(shown_1)
            }
        })
    })
}

/// `hermes_cli.banner:_format_context_length`
fn format_context_length(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tokens = locals.take("tokens");
        let mut val = Val::None;
        let mut rounded = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("M"), Val::Int(1_000_000)]),
                Val::tuple([text("K"), Val::Int(1000)]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let unit = part_3;
            let div = part_4;
            if ordered(world, &tokens, &div, std::cmp::Ordering::is_ge).await? {
                val = op(world, Op::Div, &tokens, &div).await?;
                rounded = call(world, "builtins:round", Args::new([val.clone()])).await?;
                return Ok(
                    if ordered(
                        world,
                        &call(
                            world,
                            "builtins:abs",
                            Args::new([op(world, Op::Sub, &val, &rounded).await?]),
                        )
                        .await?,
                        &Val::Float(0.05),
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        {
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &rounded, ' ', "").await?;
                            shown_5 += &shown(world, &unit, ' ', "").await?;
                            Val::from(shown_5)
                        }
                    } else {
                        {
                            let mut shown_6 = String::new();
                            shown_6 += &shown(world, &val, ' ', ".1f").await?;
                            shown_6 += &shown(world, &unit, ' ', "").await?;
                            Val::from(shown_6)
                        }
                    },
                );
            }
        }
        call(world, "builtins:str", Args::new([tokens.clone()])).await
    })
}

/// `hermes_cli.banner:_display_toolset_name`
fn display_toolset_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let toolset_name = locals.take("toolset_name");
        Ok(if world.is_true(&toolset_name).await? {
            world
                .call(&toolset_name, "removesuffix", Args::new([text("_tools")]))
                .await?
        } else {
            text("unknown")
        })
    })
}

/// `hermes_cli.banner:_short_label`
fn short_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([name.clone()])).await?,
                &Val::Int(28),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &name,
                        &slice(world, Val::None, Val::Int(25), Val::None).await?,
                    )
                    .await?,
                    &text("..."),
                )
                .await?
            } else {
                name.clone()
            },
        )
    })
}

/// `hermes_cli.banner:_banner_snapshot_path`
fn banner_snapshot_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(world, "hermes_cli.banner:get_hermes_home", Args::default()).await?,
                &text("cache"),
            )
            .await?,
            &text("banner_snapshot.json"),
        )
        .await
    })
}

/// `hermes_cli.banner:banner_snapshot_fingerprint`
fn banner_snapshot_fingerprint(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hashlib = world.look_up("hashlib").await?;
        let inputs = world.closure(
            "hermes_cli.banner:banner_snapshot_fingerprint.<locals>._inputs",
            &[],
            banner_snapshot_fingerprint_inputs,
            vec![],
            &[],
        );
        let paths = call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([inputs.clone()]),
        )
        .await?;
        if paths.is_none() {
            return Ok(Val::None);
        }
        let parts = list(vec![{
            let mut shown_1 = String::new();
            shown_1.push_str("v");
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.banner:_BANNER_SNAPSHOT_VERSION")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        }]);
        let mut each_2 = Each::of(world, &paths).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let p = thing_3;
            let st = call(
                world,
                "hermes_cli.banner:_quiet",
                Args::new([world.get(&p, "stat").await?]),
            )
            .await?;
            world
                .call(
                    &parts,
                    "append",
                    Args::new([if world.is_true(&st).await? {
                        {
                            let mut shown_4 = String::new();
                            shown_4 +=
                                &shown(world, &world.get(&p, "name").await?, ' ', "").await?;
                            shown_4.push_str(":");
                            shown_4 +=
                                &shown(world, &world.get(&st, "st_mtime_ns").await?, ' ', "")
                                    .await?;
                            shown_4.push_str(":");
                            shown_4 +=
                                &shown(world, &world.get(&st, "st_size").await?, ' ', "").await?;
                            Val::from(shown_4)
                        }
                    } else {
                        {
                            let mut shown_5 = String::new();
                            shown_5 +=
                                &shown(world, &world.get(&p, "name").await?, ' ', "").await?;
                            shown_5.push_str(":absent");
                            Val::from(shown_5)
                        }
                    }]),
                )
                .await?;
        }
        let version_info =
            call(world, "hermes_cli.banner:get_version_info", Args::default()).await?;
        world
            .call(
                &parts,
                "append",
                Args::new([{
                    let first_6 = world.get(&version_info, "commit").await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        world.get(&version_info, "derived_version").await?
                    }
                }]),
            )
            .await?;
        let state = call(
            world,
            "hermes_cli.banner:get_git_banner_state",
            Args::default(),
        )
        .await?;
        if world.is_true(&state).await? {
            world
                .call(
                    &parts,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&state, "get", Args::new([text("local"), text("")]))
                            .await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &world
                    .call(
                        &hashlib,
                        "sha256",
                        Args::new([world
                            .call(
                                &world
                                    .call(&text("|"), "join", Args::new([parts.clone()]))
                                    .await?,
                                "encode",
                                Args::new([text("utf-8")]),
                            )
                            .await?]),
                    )
                    .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.banner:banner_snapshot_fingerprint.<locals>._inputs`
fn banner_snapshot_fingerprint_inputs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        Ok(Val::tuple([
            world
                .call(&get_config_path, "__call__", Args::default())
                .await?,
            op(
                world,
                Op::Div,
                &call(world, "hermes_cli.banner:get_hermes_home", Args::default()).await?,
                &text(".env"),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.banner:load_banner_snapshot`
fn load_banner_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled_toolsets = locals.take("enabled_toolsets");
        let blob = call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([world.closure(
                "hermes_cli.banner:load_banner_snapshot.<locals>.<lambda>",
                &[],
                load_banner_snapshot_lambda,
                vec![],
                &[],
            )]),
        )
        .await?;
        if !(world
            .is_instance(&blob, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let fp = call(
            world,
            "hermes_cli.banner:banner_snapshot_fingerprint",
            Args::default(),
        )
        .await?;
        if !world.is_true(&fp).await?
            || (!equal(
                world,
                &world
                    .call(&blob, "get", Args::new([text("fingerprint")]))
                    .await?,
                &fp,
            )
            .await?)
            || (!equal(
                world,
                &world
                    .call(&blob, "get", Args::new([text("enabled_toolsets")]))
                    .await?,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([{
                        let first_1 = enabled_toolsets.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_instance(
                    &world.call(&blob, "get", Args::new([text("tools")])).await?,
                    &world.name("builtins:list")?,
                )
                .await?)
            || !({
                let mut found_2 = true;
                let mut each_4 = Each::of(
                    world,
                    &Val::tuple([
                        text("toolset_map"),
                        text("availability"),
                        text("skills_by_category"),
                    ]),
                )
                .await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let k = thing_5;
                    if !(world
                        .is_instance(
                            &world.call(&blob, "get", Args::new([k.clone()])).await?,
                            &world.name("builtins:dict")?,
                        )
                        .await?)
                    {
                        found_2 = false;
                        break 'search_3;
                    }
                }
                found_2
            })
        {
            return Ok(Val::None);
        }
        Ok(blob.clone())
    })
}

/// `hermes_cli.banner:load_banner_snapshot.<locals>.<lambda>`
fn load_banner_snapshot_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "json:loads",
            Args::new([world
                .call(
                    &call(
                        world,
                        "hermes_cli.banner:_banner_snapshot_path",
                        Args::default(),
                    )
                    .await?,
                    "read_text",
                    Args::default().with("encoding", text("utf-8-sig")),
                )
                .await?]),
        )
        .await?)
    })
}

/// `hermes_cli.banner:save_banner_snapshot`
fn save_banner_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tools = locals.take("tools");
        let enabled_toolsets = locals.take("enabled_toolsets");
        let availability = locals.take("availability");
        let toolset_map = locals.take("toolset_map");
        let fp = call(
            world,
            "hermes_cli.banner:banner_snapshot_fingerprint",
            Args::default(),
        )
        .await?;
        if !world.is_true(&fp).await? {
            return Ok(Val::None);
        }
        let payload = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(text("fingerprint"), fp.clone());
            new_1.put(
                text("enabled_toolsets"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([{
                        let first_2 = enabled_toolsets.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(
                text("tools"),
                list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &tools).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let t = thing_5;
                        if !(world.is_instance(&t, &world.name("builtins:dict")?).await?
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &world
                                                .call(
                                                    &t,
                                                    "get",
                                                    Args::new([
                                                        text("function"),
                                                        NewDict::default().done(),
                                                    ]),
                                                )
                                                .await?,
                                            "get",
                                            Args::new([text("name")]),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            continue;
                        }
                        all_3.push({
                            let new_6 = NewDict::default();
                            new_6.put(text("function"), {
                                let new_7 = NewDict::default();
                                new_7.put(
                                    text("name"),
                                    item(
                                        world,
                                        &item(world, &t, &text("function")).await?,
                                        &text("name"),
                                    )
                                    .await?,
                                );
                                new_7.done()
                            });
                            new_6.done()
                        });
                    }
                    all_3
                }),
            );
            new_1.put(text("toolset_map"), toolset_map.clone());
            new_1.put(text("availability"), {
                let new_8 = NewDict::default();
                new_8.put(
                    text("unavailable_toolsets"),
                    world
                        .call(
                            &availability,
                            "get",
                            Args::new([text("unavailable_toolsets"), list(vec![])]),
                        )
                        .await?,
                );
                new_8
                    .all(
                        &{
                            let new_9 = NewDict::default();
                            let mut each_10 = Each::of(
                                world,
                                &Val::tuple([text("lazy_tools"), text("disabled_tools")]),
                            )
                            .await?;
                            while let Some(thing_11) = each_10.next(world).await? {
                                let k = thing_11;
                                new_9.put(
                                    k.clone(),
                                    call(
                                        world,
                                        "builtins:list",
                                        Args::new([world
                                            .call(
                                                &availability,
                                                "get",
                                                Args::new([k.clone(), list(vec![])]),
                                            )
                                            .await?]),
                                    )
                                    .await?,
                                );
                            }
                            new_9.done()
                        },
                        world,
                    )
                    .await?;
                new_8.done()
            });
            new_1.put(
                text("skills_by_category"),
                call(
                    world,
                    "hermes_cli.banner:get_available_skills",
                    Args::default(),
                )
                .await?,
            );
            new_1.done()
        });
        let write = world.closure(
            "hermes_cli.banner:save_banner_snapshot.<locals>._write",
            &[],
            save_banner_snapshot_write,
            vec![],
            &[("payload", &payload)],
        );
        call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([write.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:save_banner_snapshot.<locals>._write`
fn save_banner_snapshot_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.shared("payload");
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        world
            .call(
                &atomic_json_write,
                "__call__",
                Args::new([
                    call(
                        world,
                        "hermes_cli.banner:_banner_snapshot_path",
                        Args::default(),
                    )
                    .await?,
                    payload.get(),
                ])
                .with("indent", Val::None)
                .with("mode", Val::Int(384)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:compute_toolset_availability`
fn compute_toolset_availability(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut enabled_toolsets = locals.take("enabled_toolsets");
        let check_tool_availability = world
            .look_up("tools.schemas:check_tool_availability")
            .await?;
        let toolset_requirements = world.look_up("tools.schemas:TOOLSET_REQUIREMENTS").await?;
        enabled_toolsets = {
            let first_1 = enabled_toolsets.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        let [part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &check_tool_availability,
                    "__call__",
                    Args::default().with("quiet", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        let _unused = part_2;
        let mut unavailable_toolsets = part_3;
        let enabled_ts = set(world, {
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &enabled_toolsets).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let t = thing_6;
                all_4.push(call(world, "builtins:str", Args::new([t.clone()])).await?);
            }
            all_4
        })
        .await?;
        if world.is_true(&enabled_ts).await? {
            unavailable_toolsets = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &unavailable_toolsets).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let item_2 = thing_9;
                    if !(contains(
                        world,
                        &enabled_ts,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &item_2,
                                    "get",
                                    Args::new([
                                        text("id"),
                                        world
                                            .call(
                                                &item_2,
                                                "get",
                                                Args::new([text("name"), text("")]),
                                            )
                                            .await?,
                                    ]),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_7.push(item_2.clone());
                }
                all_7
            });
        }
        let [part_10, part_11] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:set", Args::default()).await?,
                call(world, "builtins:set", Args::default()).await?,
            ]),
        )
        .await?;
        let lazy_tools = part_10;
        let disabled_tools = part_11;
        let mut each_12 = Each::of(world, &unavailable_toolsets).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let item_ = thing_13;
            let is_lazy = world
                .call(
                    &world
                        .call(
                            &toolset_requirements,
                            "get",
                            Args::new([
                                world
                                    .call(&item_, "get", Args::new([text("name"), text("")]))
                                    .await?,
                                NewDict::default().done(),
                            ]),
                        )
                        .await?,
                    "get",
                    Args::new([text("check_fn")]),
                )
                .await?;
            world
                .call(
                    &if world.is_true(&is_lazy).await? {
                        lazy_tools.clone()
                    } else {
                        disabled_tools.clone()
                    },
                    "update",
                    Args::new([world
                        .call(&item_, "get", Args::new([text("tools"), list(vec![])]))
                        .await?]),
                )
                .await?;
        }
        Ok({
            let new_14 = NewDict::default();
            new_14.put(text("unavailable_toolsets"), unavailable_toolsets.clone());
            new_14.put(
                text("lazy_tools"),
                call(world, "builtins:sorted", Args::new([lazy_tools.clone()])).await?,
            );
            new_14.put(
                text("disabled_tools"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([disabled_tools.clone()]),
                )
                .await?,
            );
            new_14.done()
        })
    })
}

/// `hermes_cli.banner:_mcp_server_line`
fn mcp_server_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let srv = locals.take("srv");
        let dim = locals.take("dim");
        let text_ = locals.take("text");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &srv, &text("name")).await?,
                item(world, &srv, &text("transport")).await?,
            ]),
        )
        .await?;
        let name = part_1;
        let transport = part_2;
        if world
            .is_true(&item(world, &srv, &text("connected")).await?)
            .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("[dim ");
                shown_3 += &shown(world, &dim, ' ', "").await?;
                shown_3.push_str("]");
                shown_3 += &shown(world, &name, ' ', "").await?;
                shown_3.push_str("[/] [");
                shown_3 += &shown(world, &text_, ' ', "").await?;
                shown_3.push_str("](");
                shown_3 += &shown(world, &transport, ' ', "").await?;
                shown_3.push_str(")[/] [dim ");
                shown_3 += &shown(world, &dim, ' ', "").await?;
                shown_3.push_str("]—[/] [");
                shown_3 += &shown(world, &text_, ' ', "").await?;
                shown_3.push_str("]");
                shown_3 +=
                    &shown(world, &item(world, &srv, &text("tools")).await?, ' ', "").await?;
                shown_3.push_str(" tool(s)[/]");
                Val::from(shown_3)
            });
        }
        if equal(
            world,
            &world.call(&srv, "get", Args::new([text("status")])).await?,
            &text("lazy"),
        )
        .await?
        {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("[dim ");
                shown_4 += &shown(world, &dim, ' ', "").await?;
                shown_4.push_str("]");
                shown_4 += &shown(world, &name, ' ', "").await?;
                shown_4.push_str("[/] [");
                shown_4 += &shown(world, &text_, ' ', "").await?;
                shown_4.push_str("](");
                shown_4 += &shown(world, &transport, ' ', "").await?;
                shown_4.push_str(")[/] [dim ");
                shown_4 += &shown(world, &dim, ' ', "").await?;
                shown_4.push_str("]—[/] [");
                shown_4 += &shown(world, &text_, ' ', "").await?;
                shown_4.push_str("]");
                shown_4 +=
                    &shown(world, &item(world, &srv, &text("tools")).await?, ' ', "").await?;
                shown_4.push_str(" tool(s)[/] [dim ");
                shown_4 += &shown(world, &dim, ' ', "").await?;
                shown_4.push_str("](lazy, starts on first use)[/]");
                Val::from(shown_4)
            });
        }
        let status = if world
            .is_true(
                &world
                    .call(&srv, "get", Args::new([text("disabled")]))
                    .await?,
            )
            .await?
        {
            text("disabled")
        } else {
            world.call(&srv, "get", Args::new([text("status")])).await?
        };
        let suffix = world
            .call(
                &{
                    let new_5 = NewDict::default();
                    new_5.put(text("disabled"), {
                        let mut shown_6 = String::new();
                        shown_6.push_str("[dim ");
                        shown_6 += &shown(world, &dim, ' ', "").await?;
                        shown_6.push_str("]— disabled[/]");
                        Val::from(shown_6)
                    });
                    new_5.put(text("connecting"), text("[yellow]— connecting[/]"));
                    new_5.put(text("configured"), {
                        let mut shown_7 = String::new();
                        shown_7.push_str("[dim ");
                        shown_7 += &shown(world, &dim, ' ', "").await?;
                        shown_7.push_str("]— configured[/]");
                        Val::from(shown_7)
                    });
                    new_5.done()
                },
                "get",
                Args::new([status.clone()]),
            )
            .await?;
        if !suffix.is_none() {
            return Ok({
                let mut shown_8 = String::new();
                shown_8.push_str("[dim ");
                shown_8 += &shown(world, &dim, ' ', "").await?;
                shown_8.push_str("]");
                shown_8 += &shown(world, &name, ' ', "").await?;
                shown_8.push_str("[/] [dim](");
                shown_8 += &shown(world, &transport, ' ', "").await?;
                shown_8.push_str(")[/] ");
                shown_8 += &shown(world, &suffix, ' ', "").await?;
                Val::from(shown_8)
            });
        }
        call(
            world,
            "hermes_cli.banner:_mcp_failed_line",
            Args::new([
                name.clone(),
                transport.clone(),
                world.call(&srv, "get", Args::new([text("error")])).await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.banner:_mcp_failed_line`
fn mcp_failed_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let transport = locals.take("transport");
        let error = locals.take("error");
        let escape = world.look_up("rich.markup:escape").await?;
        let reason = {
            let first_1 = world
                .call(
                    &escape,
                    "__call__",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &text(" "),
                                "join",
                                Args::new([world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_2 = error.clone();
                                                if world.is_true(&first_2).await? {
                                                    first_2
                                                } else {
                                                    text("")
                                                }
                                            }]),
                                        )
                                        .await?,
                                        "split",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                        &slice(world, Val::None, Val::Int(120), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("no details recorded")
            }
        };
        let next_cmd = if world
            .is_true(
                &call(
                    world,
                    "re:search",
                    Args::new([
                        text("\\b401\\b|unauthori[sz]ed"),
                        reason.clone(),
                        world.look_up("re:IGNORECASE").await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            {
                let mut shown_3 = String::new();
                shown_3.push_str("hermes mcp login ");
                shown_3 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            {
                let mut shown_4 = String::new();
                shown_4.push_str("hermes mcp test ");
                shown_4 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_4)
            }
        };
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("[red]");
            shown_5 += &shown(world, &name, ' ', "").await?;
            shown_5.push_str("[/] [dim](");
            shown_5 += &shown(world, &transport, ' ', "").await?;
            shown_5.push_str(")[/] [red]— could not connect:[/] ");
            shown_5 += &shown(world, &reason, ' ', "").await?;
            shown_5.push_str(" [dim]— run `");
            shown_5 += &shown(world, &next_cmd, ' ', "").await?;
            shown_5.push_str("`[/]");
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.banner:_truncate_tool_names`
fn truncate_tool_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_names = locals.take("tool_names");
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&text(", "), "join", Args::new([tool_names.clone()]))
                    .await?]),
            )
            .await?,
            &Val::Int(45),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return call(world, "builtins:list", Args::new([tool_names.clone()])).await;
        }
        let short_names = list(vec![]);
        let mut length = Val::Int(0);
        let mut each_1 = Each::of(world, &tool_names).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &length,
                        &call(world, "builtins:len", Args::new([name.clone()])).await?,
                    )
                    .await?,
                    &Val::Int(2),
                )
                .await?,
                &Val::Int(42),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(&short_names, "append", Args::new([Val::None]))
                    .await?;
                break;
            }
            world
                .call(&short_names, "append", Args::new([name.clone()]))
                .await?;
            length = change(
                world,
                Op::Add,
                &length,
                &op(
                    world,
                    Op::Add,
                    &call(world, "builtins:len", Args::new([name.clone()])).await?,
                    &Val::Int(2),
                )
                .await?,
            )
            .await?;
        }
        Ok(short_names.clone())
    })
}

/// `hermes_cli.banner:_pack_skill_names`
fn pack_skill_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skill_names = locals.take("skill_names");
        let avail = locals.take("avail");
        let parts = list(vec![]);
        let mut length = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([skill_names.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let name = part_4;
            let needed = op(
                world,
                Op::Add,
                &if world.is_true(&parts).await? {
                    Val::Int(2)
                } else {
                    Val::Int(0)
                },
                &call(world, "builtins:len", Args::new([name.clone()])).await?,
            )
            .await?;
            let after = op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([skill_names.clone()])).await?,
                &op(world, Op::Add, &i, &Val::Int(1)).await?,
            )
            .await?;
            let ind_len = if ordered(world, &after, &Val::Int(0), std::cmp::Ordering::is_gt).await?
            {
                call(
                    world,
                    "builtins:len",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str(", +");
                        shown_5 += &shown(world, &after, ' ', "").await?;
                        shown_5.push_str(" more");
                        Val::from(shown_5)
                    }]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            if world.is_true(&parts).await?
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &length, &needed).await?,
                        &ind_len,
                    )
                    .await?,
                    &avail,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("+");
                            shown_6 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &call(world, "builtins:len", Args::new([skill_names.clone()]))
                                        .await?,
                                    &call(world, "builtins:len", Args::new([parts.clone()]))
                                        .await?,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6.push_str(" more");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
                break;
            }
            world
                .call(&parts, "append", Args::new([name.clone()]))
                .await?;
            length = change(world, Op::Add, &length, &needed).await?;
        }
        world
            .call(&text(", "), "join", Args::new([parts.clone()]))
            .await
    })
}

/// `hermes_cli.banner:_moa_aggregator_label`
fn moa_aggregator_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let preset_name = locals.take("preset_name");
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let normalize_moa_config = world
            .look_up("hermes_cli.moa_config:normalize_moa_config")
            .await?;
        let preset = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &normalize_moa_config,
                                "__call__",
                                Args::new([{
                                    let first_1 = world
                                        .call(
                                            &world
                                                .call(&load_config, "__call__", Args::default())
                                                .await?,
                                            "get",
                                            Args::new([text("moa")]),
                                        )
                                        .await?;
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        NewDict::default().done()
                                    }
                                }]),
                            )
                            .await?,
                        "get",
                        Args::new([text("presets"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([preset_name.clone()]),
            )
            .await?;
        let model = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = world
                    .call(
                        &{
                            let first_3 = world
                                .call(
                                    &{
                                        let first_4 = preset.clone();
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("aggregator")]),
                                )
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("model")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        item(
            world,
            &world.call(&model, "split", Args::new([text("/")])).await?,
            &Val::Int(-1),
        )
        .await
    })
}

/// `hermes_cli.banner:_mcp_configured`
fn mcp_configured(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let native = world.closure(
            "hermes_cli.banner:_mcp_configured.<locals>._native",
            &[],
            mcp_configured_native,
            vec![],
            &[],
        );
        let portable = world.closure(
            "hermes_cli.banner:_mcp_configured.<locals>._portable",
            &[],
            mcp_configured_portable,
            vec![],
            &[],
        );
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.banner:_quiet",
                Args::new([native.clone(), Val::Bool(true)]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.banner:_quiet",
                    Args::new([portable.clone(), Val::Bool(true)]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.banner:_mcp_configured.<locals>._native`
fn mcp_configured_native(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &{
                        let first_1 = world
                            .call(&load_config, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("mcp_servers")]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.banner:_mcp_configured.<locals>._portable`
fn mcp_configured_portable(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_portable_mcp_server_names_nowait = world
            .look_up("hermes_cli.plugins:get_portable_mcp_server_names_nowait")
            .await?;
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &get_portable_mcp_server_names_nowait,
                    "__call__",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.banner:_probe_mcp_status`
fn probe_mcp_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_mcp_status = world.look_up("tools.mcp.manager:get_mcp_status").await?;
        world
            .call(&get_mcp_status, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.banner:_codex_runtime_active`
fn codex_runtime_active(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_current_runtime = world
            .look_up("hermes_cli.codex_runtime_switch:get_current_runtime")
            .await?;
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &get_current_runtime,
                        "__call__",
                        Args::new([world
                            .call(&load_config, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                &text("codex_app_server"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.banner:_active_profile_name`
fn active_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        world
            .call(&get_active_profile_name, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.banner:_banner_left_lines`
fn banner_left_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.shared("model");
        let cwd = locals.take("cwd");
        let session_id = locals.take("session_id");
        let context_length = locals.take("context_length");
        let provider = locals.take("provider");
        let accent = locals.take("accent");
        let dim = locals.shared("dim");
        let context_pinned = locals.take("context_pinned");
        let context_marker = locals.take("context_marker");
        let dim_sep = world.closure(
            "hermes_cli.banner:_banner_left_lines.<locals>._dim_sep",
            &[],
            banner_left_lines_dim_sep,
            vec![Param {
                name: "label",
                kind: "",
                default: None,
            }],
            &[("dim", &dim)],
        );
        let lines = list(vec![]);
        let marker = {
            let first_1 = context_marker.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                if world.is_true(&context_pinned).await? {
                    text("pinned")
                } else {
                    text("")
                }
            }
        };
        let pin = if world.is_true(&marker).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str(" (");
                shown_2 += &shown(world, &marker, ' ', "").await?;
                shown_2.push_str(")");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        let ctx_str = if world.is_true(&context_length).await? {
            world
                .call(
                    &dim_sep,
                    "__call__",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.banner:_format_context_length",
                                Args::new([context_length.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(" context");
                        shown_3 += &shown(world, &pin, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?
        } else {
            text("")
        };
        let nous_str = world
            .call(&dim_sep, "__call__", Args::new([text("Nous Research")]))
            .await?;
        if equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &{
                                let first_6 = provider.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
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
            &text("moa"),
        )
        .await?
        {
            let agg_label = call(
                world,
                "hermes_cli.banner:_quiet",
                Args::new([
                    world.closure(
                        "hermes_cli.banner:_banner_left_lines.<locals>.<lambda>",
                        &[],
                        banner_left_lines_lambda,
                        vec![],
                        &[("model", &model)],
                    ),
                    text(""),
                ]),
            )
            .await?;
            let agg_str = if world.is_true(&agg_label).await? {
                world
                    .call(
                        &dim_sep,
                        "__call__",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("agg ");
                            shown_4 += &shown(world, &agg_label, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?
            } else {
                text("")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("[");
                        shown_5 += &shown(world, &accent, ' ', "").await?;
                        shown_5.push_str("]MoA: ");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.banner:_short_label",
                                Args::new([model.get()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str("[/]");
                        shown_5 += &shown(world, &agg_str, ' ', "").await?;
                        shown_5 += &shown(world, &ctx_str, ' ', "").await?;
                        shown_5 += &shown(world, &nous_str, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        } else if !(world
            .is_true(
                &world
                    .call(
                        &{
                            let first_8 = model.get();
                            if world.is_true(&first_8).await? {
                                first_8
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
            || (equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_9 = model.get();
                                    if world.is_true(&first_9).await? {
                                        first_9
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
                &text("unknown"),
            )
            .await?)
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("[bold red]no model configured[/] [dim ");
                        shown_7 += &shown(world, &dim.get(), ' ', "").await?;
                        shown_7.push_str("]— run /model or hermes setup[/]");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
        } else {
            let model_short = world
                .call(
                    &item(
                        world,
                        &world
                            .call(&model.get(), "split", Args::new([text("/")]))
                            .await?,
                        &Val::Int(-1),
                    )
                    .await?,
                    "removesuffix",
                    Args::new([text(".gguf")]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("[");
                        shown_10 += &shown(world, &accent, ' ', "").await?;
                        shown_10.push_str("]");
                        shown_10 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.banner:_short_label",
                                Args::new([model_short.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_10.push_str("[/]");
                        shown_10 += &shown(world, &ctx_str, ' ', "").await?;
                        shown_10 += &shown(world, &nous_str, ' ', "").await?;
                        Val::from(shown_10)
                    }]),
                )
                .await?;
        }
        if world
            .is_true(&call(world, "os:getenv", Args::new([text("HERMES_YOLO_MODE")])).await?)
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("[bold red]⚠ YOLO mode[/] [dim ");
                        shown_11 += &shown(world, &dim.get(), ' ', "").await?;
                        shown_11.push_str("]— all approval prompts bypassed[/]");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_12 = String::new();
                    shown_12.push_str("[dim ");
                    shown_12 += &shown(world, &dim.get(), ' ', "").await?;
                    shown_12.push_str("]");
                    shown_12 += &shown(world, &cwd, ' ', "").await?;
                    shown_12.push_str("[/]");
                    Val::from(shown_12)
                }]),
            )
            .await?;
        if world.is_true(&session_id).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_13 = String::new();
                        shown_13.push_str("[dim ");
                        shown_13 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.banner:_skin_color",
                                Args::new([text("session_border"), text("#8B8682")]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_13.push_str("]Session: ");
                        shown_13 += &shown(world, &session_id, ' ', "").await?;
                        shown_13.push_str("[/]");
                        Val::from(shown_13)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.banner:_banner_left_lines.<locals>._dim_sep`
fn banner_left_lines_dim_sep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let dim = locals.shared("dim");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str(" [dim ");
            shown_1 += &shown(world, &dim.get(), ' ', "").await?;
            shown_1.push_str("]·[/] [dim ");
            shown_1 += &shown(world, &dim.get(), ' ', "").await?;
            shown_1.push_str("]");
            shown_1 += &shown(world, &label, ' ', "").await?;
            shown_1.push_str("[/]");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.banner:_banner_left_lines.<locals>.<lambda>`
fn banner_left_lines_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.shared("model");
        Ok(call(
            world,
            "hermes_cli.banner:_moa_aggregator_label",
            Args::new([model.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.banner:_banner_tool_lines`
fn banner_tool_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tools = locals.take("tools");
        let unavailable_toolsets = locals.take("unavailable_toolsets");
        let get_toolset_for_tool = locals.take("get_toolset_for_tool");
        let lazy_tools = locals.shared("lazy_tools");
        let disabled_tools = locals.shared("disabled_tools");
        let accent = locals.take("accent");
        let dim = locals.take("dim");
        let text_ = locals.shared("text");
        let lines = list(vec![{
            let mut shown_1 = String::new();
            shown_1.push_str("[bold ");
            shown_1 += &shown(world, &accent, ' ', "").await?;
            shown_1.push_str("]Available Tools[/]");
            Val::from(shown_1)
        }]);
        let toolsets_dict = NewDict::default().done();
        let mut tool_name = Val::None;
        let mut toolset = Val::None;
        let mut each_2 = Each::of(world, &tools).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let tool = thing_3;
            tool_name = item(
                world,
                &item(world, &tool, &text("function")).await?,
                &text("name"),
            )
            .await?;
            toolset = call(
                world,
                "hermes_cli.banner:_display_toolset_name",
                Args::new([{
                    let first_4 = world
                        .call(
                            &get_toolset_for_tool,
                            "__call__",
                            Args::new([tool_name.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("other")
                    }
                }]),
            )
            .await?;
            world
                .call(
                    &world
                        .call(
                            &toolsets_dict,
                            "setdefault",
                            Args::new([toolset.clone(), list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([tool_name.clone()]),
                )
                .await?;
        }
        let mut each_5 = Each::of(world, &unavailable_toolsets).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let item_ = thing_6;
            let names = world
                .call(
                    &toolsets_dict,
                    "setdefault",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.banner:_display_toolset_name",
                            Args::new([world
                                .call(
                                    &item_,
                                    "get",
                                    Args::new([
                                        text("id"),
                                        world
                                            .call(
                                                &item_,
                                                "get",
                                                Args::new([text("name"), text("unknown")]),
                                            )
                                            .await?,
                                    ]),
                                )
                                .await?]),
                        )
                        .await?,
                        list(vec![]),
                    ]),
                )
                .await?;
            let mut each_7 = Each::of(
                world,
                &world
                    .call(&item_, "get", Args::new([text("tools"), list(vec![])]))
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                tool_name = thing_8;
                if !contains(world, &names, &tool_name).await? {
                    world
                        .call(&names, "append", Args::new([tool_name.clone()]))
                        .await?;
                }
            }
        }
        let color_tool = world.closure(
            "hermes_cli.banner:_banner_tool_lines.<locals>._color_tool",
            &[],
            banner_tool_lines_color_tool,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[
                ("disabled_tools", &disabled_tools),
                ("lazy_tools", &lazy_tools),
                ("text", &text_),
            ],
        );
        let sorted_toolsets = call(
            world,
            "builtins:sorted",
            Args::new([world.call(&toolsets_dict, "keys", Args::default()).await?]),
        )
        .await?;
        let mut each_9 = Each::of(
            world,
            &item(
                world,
                &sorted_toolsets,
                &slice(world, Val::None, Val::Int(8), Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            toolset = thing_10;
            let tool_names = call(
                world,
                "hermes_cli.banner:_truncate_tool_names",
                Args::new([call(
                    world,
                    "builtins:sorted",
                    Args::new([item(world, &toolsets_dict, &toolset).await?]),
                )
                .await?]),
            )
            .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("[dim ");
                        shown_11 += &shown(world, &dim, ' ', "").await?;
                        shown_11.push_str("]");
                        shown_11 += &shown(world, &toolset, ' ', "").await?;
                        shown_11.push_str(":[/] ");
                        shown_11 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([list({
                                        let mut all_12 = Vec::new();
                                        let mut each_13 = Each::of(world, &tool_names).await?;
                                        while let Some(thing_14) = each_13.next(world).await? {
                                            let n = thing_14;
                                            all_12.push(
                                                world
                                                    .call(
                                                        &color_tool,
                                                        "__call__",
                                                        Args::new([n.clone()]),
                                                    )
                                                    .await?,
                                            );
                                        }
                                        all_12
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?;
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([sorted_toolsets.clone()])).await?,
            &Val::Int(8),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15.push_str("[dim ");
                        shown_15 += &shown(world, &dim, ' ', "").await?;
                        shown_15.push_str("](and ");
                        shown_15 += &shown(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:len", Args::new([sorted_toolsets.clone()]))
                                    .await?,
                                &Val::Int(8),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_15.push_str(" more toolsets...)[/]");
                        Val::from(shown_15)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.banner:_banner_tool_lines.<locals>._color_tool`
fn banner_tool_lines_color_tool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let disabled_tools = locals.shared("disabled_tools");
        let lazy_tools = locals.shared("lazy_tools");
        let text_ = locals.shared("text");
        if name.is_none() {
            return Ok(text("[dim]...[/]"));
        }
        let color = if contains(world, &disabled_tools.get(), &name).await? {
            text("red")
        } else {
            if contains(world, &lazy_tools.get(), &name).await? {
                text("yellow")
            } else {
                text_.get()
            }
        };
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("[");
            shown_1 += &shown(world, &color, ' ', "").await?;
            shown_1.push_str("]");
            shown_1 += &shown(world, &name, ' ', "").await?;
            shown_1.push_str("[/]");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.banner:_banner_skill_lines`
fn banner_skill_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skills_by_category = locals.take("skills_by_category");
        let skills_enabled = locals.take("skills_enabled");
        let dim = locals.take("dim");
        let text_ = locals.take("text");
        if !world.is_true(&skills_enabled).await? {
            return Ok(list(vec![{
                let mut shown_1 = String::new();
                shown_1.push_str("[dim ");
                shown_1 += &shown(world, &dim, ' ', "").await?;
                shown_1.push_str("]Skills toolset disabled[/]");
                Val::from(shown_1)
            }]));
        }
        if !world.is_true(&skills_by_category).await? {
            return Ok(list(vec![{
                let mut shown_2 = String::new();
                shown_2.push_str("[dim ");
                shown_2 += &shown(world, &dim, ' ', "").await?;
                shown_2.push_str("]No skills installed[/]");
                Val::from(shown_2)
            }]));
        }
        let right_col_width = call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &world
                                .get(
                                    &call(world, "shutil:get_terminal_size", Args::default())
                                        .await?,
                                    "columns",
                                )
                                .await?,
                            &Val::Float(0.6),
                        )
                        .await?]),
                    )
                    .await?,
                    &Val::Int(10),
                )
                .await?,
                Val::Int(30),
            ]),
        )
        .await?;
        let lines = list(vec![]);
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(&skills_by_category, "keys", Args::default())
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let category = thing_4;
            let skills_str = call(
                world,
                "hermes_cli.banner:_pack_skill_names",
                Args::new([
                    call(
                        world,
                        "builtins:sorted",
                        Args::new([item(world, &skills_by_category, &category).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            op(
                                world,
                                Op::Sub,
                                &op(
                                    world,
                                    Op::Sub,
                                    &right_col_width,
                                    &call(world, "builtins:len", Args::new([category.clone()]))
                                        .await?,
                                )
                                .await?,
                                &Val::Int(2),
                            )
                            .await?,
                            Val::Int(20),
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("[dim ");
                        shown_5 += &shown(world, &dim, ' ', "").await?;
                        shown_5.push_str("]");
                        shown_5 += &shown(world, &category, ' ', "").await?;
                        shown_5.push_str(":[/] [");
                        shown_5 += &shown(world, &text_, ' ', "").await?;
                        shown_5.push_str("]");
                        shown_5 += &shown(world, &skills_str, ' ', "").await?;
                        shown_5.push_str("[/]");
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.banner:build_welcome_banner`
fn build_welcome_banner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let console = locals.take("console");
        let model = locals.take("model");
        let cwd = locals.take("cwd");
        let mut tools = locals.take("tools");
        let mut enabled_toolsets = locals.take("enabled_toolsets");
        let session_id = locals.take("session_id");
        let mut get_toolset_for_tool = locals.take("get_toolset_for_tool");
        let context_length = locals.take("context_length");
        let provider = locals.take("provider");
        let mut availability = locals.take("availability");
        let mut skills_by_category = locals.take("skills_by_category");
        let context_pinned = locals.take("context_pinned");
        let context_marker = locals.take("context_marker");
        let panel = world.look_up("rich.panel:Panel").await?;
        let table = world.look_up("rich.table:Table").await?;
        if get_toolset_for_tool.is_none() {
            get_toolset_for_tool = world.look_up("tools.schemas:get_toolset_for_tool").await?;
        }
        tools = {
            let first_1 = tools.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        enabled_toolsets = {
            let first_2 = enabled_toolsets.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                list(vec![])
            }
        };
        if availability.is_none() {
            availability = call(
                world,
                "hermes_cli.banner:compute_toolset_availability",
                Args::new([enabled_toolsets.clone()]),
            )
            .await?;
        }
        let enabled_ts = set(world, {
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &enabled_toolsets).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let t = thing_5;
                all_3.push(call(world, "builtins:str", Args::new([t.clone()])).await?);
            }
            all_3
        })
        .await?;
        let accent = call(
            world,
            "hermes_cli.banner:_skin_color",
            Args::new([text("banner_accent"), text("#FFBF00")]),
        )
        .await?;
        let dim = call(
            world,
            "hermes_cli.banner:_skin_color",
            Args::new([text("banner_dim"), text("#B8860B")]),
        )
        .await?;
        let text_ = call(
            world,
            "hermes_cli.banner:_skin_color",
            Args::new([text("banner_text"), text("#FFF8DC")]),
        )
        .await?;
        let bskin = call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([world.look_up("hermes_cli.banner:_active_skin").await?]),
        )
        .await?;
        let mut left_lines = list(vec![
            text(""),
            {
                let first_6 = call(
                    world,
                    "builtins:getattr",
                    Args::new([bskin.clone(), text("banner_hero"), Val::None]),
                )
                .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    world.look_up("hermes_cli.banner:HERMES_CADUCEUS").await?
                }
            },
            text(""),
        ]);
        left_lines = change(
            world,
            Op::Add,
            &left_lines,
            &call(
                world,
                "hermes_cli.banner:_banner_left_lines",
                Args::new([
                    model.clone(),
                    cwd.clone(),
                    session_id.clone(),
                    context_length.clone(),
                    provider.clone(),
                ])
                .with("accent", accent.clone())
                .with("dim", dim.clone())
                .with("context_pinned", context_pinned.clone())
                .with("context_marker", context_marker.clone()),
            )
            .await?,
        )
        .await?;
        let right_lines = Shared::of(
            call(
                world,
                "hermes_cli.banner:_banner_tool_lines",
                Args::new([
                    tools.clone(),
                    world
                        .call(
                            &availability,
                            "get",
                            Args::new([text("unavailable_toolsets"), list(vec![])]),
                        )
                        .await?,
                    get_toolset_for_tool.clone(),
                ])
                .with(
                    "lazy_tools",
                    call(
                        world,
                        "builtins:set",
                        Args::new([world
                            .call(
                                &availability,
                                "get",
                                Args::new([text("lazy_tools"), list(vec![])]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "disabled_tools",
                    call(
                        world,
                        "builtins:set",
                        Args::new([world
                            .call(
                                &availability,
                                "get",
                                Args::new([text("disabled_tools"), list(vec![])]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .with("accent", accent.clone())
                .with("dim", dim.clone())
                .with("text", text_.clone()),
            )
            .await?,
        );
        let mcp_status = if world
            .is_true(&call(world, "hermes_cli.banner:_mcp_configured", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.banner:_quiet",
                Args::new([
                    world.look_up("hermes_cli.banner:_probe_mcp_status").await?,
                    list(vec![]),
                ]),
            )
            .await?
        } else {
            list(vec![])
        };
        if world.is_true(&mcp_status).await? {
            right_lines.set(
                change(
                    world,
                    Op::Add,
                    &right_lines.get(),
                    &list(vec![text(""), {
                        let mut shown_7 = String::new();
                        shown_7.push_str("[bold ");
                        shown_7 += &shown(world, &accent, ' ', "").await?;
                        shown_7.push_str("]MCP Servers[/]");
                        Val::from(shown_7)
                    }]),
                )
                .await?,
            );
            world
                .call(
                    &right_lines.get(),
                    "extend",
                    Args::new([list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &mcp_status).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let srv = thing_10;
                            all_8.push(
                                call(
                                    world,
                                    "hermes_cli.banner:_mcp_server_line",
                                    Args::new([srv.clone()])
                                        .with("dim", dim.clone())
                                        .with("text", text_.clone()),
                                )
                                .await?,
                            );
                        }
                        all_8
                    })]),
                )
                .await?;
        }
        right_lines.set(
            change(
                world,
                Op::Add,
                &right_lines.get(),
                &list(vec![text(""), {
                    let mut shown_11 = String::new();
                    shown_11.push_str("[bold ");
                    shown_11 += &shown(world, &accent, ' ', "").await?;
                    shown_11.push_str("]Available Skills[/]");
                    Val::from(shown_11)
                }]),
            )
            .await?,
        );
        let skills_enabled = Val::Bool(
            !world.is_true(&enabled_ts).await?
                || (contains(world, &enabled_ts, &text("skills")).await?),
        );
        if !world.is_true(&skills_enabled).await? {
            skills_by_category = NewDict::default().done();
        } else if skills_by_category.is_none() {
            skills_by_category = call(
                world,
                "hermes_cli.banner:get_available_skills",
                Args::default(),
            )
            .await?;
        }
        let total_skills = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_12 = Vec::new();
                let mut each_13 = Each::of(
                    world,
                    &world
                        .call(&skills_by_category, "values", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let s = thing_14;
                    all_12.push(call(world, "builtins:len", Args::new([s.clone()])).await?);
                }
                all_12
            })]),
        )
        .await?;
        right_lines.set(
            change(
                world,
                Op::Add,
                &right_lines.get(),
                &call(
                    world,
                    "hermes_cli.banner:_banner_skill_lines",
                    Args::new([skills_by_category.clone(), skills_enabled.clone()])
                        .with("dim", dim.clone())
                        .with("text", text_.clone()),
                )
                .await?,
            )
            .await?,
        );
        world
            .call(&right_lines.get(), "append", Args::new([text("")]))
            .await?;
        let mcp_connected = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(world, &mcp_status).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let s = thing_17;
                    if !(world
                        .is_true(&item(world, &s, &text("connected")).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_15.push(Val::Int(1));
                }
                all_15
            })]),
        )
        .await?;
        let summary_parts = list(vec![
            {
                let mut shown_18 = String::new();
                shown_18 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([tools.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_18.push_str(" tools");
                Val::from(shown_18)
            },
            {
                let mut shown_19 = String::new();
                shown_19 += &shown(world, &total_skills, ' ', "").await?;
                shown_19.push_str(" skills");
                Val::from(shown_19)
            },
        ]);
        if world.is_true(&mcp_connected).await? {
            world
                .call(
                    &summary_parts,
                    "append",
                    Args::new([{
                        let mut shown_20 = String::new();
                        shown_20 += &shown(world, &mcp_connected, ' ', "").await?;
                        shown_20.push_str(" MCP servers");
                        Val::from(shown_20)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &summary_parts,
                "append",
                Args::new([text("/help for commands")]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.banner:_quiet",
                    Args::new([
                        world
                            .look_up("hermes_cli.banner:_codex_runtime_active")
                            .await?,
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &right_lines.get(),
                    "append",
                    Args::new([{
                        let mut shown_21 = String::new();
                        shown_21.push_str("[bold ");
                        shown_21 += &shown(world, &accent, ' ', "").await?;
                        shown_21.push_str("]Runtime:[/] [");
                        shown_21 += &shown(world, &text_, ' ', "").await?;
                        shown_21.push_str("]codex app-server[/] [dim ");
                        shown_21 += &shown(world, &dim, ' ', "").await?;
                        shown_21.push_str("](terminal/file ops/MCP run inside codex)[/]");
                        Val::from(shown_21)
                    }]),
                )
                .await?;
        }
        let profile_name = call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([world
                .look_up("hermes_cli.banner:_active_profile_name")
                .await?]),
        )
        .await?;
        if world.is_true(&profile_name).await?
            && (!equal(world, &profile_name, &text("default")).await?)
        {
            world
                .call(
                    &right_lines.get(),
                    "append",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22.push_str("[bold ");
                        shown_22 += &shown(world, &accent, ' ', "").await?;
                        shown_22.push_str("]Profile:[/] [");
                        shown_22 += &shown(world, &text_, ' ', "").await?;
                        shown_22.push_str("]");
                        shown_22 += &shown(world, &profile_name, ' ', "").await?;
                        shown_22.push_str("[/]");
                        Val::from(shown_22)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &right_lines.get(),
                "append",
                Args::new([{
                    let mut shown_23 = String::new();
                    shown_23.push_str("[dim ");
                    shown_23 += &shown(world, &dim, ' ', "").await?;
                    shown_23.push_str("]");
                    shown_23 += &shown(
                        world,
                        &world
                            .call(&text(" · "), "join", Args::new([summary_parts.clone()]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_23.push_str("[/]");
                    Val::from(shown_23)
                }]),
            )
            .await?;
        let update_line = world.closure(
            "hermes_cli.banner:build_welcome_banner.<locals>._update_line",
            &[],
            build_welcome_banner_update_line,
            vec![],
            &[("right_lines", &right_lines)],
        );
        call(
            world,
            "hermes_cli.banner:_quiet",
            Args::new([update_line.clone()]),
        )
        .await?;
        let layout_table = world
            .call(
                &table,
                "grid",
                Args::default().with("padding", Val::tuple([Val::Int(0), Val::Int(2)])),
            )
            .await?;
        world
            .call(
                &layout_table,
                "add_column",
                Args::new([text("left")]).with("justify", text("left")),
            )
            .await?;
        world
            .call(
                &layout_table,
                "add_column",
                Args::new([text("right")]).with("justify", text("left")),
            )
            .await?;
        world
            .call(
                &layout_table,
                "add_row",
                Args::new([
                    world
                        .call(&text("\n"), "join", Args::new([left_lines.clone()]))
                        .await?,
                    world
                        .call(&text("\n"), "join", Args::new([right_lines.get()]))
                        .await?,
                ]),
            )
            .await?;
        let mut version_label = call(
            world,
            "hermes_cli.banner:format_banner_version_label",
            Args::default(),
        )
        .await?;
        let release_info = call(
            world,
            "hermes_cli.banner:get_latest_release_tag",
            Args::default(),
        )
        .await?;
        if world.is_true(&release_info).await? {
            version_label = {
                let mut shown_24 = String::new();
                shown_24.push_str("[link=");
                shown_24 += &shown(
                    world,
                    &item(world, &release_info, &Val::Int(1)).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_24.push_str("]");
                shown_24 += &shown(world, &version_label, ' ', "").await?;
                shown_24.push_str("[/link]");
                Val::from(shown_24)
            };
        }
        let outer_panel = world
            .call(
                &panel,
                "__call__",
                Args::new([layout_table.clone()])
                    .with("title", {
                        let mut shown_25 = String::new();
                        shown_25.push_str("[bold ");
                        shown_25 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.banner:_skin_color",
                                Args::new([text("banner_title"), text("#FFD700")]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_25.push_str("]");
                        shown_25 += &shown(world, &version_label, ' ', "").await?;
                        shown_25.push_str("[/]");
                        Val::from(shown_25)
                    })
                    .with(
                        "border_style",
                        call(
                            world,
                            "hermes_cli.banner:_skin_color",
                            Args::new([text("banner_border"), text("#CD7F32")]),
                        )
                        .await?,
                    )
                    .with("padding", Val::tuple([Val::Int(0), Val::Int(2)])),
            )
            .await?;
        world.call(&console, "print", Args::default()).await?;
        if ordered(
            world,
            &world
                .get(
                    &call(world, "shutil:get_terminal_size", Args::default()).await?,
                    "columns",
                )
                .await?,
            &Val::Int(95),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &console,
                    "print",
                    Args::new([{
                        let first_26 = call(
                            world,
                            "builtins:getattr",
                            Args::new([bskin.clone(), text("banner_logo"), Val::None]),
                        )
                        .await?;
                        if world.is_true(&first_26).await? {
                            first_26
                        } else {
                            world.look_up("hermes_cli.banner:HERMES_AGENT_LOGO").await?
                        }
                    }]),
                )
                .await?;
            world.call(&console, "print", Args::default()).await?;
        }
        world
            .call(&console, "print", Args::new([outer_panel.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.banner:build_welcome_banner.<locals>._update_line`
fn build_welcome_banner_update_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let right_lines = locals.shared("right_lines");
        let behind = call(
            world,
            "hermes_cli.banner:get_update_result",
            Args::default().with("timeout", Val::Float(0.05)),
        )
        .await?;
        if behind.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.banner:_update_check_done")
                                .await?,
                            "is_set",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            call(
                world,
                "hermes_cli.banner:_defer_update_notice",
                Args::default(),
            )
            .await?;
        } else if !behind.is_none() && (!equal(world, &behind, &Val::Int(0)).await?) {
            world
                .call(
                    &right_lines.get(),
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.banner:_format_update_notice",
                        Args::new([behind.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.banner:_check_via_pypi", check_via_pypi),
    code!("hermes_cli.banner:check_via_pypi", check_via_pypi_2),
    code!("hermes_cli.banner:_quiet", quiet),
    code!("hermes_cli.banner:cprint", cprint),
    code!("hermes_cli.banner:cprint.<locals>.<lambda>", cprint_lambda),
    code!("hermes_cli.banner:_active_skin", active_skin),
    code!("hermes_cli.banner:_skin_color", skin_color),
    code!(
        "hermes_cli.banner:_skin_color.<locals>.<lambda>",
        skin_color_lambda
    ),
    code!("hermes_cli.banner:_memo", memo),
    code!(
        "hermes_cli.banner:get_available_skills",
        get_available_skills
    ),
    code!(
        "hermes_cli.banner:get_available_skills.<locals>._scan",
        get_available_skills_scan
    ),
    code!(
        "hermes_cli.banner:get_available_skills.<locals>._compute",
        get_available_skills_compute
    ),
    code!("hermes_cli.banner:_resolve_repo_dir", resolve_repo_dir),
    code!(
        "hermes_cli.banner:get_git_banner_state",
        get_git_banner_state
    ),
    code!("hermes_cli.banner:_baked_banner_state", baked_banner_state),
    code!(
        "hermes_cli.banner:_baked_banner_state.<locals>._baked",
        baked_banner_state_baked
    ),
    code!(
        "hermes_cli.banner:_compute_git_banner_state",
        compute_git_banner_state
    ),
    code!(
        "hermes_cli.banner:get_latest_release_tag",
        get_latest_release_tag
    ),
    code!(
        "hermes_cli.banner:get_latest_release_tag.<locals>._compute",
        get_latest_release_tag_compute
    ),
    code!(
        "hermes_cli.banner:format_banner_version_label",
        format_banner_version_label
    ),
    code!("hermes_cli.banner:_daemon", daemon),
    code!("hermes_cli.banner:_daemon.<locals>.<lambda>", daemon_lambda),
    code!(
        "hermes_cli.banner:_skip_background_prefetch",
        skip_background_prefetch
    ),
    code!(
        "hermes_cli.banner:prefetch_update_check",
        prefetch_update_check
    ),
    code!(
        "hermes_cli.banner:prefetch_update_check.<locals>._run",
        prefetch_update_check_run
    ),
    code!(
        "hermes_cli.banner:prefetch_banner_data",
        prefetch_banner_data
    ),
    code!(
        "hermes_cli.banner:prefetch_banner_data.<locals>.<lambda>",
        prefetch_banner_data_lambda
    ),
    code!("hermes_cli.banner:get_update_result", get_update_result),
    code!(
        "hermes_cli.banner:_format_update_notice",
        format_update_notice
    ),
    code!(
        "hermes_cli.banner:_render_markup_to_ansi",
        render_markup_to_ansi
    ),
    code!(
        "hermes_cli.banner:_defer_update_notice",
        defer_update_notice
    ),
    code!(
        "hermes_cli.banner:_defer_update_notice.<locals>._wait_and_print",
        defer_update_notice_wait_and_print
    ),
    code!("hermes_cli.banner:_plural", plural),
    code!(
        "hermes_cli.banner:_format_context_length",
        format_context_length
    ),
    code!(
        "hermes_cli.banner:_display_toolset_name",
        display_toolset_name
    ),
    code!("hermes_cli.banner:_short_label", short_label),
    code!(
        "hermes_cli.banner:_banner_snapshot_path",
        banner_snapshot_path
    ),
    code!(
        "hermes_cli.banner:banner_snapshot_fingerprint",
        banner_snapshot_fingerprint
    ),
    code!(
        "hermes_cli.banner:banner_snapshot_fingerprint.<locals>._inputs",
        banner_snapshot_fingerprint_inputs
    ),
    code!(
        "hermes_cli.banner:load_banner_snapshot",
        load_banner_snapshot
    ),
    code!(
        "hermes_cli.banner:load_banner_snapshot.<locals>.<lambda>",
        load_banner_snapshot_lambda
    ),
    code!(
        "hermes_cli.banner:save_banner_snapshot",
        save_banner_snapshot
    ),
    code!(
        "hermes_cli.banner:save_banner_snapshot.<locals>._write",
        save_banner_snapshot_write
    ),
    code!(
        "hermes_cli.banner:compute_toolset_availability",
        compute_toolset_availability
    ),
    code!("hermes_cli.banner:_mcp_server_line", mcp_server_line),
    code!("hermes_cli.banner:_mcp_failed_line", mcp_failed_line),
    code!(
        "hermes_cli.banner:_truncate_tool_names",
        truncate_tool_names
    ),
    code!("hermes_cli.banner:_pack_skill_names", pack_skill_names),
    code!(
        "hermes_cli.banner:_moa_aggregator_label",
        moa_aggregator_label
    ),
    code!("hermes_cli.banner:_mcp_configured", mcp_configured),
    code!(
        "hermes_cli.banner:_mcp_configured.<locals>._native",
        mcp_configured_native
    ),
    code!(
        "hermes_cli.banner:_mcp_configured.<locals>._portable",
        mcp_configured_portable
    ),
    code!("hermes_cli.banner:_probe_mcp_status", probe_mcp_status),
    code!(
        "hermes_cli.banner:_codex_runtime_active",
        codex_runtime_active
    ),
    code!(
        "hermes_cli.banner:_active_profile_name",
        active_profile_name
    ),
    code!("hermes_cli.banner:_banner_left_lines", banner_left_lines),
    code!(
        "hermes_cli.banner:_banner_left_lines.<locals>._dim_sep",
        banner_left_lines_dim_sep
    ),
    code!(
        "hermes_cli.banner:_banner_left_lines.<locals>.<lambda>",
        banner_left_lines_lambda
    ),
    code!("hermes_cli.banner:_banner_tool_lines", banner_tool_lines),
    code!(
        "hermes_cli.banner:_banner_tool_lines.<locals>._color_tool",
        banner_tool_lines_color_tool
    ),
    code!("hermes_cli.banner:_banner_skill_lines", banner_skill_lines),
    code!(
        "hermes_cli.banner:build_welcome_banner",
        build_welcome_banner
    ),
    code!(
        "hermes_cli.banner:build_welcome_banner.<locals>._update_line",
        build_welcome_banner_update_line
    ),
];
