//! `hermes_cli.profiles_run_elsewhere` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.profiles_run_elsewhere:_is_profile_id`
fn is_profile_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let first_1 = Val::Bool(equal(world, &name, &text("default")).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.profiles_run_elsewhere:PROFILE_ID_RE")
                                .await?,
                            "match",
                            Args::new([name.clone()]),
                        )
                        .await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.profiles_run_elsewhere:_log_once`
fn log_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let level = locals.take("level");
        let message = locals.take("message");
        let args_ = locals.take("args");
        let key = op(world, Op::Mod, &message, &args_).await?;
        if !contains(
            world,
            &world
                .look_up("hermes_cli.profiles_run_elsewhere:_logged")
                .await?,
            &key,
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.profiles_run_elsewhere:_logged")
                        .await?,
                    "add",
                    Args::new([key.clone()]),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.profiles_run_elsewhere:logger")
                        .await?,
                    "log",
                    Args::new([level.clone(), message.clone()])
                        .all(&args_, world)
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles_run_elsewhere:_read_folder`
fn read_folder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let folder = locals.take("folder");
        let mut names = Val::None;
        let mut done_1 = block(async {
            names = call(world, "os:listdir", Args::new([folder.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.profiles_run_elsewhere:_MarkerFolder",
                            Args::default(),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                done_1 = block(async {
call(world, "hermes_cli.profiles_run_elsewhere:_log_once", Args::new([world.look_up("logging:INFO").await?, text("Cannot list %s (permission denied): this process is a backend a plugin runs elsewhere, so it refuses no profile"), folder.clone()])).await?;
return Ok(Flow::Return(call(world, "hermes_cli.profiles_run_elsewhere:_MarkerFolder", Args::default()).await?));
}).await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
call(world, "hermes_cli.profiles_run_elsewhere:_log_once", Args::new([world.look_up("logging:ERROR").await?, text("Cannot read %s (%s); running no profile and loading no profile's env files until it can be read"), folder.clone(), exc.clone()])).await?;
return Ok(Flow::Return(call(world, "hermes_cli.profiles_run_elsewhere:_MarkerFolder", Args::default().with("error", exc.clone())).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "hermes_cli.profiles_run_elsewhere:_MarkerFolder", Args::new([call(world, "builtins:frozenset", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &names).await?;
while let Some(thing_5) = each_4.next(world).await? {
let name = thing_5;
if !(world.is_true(&world.call(&name, "endswith", Args::new([world.look_up("hermes_cli.profiles_run_elsewhere:_SUFFIX").await?])).await?).await? && world.is_true(&call(world, "hermes_cli.profiles_run_elsewhere:_is_profile_id", Args::new([item(world, &name, &slice(world, Val::None, negative(world, &call(world, "builtins:len", Args::new([world.look_up("hermes_cli.profiles_run_elsewhere:_SUFFIX").await?])).await?).await?, Val::None).await?).await?])).await?).await?) { continue; }
all_3.push(item(world, &name, &slice(world, Val::None, negative(world, &call(world, "builtins:len", Args::new([world.look_up("hermes_cli.profiles_run_elsewhere:_SUFFIX").await?])).await?).await?, Val::None).await?).await?);
}
all_3 })])).await?])).await
    })
}

