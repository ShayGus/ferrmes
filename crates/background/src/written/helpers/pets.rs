//! `hermes_cli.pets` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.pets:_err`
fn err(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        call(
            world,
            "builtins:print",
            Args::new([msg.clone()]).with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.pets:_cmd_list`
fn cmd_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let store = world.look_up("agent.pet.store").await?;
        if world
            .is_true(&world.get(&args_, "installed").await?)
            .await?
        {
            let pets = world
                .call(&store, "installed_pets", Args::default())
                .await?;
            if !world.is_true(&pets).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("No pets installed. Try: hermes pets install boba")]),
                )
                .await?;
                return Ok(Val::Int(0));
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Installed pets (");
                    shown_1 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([pets.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("):");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            let mut each_2 = Each::of(world, &pets).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pet = thing_3;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("  ");
                        shown_4 +=
                            &shown(world, &world.get(&pet, "slug").await?, ' ', "<24").await?;
                        shown_4.push_str(" ");
                        shown_4 +=
                            &shown(world, &world.get(&pet, "display_name").await?, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            }
            return Ok(Val::Int(0));
        }
        let manifesterror = world.look_up("agent.pet.manifest:ManifestError").await?;
        let fetch_manifest = world.look_up("agent.pet.manifest:fetch_manifest").await?;
        let mut entries = Val::None;
        let mut done_5 = block(async {
            entries = world
                .call(&fetch_manifest, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &manifesterror).await? {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
                    call(
                        world,
                        "hermes_cli.pets:_err",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("✗ ");
                            shown_7 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let query = world
            .call(
                &world
                    .call(
                        &{
                            let first_8 = world.get(&args_, "query").await?;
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
                "lower",
                Args::default(),
            )
            .await?;
        if world.is_true(&query).await? {
            entries = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &entries).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let e = thing_11;
                    if !((contains(
                        world,
                        &world
                            .call(&world.get(&e, "slug").await?, "lower", Args::default())
                            .await?,
                        &query,
                    )
                    .await?)
                        || (contains(
                            world,
                            &world
                                .call(
                                    &world.get(&e, "display_name").await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &query,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_9.push(e.clone());
                }
                all_9
            });
        }
        let limit = {
            let first_12 = world.get(&args_, "limit").await?;
            if world.is_true(&first_12).await? {
                first_12
            } else {
                Val::Int(0)
            }
        };
        let shown_ = if ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            item(
                world,
                &entries,
                &slice(world, Val::None, limit.clone(), Val::None).await?,
            )
            .await?
        } else {
            entries.clone()
        };
        let installed = set(world, {
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(
                world,
                &world
                    .call(&store, "installed_pets", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let p = thing_15;
                all_13.push(world.get(&p, "slug").await?);
            }
            all_13
        })
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_16 = String::new();
                shown_16.push_str("petdex gallery — ");
                shown_16 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([entries.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_16.push_str(" pet(s)");
                shown_16 += &shown(
                    world,
                    &if world.is_true(&query).await? {
                        op(
                            world,
                            Op::Add,
                            &text(" matching "),
                            &call(world, "builtins:repr", Args::new([query.clone()])).await?,
                        )
                        .await?
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_16.push_str(":");
                Val::from(shown_16)
            }]),
        )
        .await?;
        let mut each_17 = Each::of(world, &shown_).await?;
        while let Some(thing_18) = each_17.next(world).await? {
            let entry = thing_18;
            let mark = if contains(world, &installed, &world.get(&entry, "slug").await?).await? {
                text("✓")
            } else {
                text(" ")
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_19 = String::new();
                    shown_19.push_str("  ");
                    shown_19 += &shown(world, &mark, ' ', "").await?;
                    shown_19.push_str(" ");
                    shown_19 +=
                        &shown(world, &world.get(&entry, "slug").await?, ' ', "<28").await?;
                    shown_19.push_str(" ");
                    shown_19 +=
                        &shown(world, &world.get(&entry, "display_name").await?, ' ', "").await?;
                    shown_19.push_str("  (");
                    shown_19 += &shown(world, &world.get(&entry, "kind").await?, ' ', "").await?;
                    shown_19.push_str(")");
                    Val::from(shown_19)
                }]),
            )
            .await?;
        }
        if world.is_true(&limit).await?
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([entries.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_20 = String::new();
                    shown_20.push_str("  … ");
                    shown_20 += &shown(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:len", Args::new([entries.clone()])).await?,
                            &limit,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_20.push_str(" more (use --limit 0 or --query to filter)");
                    Val::from(shown_20)
                }]),
            )
            .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([text("\nInstall one with: hermes pets install <slug>")]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.pets:_cmd_install`
fn cmd_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let store = world.look_up("agent.pet.store").await?;
        let manifesterror = world.look_up("agent.pet.manifest:ManifestError").await?;
        let slug = world
            .call(&world.get(&args_, "slug").await?, "strip", Args::default())
            .await?;
        let mut pet = Val::None;
        let mut done_1 = block(async {
            pet = world
                .call(
                    &store,
                    "install_pet",
                    Args::new([slug.clone()]).with("force", world.get(&args_, "force").await?),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.get(&store, "PetStoreError").await?,
                    manifesterror.clone(),
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.pets:_err",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("✗ install failed: ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("✓ installed ");
                shown_4 += &shown(world, &world.get(&pet, "display_name").await?, ' ', "").await?;
                shown_4.push_str(" → ");
                shown_4 += &shown(world, &world.get(&pet, "directory").await?, ' ', "").await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        if world.is_true(&world.get(&args_, "select").await?).await?
            || !(world
                .is_true(&call(world, "hermes_cli.pets:_has_active_pet", Args::default()).await?)
                .await?)
        {
            call(
                world,
                "hermes_cli.pets:_set_active",
                Args::new([slug.clone()]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("✓ ");
                    shown_5 +=
                        &shown(world, &world.get(&pet, "display_name").await?, ' ', "").await?;
                    shown_5.push_str(" is now the active pet (display.pet.slug=");
                    shown_5 += &shown(world, &slug, ' ', "").await?;
                    shown_5.push_str(", enabled)");
                    Val::from(shown_5)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("  Make it active with: hermes pets select ");
                    shown_6 += &shown(world, &slug, ' ', "").await?;
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.pets:_cmd_remove`
fn cmd_remove(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let store = world.look_up("agent.pet.store").await?;
        let slug = world
            .call(&world.get(&args_, "slug").await?, "strip", Args::default())
            .await?;
        if world
            .is_true(
                &world
                    .call(&store, "remove_pet", Args::new([slug.clone()]))
                    .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("✓ removed ");
                    shown_1 += &shown(world, &slug, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "hermes_cli.pets:_err",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("✗ '");
                shown_2 += &shown(world, &slug, ' ', "").await?;
                shown_2.push_str("' is not installed");
                Val::from(shown_2)
            }]),
        )
        .await?;
        Ok(Val::Int(1))
    })
}

/// `hermes_cli.pets:_cmd_select`
fn cmd_select(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let store = world.look_up("agent.pet.store").await?;
        let mut slug = world
            .call(
                &{
                    let first_1 = world.get(&args_, "slug").await?;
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
        if !world.is_true(&slug).await? {
            let pets = world
                .call(&store, "installed_pets", Args::default())
                .await?;
            if !world.is_true(&pets).await? {
                call(
                    world,
                    "hermes_cli.pets:_err",
                    Args::new([text("✗ no pets installed — run: hermes pets install boba")]),
                )
                .await?;
                return Ok(Val::Int(1));
            }
            slug = call(
                world,
                "hermes_cli.pets:_interactive_pick",
                Args::new([pets.clone()]),
            )
            .await?;
            if !world.is_true(&slug).await? {
                return Ok(Val::Int(1));
            }
        }
        let pet = world
            .call(&store, "load_pet", Args::new([slug.clone()]))
            .await?;
        if pet.is_none() || !(world.is_true(&world.get(&pet, "exists").await?).await?) {
            call(
                world,
                "hermes_cli.pets:_err",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("✗ '");
                    shown_2 += &shown(world, &slug, ' ', "").await?;
                    shown_2.push_str("' is not installed — run: hermes pets install ");
                    shown_2 += &shown(world, &slug, ' ', "").await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        call(
            world,
            "hermes_cli.pets:_set_active",
            Args::new([slug.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("✓ active pet set to ");
                shown_3 += &shown(world, &world.get(&pet, "display_name").await?, ' ', "").await?;
                shown_3.push_str(" (display.pet.slug=");
                shown_3 += &shown(world, &slug, ' ', "").await?;
                shown_3.push_str(", enabled)");
                Val::from(shown_3)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.pets:_cmd_off`
fn cmd_off(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.pets:_set_enabled",
            Args::new([Val::Bool(false)]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text("✓ pet disabled (display.pet.enabled=false)")]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.pets:_cmd_scale`
fn cmd_scale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.pets:set_pet_scale",
                Args::new([world.get(&args_, "factor").await?]),
            )
            .await?,
        )
        .await?;
        let scale = part_1;
        let err = part_2;
        if world.is_true(&err).await? {
            call(
                world,
                "hermes_cli.pets:_err",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("✗ ");
                    shown_3 += &shown(world, &err, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("✓ pet scale set to ");
                shown_4 += &shown(world, &scale, ' ', "g").await?;
                shown_4.push_str(" (display.pet.scale)");
                Val::from(shown_4)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.pets:_cmd_show`
fn cmd_show(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let shutil = world.look_up("shutil").await?;
        let time = world.look_up("time").await?;
        let store = world.look_up("agent.pet.store").await?;
        let default_scale = world.look_up("agent.pet.constants:DEFAULT_SCALE").await?;
        let loop_ms = world.look_up("agent.pet.constants:LOOP_MS").await?;
        let state_rows = world.look_up("agent.pet.constants:STATE_ROWS").await?;
        let petstate = world.look_up("agent.pet.constants:PetState").await?;
        let resolve_cols = world.look_up("agent.pet.constants:resolve_cols").await?;
        let build_renderer = world.look_up("agent.pet.render:build_renderer").await?;
        let cfg = call(world, "hermes_cli.pets:_pet_config", Args::default()).await?;
        let slug = {
            let first_2 = world
                .call(
                    &{
                        let first_3 = world.get(&args_, "slug").await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&cfg, "get", Args::new([text("slug"), text("")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?
            }
        };
        let pet = world
            .call(&store, "resolve_active_pet", Args::new([slug.clone()]))
            .await?;
        if pet.is_none() {
            call(
                world,
                "hermes_cli.pets:_err",
                Args::new([text("✗ no pet to show — run: hermes pets install boba")]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let mode_cfg = {
            let first_5 = world.get(&args_, "mode").await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_4 = world
                            .call(&cfg, "get", Args::new([text("render_mode"), text("auto")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("auto")
                        }
                    }]),
                )
                .await?
            }
        };
        let scale = call(
            world,
            "builtins:float",
            Args::new([{
                let first_7 = world.get(&args_, "scale").await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    {
                        let first_6 = world
                            .call(
                                &cfg,
                                "get",
                                Args::new([text("scale"), default_scale.clone()]),
                            )
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            default_scale.clone()
                        }
                    }
                }
            }]),
        )
        .await?;
        let cols = world
            .call(
                &resolve_cols,
                "__call__",
                Args::new([
                    scale.clone(),
                    world
                        .call(&cfg, "get", Args::new([text("unicode_cols"), Val::Int(0)]))
                        .await?,
                ]),
            )
            .await?;
        let renderer = world
            .call(
                &build_renderer,
                "__call__",
                Args::new([world.get(&pet, "spritesheet").await?])
                    .with("configured_mode", mode_cfg.clone())
                    .with("scale", scale.clone())
                    .with("unicode_cols", cols.clone()),
            )
            .await?;
        if !(world
            .is_true(&world.get(&renderer, "available").await?)
            .await?)
        {
            call(
                world,
                "hermes_cli.pets:_err",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str(
                        "✗ cannot render here (no TTY / graphics disabled). Effective mode: ",
                    );
                    shown_8 += &shown(world, &world.get(&renderer, "mode").await?, ' ', "").await?;
                    shown_8.push_str(".");
                    Val::from(shown_8)
                }]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let requested = world
            .call(
                &world
                    .call(
                        &{
                            let first_9 = world.get(&args_, "state").await?;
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
            .await?;
        let mut states = Val::None;
        if world.is_true(&requested).await? {
            states = list(vec![requested.clone()]);
        } else if world.is_true(&world.get(&args_, "cycle").await?).await? {
            states = list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(world, &state_rows).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let s = thing_12;
                    if !(contains(
                        world,
                        &set(world, {
                            let mut all_13 = Vec::new();
                            let mut each_14 = Each::of(world, &petstate).await?;
                            while let Some(thing_15) = each_14.next(world).await? {
                                let e = thing_15;
                                all_13.push(world.get(&e, "value").await?);
                            }
                            all_13
                        })
                        .await?,
                        &s,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_10.push(s.clone());
                }
                all_10
            });
        } else {
            states = list(vec![world.get(&petstate, "IDLE.value").await?]);
        }
        let is_unicode = Val::Bool(
            equal(
                world,
                &world.get(&renderer, "mode").await?,
                &text("unicode"),
            )
            .await?,
        );
        let frame_delay = call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(0.05),
                op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &loop_ms, &Val::Float(1000.0)).await?,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([Val::Int(1), {
                            let first_16 = world
                                .call(
                                    &renderer,
                                    "frame_count",
                                    Args::new([item(world, &states, &Val::Int(0)).await?]),
                                )
                                .await?;
                            if world.is_true(&first_16).await? {
                                first_16
                            } else {
                                Val::Int(1)
                            }
                        }]),
                    )
                    .await?,
                )
                .await?,
            ]),
        )
        .await?;
        let term_cols = world
            .get(
                &world
                    .call(
                        &shutil,
                        "get_terminal_size",
                        Args::new([Val::tuple([Val::Int(80), Val::Int(24)])]),
                    )
                    .await?,
                "columns",
            )
            .await?;
        let sprite_cols = if world.is_true(&is_unicode).await? {
            cols.clone()
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    op(
                        world,
                        Op::Floor,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([op(
                                world,
                                Op::Mul,
                                &world.get(&renderer, "frame_w").await?,
                                &world.get(&renderer, "scale").await?,
                            )
                            .await?]),
                        )
                        .await?,
                        &Val::Int(8),
                    )
                    .await?,
                ]),
            )
            .await?
        };
        let indent = op(
            world,
            Op::Mul,
            &text(" "),
            &call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(0),
                    op(
                        world,
                        Op::Sub,
                        &op(world, Op::Sub, &term_cols, &sprite_cols).await?,
                        &Val::Int(1),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        let out = world.look_up("sys:stdout").await?;
        world
            .call(&out, "write", Args::new([text("\u{1b}[?25l")]))
            .await?;
        world.call(&out, "flush", Args::default()).await?;
        let mut prev_lines = Val::Int(0);
        let mut done_17 = block(async {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_18 = String::new();
                    shown_18 +=
                        &shown(world, &world.get(&pet, "display_name").await?, ' ', "").await?;
                    shown_18.push_str(" — mode=");
                    shown_18 +=
                        &shown(world, &world.get(&renderer, "mode").await?, ' ', "").await?;
                    shown_18.push_str("  (Ctrl+C to stop)");
                    Val::from(shown_18)
                }]),
            )
            .await?;
            let mut loops = Val::Int(0);
            let mut state = Val::None;
            let mut i = Val::None;
            let mut encoded = Val::None;
            loop {
                let mut each_19 = Each::of(world, &states).await?;
                while let Some(thing_20) = each_19.next(world).await? {
                    state = thing_20;
                    let mut each_21 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([{
                                let first_23 = world
                                    .call(&renderer, "frame_count", Args::new([state.clone()]))
                                    .await?;
                                if world.is_true(&first_23).await? {
                                    first_23
                                } else {
                                    Val::Int(1)
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_22) = each_21.next(world).await? {
                        i = thing_22;
                        encoded = world
                            .call(&renderer, "frame", Args::new([state.clone(), i.clone()]))
                            .await?;
                        if world.is_true(&is_unicode).await? {
                            if world.is_true(&indent).await? {
                                encoded = world
                                    .call(
                                        &text("\n"),
                                        "join",
                                        Args::new([list({
                                            let mut all_24 = Vec::new();
                                            let mut each_25 = Each::of(
                                                world,
                                                &world
                                                    .call(
                                                        &encoded,
                                                        "split",
                                                        Args::new([text("\n")]),
                                                    )
                                                    .await?,
                                            )
                                            .await?;
                                            while let Some(thing_26) = each_25.next(world).await? {
                                                let ln = thing_26;
                                                all_24
                                                    .push(op(world, Op::Add, &indent, &ln).await?);
                                            }
                                            all_24
                                        })]),
                                    )
                                    .await?;
                            }
                            if world.is_true(&prev_lines).await? {
                                world
                                    .call(
                                        &out,
                                        "write",
                                        Args::new([{
                                            let mut shown_27 = String::new();
                                            shown_27.push_str("\u{1b}[");
                                            shown_27 += &shown(world, &prev_lines, ' ', "").await?;
                                            shown_27.push_str("F");
                                            Val::from(shown_27)
                                        }]),
                                    )
                                    .await?;
                            }
                            world
                                .call(&out, "write", Args::new([encoded.clone()]))
                                .await?;
                            world
                                .call(&out, "write", Args::new([text("\u{1b}[0m\n")]))
                                .await?;
                            prev_lines = op(
                                world,
                                Op::Add,
                                &world
                                    .call(&encoded, "count", Args::new([text("\n")]))
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?;
                        } else {
                            world
                                .call(
                                    &out,
                                    "write",
                                    Args::new([text("\u{1b}[2J\u{1b}[3J\u{1b}[H")]),
                                )
                                .await?;
                            world
                                .call(
                                    &out,
                                    "write",
                                    Args::new([{
                                        let mut shown_28 = String::new();
                                        shown_28 += &shown(
                                            world,
                                            &world.get(&pet, "display_name").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_28.push_str(" [");
                                        shown_28 += &shown(world, &state, ' ', "").await?;
                                        shown_28.push_str("]\n");
                                        Val::from(shown_28)
                                    }]),
                                )
                                .await?;
                            world
                                .call(
                                    &out,
                                    "write",
                                    Args::new([op(
                                        world,
                                        Op::Add,
                                        &op(world, Op::Add, &indent, &encoded).await?,
                                        &text("\n"),
                                    )
                                    .await?]),
                                )
                                .await?;
                        }
                        world.call(&out, "flush", Args::default()).await?;
                        world
                            .call(&time, "sleep", Args::new([frame_delay.clone()]))
                            .await?;
                    }
                }
                loops = change(world, Op::Add, &loops, &Val::Int(1)).await?;
                if world.is_true(&world.get(&args_, "once").await?).await?
                    && (ordered(
                        world,
                        &loops,
                        &call(world, "builtins:len", Args::new([states.clone()])).await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?)
                {
                    break;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_29) = &done_17 {
            let error_29 = error_29.clone();
            if takes(world, &error_29, &world.name("builtins:KeyboardInterrupt")?).await? {
                done_17 = block(async { Ok(Flow::Next) }).await;
            }
        }
        let end_30 = block(async {
            world
                .call(&out, "write", Args::new([text("\u{1b}[?25h")]))
                .await?;
            world
                .call(&out, "write", Args::new([text("\u{1b}[0m\n")]))
                .await?;
            world.call(&out, "flush", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_30 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_17? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.pets:_cmd_doctor`
fn cmd_doctor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = world.look_up("agent.pet.store").await?;
        let resolve_mode = world.look_up("agent.pet.render:resolve_mode").await?;
        let detect_terminal_graphics = world
            .look_up("agent.terminal_image:detect_terminal_graphics")
            .await?;
        let cfg = call(world, "hermes_cli.pets:_pet_config", Args::default()).await?;
        let enabled = call(
            world,
            "hermes_cli.pets:_pet_enabled",
            Args::new([cfg.clone()]),
        )
        .await?;
        let configured_slug = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&cfg, "get", Args::new([text("slug"), text("")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let mode_cfg = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = world
                    .call(&cfg, "get", Args::new([text("render_mode"), text("auto")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("auto")
                }
            }]),
        )
        .await?;
        let pets = world
            .call(&store, "installed_pets", Args::default())
            .await?;
        let active = world
            .call(
                &store,
                "resolve_active_pet",
                Args::new([configured_slug.clone()]),
            )
            .await?;
        call(world, "builtins:print", Args::new([text("petdex doctor")])).await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("  pets dir:        ");
                shown_3 += &shown(
                    world,
                    &world.call(&store, "pets_dir", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("  installed:       ");
                shown_4 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([pets.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(" (");
                shown_4 += &shown(
                    world,
                    &{
                        let first_5 = world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([list({
                                    let mut all_6 = Vec::new();
                                    let mut each_7 = Each::of(world, &pets).await?;
                                    while let Some(thing_8) = each_7.next(world).await? {
                                        let p = thing_8;
                                        all_6.push(world.get(&p, "slug").await?);
                                    }
                                    all_6
                                })]),
                            )
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("none")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(")");
                Val::from(shown_4)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_9 = String::new();
                shown_9.push_str("  display.pet.enabled:     ");
                shown_9 += &shown(world, &enabled, ' ', "").await?;
                Val::from(shown_9)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_10 = String::new();
                shown_10.push_str("  display.pet.slug:        ");
                shown_10 += &shown(
                    world,
                    &{
                        let first_11 = configured_slug.clone();
                        if world.is_true(&first_11).await? {
                            first_11
                        } else {
                            text("(unset)")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_10)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_12 = String::new();
                shown_12.push_str("  active (resolved):       ");
                shown_12 += &shown(
                    world,
                    &if world.is_true(&active).await? {
                        world.get(&active, "slug").await?
                    } else {
                        text("(none)")
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_12)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_13 = String::new();
                shown_13.push_str("  display.pet.render_mode: ");
                shown_13 += &shown(world, &mode_cfg, ' ', "").await?;
                Val::from(shown_13)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_14 = String::new();
                shown_14.push_str("  detected graphics:       ");
                shown_14 += &shown(
                    world,
                    &world
                        .call(&detect_terminal_graphics, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_14)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_15 = String::new();
                shown_15.push_str("  effective mode (TTY):    ");
                shown_15 += &shown(
                    world,
                    &world
                        .call(&resolve_mode, "__call__", Args::new([mode_cfg.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_15)
            }]),
        )
        .await?;
        let mut ok_ = Val::Bool(true);
        if !world.is_true(&pets).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("  → no pets installed. Run: hermes pets install boba")]),
            )
            .await?;
            ok_ = Val::Bool(false);
        } else if active.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  → active pet unresolved. Run: hermes pets select <slug>",
                )]),
            )
            .await?;
            ok_ = Val::Bool(false);
        } else if !world.is_true(&enabled).await? {
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &text("  → pet display is disabled. Run: hermes pets select "),
                    &world.get(&active, "slug").await?,
                )
                .await?]),
            )
            .await?;
        }
        let mut done_16 = block(async {
            let _pil = world.look_up("PIL").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_16 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:ImportError")?).await? {
                done_16 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text(
                            "  ✗ Pillow not importable — sprite decoding will be unavailable",
                        )]),
                    )
                    .await?;
                    ok_ = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_16? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([
                if world.is_true(&ok_).await? && world.is_true(&enabled).await? {
                    text("  ✓ ready")
                } else {
                    text("  (run the suggestions above to finish setup)")
                },
            ]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.pets:_pet_config`
fn pet_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let cfg = world
            .call(&load_config, "__call__", Args::default())
            .await?;
        let display = if world
            .is_instance(
                &world
                    .call(&cfg, "get", Args::new([text("display")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("display"), NewDict::default().done()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        let pet = world
            .call(
                &display,
                "get",
                Args::new([text("pet"), NewDict::default().done()]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&pet, &world.name("builtins:dict")?)
                .await?
            {
                pet.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.pets:_has_active_pet`
fn has_active_pet(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = call(world, "hermes_cli.pets:_pet_config", Args::default()).await?;
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.pets:_pet_enabled",
                Args::new([cfg.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.call(&cfg, "get", Args::new([text("slug")])).await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.pets:_pet_enabled`
fn pet_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        call(
            world,
            "hermes_cli.pets:is_truthy_value",
            Args::new([world
                .call(&cfg, "get", Args::new([text("enabled")]))
                .await?])
            .with("default", Val::Bool(false)),
        )
        .await
    })
}

/// `hermes_cli.pets:_update_pet_config`
fn update_pet_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let when_slug = locals.take("when_slug");
        let values = locals.take("values");
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let save_config = world.look_up("hermes_cli.config:save_config").await?;
        let cfg = world
            .call(&load_config, "__call__", Args::default())
            .await?;
        let pet = world
            .call(
                &world
                    .call(
                        &cfg,
                        "setdefault",
                        Args::new([text("display"), NewDict::default().done()]),
                    )
                    .await?,
                "setdefault",
                Args::new([text("pet"), NewDict::default().done()]),
            )
            .await?;
        if !when_slug.is_none()
            && (!(world
                .is_instance(&pet, &world.name("builtins:dict")?)
                .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&pet, "get", Args::new([text("slug"), text("")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    &when_slug,
                )
                .await?))
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(&pet, "update", Args::new([values.clone()]))
            .await?;
        world
            .call(&save_config, "__call__", Args::new([cfg.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.pets:_set_active`
fn set_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        call(
            world,
            "hermes_cli.pets:_update_pet_config",
            Args::default()
                .with("slug", slug.clone())
                .with("enabled", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.pets:_set_enabled`
fn set_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        call(
            world,
            "hermes_cli.pets:_update_pet_config",
            Args::default().with("enabled", enabled.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.pets:set_pet_scale`
fn set_pet_scale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let clamp_scale = world.look_up("agent.pet.constants:clamp_scale").await?;
        let mut scale = Val::None;
        let mut done_1 = block(async {
            scale = world
                .call(
                    &clamp_scale,
                    "__call__",
                    Args::new([call(world, "builtins:float", Args::new([value.clone()])).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Float(0.0), {
                        let mut shown_3 = String::new();
                        shown_3.push_str("not a number: ");
                        shown_3 += &shown(world, &value, 'r', "").await?;
                        shown_3.push_str(" — try a value like 0.5");
                        Val::from(shown_3)
                    }])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.pets:_update_pet_config",
            Args::default().with("scale", scale.clone()),
        )
        .await?;
        Ok(Val::tuple([scale.clone(), Val::None]))
    })
}

/// `hermes_cli.pets:_clear_active_if`
fn clear_active_if(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        call(
            world,
            "hermes_cli.pets:_update_pet_config",
            Args::default()
                .with("when_slug", slug.clone())
                .with("slug", text(""))
                .with("enabled", Val::Bool(false)),
        )
        .await
    })
}

/// `hermes_cli.pets:_rename_active_if`
fn rename_active_if(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_slug = locals.take("old_slug");
        let new_slug = locals.take("new_slug");
        if !world.is_true(&new_slug).await? || (equal(world, &old_slug, &new_slug).await?) {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.pets:_update_pet_config",
            Args::default()
                .with("when_slug", old_slug.clone())
                .with("slug", new_slug.clone()),
        )
        .await
    })
}

/// `hermes_cli.pets:_interactive_pick`
fn interactive_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pets = locals.take("pets");
        call(
            world,
            "builtins:print",
            Args::new([text("Installed pets:")]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([pets.clone(), Val::Int(1)]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let pet = part_4;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("  ");
                    shown_5 += &shown(world, &i, ' ', "").await?;
                    shown_5.push_str(". ");
                    shown_5 += &shown(world, &world.get(&pet, "slug").await?, ' ', "<24").await?;
                    shown_5.push_str(" ");
                    shown_5 +=
                        &shown(world, &world.get(&pet, "display_name").await?, ' ', "").await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
        }
        let mut idx = Val::None;
        let mut done_6 = block(async {
            idx = op(
                world,
                Op::Sub,
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_7 = world
                            .call(
                                &call(
                                    world,
                                    "builtins:input",
                                    Args::new([text("Select a pet [1]: ")]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            text("1")
                        }
                    }]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_6 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.name("builtins:EOFError")?,
                    world.name("builtins:KeyboardInterrupt")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_6 = block(async {
                    call(
                        world,
                        "hermes_cli.pets:_err",
                        Args::new([text("✗ cancelled")]),
                    )
                    .await?;
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if 'compare: {
            let side_11 = Val::Int(0);
            let side_9 = idx.clone();
            if !(ordered(world, &side_11, &side_9, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_10 = call(world, "builtins:len", Args::new([pets.clone()])).await?;
            if !(ordered(world, &side_9, &side_10, std::cmp::Ordering::is_lt).await?) {
                break 'compare false;
            }
            true
        } {
            return world.get(&item(world, &pets, &idx).await?, "slug").await;
        }
        call(
            world,
            "hermes_cli.pets:_err",
            Args::new([text("✗ invalid selection")]),
        )
        .await?;
        Ok(text(""))
    })
}

/// `hermes_cli.pets:register_cli`
fn register_cli(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parent = locals.shared("parent");
        world
            .call(
                &parent.get(),
                "set_defaults",
                Args::default().with(
                    "func",
                    world.closure(
                        "hermes_cli.pets:register_cli.<locals>.<lambda>",
                        &[],
                        register_cli_lambda,
                        vec![Param {
                            name: "a",
                            kind: "",
                            default: None,
                        }],
                        &[("parent", &parent)],
                    ),
                ),
            )
            .await?;
        let subs = world
            .call(
                &parent.get(),
                "add_subparsers",
                Args::default().with("dest", text("pets_command")),
            )
            .await?;
        let mut flags = Val::None;
        let mut kwargs = Val::None;
        let mut each_1 =
            Each::of(world, &world.look_up("hermes_cli.pets:_SUBCOMMANDS").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let name = part_3;
            let help_text = part_4;
            let func = part_5;
            let arguments = part_6;
            let sub = world
                .call(
                    &subs,
                    "add_parser",
                    Args::new([name.clone()]).with("help", help_text.clone()),
                )
                .await?;
            let mut each_7 = Each::of(world, &arguments).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                flags = part_9;
                kwargs = part_10;
                world
                    .call(
                        &sub,
                        "add_argument",
                        Args::default()
                            .all(&flags, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?;
            }
            world
                .call(
                    &sub,
                    "set_defaults",
                    Args::default().with("func", func.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.pets:register_cli.<locals>.<lambda>`
fn register_cli_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parent = locals.shared("parent");
        Ok(item(
            world,
            &Val::tuple([
                world
                    .call(&parent.get(), "print_help", Args::default())
                    .await?,
                Val::Int(0),
            ]),
            &Val::Int(1),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.pets:_err", err),
    code!("hermes_cli.pets:_cmd_list", cmd_list),
    code!("hermes_cli.pets:_cmd_install", cmd_install),
    code!("hermes_cli.pets:_cmd_remove", cmd_remove),
    code!("hermes_cli.pets:_cmd_select", cmd_select),
    code!("hermes_cli.pets:_cmd_off", cmd_off),
    code!("hermes_cli.pets:_cmd_scale", cmd_scale),
    code!("hermes_cli.pets:_cmd_show", cmd_show),
    code!("hermes_cli.pets:_cmd_doctor", cmd_doctor),
    code!("hermes_cli.pets:_pet_config", pet_config),
    code!("hermes_cli.pets:_has_active_pet", has_active_pet),
    code!("hermes_cli.pets:_pet_enabled", pet_enabled),
    code!("hermes_cli.pets:_update_pet_config", update_pet_config),
    code!("hermes_cli.pets:_set_active", set_active),
    code!("hermes_cli.pets:_set_enabled", set_enabled),
    code!("hermes_cli.pets:set_pet_scale", set_pet_scale),
    code!("hermes_cli.pets:_clear_active_if", clear_active_if),
    code!("hermes_cli.pets:_rename_active_if", rename_active_if),
    code!("hermes_cli.pets:_interactive_pick", interactive_pick),
    code!("hermes_cli.pets:register_cli", register_cli),
];
