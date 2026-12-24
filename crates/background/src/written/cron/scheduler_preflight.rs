//! `cron.scheduler_preflight` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_preflight:_primary_profile_routes_for_current_home`
fn primary_profile_routes_for_current_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        item(
            world,
            &call(
                world,
                "cron.scheduler_preflight:_primary_route_tables_for_current_home",
                Args::default(),
            )
            .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `cron.scheduler_preflight:_delivery_platform_routed_from_primary_gateway`
fn delivery_platform_routed_from_primary_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let platform_key = world.call(&platform_name, "lower", Args::default()).await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "cron.scheduler_preflight:_primary_profile_routes_for_current_home",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let route = thing_4;
                if equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&route, "platform").await?]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &platform_key,
                )
                .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `cron.scheduler_preflight:_snapshot`
fn snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let mut done_3 = block(async {
                return Ok(Flow::Return(
                    call(world, "builtins:tuple", Args::new([items.clone()])).await?,
                ));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:RuntimeError")?).await? {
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
        }
        call(world, "builtins:tuple", Args::new([items.clone()])).await
    })
}

/// `cron.scheduler_preflight:SharedRouteAdapters._dispatch_winner`
fn shared_route_adapters_dispatch_winner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let route = locals.take("route");
        let mut matched = locals.take("matched");
        let platform_key = locals.take("platform_key");
        let candidates = call(world, "builtins:sorted", Args::new([list({ let mut all_1 = Vec::new();
all_1.extend(world.items(&world.get(&this, "_dispatch_routes").await?).await?);
all_1.extend(world.items(&world.get(&this, "_routes").await?).await?);
all_1 })]).with("key", world.closure("cron.scheduler_preflight:SharedRouteAdapters._dispatch_winner.<locals>.<lambda>", &[], shared_route_adapters_dispatch_winner_lambda, vec![Param { name: "r", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?;
        if equal(world, &platform_key, &text("telegram")).await? {
            matched = {
                let new_2 = NewDict::default();
                new_2.all(&matched, world).await?;
                new_2.put(
                    text("user_id"),
                    item(world, &matched, &text("chat_id")).await?,
                );
                new_2.done()
            };
        }
        Ok({
            let mut found_3 = None;
            let mut each_5 = Each::of(world, &candidates).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let r = thing_6;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &r,
                                "matches",
                                Args::new([call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&route, "platform").await?]),
                                )
                                .await?])
                                .all_named(
                                    &{
                                        let new_7 = NewDict::default();
                                        new_7.all(&matched, world).await?;
                                        new_7.put(
                                            text("guild_id"),
                                            world.get(&r, "guild_id").await?,
                                        );
                                        new_7.done()
                                    },
                                    world,
                                )
                                .await?,
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_3 = Some(r.clone());
                break 'search_4;
            }
            match found_3 {
                Some(found_3) => found_3,
                None => route.clone(),
            }
        })
    })
}

/// `cron.scheduler_preflight:SharedRouteAdapters._dispatch_winner.<locals>.<lambda>`
fn shared_route_adapters_dispatch_winner_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        Ok(world.get(&r, "specificity").await?)
    })
}

