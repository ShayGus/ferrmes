//! `hermes_cli.env_loader` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.env_loader:get_secret_source`
fn get_secret_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_var = locals.take("env_var");
        world
            .call(
                &world
                    .look_up("hermes_cli.env_loader:_SECRET_SOURCES")
                    .await?,
                "get",
                Args::new([env_var.clone()]),
            )
            .await
    })
}

/// `hermes_cli.env_loader:secret_source_names`
fn secret_source_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:tuple",
            Args::new([world
                .look_up("hermes_cli.env_loader:_SECRET_SOURCES")
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.env_loader:source_supplied_names`
fn source_supplied_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([op(
                    world,
                    Op::Or,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([world
                            .look_up("hermes_cli.env_loader:_SECRET_SOURCES")
                            .await?]),
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.env_loader:_SOURCE_SUPPLIED_NAMES")
                        .await?,
                )
                .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.env_loader:get_secret_source_values`
fn get_secret_source_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        call(
            world,
            "builtins:dict",
            Args::new([world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCE_VALUES_BY_HOME")
                        .await?,
                    "get",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.env_loader:hermes_home_key",
                            Args::new([hermes_home.clone()]),
                        )
                        .await?,
                        NewDict::default().done(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.env_loader:get_secret_source_record`
fn get_secret_source_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let mut values = Val::None;
        let mut restore = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RECORD_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            values = call(
                world,
                "hermes_cli.env_loader:get_secret_source_values",
                Args::new([hermes_home.clone()]),
            )
            .await?;
            restore = world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RESTORE_BY_HOME")
                        .await?,
                    "get",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.env_loader:hermes_home_key",
                            Args::new([hermes_home.clone()]),
                        )
                        .await?,
                        NewDict::default().done(),
                    ]),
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
        Ok(Val::tuple([
            values.clone(),
            call(
                world,
                "builtins:frozenset",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &world.call(&restore, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let n = part_6;
                        let v = part_7;
                        if !(equal(
                            world,
                            &world.call(&values, "get", Args::new([n.clone()])).await?,
                            &v,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_3.push(n.clone());
                    }
                    all_3
                })]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.env_loader:hydrate_profile_secret_sources`
fn hydrate_profile_secret_sources(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let worker_config_snapshot = world
            .look_up("agent.safe_worker_policy:worker_config_snapshot")
            .await?;
        if !world
            .call(&worker_config_snapshot, "__call__", Args::default())
            .await?
            .is_none()
        {
            return Ok(NewDict::default().done());
        }
        let home = call(
            world,
            "hermes_cli.env_loader:Path",
            Args::new([hermes_home.clone()]),
        )
        .await?;
        let home_key = call(
            world,
            "hermes_cli.env_loader:hermes_home_key",
            Args::new([home.clone()]),
        )
        .await?;
        let loaded = call(
            world,
            "hermes_cli.env_loader:_loaded_snapshot",
            Args::new([home_key.clone()]),
        )
        .await?;
        if !loaded.is_none() {
            return Ok(loaded.clone());
        }
        let mut home_lock = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RECORD_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            home_lock = world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_HYDRATE_HOME_LOCKS")
                        .await?,
                    "setdefault",
                    Args::new([
                        home_key.clone(),
                        call(world, "threading:RLock", Args::default()).await?,
                    ]),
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
        let scope_3 = home_lock.clone();
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let mut result = world.look_up("hermes_cli.env_loader:_STALE").await?;
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([world
                        .look_up("hermes_cli.env_loader:_STALE_RETRIES")
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let _attempt = thing_6;
                result = call(
                    world,
                    "hermes_cli.env_loader:_hydrate_profile_secret_sources",
                    Args::new([home.clone(), home_key.clone()]),
                )
                .await?;
                if !is_same(
                    &result,
                    &world.look_up("hermes_cli.env_loader:_STALE").await?,
                ) {
                    break;
                }
            }
            return Ok(Flow::Return(
                if is_same(
                    &result,
                    &world.look_up("hermes_cli.env_loader:_STALE").await?,
                ) {
                    NewDict::default().done()
                } else {
                    result.clone()
                },
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.env_loader:secret_sources_ready`
fn secret_sources_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let configbackendunavailable = world
            .look_up("hermes_cli.config_backend:ConfigBackendUnavailable")
            .await?;
        let home = call(
            world,
            "hermes_cli.env_loader:Path",
            Args::new([hermes_home.clone()]),
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RECORD_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(
                world,
                &world
                    .look_up("hermes_cli.env_loader:_APPLIED_HOMES")
                    .await?,
                &call(
                    world,
                    "hermes_cli.env_loader:hermes_home_key",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut cfg = Val::None;
        let mut done_3 = block(async {
            cfg = call(
                world,
                "hermes_cli.env_loader:_load_secrets_config",
                Args::new([home.clone()]),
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
                    world.name("builtins:Exception")?,
                    configbackendunavailable.clone(),
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(!world.is_true(&cfg).await?))
    })
}

/// `hermes_cli.env_loader:_record_hydrated_sources`
fn record_hydrated_sources(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let home_key = locals.take("home_key");
        let report = locals.take("report");
        let local_env = locals.take("local_env");
        let env_before = locals.take("env_before");
        let backend = locals.take("backend");
        let generation = locals.take("generation");
        let mut publish_secret_source_values = Val::None;
        if !(world.is_true(&world.get(&report, "sources").await?).await?) {
            publish_secret_source_values = world
                .look_up("agent.redact_secret_sources:publish_secret_source_values")
                .await?;
            world
                .call(
                    &publish_secret_source_values,
                    "__call__",
                    Args::new([home.clone(), NewDict::default().done()]),
                )
                .await?;
            return Ok(NewDict::default().done());
        }
        call(
            world,
            "hermes_cli.env_loader:_refuse_protected_env_from_sources",
            Args::new([report.clone(), backend.clone(), env_before.clone()])
                .with("env", local_env.clone())
                .with("routed_home", home.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.env_loader:_record_supplied_names",
            Args::new([report.clone()]),
        )
        .await?;
        let values = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&report, "provenance").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let applied = part_4;
            let value = world
                .call(&local_env, "get", Args::new([name.clone()]))
                .await?;
            if value.is_none() {
                continue;
            }
            let new_5 = world.get(&applied, "source").await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.env_loader:_SECRET_SOURCES")
                    .await?,
                &name,
                new_5,
            )
            .await?;
            put_item(world, &values, &name, value.clone()).await?;
        }
        let scope_6 = world
            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RECORD_LOCK")
            .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            if !equal(
                world,
                &call(
                    world,
                    "hermes_cli.env_loader:_generation",
                    Args::new([home_key.clone()]),
                )
                .await?,
                &generation,
            )
            .await?
            {
                return Ok(Flow::Return(
                    world.look_up("hermes_cli.env_loader:_STALE").await?,
                ));
            }
            let new_8 = values.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.env_loader:_SECRET_SOURCE_VALUES_BY_HOME")
                    .await?,
                &home_key,
                new_8,
            )
            .await?;
            let new_9 = call(
                world,
                "hermes_cli.env_loader:_applied_over_dotenv",
                Args::new([report.clone(), values.clone()]),
            )
            .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RESTORE_BY_HOME")
                    .await?,
                &home_key,
                new_9,
            )
            .await?;
            if {
                let mut found_10 = true;
                let mut each_12 = Each::of(world, &world.get(&report, "sources").await?).await?;
                'search_11: while let Some(thing_13) = each_12.next(world).await? {
                    let src = thing_13;
                    if !(world.is_true(&world.get(&src, "result.ok").await?).await?) {
                        found_10 = false;
                        break 'search_11;
                    }
                }
                found_10
            } {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.env_loader:_APPLIED_HOMES")
                            .await?,
                        "add",
                        Args::new([home_key.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        publish_secret_source_values = world
            .look_up("agent.redact_secret_sources:publish_secret_source_values")
            .await?;
        world
            .call(
                &publish_secret_source_values,
                "__call__",
                Args::new([home.clone(), values.clone()]),
            )
            .await?;
        call(world, "builtins:dict", Args::new([values.clone()])).await
    })
}

/// `hermes_cli.env_loader:reset_secret_source_cache`
fn reset_secret_source_cache(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        if hermes_home.is_none() {
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCES")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SOURCE_SUPPLIED_NAMES")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            let scope_1 = world
                .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RECORD_LOCK")
                .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let own_3 = world
                    .look_up("hermes_cli.env_loader:_GLOBAL_GENERATION")
                    .await?;
                let index_4 = Val::Int(0);
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_3, &index_4).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_3, &index_4, new).await?;
                world
                    .call(
                        &world
                            .look_up("hermes_cli.env_loader:_APPLIED_HOMES")
                            .await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
                world
                    .call(
                        &world
                            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_VALUES_BY_HOME")
                            .await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
                world
                    .call(
                        &world
                            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RESTORE_BY_HOME")
                            .await?,
                        "clear",
                        Args::default(),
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
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCE_WRITES_BY_HOME")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SKIPPED_SOURCE_VALUES_BY_HOME")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_RELEASED_BRIDGE_CLAIMS_BY_HOME")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            return Ok(Val::None);
        }
        let home_key = call(
            world,
            "hermes_cli.env_loader:hermes_home_key",
            Args::new([hermes_home.clone()]),
        )
        .await?;
        let scope_5 = world
            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RECORD_LOCK")
            .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let new_7 = op(
                world,
                Op::Add,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.env_loader:_HOME_GENERATIONS")
                            .await?,
                        "get",
                        Args::new([home_key.clone(), Val::Int(0)]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.env_loader:_HOME_GENERATIONS")
                    .await?,
                &home_key,
                new_7,
            )
            .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_APPLIED_HOMES")
                        .await?,
                    "discard",
                    Args::new([home_key.clone()]),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCE_VALUES_BY_HOME")
                        .await?,
                    "pop",
                    Args::new([home_key.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RESTORE_BY_HOME")
                        .await?,
                    "pop",
                    Args::new([home_key.clone(), Val::None]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.env_loader:format_secret_source_suffix`
fn format_secret_source_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_var = locals.take("env_var");
        let source = call(
            world,
            "hermes_cli.env_loader:get_secret_source",
            Args::new([env_var.clone()]),
        )
        .await?;
        if !world.is_true(&source).await? {
            return Ok(text(""));
        }
        if equal(world, &source, &text("bitwarden")).await? {
            return Ok(text(" (from Bitwarden)"));
        }
        let mut done_1 = block(async {
            let get_source = world
                .look_up("agent.secret_sources.registry:get_source")
                .await?;
            let registered = world
                .call(&get_source, "__call__", Args::new([source.clone()]))
                .await?;
            if !registered.is_none()
                && world
                    .is_true(&world.get(&registered, "label").await?)
                    .await?
            {
                return Ok(Flow::Return({
                    let mut shown_2 = String::new();
                    shown_2.push_str(" (from ");
                    shown_2 +=
                        &shown(world, &world.get(&registered, "label").await?, ' ', "").await?;
                    shown_2.push_str(")");
                    Val::from(shown_2)
                }));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str(" (from ");
            shown_4 += &shown(world, &source, ' ', "").await?;
            shown_4.push_str(")");
            Val::from(shown_4)
        })
    })
}

/// `hermes_cli.env_loader:_revoke_secret_source_writes`
fn revoke_secret_source_writes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home_path = locals.take("home_path");
        let keep = locals.take("keep");
        let home_key = call(
            world,
            "hermes_cli.env_loader:hermes_home_key",
            Args::new([home_path.clone()]),
        )
        .await?;
        let writes = world
            .call(
                &world
                    .look_up("hermes_cli.env_loader:_SECRET_SOURCE_WRITES_BY_HOME")
                    .await?,
                "get",
                Args::new([home_key.clone()]),
            )
            .await?;
        let claims = world
            .call(
                &world
                    .look_up("hermes_cli.env_loader:_RELEASED_BRIDGE_CLAIMS_BY_HOME")
                    .await?,
                "get",
                Args::new([home_key.clone()]),
            )
            .await?;
        let policy = call(
            world,
            "hermes_cli.env_loader:_launch_policy",
            Args::default(),
        )
        .await?;
        if !policy.is_none() {
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &policy,
                                "_launch_env_source_writes",
                                Args::new([home_key.clone()]),
                            )
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let name = part_3;
                let source = part_4;
                if !(world
                    .is_true(
                        &world
                            .call(&keep, "__call__", Args::new([name.clone(), source.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &policy,
                            "_revoke_launch_env_write",
                            Args::new([home_key.clone(), name.clone()]),
                        )
                        .await?;
                }
            }
        }
        if !world.is_true(&writes).await? && !world.is_true(&claims).await? {
            return Ok(Val::None);
        }
        let mut owned_by_dotenv = Val::None;
        let mut done_5 = block(async {
            owned_by_dotenv = op(
                world,
                Op::Or,
                &call(
                    world,
                    "builtins:set",
                    Args::new([call(
                        world,
                        "hermes_cli.env_loader:load_env_file",
                        Args::new([op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "hermes_cli.env_loader:Path",
                                Args::new([home_path.clone()]),
                            )
                            .await?,
                            &text(".env"),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.env_loader:_MANAGED_DOTENV_KEYS")
                    .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    owned_by_dotenv = call(
                        world,
                        "builtins:set",
                        Args::new([world
                            .look_up("hermes_cli.env_loader:_MANAGED_DOTENV_KEYS")
                            .await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.env_loader:_revoke_value_writes",
            Args::new([
                home_key.clone(),
                {
                    let first_7 = writes.clone();
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        NewDict::default().done()
                    }
                },
                keep.clone(),
                owned_by_dotenv.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.env_loader:_restore_bridge_claims",
            Args::new([
                home_key.clone(),
                {
                    let first_8 = claims.clone();
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        NewDict::default().done()
                    }
                },
                keep.clone(),
                owned_by_dotenv.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.env_loader:_publish_staged_env`
fn publish_staged_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let staged = locals.take("staged");
        let environ_before = locals.take("environ_before");
        let mut each_1 =
            Each::of(world, &world.call(&staged, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let value = part_4;
            if !equal(
                world,
                &world
                    .call(&environ_before, "get", Args::new([name.clone()]))
                    .await?,
                &value,
            )
            .await?
            {
                let new_5 = value.clone();
                put_item(world, &world.look_up("os:environ").await?, &name, new_5).await?;
                call(
                    world,
                    "hermes_cli.env_loader:_release_bridge_claim",
                    Args::new([name.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.env_loader:_apply_external_secret_sources`
fn apply_external_secret_sources(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home_path = locals.take("home_path");
        let home_key = call(
            world,
            "hermes_cli.env_loader:hermes_home_key",
            Args::new([home_path.clone()]),
        )
        .await?;
        if contains(
            world,
            &world
                .look_up("hermes_cli.env_loader:_APPLIED_HOMES")
                .await?,
            &home_key,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mut cfg = Val::None;
        let mut done_1 = block(async {
            cfg = call(
                world,
                "hermes_cli.env_loader:_load_secrets_config",
                Args::new([home_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        if !world.is_true(&cfg).await? {
            call(
                world,
                "hermes_cli.env_loader:_revoke_secret_source_writes",
                Args::new([home_path.clone()]).with(
                    "keep",
                    world.closure(
                        "hermes_cli.env_loader:_apply_external_secret_sources.<locals>.<lambda>",
                        &[],
                        apply_external_secret_sources_lambda,
                        vec![
                            Param {
                                name: "_name",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "_source",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[],
                    ),
                ),
            )
            .await?;
            call(
                world,
                "hermes_cli.env_loader:_publish_live_source_values",
                Args::new([
                    home_key.clone(),
                    home_path.clone(),
                    NewDict::default().done(),
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        let any_enabled = Val::Bool({
            let mut found_3 = false;
            let mut each_5 =
                Each::of(world, &world.call(&cfg, "values", Args::default()).await?).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let v = thing_6;
                if (world.is_instance(&v, &world.name("builtins:dict")?).await?
                    && matches!(
                        world.call(&v, "get", Args::new([text("enabled")])).await?,
                        Val::Bool(true)
                    ))
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        });
        if !world.is_true(&any_enabled).await? {
            call(
                world,
                "hermes_cli.env_loader:_revoke_secret_source_writes",
                Args::new([home_path.clone()]).with(
                    "keep",
                    world.closure(
                        "hermes_cli.env_loader:_apply_external_secret_sources.<locals>.<lambda>",
                        &[],
                        apply_external_secret_sources_lambda_2,
                        vec![
                            Param {
                                name: "_name",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "_source",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[],
                    ),
                ),
            )
            .await?;
            call(
                world,
                "hermes_cli.env_loader:_publish_live_source_values",
                Args::new([
                    home_key.clone(),
                    home_path.clone(),
                    NewDict::default().done(),
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        let mut apply_all = Val::None;
        let mut enabled_source_names = Val::None;
        let mut done_7 = block(async {
            apply_all = world
                .look_up("agent.secret_sources.registry:apply_all")
                .await?;
            enabled_source_names = world
                .look_up("agent.secret_sources.registry:enabled_source_names")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:ImportError")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let active = Shared::of(Val::None);
        let mut done_9 = block(async {
            active.set(
                world
                    .call(
                        &enabled_source_names,
                        "__call__",
                        Args::new([cfg.clone(), home_path.clone()]),
                    )
                    .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_9 = block(async {
                    active.set(Val::None);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !active.get().is_none() {
            call(
                world,
                "hermes_cli.env_loader:_revoke_secret_source_writes",
                Args::new([home_path.clone()]).with(
                    "keep",
                    world.closure(
                        "hermes_cli.env_loader:_apply_external_secret_sources.<locals>.<lambda>",
                        &[],
                        apply_external_secret_sources_lambda_3,
                        vec![
                            Param {
                                name: "_name",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "source",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[("active", &active)],
                    ),
                ),
            )
            .await?;
        }
        let environ_before = call(
            world,
            "builtins:dict",
            Args::new([world.look_up("os:environ").await?]),
        )
        .await?;
        let policy = call(
            world,
            "hermes_cli.env_loader:_launch_policy",
            Args::default(),
        )
        .await?;
        let launch_env_captured = {
            let first_11 = Val::Bool(!policy.is_none());
            if world.is_true(&first_11).await? {
                world
                    .call(&policy, "_launch_env_captured", Args::default())
                    .await?
            } else {
                first_11
            }
        };
        let get_config_backend = world
            .look_up("hermes_cli.config_backend:get_config_backend")
            .await?;
        let backend_before = world
            .call(&get_config_backend, "__call__", Args::default())
            .await?;
        let staged = call(world, "builtins:dict", Args::new([environ_before.clone()])).await?;
        let mut report = Val::None;
        let mut done_12 = block(async {
            report = world
                .call(
                    &apply_all,
                    "__call__",
                    Args::new([cfg.clone(), home_path.clone()]).with("environ", staged.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_12 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                done_12 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_12? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world.is_true(&world.get(&report, "sources").await?).await?) {
            call(
                world,
                "hermes_cli.env_loader:_publish_live_source_values",
                Args::new([
                    home_key.clone(),
                    home_path.clone(),
                    NewDict::default().done(),
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.env_loader:_refuse_protected_env_from_sources",
            Args::new([
                report.clone(),
                backend_before.clone(),
                environ_before.clone(),
            ])
            .with("env", staged.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.env_loader:_publish_staged_env",
            Args::new([staged.clone(), environ_before.clone()]),
        )
        .await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.env_loader:_APPLIED_HOMES")
                    .await?,
                "add",
                Args::new([home_key.clone()]),
            )
            .await?;
        let mut name = Val::None;
        if world
            .is_true(&world.get(&report, "applied_any").await?)
            .await?
        {
            call(
                world,
                "hermes_cli.env_loader:_sanitize_loaded_credentials",
                Args::default(),
            )
            .await?;
            let mut each_14 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&report, "provenance").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let [part_16, part_17] = unpack(world, &thing_15).await?;
                name = part_16;
                let applied = part_17;
                let new_18 = world.get(&applied, "source").await?;
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCES")
                        .await?,
                    &name,
                    new_18,
                )
                .await?;
            }
        }
        let values = NewDict::default().done();
        let supplied = call(
            world,
            "hermes_cli.env_loader:_record_supplied_names",
            Args::new([report.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.env_loader:_record_released_bridge_claims",
            Args::new([
                home_key.clone(),
                report.clone(),
                supplied.clone(),
                environ_before.clone(),
            ]),
        )
        .await?;
        let mut each_19 = Each::of(world, &supplied).await?;
        while let Some(thing_20) = each_19.next(world).await? {
            name = thing_20;
            if contains(world, &world.look_up("os:environ").await?, &name).await? {
                put_item(
                    world,
                    &values,
                    &name,
                    item(world, &world.look_up("os:environ").await?, &name).await?,
                )
                .await?;
                call(
                    world,
                    "hermes_cli.env_loader:_release_bridge_claim",
                    Args::new([name.clone()]),
                )
                .await?;
            }
        }
        call(
            world,
            "hermes_cli.env_loader:_record_secret_source_writes",
            Args::new([
                home_key.clone(),
                report.clone(),
                supplied.clone(),
                environ_before.clone(),
                staged.clone(),
                launch_env_captured.clone(),
            ]),
        )
        .await?;
        let scope_21 = world
            .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RECORD_LOCK")
            .await?;
        enter(world, &scope_21).await?;
        let done_22 = block(async {
            if world.is_true(&values).await? {
                let new_23 = values.clone();
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.env_loader:_SECRET_SOURCE_VALUES_BY_HOME")
                        .await?,
                    &home_key,
                    new_23,
                )
                .await?;
            }
            let new_24 = call(
                world,
                "hermes_cli.env_loader:_applied_over_dotenv",
                Args::new([report.clone(), values.clone()]),
            )
            .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.env_loader:_SECRET_SOURCE_RESTORE_BY_HOME")
                    .await?,
                &home_key,
                new_24,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_21, done_22).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.env_loader:_publish_live_source_values",
            Args::new([
                home_key.clone(),
                home_path.clone(),
                values.clone(),
                world.get(&report, "sources").await?,
            ]),
        )
        .await?;
        let mut hint = Val::None;
        let mut warn = Val::None;
        let mut each_25 = Each::of(world, &world.get(&report, "sources").await?).await?;
        while let Some(thing_26) = each_25.next(world).await? {
            let src = thing_26;
            if world.is_true(&world.get(&src, "applied").await?).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_27 = String::new();
                        shown_27.push_str("  ");
                        shown_27 +=
                            &shown(world, &world.get(&src, "label").await?, ' ', "").await?;
                        shown_27.push_str(": applied ");
                        shown_27 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world.get(&src, "applied").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_27.push_str(" secret");
                        shown_27 += &shown(
                            world,
                            &if !equal(
                                world,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([world.get(&src, "applied").await?]),
                                )
                                .await?,
                                &Val::Int(1),
                            )
                            .await?
                            {
                                text("s")
                            } else {
                                text("")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_27)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
            }
            if world
                .is_true(&world.get(&src, "result.error").await?)
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_28 = String::new();
                        shown_28.push_str("  ");
                        shown_28 +=
                            &shown(world, &world.get(&src, "label").await?, ' ', "").await?;
                        shown_28.push_str(": ");
                        shown_28 +=
                            &shown(world, &world.get(&src, "result.error").await?, ' ', "").await?;
                        Val::from(shown_28)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
                hint = call(
                    world,
                    "hermes_cli.env_loader:_remediation_hint",
                    Args::new([
                        world.get(&src, "name").await?,
                        world.get(&src, "result.error_kind").await?,
                        cfg.clone(),
                    ])
                    .with("scope", home_key.clone()),
                )
                .await?;
                if world.is_true(&hint).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_29 = String::new();
                            shown_29.push_str("  ");
                            shown_29 +=
                                &shown(world, &world.get(&src, "label").await?, ' ', "").await?;
                            shown_29.push_str(": → ");
                            shown_29 += &shown(world, &hint, ' ', "").await?;
                            Val::from(shown_29)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                }
            }
            let mut each_30 = Each::of(world, &world.get(&src, "result.warnings").await?).await?;
            while let Some(thing_31) = each_30.next(world).await? {
                warn = thing_31;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_32 = String::new();
                        shown_32.push_str("  ");
                        shown_32 +=
                            &shown(world, &world.get(&src, "label").await?, ' ', "").await?;
                        shown_32.push_str(": ");
                        shown_32 += &shown(world, &warn, ' ', "").await?;
                        Val::from(shown_32)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
            }
        }
        let mut each_33 = Each::of(world, &world.get(&report, "conflicts").await?).await?;
        while let Some(thing_34) = each_33.next(world).await? {
            let conflict = thing_34;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_35 = String::new();
                    shown_35.push_str("  Secret sources: ");
                    shown_35 += &shown(world, &conflict, ' ', "").await?;
                    Val::from(shown_35)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.env_loader:_apply_external_secret_sources.<locals>.<lambda>`
fn apply_external_secret_sources_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `hermes_cli.env_loader:_apply_external_secret_sources.<locals>.<lambda>`
fn apply_external_secret_sources_lambda_2(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `hermes_cli.env_loader:_apply_external_secret_sources.<locals>.<lambda>`
fn apply_external_secret_sources_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let active = locals.shared("active");
        Ok(Val::Bool(contains(world, &active.get(), &source).await?))
    })
}

/// `hermes_cli.env_loader:_published_value`
fn published_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let staged = locals.take("staged");
        let value = world
            .call(&staged, "get", Args::new([name.clone()]))
            .await?;
        Ok(if value.is_none() {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.env_loader:cleaned_credential",
                Args::new([name.clone(), value.clone()]),
            )
            .await?
        })
    })
}

/// `hermes_cli.env_loader:_recorded_environ_writes`
fn recorded_environ_writes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.env_loader:_SECRET_SOURCE_WRITES_BY_HOME")
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let home = part_4;
                let writes = part_5;
                let mut each_6 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:list",
                        Args::new([world.call(&writes, "items", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                    let name = part_8;
                    let rec = part_9;
                    all_1.push(Val::tuple({
                        let mut all_10 = Vec::new();
                        all_10.push(home.clone());
                        all_10.push(name.clone());
                        all_10.extend(world.items(&rec).await?);
                        all_10
                    }));
                }
            }
            all_1
        }))
    })
}

/// `hermes_cli.env_loader:_remediation_hint`
fn remediation_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_name = locals.take("source_name");
        let error_kind = locals.take("error_kind");
        let secrets_cfg = locals.take("secrets_cfg");
        let scope = locals.take("scope");
        let mut done_1 = block(async {
            let get_source = world
                .look_up("agent.secret_sources.registry:get_source")
                .await?;
            let source = world
                .call(
                    &get_source,
                    "__call__",
                    Args::new([source_name.clone()]).with("scope", scope.clone()),
                )
                .await?;
            if source.is_none() {
                return Ok(Flow::Return(text("")));
            }
            let mut src_cfg = world
                .call(&secrets_cfg, "get", Args::new([source_name.clone()]))
                .await?;
            src_cfg = if world
                .is_instance(&src_cfg, &world.name("builtins:dict")?)
                .await?
            {
                src_cfg.clone()
            } else {
                NewDict::default().done()
            };
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(
                                        &source,
                                        "remediation",
                                        Args::new([error_kind.clone(), src_cfg.clone()]),
                                    )
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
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
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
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

/// `hermes_cli.env_loader:_load_secrets_config`
fn load_secrets_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home_path = locals.take("home_path");
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let read_config_doc_readonly = world
            .look_up("hermes_cli.config_backend:read_config_doc_readonly")
            .await?;
        let config_path = op(world, Op::Div, &home_path, &text("config.yaml")).await?;
        if !(world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([config_path.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let mut data = Val::None;
        if equal(
            world,
            &home_path,
            &call(
                world,
                "hermes_cli.env_loader:_process_hermes_home",
                Args::default(),
            )
            .await?,
        )
        .await?
        {
            let mut done_1 = block(async {
                let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
                let read_raw_config = world.look_up("hermes_cli.config:read_raw_config").await?;
                if equal(
                    world,
                    &world
                        .call(&get_config_path, "__call__", Args::default())
                        .await?,
                    &config_path,
                )
                .await?
                {
                    data = {
                        let first_2 = world
                            .call(&read_raw_config, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    };
                    return Ok(Flow::Return({
                        let first_3 = world
                            .call(&data, "get", Args::new([text("secrets")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            NewDict::default().done()
                        }
                    }));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_1 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_5 = block(async {
            data = {
                let first_6 = world
                    .call(
                        &read_config_doc_readonly,
                        "__call__",
                        Args::new([config_path.clone()]),
                    )
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_5 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_8 = world
                .call(&data, "get", Args::new([text("secrets")]))
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                NewDict::default().done()
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.env_loader:get_secret_source", get_secret_source),
    code!(
        "hermes_cli.env_loader:secret_source_names",
        secret_source_names
    ),
    code!(
        "hermes_cli.env_loader:source_supplied_names",
        source_supplied_names
    ),
    code!(
        "hermes_cli.env_loader:get_secret_source_values",
        get_secret_source_values
    ),
    code!(
        "hermes_cli.env_loader:get_secret_source_record",
        get_secret_source_record
    ),
    code!(
        "hermes_cli.env_loader:hydrate_profile_secret_sources",
        hydrate_profile_secret_sources
    ),
    code!(
        "hermes_cli.env_loader:secret_sources_ready",
        secret_sources_ready
    ),
    code!(
        "hermes_cli.env_loader:_record_hydrated_sources",
        record_hydrated_sources
    ),
    code!(
        "hermes_cli.env_loader:reset_secret_source_cache",
        reset_secret_source_cache
    ),
    code!(
        "hermes_cli.env_loader:format_secret_source_suffix",
        format_secret_source_suffix
    ),
    code!(
        "hermes_cli.env_loader:_revoke_secret_source_writes",
        revoke_secret_source_writes
    ),
    code!(
        "hermes_cli.env_loader:_publish_staged_env",
        publish_staged_env
    ),
    code!(
        "hermes_cli.env_loader:_apply_external_secret_sources",
        apply_external_secret_sources
    ),
    code!("hermes_cli.env_loader:_published_value", published_value),
    code!(
        "hermes_cli.env_loader:_recorded_environ_writes",
        recorded_environ_writes
    ),
    code!("hermes_cli.env_loader:_remediation_hint", remediation_hint),
    code!(
        "hermes_cli.env_loader:_load_secrets_config",
        load_secrets_config
    ),
];
