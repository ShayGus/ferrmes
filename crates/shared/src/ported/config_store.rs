//! `hermes_cli.config_store` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_store:_bind_scope_if_available`
fn bind_scope_if_available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut bind_profile_scope = Val::None;
        let mut done_1 = block(async {
            bind_profile_scope = world
                .look_up("agent.runtime_scope:bind_profile_scope")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.name("builtins:ModuleNotFoundError")?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if (!equal(world, &world.get(&exc, "name").await?, &text("agent")).await?)
                        && !(world
                            .is_true(
                                &world
                                    .call(
                                        &text("agent"),
                                        "startswith",
                                        Args::new([{
                                            let mut shown_3 = String::new();
                                            shown_3 += &shown(
                                                world,
                                                &world.get(&exc, "name").await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            shown_3.push_str(".");
                                            Val::from(shown_3)
                                        }]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        return Err(error_2.clone());
                    }
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.config_store:nullcontext",
                            Args::default(),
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
        world
            .call(
                &bind_profile_scope,
                "__call__",
                Args::new([home.clone()]).with("hydrate_secrets", Val::Bool(false)),
            )
            .await
    })
}

/// `hermes_cli.config_store:invalid_config_key_reason`
fn invalid_config_key_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let config = world.look_up("hermes_cli.config").await?;
        if !(world
            .is_instance(&key, &world.name("builtins:str")?)
            .await?)
            || (!equal(
                world,
                &key,
                &world.call(&key, "strip", Args::default()).await?,
            )
            .await?)
            || !(world
                .is_true(&world.call(&key, "strip", Args::default()).await?)
                .await?)
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("Invalid config key: ");
                shown_1 += &shown(world, &key, 'r', "").await?;
                shown_1.push_str(" (empty or surrounding whitespace).");
                Val::from(shown_1)
            });
        }
        if contains(
            world,
            &world
                .call(&config, "_split_key_path", Args::new([key.clone()]))
                .await?,
            &text(""),
        )
        .await?
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("Invalid config key: ");
                shown_2 += &shown(world, &key, 'r', "").await?;
                shown_2.push_str(
                    " — contains an empty path segment (leading, trailing, or doubled '.').",
                );
                Val::from(shown_2)
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_store:_validate_patch_keys`
fn validate_patch_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sets = locals.take("sets");
        let unsets = locals.take("unsets");
        let config = world.look_up("hermes_cli.config").await?;
        let configvalueerror = world
            .look_up("hermes_cli.config_backend:ConfigValueError")
            .await?;
        let mut reason = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.extend(world.items(&sets).await?);
                all_3.extend(world.items(&unsets).await?);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if world
                .is_true(&{
                    reason = call(
                        world,
                        "hermes_cli.config_store:invalid_config_key_reason",
                        Args::new([key.clone()]),
                    )
                    .await?;
                    reason.clone()
                })
                .await?
            {
                return Err(raised(
                    world,
                    &world
                        .call(&configvalueerror, "__call__", Args::new([reason.clone()]))
                        .await?,
                )
                .await);
            }
        }
        let set_paths = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &sets).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let k = thing_6;
                all_4.push(Val::tuple([
                    k.clone(),
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([world
                            .call(&config, "_split_key_path", Args::new([k.clone()]))
                            .await?]),
                    )
                    .await?,
                ]));
            }
            all_4
        });
        let mut s_key = Val::None;
        let mut s_segs = Val::None;
        let mut n = Val::None;
        let mut each_7 = Each::of(world, &unsets).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let u_key = thing_8;
            let u_segs = call(
                world,
                "builtins:tuple",
                Args::new([world
                    .call(&config, "_split_key_path", Args::new([u_key.clone()]))
                    .await?]),
            )
            .await?;
            let mut each_9 = Each::of(world, &set_paths).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                s_key = part_11;
                s_segs = part_12;
                n = call(
                    world,
                    "builtins:min",
                    Args::new([
                        call(world, "builtins:len", Args::new([s_segs.clone()])).await?,
                        call(world, "builtins:len", Args::new([u_segs.clone()])).await?,
                    ]),
                )
                .await?;
                if equal(
                    world,
                    &item(
                        world,
                        &s_segs,
                        &slice(world, Val::None, n.clone(), Val::None).await?,
                    )
                    .await?,
                    &item(
                        world,
                        &u_segs,
                        &slice(world, Val::None, n.clone(), Val::None).await?,
                    )
                    .await?,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &world
                            .call(
                                &configvalueerror,
                                "__call__",
                                Args::new([{
                                    let mut shown_13 = String::new();
                                    shown_13.push_str("Cannot both set ");
                                    shown_13 += &shown(world, &s_key, 'r', "").await?;
                                    shown_13.push_str(" and unset overlapping key ");
                                    shown_13 += &shown(world, &u_key, 'r', "").await?;
                                    shown_13.push_str(" in one patch");
                                    Val::from(shown_13)
                                }]),
                            )
                            .await?,
                    )
                    .await);
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_store:managed_key_refusal`
fn managed_key_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let action = locals.take("action");
        let config = world.look_up("hermes_cli.config").await?;
        let managed_scope = world.look_up("hermes_cli.managed_scope").await?;
        if !(world
            .is_true(
                &world
                    .call(&managed_scope, "is_key_managed", Args::new([key.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Cannot ");
            shown_1 += &shown(world, &action, ' ', "").await?;
            shown_1.push_str(" '");
            shown_1 += &shown(world, &key, ' ', "").await?;
            shown_1.push_str("': it is managed by your administrator (");
            shown_1 += &shown(
                world,
                &world
                    .call(&config, "_managed_source", Args::new([text("config.yaml")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") and cannot be changed. Contact your administrator to modify it.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.config_store:check_key_write_locks`
fn check_key_write_locks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let sets = locals.take("sets");
        let unsets = locals.take("unsets");
        let configlockederror = world
            .look_up("hermes_cli.config_backend:ConfigLockedError")
            .await?;
        let get_config_backend = world
            .look_up("hermes_cli.config_backend:get_config_backend")
            .await?;
        let backend = world
            .call(&get_config_backend, "__call__", Args::default())
            .await?;
        let mut key = Val::None;
        let mut msg = Val::None;
        let mut level = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("set"), sets.clone()]),
                Val::tuple([text("unset"), unsets.clone()]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let action = part_3;
            let keys = part_4;
            let mut each_5 = Each::of(world, &keys).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                key = thing_6;
                if world
                    .is_true(&{
                        msg = call(
                            world,
                            "hermes_cli.config_store:managed_key_refusal",
                            Args::new([key.clone(), action.clone()]),
                        )
                        .await?;
                        msg.clone()
                    })
                    .await?
                {
                    return Err(raised(
                        world,
                        &world
                            .call(
                                &configlockederror,
                                "__call__",
                                Args::new([key.clone(), text("managed"), msg.clone()]),
                            )
                            .await?,
                    )
                    .await);
                }
                level = world
                    .call(&backend, "locked", Args::new([home.clone(), key.clone()]))
                    .await?;
                if world.is_true(&level).await? {
                    return Err(raised(world, &world.call(&configlockederror, "__call__", Args::new([key.clone(), level.clone(), { let mut shown_7 = String::new();
shown_7.push_str("Cannot ");
shown_7 += &shown(world, &action, ' ', "").await?;
shown_7.push_str(" '");
shown_7 += &shown(world, &key, ' ', "").await?;
shown_7.push_str("': it is locked by the ");
shown_7 += &shown(world, &level, ' ', "").await?;
shown_7.push_str(" level of Remote Config and cannot be changed from this agent.");
Val::from(shown_7) }])).await?).await);
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_store:ConfigStore._read_unbuffered_inner`
fn config_store_read_unbuffered_inner(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = world.look_up("hermes_cli.config").await?;
        let snapshot = world
            .call(&config, "_worker_config_snapshot", Args::default())
            .await?;
        if !snapshot.is_none() {
            return call(world, "copy:deepcopy", Args::new([snapshot.clone()])).await;
        }
        world
            .call(&config, "read_user_config_raw", Args::default())
            .await
    })
}

/// `hermes_cli.config_store:ConfigStore.set_key`
fn config_store_set_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let value = locals.take("value");
        world
            .call(
                &this,
                "patch_keys",
                Args::default().with("set_keys", {
                    let new_1 = NewDict::default();
                    new_1.put(key.clone(), value.clone());
                    new_1.done()
                }),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_store:ConfigStore.unset_key`
fn config_store_unset_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        world
            .call(
                &this,
                "patch_keys",
                Args::default().with("unset_keys", Val::tuple([key.clone()])),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_store:ConfigStore.patch_keys`
fn config_store_patch_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let set_keys = locals.take("set_keys");
        let unset_keys = locals.take("unset_keys");
        let expected_version = locals.take("expected_version");
        let sets = if world.is_true(&set_keys).await? {
            call(world, "builtins:dict", Args::new([set_keys.clone()])).await?
        } else {
            NewDict::default().done()
        };
        let unsets = call(world, "builtins:tuple", Args::new([unset_keys.clone()])).await?;
        if !world.is_true(&sets).await? && !world.is_true(&unsets).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.config_store:_validate_patch_keys",
            Args::new([sets.clone(), unsets.clone()]),
        )
        .await?;
        let config = world.look_up("hermes_cli.config").await?;
        let config_mutation_lock = world
            .look_up("hermes_cli.config_backend:CONFIG_MUTATION_LOCK")
            .await?;
        let changes = world.look_up("hermes_cli.config_backend:Changes").await?;
        let configversionconflicterror = world
            .look_up("hermes_cli.config_backend:ConfigVersionConflictError")
            .await?;
        let configwriteerror = world
            .look_up("hermes_cli.config_backend:ConfigWriteError")
            .await?;
        let keeping_read_base = world
            .look_up("hermes_cli.config_backend:keeping_read_base")
            .await?;
        let refuse_ignored_write = world
            .look_up("hermes_cli.config_backend:refuse_ignored_write")
            .await?;
        let supports_file_tooling = world
            .look_up("hermes_cli.config_backend:supports_file_tooling")
            .await?;
        let write_changes = world
            .look_up("hermes_cli.config_backend:write_changes")
            .await?;
        let rootconfigunavailable = world
            .look_up("hermes_cli.config_effective:RootConfigUnavailable")
            .await?;
        let require_readable_strict_config = Shared::of(
            world
                .look_up("hermes_cli.config_strict_read:require_readable_strict_config")
                .await?,
        );
        let record_config_saved = world
            .look_up("hermes_cli.observability.shared_metrics_disabled:record_config_saved")
            .await?;
        let snapshot_before_write = world
            .look_up("hermes_cli.observability.shared_metrics_disabled:snapshot_before_write")
            .await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        if world.is_true(&world.get(&this, "_is_root").await?).await? {
            let root = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
            if (!world
                .call(&config, "_worker_config_snapshot", Args::default())
                .await?
                .is_none())
                && (!equal(
                    world,
                    &world
                        .call(&hermes_home_key, "__call__", Args::default())
                        .await?,
                    &world
                        .call(&hermes_home_key, "__call__", Args::new([root.clone()]))
                        .await?,
                )
                .await?)
            {
                return Err(raised(world, &world.call(&rootconfigunavailable, "__call__", Args::new([text("a managed worker serving a named profile cannot write the root config")])).await?).await);
            }
        } else if (!world.get(&this, "_explicit_path").await?.is_none())
            && (!world
                .call(&config, "_worker_config_snapshot", Args::default())
                .await?
                .is_none())
        {
            call(
                world,
                "hermes_cli.config_store:_refuse_worker_cross_profile",
                Args::new([world.get(&this, "home").await?]),
            )
            .await?;
        }
        world
            .call(&refuse_ignored_write, "__call__", Args::default())
            .await?;
        let target_path = Shared::of(world.get(&this, "config_path").await?);
        let target_home = world.get(&this, "home").await?;
        let same_home = Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &hermes_home_key,
                        "__call__",
                        Args::new([target_home.clone()]),
                    )
                    .await?,
                &world
                    .call(&hermes_home_key, "__call__", Args::default())
                    .await?,
            )
            .await?,
        );
        let mut before_metrics = Val::None;
        let mut after_metrics = Val::None;
        let scope_1 = config_mutation_lock.clone();
        enter(world, &scope_1).await?;
        let done_2 = block(async {
call(world, "hermes_cli.config_store:check_key_write_locks", Args::new([target_home.clone(), world.call(&sets, "keys", Args::default()).await?, unsets.clone()])).await?;
let file_tooling = world.call(&supports_file_tooling, "__call__", Args::default()).await?;
if (!is_same(&expected_version, &world.look_up("hermes_cli.config_store:_UNSET").await?)) && !world.is_true(&file_tooling).await? {
return Err(raised(world, &world.call(&configwriteerror, "__call__", Args::new([text("expected_version CAS is only supported on local file-backed config stores.")]).with("code", text("config_cas_unsupported"))).await?).await);
}
let scope_3 = world.get(&config, "_CONFIG_LOCK").await?;
enter(world, &scope_3).await?;
let done_4 = block(async {
if world.is_true(&file_tooling).await? && !world.is_true(&sets).await? && !(world.is_true(&world.call(&target_path.get(), "exists", Args::default()).await?).await?) {
if (!is_same(&expected_version, &world.look_up("hermes_cli.config_store:_UNSET").await?)) && (!equal(world, &world.call(&this, "cas_version", Args::default()).await?, &expected_version).await?) {
return Err(raised(world, &world.call(&configversionconflicterror, "__call__", Args::default()).await?).await);
}
return Ok(Flow::Return(Val::None));
}
let file_lock = if world.is_true(&file_tooling).await? { world.call(&config, "_path_write_lock", Args::new([target_path.get(), text("config")])).await? } else { call(world, "hermes_cli.config_store:nullcontext", Args::default()).await? };
let scope_5 = file_lock.clone();
enter(world, &scope_5).await?;
let done_6 = block(async {
if (!is_same(&expected_version, &world.look_up("hermes_cli.config_store:_UNSET").await?)) && (!equal(world, &world.call(&this, "cas_version", Args::default()).await?, &expected_version).await?) {
return Err(raised(world, &world.call(&configversionconflicterror, "__call__", Args::default()).await?).await);
}
if world.is_true(&file_tooling).await? {
world.call(&keeping_read_base, "__call__", Args::new([world.closure("hermes_cli.config_store:ConfigStore.patch_keys.<locals>.<lambda>", &[], config_store_patch_keys_lambda, vec![], &[("require_readable_strict_config", &require_readable_strict_config), ("target_path", &target_path)])])).await?;
}
if world.is_true(&same_home).await? {
before_metrics = world.call(&snapshot_before_write, "__call__", Args::new([target_path.get()])).await?;
}
let done_7 = block(async {
world.call(&write_changes, "__call__", Args::new([target_path.get(), world.call(&changes, "__call__", Args::default().with("set", sets.clone()).with("unset", unsets.clone())).await?])).await?;
if world.is_true(&file_tooling).await? {
world.call(&config, "_secure_file", Args::new([target_path.get()])).await?;
}
Ok(Flow::Next)
}).await;
let end_8 = block(async {
call(world, "hermes_cli.config_store:_evict_caches", Args::new([call(world, "builtins:str", Args::new([target_path.get()])).await?]).with("keep_lkg", Val::Bool(true))).await?;
Ok(Flow::Next)
}).await?;
match end_8 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_7? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if !before_metrics.is_none() {
after_metrics = world.call(&snapshot_before_write, "__call__", Args::new([target_path.get()])).await?;
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_5, done_6).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !before_metrics.is_none() && !after_metrics.is_none() {
            world
                .call(
                    &record_config_saved,
                    "__call__",
                    Args::new([before_metrics.clone(), after_metrics.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_store:ConfigStore.patch_keys.<locals>.<lambda>`
fn config_store_patch_keys_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let require_readable_strict_config = locals.shared("require_readable_strict_config");
        let target_path = locals.shared("target_path");
        Ok(world
            .call(
                &require_readable_strict_config.get(),
                "__call__",
                Args::new([target_path.get()]),
            )
            .await?)
    })
}

/// `hermes_cli.config_store:ConfigStore._run_root`
fn config_store_run_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let config = world.look_up("hermes_cli.config").await?;
        let rootconfigunavailable = world
            .look_up("hermes_cli.config_effective:RootConfigUnavailable")
            .await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let root = world
            .call(&get_default_hermes_root, "__call__", Args::default())
            .await?;
        if !world
            .call(&config, "_worker_config_snapshot", Args::default())
            .await?
            .is_none()
        {
            if !equal(
                world,
                &world
                    .call(&hermes_home_key, "__call__", Args::default())
                    .await?,
                &world
                    .call(&hermes_home_key, "__call__", Args::new([root.clone()]))
                    .await?,
            )
            .await?
            {
                return Err(raised(world, &world.call(&rootconfigunavailable, "__call__", Args::new([text("a managed worker serving a named profile cannot read the root config")])).await?).await);
            }
            return world.call(&fn_, "__call__", Args::default()).await;
        }
        let scope_1 = call(
            world,
            "hermes_cli.config_store:_bind_scope_if_available",
            Args::new([root.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world.call(&fn_, "__call__", Args::default()).await?,
            ));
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

/// `hermes_cli.config_store:ConfigStore._run_explicit`
fn config_store_run_explicit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let layer = locals.take("layer");
        let on_error = locals.take("on_error");
        let handler = locals.take("handler");
        let readonly = locals.take("readonly");
        let backup = locals.take("backup");
        let config = world.look_up("hermes_cli.config").await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        if !(!world.get(&this, "_explicit_path").await?.is_none()) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        if (is_same(
            &layer,
            &world
                .get(
                    &world.look_up("hermes_cli.config_store:ConfigLayer").await?,
                    "RAW",
                )
                .await?,
        )) && (is_same(
            &on_error,
            &world
                .get(
                    &world.look_up("hermes_cli.config_store:OnReadError").await?,
                    "RAISE",
                )
                .await?,
        )) {
            return world
                .call(
                    &handler,
                    "__call__",
                    Args::new([this.clone()])
                        .with("readonly", readonly.clone())
                        .with("backup", backup.clone())
                        .with("allow_backup", Val::Bool(false)),
                )
                .await;
        }
        if !world
            .call(&config, "_worker_config_snapshot", Args::default())
            .await?
            .is_none()
        {
            call(
                world,
                "hermes_cli.config_store:_refuse_worker_cross_profile",
                Args::new([world.get(&this, "home").await?]),
            )
            .await?;
            return world
                .call(
                    &handler,
                    "__call__",
                    Args::new([world
                        .look_up("hermes_cli.config_store:_ACTIVE_STORE")
                        .await?])
                    .with("readonly", readonly.clone())
                    .with("backup", backup.clone())
                    .with("allow_backup", backup.clone()),
                )
                .await;
        }
        let same_as_active = Val::Bool(
            (equal(
                world,
                &world
                    .call(
                        &hermes_home_key,
                        "__call__",
                        Args::new([world.get(&this, "home").await?]),
                    )
                    .await?,
                &world
                    .call(&hermes_home_key, "__call__", Args::default())
                    .await?,
            )
            .await?)
                && (equal(
                    world,
                    &world.get(&this, "_explicit_path.name").await?,
                    &world
                        .get(
                            &world
                                .call(&config, "get_config_path", Args::default())
                                .await?,
                            "name",
                        )
                        .await?,
                )
                .await?),
        );
        let allow_backup = {
            let first_1 = backup.clone();
            if world.is_true(&first_1).await? {
                same_as_active.clone()
            } else {
                first_1
            }
        };
        if (contains(
            world,
            &Val::tuple([
                world
                    .get(
                        &world.look_up("hermes_cli.config_store:ConfigLayer").await?,
                        "EFFECTIVE",
                    )
                    .await?,
                world
                    .get(
                        &world.look_up("hermes_cli.config_store:ConfigLayer").await?,
                        "MERGED",
                    )
                    .await?,
            ]),
            &layer,
        )
        .await?)
            && !world.is_true(&same_as_active).await?
        {
            let scope_2 = call(
                world,
                "hermes_cli.config_store:_bind_scope_if_available",
                Args::new([world.get(&this, "home").await?]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &handler,
                            "__call__",
                            Args::new([this.clone()])
                                .with("readonly", readonly.clone())
                                .with("backup", backup.clone())
                                .with("allow_backup", allow_backup.clone()),
                        )
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &handler,
                "__call__",
                Args::new([this.clone()])
                    .with("readonly", readonly.clone())
                    .with("backup", backup.clone())
                    .with("allow_backup", allow_backup.clone()),
            )
            .await
    })
}

/// `hermes_cli.config_store:ConfigStore._read_merged`
fn config_store_read_merged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fail_closed = locals.take("fail_closed");
        let readonly = locals.take("readonly");
        let backup = locals.take("backup");
        let allow_backup = locals.take("allow_backup");
        let config = world.look_up("hermes_cli.config").await?;
        world
            .call(
                &config,
                "_load_config_impl",
                Args::default()
                    .with("want_deepcopy", Val::Bool(!world.is_true(&readonly).await?))
                    .with("config_path", world.get(&this, "_explicit_path").await?)
                    .with("backup", backup.clone())
                    .with("allow_backup", allow_backup.clone())
                    .with("fail_closed", fail_closed.clone()),
            )
            .await
    })
}

/// `hermes_cli.config_store:ConfigStore._read_effective`
fn config_store_read_effective(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fail_closed = locals.take("fail_closed");
        let backup = locals.take("backup");
        let allow_backup = locals.take("allow_backup");
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        world
            .call(
                &load_user_config_effective,
                "__call__",
                Args::default()
                    .with("config_path", world.get(&this, "_explicit_path").await?)
                    .with("fail_closed", fail_closed.clone())
                    .with("backup", backup.clone())
                    .with("allow_backup", allow_backup.clone()),
            )
            .await
    })
}

/// `hermes_cli.config_store:ConfigStore._read_raw_empty`
fn config_store_read_raw_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let readonly = locals.take("readonly");
        let config = world.look_up("hermes_cli.config").await?;
        world
            .call(
                &config,
                "_read_raw_config_impl",
                Args::default()
                    .with("want_deepcopy", Val::Bool(!world.is_true(&readonly).await?))
                    .with("config_path", world.get(&this, "_explicit_path").await?),
            )
            .await
    })
}

