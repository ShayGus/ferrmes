//! `hermes_cli.dashboard_procs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.dashboard_procs:_empty_result`
fn empty_result(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("matched"), list(vec![]));
            new_1.put(text("killed"), list(vec![]));
            new_1.put(text("failed"), list(vec![]));
            new_1.done()
        })
    })
}

/// `hermes_cli.dashboard_procs:_append_row`
fn append_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let pid_text = locals.take("pid_text");
        let command = locals.take("command");
        let mut done_1 = block(async {
            world
                .call(
                    &rows,
                    "append",
                    Args::new([Val::tuple([
                        call(world, "builtins:int", Args::new([pid_text.clone()])).await?,
                        command.clone(),
                    ])]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_iter_process_table`
fn iter_process_table(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = list(vec![]);
        let mut result = Val::None;
        let mut line = Val::None;
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let bounded_probe_run = world
                .look_up("hermes_cli._subprocess_compat:bounded_probe_run")
                .await?;
            result = world
                .call(
                    &bounded_probe_run,
                    "__call__",
                    Args::new([list(vec![
                        text("wmic"),
                        text("process"),
                        text("get"),
                        text("ProcessId,CommandLine"),
                        text("/FORMAT:LIST"),
                    ])])
                    .with("timeout", Val::Int(10))
                    .with("errors", text("ignore")),
                )
                .await?;
            if result.is_none()
                || (!equal(
                    world,
                    &world.get(&result, "returncode").await?,
                    &Val::Int(0),
                )
                .await?)
                || (world.get(&result, "stdout").await?.is_none())
            {
                return Ok(rows.clone());
            }
            let mut current_cmd = text("");
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&result, "stdout").await?,
                        "split",
                        Args::new([text("\n")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                line = thing_2;
                line = world.call(&line, "strip", Args::default()).await?;
                if world
                    .is_true(
                        &world
                            .call(&line, "startswith", Args::new([text("CommandLine=")]))
                            .await?,
                    )
                    .await?
                {
                    current_cmd = item(
                        world,
                        &line,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([text("CommandLine=")])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?;
                } else if world
                    .is_true(
                        &world
                            .call(&line, "startswith", Args::new([text("ProcessId=")]))
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "hermes_cli.dashboard_procs:_append_row",
                        Args::new([
                            rows.clone(),
                            item(
                                world,
                                &line,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([text("ProcessId=")]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            current_cmd.clone(),
                        ]),
                    )
                    .await?;
                }
            }
            return Ok(rows.clone());
        }
        result = call(
            world,
            "subprocess:run",
            Args::new([list(vec![
                text("ps"),
                text("-A"),
                text("-o"),
                text("pid=,command="),
            ])])
            .with("timeout", Val::Int(10))
            .all_named(
                &world
                    .look_up("hermes_cli.dashboard_procs:_PS_RUN_KWARGS")
                    .await?,
                world,
            )
            .await?
            .with("check", Val::Bool(false)),
        )
        .await?;
        if equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([result.clone(), text("stdout"), text("")]),
                        )
                        .await?,
                        "split",
                        Args::new([text("\n")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                line = thing_4;
                let parts = world
                    .call(
                        &world.call(&line, "strip", Args::default()).await?,
                        "split",
                        Args::new([Val::None, Val::Int(1)]),
                    )
                    .await?;
                if (equal(
                    world,
                    &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    &Val::Int(2),
                )
                .await?)
                    && (!contains(world, &line, &text("grep")).await?)
                {
                    call(
                        world,
                        "hermes_cli.dashboard_procs:_append_row",
                        Args::new([
                            rows.clone(),
                            item(world, &parts, &Val::Int(0)).await?,
                            item(world, &parts, &Val::Int(1)).await?,
                        ]),
                    )
                    .await?;
                }
            }
        }
        Ok(rows.clone())
    })
}

/// `hermes_cli.dashboard_procs:_scan_dashboard_processes`
fn scan_dashboard_processes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exclude_pids = locals.take("exclude_pids");
        let skip = set(world, {
            let mut all_1 = Vec::new();
            all_1.push(call(world, "os:getpid", Args::default()).await?);
            all_1.extend(
                world
                    .items(&{
                        let first_2 = exclude_pids.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::tuple([])
                        }
                    })
                    .await?,
            );
            all_1
        })
        .await?;
        let hermes_holder_subcommand = world
            .look_up("hermes_cli.update_cmd_windows:_hermes_holder_subcommand")
            .await?;
        let mut found = Val::None;
        let mut done_3 = block(async {
            found = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_iter_process_table",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let pid_2 = part_7;
                    let cmd = part_8;
                    if !((!contains(world, &skip, &pid_2).await?)
                        && (contains(
                            world,
                            &Val::tuple([text("dashboard"), text("serve")]),
                            &world
                                .call(
                                    &hermes_holder_subcommand,
                                    "__call__",
                                    Args::new([cmd.clone()]),
                                )
                                .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_4.push(Val::tuple([pid_2.clone(), cmd.clone()]));
                }
                all_4
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_3 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let scope_10 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_10).await?;
        let done_11 = block(async {
            let ledger_entries = world
                .look_up("hermes_cli.process_identity:ledger_entries")
                .await?;
            let seen = op(
                world,
                Op::Or,
                &set(world, {
                    let mut all_12 = Vec::new();
                    let mut each_13 = Each::of(world, &found).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let [part_15, part_16] = unpack(world, &thing_14).await?;
                        let pid_2 = part_15;
                        let _unused = part_16;
                        all_12.push(pid_2.clone());
                    }
                    all_12
                })
                .await?,
                &skip,
            )
            .await?;
            let mut each_17 = Each::of(
                world,
                &world
                    .call(&ledger_entries, "__call__", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let entry = thing_18;
                let pid = world.call(&entry, "get", Args::new([text("pid")])).await?;
                if (contains(
                    world,
                    &Val::tuple([text("serve"), text("dashboard")]),
                    &world
                        .call(&entry, "get", Args::new([text("purpose")]))
                        .await?,
                )
                .await?)
                    && world
                        .is_instance(&pid, &world.name("builtins:int")?)
                        .await?
                    && (!contains(world, &seen, &pid).await?)
                {
                    world
                        .call(
                            &found,
                            "append",
                            Args::new([Val::tuple([
                                pid.clone(),
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_19 = world
                                            .call(&entry, "get", Args::new([text("argv")]))
                                            .await?;
                                        if world.is_true(&first_19).await? {
                                            first_19
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                            ])]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_10, done_11).await?;
        Ok(found.clone())
    })
}

/// `hermes_cli.dashboard_procs:_ledger_serve_binds`
fn ledger_serve_binds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let binds = NewDict::default().done();
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let ledger_entries = world
                .look_up("hermes_cli.process_identity:ledger_entries")
                .await?;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(&ledger_entries, "__call__", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                let [part_5, part_6] = unpack(
                    world,
                    &Val::tuple([
                        world.call(&entry, "get", Args::new([text("pid")])).await?,
                        world.call(&entry, "get", Args::new([text("port")])).await?,
                    ]),
                )
                .await?;
                let pid = part_5;
                let port = part_6;
                if (contains(
                    world,
                    &Val::tuple([text("serve"), text("dashboard")]),
                    &world
                        .call(&entry, "get", Args::new([text("purpose")]))
                        .await?,
                )
                .await?)
                    && world
                        .is_instance(&pid, &world.name("builtins:int")?)
                        .await?
                    && world
                        .is_instance(&port, &world.name("builtins:int")?)
                        .await?
                    && (ordered(world, &port, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                {
                    put_item(
                        world,
                        &binds,
                        &pid,
                        Val::tuple([
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_7 = world
                                        .call(&entry, "get", Args::new([text("host")]))
                                        .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            port.clone(),
                        ]),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(binds.clone())
    })
}

/// `hermes_cli.dashboard_procs:_pid_environ`
fn pid_environ(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:dict",
                    Args::new([world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([pid.clone()]))
                                .await?,
                            "environ",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut raw = Val::None;
        let mut done_3 = block(async {
            raw = world
                .call(
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:Path",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("/proc/");
                            shown_4 += &shown(world, &pid, ' ', "").await?;
                            shown_4.push_str("/environ");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                    "read_bytes",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let env = NewDict::default().done();
        let mut each_6 = Each::of(
            world,
            &world
                .call(&raw, "split", Args::new([Val::from(vec![0])]))
                .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let part = thing_7;
            let [part_8, part_9, part_10] = unpack(
                world,
                &world
                    .call(&part, "partition", Args::new([Val::from(vec![61])]))
                    .await?,
            )
            .await?;
            let key = part_8;
            let sep = part_9;
            let value = part_10;
            if world.is_true(&sep).await? {
                let new_11 = world
                    .call(
                        &value,
                        "decode",
                        Args::new([text("utf-8")]).with("errors", text("replace")),
                    )
                    .await?;
                put_item(
                    world,
                    &env,
                    &world
                        .call(
                            &key,
                            "decode",
                            Args::new([text("utf-8")]).with("errors", text("replace")),
                        )
                        .await?,
                    new_11,
                )
                .await?;
            }
        }
        Ok(env.clone())
    })
}

/// `hermes_cli.dashboard_procs:_pid_passwd_home`
fn pid_passwd_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut uid = Val::None;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let psutil = world.look_up("psutil").await?;
            uid = world
                .get(
                    &world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([pid.clone()]))
                                .await?,
                            "uids",
                            Args::default(),
                        )
                        .await?,
                    "real",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if uid.is_none() {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                uid = world
                    .get(
                        &call(
                            world,
                            "os:stat",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("/proc/");
                                shown_5 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                        "st_uid",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
        }
        if uid.is_none() {
            return Ok(Val::None);
        }
        let scope_6 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            let pwd = world.look_up("pwd").await?;
            return Ok(Flow::Return({
                let first_8 = world
                    .get(
                        &world
                            .call(&pwd, "getpwuid", Args::new([uid.clone()]))
                            .await?,
                        "pw_dir",
                    )
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    Val::None
                }
            }));
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_discovery_argv`
fn discovery_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let dashboard_cmdline_for_pid = world
            .look_up("hermes_cli.main_dashboard:_dashboard_cmdline_for_pid")
            .await?;
        world
            .call(
                &dashboard_cmdline_for_pid,
                "__call__",
                Args::new([pid.clone()]),
            )
            .await
    })
}

/// `hermes_cli.dashboard_procs:_hermes_home_for_pid`
fn hermes_home_for_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let require_launch_identity = locals.take("require_launch_identity");
        let argv_reader = locals.take("argv_reader");
        let env = call(
            world,
            "hermes_cli.dashboard_procs:_pid_environ",
            Args::new([pid.clone()]),
        )
        .await?;
        if env.is_none() {
            return Ok(Val::None);
        }
        let get_active_profile = world
            .look_up("hermes_cli.profiles:get_active_profile")
            .await?;
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let profile_root_for_env_home = world
            .look_up("hermes_cli.profiles:profile_root_for_env_home")
            .await?;
        let profile_layout_root = world
            .look_up("hermes_constants:profile_layout_root")
            .await?;
        let mut argv = world
            .call(&argv_reader, "__call__", Args::new([pid.clone()]))
            .await?;
        if world.is_true(&require_launch_identity).await? && argv.is_none() {
            let psutil = world.look_up("psutil").await?;
            argv = world
                .call(
                    &world
                        .call(&psutil, "Process", Args::new([pid.clone()]))
                        .await?,
                    "cmdline",
                    Args::default(),
                )
                .await?;
        }
        if world.is_true(&require_launch_identity).await? && !world.is_true(&argv).await? {
            return Ok(Val::None);
        }
        argv = {
            let first_1 = argv.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        let env_home = world
            .call(
                &world
                    .call(&env, "get", Args::new([text("HERMES_HOME"), text("")]))
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let mut profile = call(
            world,
            "hermes_cli.dashboard_procs:_profile_flag_value",
            Args::new([argv.clone()]),
        )
        .await?;
        if world.is_true(&require_launch_identity).await? {
            let anchor =
                if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                    {
                        let first_2 = world
                            .call(&env, "get", Args::new([text("LOCALAPPDATA")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world
                                .call(&env, "get", Args::new([text("USERPROFILE")]))
                                .await?
                        }
                    }
                } else {
                    world.call(&env, "get", Args::new([text("HOME")])).await?
                };
            if world.is_true(&env_home).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.dashboard_procs:Path",
                                    Args::new([env_home.clone()]),
                                )
                                .await?,
                                "is_absolute",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::None);
            }
            if !world.is_true(&env_home).await?
                && (!world.is_true(&anchor).await?
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.dashboard_procs:Path",
                                        Args::new([anchor.clone()]),
                                    )
                                    .await?,
                                    "is_absolute",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?))
            {
                return Ok(Val::None);
            }
        }
        if profile.is_none()
            && world.is_true(&env_home).await?
            && ((!equal(
                world,
                &world
                    .call(
                        &profile_layout_root,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.dashboard_procs:Path",
                            Args::new([env_home.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                &call(
                    world,
                    "hermes_cli.dashboard_procs:Path",
                    Args::new([env_home.clone()]),
                )
                .await?,
            )
            .await?)
                || (equal(
                    world,
                    &world
                        .call(&env, "get", Args::new([text("HERMES_UPDATE_POST_SWAP")]))
                        .await?,
                    &text("1"),
                )
                .await?))
        {
            return Ok(env_home.clone());
        }
        let mut default_home = Val::None;
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let local_appdata = world
                .call(
                    &world
                        .call(&env, "get", Args::new([text("LOCALAPPDATA"), text("")]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            let base = if world.is_true(&local_appdata).await? {
                call(
                    world,
                    "hermes_cli.dashboard_procs:Path",
                    Args::new([local_appdata.clone()]),
                )
                .await?
            } else {
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_cli.dashboard_procs:Path",
                            Args::new([{
                                let first_3 = world
                                    .call(&env, "get", Args::new([text("USERPROFILE")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    world
                                        .call(
                                            &world
                                                .look_up("hermes_cli.dashboard_procs:Path")
                                                .await?,
                                            "home",
                                            Args::default(),
                                        )
                                        .await?
                                }
                            }]),
                        )
                        .await?,
                        &text("AppData"),
                    )
                    .await?,
                    &text("Local"),
                )
                .await?
            };
            default_home = op(world, Op::Div, &base, &text("hermes")).await?;
        } else {
            default_home = op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.dashboard_procs:Path",
                    Args::new([{
                        let first_5 = world.call(&env, "get", Args::new([text("HOME")])).await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            {
                                let first_4 = call(
                                    world,
                                    "hermes_cli.dashboard_procs:_pid_passwd_home",
                                    Args::new([pid.clone()]),
                                )
                                .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    world
                                        .call(
                                            &world
                                                .look_up("hermes_cli.dashboard_procs:Path")
                                                .await?,
                                            "home",
                                            Args::default(),
                                        )
                                        .await?
                                }
                            }
                        }
                    }]),
                )
                .await?,
                &text(".hermes"),
            )
            .await?;
        }
        let root = world
            .call(
                &profile_root_for_env_home,
                "__call__",
                Args::new([env_home.clone(), default_home.clone()]),
            )
            .await?;
        let fixed_identity = {
            let first_6 = Val::Bool({
                let mut found_7 = false;
                let mut each_9 = Each::of(
                    world,
                    &Val::tuple([
                        text("HERMES_SUPERVISED_CHILD"),
                        text("HERMES_S6_SUPERVISED_CHILD"),
                        text("HERMES_GATEWAY_EXTERNAL_SUPERVISOR"),
                        text("HERMES_GATEWAY_PROFILE_PIN"),
                    ]),
                )
                .await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let k = thing_10;
                    if world
                        .is_true(&world.call(&env, "get", Args::new([k.clone()])).await?)
                        .await?
                    {
                        found_7 = true;
                        break 'search_8;
                    }
                }
                found_7
            });
            if world.is_true(&first_6).await? {
                first_6
            } else {
                call(
                    world,
                    "hermes_cli.dashboard_procs:is_desktop_ssh_backend_argv",
                    Args::new([argv.clone()]),
                )
                .await?
            }
        };
        if profile.is_none() && !world.is_true(&fixed_identity).await? {
            if world.is_true(&require_launch_identity).await? {
                return Ok(Val::None);
            }
            profile = world
                .call(&get_active_profile, "__call__", Args::new([root.clone()]))
                .await?;
        }
        let canon = if world.is_true(&profile).await? {
            world
                .call(
                    &normalize_profile_name,
                    "__call__",
                    Args::new([profile.clone()]),
                )
                .await?
        } else {
            text("default")
        };
        Ok(if equal(world, &canon, &text("default")).await? {
            call(world, "builtins:str", Args::new([root.clone()])).await?
        } else {
            call(
                world,
                "builtins:str",
                Args::new([op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &root, &text("profiles")).await?,
                    &canon,
                )
                .await?]),
            )
            .await?
        })
    })
}

