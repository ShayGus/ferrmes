//! `hermes_cli.gateway_systemd_unit_text` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_systemd_unit_text:render_systemd_unit`
fn render_systemd_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let u = locals.take("u");
        let value_1 = text("");
        let mut identity_lines = value_1.clone();
        let mut ordering_lines = value_1.clone();
        let mut env_lines = value_1.clone();
        if world.is_true(&world.get(&u, "identity").await?).await? {
            identity_lines = {
                let mut shown_2 = String::new();
                shown_2.push_str("User=");
                shown_2 +=
                    &shown(world, &world.get(&u, "identity.username").await?, ' ', "").await?;
                shown_2.push_str("\nGroup=");
                shown_2 += &shown(world, &world.get(&u, "identity.group").await?, ' ', "").await?;
                shown_2.push_str("\n");
                Val::from(shown_2)
            };
            ordering_lines = {
                let mut shown_3 = String::new();
                shown_3.push_str("After=user@");
                shown_3 += &shown(world, &world.get(&u, "identity.uid").await?, ' ', "").await?;
                shown_3.push_str(".service\nWants=user@");
                shown_3 += &shown(world, &world.get(&u, "identity.uid").await?, ' ', "").await?;
                shown_3.push_str(".service\n");
                Val::from(shown_3)
            };
            env_lines = {
                let mut shown_4 = String::new();
                shown_4.push_str("Environment=\"HOME=");
                shown_4 += &shown(world, &world.get(&u, "identity.home").await?, ' ', "").await?;
                shown_4.push_str("\"\nEnvironment=\"USER=");
                shown_4 +=
                    &shown(world, &world.get(&u, "identity.username").await?, ' ', "").await?;
                shown_4.push_str("\"\nEnvironment=\"LOGNAME=");
                shown_4 +=
                    &shown(world, &world.get(&u, "identity.username").await?, ' ', "").await?;
                shown_4.push_str("\"\n");
                Val::from(shown_4)
            };
        }
        let [part_5, part_6] = unpack(world, &Val::tuple([text("simple"), text("")])).await?;
        let mut systemd_type = part_5;
        let mut watchdog_lines = part_6;
        if ordered(
            world,
            &world.get(&u, "watchdog_seconds").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let [part_8, part_9] = unpack(
                world,
                &Val::tuple([text("notify"), {
                    let mut shown_7 = String::new();
                    shown_7.push_str("NotifyAccess=main\nWatchdogSec=");
                    shown_7 +=
                        &shown(world, &world.get(&u, "watchdog_seconds").await?, ' ', "").await?;
                    shown_7.push_str("s\n");
                    Val::from(shown_7)
                }]),
            )
            .await?;
            systemd_type = part_8;
            watchdog_lines = part_9;
        }
        Ok({
            let mut shown_10 = String::new();
            shown_10.push_str("[Unit]\nDescription=");
            shown_10 += &shown(world, &world.get(&u, "description").await?, ' ', "").await?;
            shown_10.push_str("\nAfter=network-online.target\nWants=network-online.target\n");
            shown_10 += &shown(world, &ordering_lines, ' ', "").await?;
            shown_10.push_str("StartLimitIntervalSec=0\n\n[Service]\nType=");
            shown_10 += &shown(world, &systemd_type, ' ', "").await?;
            shown_10.push_str("\n");
            shown_10 += &shown(world, &watchdog_lines, ' ', "").await?;
            shown_10 += &shown(world, &identity_lines, ' ', "").await?;
            shown_10.push_str("ExecStart=");
            shown_10 += &shown(world, &world.get(&u, "exec_start").await?, ' ', "").await?;
            shown_10.push_str("\nWorkingDirectory=");
            shown_10 += &shown(world, &world.get(&u, "working_dir").await?, ' ', "").await?;
            shown_10.push_str("\n");
            shown_10 += &shown(world, &env_lines, ' ', "").await?;
            shown_10 += &shown(world, &world.get(&u, "extra_env").await?, ' ', "").await?;
            shown_10.push_str("Environment=\"PATH=");
            shown_10 += &shown(world, &world.get(&u, "path").await?, ' ', "").await?;
            shown_10.push_str("\"\n\nEnvironment=\"HERMES_HOME=");
            shown_10 += &shown(world, &world.get(&u, "hermes_home").await?, ' ', "").await?;
            shown_10.push_str("\"\nEnvironment=\"HERMES_SUPERVISED_CHILD=1\"\n");
            shown_10 += &shown(world, &world.get(&u, "bundled_env").await?, ' ', "").await?;
            shown_10.push_str("Restart=always\nRestartSec=5\nRestartForceExitStatus=");
            shown_10 += &shown(world, &world.get(&u, "restart_code").await?, ' ', "").await?;
            shown_10.push_str("\nSuccessExitStatus=");
            shown_10 += &shown(world, &world.get(&u, "restart_code").await?, ' ', "").await?;
            shown_10.push_str("\nRestartPreventExitStatus=");
            shown_10 += &shown(world, &world.get(&u, "fatal_code").await?, ' ', "").await?;
            shown_10.push_str("\nKillMode=mixed\nKillSignal=SIGTERM\nExecReload=/bin/kill -USR1 $MAINPID\nExecStop=-");
            shown_10 += &shown(world, &world.get(&u, "exec_stop").await?, ' ', "").await?;
            shown_10.push_str("\nExecStopPost=-");
            shown_10 += &shown(world, &world.get(&u, "exec_stop_post").await?, ' ', "").await?;
            shown_10.push_str("\nTimeoutStopSec=");
            shown_10 += &shown(world, &world.get(&u, "timeout_stop").await?, ' ', "").await?;
            shown_10.push_str(
                "\nStandardOutput=journal\nStandardError=journal\n\n[Install]\nWantedBy=",
            );
            shown_10 += &shown(
                world,
                &if world.is_true(&world.get(&u, "identity").await?).await? {
                    text("multi-user.target")
                } else {
                    text("default.target")
                },
                ' ',
                "",
            )
            .await?;
            shown_10.push_str("\n");
            Val::from(shown_10)
        })
    })
}

