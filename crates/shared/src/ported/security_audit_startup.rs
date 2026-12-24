//! `hermes_cli.security_audit_startup` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.security_audit_startup:_is_root`
fn is_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let getuid = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([world.look_up("os").await?, text("geteuid"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([world.look_up("os").await?, text("getuid"), Val::None]),
                )
                .await?
            }
        };
        let mut done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !getuid.is_none()
                    && (equal(
                        world,
                        &world.call(&getuid, "__call__", Args::default()).await?,
                        &Val::Int(0),
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.security_audit_startup:_running_as_root`
fn running_as_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.security_audit_startup:_is_root",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
            {
                Val::None
            } else {
                text(
                    "Running as ROOT. The agent's terminal/file tools execute with full root privileges — a single prompt-injection or exposed endpoint is a full host compromise. Run Hermes as an unprivileged user (or in a sandboxed terminal backend / container with a non-root user).",
                )
            },
        )
    })
}

/// `hermes_cli.security_audit_startup:_iter_sshd_config_lines`
fn iter_sshd_config_lines(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = list(vec![]);
        let paths = list(vec![
            call(
                world,
                "hermes_cli.security_audit_startup:Path",
                Args::new([text("/etc/ssh/sshd_config")]),
            )
            .await?,
        ]);
        let mut done_1 = block(async {
            world
                .call(
                    &paths,
                    "extend",
                    Args::new([call(
                        world,
                        "builtins:sorted",
                        Args::new([world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.security_audit_startup:Path",
                                    Args::new([text("/etc/ssh/sshd_config.d")]),
                                )
                                .await?,
                                "glob",
                                Args::new([text("*.conf")]),
                            )
                            .await?]),
                    )
                    .await?]),
                )
                .await?;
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut raw_lines = Val::None;
        let mut each_3 = Each::of(world, &paths).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let p = thing_4;
            let mut done_5 = block(async {
                raw_lines = world
                    .call(
                        &world
                            .call(
                                &p,
                                "read_text",
                                Args::default()
                                    .with("encoding", text("utf-8-sig"))
                                    .with("errors", text("replace")),
                            )
                            .await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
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
            world
                .call(
                    &lines,
                    "extend",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:map",
                                Args::new([
                                    world.get(&world.name("builtins:str")?, "strip").await?,
                                    raw_lines.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let s = thing_9;
                            if !(world.is_true(&s).await?
                                && !(world
                                    .is_true(
                                        &world
                                            .call(&s, "startswith", Args::new([text("#")]))
                                            .await?,
                                    )
                                    .await?))
                            {
                                continue;
                            }
                            all_7.push(s.clone());
                        }
                        all_7
                    })]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.security_audit_startup:_ssh_password_auth_enabled`
fn ssh_password_auth_enabled(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = call(
            world,
            "hermes_cli.security_audit_startup:_iter_sshd_config_lines",
            Args::default(),
        )
        .await?;
        if !world.is_true(&lines).await? {
            return Ok(Val::None);
        }
        let directives = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:map",
                    Args::new([
                        world
                            .get(
                                &call(
                                    world,
                                    "re:compile",
                                    Args::new([text("(?i)^PasswordAuthentication\\s+(\\w+)")]),
                                )
                                .await?,
                                "match",
                            )
                            .await?,
                        lines.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                if !world.is_true(&m).await? {
                    continue;
                }
                all_1.push(
                    world
                        .call(
                            &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        });
        if world.is_true(&directives).await?
            && (equal(
                world,
                &item(world, &directives, &Val::Int(-1)).await?,
                &text("no"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let qualifier = if world.is_true(&directives).await? {
            text("")
        } else {
            text(" (default — no explicit directive)")
        };
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str("SSH password authentication is ENABLED");
            shown_4 += &shown(world, &qualifier, ' ', "").await?;
            shown_4.push_str(". Password auth is brute-forceable and dangerous on an internet-facing box. Set 'PasswordAuthentication no' in sshd_config and use key-based auth.");
            Val::from(shown_4)
        })
    })
}

/// `hermes_cli.security_audit_startup:_in_container`
fn in_container(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(&call(world, "posixpath:exists", Args::new([text("/.dockerenv")])).await?)
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_DESKTOP_CHILD_PID")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut cgroup = Val::None;
        let mut done_1 = block(async {
            cgroup = world
                .call(
                    &call(
                        world,
                        "hermes_cli.security_audit_startup:Path",
                        Args::new([text("/proc/1/cgroup")]),
                    )
                    .await?,
                    "read_text",
                    Args::default()
                        .with("encoding", text("utf-8"))
                        .with("errors", text("replace")),
                )
                .await?;
            Ok(Flow::Next)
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &Val::tuple([
                    text("docker"),
                    text("containerd"),
                    text("kubepods"),
                    text("libpod"),
                ]),
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let tok = thing_6;
                if (contains(world, &cgroup, &tok).await?) {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `hermes_cli.security_audit_startup:_path_is_mounted`
fn path_is_mounted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut target = Val::None;
        let mut done_1 = block(async {
            target = world.call(&path, "resolve", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    target = path.clone();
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
        let mut mounts = Val::None;
        let mut done_3 = block(async {
            mounts = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.security_audit_startup:Path",
                                Args::new([text("/proc/mounts")]),
                            )
                            .await?,
                            "read_text",
                            Args::default()
                                .with("encoding", text("utf-8"))
                                .with("errors", text("replace")),
                        )
                        .await?,
                    "splitlines",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let covering = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &mounts).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let line = thing_10;
                            all_8.push(world.call(&line, "split", Args::default()).await?);
                        }
                        all_8
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let parts = thing_7;
                if !((ordered(
                    world,
                    &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    &Val::Int(3),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                    && ((equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.security_audit_startup:Path",
                            Args::new([item(world, &parts, &Val::Int(1)).await?]),
                        )
                        .await?,
                        &target,
                    )
                    .await?)
                        || (contains(
                            world,
                            &world.get(&target, "parents").await?,
                            &call(
                                world,
                                "hermes_cli.security_audit_startup:Path",
                                Args::new([item(world, &parts, &Val::Int(1)).await?]),
                            )
                            .await?,
                        )
                        .await?)))
                {
                    continue;
                }
                all_5.push(Val::tuple([
                    call(
                        world,
                        "hermes_cli.security_audit_startup:Path",
                        Args::new([item(world, &parts, &Val::Int(1)).await?]),
                    )
                    .await?,
                    item(world, &parts, &Val::Int(2)).await?,
                ]));
            }
            all_5
        });
        if !world.is_true(&covering).await? {
            return Ok(Val::Bool(true));
        }
        let best_fstype = item(
            world,
            &call(
                world,
                "builtins:max",
                Args::new([covering.clone()]).with(
                    "key",
                    world.closure(
                        "hermes_cli.security_audit_startup:_path_is_mounted.<locals>.<lambda>",
                        &[],
                        path_is_mounted_lambda,
                        vec![Param {
                            name: "entry",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        Ok(Val::Bool(
            !contains(
                world,
                &Val::tuple([text("overlay"), text("tmpfs"), text("aufs")]),
                &best_fstype,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.security_audit_startup:_path_is_mounted.<locals>.<lambda>`
fn path_is_mounted_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        Ok(call(
            world,
            "builtins:len",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([item(world, &entry, &Val::Int(0)).await?]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `hermes_cli.security_audit_startup:_container_no_volume_mount`
fn container_no_volume_mount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut hermes_home = locals.take("hermes_home");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.security_audit_startup:_in_container",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if hermes_home.is_none() {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            hermes_home = world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.security_audit_startup:_path_is_mounted",
                    Args::new([hermes_home.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Running in a container but the data dir (");
            shown_1 += &shown(world, &hermes_home, ' ', "").await?;
            shown_1.push_str(") is NOT on a persistent volume mount — sessions, memory, skills, and API keys are ephemeral and lost on container restart. Mount a host volume over the HERMES_HOME data directory.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.security_audit_startup:_network_listener_without_auth`
fn network_listener_without_auth(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let is_network_accessible = world
            .look_up("gateway.platforms.base:is_network_accessible")
            .await?;
        let plats = {
            let first_1 = world
                .call(
                    &{
                        let first_2 = config.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("platforms")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let api = if world
            .is_instance(&plats, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&plats, "get", Args::new([text("api_server")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&api, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&api, "get", Args::new([text("enabled")]))
                        .await?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        let extra = {
            let first_3 = world.call(&api, "get", Args::new([text("extra")])).await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                NewDict::default().done()
            }
        };
        let host = {
            let first_4 = world.call(&extra, "get", Args::new([text("host")])).await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(
                    world,
                    "os:environ.get",
                    Args::new([text("API_SERVER_HOST"), text("127.0.0.1")]),
                )
                .await?
            }
        };
        let key = {
            let first_5 = world.call(&extra, "get", Args::new([text("key")])).await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                call(
                    world,
                    "os:environ.get",
                    Args::new([text("API_SERVER_KEY"), text("")]),
                )
                .await?
            }
        };
        if !(world
            .is_true(
                &world
                    .call(
                        &is_network_accessible,
                        "__call__",
                        Args::new([call(world, "builtins:str", Args::new([host.clone()])).await?]),
                    )
                    .await?,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([key.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(list(vec![]));
        }
        Ok(list(vec![{
            let mut shown_6 = String::new();
            shown_6.push_str("OpenAI-compatible API server is network-accessible (");
            shown_6 += &shown(world, &host, ' ', "").await?;
            shown_6.push_str(") with NO API_SERVER_KEY. It dispatches terminal-capable agent work — an unauthenticated network endpoint is remote code execution. Set a strong API_SERVER_KEY.");
            Val::from(shown_6)
        }]))
    })
}

/// `hermes_cli.security_audit_startup:run_security_audit`
fn run_security_audit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.shared("hermes_home");
        let config = locals.shared("config");
        let findings = list(vec![]);
        let mut r = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .look_up("hermes_cli.security_audit_startup:_running_as_root")
                    .await?,
                world
                    .look_up("hermes_cli.security_audit_startup:_ssh_password_auth_enabled")
                    .await?,
                world.closure(
                    "hermes_cli.security_audit_startup:run_security_audit.<locals>.<lambda>",
                    &[],
                    run_security_audit_lambda,
                    vec![],
                    &[("hermes_home", &hermes_home)],
                ),
                world.closure(
                    "hermes_cli.security_audit_startup:run_security_audit.<locals>.<lambda>",
                    &[],
                    run_security_audit_lambda_2,
                    vec![],
                    &[("config", &config)],
                ),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let check = thing_2;
            let mut done_3 = block(async {
                r = world.call(&check, "__call__", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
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
            if world.is_instance(&r, &world.name("builtins:list")?).await? {
                world
                    .call(&findings, "extend", Args::new([r.clone()]))
                    .await?;
            } else if world.is_true(&r).await? {
                world
                    .call(&findings, "append", Args::new([r.clone()]))
                    .await?;
            }
        }
        Ok(findings.clone())
    })
}

/// `hermes_cli.security_audit_startup:run_security_audit.<locals>.<lambda>`
fn run_security_audit_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.shared("hermes_home");
        Ok(call(
            world,
            "hermes_cli.security_audit_startup:_container_no_volume_mount",
            Args::new([hermes_home.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.security_audit_startup:run_security_audit.<locals>.<lambda>`
fn run_security_audit_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.shared("config");
        Ok(call(
            world,
            "hermes_cli.security_audit_startup:_network_listener_without_auth",
            Args::new([config.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.security_audit_startup:log_startup_security_warnings`
fn log_startup_security_warnings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let config = locals.take("config");
        let force = locals.take("force");
        if world
            .is_true(
                &world
                    .look_up("hermes_cli.security_audit_startup:_AUDIT_RAN")
                    .await?,
            )
            .await?
            && !world.is_true(&force).await?
        {
            return Ok(list(vec![]));
        }
        put_global(
            world,
            "hermes_cli.security_audit_startup",
            "_AUDIT_RAN",
            Val::Bool(true),
        )
        .await?;
        let findings = call(
            world,
            "hermes_cli.security_audit_startup:run_security_audit",
            Args::default()
                .with("hermes_home", hermes_home.clone())
                .with("config", config.clone()),
        )
        .await?;
        if world.is_true(&findings).await? {
            world
                .call(
                    &world
                        .look_up("hermes_cli.security_audit_startup:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("Security posture audit found %d issue(s) — review your deployment:"),
                        call(world, "builtins:len", Args::new([findings.clone()])).await?,
                    ]),
                )
                .await?;
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([findings.clone(), Val::Int(1)]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let i = part_3;
                let f = part_4;
                world
                    .call(
                        &world
                            .look_up("hermes_cli.security_audit_startup:logger")
                            .await?,
                        "warning",
                        Args::new([
                            text("  [security %d/%d] %s"),
                            i.clone(),
                            call(world, "builtins:len", Args::new([findings.clone()])).await?,
                            f.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(findings.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.security_audit_startup:_is_root", is_root),
    code!(
        "hermes_cli.security_audit_startup:_running_as_root",
        running_as_root
    ),
    code!(
        "hermes_cli.security_audit_startup:_iter_sshd_config_lines",
        iter_sshd_config_lines
    ),
    code!(
        "hermes_cli.security_audit_startup:_ssh_password_auth_enabled",
        ssh_password_auth_enabled
    ),
    code!(
        "hermes_cli.security_audit_startup:_in_container",
        in_container
    ),
    code!(
        "hermes_cli.security_audit_startup:_path_is_mounted",
        path_is_mounted
    ),
    code!(
        "hermes_cli.security_audit_startup:_container_no_volume_mount",
        container_no_volume_mount
    ),
    code!(
        "hermes_cli.security_audit_startup:_network_listener_without_auth",
        network_listener_without_auth
    ),
    code!(
        "hermes_cli.security_audit_startup:run_security_audit",
        run_security_audit
    ),
    code!(
        "hermes_cli.security_audit_startup:log_startup_security_warnings",
        log_startup_security_warnings
    ),
];
