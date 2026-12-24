//! `hermes_platform.resolver.core` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_platform.resolver.core:_Absent.__repr__`
fn absent_repr(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("ABSENT")) })
}

/// `hermes_platform.resolver.core:Observation.not_checked`
fn observation_not_checked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        world
            .call(
                &cls,
                "__call__",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_platform.resolver.core:CheckState")
                            .await?,
                        "NOT_CHECKED",
                    )
                    .await?]),
            )
            .await
    })
}

/// `hermes_platform.resolver.core:LookupContext.effective_path`
fn lookup_context_effective_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "path").await?,
                &world.name("builtins:str")?,
            )
            .await?
        {
            return world.get(&this, "path").await;
        }
        Ok(Val::None)
    })
}

/// `hermes_platform.resolver.core:Resolution.command`
fn resolution_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first = {
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "candidates").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let c = thing_4;
                if !(world.is_true(&world.get(&c, "present").await?).await?) {
                    continue;
                }
                found_1 = Some(c.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        Ok(if world.is_true(&first).await? {
            Val::tuple([world.get(&first, "value").await?])
        } else {
            Val::tuple([])
        })
    })
}

/// `hermes_platform.resolver.core:Resolution.source`
fn resolution_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first = {
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "candidates").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let c = thing_4;
                if !(world.is_true(&world.get(&c, "present").await?).await?) {
                    continue;
                }
                found_1 = Some(c.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        Ok(if world.is_true(&first).await? {
            world.get(&first, "source").await?
        } else {
            text("none")
        })
    })
}

