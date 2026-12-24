//! `hermes_cli.gateway_service_writes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_service_writes:write_account_here`
fn write_account_here(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = world.look_up("hermes_cli.gateway_service_owner").await?;
        let account = world
            .call(
                &owner,
                "foreign_service_home_account",
                Args::new([call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_HOME"), text("")]),
                )
                .await?]),
            )
            .await?;
        Ok(
            if contains(
                world,
                &world
                    .look_up("hermes_cli.gateway_service_writes:_PREVIOUS_UNKNOWN")
                    .await?,
                &account,
            )
            .await?
            {
                world
                    .look_up("hermes_cli.gateway_service_writes:UNKNOWN_ACCOUNT")
                    .await?
            } else {
                account.clone()
            },
        )
    })
}

/// `hermes_cli.gateway_service_writes:settings_read_only`
fn settings_read_only(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = world.look_up("hermes_cli.gateway_service_owner").await?;
        let operation = world
            .call(
                &world.get(&owner, "_operation").await?,
                "get",
                Args::default(),
            )
            .await?;
        if !operation.is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([operation.clone(), text("unit_homes")]),
                    )
                    .await?,
                )
                .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([operation.clone(), text("adopted"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !call(
                world,
                "hermes_cli.gateway_service_writes:write_account_here",
                Args::default(),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `hermes_cli.gateway_service_writes:timeout_config`
fn timeout_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read_raw_config = locals.take("read_raw_config");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_service_writes:settings_read_only",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return world
                .call(&read_raw_config, "__call__", Args::default())
                .await;
        }
        let hermes_yaml = world.look_up("hermes_yaml").await?;
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        let local_file_layer = world
            .look_up("hermes_cli.config_backend:local_file_layer")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &local_file_layer,
                    "__call__",
                    Args::new([world
                        .call(&get_config_path, "__call__", Args::default())
                        .await?]),
                )
                .await?,
        )
        .await?;
        let backend = part_1;
        let home = part_2;
        let mut data = Val::None;
        let mut done_3 = block(async {
            data = world
                .call(&backend, "read_user_doc", Args::new([home.clone()]))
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.get(&hermes_yaml, "YAMLError").await?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                data.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.gateway_service_writes:api_server_config`
fn api_server_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_gateway_config = locals.take("load_gateway_config");
        let platform = world.look_up("gateway.config:Platform").await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_service_writes:settings_read_only",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .get(
                        &world
                            .call(&load_gateway_config, "__call__", Args::default())
                            .await?,
                        "platforms",
                    )
                    .await?,
                "get",
                Args::new([world.get(&platform, "API_SERVER").await?]),
            )
            .await
    })
}

/// `hermes_cli.gateway_service_writes:skips_write`
fn skips_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let what = locals.take("what");
        let instead = locals.take("instead");
        let command = locals.take("command");
        let owner = world.look_up("hermes_cli.gateway_service_owner").await?;
        let operation = world
            .call(
                &world.get(&owner, "_operation").await?,
                "get",
                Args::default(),
            )
            .await?;
        let mut account = Val::None;
        if operation.is_none()
            || ({
                account = call(
                    world,
                    "hermes_cli.gateway_service_writes:write_account_here",
                    Args::default(),
                )
                .await?;
                account.clone()
            }
            .is_none())
        {
            return Ok(Val::Bool(false));
        }
        let noted = world
            .call(
                &call(world, "builtins:vars", Args::new([operation.clone()])).await?,
                "setdefault",
                Args::new([
                    text("noted"),
                    call(world, "builtins:set", Args::default()).await?,
                ]),
            )
            .await?;
        if !contains(world, &noted, &what).await? {
            world.call(&noted, "add", Args::new([what.clone()])).await?;
            let who = if world
                .is_true(&world.call(&account, "isdigit", Args::default()).await?)
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("#");
                    shown_1 += &shown(world, &account, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                account.clone()
            };
            let run = if world.is_true(&command).await?
                && (!equal(
                    world,
                    &account,
                    &world
                        .look_up("hermes_cli.gateway_service_writes:UNKNOWN_ACCOUNT")
                        .await?,
                )
                .await?)
            {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str(" To do it now, run `");
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "shlex:join",
                            Args::new([Val::tuple({
                                let mut all_3 = Vec::new();
                                all_3.push(text("sudo"));
                                all_3.push(text("-u"));
                                all_3.push(who.clone());
                                all_3.push(text("--"));
                                all_3.extend(world.items(&command).await?);
                                all_3
                            })]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("`.");
                    Val::from(shown_2)
                }
            } else {
                text("")
            };
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_4 = String::new();
                            shown_4.push_str("  ⚠ Not writing ");
                            shown_4 += &shown(world, &what, ' ', "").await?;
                            shown_4.push_str(" in ");
                            shown_4 += &shown(
                                world,
                                &item(
                                    world,
                                    &world.look_up("os:environ").await?,
                                    &text("HERMES_HOME"),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str(", the service home of ");
                            shown_4 += &shown(world, &account, ' ', "").await?;
                            shown_4.push_str(". ");
                            Val::from(shown_4)
                        },
                        &world
                            .call(
                                &instead,
                                "format",
                                Args::default().with("account", account.clone()),
                            )
                            .await?,
                    )
                    .await?,
                    &run,
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway_service_writes:running_gateway_pid`
fn running_gateway_pid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let status = world.look_up("gateway.status").await?;
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        if call(
            world,
            "hermes_cli.gateway_service_writes:write_account_here",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return world
                .call(&status, "get_running_pid", Args::default())
                .await;
        }
        let pid = world
            .call(
                &status,
                "get_running_pid",
                Args::default().with("cleanup_stale", Val::Bool(false)),
            )
            .await?;
        if pid.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &world
                                    .call(&get_process_hermes_home, "__call__", Args::default())
                                    .await?,
                                &text("gateway.pid"),
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            call(
                world,
                "hermes_cli.gateway_service_writes:skips_write",
                Args::new([
                    text("the stale gateway.pid removal"),
                    text("No step needed: {account}'s gateway replaces it when it starts."),
                    Val::tuple([
                        text("rm"),
                        text("--"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([op(
                                world,
                                Op::Div,
                                &world
                                    .call(&get_process_hermes_home, "__call__", Args::default())
                                    .await?,
                                &text("gateway.pid"),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
        }
        Ok(pid.clone())
    })
}

/// `hermes_cli.gateway_service_writes:refuse_unconfirmed_stop`
fn refuse_unconfirmed_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        let mut account = Val::None;
        if !{
            account = call(
                world,
                "hermes_cli.gateway_service_writes:write_account_here",
                Args::default(),
            )
            .await?;
            account.clone()
        }
        .is_none()
        {
            call(world, "builtins:print", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("✗ ");
shown_1 += &shown(world, &service, ' ', "").await?;
shown_1.push_str(" did not confirm the stop, and its gateway runs as ");
shown_1 += &shown(world, &account, ' ', "").await?;
shown_1.push_str(". There is no safe manual stop from here; left to systemd. Check `systemctl status ");
shown_1 += &shown(world, &service, ' ', "").await?;
shown_1.push_str("` and retry the stop.");
Val::from(shown_1) }])).await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_writes:account_groups`
fn account_groups(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let account = locals.take("account");
        let mut ids = Val::None;
        if {
            ids = call(
                world,
                "hermes_cli.gateway_service_writes:account_ids",
                Args::new([account.clone()]),
            )
            .await?;
            ids.clone()
        }
        .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Not publishing the gateway launcher: ");
                        shown_1 += &shown(world, &account, ' ', "").await?;
                        shown_1.push_str(" has no account on this host.");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "builtins:set",
            Args::new([call(
                world,
                "os:getgrouplist",
                Args::new([
                    item(world, &ids, &Val::Int(0)).await?,
                    item(world, &ids, &Val::Int(2)).await?,
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_service_writes:launcher_root`
fn launcher_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let owner = locals.take("owner");
        if owner.is_none()
            || (equal(
                world,
                &item(world, &owner, &Val::Int(0)).await?,
                &call(world, "os:geteuid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::tuple([
                world.call(&root, "resolve", Args::default()).await?,
                world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &op(world, Op::Div, &root, &text(".hermes")).await?,
                            &text("bin"),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            ]));
        }
        let groups = call(
            world,
            "hermes_cli.gateway_service_writes:account_groups",
            Args::new([item(world, &owner, &Val::Int(1)).await?]),
        )
        .await?;
        let mut real = Val::None;
        if {
            real = call(
                world,
                "hermes_cli.gateway_service_writes:_checked_route",
                Args::new([root.clone(), groups.clone()]).with("create", Val::Bool(false)),
            )
            .await?;
            real.clone()
        }
        .is_none()
        {
            return Ok(Val::None);
        }
        let out = call(
            world,
            "hermes_cli.gateway_service_writes:_checked_route",
            Args::new([
                op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &real, &text(".hermes")).await?,
                    &text("bin"),
                )
                .await?,
                groups.clone(),
            ])
            .with("create", Val::Bool(true)),
        )
        .await?;
        Ok(if !out.is_none() {
            Val::tuple([real.clone(), out.clone()])
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.gateway_service_writes:open_launcher_dirs`
fn open_launcher_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let real = locals.take("real");
        let out = locals.take("out");
        let owner = locals.take("owner");
        let groups = call(
            world,
            "hermes_cli.gateway_service_writes:account_groups",
            Args::new([item(world, &owner, &Val::Int(1)).await?]),
        )
        .await?;
        let mut info = Val::None;
        let mut search = Val::None;
        let mut who = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([Val::tuple([
                        op(world, Op::Div, &real, &text(".hermes")).await?,
                        out.clone(),
                    ])]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let mut done_3 = block(async {
                call(world, "os:mkdir", Args::new([path.clone(), Val::Int(448)])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileExistsError")?).await? {
                    done_3 = block(async {
                        info = world.call(&path, "stat", Args::default()).await?;
                        let [part_5, part_6] = unpack(
                            world,
                            &if equal(
                                world,
                                &world.get(&info, "st_uid").await?,
                                &item(world, &owner, &Val::Int(0)).await?,
                            )
                            .await?
                            {
                                Val::tuple([Val::Int(64), text("u")])
                            } else {
                                if contains(world, &groups, &world.get(&info, "st_gid").await?)
                                    .await?
                                {
                                    Val::tuple([Val::Int(8), text("g")])
                                } else {
                                    Val::tuple([Val::Int(1), text("o")])
                                }
                            },
                        )
                        .await?;
                        search = part_5;
                        who = part_6;
                        if !(world
                            .is_true(
                                &op(world, Op::And, &world.get(&info, "st_mode").await?, &search)
                                    .await?,
                            )
                            .await?)
                        {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "builtins:RuntimeError",
                                    Args::new([{
                                        let mut shown_7 = String::new();
                                        shown_7.push_str("Not publishing the gateway launcher: ");
                                        shown_7 += &shown(
                                            world,
                                            &item(world, &owner, &Val::Int(1)).await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_7.push_str(" cannot enter ");
                                        shown_7 += &shown(world, &path, ' ', "").await?;
                                        shown_7.push_str(" (mode ");
                                        shown_7 += &shown(
                                            world,
                                            &call(
                                                world,
                                                "stat:S_IMODE",
                                                Args::new([world.get(&info, "st_mode").await?]),
                                            )
                                            .await?,
                                            ' ',
                                            "o",
                                        )
                                        .await?;
                                        shown_7.push_str("). Allow it (`");
                                        shown_7 += &shown(
                                            world,
                                            &call(
                                                world,
                                                "shlex:join",
                                                Args::new([Val::tuple([
                                                    text("chmod"),
                                                    op(world, Op::Add, &who, &text("+x")).await?,
                                                    call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([path.clone()]),
                                                    )
                                                    .await?,
                                                ])]),
                                            )
                                            .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_7.push_str("`), then retry.");
                                        Val::from(shown_7)
                                    }]),
                                )
                                .await?,
                                &Val::None,
                            )
                            .await);
                        }
                        return Ok(Flow::Continue);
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
            let made = call(world, "os:lstat", Args::new([path.clone()])).await?;
            let fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
                        world,
                        Op::Or,
                        &op(
                            world,
                            Op::Or,
                            &world.look_up("os:O_RDONLY").await?,
                            &world.look_up("os:O_DIRECTORY").await?,
                        )
                        .await?,
                        &world.look_up("os:O_NOFOLLOW").await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let done_8 = block(async {
                info = call(world, "os:fstat", Args::new([fd.clone()])).await?;
                if (!equal(
                    world,
                    &Val::tuple([
                        world.get(&info, "st_dev").await?,
                        world.get(&info, "st_ino").await?,
                    ]),
                    &Val::tuple([
                        world.get(&made, "st_dev").await?,
                        world.get(&made, "st_ino").await?,
                    ]),
                )
                .await?)
                    || (!equal(
                        world,
                        &world.get(&info, "st_uid").await?,
                        &call(world, "os:geteuid", Args::default()).await?,
                    )
                    .await?)
                    || world
                        .is_true(
                            &op(
                                world,
                                Op::And,
                                &call(
                                    world,
                                    "stat:S_IMODE",
                                    Args::new([world.get(&info, "st_mode").await?]),
                                )
                                .await?,
                                &Val::Int(63),
                            )
                            .await?,
                        )
                        .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("Not publishing the gateway launcher: ");
                                shown_9 += &shown(world, &path, ' ', "").await?;
                                shown_9.push_str(" changed while it was created.");
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                call(world, "os:fchmod", Args::new([fd.clone(), Val::Int(493)])).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_10 = block(async {
                call(world, "os:close", Args::new([fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_10 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_writes:_checked_route`
fn checked_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let groups = locals.shared("groups");
        let create = locals.take("create");
        let changeable = world.closure(
            "hermes_cli.gateway_service_writes:_checked_route.<locals>.changeable",
            &[],
            checked_route_changeable,
            vec![
                Param {
                    name: "entry",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "creates_in",
                    kind: "",
                    default: None,
                },
            ],
            &[("groups", &groups)],
        );
        let raw = if world
            .is_true(&world.call(&path, "is_absolute", Args::default()).await?)
            .await?
        {
            path.clone()
        } else {
            op(
                world,
                Op::Div,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway_service_writes:Path")
                            .await?,
                        "cwd",
                        Args::default(),
                    )
                    .await?,
                &path,
            )
            .await?
        };
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.gateway_service_writes:Path",
                    Args::new([text("/")]),
                )
                .await?,
                call(
                    world,
                    "builtins:list",
                    Args::new([item(
                        world,
                        &world.get(&raw, "parts").await?,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
                Val::Int(0),
            ]),
        )
        .await?;
        let mut current = part_1;
        let pending = part_2;
        let mut hops = part_3;
        if world
            .is_true(
                &world
                    .call(
                        &changeable,
                        "__call__",
                        Args::new([current.clone(), Val::Bool(false)]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut name = Val::None;
        let mut entry = Val::None;
        let mut target = Val::None;
        while world.is_true(&pending).await? {
            if equal(
                world,
                &{
                    name = world
                        .call(&pending, "pop", Args::new([Val::Int(0)]))
                        .await?;
                    name.clone()
                },
                &text(".."),
            )
            .await?
            {
                current = world.get(&current, "parent").await?;
                continue;
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "posixpath:lexists",
                        Args::new([{
                            entry = op(world, Op::Div, &current, &name).await?;
                            entry.clone()
                        }]),
                    )
                    .await?,
                )
                .await?)
            {
                if !world.is_true(&create).await?
                    || (contains(world, &pending, &text("..")).await?)
                {
                    return Ok(Val::None);
                }
                return Ok(
                    if world
                        .is_true(
                            &world
                                .call(
                                    &changeable,
                                    "__call__",
                                    Args::new([current.clone(), Val::Bool(true)]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        Val::None
                    } else {
                        world
                            .call(
                                &entry,
                                "joinpath",
                                Args::default().all(&pending, world).await?,
                            )
                            .await?
                    },
                );
            }
            if world
                .is_true(
                    &world
                        .call(
                            &changeable,
                            "__call__",
                            Args::new([entry.clone(), Val::Bool(false)]),
                        )
                        .await?,
                )
                .await?
                || (ordered(world, &hops, &Val::Int(40), std::cmp::Ordering::is_gt).await?)
            {
                return Ok(Val::None);
            }
            if world
                .is_true(&world.call(&entry, "is_symlink", Args::default()).await?)
                .await?
            {
                let [part_4, part_5] = unpack(
                    world,
                    &Val::tuple([
                        op(world, Op::Add, &hops, &Val::Int(1)).await?,
                        call(
                            world,
                            "hermes_cli.gateway_service_writes:Path",
                            Args::new([
                                call(world, "os:readlink", Args::new([entry.clone()])).await?
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                hops = part_4;
                target = part_5;
                let new_6 = if world
                    .is_true(&world.call(&target, "is_absolute", Args::default()).await?)
                    .await?
                {
                    item(
                        world,
                        &world.get(&target, "parts").await?,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    world.get(&target, "parts").await?
                };
                put_item(
                    world,
                    &pending,
                    &slice(world, Val::None, Val::Int(0), Val::None).await?,
                    new_6,
                )
                .await?;
                current = if world
                    .is_true(&world.call(&target, "is_absolute", Args::default()).await?)
                    .await?
                {
                    call(
                        world,
                        "hermes_cli.gateway_service_writes:Path",
                        Args::new([text("/")]),
                    )
                    .await?
                } else {
                    current.clone()
                };
            } else if world.is_true(&pending).await?
                && !(world
                    .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                    .await?)
            {
                return Ok(Val::None);
            } else {
                current = entry.clone();
            }
        }
        Ok(
            if world.is_true(&create).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &changeable,
                                "__call__",
                                Args::new([current.clone(), Val::Bool(true)]),
                            )
                            .await?,
                    )
                    .await?
            {
                Val::None
            } else {
                current.clone()
            },
        )
    })
}

/// `hermes_cli.gateway_service_writes:_checked_route.<locals>.changeable`
fn checked_route_changeable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let creates_in = locals.take("creates_in");
        let groups = locals.shared("groups");
        let info = call(world, "os:lstat", Args::new([entry.clone()])).await?;
        let writable = {
            let first_1 = Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "stat:S_ISLNK",
                            Args::new([world.get(&info, "st_mode").await?]),
                        )
                        .await?,
                    )
                    .await?),
            );
            if world.is_true(&first_1).await? {
                op(
                    world,
                    Op::And,
                    &world.get(&info, "st_mode").await?,
                    &op(
                        world,
                        Op::Or,
                        &Val::Int(2),
                        &if contains(world, &groups.get(), &world.get(&info, "st_gid").await?)
                            .await?
                        {
                            Val::Int(16)
                        } else {
                            Val::Int(0)
                        },
                    )
                    .await?,
                )
                .await?
            } else {
                first_1
            }
        };
        Ok({
            let first_4 = Val::Bool(
                !contains(
                    world,
                    &Val::tuple([
                        Val::Int(0),
                        call(world, "os:geteuid", Args::default()).await?,
                    ]),
                    &world.get(&info, "st_uid").await?,
                )
                .await?,
            );
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_3 = writable.clone();
                        if world.is_true(&first_3).await? {
                            {
                                let first_2 = creates_in.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    Val::Bool(
                                        !(world
                                            .is_true(
                                                &op(
                                                    world,
                                                    Op::And,
                                                    &world.get(&info, "st_mode").await?,
                                                    &world.look_up("stat:S_ISVTX").await?,
                                                )
                                                .await?,
                                            )
                                            .await?),
                                    )
                                }
                            }
                        } else {
                            first_3
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway_service_writes:keep_account_launcher`
fn keep_account_launcher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let account = locals.take("account");
        let store_python = world.look_up("hermes_cli._launchers:_store_python").await?;
        let store_root = world.look_up("hermes_cli._launchers:store_root").await?;
        let local = op(
            world,
            Op::Div,
            &op(world, Op::Div, &root, &text(".hermes")).await?,
            &text("bin"),
        )
        .await?;
        let python = {
            let first_1 = world
                .call(
                    &store_python,
                    "__call__",
                    Args::new([world
                        .call(
                            &store_root,
                            "__call__",
                            Args::new([root.clone()])
                                .with("honor_runtime_override", Val::Bool(false)),
                        )
                        .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("python3")
            }
        };
        let who = if world
            .is_true(&world.call(&account, "isdigit", Args::default()).await?)
            .await?
        {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("#");
                shown_2 += &shown(world, &account, ' ', "").await?;
                Val::from(shown_2)
            }
        } else {
            account.clone()
        };
        let command = call(
            world,
            "shlex:join",
            Args::new([Val::tuple([
                text("sudo"),
                text("-u"),
                who.clone(),
                text("--"),
                call(world, "builtins:str", Args::new([python.clone()])).await?,
                text("-I"),
                call(
                    world,
                    "builtins:str",
                    Args::new([op(
                        world,
                        Op::Div,
                        &op(world, Op::Div, &root, &text("hermes_cli")).await?,
                        &text("_launchers.py"),
                    )
                    .await?]),
                )
                .await?,
                call(world, "builtins:str", Args::new([local.clone()])).await?,
            ])]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &local, &text("hermes")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("Not publishing the gateway launcher into ");
                        shown_3 += &shown(world, &local, ' ', "").await?;
                        shown_3.push_str(", which ");
                        shown_3 += &shown(world, &account, ' ', "").await?;
                        shown_3.push_str(" can change. Run `");
                        shown_3 += &shown(world, &command, ' ', "").await?;
                        shown_3.push_str("`, then retry.");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("  ⚠ Not refreshing the gateway launcher in ");
                shown_4 += &shown(world, &local, ' ', "").await?;
                shown_4.push_str(", which ");
                shown_4 += &shown(world, &account, ' ', "").await?;
                shown_4.push_str(" can change. To refresh it, run `");
                shown_4 += &shown(world, &command, ' ', "").await?;
                shown_4.push_str("`.");
                Val::from(shown_4)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_writes:refuse_unknown_unit_account`
fn refuse_unknown_unit_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_service_writes:unit_service_user",
                Args::new([unit_path.clone()]),
            )
            .await?,
        )
        .await?;
        let readable = part_1;
        let hint = part_2;
        if world.is_true(&readable).await? {
            return Ok(Val::Bool(false));
        }
        let named = if world.is_true(&hint).await?
            && world
                .is_true(
                    &call(
                        world,
                        "re:fullmatch",
                        Args::new([text("[A-Za-z_][A-Za-z0-9_.-]*\\$?"), hint.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            hint.clone()
        } else {
            Val::None
        };
        let prefix = call(
            world,
            "hermes_cli.gateway_service_writes:repair_command_prefix",
            Args::new([unit_path.clone()]),
        )
        .await?;
        if prefix.is_none() {
            call(world, "builtins:print", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("✗ Not rewriting ");
shown_3 += &shown(world, &unit_path, ' ', "").await?;
shown_3.push_str(": unknown service account. Select this unit's original home before reinstalling with --system --force --run-as-user <account>.");
Val::from(shown_3) }])).await?;
            return Ok(Val::Bool(true));
        }
        call(world, "builtins:print", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("✗ Not rewriting ");
shown_4 += &shown(world, &unit_path, ' ', "").await?;
shown_4.push_str(": its [Service] User= or DynamicUser= could not be read, so the account it runs as is unknown. Fix that line, or reinstall the unit for its account:\n  ");
shown_4 += &shown(world, &prefix, ' ', "").await?;
shown_4.push_str(" hermes gateway install --system --force --run-as-user ");
shown_4 += &shown(world, &if world.is_true(&named).await? { call(world, "shlex:quote", Args::new([named.clone()])).await? } else { text("<account>") }, ' ', "").await?;
Val::from(shown_4) }])).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway_service_writes:account_to_regenerate`
fn account_to_regenerate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_service_writes:refuse_unknown_unit_account",
                    Args::new([unit_path.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut resolved = Val::None;
        if !{
            resolved = call(
                world,
                "hermes_cli.gateway_service_writes:resolved_unit_account",
                Args::new([unit_path.clone()]),
            )
            .await?;
            resolved.clone()
        }
        .is_none()
        {
            return item(world, &resolved, &Val::Int(0)).await;
        }
        let account = call(
            world,
            "hermes_cli.gateway_service_writes:installed_unit_account",
            Args::new([unit_path.clone()]),
        )
        .await?;
        let missing = if world.is_true(&account).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_service_writes:account_ids",
                        Args::new([account.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            text("primary group has no group entry")
        } else {
            text("has no account")
        };
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  ⚠ Not rewriting ");
                shown_1 += &shown(world, &unit_path, ' ', "").await?;
                shown_1.push_str(": its User= (");
                shown_1 += &shown(world, &account, ' ', "").await?;
                shown_1.push_str(") ");
                shown_1 += &shown(world, &missing, ' ', "").await?;
                shown_1.push_str(" on this host, so it is left as installed.");
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_writes:require_known_unit_account`
fn require_known_unit_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let system = locals.take("system");
        if world.is_true(&system).await?
            && (call(
                world,
                "hermes_cli.gateway_service_writes:account_to_regenerate",
                Args::new([unit_path.clone()]),
            )
            .await?
            .is_none())
        {
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_service_writes:write_account_here",
        write_account_here
    ),
    code!(
        "hermes_cli.gateway_service_writes:settings_read_only",
        settings_read_only
    ),
    code!(
        "hermes_cli.gateway_service_writes:timeout_config",
        timeout_config
    ),
    code!(
        "hermes_cli.gateway_service_writes:api_server_config",
        api_server_config
    ),
    code!("hermes_cli.gateway_service_writes:skips_write", skips_write),
    code!(
        "hermes_cli.gateway_service_writes:running_gateway_pid",
        running_gateway_pid
    ),
    code!(
        "hermes_cli.gateway_service_writes:refuse_unconfirmed_stop",
        refuse_unconfirmed_stop
    ),
    code!(
        "hermes_cli.gateway_service_writes:account_groups",
        account_groups
    ),
    code!(
        "hermes_cli.gateway_service_writes:launcher_root",
        launcher_root
    ),
    code!(
        "hermes_cli.gateway_service_writes:open_launcher_dirs",
        open_launcher_dirs
    ),
    code!(
        "hermes_cli.gateway_service_writes:_checked_route",
        checked_route
    ),
    code!(
        "hermes_cli.gateway_service_writes:keep_account_launcher",
        keep_account_launcher
    ),
    code!(
        "hermes_cli.gateway_service_writes:refuse_unknown_unit_account",
        refuse_unknown_unit_account
    ),
    code!(
        "hermes_cli.gateway_service_writes:account_to_regenerate",
        account_to_regenerate
    ),
    code!(
        "hermes_cli.gateway_service_writes:require_known_unit_account",
        require_known_unit_account
    ),
];
