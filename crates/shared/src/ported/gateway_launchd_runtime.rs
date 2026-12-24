//! `hermes_cli.gateway_launchd_runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_launchd_runtime:_budget`
fn budget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.take("deadline");
        let cap = locals.take("cap");
        Ok(if deadline.is_none() {
            cap.clone()
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            cap.clone(),
                            op(
                                world,
                                Op::Sub,
                                &deadline,
                                &call(world, "time:monotonic", Args::default()).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?
        })
    })
}

/// `hermes_cli.gateway_launchd_runtime:_launchctl`
fn launchctl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let timeout = locals.take("timeout");
        if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "subprocess:run",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        all_2.push(text("launchctl"));
                        all_2.extend(world.items(&args_).await?);
                        all_2
                    })])
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", timeout.clone())
                    .with("check", Val::Bool(false))
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_launchd_runtime:GatewayJob.__init__`
fn gateway_job_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let target = locals.take("target");
        let deadline = locals.take("deadline");
        world.set(&this, "target", target.clone()).await?;
        world.set(&this, "_deadline", deadline.clone()).await?;
        world.set(&this, "pid", Val::None).await?;
        world.set(&this, "_status", Val::None).await?;
        world.set(&this, "_checked", Val::Float(0.0)).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_launchd_runtime:GatewayJob.extend_deadline`