/// `hermes_cli.dashboard_procs:_dashboard_subcommand_index`
fn dashboard_subcommand_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let tok = part_6;
                if !(contains(world, &Val::tuple([text("serve"), text("dashboard")]), &tok).await?)
                {
                    continue;
                }
                found_1 = Some(i.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.dashboard_procs:_profile_flag_value`
fn profile_flag_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let tok = part_4;
            if (contains(world, &Val::tuple([text("--profile"), text("-p")]), &tok).await?)
                && (ordered(
                    world,
                    &op(world, Op::Add, &i, &Val::Int(1)).await?,
                    &call(world, "builtins:len", Args::new([argv.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return call(
                    world,
                    "builtins:str",
                    Args::new([
                        item(world, &argv, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?,
                    ]),
                )
                .await;
            }
            if world
                .is_true(
                    &world
                        .call(&tok, "startswith", Args::new([text("--profile=")]))
                        .await?,
                )
                .await?
            {
                return item(
                    world,
                    &world
                        .call(&tok, "split", Args::new([text("="), Val::Int(1)]))
                        .await?,
                    &Val::Int(1),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_is_ephemeral_port_zero_backend`
fn is_ephemeral_port_zero_backend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        if call(
            world,
            "hermes_cli.dashboard_procs:_dashboard_subcommand_index",
            Args::new([argv.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let tok = part_6;
                if ((equal(world, &tok, &text("--port")).await?)
                    && (ordered(
                        world,
                        &op(world, Op::Add, &i, &Val::Int(1)).await?,
                        &call(world, "builtins:len", Args::new([argv.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                    && (equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(
                                world,
                                &argv,
                                &op(world, Op::Add, &i, &Val::Int(1)).await?,
                            )
                            .await?]),
                        )
                        .await?,
                        &text("0"),
                    )
                    .await?))
                    || (world
                        .is_true(
                            &world
                                .call(&tok, "startswith", Args::new([text("--port=")]))
                                .await?,
                        )
                        .await?
                        && (equal(
                            world,
                            &world
                                .call(
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &tok,
                                                "split",
                                                Args::new([text("="), Val::Int(1)]),
                                            )
                                            .await?,
                                        &Val::Int(1),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            &text("0"),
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

/// `hermes_cli.dashboard_procs:_normalize_dashboard_cmdline`
fn normalize_dashboard_cmdline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let idx = call(
            world,
            "hermes_cli.dashboard_procs:_dashboard_subcommand_index",
            Args::new([argv.clone()]),
        )
        .await?;
        if idx.is_none() {
            return call(world, "builtins:tuple", Args::new([argv.clone()])).await;
        }
        let prefix = list(vec![]);
        let mut i = Val::Int(0);
        while ordered(world, &i, &idx, std::cmp::Ordering::is_lt).await? {
            let tok = item(world, &argv, &i).await?;
            if (contains(world, &Val::tuple([text("--profile"), text("-p")]), &tok).await?)
                && (ordered(
                    world,
                    &op(world, Op::Add, &i, &Val::Int(1)).await?,
                    &idx,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                world
                    .call(
                        &prefix,
                        "extend",
                        Args::new([list(vec![
                            tok.clone(),
                            item(world, &argv, &op(world, Op::Add, &i, &Val::Int(1)).await?)
                                .await?,
                        ])]),
                    )
                    .await?;
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&tok, "startswith", Args::new([text("--profile=")]))
                        .await?,
                )
                .await?
            {
                world
                    .call(&prefix, "append", Args::new([tok.clone()]))
                    .await?;
            }
            i = change(world, Op::Add, &i, &Val::Int(1)).await?;
        }
        call(
            world,
            "builtins:tuple",
            Args::new([op(
                world,
                Op::Add,
                &prefix,
                &call(
                    world,
                    "builtins:list",
                    Args::new([item(
                        world,
                        &argv,
                        &slice(world, idx.clone(), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.dashboard_procs:_resolved_home`
fn resolved_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.dashboard_procs:Path",
                            Args::new([home.clone()]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.dashboard_procs:Path",
                            Args::new([home.clone()]),
                        )
                        .await?,
                    ));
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

/// `hermes_cli.dashboard_procs:_normalized_home_for_compare`
fn normalized_home_for_compare(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "hermes_cli.dashboard_procs:_resolved_home",
                    Args::new([home.clone()]),
                )
                .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.dashboard_procs:_pids_owned_by_hermes_home`
fn pids_owned_by_hermes_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let home = locals.take("home");
        let target = call(
            world,
            "hermes_cli.dashboard_procs:_normalized_home_for_compare",
            Args::new([home.clone()]),
        )
        .await?;
        let mut pid_home = Val::None;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &pids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pid = thing_3;
                if !(world
                    .is_true(&{
                        pid_home = call(
                            world,
                            "hermes_cli.dashboard_procs:_hermes_home_for_pid",
                            Args::new([pid.clone()]),
                        )
                        .await?;
                        pid_home.clone()
                    })
                    .await?
                    && (equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.dashboard_procs:_normalized_home_for_compare",
                            Args::new([pid_home.clone()]),
                        )
                        .await?,
                        &target,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(pid.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.dashboard_procs:_profile_key_for_respawn`
fn profile_key_for_respawn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let hermes_home = locals.take("hermes_home");
        if world.is_true(&hermes_home).await? {
            let parts = world
                .get(
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_resolved_home",
                        Args::new([hermes_home.clone()]),
                    )
                    .await?,
                    "parts",
                )
                .await?;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_ge,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &parts, &Val::Int(-2)).await?,
                    &text("profiles"),
                )
                .await?)
                && world
                    .is_true(&item(world, &parts, &Val::Int(-1)).await?)
                    .await?
            {
                return Ok({
                    let mut shown_1 = String::new();
                    shown_1.push_str("profile:");
                    shown_1 +=
                        &shown(world, &item(world, &parts, &Val::Int(-1)).await?, ' ', "").await?;
                    Val::from(shown_1)
                });
            }
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("home:");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_normalized_home_for_compare",
                        Args::new([hermes_home.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
        }
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("profile:");
            shown_3 += &shown(
                world,
                &{
                    let first_4 = call(
                        world,
                        "hermes_cli.dashboard_procs:_profile_flag_value",
                        Args::new([argv.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("default")
                    }
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.dashboard_procs:_filter_dashboard_respawn_candidates`
fn filter_dashboard_respawn_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidates = locals.take("candidates");
        let mut own_home = locals.take("own_home");
        if own_home.is_none() {
            let mut done_1 = block(async {
                let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
                own_home = call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        own_home = text("");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        let own_key = if world.is_true(&own_home).await? {
            call(
                world,
                "hermes_cli.dashboard_procs:_normalized_home_for_compare",
                Args::new([own_home.clone()]),
            )
            .await?
        } else {
            text("")
        };
        let selected = list(vec![]);
        let seen_cmdlines = call(world, "builtins:set", Args::default()).await?;
        let seen_profiles = call(world, "builtins:set", Args::default()).await?;
        let mut each_3 = Each::of(world, &candidates).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
            let _pid = part_5;
            let argv = part_6;
            let hermes_home = part_7;
            if !world.is_true(&argv).await?
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.dashboard_procs:_is_ephemeral_port_zero_backend",
                            Args::new([argv.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            if world.is_true(&own_key).await?
                && world.is_true(&hermes_home).await?
                && (!equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_normalized_home_for_compare",
                        Args::new([hermes_home.clone()]),
                    )
                    .await?,
                    &own_key,
                )
                .await?)
            {
                continue;
            }
            let norm = call(
                world,
                "hermes_cli.dashboard_procs:_normalize_dashboard_cmdline",
                Args::new([argv.clone()]),
            )
            .await?;
            let profile_key = call(
                world,
                "hermes_cli.dashboard_procs:_profile_key_for_respawn",
                Args::new([argv.clone(), hermes_home.clone()]),
            )
            .await?;
            if (contains(world, &seen_cmdlines, &norm).await?)
                || (contains(world, &seen_profiles, &profile_key).await?)
            {
                continue;
            }
            world
                .call(&seen_cmdlines, "add", Args::new([norm.clone()]))
                .await?;
            world
                .call(&seen_profiles, "add", Args::new([profile_key.clone()]))
                .await?;
            world
                .call(
                    &selected,
                    "append",
                    Args::new([call(world, "builtins:list", Args::new([argv.clone()])).await?]),
                )
                .await?;
        }
        Ok(selected.clone())
    })
}

/// `hermes_cli.dashboard_procs:_exclude_pids_from_env`
fn exclude_pids_from_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let out = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_DESKTOP_CHILD_PID"), text("")]),
                    )
                    .await?,
                    "split",
                    Args::new([text(",")]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let part = thing_2;
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:ValueError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &out,
                        "add",
                        Args::new([call(world, "builtins:int", Args::new([part.clone()])).await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.dashboard_procs:_process_listens_on`
fn process_listens_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let port = locals.take("port");
        let mut psutil = Val::None;
        let mut done_1 = block(async {
            psutil = world.look_up("psutil").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut connections = Val::None;
        let mut done_3 = block(async {
            connections = world
                .call(
                    &world
                        .call(&psutil, "Process", Args::new([pid.clone()]))
                        .await?,
                    "net_connections",
                    Args::default().with("kind", text("inet")),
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
                    world.get(&psutil, "Error").await?,
                    world.name("builtins:OSError")?,
                ]),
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool({
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &connections).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let c = thing_8;
                if (equal(
                    world,
                    &world.get(&c, "status").await?,
                    &world.get(&psutil, "CONN_LISTEN").await?,
                )
                .await?)
                    && world.is_true(&world.get(&c, "laddr").await?).await?
                    && (equal(world, &world.get(&c, "laddr.port").await?, &port).await?)
                {
                    found_5 = true;
                    break 'search_6;
                }
            }
            found_5
        }))
    })
}

/// `hermes_cli.dashboard_procs:_caller_ancestor_pids`
fn caller_ancestor_pids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return(
                set(world, {
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .call(
                                &world.call(&psutil, "Process", Args::default()).await?,
                                "parents",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let p = thing_4;
                        all_2.push(world.get(&p, "pid").await?);
                    }
                    all_2
                })
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let ancestors = call(world, "builtins:set", Args::default()).await?;
        let mut cur = call(world, "os:getpid", Args::default()).await?;
        let mut status_text = Val::None;
        let mut line = Val::None;
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(2048)])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let _unused = thing_7;
            let mut done_8 = block(async {
                status_text = world
                    .call(
                        &call(
                            world,
                            "hermes_cli.dashboard_procs:Path",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("/proc/");
                                shown_9 += &shown(world, &cur, ' ', "").await?;
                                shown_9.push_str("/status");
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                        "read_text",
                        Args::default()
                            .with("encoding", text("utf-8"))
                            .with("errors", text("replace")),
                    )
                    .await?;
                let mut each_10 = Each::of(
                    world,
                    &world
                        .call(&status_text, "splitlines", Args::default())
                        .await?,
                )
                .await?;
                let is_ended_13 = 'whole_12: {
                    while let Some(thing_11) = each_10.next(world).await? {
                        line = thing_11;
                        if world
                            .is_true(
                                &world
                                    .call(&line, "startswith", Args::new([text("PPid:")]))
                                    .await?,
                            )
                            .await?
                        {
                            cur = call(
                                world,
                                "builtins:int",
                                Args::new([item(
                                    world,
                                    &world.call(&line, "split", Args::default()).await?,
                                    &Val::Int(1),
                                )
                                .await?]),
                            )
                            .await?;
                            break 'whole_12 false;
                        }
                    }
                    true
                };
                if is_ended_13 {
                    return Ok(Flow::Return(ancestors.clone()));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_8 {
                let error_14 = error_14.clone();
                if takes(
                    world,
                    &error_14,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                        world.name("builtins:IndexError")?,
                    ]),
                )
                .await?
                {
                    done_8 = block(async {
                        return Ok(Flow::Return(ancestors.clone()));
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            if ordered(world, &cur, &Val::Int(1), std::cmp::Ordering::is_le).await? {
                return Ok(ancestors.clone());
            }
            world
                .call(&ancestors, "add", Args::new([cur.clone()]))
                .await?;
        }
        Ok(ancestors.clone())
    })
}

/// `hermes_cli.dashboard_procs:_argv_head_command`
fn argv_head_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            let argv = world
                .call(
                    &world
                        .call(&psutil, "Process", Args::new([pid.clone()]))
                        .await?,
                    "cmdline",
                    Args::default(),
                )
                .await?;
            if world.is_true(&argv).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "posixpath:basename",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &argv, &Val::Int(0)).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut raw = Val::None;
        let mut done_3 = block(async {
            raw = world
                .call(
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:Path",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("/proc/");
                            shown_4 += &shown(world, &pid, ' ', "").await?;
                            shown_4.push_str("/cmdline");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                    "read_bytes",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let head = world
            .call(
                &item(
                    world,
                    &world
                        .call(&raw, "split", Args::new([Val::from(vec![0]), Val::Int(1)]))
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                "decode",
                Args::new([text("utf-8"), text("replace")]),
            )
            .await?;
        Ok({
            let first_6 = item(
                world,
                &world
                    .call(&head, "rsplit", Args::new([text("/"), Val::Int(1)]))
                    .await?,
                &Val::Int(-1),
            )
            .await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.dashboard_procs:_is_caller_wrapper_shell`
fn is_caller_wrapper_shell(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let ancestors = locals.take("ancestors");
        if !contains(world, &ancestors, &pid).await? {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("hermes_cli.dashboard_procs:_WRAPPER_HEAD_COMMANDS")
                    .await?,
                &{
                    let first_1 = call(
                        world,
                        "hermes_cli.dashboard_procs:_argv_head_command",
                        Args::new([pid.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
            )
            .await?,
        ))
    })
}

/// `hermes_cli.dashboard_procs:_kill_pids_windows`
fn kill_pids_windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let killed = locals.take("killed");
        let failed = locals.take("failed");
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let pid_is_hermes = world
            .look_up("hermes_cli._subprocess_compat:pid_is_hermes")
            .await?;
        let windows_hide_flags = world
            .look_up("hermes_cli._subprocess_compat:windows_hide_flags")
            .await?;
        let pid_start_times = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &pids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pid_2 = thing_3;
                new_1.put(
                    pid_2.clone(),
                    world
                        .call(
                            &get_process_start_time,
                            "__call__",
                            Args::new([pid_2.clone()]),
                        )
                        .await?,
                );
            }
            new_1.done()
        };
        let mut expected_start_time = Val::None;
        let mut result = Val::None;
        let mut e = Val::None;
        let mut each_4 = Each::of(world, &pids).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let pid = thing_5;
            let mut done_6 = block(async {
                expected_start_time = world
                    .call(&pid_start_times, "get", Args::new([pid.clone()]))
                    .await?;
                if expected_start_time.is_none() {
                    world
                        .call(
                            &failed,
                            "append",
                            Args::new([Val::tuple([
                                pid.clone(),
                                text("could not verify process identity"),
                            ])]),
                        )
                        .await?;
                } else if !(world
                    .is_true(
                        &world
                            .call(
                                &pid_is_hermes,
                                "__call__",
                                Args::new([pid.clone()])
                                    .with("expected_start_time", expected_start_time.clone()),
                            )
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &failed,
                            "append",
                            Args::new([Val::tuple([
                                pid.clone(),
                                text("not hermes-owned or process identity changed"),
                            ])]),
                        )
                        .await?;
                } else {
                    result = call(
                        world,
                        "subprocess:run",
                        Args::new([list(vec![
                            text("taskkill"),
                            text("/PID"),
                            call(world, "builtins:str", Args::new([pid.clone()])).await?,
                            text("/F"),
                        ])])
                        .with("capture_output", Val::Bool(true))
                        .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                        .with("text", Val::Bool(true))
                        .with("encoding", text("utf-8"))
                        .with("errors", text("replace"))
                        .with("timeout", Val::Int(10))
                        .with(
                            "creationflags",
                            world
                                .call(&windows_hide_flags, "__call__", Args::default())
                                .await?,
                        )
                        .with("check", Val::Bool(false)),
                    )
                    .await?;
                    if equal(
                        world,
                        &world.get(&result, "returncode").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        world
                            .call(&killed, "append", Args::new([pid.clone()]))
                            .await?;
                    } else {
                        world
                            .call(
                                &failed,
                                "append",
                                Args::new([Val::tuple([
                                    pid.clone(),
                                    world
                                        .call(
                                            &{
                                                let first_8 = world.get(&result, "stderr").await?;
                                                if world.is_true(&first_8).await? {
                                                    first_8
                                                } else {
                                                    {
                                                        let first_7 =
                                                            world.get(&result, "stdout").await?;
                                                        if world.is_true(&first_7).await? {
                                                            first_7
                                                        } else {
                                                            text("")
                                                        }
                                                    }
                                                }
                                            },
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                ])]),
                            )
                            .await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_6 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &Val::tuple([
                        world.name("builtins:FileNotFoundError")?,
                        world.look_up("subprocess:TimeoutExpired").await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    e = Val::from(error_9.clone());
                    done_6 = block(async {
                        world
                            .call(
                                &failed,
                                "append",
                                Args::new([Val::tuple([
                                    pid.clone(),
                                    call(world, "builtins:str", Args::new([e.clone()])).await?,
                                ])]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_6?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_is_detached_session_leader`
fn is_detached_session_leader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let tty = locals.take("tty");
        if !contains(
            world,
            &world.look_up("hermes_cli.dashboard_procs:_NO_TTY").await?,
            &tty,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(world, "os:getsid", Args::new([pid.clone()])).await?,
                    &pid,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli.dashboard_procs:_posix_descendants`
fn posix_descendants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let roots = locals.take("roots");
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("ps"),
                    text("-A"),
                    text("-o"),
                    text("pid=,ppid=,tty="),
                ])])
                .with("timeout", Val::Int(10))
                .all_named(
                    &world
                        .look_up("hermes_cli.dashboard_procs:_PS_RUN_KWARGS")
                        .await?,
                    world,
                )
                .await?
                .with("check", Val::Bool(false)),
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
                    world.name("builtins:FileNotFoundError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let children = NewDict::default().done();
        let parent = NewDict::default().done();
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &{
                        let first_5 = world.get(&result, "stdout").await?;
                        if world.is_true(&first_5).await? {
                            first_5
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
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            let parts = world.call(&line, "split", Args::default()).await?;
            if (equal(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(3),
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &item(world, &parts, &Val::Int(0)).await?,
                                "isdigit",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &item(world, &parts, &Val::Int(1)).await?,
                                "isdigit",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &world
                            .call(
                                &children,
                                "setdefault",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:int",
                                        Args::new([item(world, &parts, &Val::Int(1)).await?]),
                                    )
                                    .await?,
                                    list(vec![]),
                                ]),
                            )
                            .await?,
                        "append",
                        Args::new([Val::tuple([
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &parts, &Val::Int(0)).await?]),
                            )
                            .await?,
                            item(world, &parts, &Val::Int(2)).await?,
                        ])]),
                    )
                    .await?;
                let new_6 = call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &parts, &Val::Int(1)).await?]),
                )
                .await?;
                put_item(
                    world,
                    &parent,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &parts, &Val::Int(0)).await?]),
                    )
                    .await?,
                    new_6,
                )
                .await?;
            }
        }
        let me = call(world, "os:getpid", Args::default()).await?;
        let ancestors = call(world, "builtins:set", Args::default()).await?;
        let mut cur = me.clone();
        while (ordered(
            world,
            &{
                cur = world
                    .call(&parent, "get", Args::new([cur.clone(), Val::Int(0)]))
                    .await?;
                cur.clone()
            },
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && (!contains(world, &ancestors, &cur).await?)
        {
            world
                .call(&ancestors, "add", Args::new([cur.clone()]))
                .await?;
        }
        let found = NewDict::default().done();
        let pending = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &roots).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let root_2 = thing_9;
                all_7.push(Val::tuple([root_2.clone(), root_2.clone()]));
            }
            all_7
        });
        let mut pid = Val::None;
        let mut tty = Val::None;
        while world.is_true(&pending).await? {
            let [part_10, part_11] =
                unpack(world, &world.call(&pending, "pop", Args::default()).await?).await?;
            let root = part_10;
            cur = part_11;
            let mut each_12 = Each::of(
                world,
                &world
                    .call(&children, "get", Args::new([cur.clone(), Val::tuple([])]))
                    .await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                pid = part_14;
                tty = part_15;
                if (contains(world, &found, &pid).await?)
                    || (contains(world, &roots, &pid).await?)
                    || (equal(world, &pid, &me).await?)
                    || world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.dashboard_procs:_is_detached_session_leader",
                                Args::new([pid.clone(), tty.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    continue;
                }
                if !contains(world, &ancestors, &pid).await? {
                    put_item(
                        world,
                        &found,
                        &pid,
                        Val::tuple([
                            root.clone(),
                            world
                                .call(
                                    &get_process_start_time,
                                    "__call__",
                                    Args::new([pid.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                }
                world
                    .call(
                        &pending,
                        "append",
                        Args::new([Val::tuple([root.clone(), pid.clone()])]),
                    )
                    .await?;
            }
        }
        Ok(found.clone())
    })
}

/// `hermes_cli.dashboard_procs:_wait_gone`
fn wait_gone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let seconds = locals.take("seconds");
        let time = world.look_up("time").await?;
        let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
        let deadline = op(
            world,
            Op::Add,
            &world.call(&time, "monotonic", Args::default()).await?,
            &seconds,
        )
        .await?;
        let mut alive = call(world, "builtins:list", Args::new([pids.clone()])).await?;
        while world.is_true(&alive).await?
            && (ordered(
                world,
                &world.call(&time, "monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            world
                .call(&time, "sleep", Args::new([Val::Float(0.1)]))
                .await?;
            alive = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &alive).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let p = thing_3;
                    if !(world
                        .is_true(
                            &world
                                .call(&pid_exists, "__call__", Args::new([p.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(p.clone());
                }
                all_1
            });
        }
        Ok(alive.clone())
    })
}

/// `hermes_cli.dashboard_procs:_kill_pids_posix`
fn kill_pids_posix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let killed = locals.shared("killed");
        let failed = locals.shared("failed");
        let signal = Shared::of(world.look_up("signal").await?);
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let descendants = call(
            world,
            "hermes_cli.dashboard_procs:_posix_descendants",
            Args::new([pids.clone()]),
        )
        .await?;
        let send = world.closure(
            "hermes_cli.dashboard_procs:_kill_pids_posix.<locals>._send",
            &[],
            kill_pids_posix_send,
            vec![
                Param {
                    name: "pid",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "sig",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("_signal", &signal),
                ("failed", &failed),
                ("killed", &killed),
            ],
        );
        let mut pid = Val::None;
        let mut each_1 = Each::of(world, &pids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            pid = thing_2;
            world
                .call(
                    &send,
                    "__call__",
                    Args::new([pid.clone(), world.get(&signal.get(), "SIGTERM").await?]),
                )
                .await?;
        }
        let pending = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &pids).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let p = thing_5;
                if !((!contains(world, &killed.get(), &p).await?)
                    && (!contains(
                        world,
                        &set(world, {
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(world, &failed.get()).await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let f = thing_8;
                                all_6.push(item(world, &f, &Val::Int(0)).await?);
                            }
                            all_6
                        })
                        .await?,
                        &p,
                    )
                    .await?))
                {
                    continue;
                }
                all_3.push(p.clone());
            }
            all_3
        });
        let alive = call(
            world,
            "hermes_cli.dashboard_procs:_wait_gone",
            Args::new([
                pending.clone(),
                world
                    .look_up("hermes_cli.dashboard_procs:_POSIX_TERM_GRACE_SECONDS")
                    .await?,
            ]),
        )
        .await?;
        world
            .call(
                &killed.get(),
                "extend",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &pending).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let p = thing_11;
                        if !(!contains(world, &alive, &p).await?) {
                            continue;
                        }
                        all_9.push(p.clone());
                    }
                    all_9
                })]),
            )
            .await?;
        let mut each_12 = Each::of(world, &alive).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            pid = thing_13;
            world
                .call(
                    &send,
                    "__call__",
                    Args::new([pid.clone(), world.get(&signal.get(), "SIGKILL").await?]),
                )
                .await?;
        }
        let mut survivors = list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(
                world,
                &world.call(&descendants, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let [part_17, part_18] = unpack(world, &thing_16).await?;
                let p = part_17;
                let [part_19, part_20] = unpack(world, &part_18).await?;
                let _root = part_19;
                let start = part_20;
                if !(!start.is_none()
                    && (equal(
                        world,
                        &world
                            .call(&get_process_start_time, "__call__", Args::new([p.clone()]))
                            .await?,
                        &start,
                    )
                    .await?))
                {
                    continue;
                }
                all_14.push(p.clone());
            }
            all_14
        });
        let mut each_21 = Each::of(
            world,
            &Val::tuple([
                world.get(&signal.get(), "SIGTERM").await?,
                world.get(&signal.get(), "SIGKILL").await?,
            ]),
        )
        .await?;
        while let Some(thing_22) = each_21.next(world).await? {
            let sig = thing_22;
            let mut each_23 = Each::of(world, &survivors).await?;
            while let Some(thing_24) = each_23.next(world).await? {
                pid = thing_24;
                let scope_25 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_25).await?;
                let done_26 = block(async {
                    call(world, "os:kill", Args::new([pid.clone(), sig.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_25, done_26).await?;
            }
            survivors = call(
                world,
                "hermes_cli.dashboard_procs:_wait_gone",
                Args::new([
                    survivors.clone(),
                    world
                        .look_up("hermes_cli.dashboard_procs:_POSIX_DESCENDANT_GRACE_SECONDS")
                        .await?,
                ]),
            )
            .await?;
        }
        world
            .call(
                &failed.get(),
                "extend",
                Args::new([list({
                    let mut all_27 = Vec::new();
                    let mut each_28 = Each::of(world, &survivors).await?;
                    while let Some(thing_29) = each_28.next(world).await? {
                        let pid_2 = thing_29;
                        all_27.push(Val::tuple([
                            pid_2.clone(),
                            text("descendant of the stopped backend still alive after SIGKILL"),
                        ]));
                    }
                    all_27
                })]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_kill_pids_posix.<locals>._send`
fn kill_pids_posix_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let sig = locals.take("sig");
        let signal = locals.shared("_signal");
        let failed = locals.shared("failed");
        let killed = locals.shared("killed");
        let mut done_1 = block(async {
            call(world, "os:kill", Args::new([pid.clone(), sig.clone()])).await?;
            if equal(world, &sig, &world.get(&signal.get(), "SIGKILL").await?).await? {
                world
                    .call(&killed.get(), "append", Args::new([pid.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ProcessLookupError")?).await? {
                done_1 = block(async {
                    world
                        .call(&killed.get(), "append", Args::new([pid.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &failed.get(),
                            "append",
                            Args::new([Val::tuple([
                                pid.clone(),
                                call(world, "builtins:str", Args::new([e.clone()])).await?,
                            ])]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_kill_stale_dashboard_processes`
fn kill_stale_dashboard_processes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let restart_managed = locals.take("restart_managed");
        let mut already_restarted_units = locals.take("already_restarted_units");
        let scope_home = locals.take("scope_home");
        let dash = Shared::of(world.look_up("hermes_cli.main_dashboard").await?);
        let dash_unit = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            dash.get(),
                            text("_DASHBOARD_SYSTEMD_UNIT"),
                            text("hermes-dashboard.service"),
                        ]),
                    )
                    .await?]),
                )
                .await?,
                "removesuffix",
                Args::new([text(".service")]),
            )
            .await?;
        if world.is_true(&restart_managed).await?
            && (!contains(
                world,
                &{
                    let first_2 = already_restarted_units.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::tuple([])
                    }
                },
                &dash_unit,
            )
            .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &dash.get(),
                            "_restart_managed_dashboard_service",
                            Args::new([reason.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            already_restarted_units = op(
                world,
                Op::Or,
                &call(
                    world,
                    "builtins:set",
                    Args::new([{
                        let first_1 = already_restarted_units.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::tuple([])
                        }
                    }]),
                )
                .await?,
                &set(world, vec![dash_unit.clone()]).await?,
            )
            .await?;
        }
        let mut exclude = call(
            world,
            "hermes_cli.dashboard_procs:_exclude_pids_from_env",
            Args::default(),
        )
        .await?;
        if world.is_true(&restart_managed).await? {
            exclude = change(
                world,
                Op::Or,
                &exclude,
                &call(
                    world,
                    "hermes_cli.dashboard_procs:_lock_owned_serve_pids",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        }
        let mut pids = world
            .call(
                &dash.get(),
                "_find_stale_dashboard_pids",
                Args::default()
                    .with("exclude_pids", {
                        let first_3 = exclude.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::None
                        }
                    })
                    .with("scope_home", scope_home.clone()),
            )
            .await?;
        if !world.is_true(&pids).await? {
            return call(
                world,
                "hermes_cli.dashboard_procs:_empty_result",
                Args::default(),
            )
            .await;
        }
        let pid_cgroup = NewDict::default().done();
        let pid_service = NewDict::default().done();
        let pid_launchd = NewDict::default().done();
        let pid_cmdline = NewDict::default().done();
        let pid_home = NewDict::default().done();
        let launchd_jobs = Shared::of(
            if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                world
                    .call(&dash.get(), "_loaded_launchd_backend_jobs", Args::default())
                    .await?
            } else {
                list(vec![])
            },
        );
        let launchd_owner = world.closure(
            "hermes_cli.dashboard_procs:_kill_stale_dashboard_processes.<locals>._launchd_owner",
            &[],
            kill_stale_dashboard_processes_launchd_owner,
            vec![
                Param {
                    name: "pid",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "cmdline",
                    kind: "",
                    default: None,
                },
            ],
            &[("_dash", &dash), ("launchd_jobs", &launchd_jobs)],
        );
        let mut pid = Val::None;
        if world.is_true(&restart_managed).await?
            && (!equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
        {
            let mut job = Val::None;
            let mut each_4 = Each::of(world, &pids).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                pid = thing_5;
                put_item(
                    world,
                    &pid_cgroup,
                    &pid,
                    world
                        .call(
                            &dash.get(),
                            "_get_pid_cgroup_path",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                )
                .await?;
                put_item(
                    world,
                    &pid_service,
                    &pid,
                    world
                        .call(
                            &dash.get(),
                            "_get_systemd_service_for_pid",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                )
                .await?;
                if world
                    .is_true(&item(world, &pid_service, &pid).await?)
                    .await?
                {
                    continue;
                }
                let cmdline = world
                    .call(
                        &dash.get(),
                        "_dashboard_cmdline_for_pid",
                        Args::new([pid.clone()]),
                    )
                    .await?;
                if world.is_true(&launchd_jobs.get()).await?
                    && world
                        .is_true(&{
                            job = world
                                .call(
                                    &launchd_owner,
                                    "__call__",
                                    Args::new([pid.clone(), cmdline.clone()]),
                                )
                                .await?;
                            job.clone()
                        })
                        .await?
                {
                    put_item(world, &pid_launchd, &pid, job.clone()).await?;
                } else if world.is_true(&cmdline).await? {
                    put_item(world, &pid_cmdline, &pid, cmdline.clone()).await?;
                    put_item(
                        world,
                        &pid_home,
                        &pid,
                        call(
                            world,
                            "hermes_cli.dashboard_procs:_hermes_home_for_pid",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
            if world.is_true(&already_restarted_units).await? {
                pids = list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &pids).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let pid_2 = thing_8;
                        if !(!contains(
                            world,
                            &already_restarted_units,
                            &world
                                .call(
                                    &{
                                        let first_9 = world
                                            .call(&pid_service, "get", Args::new([pid_2.clone()]))
                                            .await?;
                                        if world.is_true(&first_9).await? {
                                            first_9
                                        } else {
                                            text("")
                                        }
                                    },
                                    "removesuffix",
                                    Args::new([text(".service")]),
                                )
                                .await?,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_6.push(pid_2.clone());
                    }
                    all_6
                });
                if !world.is_true(&pids).await? {
                    return call(
                        world,
                        "hermes_cli.dashboard_procs:_empty_result",
                        Args::default(),
                    )
                    .await;
                }
            }
        } else if world.is_true(&launchd_jobs.get()).await? {
            let mut job = Val::None;
            let mut each_10 = Each::of(world, &pids).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                pid = thing_11;
                if world
                    .is_true(&{
                        job = world
                            .call(
                                &launchd_owner,
                                "__call__",
                                Args::new([
                                    pid.clone(),
                                    world
                                        .call(
                                            &dash.get(),
                                            "_dashboard_cmdline_for_pid",
                                            Args::new([pid.clone()]),
                                        )
                                        .await?,
                                ]),
                            )
                            .await?;
                        job.clone()
                    })
                    .await?
                {
                    put_item(world, &pid_launchd, &pid, job.clone()).await?;
                }
            }
        } else if world.is_true(&restart_managed).await? {
            let win = world
                .look_up("hermes_cli.gateway_migrate_backends_windows")
                .await?;
            pids = list({
                let mut all_12 = Vec::new();
                let mut each_13 = Each::of(
                    world,
                    &world
                        .call(
                            &win,
                            "drop_launchers",
                            Args::new([list({
                                let mut all_15 = Vec::new();
                                let mut each_16 = Each::of(world, &pids).await?;
                                while let Some(thing_17) = each_16.next(world).await? {
                                    let pid_2 = thing_17;
                                    all_15.push(Val::tuple([pid_2.clone(), text("")]));
                                }
                                all_15
                            })])
                            .with("ppid_of", world.get(&win, "_ppid").await?),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let [part_18, part_19] = unpack(world, &thing_14).await?;
                    let pid_2 = part_18;
                    let _unused = part_19;
                    all_12.push(pid_2.clone());
                }
                all_12
            });
            call(
                world,
                "hermes_cli.dashboard_procs:_snapshot_windows_respawn",
                Args::new([pids.clone(), pid_cmdline.clone(), pid_home.clone()]),
            )
            .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_20 = String::new();
                shown_20.push_str("\n⟲ Stopping ");
                shown_20 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([pids.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_20.push_str(" dashboard process(es) (");
                shown_20 += &shown(world, &reason, ' ', "").await?;
                shown_20.push_str(")");
                Val::from(shown_20)
            }]),
        )
        .await?;
        let killed = list(vec![]);
        let failed = list(vec![]);
        world
            .call(
                &if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                    world
                        .look_up("hermes_cli.dashboard_procs:_kill_pids_windows")
                        .await?
                } else {
                    world
                        .look_up("hermes_cli.dashboard_procs:_kill_pids_posix")
                        .await?
                },
                "__call__",
                Args::new([pids.clone(), killed.clone(), failed.clone()]),
            )
            .await?;
        let mut each_21 = Each::of(world, &killed).await?;
        while let Some(thing_22) = each_21.next(world).await? {
            pid = thing_22;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_23 = String::new();
                    shown_23.push_str("    ✓ stopped PID ");
                    shown_23 += &shown(world, &pid, ' ', "").await?;
                    Val::from(shown_23)
                }]),
            )
            .await?;
        }
        let mut each_24 = Each::of(world, &failed).await?;
        while let Some(thing_25) = each_24.next(world).await? {
            let [part_26, part_27] = unpack(world, &thing_25).await?;
            pid = part_26;
            let err_msg = part_27;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_28 = String::new();
                    shown_28.push_str("    ✗ failed to stop PID ");
                    shown_28 += &shown(world, &pid, ' ', "").await?;
                    shown_28.push_str(": ");
                    shown_28 += &shown(world, &err_msg, ' ', "").await?;
                    Val::from(shown_28)
                }]),
            )
            .await?;
        }
        let mut unrecovered = Val::None;
        if world.is_true(&killed).await? && world.is_true(&restart_managed).await? {
            unrecovered = call(
                world,
                "hermes_cli.dashboard_procs:_restart_killed_backends",
                Args::new([
                    killed.clone(),
                    pid_service.clone(),
                    pid_cgroup.clone(),
                    pid_cmdline.clone(),
                    pid_home.clone(),
                ])
                .with("pid_launchd", pid_launchd.clone()),
            )
            .await?;
        } else {
            unrecovered = call(world, "builtins:list", Args::new([killed.clone()])).await?;
            let mut j = Val::None;
            let mut each_29 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([set(world, {
                        let mut all_31 = Vec::new();
                        let mut each_32 = Each::of(world, &killed).await?;
                        while let Some(thing_33) = each_32.next(world).await? {
                            let p = thing_33;
                            if !(world
                                .is_true(&{
                                    j = world
                                        .call(&pid_launchd, "get", Args::new([p.clone()]))
                                        .await?;
                                    j.clone()
                                })
                                .await?)
                            {
                                continue;
                            }
                            let mut each_34 = Each::of(world, &Val::tuple([j.clone()])).await?;
                            while let Some(thing_35) = each_34.next(world).await? {
                                let [part_36, part_37, part_38] = unpack(world, &thing_35).await?;
                                let d = part_36;
                                let l = part_37;
                                let _unused = part_38;
                                all_31.push({
                                    let mut shown_39 = String::new();
                                    shown_39 += &shown(world, &d, ' ', "").await?;
                                    shown_39.push_str("/");
                                    shown_39 += &shown(world, &l, ' ', "").await?;
                                    Val::from(shown_39)
                                });
                            }
                        }
                        all_31
                    })
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_30) = each_29.next(world).await? {
                let target = thing_30;
                call(world, "builtins:print", Args::new([{ let mut shown_40 = String::new();
shown_40.push_str("  ⚠ PID(s) supervised by launchd job ");
shown_40 += &shown(world, &target, ' ', "").await?;
shown_40.push_str(": a KeepAlive job restarts itself.\n    To keep it down: launchctl bootout ");
shown_40 += &shown(world, &target, ' ', "").await?;
Val::from(shown_40) }])).await?;
            }
            if {
                let mut found_41 = false;
                let mut each_43 = Each::of(world, &killed).await?;
                'search_42: while let Some(thing_44) = each_43.next(world).await? {
                    let p = thing_44;
                    if !contains(world, &pid_launchd, &p).await? {
                        found_41 = true;
                        break 'search_42;
                    }
                }
                found_41
            } {
                call(world, "builtins:print", Args::new([text("  Restart the dashboard when you're ready:\n    hermes dashboard --port <port>")])).await?;
            }
        }
        Ok({
            let new_45 = NewDict::default();
            new_45.put(
                text("matched"),
                call(world, "builtins:list", Args::new([pids.clone()])).await?,
            );
            new_45.put(
                text("killed"),
                call(world, "builtins:list", Args::new([killed.clone()])).await?,
            );
            new_45.put(
                text("failed"),
                call(world, "builtins:list", Args::new([failed.clone()])).await?,
            );
            new_45.put(
                text("unrecovered"),
                call(world, "builtins:list", Args::new([unrecovered.clone()])).await?,
            );
            new_45.done()
        })
    })
}

