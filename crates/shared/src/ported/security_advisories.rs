//! `hermes_cli.security_advisories` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.security_advisories:_installed_version`
fn installed_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pkg_name = locals.take("pkg_name");
        let packagenotfounderror = world
            .look_up("importlib.metadata:PackageNotFoundError")
            .await?;
        let version = world.look_up("importlib.metadata:version").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&version, "__call__", Args::new([pkg_name.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &packagenotfounderror).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.security_advisories:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("importlib.metadata.version(%s) raised"),
                                pkg_name.clone(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.security_advisories:detect_compromised`
fn detect_compromised(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let advisories = locals.take("advisories");
        let mut installed = Val::None;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &advisories).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let advisory = thing_3;
                let mut each_4 =
                    Each::of(world, &world.get(&advisory, "compromised").await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let pkg_name = part_6;
                    let bad_versions = part_7;
                    if !((!{
                        installed = call(
                            world,
                            "hermes_cli.security_advisories:_installed_version",
                            Args::new([pkg_name.clone()]),
                        )
                        .await?;
                        installed.clone()
                    }
                    .is_none())
                        && (!world.is_true(&bad_versions).await?
                            || (contains(world, &bad_versions, &installed).await?)))
                    {
                        continue;
                    }
                    all_1.push(
                        call(
                            world,
                            "hermes_cli.security_advisories:AdvisoryHit",
                            Args::new([advisory.clone(), pkg_name.clone(), installed.clone()]),
                        )
                        .await?,
                    );
                }
            }
            all_1
        }))
    })
}

/// `hermes_cli.security_advisories:get_acked_ids`
fn get_acked_ids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = Val::None;
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            raw = {
                let first_2 = world
                    .call(
                        &{
                            let first_3 = world
                                .call(
                                    &world
                                        .call(&load_config, "__call__", Args::default())
                                        .await?,
                                    "get",
                                    Args::new([text("security")]),
                                )
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("acked_advisories")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    list(vec![])
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.security_advisories:logger")
                                .await?,
                            "debug",
                            Args::new([text("Could not load config for advisory acks")])
                                .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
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
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:list")?)
                .await?
            {
                set(world, {
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &raw).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let x = thing_7;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &call(world, "builtins:str", Args::new([x.clone()]))
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_5.push(
                            world
                                .call(
                                    &call(world, "builtins:str", Args::new([x.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        );
                    }
                    all_5
                })
                .await?
            } else {
                call(world, "builtins:set", Args::default()).await?
            },
        )
    })
}

/// `hermes_cli.security_advisories:ack_advisory`
fn ack_advisory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut advisory_id = locals.take("advisory_id");
        advisory_id = world.call(&advisory_id, "strip", Args::default()).await?;
        if !world.is_true(&advisory_id).await? {
            return Ok(Val::Bool(false));
        }
        let mut load_config = Val::None;
        let mut save_config = Val::None;
        let mut done_1 = block(async {
            load_config = world.look_up("hermes_cli.config:load_config").await?;
            save_config = world.look_up("hermes_cli.config:save_config").await?;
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
                                .look_up("hermes_cli.security_advisories:logger")
                                .await?,
                            "warning",
                            Args::new([text("Could not import config module to persist ack")]),
                        )
                        .await?;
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
        let mut done_3 = block(async {
            let cfg = world
                .call(&load_config, "__call__", Args::default())
                .await?;
            let sec = world
                .call(
                    &cfg,
                    "setdefault",
                    Args::new([text("security"), NewDict::default().done()]),
                )
                .await?;
            let mut existing = {
                let first_4 = world
                    .call(&sec, "get", Args::new([text("acked_advisories")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            };
            if !(world
                .is_instance(&existing, &world.name("builtins:list")?)
                .await?)
            {
                existing = list(vec![]);
            }
            if !contains(world, &existing, &advisory_id).await? {
                put_item(
                    world,
                    &sec,
                    &text("acked_advisories"),
                    op(world, Op::Add, &existing, &list(vec![advisory_id.clone()])).await?,
                )
                .await?;
                world
                    .call(&save_config, "__call__", Args::new([cfg.clone()]))
                    .await?;
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.security_advisories:logger")
                                .await?,
                            "exception",
                            Args::new([
                                text("Failed to persist advisory ack for %s"),
                                advisory_id.clone(),
                            ])
                            .with("exc_info", error_5.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli.security_advisories:filter_unacked`
fn filter_unacked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hits = locals.take("hits");
        let acked = if world.is_true(&hits).await? {
            call(
                world,
                "hermes_cli.security_advisories:get_acked_ids",
                Args::default(),
            )
            .await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &hits).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let h = thing_3;
                if !(!contains(world, &acked, &world.get(&h, "advisory.id").await?).await?) {
                    continue;
                }
                all_1.push(h.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.security_advisories:_term_supports_color`
fn term_supports_color(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_true(&call(world, "os:environ.get", Args::new([text("NO_COLOR")])).await?)
                    .await?),
            );
            if world.is_true(&first_1).await? {
                call(world, "sys:stdout.isatty", Args::default()).await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.security_advisories:short_banner_lines`
fn short_banner_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hits = locals.take("hits");
        if !world.is_true(&hits).await? {
            return Ok(list(vec![]));
        }
        let primary = item(world, &hits, &Val::Int(0)).await?;
        let lines = list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("SECURITY ADVISORY [");
                shown_1 +=
                    &shown(world, &world.get(&primary, "advisory.id").await?, ' ', "").await?;
                shown_1.push_str("]: ");
                shown_1 += &shown(
                    world,
                    &world.get(&primary, "advisory.title").await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            },
            {
                let mut shown_2 = String::new();
                shown_2.push_str("  Detected: ");
                shown_2 += &shown(world, &world.get(&primary, "package").await?, ' ', "").await?;
                shown_2.push_str("==");
                shown_2 += &shown(
                    world,
                    &world.get(&primary, "installed_version").await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            },
            text("  Run 'hermes doctor' for remediation steps."),
        ]);
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([hits.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &lines,
                    "insert",
                    Args::new([Val::Int(1), {
                        let mut shown_3 = String::new();
                        shown_3.push_str("  (");
                        shown_3 += &shown(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:len", Args::new([hits.clone()])).await?,
                                &Val::Int(1),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(" additional advisor");
                        shown_3 += &shown(
                            world,
                            &if ordered(
                                world,
                                &call(world, "builtins:len", Args::new([hits.clone()])).await?,
                                &Val::Int(2),
                                std::cmp::Ordering::is_gt,
                            )
                            .await?
                            {
                                text("ies")
                            } else {
                                text("y")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(" also active.)");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.security_advisories:full_remediation_text`
fn full_remediation_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hit = locals.take("hit");
        let a = world.get(&hit, "advisory").await?;
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.push({
                let mut shown_2 = String::new();
                shown_2.push_str("=== ");
                shown_2 += &shown(world, &world.get(&a, "title").await?, ' ', "").await?;
                shown_2.push_str(" ===");
                Val::from(shown_2)
            });
            all_1.push({
                let mut shown_3 = String::new();
                shown_3.push_str("ID:        ");
                shown_3 += &shown(world, &world.get(&a, "id").await?, ' ', "").await?;
                shown_3.push_str("    Severity: ");
                shown_3 += &shown(world, &world.get(&a, "severity").await?, ' ', "").await?;
                shown_3.push_str("    Published: ");
                shown_3 += &shown(world, &world.get(&a, "published").await?, ' ', "").await?;
                Val::from(shown_3)
            });
            all_1.push({
                let mut shown_4 = String::new();
                shown_4.push_str("Detected:  ");
                shown_4 += &shown(world, &world.get(&hit, "package").await?, ' ', "").await?;
                shown_4.push_str("==");
                shown_4 +=
                    &shown(world, &world.get(&hit, "installed_version").await?, ' ', "").await?;
                Val::from(shown_4)
            });
            all_1.push({
                let mut shown_5 = String::new();
                shown_5.push_str("Reference: ");
                shown_5 += &shown(world, &world.get(&a, "url").await?, ' ', "").await?;
                Val::from(shown_5)
            });
            all_1.push(text(""));
            all_1.push(world.get(&a, "summary").await?);
            all_1.push(text(""));
            all_1.push(text("Remediation:"));
            all_1.extend(world.items(&world.iterator(&list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &call(world, "builtins:enumerate", Args::new([world.get(&a, "remediation").await?, Val::Int(1)])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let [part_9, part_10] = unpack(world, &thing_8).await?;
let i = part_9;
let step = part_10;
all_6.push({ let mut shown_11 = String::new();
shown_11.push_str("  ");
shown_11 += &shown(world, &i, ' ', "").await?;
shown_11.push_str(". ");
shown_11 += &shown(world, &world.call(&step, "format", Args::default().with("hermes_home", call(world, "hermes_cli.security_advisories:display_hermes_home", Args::default()).await?)).await?, ' ', "").await?;
Val::from(shown_11) });
}
all_6 })).await?).await?);
            all_1
        }))
    })
}

/// `hermes_cli.security_advisories:_banner_cache_path`
fn banner_cache_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let cache_dir = op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.security_advisories:Path",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?,
                &text("cache"),
            )
            .await?;
            world
                .call(
                    &cache_dir,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Div,
                    &cache_dir,
                    &world
                        .look_up("hermes_cli.security_advisories:_BANNER_CACHE_FILE")
                        .await?,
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

/// `hermes_cli.security_advisories:_read_banner_cache`
fn read_banner_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = call(
            world,
            "hermes_cli.security_advisories:_banner_cache_path",
            Args::default(),
        )
        .await?;
        let mut lines = Val::None;
        let mut done_1 = block(async {
            lines = if !p.is_none()
                && world
                    .is_true(&world.call(&p, "exists", Args::default()).await?)
                    .await?
            {
                world
                    .call(
                        &world
                            .call(
                                &p,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?
            } else {
                list(vec![])
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        let out = NewDict::default().done();
        let mut each_3 = Each::of(
            world,
            &world
                .iterator(&list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &lines).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let line = thing_7;
                        all_5.push(
                            world
                                .call(&line, "split", Args::new([Val::None, Val::Int(1)]))
                                .await?,
                        );
                    }
                    all_5
                }))
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let parts = thing_4;
            let mut done_8 = block(async {
                if equal(
                    world,
                    &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    &Val::Int(2),
                )
                .await?
                {
                    let new_9 = call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &parts, &Val::Int(1)).await?]),
                    )
                    .await?;
                    put_item(
                        world,
                        &out,
                        &item(world, &parts, &Val::Int(0)).await?,
                        new_9,
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_8 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:ValueError")?).await? {
                    done_8 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.security_advisories:_write_banner_cache`
fn write_banner_cache(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seen = locals.take("seen");
        let mut done_1 = block(async {
            let mut p = Val::None;
            if !{
                p = call(
                    world,
                    "hermes_cli.security_advisories:_banner_cache_path",
                    Args::default(),
                )
                .await?;
                p.clone()
            }
            .is_none()
            {
                world
                    .call(
                        &p,
                        "write_text",
                        Args::new([op(
                            world,
                            Op::Add,
                            &world
                                .call(
                                    &text("\n"),
                                    "join",
                                    Args::new([list({
                                        let mut all_2 = Vec::new();
                                        let mut each_3 = Each::of(
                                            world,
                                            &world.call(&seen, "items", Args::default()).await?,
                                        )
                                        .await?;
                                        while let Some(thing_4) = each_3.next(world).await? {
                                            let [part_5, part_6] = unpack(world, &thing_4).await?;
                                            let aid = part_5;
                                            let ts = part_6;
                                            all_2.push({
                                                let mut shown_7 = String::new();
                                                shown_7 += &shown(world, &aid, ' ', "").await?;
                                                shown_7.push_str(" ");
                                                shown_7 += &shown(world, &ts, ' ', "").await?;
                                                Val::from(shown_7)
                                            });
                                        }
                                        all_2
                                    })]),
                                )
                                .await?,
                            &text("\n"),
                        )
                        .await?])
                        .with("encoding", text("utf-8")),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.security_advisories:logger")
                                .await?,
                            "debug",
                            Args::new([text("Could not write advisory banner cache")])
                                .with("exc_info", error_8.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.security_advisories:hits_due_for_banner`
fn hits_due_for_banner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hits = locals.take("hits");
        let repeat_hours = locals.take("repeat_hours");
        let time = world.look_up("time").await?;
        let fresh = call(
            world,
            "hermes_cli.security_advisories:filter_unacked",
            Args::new([hits.clone()]),
        )
        .await?;
        if !world.is_true(&fresh).await? {
            return Ok(list(vec![]));
        }
        let now = world.call(&time, "time", Args::default()).await?;
        let cache = call(
            world,
            "hermes_cli.security_advisories:_read_banner_cache",
            Args::default(),
        )
        .await?;
        let cutoff = op(
            world,
            Op::Sub,
            &now,
            &op(world, Op::Mul, &repeat_hours, &Val::Int(3600)).await?,
        )
        .await?;
        let due = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &fresh).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let hit_2 = thing_3;
                if !(ordered(
                    world,
                    &world
                        .call(
                            &cache,
                            "get",
                            Args::new([world.get(&hit_2, "advisory.id").await?, Val::Float(0.0)]),
                        )
                        .await?,
                    &cutoff,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(hit_2.clone());
            }
            all_1
        });
        let mut each_4 = Each::of(world, &due).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let hit = thing_5;
            let new_6 = now.clone();
            put_item(world, &cache, &world.get(&hit, "advisory.id").await?, new_6).await?;
        }
        if world.is_true(&due).await? {
            call(
                world,
                "hermes_cli.security_advisories:_write_banner_cache",
                Args::new([cache.clone()]),
            )
            .await?;
        }
        Ok(due.clone())
    })
}

/// `hermes_cli.security_advisories:startup_banner`
fn startup_banner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hits = locals.take("hits");
        let due = call(
            world,
            "hermes_cli.security_advisories:hits_due_for_banner",
            Args::new([hits.clone()]),
        )
        .await?;
        if !world.is_true(&due).await? {
            return Ok(Val::None);
        }
        let text_ = world
            .call(
                &text("\n"),
                "join",
                Args::new([call(
                    world,
                    "hermes_cli.security_advisories:short_banner_lines",
                    Args::new([due.clone()]),
                )
                .await?]),
            )
            .await?;
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.security_advisories:_term_supports_color",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("\u{1b}[1;31m");
                    shown_1 += &shown(world, &text_, ' ', "").await?;
                    shown_1.push_str("\u{1b}[0m");
                    Val::from(shown_1)
                }
            } else {
                text_.clone()
            },
        )
    })
}

/// `hermes_cli.security_advisories:gateway_log_message`
fn gateway_log_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hits = locals.take("hits");
        let fresh = call(
            world,
            "hermes_cli.security_advisories:filter_unacked",
            Args::new([hits.clone()]),
        )
        .await?;
        if !world.is_true(&fresh).await? {
            return Ok(Val::None);
        }
        if equal(
            world,
            &call(world, "builtins:len", Args::new([fresh.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            let h = item(world, &fresh, &Val::Int(0)).await?;
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("Security advisory [");
                shown_1 += &shown(world, &world.get(&h, "advisory.id").await?, ' ', "").await?;
                shown_1.push_str("] active: ");
                shown_1 += &shown(world, &world.get(&h, "package").await?, ' ', "").await?;
                shown_1.push_str("==");
                shown_1 +=
                    &shown(world, &world.get(&h, "installed_version").await?, ' ', "").await?;
                shown_1.push_str(" matches ");
                shown_1 += &shown(world, &world.get(&h, "advisory.title").await?, ' ', "").await?;
                shown_1.push_str(". See ");
                shown_1 += &shown(world, &world.get(&h, "advisory.url").await?, ' ', "").await?;
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &call(world, "builtins:len", Args::new([fresh.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(" security advisories active (IDs: ");
            shown_2 += &shown(
                world,
                &world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(world, &fresh).await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let h_2 = thing_5;
                                all_3.push(world.get(&h_2, "advisory.id").await?);
                            }
                            all_3
                        })]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("). Run `hermes doctor` on the gateway host for details.");
            Val::from(shown_2)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.security_advisories:_installed_version",
        installed_version
    ),
    code!(
        "hermes_cli.security_advisories:detect_compromised",
        detect_compromised
    ),
    code!(
        "hermes_cli.security_advisories:get_acked_ids",
        get_acked_ids
    ),
    code!("hermes_cli.security_advisories:ack_advisory", ack_advisory),
    code!(
        "hermes_cli.security_advisories:filter_unacked",
        filter_unacked
    ),
    code!(
        "hermes_cli.security_advisories:_term_supports_color",
        term_supports_color
    ),
    code!(
        "hermes_cli.security_advisories:short_banner_lines",
        short_banner_lines
    ),
    code!(
        "hermes_cli.security_advisories:full_remediation_text",
        full_remediation_text
    ),
    code!(
        "hermes_cli.security_advisories:_banner_cache_path",
        banner_cache_path
    ),
    code!(
        "hermes_cli.security_advisories:_read_banner_cache",
        read_banner_cache
    ),
    code!(
        "hermes_cli.security_advisories:_write_banner_cache",
        write_banner_cache
    ),
    code!(
        "hermes_cli.security_advisories:hits_due_for_banner",
        hits_due_for_banner
    ),
    code!(
        "hermes_cli.security_advisories:startup_banner",
        startup_banner
    ),
    code!(
        "hermes_cli.security_advisories:gateway_log_message",
        gateway_log_message
    ),
];
