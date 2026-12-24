//! `hermes_cli.gateway_lifecycle_guards` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_lifecycle_guards:_live_work_from_state`
fn live_work_from_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let parse_active_agents = world.look_up("gateway.status:parse_active_agents").await?;
        let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
        let runtime_status_is_stale = world
            .look_up("gateway.status:runtime_status_is_stale")
            .await?;
        let runtime_status_pid_is_live = world
            .look_up("gateway.status:runtime_status_pid_is_live")
            .await?;
        let record = world
            .call(
                &read_runtime_status,
                "__call__",
                Args::new([op(world, Op::Div, &home, &text("gateway_state.json")).await?]),
            )
            .await?;
        if !world.is_true(&record).await?
            || world
                .is_true(
                    &world
                        .call(
                            &runtime_status_is_stale,
                            "__call__",
                            Args::new([record.clone()]),
                        )
                        .await?,
                )
                .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &runtime_status_pid_is_live,
                            "__call__",
                            Args::new([record.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let work = world
            .call(&record, "get", Args::new([text("active_work")]))
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("active_agents"),
                world
                    .call(
                        &parse_active_agents,
                        "__call__",
                        Args::new([world
                            .call(&record, "get", Args::new([text("active_agents")]))
                            .await?]),
                    )
                    .await?,
            );
            new_1.put(
                text("active_work"),
                if world
                    .is_instance(&work, &world.name("builtins:list")?)
                    .await?
                {
                    work.clone()
                } else {
                    list(vec![])
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.gateway_lifecycle_guards:live_work`
fn live_work(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let profile = locals.take("profile");
        let query_gateway_control = world
            .look_up("gateway.control_socket:query_gateway_control")
            .await?;
        let answer = world
            .call(
                &query_gateway_control,
                "__call__",
                Args::new([home.clone(), text("active-work")]).with(
                    "params",
                    if world.is_true(&profile).await? {
                        {
                            let new_1 = NewDict::default();
                            new_1.put(text("profile"), profile.clone());
                            new_1.done()
                        }
                    } else {
                        Val::None
                    },
                ),
            )
            .await?;
        if world
            .is_instance(&answer, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(
                    &world
                        .call(&answer, "get", Args::new([text("active_work")]))
                        .await?,
                    &world.name("builtins:list")?,
                )
                .await?
        {
            return Ok(answer.clone());
        }
        Ok(if world.is_true(&profile).await? {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.gateway_lifecycle_guards:_live_work_from_state",
                Args::new([home.clone()]),
            )
            .await?
        })
    })
}

/// `hermes_cli.gateway_lifecycle_guards:_candidate_homes`
fn candidate_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let gateway_service_owner = world.look_up("hermes_cli.gateway_service_owner").await?;
        let homes = list(vec![
            world.call(&gw, "get_hermes_home", Args::default()).await?,
        ]);
        let mut unit_home = Val::None;
        if world
            .is_true(
                &world
                    .call(&gw, "supports_systemd_services", Args::default())
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&gw, "_select_systemd_scope", Args::new([system.clone()]))
                        .await?,
                )
                .await?
            && (world
                .call(
                    &gateway_service_owner,
                    "foreign_systemd_unit_home",
                    Args::new([Val::Bool(true)]),
                )
                .await?
                .is_none())
            && world
                .is_true(&{
                    unit_home = world
                        .call(
                            &gateway_service_owner,
                            "service_home_for_unit",
                            Args::new([
                                world
                                    .call(
                                        &gw,
                                        "get_systemd_unit_path",
                                        Args::default().with("system", Val::Bool(true)),
                                    )
                                    .await?,
                                Val::Bool(true),
                            ]),
                        )
                        .await?;
                    unit_home.clone()
                })
                .await?
        {
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "builtins:filter",
                    Args::new([
                        Val::None,
                        Val::tuple([
                            unit_home.clone(),
                            world
                                .call(
                                    &gw,
                                    "_hermes_home_from_systemd_unit_file",
                                    Args::default().with("system", Val::Bool(true)),
                                )
                                .await?,
                        ]),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let home = thing_2;
                world
                    .call(
                        &gateway_service_owner,
                        "note_system_unit_home",
                        Args::new([home.clone()]),
                    )
                    .await?;
            }
            if !contains(world, &homes, &unit_home).await? {
                world
                    .call(
                        &homes,
                        "insert",
                        Args::new([Val::Int(0), unit_home.clone()]),
                    )
                    .await?;
            }
        }
        let owner = world
            .call(&gw, "_host_multiplexer_for_all_verb", Args::default())
            .await?;
        if !owner.is_none()
            && (!contains(
                world,
                &homes,
                &call(
                    world,
                    "hermes_cli.gateway_lifecycle_guards:Path",
                    Args::new([world.get(&owner, "home").await?]),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(
                    &homes,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_lifecycle_guards:Path",
                        Args::new([world.get(&owner, "home").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(homes.clone())
    })
}

/// `hermes_cli.gateway_lifecycle_guards:refusal_lines`
fn refusal_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let homes = locals.take("homes");
        let flag_hint = locals.take("flag_hint");
        let profile = locals.take("profile");
        let mut each_1 = Each::of(world, &homes).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let home = thing_2;
            let work = call(
                world,
                "hermes_cli.gateway_lifecycle_guards:live_work",
                Args::new([home.clone(), profile.clone()]),
            )
            .await?;
            if !work.is_none() {
                return call(
                    world,
                    "hermes_cli.gateway_lifecycle_guards:_work_lines",
                    Args::new([verb.clone(), home.clone(), work.clone(), flag_hint.clone()]),
                )
                .await;
            }
        }
        Ok(list(vec![]))
    })
}

/// `hermes_cli.gateway_lifecycle_guards:_work_lines`
fn work_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let home = locals.take("home");
        let work = locals.take("work");
        let flag_hint = locals.take("flag_hint");
        let describe_active_work_unit = world
            .look_up("hermes_cli.update_cmd_drain_report:describe_active_work_unit")
            .await?;
        let units = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = world
                    .call(&work, "get", Args::new([text("active_work")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let u = thing_3;
                if !(world.is_instance(&u, &world.name("builtins:dict")?).await?) {
                    continue;
                }
                all_1.push(u.clone());
            }
            all_1
        });
        let count = call(
            world,
            "builtins:max",
            Args::new([
                call(world, "builtins:len", Args::new([units.clone()])).await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_5 = world
                            .call(&work, "get", Args::new([text("active_agents")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
            ]),
        )
        .await?;
        if !world.is_true(&count).await? {
            return Ok(list(vec![]));
        }
        let mut lines = list(vec![{
            let mut shown_6 = String::new();
            shown_6.push_str("Refusing to ");
            shown_6 += &shown(world, &verb, ' ', "").await?;
            shown_6.push_str(" the gateway: ");
            shown_6 += &shown(world, &count, ' ', "").await?;
            shown_6.push_str(" live session(s) would be interrupted.");
            Val::from(shown_6)
        }]);
        lines = change(
            world,
            Op::Add,
            &lines,
            &list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &units).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let u = thing_9;
                    all_7.push({
                        let mut shown_10 = String::new();
                        shown_10.push_str("  • ");
                        shown_10 += &shown(
                            world,
                            &world
                                .call(
                                    &describe_active_work_unit,
                                    "__call__",
                                    Args::new([u.clone(), home.clone()]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_10)
                    });
                }
                all_7
            }),
        )
        .await?;
        if !world.is_true(&units).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("  • ");
                        shown_11 += &shown(world, &count, ' ', "").await?;
                        shown_11.push_str(" active agent run(s) (this gateway does not name them)");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
        }
        lines = change(
            world,
            Op::Add,
            &lines,
            &list(vec![
                text("  Let them finish, or interrupt them deliberately:"),
                {
                    let mut shown_12 = String::new();
                    shown_12.push_str("    ");
                    shown_12 += &shown(
                        world,
                        &world
                            .call(
                                &flag_hint,
                                "format",
                                Args::default().with("verb", verb.clone()),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_12.push_str("   # interrupts ");
                    shown_12 += &shown(world, &count, ' ', "").await?;
                    shown_12.push_str(" live session(s)");
                    Val::from(shown_12)
                },
            ]),
        )
        .await?;
        Ok(lines.clone())
    })
}

/// `hermes_cli.gateway_lifecycle_guards:refuse_while_sessions_live`
fn refuse_while_sessions_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let args_ = locals.take("args");
        let host_home = locals.take("host_home");
        let profile = locals.take("profile");
        let mut lines = Val::None;
        if world.is_true(&profile).await? {
            let hint = {
                let mut shown_1 = String::new();
                shown_1.push_str("hermes -p ");
                shown_1 += &shown(world, &profile, ' ', "").await?;
                shown_1.push_str(" gateway {verb} ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_lifecycle_guards:INTERRUPT_FLAG")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            };
            lines = call(
                world,
                "hermes_cli.gateway_lifecycle_guards:refusal_lines",
                Args::new([
                    verb.clone(),
                    list(vec![
                        call(
                            world,
                            "hermes_cli.gateway_lifecycle_guards:Path",
                            Args::new([host_home.clone()]),
                        )
                        .await?,
                    ]),
                ])
                .with("profile", profile.clone())
                .with("flag_hint", hint.clone()),
            )
            .await?;
        } else {
            lines = call(
                world,
                "hermes_cli.gateway_lifecycle_guards:refusal_lines",
                Args::new([
                    verb.clone(),
                    call(
                        world,
                        "hermes_cli.gateway_lifecycle_guards:_candidate_homes",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        if !world.is_true(&lines).await? {
            return Ok(Val::None);
        }
        let print_error = world.look_up("hermes_cli.gateway:print_error").await?;
        let print_warning = world.look_up("hermes_cli.gateway:print_warning").await?;
        let mut line = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("interrupt"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &print_warning,
                    "__call__",
                    Args::new([world
                        .call(
                            &item(world, &lines, &Val::Int(0)).await?,
                            "replace",
                            Args::new([
                                {
                                    let mut shown_2 = String::new();
                                    shown_2.push_str("Refusing to ");
                                    shown_2 += &shown(world, &verb, ' ', "").await?;
                                    shown_2.push_str(" the gateway");
                                    Val::from(shown_2)
                                },
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("--yes: ");
                                    shown_3 += &shown(world, &verb, ' ', "").await?;
                                    shown_3.push_str(" proceeds");
                                    Val::from(shown_3)
                                },
                            ]),
                        )
                        .await?]),
                )
                .await?;
            let mut each_4 = Each::of(
                world,
                &item(
                    world,
                    &lines,
                    &slice(world, Val::Int(1), Val::Int(-2), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                line = thing_5;
                call(world, "builtins:print", Args::new([line.clone()])).await?;
            }
            return Ok(Val::None);
        }
        if world
            .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
            .await?
            && world
                .is_true(&call(world, "sys:stdout.isatty", Args::default()).await?)
                .await?
        {
            let prompt_yes_no = world.look_up("hermes_cli.cli_output:prompt_yes_no").await?;
            world
                .call(
                    &print_warning,
                    "__call__",
                    Args::new([world
                        .call(
                            &item(world, &lines, &Val::Int(0)).await?,
                            "replace",
                            Args::new([
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("Refusing to ");
                                    shown_6 += &shown(world, &verb, ' ', "").await?;
                                    shown_6.push_str(" the gateway");
                                    Val::from(shown_6)
                                },
                                {
                                    let mut shown_7 = String::new();
                                    shown_7 += &shown(
                                        world,
                                        &world.call(&verb, "capitalize", Args::default()).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_7.push_str(" the gateway");
                                    Val::from(shown_7)
                                },
                            ]),
                        )
                        .await?]),
                )
                .await?;
            let mut each_8 = Each::of(
                world,
                &item(
                    world,
                    &lines,
                    &slice(world, Val::Int(1), Val::Int(-2), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                line = thing_9;
                call(world, "builtins:print", Args::new([line.clone()])).await?;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &prompt_yes_no,
                            "__call__",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str("Interrupt them and ");
                                shown_10 += &shown(world, &verb, ' ', "").await?;
                                shown_10.push_str(" the gateway?");
                                Val::from(shown_10)
                            }])
                            .with("default", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("  Cancelled: the gateway was not ");
                    shown_11 += &shown(
                        world,
                        &if equal(world, &verb, &text("stop")).await? {
                            text("stopped")
                        } else {
                            text("restarted")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_11.push_str(".");
                    Val::from(shown_11)
                }]),
            )
            .await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        world
            .call(
                &print_error,
                "__call__",
                Args::new([item(world, &lines, &Val::Int(0)).await?]),
            )
            .await?;
        let mut each_12 = Each::of(
            world,
            &item(
                world,
                &lines,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_13) = each_12.next(world).await? {
            line = thing_13;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_lifecycle_guards:_live_work_from_state",
        live_work_from_state
    ),
    code!("hermes_cli.gateway_lifecycle_guards:live_work", live_work),
    code!(
        "hermes_cli.gateway_lifecycle_guards:_candidate_homes",
        candidate_homes
    ),
    code!(
        "hermes_cli.gateway_lifecycle_guards:refusal_lines",
        refusal_lines
    ),
    code!(
        "hermes_cli.gateway_lifecycle_guards:_work_lines",
        work_lines
    ),
    code!(
        "hermes_cli.gateway_lifecycle_guards:refuse_while_sessions_live",
        refuse_while_sessions_live
    ),
];