/// `hermes_cli.config_store:ConfigStore._read_raw_recover`
fn config_store_read_raw_recover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let readonly = locals.take("readonly");
        let load_user_config_raw_last_good = world
            .look_up("hermes_cli.config_effective:load_user_config_raw_last_good")
            .await?;
        world
            .call(
                &load_user_config_raw_last_good,
                "__call__",
                Args::default()
                    .with("config_path", world.get(&this, "_explicit_path").await?)
                    .with("want_deepcopy", Val::Bool(!world.is_true(&readonly).await?)),
            )
            .await
    })
}

/// `hermes_cli.config_store:ConfigStore._read_raw_raise`
fn config_store_read_raw_raise(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let readonly = locals.take("readonly");
        let config = world.look_up("hermes_cli.config").await?;
        let require_readable_strict_config = world
            .look_up("hermes_cli.config_strict_read:require_readable_strict_config")
            .await?;
        if world.get(&this, "_explicit_path").await?.is_none() {
            let snapshot = world
                .call(&config, "_worker_config_snapshot", Args::default())
                .await?;
            if !snapshot.is_none() {
                return Ok(if world.is_true(&readonly).await? {
                    snapshot.clone()
                } else {
                    call(world, "copy:deepcopy", Args::new([snapshot.clone()])).await?
                });
            }
            return world
                .call(
                    &require_readable_strict_config,
                    "__call__",
                    Args::new([world
                        .call(&config, "get_config_path", Args::default())
                        .await?]),
                )
                .await;
        }
        world
            .call(
                &require_readable_strict_config,
                "__call__",
                Args::new([world.get(&this, "_explicit_path").await?]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_store:_bind_scope_if_available",
        bind_scope_if_available
    ),
    code!(
        "hermes_cli.config_store:invalid_config_key_reason",
        invalid_config_key_reason
    ),
    code!(
        "hermes_cli.config_store:_validate_patch_keys",
        validate_patch_keys
    ),
    code!(
        "hermes_cli.config_store:managed_key_refusal",
        managed_key_refusal
    ),
    code!(
        "hermes_cli.config_store:check_key_write_locks",
        check_key_write_locks
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._read_unbuffered_inner",
        config_store_read_unbuffered_inner
    ),
    code!(
        "hermes_cli.config_store:ConfigStore.set_key",
        config_store_set_key
    ),
    code!(
        "hermes_cli.config_store:ConfigStore.unset_key",
        config_store_unset_key
    ),
    code!(
        "hermes_cli.config_store:ConfigStore.patch_keys",
        config_store_patch_keys
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._run_root",
        config_store_run_root
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._run_explicit",
        config_store_run_explicit
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._read_merged",
        config_store_read_merged
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._read_effective",
        config_store_read_effective
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._read_raw_empty",
        config_store_read_raw_empty
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._read_raw_recover",
        config_store_read_raw_recover
    ),
    code!(
        "hermes_cli.config_store:ConfigStore._read_raw_raise",
        config_store_read_raw_raise
    ),
];
