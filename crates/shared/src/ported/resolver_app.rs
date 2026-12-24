//! `hermes_platform.resolver.app` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_platform.resolver.app:_is_plain_loopback_http`
fn is_plain_loopback_http(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        Ok(Val::Bool(
            (equal(world, &world.get(&parts, "scheme").await?, &text("http")).await?)
                && (contains(
                    world,
                    &world
                        .look_up("hermes_platform.resolver.app:_LOOPBACK_HOSTS")
                        .await?,
                    &world.get(&parts, "hostname").await?,
                )
                .await?)
                && !(world.is_true(&world.get(&parts, "username").await?).await?)
                && !(world.is_true(&world.get(&parts, "password").await?).await?),
        ))
    })
}

/// `hermes_platform.resolver.app:_expand`
fn expand(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "posixpath:expandvars",
            Args::new([call(world, "posixpath:expanduser", Args::new([path.clone()])).await?]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:Endpoint.__repr__`
fn endpoint_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Endpoint(url=");
            shown_1 += &shown(world, &world.get(&this, "url").await?, 'r', "").await?;
            shown_1.push_str(", token=<redacted>)");
            Val::from(shown_1)
        })
    })
}

/// `hermes_platform.resolver.app:AppResolver.name`
fn app_resolver_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "definition.app_id").await
    })
}

/// `hermes_platform.resolver.app:AppResolver.locate`
fn app_resolver_locate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ctx = locals.take("ctx");
        let d = world.get(&this, "definition").await?;
        let found = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&d, "locations").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let loc = thing_3;
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_platform.resolver.app:_locator",
                                Args::new([world.get(&loc, "kind").await?]),
                            )
                            .await?,
                            "__call__",
                            Args::new([d.clone(), loc.clone(), ctx.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let hit = thing_5;
                    all_1.push(hit.clone());
                }
            }
            all_1
        });
        let kind = {
            let mut found_6 = None;
            let mut each_8 = Each::of(world, &found).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                let c = part_10;
                let k = part_11;
                if !(world.is_true(&world.get(&c, "present").await?).await?) {
                    continue;
                }
                found_6 = Some(k.clone());
                break 'search_7;
            }
            match found_6 {
                Some(found_6) => found_6,
                None => text("missing"),
            }
        };
        call(
            world,
            "hermes_platform.resolver.app:Resolution",
            Args::new([
                kind.clone(),
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_12 = Vec::new();
                        let mut each_13 = Each::of(world, &found).await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let [part_15, part_16] = unpack(world, &thing_14).await?;
                            let c = part_15;
                            let _unused = part_16;
                            all_12.push(c.clone());
                        }
                        all_12
                    })]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:AppResolver.inspect`
fn app_resolver_inspect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let res = locals.take("res");
        if !(world.is_true(&world.get(&res, "found").await?).await?) {
            return call(
                world,
                "hermes_platform.resolver.app:Inspection",
                Args::new([
                    world
                        .call(
                            &world
                                .look_up("hermes_platform.resolver.app:Observation")
                                .await?,
                            "not_checked",
                            Args::default(),
                        )
                        .await?,
                    world
                        .call(
                            &world
                                .look_up("hermes_platform.resolver.app:Observation")
                                .await?,
                            "not_checked",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.resolver.app:Inspection",
            Args::default()
                .with(
                    "version",
                    world
                        .call(
                            &this,
                            "_version",
                            Args::new([item(
                                world,
                                &world.get(&res, "command").await?,
                                &Val::Int(0),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .with(
                    "signer",
                    world
                        .call(
                            &world
                                .look_up("hermes_platform.resolver.app:Observation")
                                .await?,
                            "not_checked",
                            Args::default(),
                        )
                        .await?,
                ),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:AppResolver._version`
fn app_resolver_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let kind = world.get(&this, "definition.version_kind").await?;
        let mut done_1 = block(async {
            if equal(world, &kind, &text("none")).await? {
                return Ok(Flow::Return(
                    world
                        .call(
                            &world
                                .look_up("hermes_platform.resolver.app:Observation")
                                .await?,
                            "not_checked",
                            Args::default(),
                        )
                        .await?,
                ));
            }
            if equal(world, &kind, &text("plist")).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_platform.resolver.app:_plist_version",
                        Args::new([path.clone()]),
                    )
                    .await?,
                ));
            }
            if equal(world, &kind, &text("pe_resource")).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_platform.resolver.app:_pe_version",
                        Args::new([path.clone()]),
                    )
                    .await?,
                ));
            }
            if equal(world, &kind, &text("uninstall_registry")).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_platform.resolver.app:_uninstall_registry_version",
                        Args::new([world.get(&this, "definition.version_arg").await?]),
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
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([world
                                .get(
                                    &world
                                        .look_up("hermes_platform.resolver.app:CheckState")
                                        .await?,
                                    "ERROR",
                                )
                                .await?])
                            .with("detail", world.get(&exc, "__class__.__name__").await?),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_platform.resolver.app:Observation",
            Args::new([world
                .get(
                    &world
                        .look_up("hermes_platform.resolver.app:CheckState")
                        .await?,
                    "UNAVAILABLE",
                )
                .await?])
            .with("detail", {
                let mut shown_3 = String::new();
                shown_3.push_str("unknown version kind ");
                shown_3 += &shown(world, &kind, ' ', "").await?;
                Val::from(shown_3)
            }),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:AppResolver.endpoint`
fn app_resolver_endpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let d = world.get(&this, "definition").await?;
        if !equal(
            world,
            &world.get(&d, "liveness_kind").await?,
            &text("server_json"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let session = call(
            world,
            "hermes_platform.resolver.app:_read_server_json",
            Args::new([
                call(
                    world,
                    "hermes_platform.resolver.app:_expand",
                    Args::new([world.get(&d, "liveness_path").await?]),
                )
                .await?,
                d.clone(),
            ]),
        )
        .await?;
        if session.is_none()
            || (!matches!(
                world
                    .get(
                        &call(
                            world,
                            "hermes_platform.resolver.app:_pid_alive",
                            Args::new([world.get(&session, "pid").await?])
                        )
                        .await?,
                        "value"
                    )
                    .await?,
                Val::Bool(true)
            ))
        {
            return Ok(Val::None);
        }
        let endpoint = call(
            world,
            "hermes_platform.resolver.app:_endpoint_observation",
            Args::new([
                world.get(&session, "url").await?,
                world.get(&d, "endpoint_path").await?,
            ]),
        )
        .await?;
        if (!is_same(
            &world.get(&endpoint, "state").await?,
            &world
                .get(
                    &world
                        .look_up("hermes_platform.resolver.app:CheckState")
                        .await?,
                    "PRESENT",
                )
                .await?,
        )) || !(world.is_true(&world.get(&endpoint, "value").await?).await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_platform.resolver.app:Endpoint",
            Args::new([
                world.get(&endpoint, "value").await?,
                world.get(&session, "token").await?,
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:AppResolver.probe`
fn app_resolver_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let effort = locals.take("effort");
        let deadline_s = locals.take("deadline_s");
        let d = world.get(&this, "definition").await?;
        let nc = world
            .call(
                &world
                    .look_up("hermes_platform.resolver.app:Observation")
                    .await?,
                "not_checked",
                Args::default(),
            )
            .await?;
        if !equal(
            world,
            &world.get(&d, "liveness_kind").await?,
            &text("server_json"),
        )
        .await?
        {
            return call(
                world,
                "hermes_platform.resolver.app:Probe",
                Args::default()
                    .with("running", nc.clone())
                    .with("answering", nc.clone())
                    .with("endpoint", nc.clone()),
            )
            .await;
        }
        let session = call(
            world,
            "hermes_platform.resolver.app:_read_server_json",
            Args::new([
                call(
                    world,
                    "hermes_platform.resolver.app:_expand",
                    Args::new([world.get(&d, "liveness_path").await?]),
                )
                .await?,
                d.clone(),
            ]),
        )
        .await?;
        if session.is_none() {
            let absent = call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([
                    world
                        .get(
                            &world
                                .look_up("hermes_platform.resolver.app:CheckState")
                                .await?,
                            "ABSENT",
                        )
                        .await?,
                    Val::Bool(false),
                    text("runtime file missing or unreadable"),
                ]),
            )
            .await?;
            return call(
                world,
                "hermes_platform.resolver.app:Probe",
                Args::default()
                    .with("running", absent.clone())
                    .with("answering", nc.clone())
                    .with(
                        "endpoint",
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([world
                                .get(
                                    &world
                                        .look_up("hermes_platform.resolver.app:CheckState")
                                        .await?,
                                    "ABSENT",
                                )
                                .await?]),
                        )
                        .await?,
                    ),
            )
            .await;
        }
        let running = call(
            world,
            "hermes_platform.resolver.app:_pid_alive",
            Args::new([world.get(&session, "pid").await?]),
        )
        .await?;
        let endpoint_obs = call(
            world,
            "hermes_platform.resolver.app:_endpoint_observation",
            Args::new([
                world.get(&session, "url").await?,
                world.get(&d, "endpoint_path").await?,
            ]),
        )
        .await?;
        if (is_same(
            &effort,
            &world
                .get(
                    &world.look_up("hermes_platform.resolver.app:Effort").await?,
                    "LOCAL",
                )
                .await?,
        )) || (!matches!(world.get(&running, "value").await?, Val::Bool(true)))
            || (!is_same(
                &world.get(&endpoint_obs, "state").await?,
                &world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "PRESENT",
                    )
                    .await?,
            ))
        {
            return call(
                world,
                "hermes_platform.resolver.app:Probe",
                Args::default()
                    .with("running", running.clone())
                    .with("answering", nc.clone())
                    .with("endpoint", endpoint_obs.clone()),
            )
            .await;
        }
        let answering = call(
            world,
            "hermes_platform.resolver.app:_mcp_initialize",
            Args::new([
                session.clone(),
                {
                    let first_1 = world.get(&endpoint_obs, "value").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                deadline_s.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_platform.resolver.app:Probe",
            Args::default()
                .with("running", running.clone())
                .with("answering", answering.clone())
                .with("endpoint", endpoint_obs.clone()),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_present`
fn present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let presence = locals.take("presence");
        let path = locals.take("path");
        if equal(world, &presence, &text("bundle")).await? {
            return Ok({
                let first_1 = call(world, "posixpath:isdir", Args::new([path.clone()])).await?;
                if world.is_true(&first_1).await? {
                    call(
                        world,
                        "posixpath:isfile",
                        Args::new([call(
                            world,
                            "posixpath:join",
                            Args::new([path.clone(), text("Contents"), text("Info.plist")]),
                        )
                        .await?]),
                    )
                    .await?
                } else {
                    first_1
                }
            });
        }
        call(world, "posixpath:isfile", Args::new([path.clone()])).await
    })
}

/// `hermes_platform.resolver.app:_hit`
fn hit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let source = locals.take("source");
        let path = locals.take("path");
        let present = {
            let first_1 = call(world, "posixpath:isabs", Args::new([path.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_platform.resolver.app:_present",
                    Args::new([world.get(&d, "presence").await?, path.clone()]),
                )
                .await?
            } else {
                first_1
            }
        };
        Ok(Val::tuple([
            call(
                world,
                "hermes_platform.resolver.app:Candidate",
                Args::new([path.clone(), source.clone(), present.clone()]),
            )
            .await?,
            text("known_path"),
        ]))
    })
}

/// `hermes_platform.resolver.app:_version_order`
fn version_order(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(world, "re:split", Args::new([text("(\\d+)"), path.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let part = thing_3;
                all_1.push(
                    if world
                        .is_true(&world.call(&part, "isdigit", Args::default()).await?)
                        .await?
                    {
                        Val::tuple([
                            Val::Int(1),
                            call(world, "builtins:int", Args::new([part.clone()])).await?,
                        ])
                    } else {
                        Val::tuple([Val::Int(0), part.clone()])
                    },
                );
            }
            all_1
        }))
    })
}

/// `hermes_platform.resolver.app:_path_hits`
fn path_hits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let loc = locals.take("loc");
        let [part_2, part_3] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_platform.resolver.app:_expand",
                    Args::new([world.get(&loc, "value").await?]),
                )
                .await?,
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("app:");
                    shown_1 += &shown(world, &world.get(&d, "app_id").await?, ' ', "").await?;
                    Val::from(shown_1)
                },
            ]),
        )
        .await?;
        let target = part_2;
        let source = part_3;
        let not_found = list(vec![Val::tuple([
            call(
                world,
                "hermes_platform.resolver.app:Candidate",
                Args::new([target.clone(), source.clone(), Val::Bool(false)]),
            )
            .await?,
            text("known_path"),
        ])]);
        if !(world
            .is_true(&call(world, "posixpath:isabs", Args::new([target.clone()])).await?)
            .await?)
            || (contains(world, &target, &text("%")).await?)
            || (contains(world, &target, &text("$")).await?)
        {
            return Ok(not_found.clone());
        }
        if !contains(world, &target, &text("*")).await? {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_platform.resolver.app:_hit",
                    Args::new([d.clone(), source.clone(), target.clone()]),
                )
                .await?,
            ]));
        }
        let pattern = world
            .call(
                &text("*"),
                "join",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &world.call(&target, "split", Args::new([text("*")])).await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let part = thing_6;
                        all_4.push(call(world, "glob:escape", Args::new([part.clone()])).await?);
                    }
                    all_4
                })]),
            )
            .await?;
        let matches = call(
            world,
            "builtins:sorted",
            Args::new([call(world, "glob:glob", Args::new([pattern.clone()])).await?])
                .with(
                    "key",
                    world
                        .look_up("hermes_platform.resolver.app:_version_order")
                        .await?,
                )
                .with("reverse", Val::Bool(true)),
        )
        .await?;
        Ok({
            let first_7 = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &matches).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let match_ = thing_10;
                    all_8.push(
                        call(
                            world,
                            "hermes_platform.resolver.app:_hit",
                            Args::new([d.clone(), source.clone(), match_.clone()]),
                        )
                        .await?,
                    );
                }
                all_8
            });
            if world.is_true(&first_7).await? {
                first_7
            } else {
                not_found.clone()
            }
        })
    })
}

