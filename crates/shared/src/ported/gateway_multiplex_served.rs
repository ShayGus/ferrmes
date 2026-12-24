//! `hermes_cli.gateway_multiplex_served` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_multiplex_served:live_default_gateway_pid`
fn live_default_gateway_pid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let live_gateway_pid_for_home = world
            .look_up("gateway.status:live_gateway_pid_for_home")
            .await?;
        world
            .call(
                &live_gateway_pid_for_home,
                "__call__",
                Args::new([world
                    .call(&get_default_hermes_root, "__call__", Args::default())
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.gateway_multiplex_served:recorded_served_profiles`
fn recorded_served_profiles(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_root = locals.take("default_root");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
        if call(
            world,
            "hermes_cli.gateway_multiplex_served:live_default_gateway_pid",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return Ok(Val::None);
        }
        let runtime = world
            .call(
                &read_runtime_status,
                "__call__",
                Args::new([op(
                    world,
                    Op::Div,
                    &{
                        let first_1 = default_root.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world
                                .call(&get_default_hermes_root, "__call__", Args::default())
                                .await?
                        }
                    },
                    &text("gateway_state.json"),
                )
                .await?]),
            )
            .await?;
        let served = world
            .call(
                &{
                    let first_2 = runtime.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("served_profiles")]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&served, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &served).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let p = thing_5;
                        all_3.push(call(world, "builtins:str", Args::new([p.clone()])).await?);
                    }
                    all_3
                })
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_multiplex_served:multiplexer_served_secondaries`
fn multiplexer_served_secondaries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = call(
                    world,
                    "hermes_cli.gateway_multiplex_served:recorded_served_profiles",
                    Args::default(),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world.is_true(&p).await? && (!equal(world, &p, &text("default")).await?)) {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.gateway_multiplex_served:served_profile_unserved_platforms`
fn served_profile_unserved_platforms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
        if !world.is_true(&profile).await?
            || (call(
                world,
                "hermes_cli.gateway_multiplex_served:live_default_gateway_pid",
                Args::default(),
            )
            .await?
            .is_none())
        {
            return Ok(NewDict::default().done());
        }
        let runtime = {
            let first_1 = world
                .call(
                    &read_runtime_status,
                    "__call__",
                    Args::new([op(
                        world,
                        Op::Div,
                        &world
                            .call(&get_default_hermes_root, "__call__", Args::default())
                            .await?,
                        &text("gateway_state.json"),
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let platforms = world
            .call(&runtime, "get", Args::new([text("platforms")]))
            .await?;
        if !(world
            .is_instance(&platforms, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let prefix = {
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &profile, ' ', "").await?;
            shown_2.push_str(":");
            Val::from(shown_2)
        };
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world.call(&platforms, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let entry = part_7;
                if !(world
                    .is_instance(&key, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&key, "startswith", Args::new([prefix.clone()]))
                                .await?,
                        )
                        .await?
                    && world
                        .is_instance(&entry, &world.name("builtins:dict")?)
                        .await?
                    && (contains(
                        world,
                        &set(
                            world,
                            vec![text("multiplex_shared_ingress"), text("whatsapp_unpaired")],
                        )
                        .await?,
                        &world
                            .call(&entry, "get", Args::new([text("error_code")]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                new_3.put(
                    item(
                        world,
                        &key,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_8 = world
                                .call(&entry, "get", Args::new([text("error_message")]))
                                .await?;
                            if world.is_true(&first_8).await? {
                                first_8
                            } else {
                                text("not served under multiplex")
                            }
                        }]),
                    )
                    .await?,
                );
            }
            new_3.done()
        })
    })
}

/// `hermes_cli.gateway_multiplex_served:served_profile_ingress_urls`
fn served_profile_ingress_urls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
        let shared_listener_mirror_platforms = world
            .look_up("gateway.status:shared_listener_mirror_platforms")
            .await?;
        if call(
            world,
            "hermes_cli.gateway_multiplex_served:live_default_gateway_pid",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return Ok(NewDict::default().done());
        }
        let runtime = {
            let first_1 = world
                .call(
                    &read_runtime_status,
                    "__call__",
                    Args::new([op(
                        world,
                        Op::Div,
                        &world
                            .call(&get_default_hermes_root, "__call__", Args::default())
                            .await?,
                        &text("gateway_state.json"),
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let platforms = world
            .call(&runtime, "get", Args::new([text("platforms")]))
            .await?;
        if !(world
            .is_instance(&platforms, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let urls = NewDict::default().done();
        let mut entry = Val::None;
        let mut name = Val::None;
        let mut platform = Val::None;
        let mut each_2 = Each::of(
            world,
            &world.call(&platforms, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key = part_4;
            entry = part_5;
            if !(world
                .is_instance(&key, &world.name("builtins:str")?)
                .await?
                && (contains(world, &key, &text(":")).await?)
                && world
                    .is_instance(&entry, &world.name("builtins:dict")?)
                    .await?)
            {
                continue;
            }
            let url = world
                .call(&entry, "get", Args::new([text("ingress_url")]))
                .await?;
            if !world.is_true(&url).await?
                || (contains(
                    world,
                    &Val::tuple([text("fatal"), text("disconnected"), text("stopped")]),
                    &world
                        .call(&entry, "get", Args::new([text("state")]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let [part_6, part_7] = unpack(
                world,
                &world
                    .call(&key, "split", Args::new([text(":"), Val::Int(1)]))
                    .await?,
            )
            .await?;
            name = part_6;
            platform = part_7;
            if world.is_true(&profile).await? && (!equal(world, &name, &profile).await?) {
                continue;
            }
            let new_8 = call(world, "builtins:str", Args::new([url.clone()])).await?;
            put_item(
                world,
                &world
                    .call(
                        &urls,
                        "setdefault",
                        Args::new([name.clone(), NewDict::default().done()]),
                    )
                    .await?,
                &platform,
                new_8,
            )
            .await?;
        }
        let served = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &{
                let first_12 = world
                    .call(&runtime, "get", Args::new([text("served_profiles")]))
                    .await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let p = thing_11;
                if !(world.is_true(&p).await? && (!equal(world, &p, &text("default")).await?)) {
                    continue;
                }
                all_9.push(call(world, "builtins:str", Args::new([p.clone()])).await?);
            }
            all_9
        });
        let mut each_13 = Each::of(
            world,
            &if !world.is_true(&profile).await? {
                served.clone()
            } else {
                list({
                    let mut all_15 = Vec::new();
                    let mut each_16 = Each::of(world, &served).await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let p = thing_17;
                        if !(equal(world, &p, &profile).await?) {
                            continue;
                        }
                        all_15.push(p.clone());
                    }
                    all_15
                })
            },
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            name = thing_14;
            let mut each_18 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &shared_listener_mirror_platforms,
                                "__call__",
                                Args::new([runtime.clone(), name.clone()]),
                            )
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_19) = each_18.next(world).await? {
                let [part_20, part_21] = unpack(world, &thing_19).await?;
                platform = part_20;
                entry = part_21;
                if world
                    .is_true(
                        &world
                            .call(&entry, "get", Args::new([text("ingress_url")]))
                            .await?,
                    )
                    .await?
                {
                    let new_22 = call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &entry, &text("ingress_url")).await?]),
                    )
                    .await?;
                    put_item(
                        world,
                        &world
                            .call(
                                &urls,
                                "setdefault",
                                Args::new([name.clone(), NewDict::default().done()]),
                            )
                            .await?,
                        &platform,
                        new_22,
                    )
                    .await?;
                }
            }
        }
        Ok(urls.clone())
    })
}

/// `hermes_cli.gateway_multiplex_served:format_ingress_url_lines`
fn format_ingress_url_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let urls = locals.take("urls");
        let indent = locals.take("indent");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&urls, "items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let platform = part_4;
                let url = part_5;
                all_1.push({
                    let mut shown_6 = String::new();
                    shown_6 += &shown(world, &indent, ' ', "").await?;
                    shown_6 += &shown(world, &platform, ' ', "").await?;
                    shown_6.push_str(": ");
                    shown_6 += &shown(world, &url, ' ', "").await?;
                    Val::from(shown_6)
                });
            }
            all_1
        }))
    })
}

/// `hermes_cli.gateway_multiplex_served:notify_multiplexer_profiles_changed`
fn notify_multiplexer_profiles_changed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let timeout = locals.take("timeout");
        let mut answer = Val::None;
        let mut done_1 = block(async {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            let rescan_gateway_profiles = world
                .look_up("gateway.control_socket:rescan_gateway_profiles")
                .await?;
            if call(
                world,
                "hermes_cli.gateway_multiplex_served:live_default_gateway_pid",
                Args::default(),
            )
            .await?
            .is_none()
            {
                return Ok(Flow::Return(Val::None));
            }
            answer = world
                .call(
                    &rescan_gateway_profiles,
                    "__call__",
                    Args::new([world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?])
                    .with("timeout", timeout.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_multiplex_served:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("multiplexer rescan notification failed for %r"),
                                profile_name.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        if !(world
            .is_instance(&answer, &world.name("builtins:dict")?)
            .await?)
            || matches!(
                world
                    .call(&answer, "get", Args::new([text("multiplex")]))
                    .await?,
                Val::Bool(false)
            )
        {
            return Ok(Val::None);
        }
        let served = world
            .call(&answer, "get", Args::new([text("served_profiles")]))
            .await?;
        Ok(
            if world
                .is_instance(&served, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &served).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let p = thing_5;
                        all_3.push(call(world, "builtins:str", Args::new([p.clone()])).await?);
                    }
                    all_3
                })
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_multiplex_served:live_default_gateway_pid",
        live_default_gateway_pid
    ),
    code!(
        "hermes_cli.gateway_multiplex_served:recorded_served_profiles",
        recorded_served_profiles
    ),
    code!(
        "hermes_cli.gateway_multiplex_served:multiplexer_served_secondaries",
        multiplexer_served_secondaries
    ),
    code!(
        "hermes_cli.gateway_multiplex_served:served_profile_unserved_platforms",
        served_profile_unserved_platforms
    ),
    code!(
        "hermes_cli.gateway_multiplex_served:served_profile_ingress_urls",
        served_profile_ingress_urls
    ),
    code!(
        "hermes_cli.gateway_multiplex_served:format_ingress_url_lines",
        format_ingress_url_lines
    ),
    code!(
        "hermes_cli.gateway_multiplex_served:notify_multiplexer_profiles_changed",
        notify_multiplexer_profiles_changed
    ),
];