/// `hermes_cli.dashboard_procs:_kill_stale_dashboard_processes.<locals>._launchd_owner`
fn kill_stale_dashboard_processes_launchd_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let cmdline = locals.take("cmdline");
        let dash = locals.shared("_dash");
        let launchd_jobs = locals.shared("launchd_jobs");
        world
            .call(
                &dash.get(),
                "_launchd_job_owning_backend",
                Args::new([pid.clone(), cmdline.clone(), launchd_jobs.get()]).with(
                    "ancestors",
                    call(
                        world,
                        "hermes_cli.dashboard_procs:_process_ancestors",
                        Args::new([pid.clone()]),
                    )
                    .await?,
                ),
            )
            .await
    })
}

/// `hermes_cli.dashboard_procs:_snapshot_windows_respawn`
fn snapshot_windows_respawn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let pid_cmdline = locals.take("pid_cmdline");
        let pid_home = locals.take("pid_home");
        let mut cmdline = Val::None;
        let mut each_1 = Each::of(world, &pids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pid = thing_2;
            if world
                .is_true(&{
                    cmdline = call(
                        world,
                        "hermes_cli.dashboard_procs:_windows_cmdline_for_pid",
                        Args::new([pid.clone()]),
                    )
                    .await?;
                    cmdline.clone()
                })
                .await?
            {
                put_item(world, &pid_cmdline, &pid, cmdline.clone()).await?;
                put_item(world, &pid_home, &pid, call(world, "hermes_cli.dashboard_procs:_hermes_home_for_pid", Args::new([pid.clone()]).with("argv_reader", world.closure("hermes_cli.dashboard_procs:_snapshot_windows_respawn.<locals>.<lambda>", &[], snapshot_windows_respawn_lambda, vec![Param { name: "_pid", kind: "", default: None }, Param { name: "argv", kind: "", default: Some(cmdline.clone()) }], &[]))).await?).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_snapshot_windows_respawn.<locals>.<lambda>`
fn snapshot_windows_respawn_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let argv = locals.take("argv");
        Ok(argv.clone())
    })
}

/// `hermes_cli.dashboard_procs:_windows_not_relaunched`
fn windows_not_relaunched(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidates = locals.take("candidates");
        let relaunched = locals.take("relaunched");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &candidates).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                let pid = part_4;
                let argv = part_5;
                let _home = part_6;
                if !((!contains(
                    world,
                    &relaunched,
                    &call(world, "builtins:list", Args::new([argv.clone()])).await?,
                )
                .await?)
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.dashboard_procs:_is_ephemeral_port_zero_backend",
                                Args::new([argv.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_1.push(pid.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.dashboard_procs:_windows_cmdline_for_pid`
fn windows_cmdline_for_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return({
                let first_3 = call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([pid.clone()]))
                                .await?,
                            "cmdline",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            }));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_restart_killed_backends`
fn restart_killed_backends(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let killed = locals.take("killed");
        let pid_service = locals.take("pid_service");
        let pid_cgroup = locals.take("pid_cgroup");
        let pid_cmdline = locals.take("pid_cmdline");
        let pid_home = locals.take("pid_home");
        let pid_launchd = locals.take("pid_launchd");
        let dash = world.look_up("hermes_cli.main_dashboard").await?;
        let unrecovered = list(vec![]);
        let failed_restarts = list(vec![]);
        let seen_services = call(world, "builtins:set", Args::default()).await?;
        let respawn_candidates = list(vec![]);
        let mut domain = Val::None;
        let mut label = Val::None;
        let mut old_pid = Val::None;
        let mut target = Val::None;
        let mut sudo = Val::None;
        let mut each_1 = Each::of(world, &killed).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pid = thing_2;
            let svc_name = world
                .call(&pid_service, "get", Args::new([pid.clone()]))
                .await?;
            let launchd_job = world
                .call(
                    &{
                        let first_3 = pid_launchd.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([pid.clone()]),
                )
                .await?;
            if world.is_true(&svc_name).await? {
                if contains(world, &seen_services, &svc_name).await? {
                    continue;
                }
                world
                    .call(&seen_services, "add", Args::new([svc_name.clone()]))
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &dash,
                                "_try_restart_systemd_service",
                                Args::new([
                                    svc_name.clone(),
                                    world
                                        .call(&pid_cgroup, "get", Args::new([pid.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("    ✓ restarted systemd service ");
                            shown_4 += &shown(world, &svc_name, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &failed_restarts,
                            "append",
                            Args::new([Val::tuple([
                                svc_name.clone(),
                                text("systemctl restart returned non-zero"),
                            ])]),
                        )
                        .await?;
                    world
                        .call(&unrecovered, "append", Args::new([pid.clone()]))
                        .await?;
                }
            } else if world.is_true(&launchd_job).await? {
                let [part_5, part_6, part_7] = unpack(world, &launchd_job).await?;
                domain = part_5;
                label = part_6;
                old_pid = part_7;
                target = {
                    let mut shown_8 = String::new();
                    shown_8 += &shown(world, &domain, ' ', "").await?;
                    shown_8.push_str("/");
                    shown_8 += &shown(world, &label, ' ', "").await?;
                    Val::from(shown_8)
                };
                if contains(world, &seen_services, &target).await? {
                    continue;
                }
                world
                    .call(&seen_services, "add", Args::new([target.clone()]))
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &dash,
                                "_restart_launchd_job",
                                Args::new([domain.clone(), label.clone(), old_pid.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("    ✓ restarted launchd job ");
                            shown_9 += &shown(world, &target, ' ', "").await?;
                            Val::from(shown_9)
                        }]),
                    )
                    .await?;
                } else {
                    sudo = if world
                        .is_true(
                            &world
                                .call(&domain, "startswith", Args::new([text("system")]))
                                .await?,
                        )
                        .await?
                        && (!equal(
                            world,
                            &call(world, "os:geteuid", Args::default()).await?,
                            &Val::Int(0),
                        )
                        .await?)
                    {
                        text("sudo ")
                    } else {
                        text("")
                    };
                    world
                        .call(
                            &failed_restarts,
                            "append",
                            Args::new([Val::tuple([target.clone(), {
                                let mut shown_10 = String::new();
                                shown_10
                                    .push_str("launchd is not supervising a fresh process; run: ");
                                shown_10 += &shown(world, &sudo, ' ', "").await?;
                                shown_10.push_str("launchctl kickstart -k ");
                                shown_10 += &shown(world, &target, ' ', "").await?;
                                Val::from(shown_10)
                            }])]),
                        )
                        .await?;
                    world
                        .call(&unrecovered, "append", Args::new([pid.clone()]))
                        .await?;
                }
            } else if contains(world, &pid_cmdline, &pid).await? {
                world
                    .call(
                        &respawn_candidates,
                        "append",
                        Args::new([Val::tuple([
                            pid.clone(),
                            item(world, &pid_cmdline, &pid).await?,
                            world
                                .call(&pid_home, "get", Args::new([pid.clone()]))
                                .await?,
                        ])]),
                    )
                    .await?;
            } else {
                world
                    .call(&unrecovered, "append", Args::new([pid.clone()]))
                    .await?;
            }
        }
        let mut each_11 = Each::of(world, &failed_restarts).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            let svc = part_13;
            let err = part_14;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("    ⚠ ");
                    shown_15 += &shown(world, &svc, ' ', "").await?;
                    shown_15.push_str(": ");
                    shown_15 += &shown(world, &err, ' ', "").await?;
                    Val::from(shown_15)
                }]),
            )
            .await?;
        }
        let respawn_cmds = call(
            world,
            "hermes_cli.dashboard_procs:_filter_dashboard_respawn_candidates",
            Args::new([respawn_candidates.clone()]),
        )
        .await?;
        world
            .call(
                &unrecovered,
                "extend",
                Args::new([call(
                    world,
                    "hermes_cli.dashboard_procs:_windows_not_relaunched",
                    Args::new([respawn_candidates.clone(), respawn_cmds.clone()]),
                )
                .await?]),
            )
            .await?;
        let failed_cmds = if world.is_true(&respawn_cmds).await? {
            world
                .call(
                    &dash,
                    "_respawn_dashboard_processes",
                    Args::new([respawn_cmds.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if world.is_true(&failed_cmds).await? {
            world
                .call(
                    &unrecovered,
                    "extend",
                    Args::new([list({
                        let mut all_16 = Vec::new();
                        let mut each_17 = Each::of(world, &killed).await?;
                        while let Some(thing_18) = each_17.next(world).await? {
                            let p = thing_18;
                            if !(contains(
                                world,
                                &failed_cmds,
                                &world
                                    .call(&pid_cmdline, "get", Args::new([p.clone()]))
                                    .await?,
                            )
                            .await?)
                            {
                                continue;
                            }
                            all_16.push(p.clone());
                        }
                        all_16
                    })]),
                )
                .await?;
        }
        if world.is_true(&failed_restarts).await? || world.is_true(&unrecovered).await? {
            call(world, "builtins:print", Args::new([text("  Restart anything not auto-restarted when you're ready:\n    hermes dashboard --port <port>")])).await?;
        }
        Ok(unrecovered.clone())
    })
}

/// `hermes_cli.dashboard_procs:_norm_exe`
fn norm_exe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.dashboard_procs:Path",
                                        Args::new([path.clone()]),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &call(world, "builtins:str", Args::new([path.clone()])).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    ));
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

/// `hermes_cli.dashboard_procs:_detect_concurrent_hermes_instances`
fn detect_concurrent_hermes_instances(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stop_historical_updater = world
            .look_up("hermes_cli._old_updater:stop_historical_updater")
            .await?;
        world
            .call(
                &stop_historical_updater,
                "__call__",
                Args::new([text(
                    "hermes_cli.dashboard_procs._detect_concurrent_hermes_instances",
                )]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_is_desktop_local_serve_cmdline`