/// `hermes_cli.gateway_systemd_unit_text:repair_command_prefix`
fn repair_command_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let gw = world.look_up("hermes_cli.gateway").await?;
        if !equal(
            world,
            &unit_path,
            &world
                .call(
                    &gw,
                    "get_systemd_unit_path",
                    Args::default().with("system", Val::Bool(true)),
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if equal(
            world,
            &world.get(&unit_path, "name").await?,
            &text("hermes-gateway.service"),
        )
        .await?
        {
            return Ok(text("sudo"));
        }
        call(
            world,
            "shlex:join",
            Args::new([Val::tuple([text("sudo"), text("env"), {
                let mut shown_1 = String::new();
                shown_1.push_str("HERMES_HOME=");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &world.call(&gw, "get_hermes_home", Args::default()).await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }])]),
        )
        .await
    })
}

/// `hermes_cli.gateway_systemd_unit_text:repair_command`
fn repair_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let args_ = locals.take("args");
        let prefix = call(
            world,
            "hermes_cli.gateway_systemd_unit_text:repair_command_prefix",
            Args::new([unit_path.clone()]),
        )
        .await?;
        Ok(if prefix.is_none() {
            Val::None
        } else {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &prefix, ' ', "").await?;
                shown_1.push_str(" ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "shlex:join",
                        Args::new([Val::tuple({
                            let mut all_2 = Vec::new();
                            all_2.push(text("hermes"));
                            all_2.push(text("gateway"));
                            all_2.extend(world.items(&args_).await?);
                            all_2
                        })]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        })
    })
}