/// `hermes_platform.resolver.app:_command_hits`
fn command_hits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let loc = locals.take("loc");
        let ctx = locals.take("ctx");
        let res = call(
            world,
            "hermes_platform.resolver.app:locate_command",
            Args::new([world.get(&loc, "value").await?, ctx.clone()]),
        )
        .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&res, "candidates").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let c = thing_3;
                all_1.push(Val::tuple([
                    call(
                        world,
                        "hermes_platform.resolver.app:Candidate",
                        Args::new([
                            world.get(&c, "value").await?,
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("app:");
                                shown_4 +=
                                    &shown(world, &world.get(&d, "app_id").await?, ' ', "").await?;
                                shown_4.push_str(":");
                                shown_4 +=
                                    &shown(world, &world.get(&loc, "kind").await?, ' ', "").await?;
                                Val::from(shown_4)
                            },
                            world.get(&c, "present").await?,
                        ]),
                    )
                    .await?,
                    text("path_executable"),
                ]));
            }
            all_1
        }))
    })
}

/// `hermes_platform.resolver.app:_uninstall_hits`
fn uninstall_hits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let loc = locals.take("loc");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_platform.resolver.app:_uninstall_entries",
                    Args::new([world.get(&loc, "value").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(&entry, "get", Args::new([text("InstallLocation")]))
                            .await?,
                    )
                    .await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &entry, &text("InstallLocation")).await?,
                                    "startswith",
                                    Args::new([Val::tuple([text("\\\\"), text("//")])]),
                                )
                                .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_1.push(
                    call(
                        world,
                        "hermes_platform.resolver.app:_hit",
                        Args::new([
                            d.clone(),
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("app:");
                                shown_4 +=
                                    &shown(world, &world.get(&d, "app_id").await?, ' ', "").await?;
                                shown_4.push_str(":");
                                shown_4 +=
                                    &shown(world, &world.get(&loc, "kind").await?, ' ', "").await?;
                                Val::from(shown_4)
                            },
                            call(
                                world,
                                "posixpath:join",
                                Args::new([
                                    item(world, &entry, &text("InstallLocation")).await?,
                                    world.get(&loc, "file").await?,
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_platform.resolver.app:_in_dirs`
fn in_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dirs = locals.shared("dirs");
        let hits = world.closure(
            "hermes_platform.resolver.app:_in_dirs.<locals>.hits",
            &[],
            in_dirs_hits,
            vec![
                Param {
                    name: "d",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "loc",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "ctx",
                    kind: "",
                    default: None,
                },
            ],
            &[("dirs", &dirs)],
        );
        Ok(hits.clone())
    })
}

/// `hermes_platform.resolver.app:_in_dirs.<locals>.hits`
fn in_dirs_hits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let loc = locals.take("loc");
        let dirs = locals.shared("dirs");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&dirs.get(), "__call__", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let root = thing_3;
                all_1.push(
                    call(
                        world,
                        "hermes_platform.resolver.app:_hit",
                        Args::new([
                            d.clone(),
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("app:");
                                shown_4 +=
                                    &shown(world, &world.get(&d, "app_id").await?, ' ', "").await?;
                                shown_4.push_str(":");
                                shown_4 +=
                                    &shown(world, &world.get(&loc, "kind").await?, ' ', "").await?;
                                Val::from(shown_4)
                            },
                            call(
                                world,
                                "posixpath:join",
                                Args::new([
                                    call(
                                        world,
                                        "hermes_platform.resolver.app:_expand",
                                        Args::new([root.clone()]),
                                    )
                                    .await?,
                                    world.get(&loc, "value").await?,
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_platform.resolver.app:_locator`
fn locator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        Ok(if equal(world, &kind, &text("path")).await? {
            world
                .look_up("hermes_platform.resolver.app:_path_hits")
                .await?
        } else {
            world
                .get(
                    &item(
                        world,
                        &world
                            .look_up("hermes_platform.resolver.app:LOCATION_KINDS")
                            .await?,
                        &kind,
                    )
                    .await?,
                    "locate",
                )
                .await?
        })
    })
}

/// `hermes_platform.resolver.app:_plist_version`
fn plist_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bundle = locals.take("bundle");
        let mut info = Val::None;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([
                call(
                    world,
                    "posixpath:join",
                    Args::new([bundle.clone(), text("Contents"), text("Info.plist")]),
                )
                .await?,
                text("rb"),
            ]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let fh = entered_3;
            info = call(world, "plistlib:load", Args::new([fh.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let value = {
            let first_4 = world
                .call(
                    &info,
                    "get",
                    Args::new([text("CFBundleShortVersionString")]),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                world
                    .call(&info, "get", Args::new([text("CFBundleVersion")]))
                    .await?
            }
        };
        if !world.is_true(&value).await? {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("no version key in Info.plist")),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.resolver.app:Observation",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "PRESENT",
                    )
                    .await?,
                call(world, "builtins:str", Args::new([value.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_pe_version`
fn pe_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("pe_resource needs Windows")),
            )
            .await;
        }
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let ver = world.get(&ctypes, "windll.version").await?;
        let new_1 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&wintypes, "DWORD").await?]),
                )
                .await?,
        ]);
        world
            .set(
                &world.get(&ver, "GetFileVersionInfoSizeW").await?,
                "argtypes",
                new_1,
            )
            .await?;
        let new_2 = world.get(&wintypes, "DWORD").await?;
        world
            .set(
                &world.get(&ver, "GetFileVersionInfoSizeW").await?,
                "restype",
                new_2,
            )
            .await?;
        let size = world
            .call(
                &ver,
                "GetFileVersionInfoSizeW",
                Args::new([path.clone(), Val::None]),
            )
            .await?;
        if !world.is_true(&size).await? {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("no version resource")),
            )
            .await;
        }
        let buf = world
            .call(&ctypes, "create_string_buffer", Args::new([size.clone()]))
            .await?;
        let new_3 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&ctypes, "c_void_p").await?,
        ]);
        world
            .set(
                &world.get(&ver, "GetFileVersionInfoW").await?,
                "argtypes",
                new_3,
            )
            .await?;
        let new_4 = world.get(&wintypes, "BOOL").await?;
        world
            .set(
                &world.get(&ver, "GetFileVersionInfoW").await?,
                "restype",
                new_4,
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &ver,
                        "GetFileVersionInfoW",
                        Args::new([path.clone(), Val::Int(0), size.clone(), buf.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "ERROR",
                    )
                    .await?])
                .with("detail", text("GetFileVersionInfoW failed")),
            )
            .await;
        }
        let ptr = world.call(&ctypes, "c_void_p", Args::default()).await?;
        let length = world.call(&wintypes, "UINT", Args::default()).await?;
        let new_5 = list(vec![
            world.get(&ctypes, "c_void_p").await?,
            world.get(&wintypes, "LPCWSTR").await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&ctypes, "c_void_p").await?]),
                )
                .await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&wintypes, "UINT").await?]),
                )
                .await?,
        ]);
        world
            .set(&world.get(&ver, "VerQueryValueW").await?, "argtypes", new_5)
            .await?;
        let new_6 = world.get(&wintypes, "BOOL").await?;
        world
            .set(&world.get(&ver, "VerQueryValueW").await?, "restype", new_6)
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &ver,
                        "VerQueryValueW",
                        Args::new([
                            buf.clone(),
                            text("\\"),
                            world
                                .call(&ctypes, "byref", Args::new([ptr.clone()]))
                                .await?,
                            world
                                .call(&ctypes, "byref", Args::new([length.clone()]))
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
            || !(world.is_true(&world.get(&ptr, "value").await?).await?)
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("no fixed file info")),
            )
            .await;
        }
        let ms = world
            .get(
                &world
                    .call(
                        &ctypes,
                        "cast",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &world.get(&ptr, "value").await?,
                                &Val::Int(8),
                            )
                            .await?,
                            world
                                .call(
                                    &ctypes,
                                    "POINTER",
                                    Args::new([world.get(&wintypes, "DWORD").await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                "contents.value",
            )
            .await?;
        let ls = world
            .get(
                &world
                    .call(
                        &ctypes,
                        "cast",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &world.get(&ptr, "value").await?,
                                &Val::Int(12),
                            )
                            .await?,
                            world
                                .call(
                                    &ctypes,
                                    "POINTER",
                                    Args::new([world.get(&wintypes, "DWORD").await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                "contents.value",
            )
            .await?;
        call(
            world,
            "hermes_platform.resolver.app:Observation",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "PRESENT",
                    )
                    .await?,
                {
                    let mut shown_7 = String::new();
                    shown_7 += &shown(
                        world,
                        &op(world, Op::Right, &ms, &Val::Int(16)).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str(".");
                    shown_7 += &shown(
                        world,
                        &op(world, Op::And, &ms, &Val::Int(65_535)).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str(".");
                    shown_7 += &shown(
                        world,
                        &op(world, Op::Right, &ls, &Val::Int(16)).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str(".");
                    shown_7 += &shown(
                        world,
                        &op(world, Op::And, &ls, &Val::Int(65_535)).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_7)
                },
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_uninstall_values`
fn uninstall_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let winreg = world.look_up("winreg").await?;
        let values = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("DisplayName"),
                text("DisplayVersion"),
                text("InstallLocation"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value_name = thing_2;
            let mut done_3 = block(async {
                put_item(
                    world,
                    &values,
                    &value_name,
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(
                            world,
                            &world
                                .call(
                                    &winreg,
                                    "QueryValueEx",
                                    Args::new([entry.clone(), value_name.clone()]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?]),
                    )
                    .await?,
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
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(values.clone())
    })
}

/// `hermes_platform.resolver.app:_uninstall_entry`
fn uninstall_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let index = locals.take("index");
        let winreg = world.look_up("winreg").await?;
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &winreg,
                    "OpenKey",
                    Args::new([
                        key.clone(),
                        world
                            .call(&winreg, "EnumKey", Args::new([key.clone(), index.clone()]))
                            .await?,
                    ]),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let entry = entered_4;
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_platform.resolver.app:_uninstall_values",
                        Args::new([entry.clone()]),
                    )
                    .await?,
                ));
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
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `hermes_platform.resolver.app:_uninstall_entries`
fn uninstall_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display_name_prefix = locals.take("display_name_prefix");
        let winreg = world.look_up("winreg").await?;
        let roots = Val::tuple([
            Val::tuple([
                world.get(&winreg, "HKEY_LOCAL_MACHINE").await?,
                text("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
            ]),
            Val::tuple([
                world.get(&winreg, "HKEY_LOCAL_MACHINE").await?,
                text("SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
            ]),
            Val::tuple([
                world.get(&winreg, "HKEY_CURRENT_USER").await?,
                text("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
            ]),
        ]);
        let mut key = Val::None;
        let mut count = Val::None;
        let mut i = Val::None;
        let mut values = Val::None;
        let mut each_1 = Each::of(world, &roots).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let hive = part_3;
            let root = part_4;
            let mut done_5 = block(async {
                let scope_6 = world
                    .call(&winreg, "OpenKey", Args::new([hive.clone(), root.clone()]))
                    .await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    key = entered_8;
                    count = item(
                        world,
                        &world
                            .call(&winreg, "QueryInfoKey", Args::new([key.clone()]))
                            .await?,
                        &Val::Int(0),
                    )
                    .await?;
                    let mut each_9 = Each::of(
                        world,
                        &call(world, "builtins:range", Args::new([count.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        i = thing_10;
                        values = call(
                            world,
                            "hermes_platform.resolver.app:_uninstall_entry",
                            Args::new([key.clone(), i.clone()]),
                        )
                        .await?;
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &values,
                                                "get",
                                                Args::new([text("DisplayName"), text("")]),
                                            )
                                            .await?,
                                        "startswith",
                                        Args::new([display_name_prefix.clone()]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            locals.give(values.clone()).await?;
                        }
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_5 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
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
        }
        Ok(Val::None)
    })
}

/// `hermes_platform.resolver.app:_uninstall_registry_version`
fn uninstall_registry_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display_name_prefix = locals.take("display_name_prefix");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("uninstall_registry needs Windows")),
            )
            .await;
        }
        let entry = call(
            world,
            "builtins:next",
            Args::new([
                call(
                    world,
                    "hermes_platform.resolver.app:_uninstall_entries",
                    Args::new([display_name_prefix.clone()]),
                )
                .await?,
                Val::None,
            ]),
        )
        .await?;
        if entry.is_none() {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "ABSENT",
                    )
                    .await?])
                .with("detail", text("no uninstall entry")),
            )
            .await;
        }
        if !contains(world, &entry, &text("DisplayVersion")).await? {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("entry has no DisplayVersion")),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.resolver.app:Observation",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "PRESENT",
                    )
                    .await?,
                item(world, &entry, &text("DisplayVersion")).await?,
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_Session.__repr__`
fn session_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("_Session(pid=");
            shown_1 += &shown(world, &world.get(&this, "pid").await?, ' ', "").await?;
            shown_1.push_str(", url=");
            shown_1 += &shown(world, &world.get(&this, "url").await?, 'r', "").await?;
            shown_1.push_str(", token=<redacted>)");
            Val::from(shown_1)
        })
    })
}

/// `hermes_platform.resolver.app:_read_server_json`
fn read_server_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let d = locals.take("d");
        let mut data = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone()]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
                data = call(world, "json:load", Args::new([fh.clone()])).await?;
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
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:OSError")?,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let pid = world
            .call(
                &data,
                "get",
                Args::new([world.get(&d, "liveness_pid_key").await?]),
            )
            .await?;
        let url = world
            .call(
                &data,
                "get",
                Args::new([world.get(&d, "liveness_url_key").await?]),
            )
            .await?;
        let token = world
            .call(
                &data,
                "get",
                Args::new([world.get(&d, "liveness_token_key").await?]),
            )
            .await?;
        let valid_pid = {
            let first_10 = Val::Bool(
                world
                    .is_instance(&pid, &world.name("builtins:int")?)
                    .await?,
            );
            if world.is_true(&first_10).await? {
                {
                    let first_9 = Val::Bool(
                        !(world
                            .is_instance(&pid, &world.name("builtins:bool")?)
                            .await?),
                    );
                    if world.is_true(&first_9).await? {
                        Val::Bool('compare: {
                            let side_8 = Val::Int(0);
                            let side_6 = pid.clone();
                            if !(ordered(world, &side_8, &side_6, std::cmp::Ordering::is_lt)
                                .await?)
                            {
                                break 'compare false;
                            }
                            let side_7 = Val::Int(2_147_483_647);
                            if !(ordered(world, &side_6, &side_7, std::cmp::Ordering::is_le)
                                .await?)
                            {
                                break 'compare false;
                            }
                            true
                        })
                    } else {
                        first_9
                    }
                }
            } else {
                first_10
            }
        };
        call(
            world,
            "hermes_platform.resolver.app:_Session",
            Args::default()
                .with(
                    "pid",
                    if world.is_true(&valid_pid).await? {
                        pid.clone()
                    } else {
                        Val::None
                    },
                )
                .with(
                    "url",
                    if world
                        .is_instance(&url, &world.name("builtins:str")?)
                        .await?
                    {
                        url.clone()
                    } else {
                        text("")
                    },
                )
                .with(
                    "token",
                    if world
                        .is_instance(&token, &world.name("builtins:str")?)
                        .await?
                    {
                        token.clone()
                    } else {
                        text("")
                    },
                ),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_pid_alive`
fn pid_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if pid.is_none()
            || world
                .is_instance(&pid, &world.name("builtins:bool")?)
                .await?
            || !('compare: {
                let side_3 = Val::Int(0);
                let side_1 = pid.clone();
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_2 = Val::Int(2_147_483_647);
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("no valid pid in runtime file")),
            )
            .await;
        }
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let ctypes = world.look_up("ctypes").await?;
            let wintypes = world.look_up("ctypes.wintypes").await?;
            let k32 = world.get(&ctypes, "windll.kernel32").await?;
            let new_4 = list(vec![
                world.get(&wintypes, "DWORD").await?,
                world.get(&wintypes, "BOOL").await?,
                world.get(&wintypes, "DWORD").await?,
            ]);
            world
                .set(&world.get(&k32, "OpenProcess").await?, "argtypes", new_4)
                .await?;
            let new_5 = world.get(&wintypes, "HANDLE").await?;
            world
                .set(&world.get(&k32, "OpenProcess").await?, "restype", new_5)
                .await?;
            let handle = world
                .call(
                    &k32,
                    "OpenProcess",
                    Args::new([Val::Int(4096), Val::Bool(false), pid.clone()]),
                )
                .await?;
            if !world.is_true(&handle).await? {
                return call(
                    world,
                    "hermes_platform.resolver.app:Observation",
                    Args::new([
                        world
                            .get(
                                &world
                                    .look_up("hermes_platform.resolver.app:CheckState")
                                    .await?,
                                "ABSENT",
                            )
                            .await?,
                        Val::Bool(false),
                    ]),
                )
                .await;
            }
            let new_6 = list(vec![world.get(&wintypes, "HANDLE").await?]);
            world
                .set(&world.get(&k32, "CloseHandle").await?, "argtypes", new_6)
                .await?;
            world
                .call(&k32, "CloseHandle", Args::new([handle.clone()]))
                .await?;
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([
                    world
                        .get(
                            &world
                                .look_up("hermes_platform.resolver.app:CheckState")
                                .await?,
                            "PRESENT",
                        )
                        .await?,
                    Val::Bool(true),
                ]),
            )
            .await;
        }
        let mut done_7 = block(async {
            call(world, "os:kill", Args::new([pid.clone(), Val::Int(0)])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:ProcessLookupError")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([
                                world
                                    .get(
                                        &world
                                            .look_up("hermes_platform.resolver.app:CheckState")
                                            .await?,
                                        "ABSENT",
                                    )
                                    .await?,
                                Val::Bool(false),
                            ]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_8, &world.name("builtins:PermissionError")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([
                                world
                                    .get(
                                        &world
                                            .look_up("hermes_platform.resolver.app:CheckState")
                                            .await?,
                                        "PRESENT",
                                    )
                                    .await?,
                                Val::Bool(true),
                            ]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_platform.resolver.app:Observation",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "PRESENT",
                    )
                    .await?,
                Val::Bool(true),
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_endpoint_observation`
fn endpoint_observation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_url = locals.take("raw_url");
        let fixed_path = locals.take("fixed_path");
        if !world.is_true(&raw_url).await? {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("no url in runtime file")),
            )
            .await;
        }
        let mut parts = Val::None;
        let mut hostname = Val::None;
        let mut port = Val::None;
        let mut username = Val::None;
        let mut password = Val::None;
        let mut done_1 = block(async {
            parts = call(
                world,
                "hermes_platform.resolver.app:urlsplit",
                Args::new([raw_url.clone()]),
            )
            .await?;
            let [part_2, part_3, part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    world.get(&parts, "hostname").await?,
                    world.get(&parts, "port").await?,
                    world.get(&parts, "username").await?,
                    world.get(&parts, "password").await?,
                ]),
            )
            .await?;
            hostname = part_2;
            port = part_3;
            username = part_4;
            password = part_5;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([world
                                .get(
                                    &world
                                        .look_up("hermes_platform.resolver.app:CheckState")
                                        .await?,
                                    "UNAVAILABLE",
                                )
                                .await?])
                            .with("detail", text("malformed endpoint")),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if (!equal(world, &world.get(&parts, "scheme").await?, &text("http")).await?)
            || world.is_true(&username).await?
            || world.is_true(&password).await?
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with(
                    "detail",
                    text("endpoint must be plain http without userinfo"),
                ),
            )
            .await;
        }
        if hostname.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_platform.resolver.app:_is_plain_loopback_http",
                        Args::new([parts.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("endpoint must be loopback")),
            )
            .await;
        }
        if port.is_none()
            || !('compare: {
                let side_9 = Val::Int(1);
                let side_7 = port.clone();
                if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_8 = Val::Int(65_535);
                if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("endpoint needs a numeric port")),
            )
            .await;
        }
        let host_fmt = if contains(world, &hostname, &text(":")).await? {
            {
                let mut shown_10 = String::new();
                shown_10.push_str("[");
                shown_10 += &shown(world, &hostname, ' ', "").await?;
                shown_10.push_str("]");
                Val::from(shown_10)
            }
        } else {
            hostname.clone()
        };
        let composed = {
            let mut shown_11 = String::new();
            shown_11.push_str("http://");
            shown_11 += &shown(world, &host_fmt, ' ', "").await?;
            shown_11.push_str(":");
            shown_11 += &shown(world, &port, ' ', "").await?;
            shown_11 += &shown(world, &fixed_path, ' ', "").await?;
            Val::from(shown_11)
        };
        let mut rejoined = Val::None;
        let mut done_12 = block(async {
            rejoined = call(
                world,
                "hermes_platform.resolver.app:urlsplit",
                Args::new([composed.clone()]),
            )
            .await?;
            let _unused = world.get(&rejoined, "port").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_12 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:ValueError")?).await? {
                done_12 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([world
                                .get(
                                    &world
                                        .look_up("hermes_platform.resolver.app:CheckState")
                                        .await?,
                                    "UNAVAILABLE",
                                )
                                .await?])
                            .with("detail", text("malformed endpoint path")),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_12? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_platform.resolver.app:_is_plain_loopback_http",
                    Args::new([rejoined.clone()]),
                )
                .await?,
            )
            .await?)
            || (!equal(world, &world.get(&rejoined, "port").await?, &port).await?)
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("endpoint path must stay on loopback")),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.resolver.app:Observation",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "PRESENT",
                    )
                    .await?,
                composed.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_mcp_initialize`
fn mcp_initialize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let endpoint = locals.take("endpoint");
        let deadline_s = locals.take("deadline_s");
        let http = world.look_up("http").await?;
        let mut parts = Val::None;
        let mut port = Val::None;
        let mut done_1 = block(async {
            parts = call(
                world,
                "hermes_platform.resolver.app:urlsplit",
                Args::new([endpoint.clone()]),
            )
            .await?;
            port = world.get(&parts, "port").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([world
                                .get(
                                    &world
                                        .look_up("hermes_platform.resolver.app:CheckState")
                                        .await?,
                                    "UNAVAILABLE",
                                )
                                .await?])
                            .with("detail", text("malformed endpoint")),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if port.is_none()
            || !('compare: {
                let side_5 = Val::Int(1);
                let side_3 = port.clone();
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_4 = Val::Int(65_535);
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_platform.resolver.app:_is_plain_loopback_http",
                        Args::new([parts.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "UNAVAILABLE",
                    )
                    .await?])
                .with("detail", text("endpoint is not a loopback http URL")),
            )
            .await;
        }
        let body = world
            .call(
                &call(
                    world,
                    "json:dumps",
                    Args::new([{
                        let new_6 = NewDict::default();
                        new_6.put(text("jsonrpc"), text("2.0"));
                        new_6.put(text("id"), Val::Int(1));
                        new_6.put(text("method"), text("initialize"));
                        new_6.put(text("params"), {
                            let new_7 = NewDict::default();
                            new_7.put(text("protocolVersion"), text("2025-06-18"));
                            new_7.put(text("capabilities"), NewDict::default().done());
                            new_7.put(text("clientInfo"), {
                                let new_8 = NewDict::default();
                                new_8.put(text("name"), text("hermes"));
                                new_8.put(text("version"), text("probe"));
                                new_8.done()
                            });
                            new_7.done()
                        });
                        new_6.done()
                    }]),
                )
                .await?,
                "encode",
                Args::default(),
            )
            .await?;
        let headers = {
            let new_9 = NewDict::default();
            new_9.put(text("Content-Type"), text("application/json"));
            new_9.put(text("Accept"), text("application/json, text/event-stream"));
            new_9.done()
        };
        if world.is_true(&world.get(&session, "token").await?).await? {
            put_item(world, &headers, &text("Authorization"), {
                let mut shown_10 = String::new();
                shown_10.push_str("Bearer ");
                shown_10 += &shown(world, &world.get(&session, "token").await?, ' ', "").await?;
                Val::from(shown_10)
            })
            .await?;
        }
        let deadline = Shared::of(
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &call(
                    world,
                    "builtins:max",
                    Args::new([Val::Float(0.1), deadline_s.clone()]),
                )
                .await?,
            )
            .await?,
        );
        let remaining = world.closure(
            "hermes_platform.resolver.app:_mcp_initialize.<locals>.remaining",
            &[],
            mcp_initialize_remaining,
            vec![],
            &[("deadline", &deadline)],
        );
        let mut conn = Val::None;
        let mut status = Val::None;
        let mut done_11 = block(async {
            conn = world
                .call(
                    &world.get(&http, "client").await?,
                    "HTTPConnection",
                    Args::new([
                        {
                            let first_12 = world.get(&parts, "hostname").await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                text("127.0.0.1")
                            }
                        },
                        port.clone(),
                    ])
                    .with(
                        "timeout",
                        world.call(&remaining, "__call__", Args::default()).await?,
                    ),
                )
                .await?;
            world
                .call(
                    &conn,
                    "request",
                    Args::new([text("POST"), {
                        let first_13 = world.get(&parts, "path").await?;
                        if world.is_true(&first_13).await? {
                            first_13
                        } else {
                            text("/")
                        }
                    }])
                    .with("body", body.clone())
                    .with("headers", headers.clone()),
                )
                .await?;
            world
                .call(
                    &world.get(&conn, "sock").await?,
                    "settimeout",
                    Args::new([world.call(&remaining, "__call__", Args::default()).await?]),
                )
                .await?;
            status = world
                .get(
                    &world.call(&conn, "getresponse", Args::default()).await?,
                    "status",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_11 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:TimeoutError")?).await? {
                done_11 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([
                                world
                                    .get(
                                        &world
                                            .look_up("hermes_platform.resolver.app:CheckState")
                                            .await?,
                                        "ABSENT",
                                    )
                                    .await?,
                                Val::Bool(false),
                                {
                                    let mut shown_15 = String::new();
                                    shown_15.push_str("no answer within ");
                                    shown_15 += &shown(world, &deadline_s, ' ', "g").await?;
                                    shown_15.push_str(" s");
                                    Val::from(shown_15)
                                },
                            ]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(
                world,
                &error_14,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.get(&http, "client.HTTPException").await?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_11 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_platform.resolver.app:Observation",
                            Args::new([
                                world
                                    .get(
                                        &world
                                            .look_up("hermes_platform.resolver.app:CheckState")
                                            .await?,
                                        "ABSENT",
                                    )
                                    .await?,
                                Val::Bool(false),
                                text("connection refused or timed out"),
                            ]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        let end_16 = block(async {
            if !conn.is_none() {
                world.call(&conn, "close", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_16 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_11? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if contains(
            world,
            &Val::tuple([Val::Int(200), Val::Int(401), Val::Int(403)]),
            &status,
        )
        .await?
        {
            return call(
                world,
                "hermes_platform.resolver.app:Observation",
                Args::new([
                    world
                        .get(
                            &world
                                .look_up("hermes_platform.resolver.app:CheckState")
                                .await?,
                            "PRESENT",
                        )
                        .await?,
                    Val::Bool(true),
                    {
                        let mut shown_17 = String::new();
                        shown_17.push_str("http ");
                        shown_17 += &shown(world, &status, ' ', "").await?;
                        Val::from(shown_17)
                    },
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.resolver.app:Observation",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.app:CheckState")
                            .await?,
                        "ABSENT",
                    )
                    .await?,
                Val::Bool(false),
                {
                    let mut shown_18 = String::new();
                    shown_18.push_str("http ");
                    shown_18 += &shown(world, &status, ' ', "").await?;
                    Val::from(shown_18)
                },
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.app:_mcp_initialize.<locals>.remaining`
fn mcp_initialize_remaining(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.shared("deadline");
        let left = op(
            world,
            Op::Sub,
            &deadline.get(),
            &call(world, "time:monotonic", Args::default()).await?,
        )
        .await?;
        if ordered(world, &left, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Err(raised(world, &world.name("builtins:TimeoutError")?).await);
        }
        Ok(left.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_platform.resolver.app:_is_plain_loopback_http",
        is_plain_loopback_http
    ),
    code!("hermes_platform.resolver.app:_expand", expand),
    code!(
        "hermes_platform.resolver.app:Endpoint.__repr__",
        endpoint_repr
    ),
    code!(
        "hermes_platform.resolver.app:AppResolver.name",
        app_resolver_name
    ),
    code!(
        "hermes_platform.resolver.app:AppResolver.locate",
        app_resolver_locate
    ),
    code!(
        "hermes_platform.resolver.app:AppResolver.inspect",
        app_resolver_inspect
    ),
    code!(
        "hermes_platform.resolver.app:AppResolver._version",
        app_resolver_version
    ),
    code!(
        "hermes_platform.resolver.app:AppResolver.endpoint",
        app_resolver_endpoint
    ),
    code!(
        "hermes_platform.resolver.app:AppResolver.probe",
        app_resolver_probe
    ),
    code!("hermes_platform.resolver.app:_present", present),
    code!("hermes_platform.resolver.app:_hit", hit),
    code!("hermes_platform.resolver.app:_version_order", version_order),
    code!("hermes_platform.resolver.app:_path_hits", path_hits),
    code!("hermes_platform.resolver.app:_command_hits", command_hits),
    code!(
        "hermes_platform.resolver.app:_uninstall_hits",
        uninstall_hits
    ),
    code!("hermes_platform.resolver.app:_in_dirs", in_dirs),
    code!(
        "hermes_platform.resolver.app:_in_dirs.<locals>.hits",
        in_dirs_hits
    ),
    code!("hermes_platform.resolver.app:_locator", locator),
    code!("hermes_platform.resolver.app:_plist_version", plist_version),
    code!("hermes_platform.resolver.app:_pe_version", pe_version),
    code!(
        "hermes_platform.resolver.app:_uninstall_values",
        uninstall_values
    ),
    code!(
        "hermes_platform.resolver.app:_uninstall_entry",
        uninstall_entry
    ),
    code!(
        "hermes_platform.resolver.app:_uninstall_entries",
        uninstall_entries
    ),
    code!(
        "hermes_platform.resolver.app:_uninstall_registry_version",
        uninstall_registry_version
    ),
    code!(
        "hermes_platform.resolver.app:_Session.__repr__",
        session_repr
    ),
    code!(
        "hermes_platform.resolver.app:_read_server_json",
        read_server_json
    ),
    code!("hermes_platform.resolver.app:_pid_alive", pid_alive),
    code!(
        "hermes_platform.resolver.app:_endpoint_observation",
        endpoint_observation
    ),
    code!(
        "hermes_platform.resolver.app:_mcp_initialize",
        mcp_initialize
    ),
];
