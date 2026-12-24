//! `gateway.status` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.status:scoped_lock_owner_label`
fn scoped_lock_owner_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let profile_id_re = world.look_up("hermes_constants:PROFILE_ID_RE").await?;
        if !(world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let profile = world
            .call(&record, "get", Args::new([text("profile")]))
            .await?;
        if world
            .is_instance(&profile, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &profile_id_re,
                            "match",
                            Args::new([world.call(&profile, "strip", Args::default()).await?]),
                        )
                        .await?,
                )
                .await?
        {
            return world.call(&profile, "strip", Args::default()).await;
        }
        let home = world
            .call(&record, "get", Args::new([text("hermes_home")]))
            .await?;
        Ok(
            if world
                .is_instance(&home, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&home, "strip", Args::default()).await?)
                    .await?
            {
                call(
                    world,
                    "gateway.status:_profile_label_for_home",
                    Args::new([home.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `gateway.status:_get_process_start_time`
fn get_process_start_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let ticks = call(
            world,
            "gateway.status:process_start_time_stdlib",
            Args::new([pid.clone()]),
        )
        .await?;
        if !ticks.is_none() {
            return Ok(ticks.clone());
        }
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            let process_birth = world
                .look_up("hermes_cli.process_identity:process_birth")
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:round",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &world
                            .call(
                                &process_birth,
                                "__call__",
                                Args::new([world
                                    .call(&psutil, "Process", Args::new([pid.clone()]))
                                    .await?]),
                            )
                            .await?,
                        &Val::Int(100),
                    )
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

/// `gateway.status:get_process_start_time`
fn get_process_start_time_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        call(
            world,
            "gateway.status:_get_process_start_time",
            Args::new([pid.clone()]),
        )
        .await
    })
}

/// `gateway.status:write_pid_file`
fn write_pid_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = call(world, "gateway.status:_get_pid_path", Args::default()).await?;
        call(
            world,
            "gateway.status:make_user_dir",
            Args::new([world.get(&path, "parent").await?])
                .with("parents", Val::Bool(true))
                .with("exist_ok", Val::Bool(true)),
        )
        .await?;
        call(
            world,
            "gateway.status:_write_json_excl",
            Args::new([
                path.clone(),
                call(world, "gateway.status:_build_pid_record", Args::default()).await?,
            ]),
        )
        .await?;
        call(
            world,
            "gateway.status:_clear_running_pid_cache",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.status:_write_json_excl`
fn write_json_excl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let record = locals.take("record");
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
                        &world.look_up("os:O_CREAT").await?,
                        &world.look_up("os:O_EXCL").await?,
                    )
                    .await?,
                    &world.look_up("os:O_WRONLY").await?,
                )
                .await?,
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_4;
                call(
                    world,
                    "json:dump",
                    Args::new([record.clone(), handle.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "gateway.status:_unlink_quietly",
                        Args::new([path.clone()]),
                    )
                    .await?;
                    return Err(error_5.clone());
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

pub(super) static NAMES: Names = &[
    code!(
        "gateway.status:scoped_lock_owner_label",
        scoped_lock_owner_label
    ),
    code!(
        "gateway.status:_get_process_start_time",
        get_process_start_time
    ),
    code!(
        "gateway.status:get_process_start_time",
        get_process_start_time_2
    ),
    code!("gateway.status:write_pid_file", write_pid_file),
    code!("gateway.status:_write_json_excl", write_json_excl),
];
