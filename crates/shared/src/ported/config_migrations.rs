//! `hermes_cli.config_migrations` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_migrations:BoundMigrationEffect.__call__`
fn bound_migration_effect_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "hermes_cli.config_migrations:apply_migration_effect",
            Args::new([
                world.get(&this, "effect").await?,
                world.get(&this, "results").await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:unwrap_migration_effect`
fn unwrap_migration_effect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effect = locals.take("effect");
        Ok(
            if world
                .is_instance(
                    &effect,
                    &world
                        .look_up("hermes_cli.config_migrations:BoundMigrationEffect")
                        .await?,
                )
                .await?
            {
                world.get(&effect, "effect").await?
            } else {
                effect.clone()
            },
        )
    })
}

/// `hermes_cli.config_migrations:_apply_clear_env`
fn apply_clear_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effect = locals.take("effect");
        let cfg = call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?;
        let mut each_1 = Each::of(world, &world.get(&effect, "names").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let mut done_3 = block(async {
                if world
                    .is_true(
                        &world
                            .call(&cfg, "get_env_value", Args::new([name.clone()]))
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(&cfg, "save_env_value", Args::new([name.clone(), text("")]))
                        .await?;
                    if !(world.is_true(&world.get(&effect, "quiet").await?).await?) {
                        call(
                            world,
                            "builtins:print",
                            Args::new([world
                                .call(
                                    &world.get(&effect, "notice_template").await?,
                                    "format",
                                    Args::default().with("name", name.clone()),
                                )
                                .await?]),
                        )
                        .await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.config_migrations:logger").await?,
                                "debug",
                                Args::new([
                                    text("migration ClearEnv: could not clear %s from .env"),
                                    name.clone(),
                                ])
                                .with("exc_info", error_4.clone()),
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_apply_make_dir`
fn apply_make_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effect = locals.take("effect");
        let results = locals.take("results");
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        let target = world
            .call(
                &world
                    .call(
                        &call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?,
                        "get_hermes_home",
                        Args::default(),
                    )
                    .await?,
                "joinpath",
                Args::default()
                    .all(&world.get(&effect, "parts").await?, world)
                    .await?,
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &mkdir_under_hermes_home,
                    "__call__",
                    Args::new([target.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .call(
                                    &results,
                                    "setdefault",
                                    Args::new([text("warnings"), list(vec![])]),
                                )
                                .await?,
                            "append",
                            Args::new([world
                                .call(
                                    &world.get(&effect, "warning_template").await?,
                                    "format",
                                    Args::default()
                                        .with("path", target.clone())
                                        .with("error", exc.clone()),
                                )
                                .await?]),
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

/// `hermes_cli.config_migrations:_apply_strip_soul_protocol`
fn apply_strip_soul_protocol(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effect = locals.take("effect");
        let results = locals.take("results");
        let protocol_heading = world.look_up("bots.roster_probe:_PROTOCOL_HEADING").await?;
        let hermes_root = world.look_up("bots.roster_probe:_hermes_root").await?;
        let roster = world.look_up("bots.roster_probe:_roster").await?;
        let strip_legacy_protocol = world
            .look_up("bots.roster_probe:strip_legacy_protocol")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let cleaned = list(vec![]);
        let mut text_ = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &roster,
                    "__call__",
                    Args::new([world
                        .call(
                            &hermes_root,
                            "__call__",
                            Args::new([world
                                .call(&get_hermes_home, "__call__", Args::default())
                                .await?]),
                        )
                        .await?]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let profile_dir = part_4;
            let soul = op(world, Op::Div, &profile_dir, &text("SOUL.md")).await?;
            let mut done_5 = block(async {
                text_ = if world
                    .is_true(&world.call(&soul, "is_file", Args::default()).await?)
                    .await?
                {
                    world
                        .call(
                            &soul,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?
                } else {
                    text("")
                };
                if contains(world, &text_, &protocol_heading).await? {
                    world
                        .call(
                            &soul,
                            "write_text",
                            Args::new([world
                                .call(
                                    &strip_legacy_protocol,
                                    "__call__",
                                    Args::new([text_.clone()]),
                                )
                                .await?])
                            .with("encoding", text("utf-8")),
                        )
                        .await?;
                    world
                        .call(&cleaned, "append", Args::new([name.clone()]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        if world.is_true(&cleaned).await? {
            let joined = world
                .call(&text(", "), "join", Args::new([cleaned.clone()]))
                .await?;
            world
                .call(
                    &world
                        .call(
                            &results,
                            "setdefault",
                            Args::new([text("config_added"), list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("removed legacy Bot Mode section from SOUL.md (");
                        shown_7 += &shown(world, &joined, ' ', "").await?;
                        shown_7.push_str(")");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            if !(world.is_true(&world.get(&effect, "quiet").await?).await?) {
                call(world, "builtins:print", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("  ✓ Removed the plugin-era 'Messaging other agents' section from SOUL.md (");
shown_8 += &shown(world, &joined, ' ', "").await?;
shown_8.push_str(") — Bot Chat sessions now get the live roster instead.");
Val::from(shown_8) }])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_apply_remove_env_if_equals`
fn apply_remove_env_if_equals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effect = locals.take("effect");
        let cfg = call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?;
        if equal(
            world,
            &world
                .call(
                    &{
                        let first_1 = world
                            .call(
                                &world.call(&cfg, "load_env", Args::default()).await?,
                                "get",
                                Args::new([world.get(&effect, "name").await?]),
                            )
                            .await?;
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
            &world.get(&effect, "value").await?,
        )
        .await?
        {
            world
                .call(
                    &cfg,
                    "remove_env_value",
                    Args::new([world.get(&effect, "name").await?]),
                )
                .await?;
            if !(world.is_true(&world.get(&effect, "quiet").await?).await?) {
                call(
                    world,
                    "builtins:print",
                    Args::new([world.get(&effect, "notice").await?]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:apply_migration_effect`
fn apply_migration_effect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effect = locals.take("effect");
        let results = locals.take("results");
        let target = call(
            world,
            "hermes_cli.config_migrations:unwrap_migration_effect",
            Args::new([effect.clone()]),
        )
        .await?;
        if world
            .is_instance(
                &target,
                &world
                    .look_up("hermes_cli.config_migrations:PrintNotice")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([world.get(&target, "message").await?]),
            )
            .await?;
        } else if world
            .is_instance(
                &target,
                &world
                    .look_up("hermes_cli.config_migrations:ClearEnv")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.config_migrations:_apply_clear_env",
                Args::new([target.clone()]),
            )
            .await?;
        } else if world
            .is_instance(
                &target,
                &world
                    .look_up("hermes_cli.config_migrations:MakeDir")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.config_migrations:_apply_make_dir",
                Args::new([target.clone(), results.clone()]),
            )
            .await?;
        } else if world
            .is_instance(
                &target,
                &world
                    .look_up("hermes_cli.config_migrations:StripSoulProtocol")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.config_migrations:_apply_strip_soul_protocol",
                Args::new([target.clone(), results.clone()]),
            )
            .await?;
        } else if world
            .is_instance(
                &target,
                &world
                    .look_up("hermes_cli.config_migrations:RemoveEnvIfEquals")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.config_migrations:_apply_remove_env_if_equals",
                Args::new([target.clone()]),
            )
            .await?;
        } else {
            world.call(&target, "__call__", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_local_files_allowed`
fn local_files_allowed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.config_migrations:_CONFIG_ONLY")
                                .await?,
                            "get",
                            Args::default(),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.config_migrations:support_floor_message`
fn support_floor_message(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display_hermes_home = world
            .look_up("hermes_constants:display_hermes_home")
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("This config predates version ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.config_migrations:SUPPORT_FLOOR_VERSION")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" (~2 years old) and can no longer be auto-migrated. Back up ");
            shown_1 += &shown(
                world,
                &world
                    .call(&display_hermes_home, "__call__", Args::default())
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/config.yaml and run `hermes setup` to regenerate, or manually set _config_version: ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.config_migrations:SUPPORT_FLOOR_VERSION")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" after reviewing the changelog.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.config_migrations:_cfg`
fn cfg(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = world.look_up("hermes_cli.config").await?;
        Ok(config.clone())
    })
}

/// `hermes_cli.config_migrations:_defer`
fn defer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effect = locals.take("effect");
        world
            .call(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.config_migrations:_EFFECTS")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
                "append",
                Args::new([effect.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_keep`
fn keep(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kept = world
            .call(
                &world.look_up("hermes_cli.config_migrations:_KEPT").await?,
                "get",
                Args::default(),
            )
            .await?;
        if !kept.is_none() {
            world
                .call(&kept, "append", Args::new([Val::Bool(true)]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_print`
fn print(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let sep = locals.take("sep");
        call(
            world,
            "hermes_cli.config_migrations:_defer",
            Args::new([call(
                world,
                "hermes_cli.config_migrations:PrintNotice",
                Args::new([world
                    .call(
                        &sep,
                        "join",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(world, &args_).await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let a = thing_3;
                                all_1.push(
                                    call(world, "builtins:str", Args::new([a.clone()])).await?,
                                );
                            }
                            all_1
                        })]),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_effects_need_writable_home`
fn effects_need_writable_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effects = locals.take("effects");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &effects).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let eff = thing_4;
                if (!(world
                    .is_instance(
                        &call(
                            world,
                            "hermes_cli.config_migrations:unwrap_migration_effect",
                            Args::new([eff.clone()]),
                        )
                        .await?,
                        &world
                            .look_up("hermes_cli.config_migrations:PrintNotice")
                            .await?,
                    )
                    .await?))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.config_migrations:finish_migration_effects`
fn finish_migration_effects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effects = locals.take("effects");
        let results = locals.take("results");
        let effect_list = call(world, "builtins:list", Args::new([effects.clone()])).await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_migrations:_effects_need_writable_home",
                    Args::new([effect_list.clone()]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_migrations:_local_files_allowed",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?,
                    "_secure_dir",
                    Args::new([world
                        .get(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.config_migrations:_cfg",
                                        Args::default(),
                                    )
                                    .await?,
                                    "get_config_path",
                                    Args::default(),
                                )
                                .await?,
                            "parent",
                        )
                        .await?]),
                )
                .await?;
        }
        let mut exc = Val::None;
        let mut warning = Val::None;
        let mut each_1 = Each::of(world, &effect_list).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let effect = thing_2;
            let mut done_3 = block(async {
                call(
                    world,
                    "hermes_cli.config_migrations:apply_migration_effect",
                    Args::new([effect.clone(), results.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        warning = {
                            let mut shown_5 = String::new();
                            shown_5.push_str("config migration side effect failed: ");
                            shown_5 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_5)
                        };
                        world
                            .call(
                                &world
                                    .call(
                                        &results,
                                        "setdefault",
                                        Args::new([text("warnings"), list(vec![])]),
                                    )
                                    .await?,
                                "append",
                                Args::new([warning.clone()]),
                            )
                            .await?;
                        world
                            .call(
                                &world.look_up("hermes_cli.config_migrations:logger").await?,
                                "warning",
                                Args::new([text("%s"), warning.clone()])
                                    .with("exc_info", error_4.clone()),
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:commit_migration`
fn commit_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let original = locals.take("original");
        let stamp_to = locals.take("stamp_to");
        let current_ver = locals.take("current_ver");
        let refused = locals.take("refused");
        if world.is_true(&refused).await? {
            return Ok(Val::Bool(false));
        }
        if !stamp_to.is_none()
            && (ordered(world, &current_ver, &stamp_to, std::cmp::Ordering::is_lt).await?)
        {
            put_item(world, &config, &text("_config_version"), stamp_to.clone()).await?;
        }
        if equal(world, &config, &original).await? {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?,
                "_persist_migration",
                Args::new([config.clone()]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.config_migrations:_dict_at`
fn dict_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let key = locals.take("key");
        let value = world.call(&config, "get", Args::new([key.clone()])).await?;
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
            {
                value.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.config_migrations:_record`
fn record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let added = locals.take("added");
        let message = locals.take("message");
        call(world, "hermes_cli.config_migrations:_keep", Args::default()).await?;
        if world.is_true(&added).await? {
            world
                .call(
                    &item(world, &results, &text("config_added")).await?,
                    "append",
                    Args::new([added.clone()]),
                )
                .await?;
        }
        if world.is_true(&message).await? && !world.is_true(&quiet).await? {
            call(
                world,
                "hermes_cli.config_migrations:_print",
                Args::new([message.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_rewrite_key`
fn rewrite_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let section = locals.take("section");
        let key = locals.take("key");
        let match_ = locals.take("match");
        let new = locals.take("new");
        let added = locals.take("added");
        let message = locals.take("message");
        let extra_guard = locals.take("extra_guard");
        let create_section = locals.take("create_section");
        let mut raw = world
            .call(&config, "get", Args::new([section.clone()]))
            .await?;
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
        {
            if !world.is_true(&create_section).await? {
                return Ok(Val::None);
            }
            raw = NewDict::default().done();
        }
        if world
            .is_true(
                &world
                    .call(
                        &match_,
                        "__call__",
                        Args::new([world.call(&raw, "get", Args::new([key.clone()])).await?]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&extra_guard, "__call__", Args::new([raw.clone()]))
                        .await?,
                )
                .await?
        {
            if new.is_none() {
                remove_item(world, &raw, &key).await?;
            } else {
                put_item(world, &raw, &key, new.clone()).await?;
            }
            put_item(world, &config, &section, raw.clone()).await?;
            call(
                world,
                "hermes_cli.config_migrations:_record",
                Args::new([
                    results.clone(),
                    quiet.clone(),
                    added.clone(),
                    message.clone(),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:<lambda>:303`
fn lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.config_migrations:_rewrite_stale_default`
fn rewrite_stale_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.shared("old");
        let kw = locals.take("kw");
        call(
            world,
            "functools:partial",
            Args::new([world
                .look_up("hermes_cli.config_migrations:_rewrite_key")
                .await?])
            .with(
                "match",
                world.closure(
                    "hermes_cli.config_migrations:_rewrite_stale_default.<locals>.<lambda>",
                    &[],
                    rewrite_stale_default_lambda,
                    vec![Param {
                        name: "cur",
                        kind: "",
                        default: None,
                    }],
                    &[("old", &old)],
                ),
            )
            .all_named(&kw, world)
            .await?,
        )
        .await
    })
}

/// `hermes_cli.config_migrations:_rewrite_stale_default.<locals>.<lambda>`
fn rewrite_stale_default_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cur = locals.take("cur");
        let old = locals.shared("old");
        Ok(Val::Bool(equal(world, &cur, &old.get()).await?))
    })
}

/// `hermes_cli.config_migrations:_rewrite_stale_defaults`
fn rewrite_stale_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let section = locals.take("section");
        let rows = locals.take("rows");
        let raw = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), section.clone()]),
        )
        .await?;
        let due = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !(equal(
                    world,
                    &world
                        .call(
                            &raw,
                            "get",
                            Args::new([item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?,
                    &item(world, &row, &Val::Int(1)).await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(row.clone());
            }
            all_1
        });
        if !world.is_true(&due).await? {
            return Ok(Val::None);
        }
        let mut each_4 = Each::of(world, &due).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7, part_8, part_9, part_10] = unpack(world, &thing_5).await?;
            let key = part_6;
            let _old = part_7;
            let new = part_8;
            let _added = part_9;
            let _message = part_10;
            if new.is_none() {
                remove_item(world, &raw, &key).await?;
            } else {
                put_item(world, &raw, &key, new.clone()).await?;
            }
        }
        call(world, "hermes_cli.config_migrations:_keep", Args::default()).await?;
        let mut each_11 = Each::of(world, &due).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14, part_15] = unpack_rest(world, &thing_12, 0).await?;
            let _row = part_13;
            let added = part_14;
            let message = part_15;
            world
                .call(
                    &item(world, &results, &text("config_added")).await?,
                    "append",
                    Args::new([added.clone()]),
                )
                .await?;
            if !world.is_true(&quiet).await? {
                call(
                    world,
                    "hermes_cli.config_migrations:_print",
                    Args::new([message.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_lower_is`
fn lower_is(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let word = locals.shared("word");
        Ok(world.closure(
            "hermes_cli.config_migrations:_lower_is.<locals>.<lambda>",
            &[],
            lower_is_lambda,
            vec![Param {
                name: "cur",
                kind: "",
                default: None,
            }],
            &[("word", &word)],
        ))
    })
}

/// `hermes_cli.config_migrations:_lower_is.<locals>.<lambda>`
fn lower_is_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cur = locals.take("cur");
        let word = locals.shared("word");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&cur, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &world.call(&cur, "strip", Args::default()).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &word.get(),
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.config_migrations:_migrate_to_12`
fn migrate_to_12(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let quiet = locals.take("quiet");
        let custom_provider_entry_to_provider_config = world
            .get(
                &call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?,
                "_custom_provider_entry_to_provider_config",
            )
            .await?;
        let custom_list = world
            .call(&config, "get", Args::new([text("custom_providers")]))
            .await?;
        if !(world
            .is_instance(&custom_list, &world.name("builtins:list")?)
            .await?
            && world.is_true(&custom_list).await?)
        {
            return Ok(Val::None);
        }
        let providers_dict = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), text("providers")]),
        )
        .await?;
        let mut migrated_count = Val::Int(0);
        let mut key = Val::None;
        let mut each_1 = Each::of(world, &custom_list).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if !(world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let mut old_name = world
                .call(&entry, "get", Args::new([text("name"), text("")]))
                .await?;
            if !(world
                .is_instance(&old_name, &world.name("builtins:str")?)
                .await?)
            {
                old_name = text("");
            }
            let old_url = {
                let first_5 = world
                    .call(&entry, "get", Args::new([text("base_url"), text("")]))
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    {
                        let first_4 = world
                            .call(&entry, "get", Args::new([text("url"), text("")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            {
                                let first_3 = world
                                    .call(&entry, "get", Args::new([text("api"), text("")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }
                        }
                    }
                }
            };
            if !world.is_true(&old_url).await? {
                continue;
            }
            key = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &world
                                                .call(&old_name, "strip", Args::default())
                                                .await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    "replace",
                                    Args::new([text(" "), text("-")]),
                                )
                                .await?,
                            "replace",
                            Args::new([text("("), text("")]),
                        )
                        .await?,
                    "replace",
                    Args::new([text(")"), text("")]),
                )
                .await?;
            key = world
                .call(
                    &call(
                        world,
                        "re:sub",
                        Args::new([text("-{2,}"), text("-"), key.clone()]),
                    )
                    .await?,
                    "strip",
                    Args::new([text("-")]),
                )
                .await?;
            if !world.is_true(&key).await? {
                let mut done_6 = block(async {
                    key = world
                        .call(
                            &{
                                let first_7 = world
                                    .get(
                                        &call(
                                            world,
                                            "hermes_cli.config_migrations:urlparse",
                                            Args::new([old_url.clone()]),
                                        )
                                        .await?,
                                        "hostname",
                                    )
                                    .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("endpoint")
                                }
                            },
                            "replace",
                            Args::new([text("."), text("-")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_6 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                        done_6 = block(async {
                            key = {
                                let mut shown_9 = String::new();
                                shown_9.push_str("endpoint-");
                                shown_9 += &shown(world, &migrated_count, ' ', "").await?;
                                Val::from(shown_9)
                            };
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_6? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            let base_key = key.clone();
            let mut suffix = migrated_count.clone();
            while contains(world, &providers_dict, &key).await? {
                key = {
                    let mut shown_10 = String::new();
                    shown_10 += &shown(world, &base_key, ' ', "").await?;
                    shown_10.push_str("-");
                    shown_10 += &shown(world, &suffix, ' ', "").await?;
                    Val::from(shown_10)
                };
                suffix = change(world, Op::Add, &suffix, &Val::Int(1)).await?;
            }
            let new_entry = world
                .call(
                    &custom_provider_entry_to_provider_config,
                    "__call__",
                    Args::new([entry.clone()]).with("provider_key", key.clone()),
                )
                .await?;
            if new_entry.is_none() {
                continue;
            }
            if !world.is_true(&old_name).await? {
                world
                    .call(&new_entry, "pop", Args::new([text("name"), Val::None]))
                    .await?;
            }
            if contains(
                world,
                &set(
                    world,
                    vec![text("no-key"), text("no-key-required"), text("")],
                )
                .await?,
                &world
                    .call(&new_entry, "get", Args::new([text("api_key")]))
                    .await?,
            )
            .await?
            {
                world
                    .call(&new_entry, "pop", Args::new([text("api_key"), Val::None]))
                    .await?;
            }
            put_item(world, &providers_dict, &key, new_entry.clone()).await?;
            migrated_count = change(world, Op::Add, &migrated_count, &Val::Int(1)).await?;
        }
        if ordered(
            world,
            &migrated_count,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            put_item(world, &config, &text("providers"), providers_dict.clone()).await?;
            world
                .call(
                    &config,
                    "pop",
                    Args::new([text("custom_providers"), Val::None]),
                )
                .await?;
            call(world, "hermes_cli.config_migrations:_keep", Args::default()).await?;
            if !world.is_true(&quiet).await? {
                call(
                    world,
                    "hermes_cli.config_migrations:_print",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("  ✓ Migrated ");
                        shown_11 += &shown(world, &migrated_count, ' ', "").await?;
                        shown_11.push_str(" custom provider(s) to providers: section");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
                let mut each_12 = Each::of(
                    world,
                    &item(
                        world,
                        &call(
                            world,
                            "builtins:list",
                            Args::new([world
                                .call(&providers_dict, "keys", Args::default())
                                .await?]),
                        )
                        .await?,
                        &slice(
                            world,
                            negative(world, &migrated_count).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    key = thing_13;
                    call(
                        world,
                        "hermes_cli.config_migrations:_print",
                        Args::new([{
                            let mut shown_14 = String::new();
                            shown_14.push_str("    → ");
                            shown_14 += &shown(world, &key, ' ', "").await?;
                            shown_14.push_str(": ");
                            shown_14 += &shown(
                                world,
                                &world
                                    .call(
                                        &item(world, &providers_dict, &key).await?,
                                        "get",
                                        Args::new([text("api"), text("")]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_14)
                        }]),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_13`
fn migrate_to_13(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let quiet = locals.take("quiet");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_migrations:_local_files_allowed",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(world, "hermes_cli.config_migrations:_defer", Args::new([call(world, "hermes_cli.config_migrations:ClearEnv", Args::default().with("names", Val::tuple([text("LLM_MODEL"), text("OPENAI_MODEL")])).with("notice_template", text("  ✓ Cleared {name} from .env (no longer used — config.yaml is source of truth)")).with("quiet", quiet.clone())).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_14`
fn migrate_to_14(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        if !(world
            .is_instance(
                &world.call(&config, "get", Args::new([text("stt")])).await?,
                &world.name("builtins:dict")?,
            )
            .await?
            && (contains(
                world,
                &item(world, &config, &text("stt")).await?,
                &text("model"),
            )
            .await?))
        {
            return Ok(Val::None);
        }
        let raw_stt = Shared::of(
            call(
                world,
                "copy:deepcopy",
                Args::new([item(world, &config, &text("stt")).await?]),
            )
            .await?,
        );
        let legacy_model = Shared::of(item(world, &raw_stt.get(), &text("model")).await?);
        let mut provider = world
            .call(
                &raw_stt.get(),
                "get",
                Args::new([text("provider"), text("local")]),
            )
            .await?;
        if !(world
            .is_instance(&provider, &world.name("builtins:str")?)
            .await?)
        {
            provider = text("local");
        }
        let stt = Shared::of(
            world
                .call(
                    &config,
                    "get",
                    Args::new([text("stt"), NewDict::default().done()]),
                )
                .await?,
        );
        world
            .call(&stt.get(), "pop", Args::new([text("model"), Val::None]))
            .await?;
        let place = world.closure(
            "hermes_cli.config_migrations:_migrate_to_14.<locals>._place",
            &[],
            migrate_to_14_place,
            vec![Param {
                name: "section",
                kind: "",
                default: None,
            }],
            &[
                ("legacy_model", &legacy_model),
                ("raw_stt", &raw_stt),
                ("stt", &stt),
            ],
        );
        if contains(
            world,
            &set(world, vec![text("local"), text("local_command")]).await?,
            &provider,
        )
        .await?
        {
            if world
                .is_instance(&legacy_model.get(), &world.name("builtins:str")?)
                .await?
                && (contains(
                    world,
                    &world
                        .look_up("hermes_cli.config_migrations:_LOCAL_WHISPER_MODELS")
                        .await?,
                    &legacy_model.get(),
                )
                .await?)
            {
                world
                    .call(&place, "__call__", Args::new([text("local")]))
                    .await?;
            }
        } else {
            world
                .call(&place, "__call__", Args::new([provider.clone()]))
                .await?;
        }
        put_item(world, &config, &text("stt"), stt.get()).await?;
        call(
            world,
            "hermes_cli.config_migrations:_record",
            Args::new([
                results.clone(),
                quiet.clone(),
                Val::None,
                text("  ✓ Migrated legacy stt.model to provider-specific config"),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_14.<locals>._place`
fn migrate_to_14_place(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let section = locals.take("section");
        let legacy_model = locals.shared("legacy_model");
        let raw_stt = locals.shared("raw_stt");
        let stt = locals.shared("stt");
        let existing = world
            .call(
                &raw_stt.get(),
                "get",
                Args::new([section.clone(), NewDict::default().done()]),
            )
            .await?;
        if !(world
            .is_instance(&existing, &world.name("builtins:dict")?)
            .await?)
            || (!contains(world, &existing, &text("model")).await?)
        {
            let mut target = world
                .call(&stt.get(), "get", Args::new([section.clone()]))
                .await?;
            if !(world
                .is_instance(&target, &world.name("builtins:dict")?)
                .await?)
            {
                let value_1 = NewDict::default().done();
                target = value_1.clone();
                let new_2 = value_1.clone();
                put_item(world, &stt.get(), &section, new_2).await?;
            }
            put_item(world, &target, &text("model"), legacy_model.get()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_16`
fn migrate_to_16(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let display = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), text("display")]),
        )
        .await?;
        let old_overrides = world
            .call(
                &display,
                "get",
                Args::new([text("tool_progress_overrides")]),
            )
            .await?;
        if !(world
            .is_instance(&old_overrides, &world.name("builtins:dict")?)
            .await?
            && world.is_true(&old_overrides).await?)
        {
            return Ok(Val::None);
        }
        let platforms = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([display.clone(), text("platforms")]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world.call(&old_overrides, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let plat = part_3;
            let mode = part_4;
            let mut target = world
                .call(&platforms, "get", Args::new([plat.clone()]))
                .await?;
            if !(world
                .is_instance(&target, &world.name("builtins:dict")?)
                .await?)
            {
                let value_5 = NewDict::default().done();
                target = value_5.clone();
                put_item(world, &platforms, &plat, value_5.clone()).await?;
            }
            if !contains(world, &target, &text("tool_progress")).await? {
                put_item(world, &target, &text("tool_progress"), mode.clone()).await?;
            }
        }
        put_item(world, &display, &text("platforms"), platforms.clone()).await?;
        put_item(world, &config, &text("display"), display.clone()).await?;
        let migrated = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world.call(&old_overrides, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let p = part_9;
                        let m = part_10;
                        all_6.push({
                            let mut shown_11 = String::new();
                            shown_11 += &shown(world, &p, ' ', "").await?;
                            shown_11.push_str("=");
                            shown_11 += &shown(world, &m, ' ', "").await?;
                            Val::from(shown_11)
                        });
                    }
                    all_6
                })]),
            )
            .await?;
        call(
            world,
            "hermes_cli.config_migrations:_record",
            Args::new([
                results.clone(),
                quiet.clone(),
                text("display.platforms (migrated from tool_progress_overrides)"),
                {
                    let mut shown_12 = String::new();
                    shown_12.push_str("  ✓ Migrated tool_progress_overrides → display.platforms: ");
                    shown_12 += &shown(world, &migrated, ' ', "").await?;
                    Val::from(shown_12)
                },
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_17`
fn migrate_to_17(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let comp = world
            .call(
                &config,
                "get",
                Args::new([text("compression"), NewDict::default().done()]),
            )
            .await?;
        if !(world
            .is_instance(&comp, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let legacy = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([text("model"), text("provider"), text("base_url")]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k_2 = thing_3;
                new_1.put(
                    k_2.clone(),
                    world
                        .call(
                            &comp,
                            "pop",
                            Args::new([
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("summary_");
                                    shown_4 += &shown(world, &k_2, ' ', "").await?;
                                    Val::from(shown_4)
                                },
                                Val::None,
                            ]),
                        )
                        .await?,
                );
            }
            new_1.done()
        };
        let migrated_keys = list(vec![]);
        let mut each_5 =
            Each::of(world, &world.call(&legacy, "items", Args::default()).await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            let k = part_7;
            let raw = part_8;
            let val = if world.is_true(&raw).await? {
                world
                    .call(
                        &call(world, "builtins:str", Args::new([raw.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
            if !world.is_true(&val).await?
                || ((equal(world, &k, &text("provider")).await?)
                    && (equal(world, &val, &text("auto")).await?))
            {
                continue;
            }
            let mut aux = world
                .call(&config, "get", Args::new([text("auxiliary")]))
                .await?;
            if !(world
                .is_instance(&aux, &world.name("builtins:dict")?)
                .await?)
            {
                let value_9 = NewDict::default().done();
                aux = value_9.clone();
                put_item(world, &config, &text("auxiliary"), value_9.clone()).await?;
            }
            let mut aux_comp = world
                .call(&aux, "get", Args::new([text("compression")]))
                .await?;
            if !(world
                .is_instance(&aux_comp, &world.name("builtins:dict")?)
                .await?)
            {
                let value_10 = NewDict::default().done();
                aux_comp = value_10.clone();
                put_item(world, &aux, &text("compression"), value_10.clone()).await?;
            }
            let cur = world.call(&aux_comp, "get", Args::new([k.clone()])).await?;
            if !world.is_true(&cur).await?
                || ((equal(world, &k, &text("provider")).await?)
                    && (equal(world, &cur, &text("auto")).await?))
            {
                put_item(world, &aux_comp, &k, val.clone()).await?;
                world
                    .call(
                        &migrated_keys,
                        "append",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11 += &shown(world, &k, ' ', "").await?;
                            shown_11.push_str("=");
                            shown_11 += &shown(world, &raw, ' ', "").await?;
                            Val::from(shown_11)
                        }]),
                    )
                    .await?;
            }
        }
        if world.is_true(&migrated_keys).await? || {
            let mut found_13 = false;
            let mut each_15 = Each::of(
                world,
                &world.call(&legacy, "values", Args::default()).await?,
            )
            .await?;
            'search_14: while let Some(thing_16) = each_15.next(world).await? {
                let v = thing_16;
                if !v.is_none() {
                    found_13 = true;
                    break 'search_14;
                }
            }
            found_13
        } {
            put_item(world, &config, &text("compression"), comp.clone()).await?;
            let message = if world.is_true(&migrated_keys).await? {
                {
                    let mut shown_12 = String::new();
                    shown_12
                        .push_str("  ✓ Migrated compression.summary_* → auxiliary.compression: ");
                    shown_12 += &shown(
                        world,
                        &world
                            .call(&text(", "), "join", Args::new([migrated_keys.clone()]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_12)
                }
            } else {
                text("  ✓ Removed unused compression.summary_* keys")
            };
            call(
                world,
                "hermes_cli.config_migrations:_record",
                Args::new([results.clone(), quiet.clone(), Val::None, message.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_installed_user_plugins`
fn installed_user_plugins(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let disabled = locals.take("disabled");
        let c = call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?;
        let found = list(vec![]);
        let mut done_1 = block(async {
            let user_plugins_dir = op(
                world,
                Op::Div,
                &world.call(&c, "get_hermes_home", Args::default()).await?,
                &text("plugins"),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&user_plugins_dir, "is_dir", Args::default())
                        .await?,
                )
                .await?
            {
                let mut mf = Val::None;
                let mut manifest = Val::None;
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([world
                            .call(&user_plugins_dir, "iterdir", Args::default())
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let child = thing_3;
                    if !(world
                        .is_true(&world.call(&child, "is_dir", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    let mut manifest_file =
                        op(world, Op::Div, &child, &text("plugin.yaml")).await?;
                    if !(world
                        .is_true(
                            &world
                                .call(&manifest_file, "exists", Args::default())
                                .await?,
                        )
                        .await?)
                    {
                        manifest_file = op(world, Op::Div, &child, &text("plugin.yml")).await?;
                    }
                    if !(world
                        .is_true(
                            &world
                                .call(&manifest_file, "exists", Args::default())
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    let mut done_4 = block(async {
                        let scope_5 = call(
                            world,
                            "builtins:open",
                            Args::new([manifest_file.clone()]).with("encoding", text("utf-8-sig")),
                        )
                        .await?;
                        let entered_7 = enter(world, &scope_5).await?;
                        let done_6 = block(async {
                            mf = entered_7;
                            manifest = {
                                let first_8 = world
                                    .call(&c, "fast_safe_load", Args::new([mf.clone()]))
                                    .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    NewDict::default().done()
                                }
                            };
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_5, done_6).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_9) = &done_4 {
                        let error_9 = error_9.clone();
                        if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                            done_4 = block(async {
                                manifest = NewDict::default().done();
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_4? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    let name = {
                        let first_10 = world
                            .call(&manifest, "get", Args::new([text("name")]))
                            .await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            world.get(&child, "name").await?
                        }
                    };
                    if !contains(world, &disabled, &name).await? {
                        world
                            .call(&found, "append", Args::new([name.clone()]))
                            .await?;
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(found.clone())
    })
}

/// `hermes_cli.config_migrations:_migrate_to_21`
fn migrate_to_21(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let plugins_cfg = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), text("plugins")]),
        )
        .await?;
        if contains(world, &plugins_cfg, &text("enabled")).await? {
            return Ok(Val::None);
        }
        let disabled = {
            let first_1 = world
                .call(
                    &plugins_cfg,
                    "get",
                    Args::new([text("disabled"), list(vec![])]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        let grandfathered = call(
            world,
            "hermes_cli.config_migrations:_installed_user_plugins",
            Args::new([
                if world
                    .is_instance(&disabled, &world.name("builtins:list")?)
                    .await?
                {
                    call(world, "builtins:set", Args::new([disabled.clone()])).await?
                } else {
                    call(world, "builtins:set", Args::default()).await?
                },
            ]),
        )
        .await?;
        put_item(world, &plugins_cfg, &text("enabled"), grandfathered.clone()).await?;
        put_item(world, &config, &text("plugins"), plugins_cfg.clone()).await?;
        let message = if world.is_true(&grandfathered).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("  ✓ Plugins now opt-in: grandfathered ");
                shown_2 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([grandfathered.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" existing plugin(s) into plugins.enabled");
                Val::from(shown_2)
            }
        } else {
            text(
                "  ✓ Plugins now opt-in: no existing plugins to grandfather. Use `hermes plugins enable <name>` to activate.",
            )
        };
        call(
            world,
            "hermes_cli.config_migrations:_record",
            Args::new([
                results.clone(),
                quiet.clone(),
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("plugins.enabled (opt-in allow-list, ");
                    shown_3 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([grandfathered.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(" grandfathered)");
                    Val::from(shown_3)
                },
                message.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_23`
fn migrate_to_23(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let c = call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?;
        let default_config = world.get(&c, "DEFAULT_CONFIG").await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_migrations:_local_files_allowed",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.config_migrations:_defer",
                Args::new([call(
                    world,
                    "hermes_cli.config_migrations:MakeDir",
                    Args::default().with("parts", Val::tuple([text("logs"), text("curator")])),
                )
                .await?]),
            )
            .await?;
        }
        let seed_missing = world.closure(
            "hermes_cli.config_migrations:_migrate_to_23.<locals>._seed_missing",
            &[],
            migrate_to_23_seed_missing,
            vec![
                Param {
                    name: "section",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "defaults",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        let raw_curator = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), text("curator")]),
        )
        .await?;
        let added_curator = world
            .call(
                &seed_missing,
                "__call__",
                Args::new([
                    raw_curator.clone(),
                    world
                        .call(
                            &default_config,
                            "get",
                            Args::new([text("curator"), NewDict::default().done()]),
                        )
                        .await?,
                ]),
            )
            .await?;
        if world.is_true(&added_curator).await? {
            put_item(world, &config, &text("curator"), raw_curator.clone()).await?;
        }
        let raw_aux = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), text("auxiliary")]),
        )
        .await?;
        let raw_aux_curator = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([raw_aux.clone(), text("curator")]),
        )
        .await?;
        let added_aux = world
            .call(
                &seed_missing,
                "__call__",
                Args::new([
                    raw_aux_curator.clone(),
                    world
                        .call(
                            &world
                                .call(
                                    &default_config,
                                    "get",
                                    Args::new([text("auxiliary"), NewDict::default().done()]),
                                )
                                .await?,
                            "get",
                            Args::new([text("curator"), NewDict::default().done()]),
                        )
                        .await?,
                ]),
            )
            .await?;
        if world.is_true(&added_aux).await? {
            put_item(world, &raw_aux, &text("curator"), raw_aux_curator.clone()).await?;
            put_item(world, &config, &text("auxiliary"), raw_aux.clone()).await?;
        }
        if world.is_true(&added_curator).await? || world.is_true(&added_aux).await? {
            call(world, "hermes_cli.config_migrations:_keep", Args::default()).await?;
            let mut each_1 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("curator"), added_curator.clone()]),
                    Val::tuple([text("auxiliary.curator"), added_aux.clone()]),
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let label = part_3;
                let added = part_4;
                if !world.is_true(&added).await? {
                    continue;
                }
                world
                    .call(
                        &item(world, &results, &text("config_added")).await?,
                        "append",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &label, ' ', "").await?;
                            shown_5.push_str(" (");
                            shown_5 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([added.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str(" default key(s))");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                if !world.is_true(&quiet).await? {
                    call(
                        world,
                        "hermes_cli.config_migrations:_print",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("  ✓ ");
                            shown_6 += &shown(
                                world,
                                &if equal(world, &label, &text("curator")).await? {
                                    text("Curator")
                                } else {
                                    label.clone()
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6.push_str(" settings now available (");
                            shown_6 += &shown(
                                world,
                                &world
                                    .call(&text(", "), "join", Args::new([added.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6.push_str(") — edit via `hermes config set`");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_23.<locals>._seed_missing`
fn migrate_to_23_seed_missing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let section = locals.take("section");
        let defaults = locals.take("defaults");
        let added = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &defaults).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k_2 = thing_3;
                if !(!contains(world, &section, &k_2).await?) {
                    continue;
                }
                all_1.push(k_2.clone());
            }
            all_1
        });
        let mut each_4 = Each::of(world, &added).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let k = thing_5;
            put_item(
                world,
                &section,
                &k,
                call(
                    world,
                    "copy:deepcopy",
                    Args::new([item(world, &defaults, &k).await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok(added.clone())
    })
}

/// `hermes_cli.config_migrations:_migrate_to_29`
fn migrate_to_29(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let mut touched = Val::Bool(false);
        let mut each_1 = Each::of(world, &Val::tuple([text("memory"), text("skills")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let subsystem = thing_2;
            let sub = world
                .call(&config, "get", Args::new([subsystem.clone()]))
                .await?;
            if !(world
                .is_instance(&sub, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &sub, &text("write_mode")).await?)
            {
                continue;
            }
            let old = world
                .call(&sub, "pop", Args::new([text("write_mode")]))
                .await?;
            let old_norm = if world
                .is_instance(&old, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world.call(&old, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                old.clone()
            };
            put_item(
                world,
                &sub,
                &text("write_approval"),
                Val::Bool(equal(world, &old_norm, &text("approve")).await?),
            )
            .await?;
            put_item(world, &config, &subsystem, sub.clone()).await?;
            touched = Val::Bool(true);
            world
                .call(
                    &item(world, &results, &text("config_added")).await?,
                    "append",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &subsystem, ' ', "").await?;
                        shown_3.push_str(".write_mode → write_approval=");
                        shown_3 += &shown(
                            world,
                            &item(world, &sub, &text("write_approval")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        if world.is_true(&touched).await? {
            call(
                world,
                "hermes_cli.config_migrations:_record",
                Args::new([
                    results.clone(),
                    quiet.clone(),
                    Val::None,
                    text("  ✓ Renamed write_mode → write_approval (boolean gate)"),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_33`
fn migrate_to_33(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let raw_deleg = world
            .call(&config, "get", Args::new([text("delegation")]))
            .await?;
        if !(world
            .is_instance(&raw_deleg, &world.name("builtins:dict")?)
            .await?
            && (contains(world, &raw_deleg, &text("max_async_children")).await?))
        {
            return Ok(Val::None);
        }
        let old_async = world
            .call(&raw_deleg, "pop", Args::new([text("max_async_children")]))
            .await?;
        let mut old_async_i = Val::None;
        let mut done_1 = block(async {
            old_async_i = call(world, "builtins:int", Args::new([old_async.clone()])).await?;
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
                    old_async_i = Val::None;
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
        if !old_async_i.is_none()
            && (ordered(world, &old_async_i, &Val::Int(3), std::cmp::Ordering::is_gt).await?)
        {
            let mut cur_children = Val::None;
            let mut done_3 = block(async {
                cur_children = call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(
                            &raw_deleg,
                            "get",
                            Args::new([text("max_concurrent_children"), Val::Int(3)]),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        cur_children = Val::Int(3);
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
            if ordered(
                world,
                &old_async_i,
                &cur_children,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                put_item(
                    world,
                    &raw_deleg,
                    &text("max_concurrent_children"),
                    old_async_i.clone(),
                )
                .await?;
                world
                    .call(
                        &item(world, &results, &text("config_added")).await?,
                        "append",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("delegation.max_concurrent_children=");
                            shown_5 += &shown(world, &old_async_i, ' ', "").await?;
                            shown_5.push_str(" (folded from deprecated max_async_children)");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
            }
        }
        put_item(world, &config, &text("delegation"), raw_deleg.clone()).await?;
        call(world, "hermes_cli.config_migrations:_record", Args::new([results.clone(), quiet.clone(), Val::None, text("  ✓ Removed deprecated delegation.max_async_children — delegation.max_concurrent_children now caps background delegations too.")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_34`
fn migrate_to_34(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let available_personalities = world
            .look_up("hermes_cli.personality:available_personalities")
            .await?;
        let normalize_personality_name = world
            .look_up("hermes_cli.personality:normalize_personality_name")
            .await?;
        let prompt_text = world.look_up("hermes_cli.personality:prompt_text").await?;
        let render_personality_prompt = world
            .look_up("hermes_cli.personality:render_personality_prompt")
            .await?;
        let mut touched = Val::Bool(false);
        let raw_display = world
            .call(&config, "get", Args::new([text("display")]))
            .await?;
        let mut old_name = text("");
        if world
            .is_instance(&raw_display, &world.name("builtins:dict")?)
            .await?
        {
            old_name = world
                .call(
                    &normalize_personality_name,
                    "__call__",
                    Args::new([world
                        .call(
                            &raw_display,
                            "get",
                            Args::new([text("personality"), text("")]),
                        )
                        .await?]),
                )
                .await?;
            if world.is_true(&old_name).await? {
                put_item(world, &raw_display, &text("personality"), text("")).await?;
                put_item(world, &config, &text("display"), raw_display.clone()).await?;
                touched = Val::Bool(true);
            }
        }
        let raw_agent = world
            .call(&config, "get", Args::new([text("agent")]))
            .await?;
        let mut scrubbed_text = Val::Bool(false);
        if world
            .is_instance(&raw_agent, &world.name("builtins:dict")?)
            .await?
        {
            let manual = world
                .call(
                    &prompt_text,
                    "__call__",
                    Args::new([world
                        .call(
                            &raw_agent,
                            "get",
                            Args::new([text("system_prompt"), text("")]),
                        )
                        .await?]),
                )
                .await?;
            if world.is_true(&manual).await? {
                let rendered = set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &available_personalities,
                                        "__call__",
                                        Args::new([config.clone()]),
                                    )
                                    .await?,
                                "values",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let defn = thing_3;
                        all_1.push(
                            world
                                .call(
                                    &render_personality_prompt,
                                    "__call__",
                                    Args::new([defn.clone()]),
                                )
                                .await?,
                        );
                    }
                    all_1
                })
                .await?;
                if contains(world, &rendered, &manual).await? {
                    put_item(world, &raw_agent, &text("system_prompt"), text("")).await?;
                    put_item(world, &config, &text("agent"), raw_agent.clone()).await?;
                    touched = Val::Bool(true);
                    scrubbed_text = Val::Bool(true);
                }
            }
        }
        if !world.is_true(&touched).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.config_migrations:_record",
            Args::new([
                results.clone(),
                quiet.clone(),
                text("display.personality=none (one-time reset)"),
                Val::None,
            ]),
        )
        .await?;
        if world.is_true(&quiet).await? {
            return Ok(Val::None);
        }
        if world.is_true(&old_name).await? {
            call(world, "hermes_cli.config_migrations:_print", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("  ✓ Personality reset to none (was '");
shown_4 += &shown(world, &old_name, ' ', "").await?;
shown_4.push_str("'). Personality state was previously saved inconsistently across surfaces and could re-enable a personality you had turned off. Run /personality ");
shown_4 += &shown(world, &old_name, ' ', "").await?;
shown_4.push_str(" to turn it back on.");
Val::from(shown_4) }])).await?;
        }
        if world.is_true(&scrubbed_text).await? {
            call(world, "hermes_cli.config_migrations:_print", Args::new([text("  ✓ Removed personality text from agent.system_prompt (written by an older /personality). That field is now reserved for manual system prompts; personalities live in display.personality.")])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_38`
fn migrate_to_38(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let legacy_relay_plugin_keys = world
            .look_up("hermes_cli.relay_plugin_cutover:legacy_relay_plugin_keys")
            .await?;
        let plugins = world
            .call(&config, "get", Args::new([text("plugins")]))
            .await?;
        if !(world
            .is_instance(&plugins, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let enabled = world
            .call(&plugins, "get", Args::new([text("enabled")]))
            .await?;
        let removed = world
            .call(
                &legacy_relay_plugin_keys,
                "__call__",
                Args::new([enabled.clone()]),
            )
            .await?;
        if !world.is_true(&removed).await?
            || !(world
                .is_instance(&enabled, &world.name("builtins:list")?)
                .await?)
        {
            return Ok(Val::None);
        }
        put_item(
            world,
            &plugins,
            &text("enabled"),
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &enabled).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let value = thing_3;
                    if !(!contains(world, &removed, &value).await?) {
                        continue;
                    }
                    all_1.push(value.clone());
                }
                all_1
            }),
        )
        .await?;
        put_item(world, &config, &text("plugins"), plugins.clone()).await?;
        call(world, "hermes_cli.config_migrations:_keep", Args::default()).await?;
        let message = {
            let mut shown_4 = String::new();
            shown_4.push_str("Removed legacy Relay plugin from plugins.enabled: ");
            shown_4 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([removed.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push_str(". Configure a standard user or system Relay plugins.toml, or use HERMES_NEMO_RELAY_PLUGINS_TOML for an explicit user-file override.");
            Val::from(shown_4)
        };
        world
            .call(
                &item(world, &results, &text("warnings")).await?,
                "append",
                Args::new([message.clone()]),
            )
            .await?;
        if !world.is_true(&quiet).await? {
            call(
                world,
                "hermes_cli.config_migrations:_print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("  ⚠ ");
                    shown_5 += &shown(world, &message, ' ', "").await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_39`
fn migrate_to_39(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let mut changed = Val::Bool(false);
        let mut platform = Val::None;
        let mut toolsets = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("platform_toolsets"), text("known_builtin_toolsets")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let section = thing_2;
            let mapping = world
                .call(&config, "get", Args::new([section.clone()]))
                .await?;
            if !(world
                .is_instance(&mapping, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let mut each_3 = Each::of(
                world,
                &world.call(&mapping, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                platform = part_5;
                toolsets = part_6;
                if world
                    .is_instance(&toolsets, &world.name("builtins:list")?)
                    .await?
                    && (contains(world, &toolsets, &text("bfl")).await?)
                {
                    put_item(
                        world,
                        &mapping,
                        &platform,
                        list({
                            let mut all_7 = Vec::new();
                            let mut each_8 = Each::of(world, &toolsets).await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let ts = thing_9;
                                if !(!equal(world, &ts, &text("bfl")).await?) {
                                    continue;
                                }
                                all_7.push(ts.clone());
                            }
                            all_7
                        }),
                    )
                    .await?;
                    changed = Val::Bool(true);
                }
            }
            if world.is_true(&changed).await? {
                put_item(world, &config, &section, mapping.clone()).await?;
            }
        }
        if world.is_true(&changed).await? {
            call(world, "hermes_cli.config_migrations:_record", Args::new([results.clone(), quiet.clone(), text("removed retired 'bfl' toolset from saved toolset lists"), text("  ✓ Removed the retired BFL FLUX 3 toolset from saved toolset lists — video generation now lives under `hermes tools` → Video Generation (Nous Subscription or FAL).")])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_41`
fn migrate_to_41(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let quiet = locals.take("quiet");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_migrations:_local_files_allowed",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.config_migrations:_defer",
            Args::new([call(
                world,
                "hermes_cli.config_migrations:StripSoulProtocol",
                Args::default().with("quiet", quiet.clone()),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_45`
fn migrate_to_45(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let parse_config_string_list = world
            .look_up("agent.skill_utils:parse_config_string_list")
            .await?;
        let configurable_keys = world.look_up("tools.toolsets:_configurable_keys").await?;
        let get_plugin_toolset_keys = world
            .look_up("tools.toolsets:_get_plugin_toolset_keys")
            .await?;
        let toolset_allowed_for_platform = world
            .look_up("hermes_cli.toolset_scope:toolset_allowed_for_platform")
            .await?;
        let saved = world
            .call(&config, "get", Args::new([text("platform_toolsets")]))
            .await?;
        if !(world
            .is_instance(&saved, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        if contains(
            world,
            &world
                .call(
                    &parse_config_string_list,
                    "__call__",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.config_migrations:_dict_at",
                                Args::new([config.clone(), text("agent")]),
                            )
                            .await?,
                            "get",
                            Args::new([text("disabled_toolsets")]),
                        )
                        .await?]),
                )
                .await?,
            &text("connections"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let known = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), text("known_builtin_toolsets")]),
        )
        .await?;
        let explicit_keys = op(
            world,
            Op::Or,
            &world
                .call(&configurable_keys, "__call__", Args::default())
                .await?,
            &world
                .call(&get_plugin_toolset_keys, "__call__", Args::default())
                .await?,
        )
        .await?;
        let enabled_for = list(vec![]);
        let mut each_1 =
            Each::of(world, &world.call(&saved, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let platform = part_3;
            let toolsets = part_4;
            if !(world
                .is_instance(&toolsets, &world.name("builtins:list")?)
                .await?)
                || (contains(world, &toolsets, &text("connections")).await?)
            {
                continue;
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &toolset_allowed_for_platform,
                            "__call__",
                            Args::new([text("connections"), platform.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            if !({
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &toolsets).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let ts = thing_8;
                    if (contains(
                        world,
                        &explicit_keys,
                        &call(world, "builtins:str", Args::new([ts.clone()])).await?,
                    )
                    .await?)
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            }) {
                continue;
            }
            let offered = world
                .call(&known, "get", Args::new([platform.clone()]))
                .await?;
            if world
                .is_instance(&offered, &world.name("builtins:list")?)
                .await?
                && (contains(world, &offered, &text("connections")).await?)
            {
                continue;
            }
            put_item(
                world,
                &saved,
                &platform,
                call(
                    world,
                    "builtins:sorted",
                    Args::new([set(world, {
                        let mut all_9 = Vec::new();
                        all_9.extend(
                            world
                                .items(
                                    &call(
                                        world,
                                        "builtins:map",
                                        Args::new([world.name("builtins:str")?, toolsets.clone()]),
                                    )
                                    .await?,
                                )
                                .await?,
                        );
                        all_9.push(text("connections"));
                        all_9
                    })
                    .await?]),
                )
                .await?,
            )
            .await?;
            if world
                .is_instance(&offered, &world.name("builtins:list")?)
                .await?
            {
                put_item(
                    world,
                    &known,
                    &platform,
                    call(
                        world,
                        "builtins:sorted",
                        Args::new([set(world, {
                            let mut all_10 = Vec::new();
                            all_10.extend(
                                world
                                    .items(
                                        &call(
                                            world,
                                            "builtins:map",
                                            Args::new([
                                                world.name("builtins:str")?,
                                                offered.clone(),
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                            );
                            all_10.push(text("connections"));
                            all_10
                        })
                        .await?]),
                    )
                    .await?,
                )
                .await?;
            }
            world
                .call(
                    &enabled_for,
                    "append",
                    Args::new([call(world, "builtins:str", Args::new([platform.clone()])).await?]),
                )
                .await?;
        }
        if !world.is_true(&enabled_for).await? {
            return Ok(Val::None);
        }
        put_item(world, &config, &text("platform_toolsets"), saved.clone()).await?;
        if world.is_true(&known).await? {
            put_item(
                world,
                &config,
                &text("known_builtin_toolsets"),
                known.clone(),
            )
            .await?;
        }
        let platforms = world
            .call(
                &text(", "),
                "join",
                Args::new([
                    call(world, "builtins:sorted", Args::new([enabled_for.clone()])).await?,
                ]),
            )
            .await?;
        call(world, "hermes_cli.config_migrations:_record", Args::new([results.clone(), quiet.clone(), { let mut shown_11 = String::new();
shown_11.push_str("enabled the connections toolset for ");
shown_11 += &shown(world, &platforms, ' ', "").await?;
Val::from(shown_11) }, { let mut shown_12 = String::new();
shown_12.push_str("  ✓ Enabled the Connections toolset (Gmail, Linear, Notion, local MCP servers) for ");
shown_12 += &shown(world, &platforms, ' ', "").await?;
shown_12.push_str(". Uncheck Connections in `hermes tools` to turn it off.");
Val::from(shown_12) }])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_46`
fn migrate_to_46(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let parse_boolish = world.look_up("tools.mcp.models:_parse_boolish").await?;
        let servers = world
            .call(&config, "get", Args::new([text("mcp_servers")]))
            .await?;
        if !(world
            .is_instance(&servers, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let legacy = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&servers, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let n = part_4;
                let e = part_5;
                if !(world.is_instance(&e, &world.name("builtins:dict")?).await?
                    && (contains(world, &e, &text("disabled")).await?))
                {
                    continue;
                }
                new_1.put(n.clone(), e.clone());
            }
            new_1.done()
        };
        let turned_off = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_6 = Vec::new();
                let mut each_7 =
                    Each::of(world, &world.call(&legacy, "items", Args::default()).await?).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let n = part_9;
                    let e = part_10;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &parse_boolish,
                                    "__call__",
                                    Args::new([item(world, &e, &text("disabled")).await?])
                                        .with("default", Val::Bool(false)),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_6.push(n.clone());
                }
                all_6
            })])
            .with("key", world.name("builtins:str")?),
        )
        .await?;
        if !world.is_true(&turned_off).await? {
            return Ok(Val::None);
        }
        let mut each_11 = Each::of(world, &turned_off).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let name = thing_12;
            remove_item(
                world,
                &item(world, &legacy, &name).await?,
                &text("disabled"),
            )
            .await?;
            let new_13 = Val::Bool(false);
            put_item(
                world,
                &item(world, &legacy, &name).await?,
                &text("enabled"),
                new_13,
            )
            .await?;
        }
        let names = world
            .call(
                &text(", "),
                "join",
                Args::new([call(
                    world,
                    "builtins:map",
                    Args::new([world.name("builtins:str")?, turned_off.clone()]),
                )
                .await?]),
            )
            .await?;
        call(
            world,
            "hermes_cli.config_migrations:_record",
            Args::new([
                results.clone(),
                quiet.clone(),
                {
                    let mut shown_14 = String::new();
                    shown_14.push_str("mcp_servers: disabled → enabled: false (");
                    shown_14 += &shown(world, &names, ' ', "").await?;
                    shown_14.push_str(")");
                    Val::from(shown_14)
                },
                {
                    let mut shown_15 = String::new();
                    shown_15.push_str(
                        "  ✓ Turned off MCP servers the profile editor had marked disabled: ",
                    );
                    shown_15 += &shown(world, &names, ' ', "").await?;
                    shown_15.push_str(".");
                    Val::from(shown_15)
                },
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_48`
fn migrate_to_48(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let default_sandbox_image = world
            .look_up("hermes_cli.config_defaults:DEFAULT_SANDBOX_IMAGE")
            .await?;
        let legacy_sandbox_images = world
            .look_up("hermes_cli.config_defaults:LEGACY_SANDBOX_IMAGES")
            .await?;
        call(world, "hermes_cli.config_migrations:_rewrite_stale_defaults", Args::new([config.clone(), results.clone(), quiet.clone()]).with("section", text("terminal")).with("rows", list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &legacy_sandbox_images).await?;
while let Some(thing_3) = each_2.next(world).await? {
let _legacy = thing_3;
let mut each_4 = Each::of(world, &Val::tuple([Val::tuple([text("docker_image"), _legacy.clone()]), Val::tuple([text("modal_image"), _legacy.clone()]), Val::tuple([text("daytona_image"), _legacy.clone()]), Val::tuple([text("singularity_image"), { let mut shown_6 = String::new();
shown_6.push_str("docker://");
shown_6 += &shown(world, &_legacy, ' ', "").await?;
Val::from(shown_6) }])])).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_7, part_8] = unpack(world, &thing_5).await?;
let key = part_7;
let old = part_8;
all_1.push(Val::tuple([key.clone(), old.clone(), Val::None, { let mut shown_9 = String::new();
shown_9.push_str("terminal.");
shown_9 += &shown(world, &key, ' ', "").await?;
shown_9.push_str(" unset (follows the default, ");
shown_9 += &shown(world, &default_sandbox_image, ' ', "").await?;
shown_9.push_str(")");
Val::from(shown_9) }, { let mut shown_10 = String::new();
shown_10.push_str("  ✓ terminal.");
shown_10 += &shown(world, &key, ' ', "").await?;
shown_10.push_str(": was the old default; now follows the default sandbox image (");
shown_10 += &shown(world, &default_sandbox_image, ' ', "").await?;
shown_10.push_str(")");
Val::from(shown_10) }]));
}
}
all_1 }))).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_49`
fn migrate_to_49(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let default_vercel_image = world
            .look_up("hermes_cli.config_defaults:DEFAULT_VERCEL_IMAGE")
            .await?;
        let legacy_vercel_runtime = world
            .look_up("hermes_cli.config_defaults:LEGACY_VERCEL_RUNTIME")
            .await?;
        world.call(&call(world, "hermes_cli.config_migrations:_rewrite_stale_default", Args::default().with("section", text("terminal")).with("key", text("vercel_runtime")).with("old", legacy_vercel_runtime.clone()).with("new", Val::None).with("added", { let mut shown_1 = String::new();
shown_1.push_str("terminal.vercel_runtime unset (fresh sandboxes use terminal.vercel_image, ");
shown_1 += &shown(world, &default_vercel_image, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }).with("message", { let mut shown_2 = String::new();
shown_2.push_str("  ✓ terminal.vercel_runtime: was the old default; fresh sandboxes now use the managed image (");
shown_2 += &shown(world, &default_vercel_image, ' ', "").await?;
shown_2.push_str(")");
Val::from(shown_2) })).await?, "__call__", Args::new([config.clone(), results.clone(), quiet.clone()])).await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_migrations:_local_files_allowed",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(world, "hermes_cli.config_migrations:_defer", Args::new([call(world, "hermes_cli.config_migrations:RemoveEnvIfEquals", Args::default().with("name", text("TERMINAL_VERCEL_RUNTIME")).with("value", legacy_vercel_runtime.clone()).with("notice", text("  ✓ Cleared TERMINAL_VERCEL_RUNTIME from .env (was the old default; the image is used instead)")).with("quiet", quiet.clone())).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_50`
fn migrate_to_50(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let security = world
            .call(&config, "get", Args::new([text("security")]))
            .await?;
        if !(world
            .is_instance(&security, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let present = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.config_migrations:_RETIRED_TIRITH_KEYS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key_2 = thing_3;
                if !(contains(world, &security, &key_2).await?) {
                    continue;
                }
                all_1.push(key_2.clone());
            }
            all_1
        });
        if !world.is_true(&present).await? {
            return Ok(Val::None);
        }
        let mut each_4 = Each::of(world, &present).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let key = thing_5;
            remove_item(world, &security, &key).await?;
        }
        call(world, "hermes_cli.config_migrations:_record", Args::new([results.clone(), quiet.clone(), text("removed security.tirith_* (scanner no longer bundled)"), text("  ✓ Removed security.tirith_* — the tirith scanner is no longer bundled with Hermes.")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_prompt_caching_child_lines`
fn prompt_caching_child_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world.call(&text_, "splitlines", Args::default()).await?,
                list(vec![]),
                Val::None,
            ]),
        )
        .await?;
        let lines = part_1;
        let block_ = part_2;
        let mut indent = part_3;
        let mut child = Val::None;
        let mut stripped = Val::None;
        let mut width = Val::None;
        let mut each_4 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([lines.clone()])).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let i = part_6;
            let line = part_7;
            let match_ = world
                .call(
                    &world
                        .look_up("hermes_cli.config_migrations:_TOP_LEVEL_KEY")
                        .await?,
                    "match",
                    Args::new([line.clone()]),
                )
                .await?;
            if !world.is_true(&match_).await?
                || (!equal(
                    world,
                    &world
                        .call(&match_, "group", Args::new([Val::Int(1)]))
                        .await?,
                    &text("prompt_caching"),
                )
                .await?)
            {
                continue;
            }
            let mut each_8 = Each::of(
                world,
                &item(
                    world,
                    &lines,
                    &slice(
                        world,
                        op(world, Op::Add, &i, &Val::Int(1)).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                child = thing_9;
                stripped = world
                    .call(&child, "lstrip", Args::new([text(" \t")]))
                    .await?;
                if !world.is_true(&stripped).await?
                    || world
                        .is_true(
                            &world
                                .call(&stripped, "startswith", Args::new([text("#")]))
                                .await?,
                        )
                        .await?
                {
                    continue;
                }
                if is_same(&stripped, &child) {
                    break;
                }
                width = op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([child.clone()])).await?,
                    &call(world, "builtins:len", Args::new([stripped.clone()])).await?,
                )
                .await?;
                indent = if indent.is_none() {
                    width.clone()
                } else {
                    indent.clone()
                };
                if equal(world, &width, &indent).await? {
                    world
                        .call(&block_, "append", Args::new([child.clone()]))
                        .await?;
                }
            }
            break;
        }
        Ok(block_.clone())
    })
}

/// `hermes_cli.config_migrations:_migrate_to_54`
fn migrate_to_54(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let section = world
            .call(&config, "get", Args::new([text("prompt_caching")]))
            .await?;
        if !(world
            .is_instance(&section, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&section, "get", Args::new([text("cache_ttl")]))
                    .await?,
                &text("5m"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let plan_inputs = world
            .call(
                &world
                    .look_up("hermes_cli.config_migrations:_PLAN_INPUTS")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        let mut seeded = Val::None;
        if !plan_inputs.is_none() {
            let raw_text = {
                let first_1 = world.get(&plan_inputs, "raw_config_text").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            };
            seeded = {
                let first_6 = call(world, "builtins:bool", Args::new([raw_text.clone()])).await?;
                if world.is_true(&first_6).await? {
                    Val::Bool({
                        let mut found_2 = false;
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.config_migrations:_prompt_caching_child_lines",
                                Args::new([raw_text.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        'search_3: while let Some(thing_5) = each_4.next(world).await? {
                            let line = thing_5;
                            if (world.is_true(&world.call(&world.look_up("hermes_cli.config_migrations:_TEMPLATE_CACHE_TTL_LINE").await?, "fullmatch", Args::new([line.clone()])).await?).await?) {
found_2 = true;
break 'search_3;
}
                        }
                        found_2
                    })
                } else {
                    first_6
                }
            };
        } else {
            let supports_file_tooling = world
                .look_up("hermes_cli.config_backend:supports_file_tooling")
                .await?;
            let path = world
                .call(
                    &call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?,
                    "get_config_path",
                    Args::default(),
                )
                .await?;
            seeded = {
                let first_11 = world
                    .call(&supports_file_tooling, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_11).await? {
                    Val::Bool({
                        let mut found_7 = false;
                        let mut each_9 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.config_migrations:_prompt_caching_child_lines",
                                Args::new([world
                                    .call(
                                        &path,
                                        "read_text",
                                        Args::default().with("encoding", text("utf-8-sig")),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?;
                        'search_8: while let Some(thing_10) = each_9.next(world).await? {
                            let line = thing_10;
                            if (world.is_true(&world.call(&world.look_up("hermes_cli.config_migrations:_TEMPLATE_CACHE_TTL_LINE").await?, "fullmatch", Args::new([line.clone()])).await?).await?) {
found_7 = true;
break 'search_8;
}
                        }
                        found_7
                    })
                } else {
                    first_11
                }
            };
        }
        if !world.is_true(&seeded).await? {
            if !world.is_true(&quiet).await? {
                call(world, "hermes_cli.config_migrations:_print", Args::new([text("  ℹ prompt_caching.cache_ttl: \"5m\" pins every session to the 5m cache tier; the default is now \"auto\" (1h for sessions you type into). Remove the line to follow it.")])).await?;
            }
            return Ok(Val::None);
        }
        remove_item(world, &section, &text("cache_ttl")).await?;
        call(world, "hermes_cli.config_migrations:_record", Args::new([results.clone(), quiet.clone(), text("removed prompt_caching.cache_ttl: \"5m\" (seeded by the config template)"), text("  ✓ Removed the template-seeded prompt_caching.cache_ttl: \"5m\". Prompt caching now follows \"auto\": the 1h tier for sessions you type into, 5m for subagents, cron and other machine-paced runs. Set cache_ttl: \"5m\" to pin the old behaviour.")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_55`
fn migrate_to_55(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let path = world.look_up("pathlib:Path").await?;
        let record_core_use = world
            .look_up("hermes_cli.left_core_migration:record_core_use")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        if world
            .is_true(
                &world
                    .call(
                        &record_core_use,
                        "__call__",
                        Args::new([
                            world
                                .call(
                                    &path,
                                    "__call__",
                                    Args::new([world
                                        .call(&get_hermes_home, "__call__", Args::default())
                                        .await?]),
                                )
                                .await?,
                            config.clone(),
                            Val::Int(55),
                        ]),
                    )
                    .await?,
            )
            .await?
        {
            call(world, "hermes_cli.config_migrations:_keep", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_56`
fn migrate_to_56(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let model_retirement = world
            .look_up("hermes_cli.model_retirement:model_retirement")
            .await?;
        let reference_slots = world
            .look_up("hermes_cli.moa_config:_reference_slots")
            .await?;
        let moa = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([config.clone(), text("moa")]),
        )
        .await?;
        let moved = list(vec![]);
        let flat = if contains(world, &moa, &text("reference_models")).await? {
            list(vec![Val::tuple([text("moa"), moa.clone()])])
        } else {
            list(vec![])
        };
        let mut slot = Val::None;
        let mut retired = Val::None;
        let mut each_1 = Each::of(
            world,
            &list({
                let mut all_5 = Vec::new();
                all_5.extend(
                    world
                        .items(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.config_migrations:_dict_at",
                                        Args::new([moa.clone(), text("presets")]),
                                    )
                                    .await?,
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?,
                );
                all_5.extend(world.items(&flat).await?);
                all_5
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let preset = part_4;
            if !(world
                .is_instance(&preset, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let refs = world
                .call(
                    &reference_slots,
                    "__call__",
                    Args::new([world
                        .call(&preset, "get", Args::new([text("reference_models")]))
                        .await?]),
                )
                .await?;
            let mut each_6 = Each::of(world, &refs).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                slot = thing_7;
                retired = {
                    let first_10 = Val::Bool(
                        world
                            .is_instance(&slot, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_10).await? {
                        world
                            .call(
                                &model_retirement,
                                "__call__",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_8 = world
                                                .call(&slot, "get", Args::new([text("provider")]))
                                                .await?;
                                            if world.is_true(&first_8).await? {
                                                first_8
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_9 = world
                                                .call(&slot, "get", Args::new([text("model")]))
                                                .await?;
                                            if world.is_true(&first_9).await? {
                                                first_9
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?
                    } else {
                        first_10
                    }
                };
                if world.is_true(&retired).await?
                    && (equal(
                        world,
                        &world.get(&retired, "model").await?,
                        &world
                            .look_up("hermes_cli.config_migrations:_RETIRED_MOA_CODEX_DEFAULT")
                            .await?,
                    )
                    .await?)
                {
                    put_item(
                        world,
                        &slot,
                        &text("model"),
                        world
                            .look_up("hermes_cli.config_migrations:_MOA_CODEX_REPLACEMENT")
                            .await?,
                    )
                    .await?;
                    put_item(world, &preset, &text("reference_models"), refs.clone()).await?;
                    world
                        .call(
                            &moved,
                            "append",
                            Args::new([
                                call(world, "builtins:str", Args::new([name.clone()])).await?
                            ]),
                        )
                        .await?;
                }
            }
        }
        if world.is_true(&moved).await? {
            call(
                world,
                "hermes_cli.config_migrations:_record",
                Args::new([
                    results.clone(),
                    quiet.clone(),
                    {
                        let mut shown_11 = String::new();
                        shown_11.push_str("moa.presets reference openai-codex:");
                        shown_11 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.config_migrations:_MOA_CODEX_REPLACEMENT")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str(" (");
                        shown_11 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world
                                        .call(
                                            &world.name("builtins:dict")?,
                                            "fromkeys",
                                            Args::new([moved.clone()]),
                                        )
                                        .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str(")");
                        Val::from(shown_11)
                    },
                    {
                        let mut shown_12 = String::new();
                        shown_12.push_str("  ✓ MoA preset(s) ");
                        shown_12 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world
                                        .call(
                                            &world.name("builtins:dict")?,
                                            "fromkeys",
                                            Args::new([moved.clone()]),
                                        )
                                        .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(": the openai-codex ");
                        shown_12 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.config_migrations:_RETIRED_MOA_CODEX_DEFAULT")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(
                            " advisor (retired from Codex with ChatGPT sign-in) now uses ",
                        );
                        shown_12 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.config_migrations:_MOA_CODEX_REPLACEMENT")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(
                            ". On Free/Go plans pick gpt-6-luna with `hermes moa configure`.",
                        );
                        Val::from(shown_12)
                    },
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:disable_suspicious_mcp_servers`
fn disable_suspicious_mcp_servers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let effects = locals.take("effects");
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.config_migrations:_EFFECTS")
                    .await?,
                "set",
                Args::new([effects.clone()]),
            )
            .await?;
        let done_1 = block(async {
            call(
                world,
                "hermes_cli.config_migrations:_disable_suspicious_mcp_servers",
                Args::new([config.clone(), results.clone(), quiet.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.config_migrations:_EFFECTS")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_disable_suspicious_mcp_servers`
fn disable_suspicious_mcp_servers_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let raw_mcp_servers = world
            .call(&config, "get", Args::new([text("mcp_servers")]))
            .await?;
        if !(world
            .is_instance(&raw_mcp_servers, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut validate_mcp_server_entry = Val::None;
        let mut done_1 = block(async {
            validate_mcp_server_entry = world
                .look_up("hermes_cli.mcp_security:validate_mcp_server_entry")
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
                            &world.look_up("hermes_cli.config_migrations:logger").await?,
                            "debug",
                            Args::new([text(
                                "MCP server check skipped: mcp_security did not import",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        let mut mcp_touched = Val::Bool(false);
        let mut issue = Val::None;
        let mut each_3 = Each::of(
            world,
            &world
                .call(&raw_mcp_servers, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let server_name = part_5;
            let entry = part_6;
            let issues = if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &validate_mcp_server_entry,
                        "__call__",
                        Args::new([server_name.clone(), entry.clone()]),
                    )
                    .await?
            } else {
                Val::None
            };
            if !world.is_true(&issues).await? {
                continue;
            }
            put_item(world, &entry, &text("enabled"), Val::Bool(false)).await?;
            mcp_touched = Val::Bool(true);
            world
                .call(
                    &item(world, &results, &text("warnings")).await?,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("Disabled suspicious MCP server '");
                        shown_7 += &shown(world, &server_name, ' ', "").await?;
                        shown_7.push_str("'");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            if !world.is_true(&quiet).await? {
                let mut each_8 = Each::of(world, &issues).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    issue = thing_9;
                    call(
                        world,
                        "hermes_cli.config_migrations:_print",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("  ⚠ ");
                            shown_10 += &shown(world, &issue, ' ', "").await?;
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
                }
                call(
                    world,
                    "hermes_cli.config_migrations:_print",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("  ⚠ Disabled MCP server '");
                        shown_11 += &shown(world, &server_name, ' ', "").await?;
                        shown_11.push_str("' pending review");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
            }
        }
        if world.is_true(&mcp_touched).await? {
            put_item(
                world,
                &config,
                &text("mcp_servers"),
                raw_mcp_servers.clone(),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_58`
fn migrate_to_58(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let existing = world
            .call(&config, "get", Args::new([text("voice")]))
            .await?;
        let voice = if world
            .is_instance(&existing, &world.name("builtins:dict")?)
            .await?
        {
            existing.clone()
        } else {
            NewDict::default().done()
        };
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&voice, "get", Args::new([text("voice_chat_mode")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        put_item(world, &voice, &text("voice_chat_mode"), text("chained")).await?;
        put_item(world, &config, &text("voice"), voice.clone()).await?;
        call(world, "hermes_cli.config_migrations:_record", Args::new([results.clone(), quiet.clone(), text("voice.voice_chat_mode=chained (kept; new configs default to auto)"), text("  ✓ Kept chained voice chat (voice.voice_chat_mode: chained). New installs pick a live voice engine automatically; set voice.voice_chat_mode: auto to opt in.")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:_migrate_to_59`
fn migrate_to_59(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let live = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([
                call(
                    world,
                    "hermes_cli.config_migrations:_dict_at",
                    Args::new([config.clone(), text("voice")]),
                )
                .await?,
                text("gpt_live"),
            ]),
        )
        .await?;
        if !equal(
            world,
            &world.call(&live, "get", Args::new([text("model")])).await?,
            &text("gpt-live-1"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        remove_item(world, &live, &text("model")).await?;
        call(world, "hermes_cli.config_migrations:_record", Args::new([results.clone(), quiet.clone(), text("removed voice.gpt_live.model=gpt-live-1 (now gpt-live-1.1)"), text("  ✓ GPT-Live now uses gpt-live-1.1 (voice.gpt_live.model was the old default gpt-live-1, which OpenAI deprecated). Set voice.gpt_live.model: gpt-live-1 to pin the old model.")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_migrations:pending_lsp_defaults`
fn pending_lsp_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let doc = locals.take("doc");
        let lsp = call(
            world,
            "hermes_cli.config_migrations:_dict_at",
            Args::new([doc.clone(), text("lsp")]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.config_migrations:_LSP_DEFAULTS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5, part_6, part_7] = unpack_rest(world, &thing_3, 3).await?;
                let key = part_4;
                let old = part_5;
                let new = part_6;
                let _unused = part_7;
                if !(equal(
                    world,
                    &world.call(&lsp, "get", Args::new([key.clone()])).await?,
                    &old,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(key.clone(), new.clone());
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.config_migrations:<lambda>:1125`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cur = locals.take("cur");
        Ok({
            let first_1 = Val::Bool(cur.is_none());
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.config_migrations:_lower_is",
                            Args::new([text("auto")]),
                        )
                        .await?,
                        "__call__",
                        Args::new([cur.clone()]),
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.config_migrations:<lambda>:1143`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(Val::Bool(matches!(
            world
                .call(&raw, "get", Args::new([text("verify_on_stop")]))
                .await?,
            Val::Bool(true)
        )))
    })
}

/// `hermes_cli.config_migrations:<lambda>:1184`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(Val::Bool(
            !contains(world, &raw, &text("ttl_minutes")).await?,
        ))
    })
}

/// `hermes_cli.config_migrations:<lambda>:1190`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let cur = locals.take("cur");
        Ok(Val::Bool(!cur.is_none()))
    })
}

/// `hermes_cli.config_migrations:<lambda>:1200`
fn lambda_6(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.config_migrations:<lambda>:1205`
fn lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(Val::Bool(
            contains(world, &raw, &text("multiplex_profile_allowlist")).await?,
        ))
    })
}

/// `hermes_cli.config_migrations:<lambda>:1234`
fn lambda_8(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.config_migrations:<lambda>:1240`
fn lambda_9(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(Val::Bool(
            contains(world, &raw, &text("bot_chat_delivery_timeout_seconds")).await?,
        ))
    })
}

/// `hermes_cli.config_migrations:migration_due_for_doc`
fn migration_due_for_doc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let current_ver = locals.take("current_ver");
        let latest_ver = locals.take("latest_ver");
        if !equal(world, &current_ver, &latest_ver).await? {
            return Ok(Val::Bool(
                ordered(world, &current_ver, &latest_ver, std::cmp::Ordering::is_lt).await?,
            ));
        }
        world
            .get(
                &call(
                    world,
                    "hermes_cli.config_migrations:plan_migrations",
                    Args::new([
                        raw.clone(),
                        item(
                            world,
                            &item(
                                world,
                                &world
                                    .look_up("hermes_cli.config_migrations:MIGRATIONS")
                                    .await?,
                                &Val::Int(-1),
                            )
                            .await?,
                            &Val::Int(0),
                        )
                        .await?,
                    ])
                    .with("config_only", Val::Bool(true))
                    .with("check_mcp", Val::Bool(false)),
                )
                .await?,
                "doc_changed",
            )
            .await
    })
}

/// `hermes_cli.config_migrations:migration_due`
fn migration_due(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_ver = locals.take("current_ver");
        let latest_ver = locals.take("latest_ver");
        if !equal(world, &current_ver, &latest_ver).await? {
            return Ok(Val::Bool(
                ordered(world, &current_ver, &latest_ver, std::cmp::Ordering::is_lt).await?,
            ));
        }
        call(
            world,
            "hermes_cli.config_migrations:migration_due_for_doc",
            Args::new([
                world
                    .call(
                        &call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?,
                        "read_raw_config_readonly",
                        Args::default(),
                    )
                    .await?,
                current_ver.clone(),
                latest_ver.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.config_migrations:prepare_readonly_home_for_migration_lock`
fn prepare_readonly_home_for_migration_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg_path = locals.take("cfg_path");
        let cfg = call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?;
        if !(world
            .is_true(
                &world
                    .call(&cfg, "supports_file_tooling", Args::default())
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&cfg, "config_exists", Args::new([cfg_path.clone()]))
                        .await?,
                )
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&cfg_path, "parent").await?,
                            "is_dir",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "os:access",
                    Args::new([
                        world.get(&cfg_path, "parent").await?,
                        world.look_up("os:W_OK").await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &cfg,
                    "read_config_version_stamp",
                    Args::default().with("raise_on_parse_error", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        let probe_stamp = part_1;
        let probe_latest = part_2;
        let probe_orig = world.call(&cfg, "read_raw_config", Args::default()).await?;
        if !(world
            .is_instance(&probe_orig, &world.get(&cfg, "FailedConfigRead").await?)
            .await?)
        {
            let plan = call(
                world,
                "hermes_cli.config_migrations:plan_migrations",
                Args::new([
                    probe_orig.clone(),
                    if probe_stamp.is_none() {
                        Val::Int(0)
                    } else {
                        probe_stamp.clone()
                    },
                ])
                .with("target_ver", probe_latest.clone())
                .with("unversioned", Val::Bool(probe_stamp.is_none()))
                .with("check_mcp", Val::Bool(true)),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_migrations:_effects_need_writable_home",
                        Args::new([world.get(&plan, "effects").await?]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &cfg,
                        "_secure_dir",
                        Args::new([world.get(&cfg_path, "parent").await?]),
                    )
                    .await?;
            }
        }
        call(
            world,
            "os:access",
            Args::new([
                world.get(&cfg_path, "parent").await?,
                world.look_up("os:W_OK").await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.config_migrations:compute_migration_stamp`
fn compute_migration_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_ver = locals.take("current_ver");
        let latest_ver = locals.take("latest_ver");
        let has_explicit_version = locals.take("has_explicit_version");
        let failed_step = locals.take("failed_step");
        if failed_step.is_none() {
            return Ok(latest_ver.clone());
        }
        Ok(if world.is_true(&has_explicit_version).await? {
            call(
                world,
                "builtins:max",
                Args::new([
                    current_ver.clone(),
                    op(world, Op::Sub, &failed_step, &Val::Int(1)).await?,
                ]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.config_migrations:_execute_migration_pass`
fn execute_migration_pass(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let original = locals.take("original");
        let current_ver = locals.take("current_ver");
        let latest_ver = locals.take("latest_ver");
        let has_explicit_version = locals.take("has_explicit_version");
        let results = locals.take("results");
        let effects = locals.take("effects");
        let quiet = locals.take("quiet");
        let read_error = locals.take("read_error");
        let config_only = locals.take("config_only");
        let check_mcp = locals.take("check_mcp");
        let inputs = locals.take("inputs");
        let newer_stamp_message = world
            .look_up("hermes_cli.config_version_stamp:newer_stamp_message")
            .await?;
        let unreadable = Val::Bool(!read_error.is_none());
        let floor_refused = {
            let first_2 = has_explicit_version.clone();
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        ordered(
                            world,
                            &current_ver,
                            &world
                                .look_up("hermes_cli.config_migrations:SUPPORT_FLOOR_VERSION")
                                .await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            ordered(world, &current_ver, &latest_ver, std::cmp::Ordering::is_lt)
                                .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        };
        let newer = {
            let first_3 = has_explicit_version.clone();
            if world.is_true(&first_3).await? {
                Val::Bool(
                    ordered(world, &current_ver, &latest_ver, std::cmp::Ordering::is_gt).await?,
                )
            } else {
                first_3
            }
        };
        let mut config = call(world, "copy:deepcopy", Args::new([original.clone()])).await?;
        let mut refused_reason = Val::None;
        let inputs_token = world
            .call(
                &world
                    .look_up("hermes_cli.config_migrations:_PLAN_INPUTS")
                    .await?,
                "set",
                Args::new([inputs.clone()]),
            )
            .await?;
        let mut stamp_to = Val::None;
        let done_4 = block(async {
            if world.is_true(&floor_refused).await?
                || world.is_true(&newer).await?
                || world.is_true(&unreadable).await?
            {
                refused_reason = if world.is_true(&unreadable).await? {
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str("config.yaml could not be read, so it was not migrated: ");
                        shown_5 += &shown(world, &read_error, ' ', "").await?;
                        Val::from(shown_5)
                    }
                } else {
                    if world.is_true(&newer).await? {
                        world
                            .call(
                                &newer_stamp_message,
                                "__call__",
                                Args::new([current_ver.clone()]),
                            )
                            .await?
                    } else {
                        call(
                            world,
                            "hermes_cli.config_migrations:support_floor_message",
                            Args::default(),
                        )
                        .await?
                    }
                };
                world
                    .call(
                        &world
                            .call(
                                &results,
                                "setdefault",
                                Args::new([text("warnings"), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([refused_reason.clone()]),
                    )
                    .await?;
                if world.is_true(&unreadable).await? {
                    put_item(world, &results, &text("failed_step"), {
                        let mut found_6 = None;
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .look_up("hermes_cli.config_migrations:MIGRATIONS")
                                .await?,
                        )
                        .await?;
                        'search_7: while let Some(thing_9) = each_8.next(world).await? {
                            let [part_10, part_11] = unpack(world, &thing_9).await?;
                            let ver = part_10;
                            let _unused = part_11;
                            if !(ordered(world, &ver, &current_ver, std::cmp::Ordering::is_gt)
                                .await?)
                            {
                                continue;
                            }
                            found_6 = Some(ver.clone());
                            break 'search_7;
                        }
                        match found_6 {
                            Some(found_6) => found_6,
                            None => latest_ver.clone(),
                        }
                    })
                    .await?;
                    put_item(
                        world,
                        &results,
                        &text("failed_warning"),
                        refused_reason.clone(),
                    )
                    .await?;
                }
                stamp_to = Val::None;
            } else {
                config = call(
                    world,
                    "hermes_cli.config_migrations:run_migrations",
                    Args::new([current_ver.clone(), results.clone(), quiet.clone()])
                        .with("config", config.clone())
                        .with("effects", effects.clone())
                        .with(
                            "unversioned",
                            Val::Bool(!world.is_true(&has_explicit_version).await?),
                        )
                        .with("config_only", config_only.clone())
                        .with("max_version", latest_ver.clone()),
                )
                .await?;
                stamp_to = call(
                    world,
                    "hermes_cli.config_migrations:compute_migration_stamp",
                    Args::new([current_ver.clone(), latest_ver.clone()])
                        .with("has_explicit_version", has_explicit_version.clone())
                        .with(
                            "failed_step",
                            world
                                .call(&results, "get", Args::new([text("failed_step")]))
                                .await?,
                        ),
                )
                .await?;
            }
            if world.is_true(&check_mcp).await?
                && !(world.is_true(&newer).await? || world.is_true(&unreadable).await?)
            {
                call(
                    world,
                    "hermes_cli.config_migrations:disable_suspicious_mcp_servers",
                    Args::new([config.clone(), results.clone(), quiet.clone()])
                        .with("effects", effects.clone()),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        let end_12 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.config_migrations:_PLAN_INPUTS")
                        .await?,
                    "reset",
                    Args::new([inputs_token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_12 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            config.clone(),
            stamp_to.clone(),
            refused_reason.clone(),
        ]))
    })
}

/// `hermes_cli.config_migrations:plan_migrations`
fn plan_migrations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let doc = locals.take("doc");
        let current_ver = locals.take("current_ver");
        let target_ver = locals.take("target_ver");
        let unversioned = locals.take("unversioned");
        let config_only = locals.take("config_only");
        let check_mcp = locals.take("check_mcp");
        let quiet = locals.take("quiet");
        let inputs = locals.take("inputs");
        let target_latest = if target_ver.is_none() {
            item(
                world,
                &item(
                    world,
                    &world
                        .look_up("hermes_cli.config_migrations:MIGRATIONS")
                        .await?,
                    &Val::Int(-1),
                )
                .await?,
                &Val::Int(0),
            )
            .await?
        } else {
            target_ver.clone()
        };
        let results = {
            let new_1 = NewDict::default();
            new_1.put(text("env_added"), list(vec![]));
            new_1.put(text("config_added"), list(vec![]));
            new_1.put(text("warnings"), list(vec![]));
            new_1.done()
        };
        let effects = list(vec![]);
        let [part_2, part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config_migrations:_execute_migration_pass",
                Args::new([doc.clone(), current_ver.clone(), target_latest.clone()])
                    .with(
                        "has_explicit_version",
                        Val::Bool(!world.is_true(&unversioned).await?),
                    )
                    .with("results", results.clone())
                    .with("effects", effects.clone())
                    .with("quiet", quiet.clone())
                    .with("config_only", config_only.clone())
                    .with("check_mcp", check_mcp.clone())
                    .with(
                        "inputs",
                        if inputs.is_none() {
                            call(
                                world,
                                "hermes_cli.config_migrations:MigrationInputs",
                                Args::default(),
                            )
                            .await?
                        } else {
                            inputs.clone()
                        },
                    ),
            )
            .await?,
        )
        .await?;
        let migrated = part_2;
        let stamp_to = part_3;
        let refused_reason = part_4;
        let plain_effects = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .iterator(&list({
                            let mut all_8 = Vec::new();
                            let mut each_9 = Each::of(world, &effects).await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                let item_ = thing_10;
                                all_8.push(
                                    call(
                                        world,
                                        "hermes_cli.config_migrations:unwrap_migration_effect",
                                        Args::new([item_.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_8
                        }))
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let eff = thing_7;
                    if !(world
                        .is_instance(
                            &eff,
                            &world
                                .look_up("hermes_cli.config_migrations:MigrationEffect")
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_5.push(eff.clone());
                }
                all_5
            })]),
        )
        .await?;
        let doc_changed = Val::Bool(!equal(world, &migrated, &doc).await?);
        call(
            world,
            "hermes_cli.config_migrations:ConfigMigrationPlan",
            Args::default()
                .with("document", migrated.clone())
                .with("doc_changed", doc_changed.clone())
                .with("needs_write", {
                    let first_11 = doc_changed.clone();
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        Val::Bool(
                            !stamp_to.is_none()
                                && (ordered(
                                    world,
                                    &current_ver,
                                    &stamp_to,
                                    std::cmp::Ordering::is_lt,
                                )
                                .await?),
                        )
                    }
                })
                .with("effects", plain_effects.clone())
                .with(
                    "config_added",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([item(world, &results, &text("config_added")).await?]),
                    )
                    .await?,
                )
                .with(
                    "warnings",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([item(world, &results, &text("warnings")).await?]),
                    )
                    .await?,
                )
                .with(
                    "failed_step",
                    world
                        .call(&results, "get", Args::new([text("failed_step")]))
                        .await?,
                )
                .with("stamp_to", stamp_to.clone())
                .with("refused_reason", refused_reason.clone()),
        )
        .await
    })
}

/// `hermes_cli.config_migrations:_bind_step_effects`
fn bind_step_effects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let step_effects = locals.take("step_effects");
        let results = locals.take("results");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &step_effects).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let eff = thing_3;
                all_1.push(
                    if world
                        .is_instance(
                            &eff,
                            &world
                                .look_up("hermes_cli.config_migrations:MigrationEffect")
                                .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "hermes_cli.config_migrations:BoundMigrationEffect",
                            Args::new([eff.clone(), results.clone()]),
                        )
                        .await?
                    } else {
                        eff.clone()
                    },
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.config_migrations:run_migrations`
fn run_migrations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_ver = locals.take("current_ver");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let config = locals.take("config");
        let effects = locals.take("effects");
        let unversioned = locals.take("unversioned");
        let config_only = locals.take("config_only");
        let stop_at_failure = locals.take("stop_at_failure");
        let max_version = locals.take("max_version");
        let mut working = config.clone();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.config_migrations:_CONFIG_ONLY")
                    .await?,
                "set",
                Args::new([config_only.clone()]),
            )
            .await?;
        let done_1 = block(async {
let mut cfg = Val::None;
let mut exc = Val::None;
let mut warning = Val::None;
let mut each_2 = Each::of(world, &world.look_up("hermes_cli.config_migrations:MIGRATIONS").await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4, part_5] = unpack(world, &thing_3).await?;
let target_ver = part_4;
let migration_fn = part_5;
if !max_version.is_none() && (ordered(world, &target_ver, &max_version, std::cmp::Ordering::is_gt).await?) {
continue;
}
let due = Val::Bool((ordered(world, &current_ver, &target_ver, std::cmp::Ordering::is_lt).await?) || (contains(world, &world.look_up("hermes_cli.config_migrations:STAMP_INDEPENDENT_STEPS").await?, &target_ver).await?));
if !world.is_true(&due).await? || (world.is_true(&unversioned).await? && (!contains(world, &world.look_up("hermes_cli.config_migrations:LEGACY_KEY_STEPS").await?, &target_ver).await?)) {
continue;
}
let mut candidate = call(world, "copy:deepcopy", Args::new([working.clone()])).await?;
let before_results = call(world, "copy:deepcopy", Args::new([results.clone()])).await?;
let step_effects = list(vec![]);
let effect_token = world.call(&world.look_up("hermes_cli.config_migrations:_EFFECTS").await?, "set", Args::new([step_effects.clone()])).await?;
let kept = list(vec![]);
let kept_token = world.call(&world.look_up("hermes_cli.config_migrations:_KEPT").await?, "set", Args::new([kept.clone()])).await?;
let mut done_6 = block(async {
world.call(&migration_fn, "__call__", Args::new([candidate.clone(), results.clone(), quiet.clone()])).await?;
if !world.is_true(&kept).await? {
candidate = working.clone();
} else if (!equal(world, &candidate, &working).await?) && world.is_true(&world.call(&{ cfg = call(world, "hermes_cli.config_migrations:_cfg", Args::default()).await?; cfg.clone() }, "supports_file_tooling", Args::default()).await?).await? {
candidate = world.call(&cfg, "_strip_default_values", Args::new([world.call(&cfg, "_canonicalize_config", Args::new([candidate.clone()])).await?, world.get(&cfg, "DEFAULT_CONFIG").await?]).with("preserve_keys", world.call(&cfg, "_explicit_config_paths", Args::new([working.clone()])).await?)).await?;
}
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_6 {
let error_7 = error_7.clone();
if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
exc = Val::from(error_7.clone());
done_6 = block(async {
world.call(&results, "clear", Args::default()).await?;
world.call(&results, "update", Args::new([before_results.clone()])).await?;
warning = { let mut shown_8 = String::new();
shown_8.push_str("config migration to v");
shown_8 += &shown(world, &target_ver, ' ', "").await?;
shown_8.push_str(" failed: ");
shown_8 += &shown(world, &exc, ' ', "").await?;
shown_8.push_str(". It and the steps after it run again on the next start (`hermes doctor` shows it)");
Val::from(shown_8) };
world.call(&world.call(&results, "setdefault", Args::new([text("warnings"), list(vec![])])).await?, "append", Args::new([warning.clone()])).await?;
world.call(&world.look_up("hermes_cli.config_migrations:logger").await?, "warning", Args::new([text("%s"), warning.clone()]).with("exc_info", error_7.clone())).await?;
if !world.is_true(&quiet).await? {
world.call(&step_effects, "clear", Args::default()).await?;
call(world, "hermes_cli.config_migrations:_print", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("  ⚠ ");
shown_9 += &shown(world, &warning, ' ', "").await?;
Val::from(shown_9) }])).await?;
world.call(&effects, "extend", Args::new([call(world, "hermes_cli.config_migrations:_bind_step_effects", Args::new([step_effects.clone(), results.clone()])).await?])).await?;
}
if !contains(world, &results, &text("failed_step")).await? {
put_item(world, &results, &text("failed_step"), target_ver.clone()).await?;
put_item(world, &results, &text("failed_warning"), warning.clone()).await?;
}
if world.is_true(&stop_at_failure).await? {
return Ok(Flow::Break);
}
Ok(Flow::Next)
}).await;
}
} else if matches!(done_6, Ok(Flow::Next)) {
done_6 = block(async {
working = candidate.clone();
world.call(&effects, "extend", Args::new([call(world, "hermes_cli.config_migrations:_bind_step_effects", Args::new([step_effects.clone(), results.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
let end_10 = block(async {
world.call(&world.look_up("hermes_cli.config_migrations:_KEPT").await?, "reset", Args::new([kept_token.clone()])).await?;
world.call(&world.look_up("hermes_cli.config_migrations:_EFFECTS").await?, "reset", Args::new([effect_token.clone()])).await?;
Ok(Flow::Next)
}).await?;
match end_10 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
match done_6? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
return Ok(Flow::Return(working.clone()));
}).await;
        let end_11 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.config_migrations:_CONFIG_ONLY")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_11 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_migrations:BoundMigrationEffect.__call__",
        bound_migration_effect_call
    ),
    code!(
        "hermes_cli.config_migrations:unwrap_migration_effect",
        unwrap_migration_effect
    ),
    code!(
        "hermes_cli.config_migrations:_apply_clear_env",
        apply_clear_env
    ),
    code!(
        "hermes_cli.config_migrations:_apply_make_dir",
        apply_make_dir
    ),
    code!(
        "hermes_cli.config_migrations:_apply_strip_soul_protocol",
        apply_strip_soul_protocol
    ),
    code!(
        "hermes_cli.config_migrations:_apply_remove_env_if_equals",
        apply_remove_env_if_equals
    ),
    code!(
        "hermes_cli.config_migrations:apply_migration_effect",
        apply_migration_effect
    ),
    code!(
        "hermes_cli.config_migrations:_local_files_allowed",
        local_files_allowed
    ),
    code!(
        "hermes_cli.config_migrations:support_floor_message",
        support_floor_message
    ),
    code!("hermes_cli.config_migrations:_cfg", cfg),
    code!("hermes_cli.config_migrations:_defer", defer),
    code!("hermes_cli.config_migrations:_keep", keep),
    code!("hermes_cli.config_migrations:_print", print),
    code!(
        "hermes_cli.config_migrations:_effects_need_writable_home",
        effects_need_writable_home
    ),
    code!(
        "hermes_cli.config_migrations:finish_migration_effects",
        finish_migration_effects
    ),
    code!(
        "hermes_cli.config_migrations:commit_migration",
        commit_migration
    ),
    code!("hermes_cli.config_migrations:_dict_at", dict_at),
    code!("hermes_cli.config_migrations:_record", record),
    code!("hermes_cli.config_migrations:_rewrite_key", rewrite_key),
    code!("hermes_cli.config_migrations:<lambda>:303", lambda),
    code!(
        "hermes_cli.config_migrations:_rewrite_stale_default",
        rewrite_stale_default
    ),
    code!(
        "hermes_cli.config_migrations:_rewrite_stale_defaults",
        rewrite_stale_defaults
    ),
    code!("hermes_cli.config_migrations:_lower_is", lower_is),
    code!("hermes_cli.config_migrations:_migrate_to_12", migrate_to_12),
    code!("hermes_cli.config_migrations:_migrate_to_13", migrate_to_13),
    code!("hermes_cli.config_migrations:_migrate_to_14", migrate_to_14),
    code!("hermes_cli.config_migrations:_migrate_to_16", migrate_to_16),
    code!("hermes_cli.config_migrations:_migrate_to_17", migrate_to_17),
    code!(
        "hermes_cli.config_migrations:_installed_user_plugins",
        installed_user_plugins
    ),
    code!("hermes_cli.config_migrations:_migrate_to_21", migrate_to_21),
    code!("hermes_cli.config_migrations:_migrate_to_23", migrate_to_23),
    code!("hermes_cli.config_migrations:_migrate_to_29", migrate_to_29),
    code!("hermes_cli.config_migrations:_migrate_to_33", migrate_to_33),
    code!("hermes_cli.config_migrations:_migrate_to_34", migrate_to_34),
    code!("hermes_cli.config_migrations:_migrate_to_38", migrate_to_38),
    code!("hermes_cli.config_migrations:_migrate_to_39", migrate_to_39),
    code!("hermes_cli.config_migrations:_migrate_to_41", migrate_to_41),
    code!("hermes_cli.config_migrations:_migrate_to_45", migrate_to_45),
    code!("hermes_cli.config_migrations:_migrate_to_46", migrate_to_46),
    code!("hermes_cli.config_migrations:_migrate_to_48", migrate_to_48),
    code!("hermes_cli.config_migrations:_migrate_to_49", migrate_to_49),
    code!("hermes_cli.config_migrations:_migrate_to_50", migrate_to_50),
    code!(
        "hermes_cli.config_migrations:_prompt_caching_child_lines",
        prompt_caching_child_lines
    ),
    code!("hermes_cli.config_migrations:_migrate_to_54", migrate_to_54),
    code!("hermes_cli.config_migrations:_migrate_to_55", migrate_to_55),
    code!("hermes_cli.config_migrations:_migrate_to_56", migrate_to_56),
    code!(
        "hermes_cli.config_migrations:disable_suspicious_mcp_servers",
        disable_suspicious_mcp_servers
    ),
    code!(
        "hermes_cli.config_migrations:_disable_suspicious_mcp_servers",
        disable_suspicious_mcp_servers_2
    ),
    code!("hermes_cli.config_migrations:_migrate_to_58", migrate_to_58),
    code!("hermes_cli.config_migrations:_migrate_to_59", migrate_to_59),
    code!(
        "hermes_cli.config_migrations:pending_lsp_defaults",
        pending_lsp_defaults
    ),
    code!("hermes_cli.config_migrations:<lambda>:1125", lambda_2),
    code!("hermes_cli.config_migrations:<lambda>:1143", lambda_3),
    code!("hermes_cli.config_migrations:<lambda>:1184", lambda_4),
    code!("hermes_cli.config_migrations:<lambda>:1190", lambda_5),
    code!("hermes_cli.config_migrations:<lambda>:1200", lambda_6),
    code!("hermes_cli.config_migrations:<lambda>:1205", lambda_7),
    code!("hermes_cli.config_migrations:<lambda>:1234", lambda_8),
    code!("hermes_cli.config_migrations:<lambda>:1240", lambda_9),
    code!(
        "hermes_cli.config_migrations:migration_due_for_doc",
        migration_due_for_doc
    ),
    code!("hermes_cli.config_migrations:migration_due", migration_due),
    code!(
        "hermes_cli.config_migrations:prepare_readonly_home_for_migration_lock",
        prepare_readonly_home_for_migration_lock
    ),
    code!(
        "hermes_cli.config_migrations:compute_migration_stamp",
        compute_migration_stamp
    ),
    code!(
        "hermes_cli.config_migrations:_execute_migration_pass",
        execute_migration_pass
    ),
    code!(
        "hermes_cli.config_migrations:plan_migrations",
        plan_migrations
    ),
    code!(
        "hermes_cli.config_migrations:_bind_step_effects",
        bind_step_effects
    ),
    code!(
        "hermes_cli.config_migrations:run_migrations",
        run_migrations
    ),
];
