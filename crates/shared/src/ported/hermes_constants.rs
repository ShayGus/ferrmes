//! `hermes_constants` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_constants:_expand_hermes_home`
fn expand_hermes_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "hermes_constants:Path",
            Args::new([call(
                world,
                "posixpath:expanduser",
                Args::new([call(world, "posixpath:expandvars", Args::new([path.clone()])).await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_constants:_platform_default_hermes_home`
fn platform_default_hermes_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        let user_home = locals.take("user_home");
        let suffix = world
            .call(
                &environ,
                "get",
                Args::new([text("HERMES_DATA_DIR_SUFFIX"), text("")]),
            )
            .await?;
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let local_appdata = world
                .call(
                    &world
                        .call(&environ, "get", Args::new([text("LOCALAPPDATA"), text("")]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            let base = if world.is_true(&local_appdata).await? {
                call(
                    world,
                    "hermes_constants:Path",
                    Args::new([local_appdata.clone()]),
                )
                .await?
            } else {
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &world.call(&user_home, "__call__", Args::default()).await?,
                        &text("AppData"),
                    )
                    .await?,
                    &text("Local"),
                )
                .await?
            };
            return op(
                world,
                Op::Div,
                &base,
                &op(world, Op::Add, &text("hermes"), &suffix).await?,
            )
            .await;
        }
        op(
            world,
            Op::Div,
            &world.call(&user_home, "__call__", Args::default()).await?,
            &op(world, Op::Add, &text(".hermes"), &suffix).await?,
        )
        .await
    })
}

/// `hermes_constants:_account_home`
fn account_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let pwd = world.look_up("pwd").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_constants:Path",
                    Args::new([world
                        .get(
                            &world
                                .call(
                                    &pwd,
                                    "getpwuid",
                                    Args::new([call(world, "os:getuid", Args::default()).await?]),
                                )
                                .await?,
                            "pw_dir",
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ImportError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_constants:Path",
                            Args::new([call(
                                world,
                                "hermes_constants:get_real_home",
                                Args::default(),
                            )
                            .await?]),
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
        Ok(Val::None)
    })
}

/// `hermes_constants:_hermes_root_of`
fn hermes_root_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let native_home = locals.take("native_home");
        let env_path = locals.take("env_path");
        if env_path.is_none() {
            return Ok(native_home.clone());
        }
        let mut done_1 = block(async {
            world
                .call(
                    &world.call(&env_path, "resolve", Args::default()).await?,
                    "relative_to",
                    Args::new([world.call(&native_home, "resolve", Args::default()).await?]),
                )
                .await?;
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
                            "hermes_constants:profile_layout_root",
                            Args::new([env_path.clone()]),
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
        Ok(native_home.clone())
    })
}

/// `hermes_constants:_profile_layout_home`
fn profile_layout_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_path = locals.take("env_path");
        if (contains(
            world,
            &world.get(&env_path, "parts").await?,
            &world.look_up("os:pardir").await?,
        )
        .await?)
            && (!contains(
                world,
                &call(world, "builtins:str", Args::new([env_path.clone()])).await?,
                &text("\u{0}"),
            )
            .await?)
        {
            return call(
                world,
                "hermes_constants:Path",
                Args::new([call(
                    world,
                    "hermes_constants:_apply_pardir",
                    Args::new([call(world, "builtins:str", Args::new([env_path.clone()])).await?]),
                )
                .await?]),
            )
            .await;
        }
        Ok(env_path.clone())
    })
}

/// `hermes_constants:hermes_root_for_environment`
fn hermes_root_for_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        let names = Shared::of({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&environ, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                new_1.put(
                    world.call(&key, "upper", Args::default()).await?,
                    value.clone(),
                );
            }
            new_1.done()
        });
        let profile = Shared::of(
            world
                .call(
                    &world
                        .call(
                            &names.get(),
                            "get",
                            Args::new([
                                if equal(
                                    world,
                                    &world.look_up("sys:platform").await?,
                                    &text("win32"),
                                )
                                .await?
                                {
                                    text("USERPROFILE")
                                } else {
                                    text("HOME")
                                },
                                text(""),
                            ]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?,
        );
        let user_home = world.closure(
            "hermes_constants:hermes_root_for_environment.<locals>.user_home",
            &[],
            hermes_root_for_environment_user_home,
            vec![],
            &[("profile", &profile)],
        );
        let raw = world
            .call(
                &world
                    .call(
                        &names.get(),
                        "get",
                        Args::new([text("HERMES_HOME"), text("")]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let mut native_home = Val::None;
        let mut expanded = Val::None;
        let mut done_6 = block(async {
            native_home = call(
                world,
                "hermes_constants:_platform_default_hermes_home",
                Args::new([names.get(), user_home.clone()]),
            )
            .await?;
            if !world.is_true(&raw).await? {
                return Ok(Flow::Return(native_home.clone()));
            }
            expanded = world
                .call(
                    &world.look_up("hermes_constants:_ENV_REFERENCE").await?,
                    "sub",
                    Args::new([
                        world.closure(
                            "hermes_constants:hermes_root_for_environment.<locals>.<lambda>",
                            &[],
                            hermes_root_for_environment_lambda,
                            vec![Param {
                                name: "match",
                                kind: "",
                                default: None,
                            }],
                            &[("names", &names)],
                        ),
                        raw.clone(),
                    ]),
                )
                .await?;
            if (equal(world, &expanded, &text("~")).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &expanded,
                                "startswith",
                                Args::new([Val::tuple([text("~/"), text("~\\")])]),
                            )
                            .await?,
                    )
                    .await?
            {
                expanded = op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.call(&user_home, "__call__", Args::default()).await?]),
                    )
                    .await?,
                    &item(
                        world,
                        &expanded,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:LookupError")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let env_path = call(
            world,
            "hermes_constants:Path",
            Args::new([expanded.clone()]),
        )
        .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(&env_path, "is_absolute", Args::default())
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_constants:_hermes_root_of",
                    Args::new([native_home.clone(), env_path.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_constants:hermes_root_for_environment.<locals>.user_home`
fn hermes_root_for_environment_user_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.shared("profile");
        if !world.is_true(&profile.get()).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:LookupError",
                    Args::new([text("no user profile folder")]),
                )
                .await?,
            )
            .await);
        }
        call(world, "hermes_constants:Path", Args::new([profile.get()])).await
    })
}

/// `hermes_constants:hermes_root_for_environment.<locals>.<lambda>`
fn hermes_root_for_environment_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        let names = locals.shared("names");
        Ok(item(
            world,
            &names.get(),
            &world
                .call(
                    &world
                        .call(
                            &match_,
                            "group",
                            Args::new([world.get(&match_, "lastindex").await?]),
                        )
                        .await?,
                    "upper",
                    Args::default(),
                )
                .await?,
        )
        .await?)
    })
}