/// `hermes_cli.profiles_run_elsewhere:_read_entry`
fn read_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let folder = locals.take("folder");
        let profile = locals.take("profile");
        let path = op(world, Op::Div, &folder, &{
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &profile, ' ', "").await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.profiles_run_elsewhere:_SUFFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
        .await?;
        let mut data = Val::None;
        let mut done_2 = block(async {
            data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.profiles_run_elsewhere:RunElsewhere",
                            Args::new([profile.clone(), path.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return call(
                world,
                "hermes_cli.profiles_run_elsewhere:RunElsewhere",
                Args::new([profile.clone(), path.clone()]),
            )
            .await;
        }
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&data, "get", Args::new([text("plugin")]))
                    .await?,
                world.call(&data, "get", Args::new([text("since")])).await?,
            ]),
        )
        .await?;
        let plugin = part_4;
        let since = part_5;
        call(
            world,
            "hermes_cli.profiles_run_elsewhere:RunElsewhere",
            Args::new([
                profile.clone(),
                path.clone(),
                if world
                    .is_instance(&plugin, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(&world.call(&plugin, "strip", Args::default()).await?)
                        .await?
                {
                    plugin.clone()
                } else {
                    Val::None
                },
                if world
                    .is_instance(&since, &world.name("builtins:str")?)
                    .await?
                {
                    since.clone()
                } else {
                    Val::None
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.profiles_run_elsewhere:_entry_in`
fn entry_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let listing = locals.take("listing");
        let folder = locals.take("folder");
        let profile = locals.take("profile");
        if !world.get(&listing, "error").await?.is_none() {
            return call(
                world,
                "hermes_cli.profiles_run_elsewhere:RunElsewhere",
                Args::new([
                    profile.clone(),
                    op(world, Op::Div, &folder, &{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &profile, ' ', "").await?;
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.profiles_run_elsewhere:_SUFFIX")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    })
                    .await?,
                ])
                .with(
                    "folder_error",
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&listing, "error").await?]),
                    )
                    .await?,
                ),
            )
            .await;
        }
        Ok(
            if contains(world, &world.get(&listing, "names").await?, &profile).await? {
                call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_read_entry",
                    Args::new([folder.clone(), profile.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.profiles_run_elsewhere:_home_readings`
fn home_readings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let spellings = list(vec![home.clone()]);
        let mut done_1 = block(async {
            world
                .call(
                    &spellings,
                    "append",
                    Args::new([world
                        .call(
                            &home,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?]),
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
                    world.name("builtins:RuntimeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let readings = list(vec![]);
        let mut each_3 = Each::of(world, &spellings).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let path = thing_4;
            let name = world
                .call(&world.get(&path, "name").await?, "lower", Args::default())
                .await?;
            let named = {
                let first_6 = Val::Bool(
                    equal(
                        world,
                        &world.get(&path, "parent.name").await?,
                        &text("profiles"),
                    )
                    .await?,
                );
                if world.is_true(&first_6).await? {
                    {
                        let first_5 = Val::Bool(!equal(world, &name, &text("default")).await?);
                        if world.is_true(&first_5).await? {
                            call(
                                world,
                                "hermes_cli.profiles_run_elsewhere:_is_profile_id",
                                Args::new([name.clone()]),
                            )
                            .await?
                        } else {
                            first_5
                        }
                    }
                } else {
                    first_6
                }
            };
            let reading = if world.is_true(&named).await? {
                Val::tuple([name.clone(), world.get(&path, "parent.parent").await?])
            } else {
                Val::tuple([text("default"), path.clone()])
            };
            if !contains(world, &readings, &reading).await? {
                world
                    .call(&readings, "append", Args::new([reading.clone()]))
                    .await?;
            }
        }
        Ok(readings.clone())
    })
}

/// `hermes_cli.profiles_run_elsewhere:_is_directory`
fn is_directory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(
                        &item(world, &target, &Val::Int(0)).await?,
                        &world.name("builtins:int")?,
                    )
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !equal(
                        world,
                        &item(world, &target, &Val::Int(1)).await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.profiles_run_elsewhere:_marker_over`
fn marker_over(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let readings = locals.take("readings");
        let mut target = locals.take("target");
        let listings = NewDict::default().done();
        let mut profile = Val::None;
        let mut root = Val::None;
        let mut folder = Val::None;
        let mut each_1 = Each::of(world, &readings).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            profile = part_3;
            root = part_4;
            if !contains(world, &listings, &root).await? {
                folder = call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:run_elsewhere_dir",
                    Args::new([root.clone()]),
                )
                .await?;
                put_item(
                    world,
                    &listings,
                    &root,
                    Val::tuple([
                        folder.clone(),
                        call(
                            world,
                            "hermes_cli.profiles_run_elsewhere:_read_folder",
                            Args::new([folder.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
            let entry = call(
                world,
                "hermes_cli.profiles_run_elsewhere:_entry_in",
                Args::new([
                    item(world, &item(world, &listings, &root).await?, &Val::Int(1)).await?,
                    item(world, &item(world, &listings, &root).await?, &Val::Int(0)).await?,
                    profile.clone(),
                ]),
            )
            .await?;
            if !entry.is_none() {
                return Ok(Val::tuple([entry.clone(), Val::tuple([])]));
            }
        }
        let compared = list(vec![]);
        let mut other = Val::None;
        let mut led_to = Val::None;
        let mut each_5 = Each::of(
            world,
            &world.call(&listings, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            root = part_7;
            let [part_9, part_10] = unpack(world, &part_8).await?;
            folder = part_9;
            let listing = part_10;
            let mut each_11 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.get(&listing, "names").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                profile = thing_12;
                if target.is_none() {
                    target = call(
                        world,
                        "hermes_cli.profiles_run_elsewhere:_home_target",
                        Args::new([home.clone()]),
                    )
                    .await?;
                }
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.profiles_run_elsewhere:_is_directory",
                            Args::new([target.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Ok(Val::tuple([Val::None, Val::tuple([])]));
                }
                other = if equal(world, &profile, &text("default")).await? {
                    call(world, "builtins:str", Args::new([root.clone()])).await?
                } else {
                    call(
                        world,
                        "posixpath:join",
                        Args::new([root.clone(), text("profiles"), profile.clone()]),
                    )
                    .await?
                };
                led_to = call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_home_target",
                    Args::new([other.clone()]),
                )
                .await?;
                world
                    .call(
                        &compared,
                        "append",
                        Args::new([Val::tuple([other.clone(), led_to.clone()])]),
                    )
                    .await?;
                if equal(world, &led_to, &target).await? {
                    return Ok(Val::tuple([
                        call(
                            world,
                            "hermes_cli.profiles_run_elsewhere:_read_entry",
                            Args::new([folder.clone(), profile.clone()]),
                        )
                        .await?,
                        call(world, "builtins:tuple", Args::new([compared.clone()])).await?,
                    ]));
                }
            }
        }
        Ok(Val::tuple([
            Val::None,
            call(world, "builtins:tuple", Args::new([compared.clone()])).await?,
        ]))
    })
}

/// `hermes_cli.profiles_run_elsewhere:_home_target`
fn home_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(
                world,
                "os:stat",
                Args::new([call(world, "posixpath:expanduser", Args::new([home.clone()])).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        call(world, "builtins:type", Args::new([exc.clone()])).await?,
                        world.get(&exc, "errno").await?,
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            world.get(&st, "st_dev").await?,
            world.get(&st, "st_ino").await?,
        ]))
    })
}

/// `hermes_cli.profiles_run_elsewhere:_marker_stamp`
fn marker_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let markers = locals.take("markers");
        let others = locals.take("others");
        let stamp = list(vec![]);
        let mut newest = Val::Int(0);
        let mut path = Val::None;
        let mut st = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(world, &markers).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let folder = part_3;
            let marker = part_4;
            let mut each_5 = Each::of(world, &Val::tuple([folder.clone(), marker.clone()])).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                path = thing_6;
                let mut done_7 = block(async {
                    st = call(world, "os:stat", Args::new([path.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                        exc = Val::from(error_8.clone());
                        done_7 = block(async {
                            world
                                .call(
                                    &stamp,
                                    "append",
                                    Args::new([Val::tuple([
                                        call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        world.get(&exc, "errno").await?,
                                    ])]),
                                )
                                .await?;
                            if (is_same(&path, &folder))
                                && world
                                    .is_instance(&exc, &world.name("builtins:FileNotFoundError")?)
                                    .await?
                            {
                                return Ok(Flow::Break);
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                } else if matches!(done_7, Ok(Flow::Next)) {
                    done_7 = block(async {
                        world
                            .call(
                                &stamp,
                                "append",
                                Args::new([Val::tuple([
                                    world.get(&st, "st_mode").await?,
                                    world.get(&st, "st_size").await?,
                                    world.get(&st, "st_mtime_ns").await?,
                                ])]),
                            )
                            .await?;
                        if is_same(&path, &folder) {
                            newest = call(
                                world,
                                "builtins:max",
                                Args::new([newest.clone(), world.get(&st, "st_mtime_ns").await?]),
                            )
                            .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
                match done_7? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        world
            .call(
                &stamp,
                "extend",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &others).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let other = thing_11;
                        all_9.push(
                            call(
                                world,
                                "hermes_cli.profiles_run_elsewhere:_home_target",
                                Args::new([other.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_9
                })]),
            )
            .await?;
        Ok(Val::tuple([
            call(world, "builtins:tuple", Args::new([stamp.clone()])).await?,
            newest.clone(),
        ]))
    })
}

/// `hermes_cli.profiles_run_elsewhere:_same_path`
fn same_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &a,
                                    "resolve",
                                    Args::default().with("strict", Val::Bool(false)),
                                )
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &b,
                                    "resolve",
                                    Args::default().with("strict", Val::Bool(false)),
                                )
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?,
            )));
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
                ]),
            )
            .await?
            {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles_run_elsewhere:own_profile_dir_when_unlistable`
fn own_profile_dir_when_unlistable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profiles_root = locals.take("profiles_root");
        let denied = locals.take("denied");
        let live_only = locals.take("live_only");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let named_profile_has_identity = world
            .look_up("hermes_constants:named_profile_has_identity")
            .await?;
        let named_profile_is_deleted = world
            .look_up("hermes_constants:named_profile_is_deleted")
            .await?;
        let own = call(
            world,
            "hermes_cli.profiles_run_elsewhere:Path",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_same_path",
                    Args::new([world.get(&own, "parent").await?, profiles_root.clone()]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.profiles_run_elsewhere:PROFILE_ID_RE")
                                .await?,
                            "match",
                            Args::new([world.get(&own, "name").await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Err(raised(world, &denied).await);
        }
        let mut done_1 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(
                            &named_profile_has_identity,
                            "__call__",
                            Args::new([own.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(list(vec![])));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut deleted = Val::None;
        let mut done_3 = block(async {
            deleted = {
                let first_4 = live_only.clone();
                if world.is_true(&first_4).await? {
                    world
                        .call(
                            &named_profile_is_deleted,
                            "__call__",
                            Args::new([own.clone()]),
                        )
                        .await?
                } else {
                    first_4
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:PermissionError")?).await? {
                done_3 = block(async {
                    deleted = Val::Bool(false);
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
        Ok(if world.is_true(&deleted).await? {
            list(vec![])
        } else {
            list(vec![own.clone()])
        })
    })
}

/// `hermes_cli.profiles_run_elsewhere:_require_plugin`
fn require_plugin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin = locals.take("plugin");
        if !(world
            .is_instance(&plugin, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&plugin, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("plugin must be a non-empty plugin name")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&plugin, "strip", Args::default()).await
    })
}

/// `hermes_cli.profiles_run_elsewhere:_require_profile`
fn require_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let name = world
            .call(
                &normalize_profile_name,
                "__call__",
                Args::new([profile.clone()]),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_is_profile_id",
                    Args::new([name.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("'");
                        shown_1 += &shown(world, &profile, ' ', "").await?;
                        shown_1.push_str("' is not a valid profile id");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(name.clone())
    })
}

/// `hermes_cli.profiles_run_elsewhere:_publish_new`
fn publish_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let payload = locals.take("payload");
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        let fsync_directory = world.look_up("utils:fsync_directory").await?;
        let staged = world
            .call(
                &path,
                "with_name",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str(".");
                    shown_1 += &shown(world, &world.get(&path, "stem").await?, ' ', "").await?;
                    shown_1.push_str(".");
                    shown_1 += &shown(
                        world,
                        &call(world, "os:getpid", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(".");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(
                                &call(world, "os:urandom", Args::new([Val::Int(4)])).await?,
                                "hex",
                                Args::default(),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(".new");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let done_2 = block(async {
            world
                .call(
                    &atomic_json_write,
                    "__call__",
                    Args::new([staged.clone(), payload.clone()]),
                )
                .await?;
            let mut done_3 = block(async {
                call(world, "os:link", Args::new([staged.clone(), path.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileExistsError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                } else if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        world
                            .call(
                                &atomic_json_write,
                                "__call__",
                                Args::new([path.clone(), payload.clone()])
                                    .with("fsync_dir", Val::Bool(true)),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::Bool(true)));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            world
                .call(
                    &fsync_directory,
                    "__call__",
                    Args::new([world.get(&path, "parent").await?]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        let end_5 = block(async {
            let scope_6 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                world.call(&staged, "unlink", Args::default()).await?;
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
        .await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles_run_elsewhere:mark_profile_run_elsewhere`
fn mark_profile_run_elsewhere(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let mut plugin = locals.take("plugin");
        let root = locals.take("root");
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_require_profile",
                    Args::new([profile.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_require_plugin",
                    Args::new([plugin.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let name = part_1;
        plugin = part_2;
        let folder = call(
            world,
            "hermes_cli.profiles_run_elsewhere:run_elsewhere_dir",
            Args::new([root.clone()]),
        )
        .await?;
        let path = op(world, Op::Div, &folder, &{
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &name, ' ', "").await?;
            shown_3 += &shown(
                world,
                &world
                    .look_up("hermes_cli.profiles_run_elsewhere:_SUFFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        })
        .await?;
        let now = world
            .call(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.profiles_run_elsewhere:datetime")
                            .await?,
                        "now",
                        Args::new([world
                            .look_up("hermes_cli.profiles_run_elsewhere:UTC")
                            .await?]),
                    )
                    .await?,
                "strftime",
                Args::new([text("%Y-%m-%dT%H:%M:%SZ")]),
            )
            .await?;
        world
            .call(
                &folder,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        if equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            call(
                world,
                "os:chmod",
                Args::new([folder.clone(), Val::Int(493)]),
            )
            .await?;
        }
        let mut current = if contains(
            world,
            &world
                .get(
                    &call(
                        world,
                        "hermes_cli.profiles_run_elsewhere:_read_folder",
                        Args::new([folder.clone()]),
                    )
                    .await?,
                    "names",
                )
                .await?,
            &name,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.profiles_run_elsewhere:_read_entry",
                Args::new([folder.clone(), name.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if current.is_none() {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles_run_elsewhere:_publish_new",
                        Args::new([path.clone(), {
                            let new_4 = NewDict::default();
                            new_4.put(text("plugin"), plugin.clone());
                            new_4.put(text("since"), now.clone());
                            new_4.done()
                        }]),
                    )
                    .await?,
                )
                .await?
            {
                return call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:RunElsewhere",
                    Args::new([name.clone(), path.clone(), plugin.clone(), now.clone()]),
                )
                .await;
            }
            current = call(
                world,
                "hermes_cli.profiles_run_elsewhere:_read_entry",
                Args::new([folder.clone(), name.clone()]),
            )
            .await?;
        }
        if !contains(
            world,
            &Val::tuple([Val::None, plugin.clone()]),
            &world.get(&current, "plugin").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("profile '");
                        shown_5 += &shown(world, &name, ' ', "").await?;
                        shown_5.push_str("' already runs elsewhere under the '");
                        shown_5 +=
                            &shown(world, &world.get(&current, "plugin").await?, ' ', "").await?;
                        shown_5.push_str("' plugin");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let since = if (equal(world, &world.get(&current, "plugin").await?, &plugin).await?)
            && world.is_true(&world.get(&current, "since").await?).await?
        {
            world.get(&current, "since").await?
        } else {
            now.clone()
        };
        world
            .call(
                &atomic_json_write,
                "__call__",
                Args::new([path.clone(), {
                    let new_6 = NewDict::default();
                    new_6.put(text("plugin"), plugin.clone());
                    new_6.put(text("since"), since.clone());
                    new_6.done()
                }])
                .with("fsync_dir", Val::Bool(true)),
            )
            .await?;
        call(
            world,
            "hermes_cli.profiles_run_elsewhere:RunElsewhere",
            Args::new([name.clone(), path.clone(), plugin.clone(), since.clone()]),
        )
        .await
    })
}

/// `hermes_cli.profiles_run_elsewhere:clear_profile_run_elsewhere`
fn clear_profile_run_elsewhere(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let mut plugin = locals.take("plugin");
        let root = locals.take("root");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_require_profile",
                    Args::new([profile.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.profiles_run_elsewhere:_require_plugin",
                    Args::new([plugin.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let name = part_1;
        plugin = part_2;
        let folder = call(
            world,
            "hermes_cli.profiles_run_elsewhere:run_elsewhere_dir",
            Args::new([root.clone()]),
        )
        .await?;
        let path = op(world, Op::Div, &folder, &{
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &name, ' ', "").await?;
            shown_3 += &shown(
                world,
                &world
                    .look_up("hermes_cli.profiles_run_elsewhere:_SUFFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        })
        .await?;
        let mut done_4 = block(async {
            call(world, "os:lstat", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:FileNotFoundError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let current = call(
            world,
            "hermes_cli.profiles_run_elsewhere:_read_entry",
            Args::new([folder.clone(), name.clone()]),
        )
        .await?;
        if (!world.get(&current, "plugin").await?.is_none())
            && (!equal(world, &world.get(&current, "plugin").await?, &plugin).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("profile '");
                        shown_6 += &shown(world, &name, ' ', "").await?;
                        shown_6.push_str("' runs elsewhere under the '");
                        shown_6 +=
                            &shown(world, &world.get(&current, "plugin").await?, ' ', "").await?;
                        shown_6.push_str("' plugin, not '");
                        shown_6 += &shown(world, &plugin, ' ', "").await?;
                        shown_6.push_str("'");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut done_7 = block(async {
            world.call(&path, "unlink", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:FileNotFoundError")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.profiles_run_elsewhere:_is_profile_id",
        is_profile_id
    ),
    code!("hermes_cli.profiles_run_elsewhere:_log_once", log_once),
    code!(
        "hermes_cli.profiles_run_elsewhere:_read_folder",
        read_folder
    ),
    code!("hermes_cli.profiles_run_elsewhere:_read_entry", read_entry),
    code!("hermes_cli.profiles_run_elsewhere:_entry_in", entry_in),
    code!(
        "hermes_cli.profiles_run_elsewhere:_home_readings",
        home_readings
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:_is_directory",
        is_directory
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:_marker_over",
        marker_over
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:_home_target",
        home_target
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:_marker_stamp",
        marker_stamp
    ),
    code!("hermes_cli.profiles_run_elsewhere:_same_path", same_path),
    code!(
        "hermes_cli.profiles_run_elsewhere:own_profile_dir_when_unlistable",
        own_profile_dir_when_unlistable
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:_require_plugin",
        require_plugin
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:_require_profile",
        require_profile
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:_publish_new",
        publish_new
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:mark_profile_run_elsewhere",
        mark_profile_run_elsewhere
    ),
    code!(
        "hermes_cli.profiles_run_elsewhere:clear_profile_run_elsewhere",
        clear_profile_run_elsewhere
    ),
];