fn is_desktop_local_serve_cmdline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let hermes_holder_subcommand = world
            .look_up("hermes_cli.update_cmd_windows:_hermes_holder_subcommand")
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &hermes_holder_subcommand,
                    "__call__",
                    Args::new([command.clone()]),
                )
                .await?,
            &text("serve"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let tokens = world
            .call(
                &world.call(&command, "lower", Args::default()).await?,
                "split",
                Args::default(),
            )
            .await?;
        let host = call(
            world,
            "hermes_cli.dashboard_procs:_flag_value",
            Args::new([tokens.clone(), text("--host")]),
        )
        .await?;
        Ok(Val::Bool(
            (contains(
                world,
                &Val::tuple([text("127.0.0.1"), text("localhost")]),
                &host,
            )
            .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_flag_value",
                        Args::new([tokens.clone(), text("--port")]),
                    )
                    .await?,
                    &text("0"),
                )
                .await?),
        ))
    })
}

/// `hermes_cli.dashboard_procs:_flag_value`
fn flag_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tokens = locals.take("tokens");
        let flag = locals.take("flag");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([tokens.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let tok = part_4;
            if (equal(world, &tok, &flag).await?)
                && (ordered(
                    world,
                    &op(world, Op::Add, &i, &Val::Int(1)).await?,
                    &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return item(world, &tokens, &op(world, Op::Add, &i, &Val::Int(1)).await?).await;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &tok,
                            "startswith",
                            Args::new([op(world, Op::Add, &flag, &text("=")).await?]),
                        )
                        .await?,
                )
                .await?
            {
                return item(
                    world,
                    &world
                        .call(&tok, "partition", Args::new([text("=")]))
                        .await?,
                    &Val::Int(2),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_process_ancestors`
fn process_ancestors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let max_depth = locals.take("max_depth");
        let chain = list(vec![]);
        let mut current = pid.clone();
        while ordered(
            world,
            &call(world, "builtins:len", Args::new([chain.clone()])).await?,
            &max_depth,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let parent = call(
                world,
                "hermes_cli.dashboard_procs:_process_ppid",
                Args::new([current.clone()]),
            )
            .await?;
            if parent.is_none()
                || (ordered(world, &parent, &Val::Int(1), std::cmp::Ordering::is_le).await?)
                || (equal(world, &parent, &pid).await?)
                || (contains(world, &chain, &parent).await?)
            {
                break;
            }
            world
                .call(&chain, "append", Args::new([parent.clone()]))
                .await?;
            current = parent.clone();
        }
        Ok(chain.clone())
    })
}

/// `hermes_cli.dashboard_procs:_process_ppid`
fn process_ppid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                return Ok(Flow::Return(Val::None));
            }
            let result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("ps"),
                    text("-o"),
                    text("ppid="),
                    text("-p"),
                    call(world, "builtins:str", Args::new([pid.clone()])).await?,
                ])])
                .with("timeout", Val::Int(5))
                .all_named(
                    &world
                        .look_up("hermes_cli.dashboard_procs:_PS_RUN_KWARGS")
                        .await?,
                    world,
                )
                .await?
                .with("check", Val::Bool(false)),
            )
            .await?;
            if (!equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
                || !(world.is_true(&world.get(&result, "stdout").await?).await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &world.get(&result, "stdout").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                "split",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:FileNotFoundError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                    world.name("builtins:OSError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.dashboard_procs:_hermes_home_dir`
fn hermes_home_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        world
            .call(&get_process_hermes_home, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.dashboard_procs:_is_hex`
fn is_hex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let length = locals.take("length");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        equal(
                            world,
                            &call(world, "builtins:len", Args::new([value.clone()])).await?,
                            &length,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            !(world
                                .is_true(
                                    &op(
                                        world,
                                        Op::Sub,
                                        &call(world, "builtins:set", Args::new([value.clone()]))
                                            .await?,
                                        &world.look_up("hermes_cli.dashboard_procs:_HEX32").await?,
                                    )
                                    .await?,
                                )
                                .await?),
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.dashboard_procs:_valid_lockfile_payload`
fn valid_lockfile_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parsed = locals.take("parsed");
        let ownership_id = locals.take("ownership_id");
        if !(world
            .is_instance(&parsed, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&parsed, "get", Args::new([text("schemaVersion")]))
                    .await?,
                &world
                    .look_up("hermes_cli.dashboard_procs:_LOCKFILE_SCHEMA_VERSION")
                    .await?,
            )
            .await?)
            || (!equal(
                world,
                &world
                    .call(&parsed, "get", Args::new([text("protocolVersion")]))
                    .await?,
                &world
                    .look_up("hermes_cli.dashboard_procs:_PROTOCOL_VERSION")
                    .await?,
            )
            .await?)
            || (!equal(
                world,
                &world
                    .call(&parsed, "get", Args::new([text("ownershipId")]))
                    .await?,
                &ownership_id,
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_is_hex",
                        Args::new([
                            world
                                .call(&parsed, "get", Args::new([text("spawnNonce")]))
                                .await?,
                            Val::Int(16),
                        ]),
                    )
                    .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_is_hex",
                        Args::new([
                            world
                                .call(&parsed, "get", Args::new([text("tokenFingerprint")]))
                                .await?,
                            Val::Int(32),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.call(&parsed, "get", Args::new([text("pid")])).await?,
                world
                    .call(&parsed, "get", Args::new([text("port")]))
                    .await?,
            ]),
        )
        .await?;
        let pid = part_1;
        let port = part_2;
        if !(world
            .is_instance(&pid, &world.name("builtins:int")?)
            .await?
            && ('compare: {
                let side_5 = Val::Int(0);
                let side_3 = pid.clone();
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_4 = Val::Int(4_194_304);
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
            && world
                .is_instance(&port, &world.name("builtins:int")?)
                .await?
            && ('compare: {
                let side_8 = Val::Int(0);
                let side_6 = port.clone();
                if !(ordered(world, &side_8, &side_6, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_7 = Val::Int(65_535);
                if !(ordered(world, &side_6, &side_7, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }))
        {
            return Ok(Val::Bool(false));
        }
        if {
            let mut found_9 = false;
            let mut each_11 = Each::of(
                world,
                &Val::tuple([
                    text("profile"),
                    text("hermesPath"),
                    text("hermesHome"),
                    text("logPath"),
                    text("startedAt"),
                ]),
            )
            .await?;
            'search_10: while let Some(thing_12) = each_11.next(world).await? {
                let f = thing_12;
                if !(world
                    .is_instance(
                        &world.call(&parsed, "get", Args::new([f.clone()])).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
                    || (ordered(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([item(world, &parsed, &f).await?]),
                        )
                        .await?,
                        &Val::Int(1024),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    found_9 = true;
                    break 'search_10;
                }
            }
            found_9
        } {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &item(world, &parsed, &text("logPath")).await?,
                "endswith",
                Args::new([{
                    let mut shown_13 = String::new();
                    shown_13.push_str("/");
                    shown_13 += &shown(world, &ownership_id, ' ', "").await?;
                    shown_13.push_str("/");
                    shown_13 += &shown(
                        world,
                        &item(world, &parsed, &text("spawnNonce")).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_13.push_str(".log");
                    Val::from(shown_13)
                }]),
            )
            .await
    })
}

/// `hermes_cli.dashboard_procs:_remote_lock_roots`
fn remote_lock_roots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_dir = locals.take("base_dir");
        if !base_dir.is_none() {
            return Ok(list(vec![base_dir.clone()]));
        }
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let roots = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.dashboard_procs:_hermes_home_dir",
                    Args::default(),
                )
                .await?,
                world
                    .call(&get_default_hermes_root, "__call__", Args::default())
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let home = thing_2;
            let root = op(
                world,
                Op::Div,
                &home,
                &world
                    .look_up("hermes_cli.dashboard_procs:_REMOTE_LOCK_SUBDIR")
                    .await?,
            )
            .await?;
            if !contains(world, &roots, &root).await? {
                world
                    .call(&roots, "append", Args::new([root.clone()]))
                    .await?;
            }
        }
        Ok(roots.clone())
    })
}

/// `hermes_cli.dashboard_procs:_lock_owned_serve_pids`
fn lock_owned_serve_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_dir = locals.take("base_dir");
        let owned = call(world, "builtins:set", Args::default()).await?;
        let entries = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.dashboard_procs:_remote_lock_roots",
                Args::new([base_dir.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let root = thing_2;
            let mut done_3 = block(async {
                world
                    .call(
                        &entries,
                        "extend",
                        Args::new([
                            if world
                                .is_true(&world.call(&root, "is_dir", Args::default()).await?)
                                .await?
                            {
                                world.call(&root, "iterdir", Args::default()).await?
                            } else {
                                list(vec![])
                            },
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        let mut each_5 = Each::of(world, &entries).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let entry = thing_6;
            let lock = call(
                world,
                "hermes_cli.dashboard_procs:read_valid_backend_lock",
                Args::new([op(
                    world,
                    Op::Div,
                    &entry,
                    &world
                        .look_up("hermes_cli.dashboard_procs:BACKEND_LOCK_NAME")
                        .await?,
                )
                .await?]),
            )
            .await?;
            if !lock.is_none() {
                world
                    .call(
                        &owned,
                        "add",
                        Args::new([item(world, &lock, &text("pid")).await?]),
                    )
                    .await?;
            }
        }
        Ok(owned.clone())
    })
}

/// `hermes_cli.dashboard_procs:read_valid_backend_lock`
fn read_valid_backend_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        let json = world.look_up("json").await?;
        let ownership_id = world.get(&lock_path, "parent.name").await?;
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_is_hex",
                        Args::new([ownership_id.clone(), Val::Int(32)]),
                    )
                    .await?,
                )
                .await?)
                || !(world
                    .is_true(&world.call(&lock_path, "is_file", Args::default()).await?)
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut data = Val::None;
            let scope_2 = world
                .call(&lock_path, "open", Args::new([text("rb")]))
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let f = entered_4;
                data = world
                    .call(&f, "read", Args::new([Val::Int(65_537)]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([data.clone()])).await?,
                &Val::Int(65_536),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            parsed = world
                .call(&json, "loads", Args::new([data.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeDecodeError")?,
                    world.name("builtins:ValueError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.dashboard_procs:_valid_lockfile_payload",
                        Args::new([parsed.clone(), ownership_id.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                parsed.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.dashboard_procs:_process_age_seconds`
fn process_age_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let time = world.look_up("time").await?;
        let psutil = world.look_up("psutil").await?;
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(0.0),
                op(
                    world,
                    Op::Sub,
                    &world.call(&time, "time", Args::default()).await?,
                    &world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([pid.clone()]))
                                .await?,
                            "create_time",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.dashboard_procs:_reap_orphaned_desktop_local_serves`
fn reap_orphaned_desktop_local_serves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let mut signal_term = locals.take("signal_term");
        let mut signal_kill = locals.take("signal_kill");
        let mut sleep_fn = locals.take("sleep_fn");
        let lock_owned_pids_fn = locals.shared("lock_owned_pids_fn");
        let process_age_seconds_fn = locals.shared("process_age_seconds_fn");
        let signal = world.look_up("signal").await?;
        let time = world.look_up("time").await?;
        signal_term = if signal_term.is_none() {
            world.get(&signal, "SIGTERM").await?
        } else {
            signal_term.clone()
        };
        signal_kill = if signal_kill.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([
                    signal.clone(),
                    text("SIGKILL"),
                    world.get(&signal, "SIGTERM").await?,
                ]),
            )
            .await?
        } else {
            signal_kill.clone()
        };
        sleep_fn = {
            let first_1 = sleep_fn.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&time, "sleep").await?
            }
        };
        lock_owned_pids_fn.set({
            let first_2 = lock_owned_pids_fn.get();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .look_up("hermes_cli.dashboard_procs:_lock_owned_serve_pids")
                    .await?
            }
        });
        process_age_seconds_fn.set({
            let first_3 = process_age_seconds_fn.get();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .look_up("hermes_cli.dashboard_procs:_process_age_seconds")
                    .await?
            }
        });
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return call(
                world,
                "hermes_cli.dashboard_procs:_empty_result",
                Args::default(),
            )
            .await;
        }
        let owned_pids = world.closure(
            "hermes_cli.dashboard_procs:_reap_orphaned_desktop_local_serves.<locals>._owned_pids",
            &[],
            reap_orphaned_desktop_local_serves_owned_pids,
            vec![],
            &[("lock_owned_pids_fn", &lock_owned_pids_fn)],
        );
        let is_stale_orphan = world.closure("hermes_cli.dashboard_procs:_reap_orphaned_desktop_local_serves.<locals>._is_stale_orphan", &[], reap_orphaned_desktop_local_serves_is_stale_orphan, vec![Param { name: "pid", kind: "", default: None }], &[("process_age_seconds_fn", &process_age_seconds_fn)]);
        let exclude = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &call(
                    world,
                    "hermes_cli.dashboard_procs:_exclude_pids_from_env",
                    Args::default(),
                )
                .await?,
                &set(
                    world,
                    vec![call(world, "os:getpid", Args::default()).await?],
                )
                .await?,
            )
            .await?,
            &world.call(&owned_pids, "__call__", Args::default()).await?,
        )
        .await?;
        let scope_4 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            world
                .call(
                    &exclude,
                    "add",
                    Args::new([call(world, "os:getppid", Args::default()).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        let mut scanned = Val::None;
        let mut done_6 = block(async {
            scanned = call(
                world,
                "hermes_cli.dashboard_procs:_scan_dashboard_processes",
                Args::default().with("exclude_pids", exclude.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.dashboard_procs:_empty_result",
                            Args::default(),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let owned_now = world.call(&owned_pids, "__call__", Args::default()).await?;
        let matched = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &scanned).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let pid_2 = part_11;
                let cmd = part_12;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.dashboard_procs:_is_desktop_local_serve_cmdline",
                            Args::new([cmd.clone()]),
                        )
                        .await?,
                    )
                    .await?
                    && (!contains(world, &owned_now, &pid_2).await?)
                    && (contains(
                        world,
                        &Val::tuple([Val::Int(0), Val::Int(1)]),
                        &call(
                            world,
                            "hermes_cli.dashboard_procs:_process_ppid",
                            Args::new([pid_2.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                    && world
                        .is_true(
                            &world
                                .call(&is_stale_orphan, "__call__", Args::new([pid_2.clone()]))
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_8.push(pid_2.clone());
            }
            all_8
        });
        if !world.is_true(&matched).await? {
            return call(
                world,
                "hermes_cli.dashboard_procs:_empty_result",
                Args::default(),
            )
            .await;
        }
        let descendants = call(
            world,
            "hermes_cli.dashboard_procs:_posix_descendants",
            Args::new([matched.clone()]),
        )
        .await?;
        let killed = list(vec![]);
        let failed = list(vec![]);
        let mut pid = Val::None;
        let mut each_13 = Each::of(world, &matched).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            pid = thing_14;
            let mut done_15 = block(async {
                call(
                    world,
                    "os:kill",
                    Args::new([pid.clone(), signal_term.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_16) = &done_15 {
                let error_16 = error_16.clone();
                if takes(
                    world,
                    &error_16,
                    &world.name("builtins:ProcessLookupError")?,
                )
                .await?
                {
                    done_15 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_16, &world.name("builtins:OSError")?).await? {
                    done_15 = block(async {
                        world
                            .call(&failed, "append", Args::new([pid.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_15? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        world
            .call(&sleep_fn, "__call__", Args::new([Val::Float(1.5)]))
            .await?;
        let psutil = world.look_up("psutil").await?;
        let mut each_17 = Each::of(world, &matched).await?;
        while let Some(thing_18) = each_17.next(world).await? {
            pid = thing_18;
            if contains(world, &failed, &pid).await? {
                continue;
            }
            let mut done_19 = block(async {
                if world
                    .is_true(
                        &world
                            .call(&psutil, "pid_exists", Args::new([pid.clone()]))
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "os:kill",
                        Args::new([pid.clone(), signal_kill.clone()]),
                    )
                    .await?;
                }
                world
                    .call(&killed, "append", Args::new([pid.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_20) = &done_19 {
                let error_20 = error_20.clone();
                if takes(
                    world,
                    &error_20,
                    &world.name("builtins:ProcessLookupError")?,
                )
                .await?
                {
                    done_19 = block(async {
                        world
                            .call(&killed, "append", Args::new([pid.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(world, &error_20, &world.name("builtins:OSError")?).await? {
                    done_19 = block(async {
                        world
                            .call(&failed, "append", Args::new([pid.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_19?;
        }
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let mut each_21 = Each::of(
            world,
            &world.call(&descendants, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_22) = each_21.next(world).await? {
            let [part_23, part_24] = unpack(world, &thing_22).await?;
            pid = part_23;
            let [part_25, part_26] = unpack(world, &part_24).await?;
            let root = part_25;
            let start = part_26;
            if (!contains(world, &failed, &root).await?)
                && !start.is_none()
                && (equal(
                    world,
                    &world
                        .call(
                            &get_process_start_time,
                            "__call__",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                    &start,
                )
                .await?)
            {
                let scope_27 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_27).await?;
                let done_28 = block(async {
                    call(
                        world,
                        "os:kill",
                        Args::new([pid.clone(), signal_kill.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_27, done_28).await?;
            }
        }
        let scope_29 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_29).await?;
        let done_30 = block(async {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_31 = String::new();
                    shown_31.push_str("⟲ Reaped ");
                    shown_31 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([killed.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_31.push_str(" orphaned desktop-local serve backend(s) (");
                    shown_31 += &shown(world, &reason, ' ', "").await?;
                    shown_31.push_str("): ");
                    shown_31 += &shown(
                        world,
                        &{
                            let first_32 = killed.clone();
                            if world.is_true(&first_32).await? {
                                first_32
                            } else {
                                matched.clone()
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_31)
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_29, done_30).await?;
        Ok({
            let new_33 = NewDict::default();
            new_33.put(text("matched"), matched.clone());
            new_33.put(text("killed"), killed.clone());
            new_33.put(text("failed"), failed.clone());
            new_33.done()
        })
    })
}

/// `hermes_cli.dashboard_procs:_reap_orphaned_desktop_local_serves.<locals>._owned_pids`
fn reap_orphaned_desktop_local_serves_owned_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_owned_pids_fn = locals.shared("lock_owned_pids_fn");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:set",
                    Args::new([world
                        .call(&lock_owned_pids_fn.get(), "__call__", Args::default())
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
                    ));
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

/// `hermes_cli.dashboard_procs:_reap_orphaned_desktop_local_serves.<locals>._is_stale_orphan`
fn reap_orphaned_desktop_local_serves_is_stale_orphan(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let process_age_seconds_fn = locals.shared("process_age_seconds_fn");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &process_age_seconds_fn.get(),
                            "__call__",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                    &world
                        .look_up("hermes_cli.dashboard_procs:_REAP_MIN_AGE_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

pub(super) static NAMES: Names = &[
    code!("hermes_cli.dashboard_procs:_empty_result", empty_result),
    code!("hermes_cli.dashboard_procs:_append_row", append_row),
    code!(
        "hermes_cli.dashboard_procs:_iter_process_table",
        iter_process_table
    ),
    code!(
        "hermes_cli.dashboard_procs:_scan_dashboard_processes",
        scan_dashboard_processes
    ),
    code!(
        "hermes_cli.dashboard_procs:_ledger_serve_binds",
        ledger_serve_binds
    ),
    code!("hermes_cli.dashboard_procs:_pid_environ", pid_environ),
    code!(
        "hermes_cli.dashboard_procs:_pid_passwd_home",
        pid_passwd_home
    ),
    code!("hermes_cli.dashboard_procs:_discovery_argv", discovery_argv),
    code!(
        "hermes_cli.dashboard_procs:_hermes_home_for_pid",
        hermes_home_for_pid
    ),
    code!(
        "hermes_cli.dashboard_procs:_dashboard_subcommand_index",
        dashboard_subcommand_index
    ),
    code!(
        "hermes_cli.dashboard_procs:_profile_flag_value",
        profile_flag_value
    ),
    code!(
        "hermes_cli.dashboard_procs:_is_ephemeral_port_zero_backend",
        is_ephemeral_port_zero_backend
    ),
    code!(
        "hermes_cli.dashboard_procs:_normalize_dashboard_cmdline",
        normalize_dashboard_cmdline
    ),
    code!("hermes_cli.dashboard_procs:_resolved_home", resolved_home),
    code!(
        "hermes_cli.dashboard_procs:_normalized_home_for_compare",
        normalized_home_for_compare
    ),
    code!(
        "hermes_cli.dashboard_procs:_pids_owned_by_hermes_home",
        pids_owned_by_hermes_home
    ),
    code!(
        "hermes_cli.dashboard_procs:_profile_key_for_respawn",
        profile_key_for_respawn
    ),
    code!(
        "hermes_cli.dashboard_procs:_filter_dashboard_respawn_candidates",
        filter_dashboard_respawn_candidates
    ),
    code!(
        "hermes_cli.dashboard_procs:_exclude_pids_from_env",
        exclude_pids_from_env
    ),
    code!(
        "hermes_cli.dashboard_procs:_process_listens_on",
        process_listens_on
    ),
    code!(
        "hermes_cli.dashboard_procs:_caller_ancestor_pids",
        caller_ancestor_pids
    ),
    code!(
        "hermes_cli.dashboard_procs:_argv_head_command",
        argv_head_command
    ),
    code!(
        "hermes_cli.dashboard_procs:_is_caller_wrapper_shell",
        is_caller_wrapper_shell
    ),
    code!(
        "hermes_cli.dashboard_procs:_kill_pids_windows",
        kill_pids_windows
    ),
    code!(
        "hermes_cli.dashboard_procs:_is_detached_session_leader",
        is_detached_session_leader
    ),
    code!(
        "hermes_cli.dashboard_procs:_posix_descendants",
        posix_descendants
    ),
    code!("hermes_cli.dashboard_procs:_wait_gone", wait_gone),
    code!(
        "hermes_cli.dashboard_procs:_kill_pids_posix",
        kill_pids_posix
    ),
    code!(
        "hermes_cli.dashboard_procs:_kill_stale_dashboard_processes",
        kill_stale_dashboard_processes
    ),
    code!(
        "hermes_cli.dashboard_procs:_snapshot_windows_respawn",
        snapshot_windows_respawn
    ),
    code!(
        "hermes_cli.dashboard_procs:_windows_not_relaunched",
        windows_not_relaunched
    ),
    code!(
        "hermes_cli.dashboard_procs:_windows_cmdline_for_pid",
        windows_cmdline_for_pid
    ),
    code!(
        "hermes_cli.dashboard_procs:_restart_killed_backends",
        restart_killed_backends
    ),
    code!("hermes_cli.dashboard_procs:_norm_exe", norm_exe),
    code!(
        "hermes_cli.dashboard_procs:_detect_concurrent_hermes_instances",
        detect_concurrent_hermes_instances
    ),
    code!(
        "hermes_cli.dashboard_procs:_is_desktop_local_serve_cmdline",
        is_desktop_local_serve_cmdline
    ),
    code!("hermes_cli.dashboard_procs:_flag_value", flag_value),
    code!(
        "hermes_cli.dashboard_procs:_process_ancestors",
        process_ancestors
    ),
    code!("hermes_cli.dashboard_procs:_process_ppid", process_ppid),
    code!(
        "hermes_cli.dashboard_procs:_hermes_home_dir",
        hermes_home_dir
    ),
    code!("hermes_cli.dashboard_procs:_is_hex", is_hex),
    code!(
        "hermes_cli.dashboard_procs:_valid_lockfile_payload",
        valid_lockfile_payload
    ),
    code!(
        "hermes_cli.dashboard_procs:_remote_lock_roots",
        remote_lock_roots
    ),
    code!(
        "hermes_cli.dashboard_procs:_lock_owned_serve_pids",
        lock_owned_serve_pids
    ),
    code!(
        "hermes_cli.dashboard_procs:read_valid_backend_lock",
        read_valid_backend_lock
    ),
    code!(
        "hermes_cli.dashboard_procs:_process_age_seconds",
        process_age_seconds
    ),
    code!(
        "hermes_cli.dashboard_procs:_reap_orphaned_desktop_local_serves",
        reap_orphaned_desktop_local_serves
    ),
];