fn gateway_job_extend_deadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let deadline = locals.take("deadline");
        world.set(&this, "_deadline", deadline.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_launchd_runtime:GatewayJob.poll`
fn gateway_job_poll(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "_status").await?.is_none() {
            return world.get(&this, "_status").await;
        }
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &call(world, "time:monotonic", Args::default()).await?,
                &world.get(&this, "_checked").await?,
            )
            .await?,
            &world
                .look_up("hermes_cli.gateway_launchd_runtime:_POLL_INTERVAL_S")
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        world
            .set(
                &this,
                "_checked",
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        let done = call(
            world,
            "hermes_cli.gateway_launchd_runtime:_launchctl",
            Args::new([text("print"), world.get(&this, "target").await?]).with(
                "timeout",
                call(
                    world,
                    "hermes_cli.gateway_launchd_runtime:_budget",
                    Args::new([world.get(&this, "_deadline").await?, Val::Int(5)]),
                )
                .await?,
            ),
        )
        .await?;
        if done.is_none() {
            return Ok(Val::None);
        }
        if !equal(world, &world.get(&done, "returncode").await?, &Val::Int(0)).await? {
            world.set(&this, "_status", Val::Int(1)).await?;
            return world.get(&this, "_status").await;
        }
        let mut match_ = Val::None;
        if world
            .is_true(&{
                match_ = call(
                    world,
                    "re:search",
                    Args::new([
                        text("^\\s*pid = (\\d+)"),
                        world.get(&done, "stdout").await?,
                        world.look_up("re:MULTILINE").await?,
                    ]),
                )
                .await?;
                match_.clone()
            })
            .await?
        {
            world
                .call(
                    &this,
                    "_record_gateway_pid",
                    Args::new([call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(&match_, "group", Args::new([Val::Int(1)]))
                            .await?]),
                    )
                    .await?]),
                )
                .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(&{
                match_ = call(
                    world,
                    "re:search",
                    Args::new([
                        text("^\\s*last exit code = (-?\\d+)"),
                        world.get(&done, "stdout").await?,
                        world.look_up("re:MULTILINE").await?,
                    ]),
                )
                .await?;
                match_.clone()
            })
            .await?
        {
            world
                .set(
                    &this,
                    "_status",
                    call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(&match_, "group", Args::new([Val::Int(1)]))
                            .await?]),
                    )
                    .await?,
                )
                .await?;
        }
        world.get(&this, "_status").await
    })
}

/// `hermes_cli.gateway_launchd_runtime:GatewayJob._record_gateway_pid`
fn gateway_job_record_gateway_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let wrapper_pid = locals.take("wrapper_pid");
        let mut timeout = Val::None;
        if (!contains(
            world,
            &Val::tuple([Val::None, wrapper_pid.clone()]),
            &world.get(&this, "pid").await?,
        )
        .await?)
            || !(world
                .is_true(&{
                    timeout = call(
                        world,
                        "hermes_cli.gateway_launchd_runtime:_budget",
                        Args::new([world.get(&this, "_deadline").await?, Val::Int(5)]),
                    )
                    .await?;
                    timeout.clone()
                })
                .await?)
        {
            return Ok(Val::None);
        }
        let mut out = Val::None;
        let mut done_1 = block(async {
            out = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "subprocess:run",
                                Args::new([list(vec![
                                    text("pgrep"),
                                    text("-P"),
                                    call(world, "builtins:str", Args::new([wrapper_pid.clone()]))
                                        .await?,
                                ])])
                                .with("capture_output", Val::Bool(true))
                                .with("text", Val::Bool(true))
                                .with("encoding", text("utf-8"))
                                .with("timeout", timeout.clone())
                                .with("check", Val::Bool(false))
                                .with("stdin", world.look_up("subprocess:DEVNULL").await?),
                            )
                            .await?,
                            "stdout",
                        )
                        .await?,
                    "split",
                    Args::default(),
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
                    world.look_up("subprocess:TimeoutExpired").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    out = list(vec![]);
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
        world
            .set(
                &this,
                "pid",
                if world.is_true(&out).await? {
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &out, &Val::Int(0)).await?]),
                    )
                    .await?
                } else {
                    wrapper_pid.clone()
                },
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_launchd_runtime:_remove_finished_jobs`
fn remove_finished_jobs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.take("deadline");
        let listed = call(
            world,
            "hermes_cli.gateway_launchd_runtime:_launchctl",
            Args::new([text("list")]).with(
                "timeout",
                call(
                    world,
                    "hermes_cli.gateway_launchd_runtime:_budget",
                    Args::new([deadline.clone(), Val::Int(10)]),
                )
                .await?,
            ),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &if world.is_true(&listed).await?
                && (equal(
                    world,
                    &world.get(&listed, "returncode").await?,
                    &Val::Int(0),
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&listed, "stdout").await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?
            } else {
                list(vec![])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let fields = world.call(&line, "split", Args::default()).await?;
            if (equal(
                world,
                &call(world, "builtins:len", Args::new([fields.clone()])).await?,
                &Val::Int(3),
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &fields, &Val::Int(0)).await?,
                    &text("-"),
                )
                .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &item(world, &fields, &Val::Int(2)).await?,
                                "startswith",
                                Args::new([world
                                    .look_up("hermes_cli.gateway_launchd_runtime:LABEL_PREFIX")
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "hermes_cli.gateway_launchd_runtime:_launchctl",
                    Args::new([text("remove"), item(world, &fields, &Val::Int(2)).await?]).with(
                        "timeout",
                        call(
                            world,
                            "hermes_cli.gateway_launchd_runtime:_budget",
                            Args::new([deadline.clone(), Val::Int(10)]),
                        )
                        .await?,
                    ),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_launchd_runtime:start_gateway_job`
fn start_gateway_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let env = locals.take("env");
        let cwd = locals.take("cwd");
        let mut log_path = locals.take("log_path");
        let deadline = locals.take("deadline");
        let launchd_program_arguments = world
            .look_up("hermes_cli.gateway_launchd:launchd_program_arguments")
            .await?;
        call(
            world,
            "hermes_cli.gateway_launchd_runtime:_remove_finished_jobs",
            Args::new([deadline.clone()]),
        )
        .await?;
        let label = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.gateway_launchd_runtime:LABEL_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &item(
                    world,
                    &world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                    &slice(world, Val::None, Val::Int(12), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let target = {
            let mut shown_2 = String::new();
            shown_2.push_str("gui/");
            shown_2 += &shown(
                world,
                &call(world, "os:getuid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("/");
            shown_2 += &shown(world, &label, ' ', "").await?;
            Val::from(shown_2)
        };
        log_path = call(
            world,
            "hermes_cli.gateway_launchd_runtime:Path",
            Args::new([log_path.clone()]),
        )
        .await?;
        let wrapped = list({
            let mut all_3 = Vec::new();
            all_3.push(text("/usr/bin/env"));
            all_3.push(text("XPC_SERVICE_NAME=0"));
            all_3.extend(world.items(&command).await?);
            all_3
        });
        let plist = op(world, Op::Div, &world.get(&log_path, "parent").await?, &{
            let mut shown_4 = String::new();
            shown_4.push_str(".");
            shown_4 += &shown(world, &label, ' ', "").await?;
            shown_4.push_str(".plist");
            Val::from(shown_4)
        })
        .await?;
        let fd = call(
            world,
            "os:open",
            Args::new([
                plist.clone(),
                op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Or,
                        &world.look_up("os:O_WRONLY").await?,
                        &world.look_up("os:O_CREAT").await?,
                    )
                    .await?,
                    &world.look_up("os:O_EXCL").await?,
                )
                .await?,
                Val::Int(384),
            ]),
        )
        .await?;
        let mut done = Val::None;
        let done_5 = block(async {
            let scope_6 = call(world, "os:fdopen", Args::new([fd.clone(), text("wb")])).await?;
            let entered_8 = enter(world, &scope_6).await?;
            let done_7 = block(async {
                let handle = entered_8;
                call(
                    world,
                    "plistlib:dump",
                    Args::new([
                        {
                            let new_9 = NewDict::default();
                            new_9.put(text("Label"), label.clone());
                            new_9.put(
                                text("ProgramArguments"),
                                world
                                    .call(
                                        &launchd_program_arguments,
                                        "__call__",
                                        Args::new([
                                            wrapped.clone(),
                                            log_path.clone(),
                                            log_path.clone(),
                                        ]),
                                    )
                                    .await?,
                            );
                            new_9.put(
                                text("EnvironmentVariables"),
                                call(world, "builtins:dict", Args::new([env.clone()])).await?,
                            );
                            new_9.put(
                                text("WorkingDirectory"),
                                call(world, "builtins:str", Args::new([cwd.clone()])).await?,
                            );
                            new_9.put(text("RunAtLoad"), Val::Bool(true));
                            new_9.done()
                        },
                        handle.clone(),
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            done = call(
                world,
                "hermes_cli.gateway_launchd_runtime:_launchctl",
                Args::new([
                    text("bootstrap"),
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str("gui/");
                        shown_10 += &shown(
                            world,
                            &call(world, "os:getuid", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_10)
                    },
                    call(world, "builtins:str", Args::new([plist.clone()])).await?,
                ])
                .with(
                    "timeout",
                    call(
                        world,
                        "hermes_cli.gateway_launchd_runtime:_budget",
                        Args::new([deadline.clone(), Val::Int(10)]),
                    )
                    .await?,
                ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_11 = block(async {
            world
                .call(
                    &plist,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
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
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if !done.is_none()
                && (equal(world, &world.get(&done, "returncode").await?, &Val::Int(0)).await?)
            {
                call(
                    world,
                    "hermes_cli.gateway_launchd_runtime:GatewayJob",
                    Args::new([target.clone(), deadline.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.gateway_launchd_runtime:_budget", budget),
    code!("hermes_cli.gateway_launchd_runtime:_launchctl", launchctl),
    code!(
        "hermes_cli.gateway_launchd_runtime:GatewayJob.__init__",
        gateway_job_init
    ),
    code!(
        "hermes_cli.gateway_launchd_runtime:GatewayJob.extend_deadline",
        gateway_job_extend_deadline
    ),
    code!(
        "hermes_cli.gateway_launchd_runtime:GatewayJob.poll",
        gateway_job_poll
    ),
    code!(
        "hermes_cli.gateway_launchd_runtime:GatewayJob._record_gateway_pid",
        gateway_job_record_gateway_pid
    ),
    code!(
        "hermes_cli.gateway_launchd_runtime:_remove_finished_jobs",
        remove_finished_jobs
    ),
    code!(
        "hermes_cli.gateway_launchd_runtime:start_gateway_job",
        start_gateway_job
    ),
];