/// `hermes_constants:_warn_profile_fallback_once`
fn warn_profile_fallback_once(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .look_up("hermes_constants:_profile_fallback_warned")
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        put_global(
            world,
            "hermes_constants",
            "_profile_fallback_warned",
            Val::Bool(true),
        )
        .await?;
        let mut fallback_home = Val::None;
        let mut active = Val::None;
        let mut done_1 = block(async {
            fallback_home = call(
                world,
                "hermes_constants:_get_platform_default_hermes_home",
                Args::default(),
            )
            .await?;
            let active_path = op(world, Op::Div, &fallback_home, &text("active_profile")).await?;
            active = if world
                .is_true(&world.call(&active_path, "exists", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &world
                            .call(
                                &active_path,
                                "read_text",
                                Args::default().with("encoding", text("utf-8")),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:UnicodeDecodeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    active = text("");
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
        if world.is_true(&active).await? && (!equal(world, &active, &text("default")).await?) {
            let msg = {
                let mut shown_3 = String::new();
                shown_3
                    .push_str("[HERMES_HOME fallback] HERMES_HOME is unset but active profile is ");
                shown_3 += &shown(world, &active, 'r', "").await?;
                shown_3.push_str(". Falling back to ");
                shown_3 += &shown(world, &fallback_home, ' ', "").await?;
                shown_3.push_str(", which is the DEFAULT profile — not ");
                shown_3 += &shown(world, &active, 'r', "").await?;
                shown_3.push_str(". Any data this process writes will land in the wrong profile. The subprocess spawner should pass HERMES_HOME explicitly (see issue #18594).");
                Val::from(shown_3)
            };
            let scope_4 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                call(
                    world,
                    "sys:stderr.write",
                    Args::new([op(world, Op::Add, &msg, &text("\n")).await?]),
                )
                .await?;
                call(world, "sys:stderr.flush", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:_is_hermes_profiles_root`
fn is_hermes_profiles_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profiles_dir = locals.take("profiles_dir");
        let root = world.get(&profiles_dir, "parent").await?;
        if equal(world, &world.get(&root, "name").await?, &text(".hermes")).await? {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            if {
                let mut found_2 = false;
                let mut each_4 = Each::of(
                    world,
                    &world
                        .look_up("hermes_constants:_HERMES_HOME_MARKERS")
                        .await?,
                )
                .await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let marker = thing_5;
                    if (world
                        .is_true(
                            &world
                                .call(
                                    &op(world, Op::Div, &root, &marker).await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_2 = true;
                        break 'search_3;
                    }
                }
                found_2
            } || world
                .is_true(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &profiles_dir,
                                &world
                                    .look_up("hermes_constants:_DELETED_PROFILES_DIR")
                                    .await?,
                            )
                            .await?,
                            "is_dir",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_7 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &root,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_constants:get_default_hermes_root",
                                Args::default(),
                            )
                            .await?,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_constants:_given_then_resolved`
fn given_then_resolved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        locals.give(path.clone()).await?;
        locals
            .give(
                world
                    .call(
                        &path,
                        "resolve",
                        Args::default().with("strict", Val::Bool(false)),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_constants:_may_be_one_dir`
fn may_be_one_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "posixpath:samestat",
                    Args::new([
                        call(world, "os:stat", Args::new([left.clone()])).await?,
                        call(world, "os:stat", Args::new([right.clone()])).await?,
                    ]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_constants:archived_tombstone_name`
fn archived_tombstone_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        Ok(
            if (equal(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(3),
            )
            .await?)
                && (equal(
                    world,
                    &item(
                        world,
                        &parts,
                        &slice(world, Val::None, Val::Int(2), Val::None).await?,
                    )
                    .await?,
                    &Val::tuple([
                        text("profiles"),
                        world
                            .look_up("hermes_constants:_DELETED_PROFILES_DIR")
                            .await?,
                    ]),
                )
                .await?)
            {
                item(world, &parts, &Val::Int(2)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_constants:mark_named_profile_deleted`
fn mark_named_profile_deleted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let incomplete = locals.take("incomplete");
        let marker = call(
            world,
            "hermes_constants:profile_tombstone_path",
            Args::new([call(
                world,
                "hermes_constants:Path",
                Args::new([profile_home.clone()]),
            )
            .await?]),
        )
        .await?;
        world
            .call(
                &world.get(&marker, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &marker,
                "write_bytes",
                Args::new([if world.is_true(&incomplete).await? {
                    world
                        .look_up("hermes_constants:TOMBSTONE_INCOMPLETE")
                        .await?
                } else {
                    world.look_up("hermes_constants:TOMBSTONE_DELETED").await?
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_constants:clear_named_profile_deleted`
fn clear_named_profile_deleted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        world
            .call(
                &call(
                    world,
                    "hermes_constants:profile_tombstone_path",
                    Args::new([call(
                        world,
                        "hermes_constants:Path",
                        Args::new([profile_home.clone()]),
                    )
                    .await?]),
                )
                .await?,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_constants:restoring_profile_homes`
fn restoring_profile_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world.look_up("hermes_constants:_RESTORING").await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world.look_up("hermes_constants:_RESTORING").await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:_refuse_retired_profile_home`
fn refuse_retired_profile_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let args_ = locals.take("args");
        if (!equal(world, &event, &text("os.mkdir")).await?)
            || world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_constants:_RESTORING").await?,
                            "get",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut path = Val::None;
        let mut done_1 = block(async {
            path = call(
                world,
                "os:fsdecode",
                Args::new([item(world, &args_, &Val::Int(0)).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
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
        if world
            .is_true(&call(world, "posixpath:isabs", Args::new([path.clone()])).await?)
            .await?
        {
            if !contains(world, &path, &text("profiles")).await? {
                return Ok(Val::None);
            }
        } else if !equal(
            world,
            &item(world, &args_, &Val::Int(2)).await?,
            &Val::Int(-1),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                path.clone(),
                call(
                    world,
                    "posixpath:normpath",
                    Args::new([call(world, "posixpath:abspath", Args::new([path.clone()])).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let raw = part_3;
        path = part_4;
        if (!equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
            && (contains(
                world,
                &world
                    .call(&raw, "split", Args::new([world.look_up("os:sep").await?]))
                    .await?,
                &world.look_up("os:pardir").await?,
            )
            .await?)
        {
            path = call(
                world,
                "hermes_constants:_apply_pardir",
                Args::new([raw.clone()]),
            )
            .await?;
        }
        let [part_5, part_6] = unpack(
            world,
            &call(world, "posixpath:split", Args::new([path.clone()])).await?,
        )
        .await?;
        let parent = part_5;
        let name = part_6;
        if (!equal(
            world,
            &call(world, "posixpath:basename", Args::new([parent.clone()])).await?,
            &text("profiles"),
        )
        .await?)
            || world
                .is_true(
                    &world
                        .call(&name, "startswith", Args::new([text(".")]))
                        .await?,
                )
                .await?
            || !world.is_true(&name).await?
        {
            return Ok(Val::None);
        }
        let home = call(world, "hermes_constants:Path", Args::new([path.clone()])).await?;
        if !(world
            .is_true(&call(world, "posixpath:lexists", Args::new([path.clone()])).await?)
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "posixpath:lexists",
                        Args::new([call(
                            world,
                            "hermes_constants:profile_tombstone_path",
                            Args::new([home.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?
            && (equal(
                world,
                &call(
                    world,
                    "hermes_constants:named_profile_home",
                    Args::new([home.clone()]),
                )
                .await?,
                &home,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_constants:_is_this_hermes_root",
                        Args::new([
                            call(world, "posixpath:dirname", Args::new([parent.clone()])).await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(world, &call(world, "builtins:FileNotFoundError", Args::new([world.look_up("errno:ENOENT").await?, { let mut shown_7 = String::new();
shown_7.push_str("Profile '");
shown_7 += &shown(world, &name, ' ', "").await?;
shown_7.push_str("' was deleted or renamed; create it again with `hermes profile create ");
shown_7 += &shown(world, &name, ' ', "").await?;
shown_7.push_str("`");
Val::from(shown_7) }, path.clone()])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:_is_this_hermes_root`
fn is_this_hermes_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "posixpath:samefile",
                    Args::new([
                        root.clone(),
                        call(
                            world,
                            "hermes_constants:get_default_hermes_root",
                            Args::default(),
                        )
                        .await?,
                    ]),
                )
                .await?,
            ));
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
                    world.name("builtins:ValueError")?,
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

/// `hermes_constants:_repair_found_home`
fn repair_found_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let repair_user_dir = world.look_up("hermes_dir_acl:repair_user_dir").await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "stat:S_ISDIR",
                    Args::new([world
                        .get(
                            &world.call(&home, "stat", Args::default()).await?,
                            "st_mode",
                        )
                        .await?]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileExistsError",
                    Args::new([
                        world.look_up("errno:EEXIST").await?,
                        call(
                            world,
                            "os:strerror",
                            Args::new([world.look_up("errno:EEXIST").await?]),
                        )
                        .await?,
                        call(world, "builtins:str", Args::new([home.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(&repair_user_dir, "__call__", Args::new([home.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_constants:_mkdir_below_home`
fn mkdir_below_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let path = locals.take("path");
        let make_user_dir = world.look_up("hermes_dir_acl:make_user_dir").await?;
        let mut done_1 = block(async {
            world
                .call(
                    &make_user_dir,
                    "__call__",
                    Args::new([path.clone()]).with("exist_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    if equal(world, &world.get(&path, "parent").await?, &home).await? {
                        return Err(error_2.clone());
                    }
                    call(
                        world,
                        "hermes_constants:_mkdir_below_home",
                        Args::new([home.clone(), world.get(&path, "parent").await?]),
                    )
                    .await?;
                    if !equal(world, &world.get(&path, "name").await?, &text("..")).await? {
                        world
                            .call(
                                &make_user_dir,
                                "__call__",
                                Args::new([path.clone()]).with("exist_ok", Val::Bool(true)),
                            )
                            .await?;
                    }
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

/// `hermes_constants:_mkdir_through_pardir`
fn mkdir_through_pardir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let path = locals.take("path");
        let make_user_dir = world.look_up("hermes_dir_acl:make_user_dir").await?;
        if !home.is_none()
            && (!contains(
                world,
                &world.get(&path, "parts").await?,
                &world.look_up("os:pardir").await?,
            )
            .await?)
            && (contains(world, &world.get(&path, "parents").await?, &home).await?)
        {
            call(
                world,
                "hermes_constants:_mkdir_below_home",
                Args::new([home.clone(), path.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        if !equal(
            world,
            &world.get(&path, "name").await?,
            &world.look_up("os:pardir").await?,
        )
        .await?
        {
            let landed = if contains(
                world,
                &world.get(&path, "parts").await?,
                &world.look_up("os:pardir").await?,
            )
            .await?
            {
                call(
                    world,
                    "hermes_constants:Path",
                    Args::new([call(
                        world,
                        "hermes_constants:_apply_pardir",
                        Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                    )
                    .await?]),
                )
                .await?
            } else {
                path.clone()
            };
            if equal(
                world,
                &call(
                    world,
                    "hermes_constants:assert_named_profile_home_live",
                    Args::new([path.clone()]),
                )
                .await?,
                &landed,
            )
            .await?
            {
                call(
                    world,
                    "hermes_constants:_repair_found_home",
                    Args::new([path.clone()]),
                )
                .await?;
                return Ok(Val::None);
            }
        }
        let mut done_1 = block(async {
            world
                .call(
                    &make_user_dir,
                    "__call__",
                    Args::new([path.clone()]).with("exist_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    if contains(
                        world,
                        &Val::tuple([home.clone(), path.clone()]),
                        &world.get(&path, "parent").await?,
                    )
                    .await?
                    {
                        return Err(error_2.clone());
                    }
                    call(
                        world,
                        "hermes_constants:_mkdir_through_pardir",
                        Args::new([home.clone(), world.get(&path, "parent").await?]),
                    )
                    .await?;
                    if !equal(
                        world,
                        &world.get(&path, "name").await?,
                        &world.look_up("os:pardir").await?,
                    )
                    .await?
                    {
                        world
                            .call(
                                &make_user_dir,
                                "__call__",
                                Args::new([path.clone()]).with("exist_ok", Val::Bool(true)),
                            )
                            .await?;
                    }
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

/// `hermes_constants:_packaged_dir`
fn packaged_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_var = locals.take("env_var");
        let default = locals.take("default");
        let subdir = locals.take("subdir");
        let override_ = world
            .call(
                &call(world, "os:getenv", Args::new([env_var.clone(), text("")])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&override_).await? {
            call(
                world,
                "hermes_constants:Path",
                Args::new([override_.clone()]),
            )
            .await?
        } else {
            if !default.is_none() {
                default.clone()
            } else {
                op(
                    world,
                    Op::Div,
                    &call(world, "hermes_constants:get_hermes_home", Args::default()).await?,
                    &subdir,
                )
                .await?
            }
        })
    })
}

/// `hermes_constants:iter_hermes_node_dirs`
fn iter_hermes_node_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let node_dir = op(
            world,
            Op::Div,
            &{
                let first_1 = home.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(world, "hermes_constants:get_hermes_home", Args::default()).await?
                }
            },
            &text("node"),
        )
        .await?;
        Ok(
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                list(vec![
                    node_dir.clone(),
                    op(world, Op::Div, &node_dir, &text("bin")).await?,
                ])
            } else {
                list(vec![
                    op(world, Op::Div, &node_dir, &text("bin")).await?,
                    node_dir.clone(),
                ])
            },
        )
    })
}

/// `hermes_constants:_candidate_node_command_names`
fn candidate_node_command_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let base = world
            .get(
                &call(world, "hermes_constants:Path", Args::new([command.clone()])).await?,
                "name",
            )
            .await?;
        if (!equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
            || (contains(world, &base, &text(".")).await?)
        {
            return Ok(list(vec![base.clone()]));
        }
        world
            .call(
                &world
                    .look_up("hermes_constants:_WINDOWS_NODE_SHIMS")
                    .await?,
                "get",
                Args::new([
                    world.call(&base, "lower", Args::default()).await?,
                    list(vec![
                        {
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &base, ' ', "").await?;
                            shown_1.push_str(".cmd");
                            Val::from(shown_1)
                        },
                        {
                            let mut shown_2 = String::new();
                            shown_2 += &shown(world, &base, ' ', "").await?;
                            shown_2.push_str(".exe");
                            Val::from(shown_2)
                        },
                        base.clone(),
                    ]),
                ]),
            )
            .await
    })
}

/// `hermes_constants:_run_version_probe`
fn run_version_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let kwargs = locals.take("kwargs");
        let subprocess = world.look_up("subprocess").await?;
        let mut done_1 = block(async {
            let windows_hide_flags = world
                .look_up("hermes_cli._subprocess_compat:windows_hide_flags")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &subprocess,
                        "run",
                        Args::new([argv.clone()])
                            .with("capture_output", Val::Bool(true))
                            .with("timeout", Val::Int(10))
                            .with(
                                "creationflags",
                                world
                                    .call(&windows_hide_flags, "__call__", Args::default())
                                    .await?,
                            )
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.get(&subprocess, "TimeoutExpired").await?,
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
        Ok(Val::None)
    })
}

/// `hermes_constants:_version_probe_ok`
fn version_probe_ok(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let result = call(
            world,
            "hermes_constants:_run_version_probe",
            Args::new([list(vec![path.clone(), text("--version")])]).with(
                "env",
                call(
                    world,
                    "hermes_constants:with_hermes_node_path",
                    Args::default(),
                )
                .await?,
            ),
        )
        .await?;
        Ok(Val::Bool(
            !result.is_none()
                && (equal(
                    world,
                    &world.get(&result, "returncode").await?,
                    &Val::Int(0),
                )
                .await?),
        ))
    })
}

/// `hermes_constants:_is_executable_file`
fn is_executable_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok({
            let first_1 = call(world, "posixpath:exists", Args::new([path.clone()])).await?;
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

/// `hermes_constants:node_tool_runnable`
fn node_tool_runnable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !world.is_true(&path).await? {
            return Ok(Val::Bool(false));
        }
        let present = if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?
        {
            world
                .call(
                    &call(world, "hermes_constants:Path", Args::new([path.clone()])).await?,
                    "is_file",
                    Args::default(),
                )
                .await?
        } else {
            call(
                world,
                "hermes_constants:_is_executable_file",
                Args::new([path.clone()]),
            )
            .await?
        };
        Ok({
            let first_1 = present.clone();
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_constants:_version_probe_ok",
                    Args::new([path.clone()]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_constants:hermes_managed_node_tree_present`
fn hermes_managed_node_tree_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let names = list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &Val::tuple([text("node"), text("npm"), text("npx")])).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let c = thing_3;
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_constants:_candidate_node_command_names",
                        Args::new([c.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let n = thing_5;
                    all_1.push(n.clone());
                }
            }
            all_1
        });
        Ok(Val::Bool({
            let mut found_6 = false;
            let mut each_8 = Each::of(
                world,
                &call(
                    world,
                    "hermes_constants:iter_hermes_node_dirs",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let directory = thing_9;
                let mut each_10 = Each::of(world, &names).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let name = thing_11;
                    if (world
                        .is_true(
                            &world
                                .call(
                                    &op(world, Op::Div, &directory, &name).await?,
                                    "is_file",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_6 = true;
                        break 'search_7;
                    }
                }
            }
            found_6
        }))
    })
}

/// `hermes_constants:find_node_executable`
fn find_node_executable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut command = locals.take("command");
        command = call(world, "builtins:str", Args::new([command.clone()])).await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &Val::tuple([text("/"), text("\\")])).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let sep = thing_4;
                if (contains(world, &command, &sep).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                return Ok(
                    if world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_constants:Path",
                                        Args::new([command.clone()]),
                                    )
                                    .await?,
                                    "is_file",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                    {
                        command.clone()
                    } else {
                        Val::None
                    },
                );
            }
            return call(world, "shutil:which", Args::new([command.clone()])).await;
        }
        let mut base = world.call(&command, "lower", Args::default()).await?;
        let mut each_5 = Each::of(
            world,
            &Val::tuple([text(".cmd"), text(".exe"), text(".ps1")]),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let suffix = thing_6;
            base = world
                .call(&base, "removesuffix", Args::new([suffix.clone()]))
                .await?;
        }
        let package_name = world
            .call(
                &{
                    let new_7 = NewDict::default();
                    new_7.put(text("node"), text("node"));
                    new_7.put(text("npm"), text("npm"));
                    new_7.put(text("npx"), text("npm"));
                    new_7.done()
                },
                "get",
                Args::new([base.clone()]),
            )
            .await?;
        let mut name = Val::None;
        let mut candidate = Val::None;
        if !package_name.is_none() {
            let installed_package = world.look_up("pm:installed_package").await?;
            let installed = world
                .call(
                    &installed_package,
                    "__call__",
                    Args::new([package_name.clone()]),
                )
                .await?;
            if installed.is_none() || (world.get(&installed, "binary").await?.is_none()) {
                return Ok(Val::None);
            }
            if !equal(world, &base, &text("npx")).await? {
                return call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&installed, "binary").await?]),
                )
                .await;
            }
            let mut each_8 = Each::of(
                world,
                &call(
                    world,
                    "hermes_constants:_candidate_node_command_names",
                    Args::new([text("npx")]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                name = thing_9;
                candidate = op(
                    world,
                    Op::Div,
                    &world.get(&installed, "binary.parent").await?,
                    &name,
                )
                .await?;
                if world
                    .is_true(&world.call(&candidate, "is_file", Args::default()).await?)
                    .await?
                {
                    return call(world, "builtins:str", Args::new([candidate.clone()])).await;
                }
            }
            return Ok(Val::None);
        }
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return call(world, "shutil:which", Args::new([command.clone()])).await;
        }
        let directories = list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(
                world,
                &world
                    .call(
                        &call(world, "os:environ.get", Args::new([text("PATH"), text("")])).await?,
                        "split",
                        Args::new([world.look_up("os:pathsep").await?]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let d = thing_12;
                if !world.is_true(&d).await? {
                    continue;
                }
                all_10.push(d.clone());
            }
            all_10
        });
        let mut directory = Val::None;
        let mut each_13 = Each::of(
            world,
            &call(
                world,
                "hermes_constants:_candidate_node_command_names",
                Args::new([command.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            name = thing_14;
            let mut each_15 = Each::of(world, &directories).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                directory = thing_16;
                candidate = op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_constants:Path",
                        Args::new([directory.clone()]),
                    )
                    .await?,
                    &name,
                )
                .await?;
                if world
                    .is_true(&world.call(&candidate, "is_file", Args::default()).await?)
                    .await?
                {
                    return call(world, "builtins:str", Args::new([candidate.clone()])).await;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:with_hermes_node_path`
fn with_hermes_node_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let env_for = world.look_up("pm:env_for").await?;
        world
            .call(
                &env_for,
                "__call__",
                Args::new([text("npm")]).with("base_env", env.clone()),
            )
            .await
    })
}

/// `hermes_constants:_legacy_path_has_content`
fn legacy_path_has_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = world.call(&path, "lstat", Args::default()).await?;
            if world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISLNK",
                        Args::new([world.get(&st, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?
            {
                st = world.call(&path, "stat", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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
            .is_true(
                &call(
                    world,
                    "stat:S_ISDIR",
                    Args::new([world.get(&st, "st_mode").await?]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut done_3 = block(async {
            call(
                world,
                "builtins:next",
                Args::new([world.call(&path, "iterdir", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:StopIteration")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_constants:secure_parent_dir`
fn secure_parent_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let parent = world
            .call(
                &world.get(&path, "parent").await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if (equal(
            world,
            &parent,
            &call(world, "hermes_constants:Path", Args::new([text("/")])).await?,
        )
        .await?)
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&parent, "parts").await?]),
                )
                .await?,
                &Val::Int(3),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if (equal(
            world,
            &parent,
            &world.look_up("hermes_constants:_INSTALL_ROOT").await?,
        )
        .await?)
            || (contains(
                world,
                &world.get(&parent, "parents").await?,
                &world.look_up("hermes_constants:_INSTALL_ROOT").await?,
            )
            .await?)
        {
            let logging = world.look_up("logging").await?;
            world.call(&world.call(&logging, "getLogger", Args::new([text("hermes_constants")])).await?, "warning", Args::new([text("Not restricting permissions on %s: it is inside the hermes-agent install directory (%s). Credential files are normally stored under the hermes home directory instead."), parent.clone(), world.look_up("hermes_constants:_INSTALL_ROOT").await?])).await?;
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "os:chmod",
                Args::new([parent.clone(), Val::Int(448)]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:_norm_home_path`
fn norm_home_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let raw = world
            .call(
                &{
                    let first_1 = path.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return Ok(text(""));
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "posixpath:normcase",
                    Args::new([call(
                        world,
                        "posixpath:abspath",
                        Args::new([
                            call(world, "posixpath:expanduser", Args::new([raw.clone()])).await?,
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(
                        call(world, "posixpath:normcase", Args::new([raw.clone()])).await?,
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
        Ok(Val::None)
    })
}

/// `hermes_constants:_profile_home_path`
fn profile_home_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let hermes_home = {
            let first_3 = call(
                world,
                "hermes_constants:get_hermes_home_override",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_1 = world
                        .call(
                            &{
                                let first_2 = env.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("HERMES_HOME")]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(world, "os:getenv", Args::new([text("HERMES_HOME")])).await?
                    }
                }
            }
        };
        if !world.is_true(&hermes_home).await? {
            return Ok(Val::None);
        }
        let profile_home = call(
            world,
            "builtins:str",
            Args::new([op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_constants:_expand_hermes_home",
                    Args::new([hermes_home.clone()]),
                )
                .await?,
                &text("home"),
            )
            .await?]),
        )
        .await?;
        Ok(
            if world
                .is_true(&call(world, "posixpath:isdir", Args::new([profile_home.clone()])).await?)
                .await?
            {
                profile_home.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_constants:_is_profile_home`
fn is_profile_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let profile_home = locals.take("profile_home");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_2 = candidate.clone();
                if world.is_true(&first_2).await? {
                    {
                        let first_1 = profile_home.clone();
                        if world.is_true(&first_1).await? {
                            Val::Bool(
                                equal(
                                    world,
                                    &call(
                                        world,
                                        "hermes_constants:_norm_home_path",
                                        Args::new([candidate.clone()]),
                                    )
                                    .await?,
                                    &call(
                                        world,
                                        "hermes_constants:_norm_home_path",
                                        Args::new([profile_home.clone()]),
                                    )
                                    .await?,
                                )
                                .await?,
                            )
                        } else {
                            first_1
                        }
                    }
                } else {
                    first_2
                }
            }]),
        )
        .await
    })
}

/// `hermes_constants:_env_get`
fn env_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let key = locals.take("key");
        let default = locals.take("default");
        world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world.call(&env, "get", Args::new([key.clone()])).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            call(
                                world,
                                "os:getenv",
                                Args::new([key.clone(), default.clone()]),
                            )
                            .await?
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_constants:_iter_real_home_candidates`
fn iter_real_home_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut env = locals.take("env");
        env = {
            let first_1 = env.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let candidates = list(vec![
            call(
                world,
                "hermes_constants:_env_get",
                Args::new([env.clone(), text("HERMES_REAL_HOME")]),
            )
            .await?,
            call(
                world,
                "hermes_constants:_env_get",
                Args::new([env.clone(), text("HOME")]),
            )
            .await?,
        ]);
        let scope_2 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let pwd = world.look_up("pwd").await?;
            world
                .call(
                    &candidates,
                    "append",
                    Args::new([world
                        .call(
                            &world
                                .get(
                                    &world
                                        .call(
                                            &pwd,
                                            "getpwuid",
                                            Args::new([
                                                call(world, "os:getuid", Args::default()).await?
                                            ]),
                                        )
                                        .await?,
                                    "pw_dir",
                                )
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &candidates,
                "append",
                Args::new([call(
                    world,
                    "hermes_constants:_env_get",
                    Args::new([env.clone(), text("USERPROFILE")]),
                )
                .await?]),
            )
            .await?;
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_constants:_env_get",
                    Args::new([env.clone(), text("HOMEDRIVE")]),
                )
                .await?,
                call(
                    world,
                    "hermes_constants:_env_get",
                    Args::new([env.clone(), text("HOMEPATH")]),
                )
                .await?,
            ]),
        )
        .await?;
        let drive = part_4;
        let path = part_5;
        if world.is_true(&drive).await? && world.is_true(&path).await? {
            world
                .call(
                    &candidates,
                    "append",
                    Args::new([
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &path,
                                        "startswith",
                                        Args::new([Val::tuple([text("\\"), text("/")])]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            {
                                let mut shown_6 = String::new();
                                shown_6 += &shown(world, &drive, ' ', "").await?;
                                shown_6 += &shown(world, &path, ' ', "").await?;
                                Val::from(shown_6)
                            }
                        } else {
                            call(
                                world,
                                "posixpath:join",
                                Args::new([drive.clone(), path.clone()]),
                            )
                            .await?
                        },
                    ]),
                )
                .await?;
        }
        let expanded = call(world, "posixpath:expanduser", Args::new([text("~")])).await?;
        if !equal(world, &expanded, &text("~")).await? {
            world
                .call(&candidates, "append", Args::new([expanded.clone()]))
                .await?;
        }
        Ok(list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &candidates).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let c = thing_9;
                if !world.is_true(&c).await? {
                    continue;
                }
                all_7.push(c.clone());
            }
            all_7
        }))
    })
}

/// `hermes_constants:_bound_terminal_home_mode`
fn bound_terminal_home_mode(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_terminal_scope = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "sys:modules.get",
                    Args::new([text("terminal_backends.terminal_scope")]),
                )
                .await?,
                text("get_terminal_scope"),
                Val::None,
            ]),
        )
        .await?;
        let policy = if !get_terminal_scope.is_none() {
            world
                .call(&get_terminal_scope, "__call__", Args::default())
                .await?
        } else {
            Val::None
        };
        let mode = if policy.is_none() {
            Val::None
        } else {
            world
                .call(&policy, "get", Args::new([text("TERMINAL_HOME_MODE")]))
                .await?
        };
        Ok(if mode.is_none() {
            Val::None
        } else {
            {
                let first_1 = world
                    .call(
                        &call(world, "builtins:str", Args::new([mode.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("auto")
                }
            }
        })
    })
}

/// `hermes_constants:socket_safe_tmpdir`
fn socket_safe_tmpdir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tempfile = world.look_up("tempfile").await?;
        if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            return Ok(text("/tmp"));
        }
        let candidate = world.call(&tempfile, "gettempdir", Args::default()).await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([candidate.clone()])).await?,
            &world
                .look_up("hermes_constants:SOCKET_TMPDIR_MAX_LEN")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?)
            || !(world
                .is_true(&call(world, "posixpath:isdir", Args::new([text("/tmp")])).await?)
                .await?)
        {
            return Ok(candidate.clone());
        }
        Ok(text("/tmp"))
    })
}

/// `hermes_constants:_resolve_hermes_uid_gid`
fn resolve_hermes_uid_gid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let env_int = world.closure(
            "hermes_constants:_resolve_hermes_uid_gid.<locals>._env_int",
            &[],
            resolve_hermes_uid_gid_env_int,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[],
        );
        Ok(Val::tuple([
            world
                .call(&env_int, "__call__", Args::new([text("HERMES_UID")]))
                .await?,
            world
                .call(&env_int, "__call__", Args::new([text("HERMES_GID")]))
                .await?,
        ]))
    })
}

/// `hermes_constants:_resolve_hermes_uid_gid.<locals>._env_int`
fn resolve_hermes_uid_gid_env_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_2 = world
                            .call(
                                &call(world, "os:environ.get", Args::new([name.clone(), text("")]))
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::None
                        }
                    }]),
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
                    world.name("builtins:TypeError")?,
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
        Ok(Val::None)
    })
}

/// `hermes_constants:_chown_to_hermes_uid`
fn chown_to_hermes_uid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_constants:_resolve_hermes_uid_gid",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let uid = part_1;
        let gid = part_2;
        if uid.is_none() && gid.is_none() {
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            call(
                world,
                "os:chown",
                Args::new([
                    path.clone(),
                    if !uid.is_none() {
                        uid.clone()
                    } else {
                        Val::Int(-1)
                    },
                    if !gid.is_none() {
                        gid.clone()
                    } else {
                        Val::Int(-1)
                    },
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:NotImplementedError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_constants:prune_scratch_dir`
fn prune_scratch_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scratch = locals.take("scratch");
        let max_idle_hours = locals.take("max_idle_hours");
        let prune_idle_entries = world
            .look_up("hermes_constants_scratch:prune_idle_entries")
            .await?;
        let root = if !scratch.is_none() {
            scratch.clone()
        } else {
            call(
                world,
                "hermes_constants:get_scratch_dir",
                Args::default().with("prune", Val::Bool(false)),
            )
            .await?
        };
        let log_file = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world.get(&root, "parent.parent").await?,
                &text("logs"),
            )
            .await?,
            &text("scratch-prune.log"),
        )
        .await?;
        world
            .call(
                &prune_idle_entries,
                "__call__",
                Args::new([
                    root.clone(),
                    max_idle_hours.clone(),
                    call(
                        world,
                        "builtins:frozenset",
                        Args::new([set(
                            world,
                            vec![
                                world
                                    .look_up("hermes_constants:_SCRATCH_PRUNE_STAMP")
                                    .await?,
                            ],
                        )
                        .await?]),
                    )
                    .await?,
                    log_file.clone(),
                ]),
            )
            .await
    })
}

/// `hermes_constants:prune_scratch_dir_if_due`
fn prune_scratch_dir_if_due(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scratch = locals.take("scratch");
        let running_service = locals.take("running_service");
        let time = world.look_up("time").await?;
        let stamp = op(
            world,
            Op::Div,
            &scratch,
            &world
                .look_up("hermes_constants:_SCRATCH_PRUNE_STAMP")
                .await?,
        )
        .await?;
        let mut done_1 = block(async {
            if ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &world.call(&time, "time", Args::default()).await?,
                    &world
                        .get(
                            &world.call(&stamp, "stat", Args::default()).await?,
                            "st_mtime",
                        )
                        .await?,
                )
                .await?,
                &world
                    .look_up("hermes_constants:_SCRATCH_PRUNE_INTERVAL_SECONDS")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut started = Val::Bool(false);
        let scope_3 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world.call(&stamp, "touch", Args::default()).await?;
            let spawn_prune = world
                .look_up("hermes_constants_scratch_detach:spawn_prune")
                .await?;
            world
                .call(
                    &spawn_prune,
                    "__call__",
                    Args::new([scratch.clone()]).with("running_service", running_service.clone()),
                )
                .await?;
            started = Val::Bool(true);
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(started.clone())
    })
}

/// `hermes_constants:_prune_scratch_dir_once`
fn prune_scratch_dir_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scratch = locals.take("scratch");
        let root = world.call(&scratch, "resolve", Args::default()).await?;
        if (!contains(
            world,
            &world
                .look_up("hermes_constants:_scratch_pruned_roots")
                .await?,
            &root,
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_constants:prune_scratch_dir_if_due",
                        Args::new([scratch.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_constants:_scratch_pruned_roots")
                        .await?,
                    "add",
                    Args::new([root.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:scratch_dir_usage_bytes`
fn scratch_dir_usage_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scratch = locals.take("scratch");
        let root = if !scratch.is_none() {
            scratch.clone()
        } else {
            call(
                world,
                "hermes_constants:get_scratch_dir",
                Args::default().with("prune", Val::Bool(false)),
            )
            .await?
        };
        let mut total = Val::Int(0);
        let mut name = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "os:walk",
                Args::new([root.clone()]).with(
                    "onerror",
                    world.closure(
                        "hermes_constants:scratch_dir_usage_bytes.<locals>.<lambda>",
                        &[],
                        scratch_dir_usage_bytes_lambda,
                        vec![Param {
                            name: "_e",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let dirpath = part_3;
            let _dirnames = part_4;
            let filenames = part_5;
            let mut each_6 = Each::of(world, &filenames).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                name = thing_7;
                let scope_8 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    total = change(
                        world,
                        Op::Add,
                        &total,
                        &world
                            .get(
                                &call(
                                    world,
                                    "os:lstat",
                                    Args::new([call(
                                        world,
                                        "posixpath:join",
                                        Args::new([dirpath.clone(), name.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                                "st_size",
                            )
                            .await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_8, done_9).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        Ok(total.clone())
    })
}

/// `hermes_constants:scratch_dir_usage_bytes.<locals>.<lambda>`
fn scratch_dir_usage_bytes_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_constants:export_scratch_tmp_env`
fn export_scratch_tmp_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let changed = call(
            world,
            "hermes_constants:apply_scratch_tmp_env",
            Args::new([world.look_up("os:environ").await?]),
        )
        .await?;
        if world.is_true(&changed).await? {
            let tempfile = world.look_up("tempfile").await?;
            world.set(&tempfile, "tempdir", Val::None).await?;
        } else if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let scratch = op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_constants:get_process_hermes_home",
                            Args::default(),
                        )
                        .await?,
                        &text("cache"),
                    )
                    .await?,
                    &text("scratch"),
                )
                .await?;
                if world
                    .is_true(&world.call(&scratch, "is_dir", Args::default()).await?)
                    .await?
                {
                    call(
                        world,
                        "hermes_constants:_prune_scratch_dir_once",
                        Args::new([scratch.clone()]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(changed.clone())
    })
}

/// `hermes_constants:_canonical_model_variants`
fn canonical_model_variants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let dash_to_dot = Shared::of(world.closure(
            "hermes_constants:_canonical_model_variants.<locals>.<lambda>",
            &[],
            canonical_model_variants_lambda,
            vec![Param {
                name: "s",
                kind: "",
                default: None,
            }],
            &[],
        ));
        let dot_to_dash = Shared::of(world.closure(
            "hermes_constants:_canonical_model_variants.<locals>.<lambda>",
            &[],
            canonical_model_variants_lambda_2,
            vec![Param {
                name: "s",
                kind: "",
                default: None,
            }],
            &[],
        ));
        let seen = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let variants = Shared::of(list(vec![]));
        let add = Shared::of(world.closure(
            "hermes_constants:_canonical_model_variants.<locals>._add",
            &[],
            canonical_model_variants_add,
            vec![Param {
                name: "values",
                kind: "*",
                default: None,
            }],
            &[("seen", &seen), ("variants", &variants)],
        ));
        let add_with_derivatives = world.closure(
            "hermes_constants:_canonical_model_variants.<locals>._add_with_derivatives",
            &[],
            canonical_model_variants_add_with_derivatives,
            vec![Param {
                name: "s",
                kind: "",
                default: None,
            }],
            &[
                ("_add", &add),
                ("_dash_to_dot", &dash_to_dot),
                ("_dot_to_dash", &dot_to_dash),
            ],
        );
        world
            .call(
                &add_with_derivatives,
                "__call__",
                Args::new([model.clone()]),
            )
            .await?;
        let parts = world.call(&model, "split", Args::new([text("/")])).await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &add_with_derivatives,
                    "__call__",
                    Args::new([item(world, &parts, &Val::Int(-1)).await?]),
                )
                .await?;
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &add_with_derivatives,
                    "__call__",
                    Args::new([world
                        .call(
                            &text("/"),
                            "join",
                            Args::new([item(
                                world,
                                &parts,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?]),
                )
                .await?;
        }
        let known_providers = Val::tuple([
            text("anthropic"),
            text("openai"),
            text("google"),
            text("openrouter"),
            text("groq"),
            text("mistral"),
            text("xai"),
            text("cohere"),
            text("perplexity"),
            text("together"),
            text("fireworks"),
            text("deepseek"),
        ]);
        let mut v = Val::None;
        let mut each_1 = Each::of(
            world,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &variants.get()).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let v_2 = thing_5;
                    if !(!contains(world, &v_2, &text("/")).await?) {
                        continue;
                    }
                    all_3.push(v_2.clone());
                }
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            v = thing_2;
            world
                .call(
                    &add.get(),
                    "__call__",
                    Args::default()
                        .all(
                            &world
                                .iterator(&list({
                                    let mut all_6 = Vec::new();
                                    let mut each_7 = Each::of(world, &known_providers).await?;
                                    while let Some(thing_8) = each_7.next(world).await? {
                                        let provider = thing_8;
                                        all_6.push({
                                            let mut shown_9 = String::new();
                                            shown_9 += &shown(world, &provider, ' ', "").await?;
                                            shown_9.push_str("/");
                                            shown_9 += &shown(world, &v, ' ', "").await?;
                                            Val::from(shown_9)
                                        });
                                    }
                                    all_6
                                }))
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?;
        }
        let known_aggregators = Val::tuple([
            text("openrouter"),
            text("opencode"),
            text("fireworks"),
            text("groq"),
            text("together"),
        ]);
        let mut each_10 = Each::of(
            world,
            &list({
                let mut all_12 = Vec::new();
                let mut each_13 = Each::of(world, &variants.get()).await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let v_2 = thing_14;
                    if !(equal(
                        world,
                        &world.call(&v_2, "count", Args::new([text("/")])).await?,
                        &Val::Int(1),
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_12.push(v_2.clone());
                }
                all_12
            }),
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            v = thing_11;
            world
                .call(
                    &add.get(),
                    "__call__",
                    Args::default()
                        .all(
                            &world
                                .iterator(&list({
                                    let mut all_15 = Vec::new();
                                    let mut each_16 = Each::of(world, &known_aggregators).await?;
                                    while let Some(thing_17) = each_16.next(world).await? {
                                        let agg = thing_17;
                                        all_15.push({
                                            let mut shown_18 = String::new();
                                            shown_18 += &shown(world, &agg, ' ', "").await?;
                                            shown_18.push_str("/");
                                            shown_18 += &shown(world, &v, ' ', "").await?;
                                            Val::from(shown_18)
                                        });
                                    }
                                    all_15
                                }))
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?;
        }
        Ok(variants.get())
    })
}

/// `hermes_constants:_canonical_model_variants.<locals>.<lambda>`
fn canonical_model_variants_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(call(
            world,
            "re:sub",
            Args::new([text("(\\d)-(\\d)"), text("\\1.\\2"), s.clone()]),
        )
        .await?)
    })
}

/// `hermes_constants:_canonical_model_variants.<locals>.<lambda>`
fn canonical_model_variants_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(call(
            world,
            "re:sub",
            Args::new([text("(\\d)\\.(\\d)"), text("\\1-\\2"), s.clone()]),
        )
        .await?)
    })
}

/// `hermes_constants:_canonical_model_variants.<locals>._add`
fn canonical_model_variants_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        let seen = locals.shared("seen");
        let variants = locals.shared("variants");
        let mut each_1 = Each::of(world, &values).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let v = thing_2;
            if world.is_true(&v).await? && (!contains(world, &seen.get(), &v).await?) {
                world
                    .call(&seen.get(), "add", Args::new([v.clone()]))
                    .await?;
                world
                    .call(&variants.get(), "append", Args::new([v.clone()]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:_canonical_model_variants.<locals>._add_with_derivatives`
fn canonical_model_variants_add_with_derivatives(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let add = locals.shared("_add");
        let dash_to_dot = locals.shared("_dash_to_dot");
        let dot_to_dash = locals.shared("_dot_to_dash");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&s, "replace", Args::new([text("."), text("-")]))
                    .await?,
                world
                    .call(&s, "replace", Args::new([text("-"), text(".")]))
                    .await?,
            ]),
        )
        .await?;
        let dashed = part_1;
        let dotted = part_2;
        world
            .call(
                &add.get(),
                "__call__",
                Args::new([
                    s.clone(),
                    dashed.clone(),
                    dotted.clone(),
                    world
                        .call(&dash_to_dot.get(), "__call__", Args::new([s.clone()]))
                        .await?,
                    world
                        .call(&dot_to_dash.get(), "__call__", Args::new([s.clone()]))
                        .await?,
                    world
                        .call(&dash_to_dot.get(), "__call__", Args::new([dashed.clone()]))
                        .await?,
                    world
                        .call(&dot_to_dash.get(), "__call__", Args::new([dotted.clone()]))
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_constants:resolve_per_model_provider_routing`
fn resolve_per_model_provider_routing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let models = locals.take("models");
        if !world.is_true(&model).await?
            || !(world
                .is_instance(&models, &world.name("builtins:dict")?)
                .await?)
        {
            return Ok(NewDict::default().done());
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_constants:_canonical_model_variants",
                Args::new([model.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let variant = thing_2;
            let entry = world
                .call(&models, "get", Args::new([variant.clone()]))
                .await?;
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
            {
                return Ok(entry.clone());
            }
        }
        Ok(NewDict::default().done())
    })
}

/// `hermes_constants:apply_ipv4_preference`
fn apply_ipv4_preference(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        if !world.is_true(&force).await? {
            return Ok(Val::None);
        }
        let socket = Shared::of(world.look_up("socket").await?);
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&socket.get(), "getaddrinfo").await?,
                        text("_hermes_ipv4_patched"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let original_getaddrinfo = Shared::of(world.get(&socket.get(), "getaddrinfo").await?);
        let ipv4_getaddrinfo = world.closure(
            "hermes_constants:apply_ipv4_preference.<locals>._ipv4_getaddrinfo",
            &[],
            apply_ipv4_preference_ipv4_getaddrinfo,
            vec![
                Param {
                    name: "host",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "port",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "family",
                    kind: "",
                    default: Some(Val::Int(0)),
                },
                Param {
                    name: "type",
                    kind: "",
                    default: Some(Val::Int(0)),
                },
                Param {
                    name: "proto",
                    kind: "",
                    default: Some(Val::Int(0)),
                },
                Param {
                    name: "flags",
                    kind: "",
                    default: Some(Val::Int(0)),
                },
            ],
            &[
                ("_original_getaddrinfo", &original_getaddrinfo),
                ("socket", &socket),
            ],
        );
        world
            .set(&ipv4_getaddrinfo, "_hermes_ipv4_patched", Val::Bool(true))
            .await?;
        let socket_mod = socket.get();
        world
            .set(&socket_mod, "getaddrinfo", ipv4_getaddrinfo.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_constants:apply_ipv4_preference.<locals>._ipv4_getaddrinfo`
fn apply_ipv4_preference_ipv4_getaddrinfo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.take("host");
        let port = locals.take("port");
        let family = locals.take("family");
        let type_ = locals.take("type");
        let proto = locals.take("proto");
        let flags = locals.take("flags");
        let original_getaddrinfo = locals.shared("_original_getaddrinfo");
        let socket = locals.shared("socket");
        if equal(world, &family, &Val::Int(0)).await? {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &original_getaddrinfo.get(),
                            "__call__",
                            Args::new([
                                host.clone(),
                                port.clone(),
                                world.get(&socket.get(), "AF_INET").await?,
                                type_.clone(),
                                proto.clone(),
                                flags.clone(),
                            ]),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world.get(&socket.get(), "gaierror").await?,
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            world
                                .call(
                                    &original_getaddrinfo.get(),
                                    "__call__",
                                    Args::new([
                                        host.clone(),
                                        port.clone(),
                                        family.clone(),
                                        type_.clone(),
                                        proto.clone(),
                                        flags.clone(),
                                    ]),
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
        }
        world
            .call(
                &original_getaddrinfo.get(),
                "__call__",
                Args::new([
                    host.clone(),
                    port.clone(),
                    family.clone(),
                    type_.clone(),
                    proto.clone(),
                    flags.clone(),
                ]),
            )
            .await
    })
}

/// `hermes_constants:openrouter_variant_base`
fn openrouter_variant_base(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_id = locals.take("model_id");
        let [part_2, part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &{
                        let first_1 = model_id.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "rpartition",
                    Args::new([text(":")]),
                )
                .await?,
        )
        .await?;
        let base = part_2;
        let sep = part_3;
        let suffix = part_4;
        if !world.is_true(&sep).await? || !world.is_true(&base).await? {
            return Ok(Val::None);
        }
        if contains(
            world,
            &world
                .look_up("hermes_constants:OPENROUTER_VARIANT_SUFFIXES")
                .await?,
            &world.call(&suffix, "lower", Args::default()).await?,
        )
        .await?
        {
            return Ok(base.clone());
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:venv_bin_dir`
fn venv_bin_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let venv_dir = locals.take("venv_dir");
        let windows = locals.take("windows");
        let resolve = world.look_up("pm.environments:venv_bin_dir").await?;
        world
            .call(
                &resolve,
                "__call__",
                Args::new([venv_dir.clone()]).with("windows", windows.clone()),
            )
            .await
    })
}

/// `hermes_constants:project_venv_dir`
fn project_venv_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let root = call(
            world,
            "hermes_constants:Path",
            Args::new([project_root.clone()]),
        )
        .await?;
        let in_tree = {
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &Val::tuple([text("venv"), text(".venv")])).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let n = thing_4;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &root, &n).await?,
                                "is_dir",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_1 = Some(op(world, Op::Div, &root, &n).await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if !in_tree.is_none() {
            return Ok(in_tree.clone());
        }
        let running = call(
            world,
            "hermes_constants:Path",
            Args::new([world.look_up("sys:prefix").await?]),
        )
        .await?;
        if (equal(
            world,
            &world
                .get(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_constants:Path",
                                Args::new([world.look_up("hermes_constants:__file__").await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    "parent",
                )
                .await?,
            &world.call(&root, "resolve", Args::default()).await?,
        )
        .await?)
            && (!equal(
                world,
                &world.look_up("sys:prefix").await?,
                &world.look_up("sys:base_prefix").await?,
            )
            .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_constants:venv_python_path",
                                Args::new([running.clone()]),
                            )
                            .await?,
                            "is_file",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_constants:_venv_installs_checkout",
                        Args::new([running.clone(), root.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(running.clone());
        }
        Ok(Val::None)
    })
}

/// `hermes_constants:_venv_installs_checkout`
fn venv_installs_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let venv = locals.take("venv");
        let root = locals.take("root");
        let json = world.look_up("json").await?;
        let distributions = world.look_up("importlib.metadata:distributions").await?;
        let urlparse = world.look_up("urllib.parse:urlparse").await?;
        let url2pathname = world.look_up("urllib.request:url2pathname").await?;
        let site_packages = world.look_up("pm.environments:site_packages").await?;
        let mut raw = Val::None;
        let mut url = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &distributions,
                    "__call__",
                    Args::default().with("name", text("hermes-agent")).with(
                        "path",
                        list(vec![
                            call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(&site_packages, "__call__", Args::new([venv.clone()]))
                                    .await?]),
                            )
                            .await?,
                        ]),
                    ),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let dist = thing_2;
            let mut done_3 = block(async {
                raw = world
                    .call(&dist, "read_text", Args::new([text("direct_url.json")]))
                    .await?;
                url = world
                    .call(
                        &world
                            .call(
                                &json,
                                "loads",
                                Args::new([{
                                    let first_4 = raw.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("{}")
                                    }
                                }]),
                            )
                            .await?,
                        "get",
                        Args::new([text("url"), text("")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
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
            if world
                .is_true(
                    &world
                        .call(&url, "startswith", Args::new([text("file:")]))
                        .await?,
                )
                .await?
                && (equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_constants:Path",
                                Args::new([world
                                    .call(
                                        &url2pathname,
                                        "__call__",
                                        Args::new([world
                                            .get(
                                                &world
                                                    .call(
                                                        &urlparse,
                                                        "__call__",
                                                        Args::new([url.clone()]),
                                                    )
                                                    .await?,
                                                "path",
                                            )
                                            .await?]),
                                    )
                                    .await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    &world.call(&root, "resolve", Args::default()).await?,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_constants:venv_python_path`
fn venv_python_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let venv_dir = locals.take("venv_dir");
        let windows = locals.take("windows");
        let venv_python = world.look_up("pm.environments:venv_python").await?;
        world
            .call(
                &venv_python,
                "__call__",
                Args::new([venv_dir.clone()]).with("windows", windows.clone()),
            )
            .await
    })
}

/// `hermes_constants:is_first_party_module`
fn is_first_party_module(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let root = if world.is_true(&name).await? {
            item(
                world,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([name.clone()])).await?,
                        "split",
                        Args::new([text(".")]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?
        } else {
            text("")
        };
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([root.clone()])).await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        contains(
                            world,
                            &world
                                .look_up("hermes_constants:FIRST_PARTY_MODULE_ROOTS")
                                .await?,
                            &root,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(&root, "startswith", Args::new([text("hermes_")]))
                            .await?
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_constants:partial_update_hint`
fn partial_update_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if !(world
            .is_instance(&exc, &world.name("builtins:ImportError")?)
            .await?)
            || world
                .is_instance(&exc, &world.name("builtins:ModuleNotFoundError")?)
                .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_constants:is_first_party_module",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([exc.clone(), text("name"), Val::None]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        Ok(list(vec![
            text(""),
            text(
                "This looks like a partially-updated install: one module was refreshed and a related one was not.",
            ),
            text("Re-run the update to bring the whole tree to the same version:"),
            text("    hermes update"),
            text("If that also fails, reinstall: https://hermes-agent.nousresearch.com"),
        ]))
    })
}

/// `hermes_constants:emit_partial_update_hint`
fn emit_partial_update_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let file = locals.take("file");
        let lines = call(
            world,
            "hermes_constants:partial_update_hint",
            Args::new([exc.clone()]),
        )
        .await?;
        if !world.is_true(&lines).await? {
            return Ok(Val::Bool(false));
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push({
                    let mut shown_4 = String::new();
                    shown_4.push_str("Error: ");
                    shown_4 += &shown(world, &exc, ' ', "").await?;
                    Val::from(shown_4)
                });
                all_3.extend(world.items(&lines).await?);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(
                world,
                "builtins:print",
                Args::new([line.clone()]).with(
                    "file",
                    if file.is_none() {
                        world.look_up("sys:stderr").await?
                    } else {
                        file.clone()
                    },
                ),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_constants:_expand_hermes_home", expand_hermes_home),
    code!(
        "hermes_constants:_platform_default_hermes_home",
        platform_default_hermes_home
    ),
    code!("hermes_constants:_account_home", account_home),
    code!("hermes_constants:_hermes_root_of", hermes_root_of),
    code!("hermes_constants:_profile_layout_home", profile_layout_home),
    code!(
        "hermes_constants:hermes_root_for_environment",
        hermes_root_for_environment
    ),
    code!(
        "hermes_constants:_warn_profile_fallback_once",
        warn_profile_fallback_once
    ),
    code!(
        "hermes_constants:_is_hermes_profiles_root",
        is_hermes_profiles_root
    ),
    code!("hermes_constants:_given_then_resolved", given_then_resolved),
    code!("hermes_constants:_may_be_one_dir", may_be_one_dir),
    code!(
        "hermes_constants:archived_tombstone_name",
        archived_tombstone_name
    ),
    code!(
        "hermes_constants:mark_named_profile_deleted",
        mark_named_profile_deleted
    ),
    code!(
        "hermes_constants:clear_named_profile_deleted",
        clear_named_profile_deleted
    ),
    code!(
        "hermes_constants:restoring_profile_homes",
        restoring_profile_homes
    ),
    code!(
        "hermes_constants:_refuse_retired_profile_home",
        refuse_retired_profile_home
    ),
    code!("hermes_constants:_is_this_hermes_root", is_this_hermes_root),
    code!("hermes_constants:_repair_found_home", repair_found_home),
    code!("hermes_constants:_mkdir_below_home", mkdir_below_home),
    code!(
        "hermes_constants:_mkdir_through_pardir",
        mkdir_through_pardir
    ),
    code!("hermes_constants:_packaged_dir", packaged_dir),
    code!(
        "hermes_constants:iter_hermes_node_dirs",
        iter_hermes_node_dirs
    ),
    code!(
        "hermes_constants:_candidate_node_command_names",
        candidate_node_command_names
    ),
    code!("hermes_constants:_run_version_probe", run_version_probe),
    code!("hermes_constants:_version_probe_ok", version_probe_ok),
    code!("hermes_constants:_is_executable_file", is_executable_file),
    code!("hermes_constants:node_tool_runnable", node_tool_runnable),
    code!(
        "hermes_constants:hermes_managed_node_tree_present",
        hermes_managed_node_tree_present
    ),
    code!(
        "hermes_constants:find_node_executable",
        find_node_executable
    ),
    code!(
        "hermes_constants:with_hermes_node_path",
        with_hermes_node_path
    ),
    code!(
        "hermes_constants:_legacy_path_has_content",
        legacy_path_has_content
    ),
    code!("hermes_constants:secure_parent_dir", secure_parent_dir),
    code!("hermes_constants:_norm_home_path", norm_home_path),
    code!("hermes_constants:_profile_home_path", profile_home_path),
    code!("hermes_constants:_is_profile_home", is_profile_home),
    code!("hermes_constants:_env_get", env_get),
    code!(
        "hermes_constants:_iter_real_home_candidates",
        iter_real_home_candidates
    ),
    code!(
        "hermes_constants:_bound_terminal_home_mode",
        bound_terminal_home_mode
    ),
    code!("hermes_constants:socket_safe_tmpdir", socket_safe_tmpdir),
    code!(
        "hermes_constants:_resolve_hermes_uid_gid",
        resolve_hermes_uid_gid
    ),
    code!("hermes_constants:_chown_to_hermes_uid", chown_to_hermes_uid),
    code!("hermes_constants:prune_scratch_dir", prune_scratch_dir),
    code!(
        "hermes_constants:prune_scratch_dir_if_due",
        prune_scratch_dir_if_due
    ),
    code!(
        "hermes_constants:_prune_scratch_dir_once",
        prune_scratch_dir_once
    ),
    code!(
        "hermes_constants:scratch_dir_usage_bytes",
        scratch_dir_usage_bytes
    ),
    code!(
        "hermes_constants:export_scratch_tmp_env",
        export_scratch_tmp_env
    ),
    code!(
        "hermes_constants:_canonical_model_variants",
        canonical_model_variants
    ),
    code!(
        "hermes_constants:resolve_per_model_provider_routing",
        resolve_per_model_provider_routing
    ),
    code!(
        "hermes_constants:apply_ipv4_preference",
        apply_ipv4_preference
    ),
    code!(
        "hermes_constants:openrouter_variant_base",
        openrouter_variant_base
    ),
    code!("hermes_constants:venv_bin_dir", venv_bin_dir),
    code!("hermes_constants:project_venv_dir", project_venv_dir),
    code!(
        "hermes_constants:_venv_installs_checkout",
        venv_installs_checkout
    ),
    code!("hermes_constants:venv_python_path", venv_python_path),
    code!(
        "hermes_constants:is_first_party_module",
        is_first_party_module
    ),
    code!("hermes_constants:partial_update_hint", partial_update_hint),
    code!(
        "hermes_constants:emit_partial_update_hint",
        emit_partial_update_hint
    ),
];