/// `cron.scheduler_preflight:_preflight_check_delivery`
fn preflight_check_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let deliver_value = world
            .call(
                &world.look_up("cron.scheduler_preflight:_delivery").await?,
                "_normalize_deliver_value",
                Args::new([world
                    .call(&job, "get", Args::new([text("deliver"), text("local")]))
                    .await?]),
            )
            .await?;
        let failure_deliver_value = world
            .call(
                &world.look_up("cron.scheduler_preflight:_delivery").await?,
                "_normalize_deliver_value",
                Args::new([world
                    .call(
                        &world.look_up("cron.scheduler_preflight:_delivery").await?,
                        "_delivery_lane_value",
                        Args::new([job.clone()]).with("for_failure", Val::Bool(true)),
                    )
                    .await?]),
            )
            .await?;
        let lane_values = list(vec![Val::tuple([deliver_value.clone(), Val::Bool(false)])]);
        if !equal(world, &failure_deliver_value, &deliver_value).await? {
            world
                .call(
                    &lane_values,
                    "append",
                    Args::new([Val::tuple([failure_deliver_value.clone(), Val::Bool(true)])]),
                )
                .await?;
        }
        let platform_parts = list(vec![]);
        let mut part = Val::None;
        let mut token = Val::None;
        let mut target = Val::None;
        let mut error = Val::None;
        let mut each_1 = Each::of(world, &lane_values).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let lane_value = part_3;
            let failure_only = part_4;
            let mut each_5 = Each::of(
                world,
                &world
                    .call(&lane_value, "split", Args::new([text(",")]))
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                part = thing_6;
                part = world.call(&part, "strip", Args::default()).await?;
                if !world.is_true(&part).await?
                    || (equal(
                        world,
                        &world.call(&part, "lower", Args::default()).await?,
                        &text("local"),
                    )
                    .await?)
                {
                    continue;
                }
                if !world
                    .call(
                        &world.look_up("cron.scheduler_preflight:_delivery").await?,
                        "parse_bot_chat_deliver_token",
                        Args::new([part.clone()]),
                    )
                    .await?
                    .is_none()
                {
                    continue;
                }
                if !world
                    .call(
                        &world.look_up("cron.scheduler_preflight:_delivery").await?,
                        "parse_room_deliver_token",
                        Args::new([part.clone()]),
                    )
                    .await?
                    .is_none()
                {
                    continue;
                }
                if world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("cron.scheduler_preflight:_inbox").await?,
                                "is_inbox_token",
                                Args::new([part.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    continue;
                }
                let mut each_7 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("cron.scheduler_preflight:_delivery").await?,
                            "_expand_routing_tokens",
                            Args::new([part.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    token = thing_8;
                    let [part_9, part_10] = unpack(
                        world,
                        &world
                            .call(
                                &world.look_up("cron.scheduler_preflight:_delivery").await?,
                                "resolve_cron_destination",
                                Args::new([job.clone(), token.clone()]).with(
                                    "from_broadcast",
                                    Val::Bool(
                                        contains(
                                            world,
                                            &world
                                                .get(
                                                    &world
                                                        .look_up(
                                                            "cron.scheduler_preflight:_delivery",
                                                        )
                                                        .await?,
                                                    "_ROUTING_TOKENS",
                                                )
                                                .await?,
                                            &world.call(&part, "lower", Args::default()).await?,
                                        )
                                        .await?,
                                    ),
                                ),
                            )
                            .await?,
                    )
                    .await?;
                    target = part_9;
                    error = part_10;
                    if world.is_true(&error).await? && world.is_true(&failure_only).await? {
                        world
                            .call(
                                &world.look_up("cron.scheduler_preflight:logger").await?,
                                "info",
                                Args::new([
                                    text("preflight: failure destination '%s' unresolved: %s"),
                                    token.clone(),
                                    error.clone(),
                                ]),
                            )
                            .await?;
                        continue;
                    }
                    if world.is_true(&error).await? {
                        return Ok({
                            let mut shown_11 = String::new();
                            shown_11.push_str("delivery target '");
                            shown_11 += &shown(world, &token, ' ', "").await?;
                            shown_11.push_str("': ");
                            shown_11 += &shown(world, &error, ' ', "").await?;
                            Val::from(shown_11)
                        });
                    }
                    if (equal(world, &token, &part).await?)
                        && (!contains(
                            world,
                            &set(world, vec![text("origin"), text("all")]).await?,
                            &world.call(&part, "lower", Args::default()).await?,
                        )
                        .await?)
                        && !(world.is_true(&target).await?
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &world
                                                .look_up("cron.scheduler_preflight:_unloaded")
                                                .await?,
                                            "moved_platform_hint",
                                            Args::new([
                                                item(world, &target, &text("platform")).await?
                                            ]),
                                        )
                                        .await?,
                                )
                                .await?)
                    {
                        world
                            .call(
                                &platform_parts,
                                "append",
                                Args::new([world
                                    .call(
                                        &item(
                                            world,
                                            &world
                                                .call(
                                                    &part,
                                                    "split",
                                                    Args::new([text(":"), Val::Int(1)]),
                                                )
                                                .await?,
                                            &Val::Int(0),
                                        )
                                        .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?;
                    }
                }
            }
        }
        if !world.is_true(&platform_parts).await? {
            return Ok(Val::None);
        }
        let mut connected = Val::None;
        let mut load_gateway_config = Val::None;
        let mut gateway_config = Val::None;
        let mut each_12 = Each::of(world, &platform_parts).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let platform_name = thing_13;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("cron.scheduler_preflight:_delivery").await?,
                            "_is_known_delivery_platform",
                            Args::new([platform_name.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok({
                    let mut shown_14 = String::new();
                    shown_14.push_str("delivery platform '");
                    shown_14 += &shown(world, &platform_name, ' ', "").await?;
                    shown_14.push_str("' is not a known cron delivery target. Fix the job's `deliver` value or configure the platform's gateway credentials.");
                    Val::from(shown_14)
                });
            }
            if connected.is_none() {
                let mut done_15 = block(async {
                    load_gateway_config =
                        world.look_up("gateway.config:load_gateway_config").await?;
                    gateway_config = world
                        .call(&load_gateway_config, "__call__", Args::default())
                        .await?;
                    connected = set(world, {
                        let mut all_16 = Vec::new();
                        let mut each_17 = Each::of(
                            world,
                            &world
                                .call(&gateway_config, "get_connected_platforms", Args::default())
                                .await?,
                        )
                        .await?;
                        while let Some(thing_18) = each_17.next(world).await? {
                            let p = thing_18;
                            all_16.push(world.get(&p, "value").await?);
                        }
                        all_16
                    })
                    .await?;
                    connected = change(
                        world,
                        Op::Or,
                        &connected,
                        &world
                            .call(
                                &world.look_up("cron.scheduler_preflight:_delivery").await?,
                                "_relay_fronted_delivery_platforms",
                                Args::new([connected.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_19) = &done_15 {
                    let error_19 = error_19.clone();
                    if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                        done_15 = block(async {
world.call(&world.look_up("cron.scheduler_preflight:logger").await?, "debug", Args::new([text("preflight: gateway config unavailable — skipping delivery credential check")]).with("exc_info", error_19.clone())).await?;
return Ok(Flow::Return(Val::None));
}).await;
                    }
                }
                match done_15? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            if (!contains(world, &connected, &world.call(&platform_name, "lower", Args::default()).await?).await?) && !(world.is_true(&call(world, "cron.scheduler_preflight:_delivery_platform_routed_from_primary_gateway", Args::new([platform_name.clone()])).await?).await?) {
return Ok({ let mut shown_20 = String::new();
shown_20.push_str("delivery platform '");
shown_20 += &shown(world, &platform_name, ' ', "").await?;
shown_20.push_str("' has no gateway credentials configured (not connected). Configure it via `hermes setup` or change the job's `deliver` target.");
Val::from(shown_20) });
}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_preflight:prepare_no_agent_delivery`
fn prepare_no_agent_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let job_id = locals.take("job_id");
        let mut done_1 = block(async {
            let load_hermes_dotenv = world
                .look_up("hermes_cli.env_loader:load_hermes_dotenv")
                .await?;
            world
                .call(
                    &load_hermes_dotenv,
                    "__call__",
                    Args::default().with(
                        "hermes_home",
                        world
                            .call(
                                &world.look_up("cron.scheduler_preflight:_sched").await?,
                                "_get_hermes_home",
                                Args::default(),
                            )
                            .await?,
                    ),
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
                            &world.look_up("cron.scheduler_preflight:logger").await?,
                            "debug",
                            Args::new([
                                text("Job '%s': no_agent .env reload failed"),
                                job_id.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        let mut done_3 = block(async {
            call(
                world,
                "cron.scheduler_preflight:_preflight_check_delivery",
                Args::new([job.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_preflight:logger").await?,
                            "debug",
                            Args::new([
                                text("Job '%s': no_agent delivery dry run failed"),
                                job_id.clone(),
                            ])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_preflight:_primary_profile_routes_for_current_home",
        primary_profile_routes_for_current_home
    ),
    code!(
        "cron.scheduler_preflight:_delivery_platform_routed_from_primary_gateway",
        delivery_platform_routed_from_primary_gateway
    ),
    code!("cron.scheduler_preflight:_snapshot", snapshot),
    code!(
        "cron.scheduler_preflight:SharedRouteAdapters._dispatch_winner",
        shared_route_adapters_dispatch_winner
    ),
    code!(
        "cron.scheduler_preflight:_preflight_check_delivery",
        preflight_check_delivery
    ),
    code!(
        "cron.scheduler_preflight:prepare_no_agent_delivery",
        prepare_no_agent_delivery
    ),
];