/// `hermes_cli.gateway_systemd_unit_text:generated_service_keys`
fn generated_service_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let systemd_optional_directives = world
            .look_up("hermes_cli.gateway:_SYSTEMD_OPTIONAL_DIRECTIVES")
            .await?;
        let systemd_env_line = world
            .look_up("hermes_cli.gateway_bundled_env:systemd_env_line")
            .await?;
        let env = world
            .call(
                &systemd_env_line,
                "__call__",
                Args::new([text("REFERENCE"), text("1")]),
            )
            .await?;
        let text_ = call(
            world,
            "hermes_cli.gateway_systemd_unit_text:render_systemd_unit",
            Args::new([call(
                world,
                "hermes_cli.gateway_systemd_unit_text:UnitText",
                Args::new([
                    text(""),
                    call(
                        world,
                        "hermes_cli.gateway_systemd_unit_text:SystemIdentity",
                        Args::new([text("u"), text("g"), text("/h"), Val::Int(1)]),
                    )
                    .await?,
                    Val::Int(1),
                    text("/x"),
                    text("/w"),
                    env.clone(),
                    text("/p"),
                    text("/h"),
                    env.clone(),
                    Val::Int(1),
                    Val::Int(2),
                    text("/x"),
                    text("/x"),
                    Val::Int(1),
                ]),
            )
            .await?]),
        )
        .await?;
        let service = item(
            world,
            &world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &text_,
                                "split",
                                Args::new([text("[Service]\n"), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    "split",
                    Args::new([text("\n["), Val::Int(1)]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        let keys = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&service, "splitlines", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                if !(contains(world, &line, &text("=")).await?) {
                    continue;
                }
                all_1.push(
                    item(
                        world,
                        &world
                            .call(&line, "split", Args::new([text("="), Val::Int(1)]))
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([op(
                world,
                Op::Or,
                &keys,
                &call(
                    world,
                    "builtins:set",
                    Args::new([systemd_optional_directives.clone()]),
                )
                .await?,
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_systemd_unit_text:_unit_lines`
fn unit_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::None, Val::Bool(false)])).await?;
        let mut pending = part_1;
        let mut marked = part_2;
        let mut each_3 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let raw = thing_4;
            let line = world.call(&raw, "strip", Args::default()).await?;
            if contains(
                world,
                &Val::tuple([text("#"), text(";")]),
                &item(
                    world,
                    &line,
                    &slice(world, Val::None, Val::Int(1), Val::None).await?,
                )
                .await?,
            )
            .await?
            {
                continue;
            }
            marked = {
                let first_5 = marked.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    world
                        .call(&line, "endswith", Args::new([text("\\")]))
                        .await?
                }
            };
            if world
                .is_true(
                    &op(
                        world,
                        Op::Mod,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:len", Args::new([raw.clone()])).await?,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .call(&raw, "rstrip", Args::new([text("\\")]))
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?,
                        &Val::Int(2),
                    )
                    .await?,
                )
                .await?
            {
                pending = if !pending.is_none() {
                    {
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &pending, ' ', "").await?;
                        shown_6.push_str(" ");
                        shown_6 += &shown(
                            world,
                            &item(
                                world,
                                &line,
                                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_6)
                    }
                } else {
                    item(
                        world,
                        &line,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?
                };
                continue;
            }
            locals
                .give(Val::tuple([
                    if !pending.is_none() {
                        world
                            .call(
                                &{
                                    let mut shown_7 = String::new();
                                    shown_7 += &shown(world, &pending, ' ', "").await?;
                                    shown_7.push_str(" ");
                                    shown_7 += &shown(world, &line, ' ', "").await?;
                                    Val::from(shown_7)
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?
                    } else {
                        line.clone()
                    },
                    marked.clone(),
                ]))
                .await?;
            let [part_8, part_9] =
                unpack(world, &Val::tuple([Val::None, Val::Bool(false)])).await?;
            pending = part_8;
            marked = part_9;
        }
        if !pending.is_none() {
            locals
                .give(Val::tuple([
                    world.call(&pending, "strip", Args::default()).await?,
                    Val::Bool(true),
                ]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_systemd_unit_text:unit_service_user`
fn unit_service_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        if !(world
            .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::tuple([Val::Bool(true), Val::None]));
        }
        let mut text_ = Val::None;
        let mut done_1 = block(async {
            text_ = world
                .call(
                    &unit_path,
                    "read_text",
                    Args::default().with("encoding", text("utf-8-sig")),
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeDecodeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::None])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_3, part_4, part_5, part_6] = unpack(
            world,
            &Val::tuple([
                Val::None,
                Val::None,
                Val::Bool(false),
                NewDict::default().done(),
            ]),
        )
        .await?;
        let mut section = part_3;
        let mut user = part_4;
        let mut continued = part_5;
        let values = part_6;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.gateway_systemd_unit_text:_unit_lines",
                Args::new([text_.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let line = part_9;
            let marked = part_10;
            if !world.is_true(&line).await?
                || world
                    .is_true(
                        &world
                            .call(&line, "startswith", Args::new([text("[")]))
                            .await?,
                    )
                    .await?
            {
                section = {
                    let first_11 = line.clone();
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        section.clone()
                    }
                };
                continue;
            }
            let [part_12, part_13, part_14] = unpack(
                world,
                &world
                    .call(&line, "partition", Args::new([text("=")]))
                    .await?,
            )
            .await?;
            let mut key = part_12;
            let sep = part_13;
            let mut value = part_14;
            if !equal(world, &section, &text("[Service]")).await? {
                continue;
            }
            continued = {
                let first_15 = continued.clone();
                if world.is_true(&first_15).await? {
                    first_15
                } else {
                    marked.clone()
                }
            };
            let [part_16, part_17] = unpack(
                world,
                &Val::tuple([
                    world.call(&key, "strip", Args::default()).await?,
                    world.call(&value, "strip", Args::default()).await?,
                ]),
            )
            .await?;
            key = part_16;
            value = part_17;
            let ident = world
                .call(
                    &world
                        .call(
                            &world.call(&key, "lower", Args::default()).await?,
                            "replace",
                            Args::new([text(" "), text("")]),
                        )
                        .await?,
                    "replace",
                    Args::new([text("\t"), text("")]),
                )
                .await?;
            if !world.is_true(&sep).await?
                || ((contains(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_systemd_unit_text:_IDENTITY_KEYS")
                        .await?,
                    &ident,
                )
                .await?)
                    && ((!equal(
                        world,
                        &key,
                        &item(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_systemd_unit_text:_IDENTITY_KEYS")
                                .await?,
                            &ident,
                        )
                        .await?,
                    )
                    .await?)
                        || world.is_true(&marked).await?))
                || ((equal(world, &key, &text("User")).await?)
                    && world
                        .is_true(
                            &op(
                                world,
                                Op::And,
                                &call(world, "builtins:set", Args::new([value.clone()])).await?,
                                &call(world, "builtins:set", Args::new([text(" \t\"'%\\")]))
                                    .await?,
                            )
                            .await?,
                        )
                        .await?)
            {
                return Ok(Val::tuple([
                    Val::Bool(false),
                    if equal(world, &ident, &text("user")).await? {
                        {
                            let first_18 = world
                                .call(&value, "strip", Args::new([text("\"'")]))
                                .await?;
                            if world.is_true(&first_18).await? {
                                first_18
                            } else {
                                Val::None
                            }
                        }
                    } else {
                        Val::None
                    },
                ]));
            }
            if equal(world, &key, &text("User")).await? {
                user = {
                    let first_19 = value.clone();
                    if world.is_true(&first_19).await? {
                        first_19
                    } else {
                        Val::None
                    }
                };
            }
            put_item(
                world,
                &values,
                &key,
                world.call(&value, "lower", Args::default()).await?,
            )
            .await?;
        }
        let foreign = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([values.clone()])).await?,
                &call(
                    world,
                    "hermes_cli.gateway_systemd_unit_text:generated_service_keys",
                    Args::default(),
                )
                .await?,
            )
            .await?,
            &call(
                world,
                "builtins:set",
                Args::new([world
                    .look_up("hermes_cli.gateway_systemd_unit_text:_FALSE_ONLY_KEYS")
                    .await?]),
            )
            .await?,
        )
        .await?;
        if (!contains(
            world,
            &world
                .look_up("hermes_cli.gateway_systemd_unit_text:_SYSTEMD_FALSE")
                .await?,
            &world
                .call(&values, "get", Args::new([text("DynamicUser"), text("no")]))
                .await?,
        )
        .await?)
            || (user.is_none()
                && (world.is_true(&continued).await? || world.is_true(&foreign).await? || {
                    let mut found_20 = false;
                    let mut each_22 = Each::of(
                        world,
                        &world
                            .look_up("hermes_cli.gateway_systemd_unit_text:_FALSE_ONLY_KEYS")
                            .await?,
                    )
                    .await?;
                    'search_21: while let Some(thing_23) = each_22.next(world).await? {
                        let k = thing_23;
                        if (!contains(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_systemd_unit_text:_SYSTEMD_FALSE")
                                .await?,
                            &world
                                .call(&values, "get", Args::new([k.clone(), text("no")]))
                                .await?,
                        )
                        .await?)
                        {
                            found_20 = true;
                            break 'search_21;
                        }
                    }
                    found_20
                }))
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        Ok(Val::tuple([Val::Bool(true), user.clone()]))
    })
}

/// `hermes_cli.gateway_systemd_unit_text:installed_unit_account`
fn installed_unit_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_systemd_unit_text:unit_service_user",
                Args::new([unit_path.clone()]),
            )
            .await?,
        )
        .await?;
        let readable = part_1;
        let user = part_2;
        Ok(if world.is_true(&readable).await? {
            {
                let first_3 = user.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("root")
                }
            }
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.gateway_systemd_unit_text:_passwd`
fn passwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let account = locals.take("account");
        let pwd = world.look_up("pwd").await?;
        let owner = world.look_up("hermes_cli.gateway_service_owner").await?;
        let operation = world
            .call(
                &world.get(&owner, "_operation").await?,
                "get",
                Args::default(),
            )
            .await?;
        let memo = if !operation.is_none() {
            world
                .call(
                    &call(world, "builtins:vars", Args::new([operation.clone()])).await?,
                    "setdefault",
                    Args::new([text("account_identities"), NewDict::default().done()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        if !contains(world, &memo, &account).await? {
            let mut done_1 = block(async {
                put_item(
                    world,
                    &memo,
                    &account,
                    if world
                        .is_true(&world.call(&account, "isdigit", Args::default()).await?)
                        .await?
                    {
                        world
                            .call(
                                &pwd,
                                "getpwuid",
                                Args::new([call(
                                    world,
                                    "builtins:int",
                                    Args::new([account.clone()]),
                                )
                                .await?]),
                            )
                            .await?
                    } else {
                        world
                            .call(&pwd, "getpwnam", Args::new([account.clone()]))
                            .await?
                    },
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                    done_1 = block(async {
                        put_item(world, &memo, &account, Val::None).await?;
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
        }
        item(world, &memo, &account).await
    })
}

/// `hermes_cli.gateway_systemd_unit_text:account_identity`
fn account_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let account = locals.take("account");
        let grp = world.look_up("grp").await?;
        let mut entry = Val::None;
        if {
            entry = call(
                world,
                "hermes_cli.gateway_systemd_unit_text:_passwd",
                Args::new([account.clone()]),
            )
            .await?;
            entry.clone()
        }
        .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Unknown user: ");
                        shown_1 += &shown(world, &account, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut group = Val::None;
        let mut done_2 = block(async {
            group = world
                .get(
                    &world
                        .call(
                            &grp,
                            "getgrgid",
                            Args::new([world.get(&entry, "pw_gid").await?]),
                        )
                        .await?,
                    "gr_name",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:KeyError")?).await? {
                done_2 = block(async {
                    group = text("");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            account.clone(),
            group.clone(),
            world.get(&entry, "pw_dir").await?,
            world.get(&entry, "pw_uid").await?,
        ]))
    })
}

/// `hermes_cli.gateway_systemd_unit_text:unknown_group`
fn unknown_group(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user = locals.take("user");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Unknown group: the primary group of ");
            shown_1 += &shown(world, &user, ' ', "").await?;
            shown_1.push_str(" has no group entry on this host");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.gateway_systemd_unit_text:account_ids`
fn account_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let account = locals.take("account");
        let mut entry = Val::None;
        if {
            entry = call(
                world,
                "hermes_cli.gateway_systemd_unit_text:_passwd",
                Args::new([account.clone()]),
            )
            .await?;
            entry.clone()
        }
        .is_none()
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:getattr",
                Args::new([entry.clone(), text("pw_name"), account.clone()]),
            )
            .await?,
            world.get(&entry, "pw_uid").await?,
            world.get(&entry, "pw_gid").await?,
        ]))
    })
}