/// `hermes_platform.resolver.core:Resolution.present`
fn resolution_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&this, "candidates").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let c = thing_3;
                    if !(world.is_true(&world.get(&c, "present").await?).await?) {
                        continue;
                    }
                    all_1.push(c.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_platform.resolver.core:Resolution.found`
fn resolution_found(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            !equal(world, &world.get(&this, "kind").await?, &text("missing")).await?,
        ))
    })
}

/// `hermes_platform.resolver.core:_which`
fn which(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let ctx = locals.take("ctx");
        if equal(world, &world.get(&ctx, "path").await?, &text("")).await? {
            return Ok(Val::None);
        }
        let effective = world.call(&ctx, "effective_path", Args::default()).await?;
        if (!world.get(&ctx, "pathext").await?.is_none())
            && (equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
        {
            let exts = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&ctx, "pathext").await?,
                            "split",
                            Args::new([world.look_up("os:pathsep").await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let e = thing_3;
                    if !world.is_true(&e).await? {
                        continue;
                    }
                    all_1.push(e.clone());
                }
                all_1
            });
            let mut each_4 = Each::of(
                world,
                &list({
                    let mut all_6 = Vec::new();
                    all_6.push(text(""));
                    all_6.extend(world.items(&exts).await?);
                    all_6
                }),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let ext = thing_5;
                let hit = if effective.is_none() {
                    call(
                        world,
                        "shutil:which",
                        Args::new([op(world, Op::Add, &name, &ext).await?]),
                    )
                    .await?
                } else {
                    call(
                        world,
                        "shutil:which",
                        Args::new([op(world, Op::Add, &name, &ext).await?])
                            .with("path", effective.clone()),
                    )
                    .await?
                };
                if world.is_true(&hit).await? {
                    return Ok(hit.clone());
                }
            }
            return Ok(Val::None);
        }
        Ok(if effective.is_none() {
            call(world, "shutil:which", Args::new([name.clone()])).await?
        } else {
            call(
                world,
                "shutil:which",
                Args::new([name.clone()]).with("path", effective.clone()),
            )
            .await?
        })
    })
}

/// `hermes_platform.resolver.core:_is_executable_file`
fn is_executable_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok({
            let first_1 = call(world, "posixpath:isfile", Args::new([path.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "os:access",
                    Args::new([path.clone(), world.look_up("os:X_OK").await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_platform.resolver.core:_expand`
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

/// `hermes_platform.resolver.core:locate_command`
fn locate_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut name = locals.take("name");
        let mut ctx = locals.take("ctx");
        let known_dirs = locals.take("known_dirs");
        ctx = {
            let first_1 = ctx.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_platform.resolver.core:LookupContext",
                    Args::default(),
                )
                .await?
            }
        };
        name = world.call(&name, "strip", Args::default()).await?;
        if (contains(world, &name, &world.look_up("os:sep").await?).await?)
            || (world.is_true(&world.look_up("os:altsep").await?).await?
                && (contains(world, &name, &world.look_up("os:altsep").await?).await?))
        {
            let expanded = call(
                world,
                "hermes_platform.resolver.core:_expand",
                Args::new([name.clone()]),
            )
            .await?;
            let present = {
                let first_2 = call(world, "posixpath:isabs", Args::new([expanded.clone()])).await?;
                if world.is_true(&first_2).await? {
                    call(
                        world,
                        "hermes_platform.resolver.core:_is_executable_file",
                        Args::new([expanded.clone()]),
                    )
                    .await?
                } else {
                    first_2
                }
            };
            let cand = call(
                world,
                "hermes_platform.resolver.core:Candidate",
                Args::new([expanded.clone(), text("explicit"), present.clone()]),
            )
            .await?;
            return call(
                world,
                "hermes_platform.resolver.core:Resolution",
                Args::new([
                    if world.is_true(&present).await? {
                        text("explicit_path")
                    } else {
                        text("missing")
                    },
                    Val::tuple([cand.clone()]),
                ]),
            )
            .await;
        }
        let candidates = list(vec![]);
        let hit = call(
            world,
            "hermes_platform.resolver.core:_which",
            Args::new([name.clone(), ctx.clone()]),
        )
        .await?;
        world
            .call(
                &candidates,
                "append",
                Args::new([call(
                    world,
                    "hermes_platform.resolver.core:Candidate",
                    Args::new([
                        {
                            let first_3 = hit.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                name.clone()
                            }
                        },
                        text("PATH"),
                        Val::Bool(!hit.is_none()),
                    ]),
                )
                .await?]),
            )
            .await?;
        let mut each_4 = Each::of(world, &known_dirs).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let d = thing_5;
            let base = call(
                world,
                "posixpath:join",
                Args::new([
                    call(
                        world,
                        "hermes_platform.resolver.core:_expand",
                        Args::new([d.clone()]),
                    )
                    .await?,
                    name.clone(),
                ]),
            )
            .await?;
            let found = {
                let mut found_6 = None;
                let mut each_8 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_platform.resolver.core:_known_dir_variants",
                        Args::new([base.clone()]),
                    )
                    .await?,
                )
                .await?;
                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                    let v = thing_9;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_platform.resolver.core:_is_executable_file",
                                Args::new([v.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    found_6 = Some(v.clone());
                    break 'search_7;
                }
                match found_6 {
                    Some(found_6) => found_6,
                    None => Val::None,
                }
            };
            world
                .call(
                    &candidates,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_platform.resolver.core:Candidate",
                        Args::new([
                            {
                                let first_10 = found.clone();
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    base.clone()
                                }
                            },
                            {
                                let mut shown_11 = String::new();
                                shown_11.push_str("known_dir:");
                                shown_11 += &shown(world, &d, ' ', "").await?;
                                Val::from(shown_11)
                            },
                            Val::Bool(!found.is_none()),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        let mut kind = text("missing");
        let mut each_12 = Each::of(world, &candidates).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let c = thing_13;
            if world.is_true(&world.get(&c, "present").await?).await? {
                kind = if equal(world, &world.get(&c, "source").await?, &text("PATH")).await? {
                    text("path_executable")
                } else {
                    text("known_path")
                };
                break;
            }
        }
        call(
            world,
            "hermes_platform.resolver.core:Resolution",
            Args::new([
                kind.clone(),
                call(world, "builtins:tuple", Args::new([candidates.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.core:_known_dir_variants`
fn known_dir_variants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::tuple([base.clone()]));
        }
        let exts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("PATHEXT"), text(".EXE;.CMD;.BAT")]),
                        )
                        .await?,
                        "split",
                        Args::new([world.look_up("os:pathsep").await?]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e = thing_3;
                if !world.is_true(&e).await? {
                    continue;
                }
                all_1.push(e.clone());
            }
            all_1
        });
        Ok(Val::tuple({
            let mut all_4 = Vec::new();
            all_4.push(base.clone());
            all_4.extend(
                world
                    .items(&list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &exts).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let e = thing_7;
                            all_5.push(op(world, Op::Add, &base, &e).await?);
                        }
                        all_5
                    }))
                    .await?,
            );
            all_4
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_platform.resolver.core:_Absent.__repr__",
        absent_repr
    ),
    code!(
        "hermes_platform.resolver.core:Observation.not_checked",
        observation_not_checked
    ),
    code!(
        "hermes_platform.resolver.core:LookupContext.effective_path",
        lookup_context_effective_path
    ),
    code!(
        "hermes_platform.resolver.core:Resolution.command",
        resolution_command
    ),
    code!(
        "hermes_platform.resolver.core:Resolution.source",
        resolution_source
    ),
    code!(
        "hermes_platform.resolver.core:Resolution.present",
        resolution_present
    ),
    code!(
        "hermes_platform.resolver.core:Resolution.found",
        resolution_found
    ),
    code!("hermes_platform.resolver.core:_which", which),
    code!(
        "hermes_platform.resolver.core:_is_executable_file",
        is_executable_file
    ),
    code!("hermes_platform.resolver.core:_expand", expand),
    code!(
        "hermes_platform.resolver.core:locate_command",
        locate_command
    ),
    code!(
        "hermes_platform.resolver.core:_known_dir_variants",
        known_dir_variants
    ),
];
