//! `hermes_cli.gateway_migrate_guards` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_migrate_guards:_pid_uid`
fn pid_uid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &call(
                            world,
                            "os:stat",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("/proc/");
                                shown_3 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        "st_uid",
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let is_macos = world.look_up("hermes_cli.gateway:is_macos").await?;
        if !(world
            .is_true(&world.call(&is_macos, "__call__", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let scope_4 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:OSError")?,
                world.name("builtins:ValueError")?,
                world.look_up("subprocess:SubprocessError").await?,
            ]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            let result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("ps"),
                    text("-o"),
                    text("uid="),
                    text("-p"),
                    call(world, "builtins:str", Args::new([pid.clone()])).await?,
                ])])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("check", Val::Bool(false))
                .with("timeout", Val::Int(2)),
            )
            .await?;
            if (equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world.get(&result, "stdout").await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(
                                &world.get(&result, "stdout").await?,
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate_guards:pid_is_other_users`
fn pid_is_other_users(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let my_uid = if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("os").await?, text("geteuid")]),
                )
                .await?,
            )
            .await?
        {
            call(world, "os:geteuid", Args::default()).await?
        } else {
            Val::Int(0)
        };
        let owner = if world.is_true(&my_uid).await? {
            call(
                world,
                "hermes_cli.gateway_migrate_guards:_pid_uid",
                Args::new([pid.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        Ok(Val::Bool(
            !owner.is_none() && (!equal(world, &owner, &my_uid).await?),
        ))
    })
}

/// `hermes_cli.gateway_migrate_guards:_system_unit_uid`
fn system_unit_uid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let account_ids = world
            .look_up("hermes_cli.gateway_systemd_unit_text:account_ids")
            .await?;
        let installed_unit_account = world
            .look_up("hermes_cli.gateway_systemd_unit_text:installed_unit_account")
            .await?;
        let account = world
            .call(
                &installed_unit_account,
                "__call__",
                Args::new([unit_path.clone()]),
            )
            .await?;
        let ids = if !account.is_none() {
            world
                .call(&account_ids, "__call__", Args::new([account.clone()]))
                .await?
        } else {
            Val::None
        };
        Ok(if ids.is_none() {
            Val::None
        } else {
            item(world, &ids, &Val::Int(1)).await?
        })
    })
}

/// `hermes_cli.gateway_migrate_guards:gateway_identity`
fn gateway_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let pid = locals.take("pid");
        let services = locals.take("services");
        let hermes_home_pinned_by_unit = world
            .look_up("hermes_cli.gateway:_hermes_home_pinned_by_unit")
            .await?;
        let get_systemd_unit_path = world
            .look_up("hermes_cli.gateway:get_systemd_unit_path")
            .await?;
        let home_env = world
            .look_up("hermes_cli.gateway_migrate:_home_env")
            .await?;
        let mut uid = if !pid.is_none() {
            call(
                world,
                "hermes_cli.gateway_migrate_guards:_pid_uid",
                Args::new([pid.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let mut runtime_home = home.clone();
        let mut has_system_unit = Val::Bool(false);
        let mut unit_path = Val::None;
        let mut each_1 = Each::of(world, &services).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let kind = part_3;
            let system = part_4;
            if !equal(world, &kind, &text("systemd")).await? {
                continue;
            }
            let scope_5 = world
                .call(&home_env, "__call__", Args::new([home.clone()]))
                .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                unit_path = world
                    .call(
                        &get_systemd_unit_path,
                        "__call__",
                        Args::default().with("system", system.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let pinned = world
                .call(
                    &hermes_home_pinned_by_unit,
                    "__call__",
                    Args::new([unit_path.clone()]),
                )
                .await?;
            if world.is_true(&pinned).await? && (equal(world, &runtime_home, &home).await?) {
                runtime_home = world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_migrate_guards:Path",
                            Args::new([pinned.clone()]),
                        )
                        .await?,
                        "expanduser",
                        Args::default(),
                    )
                    .await?;
            }
            if world.is_true(&system).await? {
                has_system_unit = Val::Bool(true);
                if uid.is_none() {
                    uid = call(
                        world,
                        "hermes_cli.gateway_migrate_guards:_system_unit_uid",
                        Args::new([unit_path.clone()]),
                    )
                    .await?;
                }
            }
        }
        if uid.is_none() && !world.is_true(&has_system_unit).await? {
            let scope_7 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                uid = world
                    .get(&world.call(&home, "stat", Args::default()).await?, "st_uid")
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::tuple([uid.clone(), runtime_home.clone()]))
    })
}

/// `hermes_cli.gateway_migrate_guards:_service_label`
fn service_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        Ok(
            if world
                .is_true(&world.get(&profile, "services").await?)
                .await?
            {
                world
                    .call(&profile, "service_label", Args::default())
                    .await?
            } else {
                text("no service manager (detached)")
            },
        )
    })
}

/// `hermes_cli.gateway_migrate_guards:_guard_service_domain`
fn guard_service_domain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let profile = locals.take("profile");
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&profile, "services").await?]),
            )
            .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("Profile '");
                shown_1 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
                shown_1.push_str("' has more than one installed service (");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&profile, "service_label", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("): an ambiguous service topology is not folded automatically.");
                Val::from(shown_1)
            });
        }
        let target = world
            .call(&plan, "target_service_kind", Args::default())
            .await?;
        let reference = {
            let first_2 = world.get(&plan, "default.services").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                if !target.is_none() {
                    list(vec![target.clone()])
                } else {
                    list(vec![])
                }
            }
        };
        if equal(
            world,
            &call(
                world,
                "builtins:set",
                Args::new([world.get(&profile, "services").await?]),
            )
            .await?,
            &call(world, "builtins:set", Args::new([reference.clone()])).await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let kind_label = world
            .look_up("hermes_cli.gateway_migrate:_service_label")
            .await?;
        let against = if world
            .is_true(&world.get(&plan, "default.services").await?)
            .await?
        {
            {
                let mut shown_3 = String::new();
                shown_3.push_str("the default gateway runs under ");
                shown_3 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_migrate_guards:_service_label",
                        Args::new([world.get(&plan, "default").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            }
        } else {
            {
                let mut shown_4 = String::new();
                shown_4.push_str("the fleet converges on ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(&kind_label, "__call__", Args::new([target.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            }
        };
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("Profile '");
            shown_5 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
            shown_5.push_str("' runs under ");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_migrate_guards:_service_label",
                    Args::new([profile.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str(" while ");
            shown_5 += &shown(world, &against, ' ', "").await?;
            shown_5.push_str(": a different service domain is not folded automatically.");
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.gateway_migrate_guards:_guard_unix_user`
fn guard_unix_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let profile = locals.take("profile");
        let default_uid = world.get(&plan, "default.uid").await?;
        if default_uid.is_none()
            && world
                .is_true(&world.get(&plan, "default.has_system_unit").await?)
                .await?
        {
            return Ok(text(
                "The default gateway runs a system unit whose User= cannot be resolved on this host: an unknown service principal is not folded into automatically.",
            ));
        }
        if (world.get(&profile, "uid").await?.is_none())
            && world
                .is_true(&world.get(&profile, "has_system_unit").await?)
                .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("Profile '");
                shown_1 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
                shown_1.push_str("' runs a system unit whose User= cannot be resolved on this host: an unknown service principal is not folded automatically.");
                Val::from(shown_1)
            });
        }
        if default_uid.is_none()
            || (world.get(&profile, "uid").await?.is_none())
            || (equal(world, &world.get(&profile, "uid").await?, &default_uid).await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("Profile '");
            shown_2 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
            shown_2.push_str("' runs as uid ");
            shown_2 += &shown(world, &world.get(&profile, "uid").await?, ' ', "").await?;
            shown_2.push_str(" while the default gateway runs as uid ");
            shown_2 += &shown(world, &default_uid, ' ', "").await?;
            shown_2.push_str(": a UNIX privilege boundary is not folded automatically.");
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.gateway_migrate_guards:_guard_home_tree`
fn guard_home_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let profile = locals.take("profile");
        let profiles_root = world
            .call(
                &op(
                    world,
                    Op::Div,
                    &world.get(&plan, "default_home").await?,
                    &text("profiles"),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let runtime_home = world
            .call(
                &{
                    let first_1 = world.get(&profile, "runtime_home").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.get(&profile, "home").await?
                    }
                },
                "resolve",
                Args::default(),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &runtime_home,
                        "is_relative_to",
                        Args::new([profiles_root.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("Profile '");
            shown_2 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
            shown_2.push_str("' runs with HERMES_HOME=");
            shown_2 += &shown(world, &runtime_home, ' ', "").await?;
            shown_2.push_str(", outside ");
            shown_2 += &shown(world, &profiles_root, ' ', "").await?;
            shown_2.push_str(": the multiplexer would serve ");
            shown_2 += &shown(world, &world.get(&profile, "home").await?, ' ', "").await?;
            shown_2.push_str(" instead of the live home.");
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.gateway_migrate_guards:auto_migration_blockers`
fn auto_migration_blockers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let mut finding = Val::None;
        let findings = list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &world.get(&plan, "standalone_secondaries").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let profile = thing_3;
                let mut each_4 = Each::of(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_migrate_guards:_AUTO_MIGRATION_GUARDS")
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let guard = thing_5;
                    if !(!{
                        finding = world
                            .call(
                                &guard,
                                "__call__",
                                Args::new([plan.clone(), profile.clone()]),
                            )
                            .await?;
                        finding.clone()
                    }
                    .is_none())
                    {
                        continue;
                    }
                    all_1.push(finding.clone());
                }
            }
            all_1
        });
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([findings.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate_guards:masked_default_unit`
fn masked_default_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let home_env = world
            .look_up("hermes_cli.gateway_migrate:_home_env")
            .await?;
        let mut units = Val::None;
        let scope_1 = world
            .call(&home_env, "__call__", Args::new([default_home.clone()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            units = list({
                let mut all_3 = Vec::new();
                let mut each_4 =
                    Each::of(world, &Val::tuple([Val::Bool(false), Val::Bool(true)])).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let system = thing_5;
                    all_3.push(
                        world
                            .call(
                                &gw,
                                "get_systemd_unit_path",
                                Args::default().with("system", system.clone()),
                            )
                            .await?,
                    );
                }
                all_3
            });
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_6 = Each::of(world, &units).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let unit = thing_7;
            let scope_8 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                if world
                    .is_true(&world.call(&unit, "is_symlink", Args::default()).await?)
                    .await?
                    && (equal(
                        world,
                        &call(world, "posixpath:realpath", Args::new([unit.clone()])).await?,
                        &world.look_up("os:devnull").await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(unit.clone()));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate_guards:auto_migration_opted_out`
fn auto_migration_opted_out(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        let home_env = world
            .look_up("hermes_cli.gateway_migrate:_home_env")
            .await?;
        let is_truthy_value = world.look_up("utils:is_truthy_value").await?;
        let mut gateway_section = Val::None;
        let scope_1 = world
            .call(&home_env, "__call__", Args::new([default_home.clone()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            gateway_section = world
                .call(
                    &world
                        .call(&load_config_readonly, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([text("gateway")]),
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
        if !(world
            .is_instance(&gateway_section, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(
                            &is_truthy_value,
                            "__call__",
                            Args::new([world
                                .call(
                                    &gateway_section,
                                    "get",
                                    Args::new([text("auto_multiplex_migration")]),
                                )
                                .await?])
                            .with("default", Val::Bool(true)),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.gateway_migrate_guards:_pid_uid", pid_uid),
    code!(
        "hermes_cli.gateway_migrate_guards:pid_is_other_users",
        pid_is_other_users
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:_system_unit_uid",
        system_unit_uid
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:gateway_identity",
        gateway_identity
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:_service_label",
        service_label
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:_guard_service_domain",
        guard_service_domain
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:_guard_unix_user",
        guard_unix_user
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:_guard_home_tree",
        guard_home_tree
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:auto_migration_blockers",
        auto_migration_blockers
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:masked_default_unit",
        masked_default_unit
    ),
    code!(
        "hermes_cli.gateway_migrate_guards:auto_migration_opted_out",
        auto_migration_opted_out
    ),
];