/// `hermes_cli.gateway_systemd_unit_text:resolved_unit_account`
fn resolved_unit_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let mut account = Val::None;
        if {
            account = call(
                world,
                "hermes_cli.gateway_systemd_unit_text:installed_unit_account",
                Args::new([unit_path.clone()]),
            )
            .await?;
            account.clone()
        }
        .is_none()
        {
            return Ok(Val::None);
        }
        let mut group = Val::None;
        let mut uid = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &gw,
                        "_system_service_identity",
                        Args::new([account.clone()]),
                    )
                    .await?,
            )
            .await?;
            let _user = part_2;
            group = part_3;
            let _home = part_4;
            uid = part_5;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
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
        Ok(if world.is_true(&group).await? {
            Val::tuple([account.clone(), uid.clone()])
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_systemd_unit_text:render_systemd_unit",
        render_systemd_unit
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:repair_command_prefix",
        repair_command_prefix
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:repair_command",
        repair_command
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:generated_service_keys",
        generated_service_keys
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:_unit_lines",
        unit_lines
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:unit_service_user",
        unit_service_user
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:installed_unit_account",
        installed_unit_account
    ),
    code!("hermes_cli.gateway_systemd_unit_text:_passwd", passwd),
    code!(
        "hermes_cli.gateway_systemd_unit_text:account_identity",
        account_identity
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:unknown_group",
        unknown_group
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:account_ids",
        account_ids
    ),
    code!(
        "hermes_cli.gateway_systemd_unit_text:resolved_unit_account",
        resolved_unit_account
    ),
];
