//! `plugins.platforms.photon.auth` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.photon.auth:_save_auth`
fn save_auth(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let path = call(
            world,
            "plugins.platforms.photon.auth:_auth_json_path",
            Args::default(),
        )
        .await?;
        call(
            world,
            "plugins.platforms.photon.auth:mkdir_under_hermes_home",
            Args::new([world.get(&path, "parent").await?]),
        )
        .await?;
        let tmp = world
            .call(
                &path,
                "with_name",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &world.get(&path, "name").await?, ' ', "").await?;
                    shown_1.push_str(".tmp.");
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
                            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let fd = call(
            world,
            "os:open",
            Args::new([
                call(world, "builtins:str", Args::new([tmp.clone()])).await?,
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
                op(
                    world,
                    Op::Or,
                    &world.look_up("stat:S_IRUSR").await?,
                    &world.look_up("stat:S_IWUSR").await?,
                )
                .await?,
            ]),
        )
        .await?;
        let mut fh = Val::None;
        let mut done_2 = block(async {
            fh = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:BaseException")?).await? {
                done_2 = block(async {
                    let scope_4 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_4).await?;
                    let done_5 = block(async {
                        call(world, "os:close", Args::new([fd.clone()])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_4, done_5).await?;
                    let scope_6 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_6).await?;
                    let done_7 = block(async {
                        world.call(&tmp, "unlink", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_6, done_7).await?;
                    return Err(error_3.clone());
                })
                .await;
            }
        }
        done_2?;
        let mut done_8 = block(async {
            let scope_9 = fh.clone();
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                call(
                    world,
                    "json:dump",
                    Args::new([data.clone(), fh.clone()])
                        .with("indent", Val::Int(2))
                        .with("sort_keys", Val::Bool(true)),
                )
                .await?;
                world.call(&fh, "flush", Args::default()).await?;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&fh, "fileno", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_9, done_10).await?;
            world
                .call(&tmp, "replace", Args::new([path.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_8 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:BaseException")?).await? {
                done_8 = block(async {
                    let scope_12 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_12).await?;
                    let done_13 = block(async {
                        world.call(&tmp, "unlink", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_12, done_13).await?;
                    return Err(error_11.clone());
                })
                .await;
            }
        }
        done_8?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:_store_pool_record`
fn store_pool_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let record = locals.take("record");
        let auth_store_lock = world.look_up("hermes_cli.auth:_auth_store_lock").await?;
        let scope_1 = world
            .call(&auth_store_lock, "__call__", Args::default())
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth = call(
                world,
                "plugins.platforms.photon.auth:_load_auth",
                Args::default(),
            )
            .await?;
            let new_3 = list(vec![record.clone()]);
            put_item(
                world,
                &world
                    .call(
                        &auth,
                        "setdefault",
                        Args::new([text("credential_pool"), NewDict::default().done()]),
                    )
                    .await?,
                &key,
                new_3,
            )
            .await?;
            call(
                world,
                "plugins.platforms.photon.auth:_save_auth",
                Args::new([auth.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:load_photon_token`
fn load_photon_token(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth = call(
            world,
            "plugins.platforms.photon.auth:_load_auth",
            Args::default(),
        )
        .await?;
        let entry = {
            let first_1 = call(
                world,
                "plugins.platforms.photon.auth:_pool_first",
                Args::new([auth.clone(), text("photon")]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let legacy = world
            .call(
                &world
                    .call(
                        &auth,
                        "get",
                        Args::new([text("providers"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("photon"), NewDict::default().done()]),
            )
            .await?;
        let token = {
            let first_3 = world
                .call(&entry, "get", Args::new([text("access_token")]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = world
                        .call(&entry, "get", Args::new([text("token")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        world
                            .call(&legacy, "get", Args::new([text("access_token")]))
                            .await?
                    }
                }
            }
        };
        Ok(if world.is_true(&token).await? {
            call(world, "builtins:str", Args::new([token.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `plugins.platforms.photon.auth:store_photon_token`
fn store_photon_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        call(
            world,
            "plugins.platforms.photon.auth:_store_pool_record",
            Args::new([text("photon"), {
                let new_1 = NewDict::default();
                new_1.put(text("access_token"), token.clone());
                new_1.put(
                    text("issued_at"),
                    call(
                        world,
                        "builtins:int",
                        Args::new([call(world, "time:time", Args::default()).await?]),
                    )
                    .await?,
                );
                new_1.done()
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:clear_photon_token`
fn clear_photon_token(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth = call(
            world,
            "plugins.platforms.photon.auth:_load_auth",
            Args::default(),
        )
        .await?;
        let pool = world
            .call(
                &auth,
                "get",
                Args::new([text("credential_pool"), NewDict::default().done()]),
            )
            .await?;
        let photon = world
            .call(&pool, "get", Args::new([text("photon"), list(vec![])]))
            .await?;
        if world
            .is_instance(&photon, &world.name("builtins:list")?)
            .await?
            && world.is_true(&photon).await?
        {
            put_item(world, &pool, &text("photon"), list(vec![])).await?;
            call(
                world,
                "plugins.platforms.photon.auth:_save_auth",
                Args::new([auth.clone()]),
            )
            .await?;
        }
        let providers = world
            .call(
                &auth,
                "get",
                Args::new([text("providers"), NewDict::default().done()]),
            )
            .await?;
        if contains(world, &providers, &text("photon")).await? {
            put_item(
                world,
                &providers,
                &text("photon"),
                NewDict::default().done(),
            )
            .await?;
            call(
                world,
                "plugins.platforms.photon.auth:_save_auth",
                Args::new([auth.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:check_photon_token_valid`
fn check_photon_token_valid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        if !world.is_true(&token).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            call(
                world,
                "plugins.platforms.photon.auth:validate_photon_token",
                Args::new([token.clone()]),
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
                &world
                    .look_up("plugins.platforms.photon.auth:PhotonDashboardAuthError")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `plugins.platforms.photon.auth:load_dashboard_project_id`
fn load_dashboard_project_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_id = call(
            world,
            "plugins.platforms.photon.auth:_get_scoped_secret",
            Args::new([text("PHOTON_DASHBOARD_PROJECT_ID")]),
        )
        .await?;
        if world.is_true(&env_id).await? {
            return Ok(env_id.clone());
        }
        let entry = {
            let first_1 = call(
                world,
                "plugins.platforms.photon.auth:_pool_first",
                Args::new([
                    call(
                        world,
                        "plugins.platforms.photon.auth:_load_auth",
                        Args::default(),
                    )
                    .await?,
                    text("photon_project"),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        Ok({
            let first_3 = world
                .call(&entry, "get", Args::new([text("spectrum_project_id")]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = world
                        .call(&entry, "get", Args::new([text("dashboard_project_id")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        world
                            .call(&entry, "get", Args::new([text("project_id")]))
                            .await?
                    }
                }
            }
        })
    })
}

/// `plugins.platforms.photon.auth:store_project_credentials`
fn store_project_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spectrum_project_id = locals.take("spectrum_project_id");
        let project_secret = locals.take("project_secret");
        let dashboard_project_id = locals.take("dashboard_project_id");
        let name = locals.take("name");
        let record = {
            let new_1 = NewDict::default();
            new_1.put(text("spectrum_project_id"), spectrum_project_id.clone());
            new_1.put(text("project_secret"), project_secret.clone());
            new_1.put(
                text("issued_at"),
                call(
                    world,
                    "builtins:int",
                    Args::new([call(world, "time:time", Args::default()).await?]),
                )
                .await?,
            );
            new_1.done()
        };
        world
            .call(
                &record,
                "update",
                Args::new([{
                    let new_2 = NewDict::default();
                    let mut each_3 = Each::of(
                        world,
                        &Val::tuple([
                            Val::tuple([
                                text("dashboard_project_id"),
                                dashboard_project_id.clone(),
                            ]),
                            Val::tuple([text("name"), name.clone()]),
                        ]),
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let k = part_5;
                        let v = part_6;
                        if !world.is_true(&v).await? {
                            continue;
                        }
                        new_2.put(k.clone(), v.clone());
                    }
                    new_2.done()
                }]),
            )
            .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_store_pool_record",
            Args::new([text("photon_project"), record.clone()]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_persist_runtime_env",
            Args::new([spectrum_project_id.clone(), project_secret.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:store_user_numbers`
fn store_user_numbers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let phone_number = locals.take("phone_number");
        let assigned_phone_number = locals.take("assigned_phone_number");
        let user_id = locals.take("user_id");
        let dashboard_project_id = locals.take("dashboard_project_id");
        if !world.is_true(&phone_number).await? && !world.is_true(&assigned_phone_number).await? {
            return Ok(Val::None);
        }
        let record = {
            let new_1 = NewDict::default();
            new_1.put(
                text("issued_at"),
                call(
                    world,
                    "builtins:int",
                    Args::new([call(world, "time:time", Args::default()).await?]),
                )
                .await?,
            );
            new_1.done()
        };
        world
            .call(
                &record,
                "update",
                Args::new([{
                    let new_2 = NewDict::default();
                    let mut each_3 = Each::of(
                        world,
                        &Val::tuple([
                            Val::tuple([text("phone_number"), phone_number.clone()]),
                            Val::tuple([
                                text("assigned_phone_number"),
                                assigned_phone_number.clone(),
                            ]),
                            Val::tuple([text("user_id"), user_id.clone()]),
                            Val::tuple([
                                text("dashboard_project_id"),
                                dashboard_project_id.clone(),
                            ]),
                        ]),
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let k = part_5;
                        let v = part_6;
                        if !world.is_true(&v).await? {
                            continue;
                        }
                        new_2.put(k.clone(), v.clone());
                    }
                    new_2.done()
                }]),
            )
            .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_store_pool_record",
            Args::new([text("photon_user"), record.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:_persist_runtime_env`
fn persist_runtime_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spectrum_project_id = locals.take("spectrum_project_id");
        let project_secret = locals.take("project_secret");
        let mut save_env_value = Val::None;
        let mut done_1 = block(async {
            save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.auth:logger")
                                .await?,
                            "warning",
                            Args::new([text(
                                "photon: hermes_cli.config unavailable — skipping .env write",
                            )]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([text("PHOTON_PROJECT_ID"), spectrum_project_id.clone()]),
                )
                .await?;
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([text("PHOTON_PROJECT_SECRET"), project_secret.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.auth:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("photon: could not write project creds to .env: %s"),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:_dashboard_host`
fn dashboard_host(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "os:getenv",
                        Args::new([text("PHOTON_DASHBOARD_HOST")]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .look_up("plugins.platforms.photon.auth:DEFAULT_DASHBOARD_HOST")
                            .await?
                    }
                },
                "rstrip",
                Args::new([text("/")]),
            )
            .await
    })
}

/// `plugins.platforms.photon.auth:_spectrum_host`
fn spectrum_host(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "os:getenv",
                        Args::new([text("PHOTON_SPECTRUM_HOST")]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .look_up("plugins.platforms.photon.auth:DEFAULT_SPECTRUM_HOST")
                            .await?
                    }
                },
                "rstrip",
                Args::new([text("/")]),
            )
            .await
    })
}

/// `plugins.platforms.photon.auth:_bearer`
fn bearer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("Authorization"), {
                let mut shown_2 = String::new();
                shown_2.push_str("Bearer ");
                shown_2 += &shown(world, &token, ' ', "").await?;
                Val::from(shown_2)
            });
            new_1.done()
        })
    })
}

/// `plugins.platforms.photon.auth:_basic`
fn basic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_id = locals.take("project_id");
        let project_secret = locals.take("project_secret");
        let token = world
            .call(
                &call(
                    world,
                    "plugins.platforms.photon.auth:b64encode",
                    Args::new([world
                        .call(
                            &{
                                let mut shown_1 = String::new();
                                shown_1 += &shown(world, &project_id, ' ', "").await?;
                                shown_1.push_str(":");
                                shown_1 += &shown(world, &project_secret, ' ', "").await?;
                                Val::from(shown_1)
                            },
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "decode",
                Args::new([text("ascii")]),
            )
            .await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("Authorization"), {
                let mut shown_3 = String::new();
                shown_3.push_str("Basic ");
                shown_3 += &shown(world, &token, ' ', "").await?;
                Val::from(shown_3)
            });
            new_2.done()
        })
    })
}

/// `plugins.platforms.photon.auth:_require_httpx`
fn require_httpx(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let what = locals.take("what");
        if world
            .look_up("plugins.platforms.photon.auth:httpx")
            .await?
            .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("httpx is required for Photon");
                        shown_1 += &shown(world, &what, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:_dashboard_get`
fn dashboard_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let token = locals.take("token");
        let what = locals.take("what");
        call(
            world,
            "plugins.platforms.photon.auth:_require_httpx",
            Args::new([what.clone()]),
        )
        .await?;
        world
            .call(
                &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                "get",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.photon.auth:_dashboard_host",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(world, &path, ' ', "").await?;
                    Val::from(shown_1)
                }])
                .with(
                    "headers",
                    call(
                        world,
                        "plugins.platforms.photon.auth:_bearer",
                        Args::new([token.clone()]),
                    )
                    .await?,
                )
                .with("timeout", Val::Float(30.0)),
            )
            .await
    })
}

/// `plugins.platforms.photon.auth:_dashboard_post`
fn dashboard_post(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let body = locals.take("body");
        let token = locals.take("token");
        let what = locals.take("what");
        call(
            world,
            "plugins.platforms.photon.auth:_require_httpx",
            Args::new([what.clone()]),
        )
        .await?;
        let resp = world
            .call(
                &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                "post",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.photon.auth:_dashboard_host",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(world, &path, ' ', "").await?;
                    Val::from(shown_1)
                }])
                .with("json", body.clone())
                .with(
                    "headers",
                    call(
                        world,
                        "plugins.platforms.photon.auth:_bearer",
                        Args::new([token.clone()]),
                    )
                    .await?,
                )
                .with("timeout", Val::Float(30.0)),
            )
            .await?;
        world
            .call(&resp, "raise_for_status", Args::default())
            .await?;
        Ok({
            let first_2 = world.call(&resp, "json", Args::default()).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        })
    })
}

/// `plugins.platforms.photon.auth:_response_error_detail`
fn response_error_detail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resp = locals.take("resp");
        let mut data = Val::None;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            data = world.call(&resp, "json", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            let mut each_3 = Each::of(
                world,
                &Val::tuple([text("error"), text("message"), text("detail")]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let key = thing_4;
                if world
                    .is_true(&world.call(&data, "get", Args::new([key.clone()])).await?)
                    .await?
                {
                    return call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &data, &key).await?]),
                    )
                    .await;
                }
            }
            return item(
                world,
                &call(
                    world,
                    "json:dumps",
                    Args::new([data.clone()]).with("sort_keys", Val::Bool(true)),
                )
                .await?,
                &slice(world, Val::None, Val::Int(500), Val::None).await?,
            )
            .await;
        }
        let text_ = {
            let first_5 = call(
                world,
                "builtins:getattr",
                Args::new([resp.clone(), text("text"), text("")]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                text("")
            }
        };
        Ok(if world.is_true(&text_).await? {
            item(
                world,
                &text_,
                &slice(world, Val::None, Val::Int(500), Val::None).await?,
            )
            .await?
        } else {
            text("no response body")
        })
    })
}

/// `plugins.platforms.photon.auth:_raise_for_status`
fn raise_for_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resp = locals.take("resp");
        let action = locals.take("action");
        let status = call(
            world,
            "builtins:getattr",
            Args::new([resp.clone(), text("status_code"), Val::Int(200)]),
        )
        .await?;
        if ordered(world, &status, &Val::Int(400), std::cmp::Ordering::is_ge).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Photon ");
                        shown_1 += &shown(world, &action, ' ', "").await?;
                        shown_1.push_str(" failed: HTTP ");
                        shown_1 += &shown(world, &status, ' ', "").await?;
                        shown_1.push_str(": ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "plugins.platforms.photon.auth:_response_error_detail",
                                Args::new([resp.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:_safe`
fn safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.call(&fn_, "__call__", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:request_device_code`
fn request_device_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client_id = locals.take("client_id");
        let scope = locals.take("scope");
        call(
            world,
            "plugins.platforms.photon.auth:_require_httpx",
            Args::new([text(" device login")]),
        )
        .await?;
        let body = {
            let new_1 = NewDict::default();
            new_1.put(text("client_id"), client_id.clone());
            new_1.done()
        };
        if world.is_true(&scope).await? {
            put_item(world, &body, &text("scope"), scope.clone()).await?;
        }
        let resp = world
            .call(
                &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                "post",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.photon.auth:_dashboard_host",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("/api/auth/device/code");
                    Val::from(shown_2)
                }])
                .with("json", body.clone())
                .with("timeout", Val::Float(30.0)),
            )
            .await?;
        world
            .call(&resp, "raise_for_status", Args::default())
            .await?;
        let data = world.call(&resp, "json", Args::default()).await?;
        call(
            world,
            "plugins.platforms.photon.auth:DeviceCode",
            Args::default()
                .with(
                    "device_code",
                    item(world, &data, &text("device_code")).await?,
                )
                .with("user_code", item(world, &data, &text("user_code")).await?)
                .with(
                    "verification_uri",
                    item(world, &data, &text("verification_uri")).await?,
                )
                .with(
                    "verification_uri_complete",
                    world
                        .call(&data, "get", Args::new([text("verification_uri_complete")]))
                        .await?,
                )
                .with(
                    "expires_in",
                    call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_3 = world
                                .call(&data, "get", Args::new([text("expires_in")]))
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                world
                                    .look_up("plugins.platforms.photon.auth:DEFAULT_POLL_TIMEOUT")
                                    .await?
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "interval",
                    call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_4 = world
                                .call(&data, "get", Args::new([text("interval")]))
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                world
                                    .look_up("plugins.platforms.photon.auth:DEFAULT_POLL_INTERVAL")
                                    .await?
                            }
                        }]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:poll_for_token`
fn poll_for_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        let client_id = locals.take("client_id");
        let timeout = locals.take("timeout");
        let interval = locals.take("interval");
        let on_pending = locals.shared("on_pending");
        call(
            world,
            "plugins.platforms.photon.auth:_require_httpx",
            Args::new([text(" device login")]),
        )
        .await?;
        let url = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "plugins.platforms.photon.auth:_dashboard_host",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/api/auth/device/token");
            Val::from(shown_1)
        };
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:time", Args::default()).await?,
            &{
                let first_3 = timeout.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    {
                        let first_2 = world.get(&code_, "expires_in").await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world
                                .look_up("plugins.platforms.photon.auth:DEFAULT_POLL_TIMEOUT")
                                .await?
                        }
                    }
                }
            },
        )
        .await?;
        let mut sleep = if !interval.is_none() {
            interval.clone()
        } else {
            {
                let first_4 = world.get(&code_, "interval").await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    world
                        .look_up("plugins.platforms.photon.auth:DEFAULT_POLL_INTERVAL")
                        .await?
                }
            }
        };
        let grant = {
            let new_5 = NewDict::default();
            new_5.put(
                text("grant_type"),
                text("urn:ietf:params:oauth:grant-type:device_code"),
            );
            new_5.put(text("device_code"), world.get(&code_, "device_code").await?);
            new_5.put(text("client_id"), client_id.clone());
            new_5.done()
        };
        let pending = world.closure(
            "plugins.platforms.photon.auth:poll_for_token.<locals>._pending",
            &[],
            poll_for_token_pending,
            vec![],
            &[("on_pending", &on_pending)],
        );
        let mut resp = Val::None;
        let mut e = Val::None;
        let mut body = Val::None;
        let mut candidates = Val::None;
        let mut err = Val::None;
        while ordered(
            world,
            &call(world, "time:time", Args::default()).await?,
            &deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            call(world, "time:sleep", Args::new([sleep.clone()])).await?;
            let mut done_6 = block(async {
                resp = world
                    .call(
                        &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                        "post",
                        Args::new([url.clone()])
                            .with("json", grant.clone())
                            .with("timeout", Val::Float(30.0)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &world
                        .get(
                            &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                            "RequestError",
                        )
                        .await?,
                )
                .await?
                {
                    e = Val::from(error_7.clone());
                    done_6 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.photon.auth:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("photon: device-token poll failed: %s"),
                                    e.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if equal(
                world,
                &world.get(&resp, "status_code").await?,
                &Val::Int(200),
            )
            .await?
            {
                body = NewDict::default().done();
                let scope_8 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    body = {
                        let first_10 = world.call(&resp, "json", Args::default()).await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            NewDict::default().done()
                        }
                    };
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_8, done_9).await?;
                body = if world
                    .is_instance(&body, &world.name("builtins:dict")?)
                    .await?
                {
                    body.clone()
                } else {
                    NewDict::default().done()
                };
                candidates = call(
                    world,
                    "plugins.platforms.photon.auth:_device_response_token_candidates",
                    Args::new([body.clone()]).with(
                        "headers",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([resp.clone(), text("headers"), NewDict::default().done()]),
                        )
                        .await?,
                    ),
                )
                .await?;
                if !world.is_true(&candidates).await? {
                    return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("Photon returned 200 but no token candidate in the device-token response (expected access_token, data.access_token, accessToken, or set-auth-token).")])).await?).await);
                }
                return world
                    .get(&item(world, &candidates, &Val::Int(0)).await?, "token")
                    .await;
            }
            if equal(
                world,
                &world.get(&resp, "status_code").await?,
                &Val::Int(429),
            )
            .await?
            {
                sleep = change(world, Op::Add, &sleep, &Val::Int(10)).await?;
                world.call(&pending, "__call__", Args::default()).await?;
                continue;
            }
            if equal(
                world,
                &world.get(&resp, "status_code").await?,
                &Val::Int(400),
            )
            .await?
            {
                body = NewDict::default().done();
                let scope_11 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.look_up("json:JSONDecodeError").await?]),
                )
                .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    body = {
                        let first_13 = world.call(&resp, "json", Args::default()).await?;
                        if world.is_true(&first_13).await? {
                            first_13
                        } else {
                            NewDict::default().done()
                        }
                    };
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_11, done_12).await?;
                err = {
                    let first_15 = world.call(&body, "get", Args::new([text("error")])).await?;
                    if world.is_true(&first_15).await? {
                        first_15
                    } else {
                        {
                            let first_14 = world
                                .call(&body, "get", Args::new([text("message")]))
                                .await?;
                            if world.is_true(&first_14).await? {
                                first_14
                            } else {
                                text("")
                            }
                        }
                    }
                };
                if contains(
                    world,
                    &Val::tuple([text("authorization_pending"), text("slow_down")]),
                    &err,
                )
                .await?
                {
                    if equal(world, &err, &text("slow_down")).await? {
                        sleep = change(world, Op::Add, &sleep, &Val::Int(5)).await?;
                    }
                    world.call(&pending, "__call__", Args::default()).await?;
                    continue;
                }
                if contains(
                    world,
                    &Val::tuple([text("expired_token"), text("access_denied")]),
                    &err,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_16 = String::new();
                                shown_16.push_str("Photon login failed: ");
                                shown_16 += &shown(world, &err, ' ', "").await?;
                                Val::from(shown_16)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([{
                            let mut shown_17 = String::new();
                            shown_17.push_str("Photon device token error: ");
                            shown_17 += &shown(
                                world,
                                &{
                                    let first_18 = err.clone();
                                    if world.is_true(&first_18).await? {
                                        first_18
                                    } else {
                                        world.get(&resp, "text").await?
                                    }
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_17)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.auth:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("photon: device-token unexpected status %s: %s"),
                        world.get(&resp, "status_code").await?,
                        item(
                            world,
                            &world.get(&resp, "text").await?,
                            &slice(world, Val::None, Val::Int(200), Val::None).await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:TimeoutError",
                Args::new([text("Photon device login timed out")]),
            )
            .await?,
        )
        .await);
    })
}

/// `plugins.platforms.photon.auth:poll_for_token.<locals>._pending`
fn poll_for_token_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let on_pending = locals.shared("on_pending");
        if world.is_true(&on_pending.get()).await? {
            call(
                world,
                "plugins.platforms.photon.auth:_safe",
                Args::new([on_pending.get()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:_device_response_token_candidates`
fn device_response_token_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let headers = locals.take("headers");
        let session = if world
            .is_instance(
                &world
                    .call(&body, "get", Args::new([text("session")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&body, "get", Args::new([text("session")]))
                .await?
        } else {
            NewDict::default().done()
        };
        let data = if world
            .is_instance(
                &world.call(&body, "get", Args::new([text("data")])).await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world.call(&body, "get", Args::new([text("data")])).await?
        } else {
            NewDict::default().done()
        };
        let raw = Val::tuple([
            Val::tuple([
                text("access_token"),
                world
                    .call(&body, "get", Args::new([text("access_token")]))
                    .await?,
            ]),
            Val::tuple([
                text("accessToken"),
                world
                    .call(&body, "get", Args::new([text("accessToken")]))
                    .await?,
            ]),
            Val::tuple([
                text("session.access_token"),
                world
                    .call(&session, "get", Args::new([text("access_token")]))
                    .await?,
            ]),
            Val::tuple([
                text("data.access_token"),
                world
                    .call(&data, "get", Args::new([text("access_token")]))
                    .await?,
            ]),
            Val::tuple([
                text("data.accessToken"),
                world
                    .call(&data, "get", Args::new([text("accessToken")]))
                    .await?,
            ]),
            Val::tuple([
                text("set-auth-token"),
                call(
                    world,
                    "plugins.platforms.photon.auth:_header_value",
                    Args::new([headers.clone(), text("set-auth-token")]),
                )
                .await?,
            ]),
        ]);
        let candidates = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &raw).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let source = part_3;
            let value = part_4;
            let token = call(
                world,
                "plugins.platforms.photon.auth:_clean_bearer_token",
                Args::new([value.clone()]),
            )
            .await?;
            if world.is_true(&token).await? && (!contains(world, &seen, &token).await?) {
                world.call(&seen, "add", Args::new([token.clone()])).await?;
                world
                    .call(
                        &candidates,
                        "append",
                        Args::new([call(
                            world,
                            "plugins.platforms.photon.auth:_DeviceTokenCandidate",
                            Args::default()
                                .with("source", source.clone())
                                .with("token", token.clone()),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        Ok(candidates.clone())
    })
}

/// `plugins.platforms.photon.auth:_clean_bearer_token`
fn clean_bearer_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let token = world.call(&value, "strip", Args::default()).await?;
        Ok({
            let first_1 = if world
                .is_true(
                    &world
                        .call(
                            &world.call(&token, "lower", Args::default()).await?,
                            "startswith",
                            Args::new([text("bearer ")]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &item(
                            world,
                            &token,
                            &slice(world, Val::Int(7), Val::None, Val::None).await?,
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                token.clone()
            };
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `plugins.platforms.photon.auth:_header_value`
fn header_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let headers = locals.take("headers");
        let name = locals.take("name");
        if !world.is_true(&headers).await? {
            return Ok(Val::None);
        }
        let mut value = Val::None;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:AttributeError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            value = world
                .call(&headers, "get", Args::new([name.clone()]))
                .await?;
            if world.is_true(&value).await? {
                return Ok(Flow::Return(
                    call(world, "builtins:str", Args::new([value.clone()])).await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let scope_3 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:TypeError")?,
                world.name("builtins:ValueError")?,
            ]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &call(world, "builtins:dict", Args::new([headers.clone()])).await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let key = part_7;
                value = part_8;
                if (equal(
                    world,
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([key.clone()])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &world.call(&name, "lower", Args::default()).await?,
                )
                .await?)
                    && world.is_true(&value).await?
                {
                    return Ok(Flow::Return(
                        call(world, "builtins:str", Args::new([value.clone()])).await?,
                    ));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:validate_photon_token`
fn validate_photon_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.shared("token");
        let get = world.closure(
            "plugins.platforms.photon.auth:validate_photon_token.<locals>._get",
            &[],
            validate_photon_token_get,
            vec![
                Param {
                    name: "path",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "rejected",
                    kind: "",
                    default: None,
                },
            ],
            &[("token", &token)],
        );
        let data = world.call(&world.call(&get, "__call__", Args::new([text("/api/auth/get-session"), text("Photon issued a device token, but the dashboard session lookup rejected it.")])).await?, "json", Args::default()).await?;
        let user = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&data, "get", Args::new([text("user")])).await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&user, &world.name("builtins:dict")?)
            .await?)
            || !world.is_true(&user).await?
        {
            return Err(raised(world, &call(world, "plugins.platforms.photon.auth:PhotonDashboardAuthError", Args::new([text("Photon issued a device token, but the dashboard session lookup did not recognize it.")])).await?).await);
        }
        world.call(&get, "__call__", Args::new([text("/api/projects/"), text("Photon device token was accepted for the session lookup but rejected by the project API.")])).await?;
        Ok(user.clone())
    })
}

/// `plugins.platforms.photon.auth:validate_photon_token.<locals>._get`
fn validate_photon_token_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let rejected = locals.take("rejected");
        let token = locals.shared("token");
        let resp = call(
            world,
            "plugins.platforms.photon.auth:_dashboard_get",
            Args::new([path.clone(), token.get()]),
        )
        .await?;
        if contains(
            world,
            &Val::tuple([Val::Int(401), Val::Int(403)]),
            &world.get(&resp, "status_code").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "plugins.platforms.photon.auth:PhotonDashboardAuthError",
                    Args::new([rejected.clone()]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(&resp, "raise_for_status", Args::default())
            .await?;
        Ok(resp.clone())
    })
}

/// `plugins.platforms.photon.auth:_validated_dashboard_token`
fn validated_dashboard_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidates = locals.take("candidates");
        if !world.is_true(&candidates).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text(
                        "Photon returned 200 but no token candidate in the device-token response.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let mut dashboard_error = Val::None;
        let mut last_error = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(world, &candidates).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let candidate = thing_2;
            let mut done_3 = block(async {
                call(
                    world,
                    "plugins.platforms.photon.auth:validate_photon_token",
                    Args::new([world.get(&candidate, "token").await?]),
                )
                .await?;
                return Ok(Flow::Return(world.get(&candidate, "token").await?));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        last_error = exc.clone();
                        if world
                            .is_instance(
                                &exc,
                                &world
                                    .look_up(
                                        "plugins.platforms.photon.auth:PhotonDashboardAuthError",
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            dashboard_error = exc.clone();
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        if !dashboard_error.is_none() {
            let sources = {
                let first_5 = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(world, &candidates).await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let c = thing_8;
                                all_6.push(world.get(&c, "source").await?);
                            }
                            all_6
                        })]),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("none")
                }
            };
            return Err(raised_from(
                world,
                &call(
                    world,
                    "plugins.platforms.photon.auth:PhotonDashboardAuthError",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9 += &shown(world, &dashboard_error, ' ', "").await?;
                        shown_9.push_str(
                            " Device login returned no project-valid dashboard token (tried: ",
                        );
                        shown_9 += &shown(world, &sources, ' ', "").await?;
                        shown_9.push_str(").");
                        Val::from(shown_9)
                    }]),
                )
                .await?,
                &dashboard_error,
            )
            .await);
        }
        if !last_error.is_none() {
            return Err(raised(world, &last_error).await);
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:RuntimeError",
                Args::new([text("Photon did not return a usable dashboard token")]),
            )
            .await?,
        )
        .await);
    })
}

/// `plugins.platforms.photon.auth:login_device_flow`
fn login_device_flow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client_id = locals.take("client_id");
        let open_browser = locals.take("open_browser");
        let on_user_code = locals.shared("on_user_code");
        let code_ = Shared::of(
            call(
                world,
                "plugins.platforms.photon.auth:request_device_code",
                Args::default().with("client_id", client_id.clone()),
            )
            .await?,
        );
        if world.is_true(&on_user_code.get()).await? {
            call(
                world,
                "plugins.platforms.photon.auth:_safe",
                Args::new([world.closure(
                    "plugins.platforms.photon.auth:login_device_flow.<locals>.<lambda>",
                    &[],
                    login_device_flow_lambda,
                    vec![],
                    &[("code", &code_), ("on_user_code", &on_user_code)],
                )]),
            )
            .await?;
        }
        if world.is_true(&open_browser).await? {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let webbrowser = world.look_up("webbrowser").await?;
                world
                    .call(
                        &webbrowser,
                        "open",
                        Args::new([{
                            let first_3 =
                                world.get(&code_.get(), "verification_uri_complete").await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                world.get(&code_.get(), "verification_uri").await?
                            }
                        }])
                        .with("new", Val::Int(2)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_1, done_2).await?;
        }
        let first_token = call(
            world,
            "plugins.platforms.photon.auth:poll_for_token",
            Args::new([code_.get()]).with("client_id", client_id.clone()),
        )
        .await?;
        let token = call(
            world,
            "plugins.platforms.photon.auth:_validated_dashboard_token",
            Args::new([list(vec![
                call(
                    world,
                    "plugins.platforms.photon.auth:_DeviceTokenCandidate",
                    Args::default()
                        .with("source", text("poll"))
                        .with("token", first_token.clone()),
                )
                .await?,
            ])]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.photon.auth:store_photon_token",
            Args::new([token.clone()]),
        )
        .await?;
        Ok(token.clone())
    })
}

/// `plugins.platforms.photon.auth:login_device_flow.<locals>.<lambda>`
fn login_device_flow_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.shared("code");
        let on_user_code = locals.shared("on_user_code");
        Ok(world
            .call(&on_user_code.get(), "__call__", Args::new([code_.get()]))
            .await?)
    })
}

/// `plugins.platforms.photon.auth:_unwrap_list`
fn unwrap_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if world
            .is_instance(&data, &world.name("builtins:list")?)
            .await?
        {
            return Ok(data.clone());
        }
        if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            let mut nested = Val::None;
            let mut each_1 = Each::of(
                world,
                &Val::tuple([
                    text("data"),
                    text("projects"),
                    text("users"),
                    text("lines"),
                    text("items"),
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                let inner = world.call(&data, "get", Args::new([key.clone()])).await?;
                if world
                    .is_instance(&inner, &world.name("builtins:list")?)
                    .await?
                {
                    return Ok(inner.clone());
                }
                if world
                    .is_instance(&inner, &world.name("builtins:dict")?)
                    .await?
                {
                    nested = {
                        let mut found_3 = None;
                        let mut each_5 = Each::of(
                            world,
                            &Val::tuple([
                                text("projects"),
                                text("users"),
                                text("lines"),
                                text("items"),
                            ]),
                        )
                        .await?;
                        'search_4: while let Some(thing_6) = each_5.next(world).await? {
                            let k = thing_6;
                            if !(world
                                .is_instance(
                                    &world.call(&inner, "get", Args::new([k.clone()])).await?,
                                    &world.name("builtins:list")?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            found_3 = Some(item(world, &inner, &k).await?);
                            break 'search_4;
                        }
                        match found_3 {
                            Some(found_3) => found_3,
                            None => Val::None,
                        }
                    };
                    if !nested.is_none() {
                        return Ok(nested.clone());
                    }
                }
            }
        }
        Ok(list(vec![]))
    })
}

/// `plugins.platforms.photon.auth:_dashboard_list`
fn dashboard_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let token = locals.take("token");
        let resp = call(
            world,
            "plugins.platforms.photon.auth:_dashboard_get",
            Args::new([path.clone(), token.clone()]).with("what", text("")),
        )
        .await?;
        world
            .call(&resp, "raise_for_status", Args::default())
            .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_unwrap_list",
            Args::new([world.call(&resp, "json", Args::default()).await?]),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:_raise_on_error_key`
fn raise_on_error_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let action = locals.take("action");
        if world
            .is_true(&world.call(&data, "get", Args::new([text("error")])).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Photon ");
                        shown_1 += &shown(world, &action, ' ', "").await?;
                        shown_1.push_str(" failed: ");
                        shown_1 +=
                            &shown(world, &item(world, &data, &text("error")).await?, ' ', "")
                                .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:list_projects`
fn list_projects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        call(
            world,
            "plugins.platforms.photon.auth:_dashboard_list",
            Args::new([text("/api/projects"), token.clone()]),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:find_project_by_name`
fn find_project_by_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let name = locals.take("name");
        let target = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = name.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "plugins.platforms.photon.auth:list_projects",
                Args::new([token.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let proj = thing_3;
            if equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_4 =
                                        world.call(&proj, "get", Args::new([text("name")])).await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &target,
            )
            .await?
            {
                return Ok(proj.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:create_project`
fn create_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let name = locals.take("name");
        let location = locals.take("location");
        let body = {
            let new_1 = NewDict::default();
            new_1.put(text("name"), name.clone());
            new_1.put(text("location"), location.clone());
            new_1.put(text("template"), Val::Bool(false));
            new_1.put(text("observability"), Val::Bool(false));
            new_1.done()
        };
        let data = call(
            world,
            "plugins.platforms.photon.auth:_dashboard_post",
            Args::new([text("/api/projects"), body.clone(), token.clone()])
                .with("what", text(" project creation")),
        )
        .await?;
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text(
                        "Photon create-project returned an unexpected response",
                    )]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "plugins.platforms.photon.auth:_raise_on_error_key",
            Args::new([data.clone(), text("create-project")]),
        )
        .await?;
        if matches!(
            world
                .call(&data, "get", Args::new([text("succeed")]))
                .await?,
            Val::Bool(false)
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Photon create-project failed: ");
                        shown_2 += &shown(
                            world,
                            &{
                                let first_3 = world
                                    .call(&data, "get", Args::new([text("message")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    data.clone()
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let project = if world
            .is_instance(
                &world.call(&data, "get", Args::new([text("data")])).await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            item(world, &data, &text("data")).await?
        } else {
            data.clone()
        };
        if !(world
            .is_true(&world.call(&project, "get", Args::new([text("id")])).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Photon create-project did not return a project id")]),
                )
                .await?,
            )
            .await);
        }
        Ok(project.clone())
    })
}

/// `plugins.platforms.photon.auth:regenerate_project_secret`
fn regenerate_project_secret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let project_id = locals.take("project_id");
        let data = call(
            world,
            "plugins.platforms.photon.auth:_dashboard_post",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("/api/projects/");
                    shown_1 += &shown(world, &project_id, ' ', "").await?;
                    shown_1.push_str("/regenerate-secret");
                    Val::from(shown_1)
                },
                NewDict::default().done(),
                token.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_raise_on_error_key",
            Args::new([data.clone(), text("regenerate-secret")]),
        )
        .await?;
        let secret = world
            .call(&data, "get", Args::new([text("projectSecret")]))
            .await?;
        if !world.is_true(&secret).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Photon regenerate-secret returned no projectSecret")]),
                )
                .await?,
            )
            .await);
        }
        call(world, "builtins:str", Args::new([secret.clone()])).await
    })
}

/// `plugins.platforms.photon.auth:_normalize_phone`
fn normalize_phone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let phone = locals.take("phone");
        call(
            world,
            "re:sub",
            Args::new([text("[^\\d+]"), text(""), {
                let first_1 = phone.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:list_users`
fn list_users(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_id = locals.take("project_id");
        let project_secret = locals.take("project_secret");
        let timeout = locals.take("timeout");
        call(
            world,
            "plugins.platforms.photon.auth:_require_httpx",
            Args::default(),
        )
        .await?;
        let url = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "plugins.platforms.photon.auth:_spectrum_host",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/projects/");
            shown_1 += &shown(world, &project_id, ' ', "").await?;
            shown_1.push_str("/users/");
            Val::from(shown_1)
        };
        let resp = world
            .call(
                &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                "get",
                Args::new([url.clone()])
                    .with(
                        "headers",
                        call(
                            world,
                            "plugins.platforms.photon.auth:_basic",
                            Args::new([project_id.clone(), project_secret.clone()]),
                        )
                        .await?,
                    )
                    .with("timeout", timeout.clone()),
            )
            .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_raise_for_status",
            Args::new([resp.clone(), text("list-users")]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_unwrap_list",
            Args::new([world.call(&resp, "json", Args::default()).await?]),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:find_user_by_phone`
fn find_user_by_phone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_id = locals.take("project_id");
        let project_secret = locals.take("project_secret");
        let phone_number = locals.take("phone_number");
        let timeout = locals.take("timeout");
        call(
            world,
            "plugins.platforms.photon.auth:find_routable_user",
            Args::new([
                call(
                    world,
                    "plugins.platforms.photon.auth:list_users",
                    Args::new([project_id.clone(), project_secret.clone()])
                        .with("timeout", timeout.clone()),
                )
                .await?,
                phone_number.clone(),
            ]),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:create_user`
fn create_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_id = locals.take("project_id");
        let project_secret = locals.take("project_secret");
        let phone_number = locals.take("phone_number");
        let first_name = locals.take("first_name");
        let last_name = locals.take("last_name");
        let email = locals.take("email");
        let send_invite = locals.take("send_invite");
        call(
            world,
            "plugins.platforms.photon.auth:_require_httpx",
            Args::new([text(" user creation")]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("plugins.platforms.photon.auth:E164_RE")
                            .await?,
                        "match",
                        Args::new([phone_number.clone()]),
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
                        shown_1.push_str("phone_number must be E.164 (e.g. +15551234567); got ");
                        shown_1 += &shown(world, &phone_number, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let url = {
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "plugins.platforms.photon.auth:_spectrum_host",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("/projects/");
            shown_2 += &shown(world, &project_id, ' ', "").await?;
            shown_2.push_str("/users/");
            Val::from(shown_2)
        };
        let body = {
            let new_3 = NewDict::default();
            new_3.put(text("type"), text("shared"));
            new_3.put(text("phoneNumber"), phone_number.clone());
            new_3.done()
        };
        if world.is_true(&send_invite).await? {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.auth:logger")
                        .await?,
                    "debug",
                    Args::new([text(
                        "photon: send_invite is ignored by Spectrum shared-user creation",
                    )]),
                )
                .await?;
        }
        world
            .call(
                &body,
                "update",
                Args::new([{
                    let new_4 = NewDict::default();
                    let mut each_5 = Each::of(
                        world,
                        &Val::tuple([
                            Val::tuple([text("firstName"), first_name.clone()]),
                            Val::tuple([text("lastName"), last_name.clone()]),
                            Val::tuple([text("email"), email.clone()]),
                        ]),
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let k = part_7;
                        let v = part_8;
                        if !world.is_true(&v).await? {
                            continue;
                        }
                        new_4.put(k.clone(), v.clone());
                    }
                    new_4.done()
                }]),
            )
            .await?;
        let resp = world
            .call(
                &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                "post",
                Args::new([url.clone()])
                    .with("json", body.clone())
                    .with(
                        "headers",
                        call(
                            world,
                            "plugins.platforms.photon.auth:_basic",
                            Args::new([project_id.clone(), project_secret.clone()]),
                        )
                        .await?,
                    )
                    .with("timeout", Val::Float(30.0)),
            )
            .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_raise_for_status",
            Args::new([resp.clone(), text("create-user")]),
        )
        .await?;
        let data = {
            let first_9 = world.call(&resp, "json", Args::default()).await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                NewDict::default().done()
            }
        };
        call(
            world,
            "plugins.platforms.photon.auth:_raise_on_error_key",
            Args::new([data.clone(), text("create-user")]),
        )
        .await?;
        let user = {
            let first_11 = world.call(&data, "get", Args::new([text("user")])).await?;
            if world.is_true(&first_11).await? {
                first_11
            } else {
                {
                    let first_10 = world.call(&data, "get", Args::new([text("data")])).await?;
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        data.clone()
                    }
                }
            }
        };
        if !(world
            .is_instance(&user, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Photon create-user returned an unexpected response")]),
                )
                .await?,
            )
            .await);
        }
        Ok(user.clone())
    })
}

/// `plugins.platforms.photon.auth:register_user_if_absent`
fn register_user_if_absent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_id = locals.take("project_id");
        let project_secret = locals.take("project_secret");
        let phone_number = locals.take("phone_number");
        let first_name = locals.take("first_name");
        let last_name = locals.take("last_name");
        let email = locals.take("email");
        let existing = call(
            world,
            "plugins.platforms.photon.auth:find_user_by_phone",
            Args::new([
                project_id.clone(),
                project_secret.clone(),
                phone_number.clone(),
            ]),
        )
        .await?;
        if !existing.is_none() {
            return Ok(Val::tuple([existing.clone(), Val::Bool(false)]));
        }
        Ok(Val::tuple([
            call(
                world,
                "plugins.platforms.photon.auth:create_user",
                Args::new([project_id.clone(), project_secret.clone()])
                    .with("phone_number", phone_number.clone())
                    .with("first_name", first_name.clone())
                    .with("last_name", last_name.clone())
                    .with("email", email.clone()),
            )
            .await?,
            Val::Bool(true),
        ]))
    })
}

/// `plugins.platforms.photon.auth:user_assigned_line`
fn user_assigned_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user = locals.take("user");
        let val = if world.is_true(&user).await? {
            world
                .call(&user, "get", Args::new([text("assignedPhoneNumber")]))
                .await?
        } else {
            Val::None
        };
        Ok(if world.is_true(&val).await? {
            call(world, "builtins:str", Args::new([val.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `plugins.platforms.photon.auth:user_opted_in`
fn user_opted_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user = locals.take("user");
        let meta = if world.is_true(&user).await? {
            world.call(&user, "get", Args::new([text("meta")])).await?
        } else {
            Val::None
        };
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = Val::Bool(
                    world
                        .is_instance(&meta, &world.name("builtins:dict")?)
                        .await?,
                );
                if world.is_true(&first_1).await? {
                    world
                        .call(&meta, "get", Args::new([text("opt_in")]))
                        .await?
                } else {
                    first_1
                }
            }]),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:find_routable_user`
fn find_routable_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let users = locals.take("users");
        let phone_number = locals.take("phone_number");
        let target = call(
            world,
            "plugins.platforms.photon.auth:_normalize_phone",
            Args::new([phone_number.clone()]),
        )
        .await?;
        let matches = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &users).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let u = thing_3;
                if !(equal(
                    world,
                    &call(
                        world,
                        "plugins.platforms.photon.auth:_normalize_phone",
                        Args::new([{
                            let first_4 = world
                                .call(&u, "get", Args::new([text("phoneNumber")]))
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    &target,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(u.clone());
            }
            all_1
        });
        Ok({
            let mut found_5 = None;
            let mut each_7 = Each::of(world, &matches).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let u = thing_8;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "plugins.platforms.photon.auth:user_opted_in",
                            Args::new([u.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_5 = Some(u.clone());
                break 'search_6;
            }
            match found_5 {
                Some(found_5) => found_5,
                None => {
                    if world.is_true(&matches).await? {
                        item(world, &matches, &Val::Int(0)).await?
                    } else {
                        Val::None
                    }
                }
            }
        })
    })
}

/// `plugins.platforms.photon.auth:wait_for_opted_in_user`
fn wait_for_opted_in_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_id = locals.take("project_id");
        let project_secret = locals.take("project_secret");
        let phone_number = locals.take("phone_number");
        let timeout_s = locals.take("timeout_s");
        let interval_s = locals.take("interval_s");
        let on_waiting = locals.take("on_waiting");
        let sleep_fn = locals.take("sleep_fn");
        let clock = locals.take("clock");
        let deadline = op(
            world,
            Op::Add,
            &world.call(&clock, "__call__", Args::default()).await?,
            &timeout_s,
        )
        .await?;
        let max_attempts = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:int",
                    Args::new([op(world, Op::Div, &timeout_s, &interval_s).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut user = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(1),
                    op(world, Op::Add, &max_attempts, &Val::Int(1)).await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attempt = thing_2;
            let mut done_3 = block(async {
                user = call(
                    world,
                    "plugins.platforms.photon.auth:find_user_by_phone",
                    Args::new([
                        project_id.clone(),
                        project_secret.clone(),
                        phone_number.clone(),
                    ]),
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "plugins.platforms.photon.auth:user_opted_in",
                            Args::new([user.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(user.clone()));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world
                            .get(
                                &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                                "HTTPError",
                            )
                            .await?,
                        world.name("builtins:RuntimeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.photon.auth:logger")
                                    .await?,
                                "debug",
                                Args::new([
                                    text("photon: opt-in poll failed (attempt %d): %s"),
                                    attempt.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            if !on_waiting.is_none() {
                world
                    .call(&on_waiting, "__call__", Args::new([attempt.clone()]))
                    .await?;
            }
            if (equal(world, &attempt, &max_attempts).await?)
                || (ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &world.call(&clock, "__call__", Args::default()).await?,
                        &interval_s,
                    )
                    .await?,
                    &deadline,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                break;
            }
            world
                .call(&sleep_fn, "__call__", Args::new([interval_s.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:load_user_numbers`
fn load_user_numbers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut entry = call(
            world,
            "plugins.platforms.photon.auth:_pool_first",
            Args::new([
                call(
                    world,
                    "plugins.platforms.photon.auth:_load_auth",
                    Args::default(),
                )
                .await?,
                text("photon_user"),
            ]),
        )
        .await?;
        entry = if world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?
        {
            entry.clone()
        } else {
            NewDict::default().done()
        };
        let phone = {
            let first_1 = world
                .call(&entry, "get", Args::new([text("phone_number")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&entry, "get", Args::new([text("phoneNumber")]))
                    .await?
            }
        };
        let assigned = {
            let first_2 = world
                .call(&entry, "get", Args::new([text("assigned_phone_number")]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(&entry, "get", Args::new([text("assignedPhoneNumber")]))
                    .await?
            }
        };
        Ok(Val::tuple([
            if world.is_true(&phone).await? {
                call(world, "builtins:str", Args::new([phone.clone()])).await?
            } else {
                call(
                    world,
                    "plugins.platforms.photon.auth:_configured_operator_phone",
                    Args::default(),
                )
                .await?
            },
            if world.is_true(&assigned).await? {
                call(world, "builtins:str", Args::new([assigned.clone()])).await?
            } else {
                Val::None
            },
        ]))
    })
}

/// `plugins.platforms.photon.auth:refresh_user_numbers`
fn refresh_user_numbers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_id = locals.take("project_id");
        let project_secret = locals.take("project_secret");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.photon.auth:load_user_numbers",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let mut phone = part_1;
        let mut assigned = part_2;
        let mut user = Val::None;
        if world.is_true(&phone).await? {
            user = call(
                world,
                "plugins.platforms.photon.auth:find_user_by_phone",
                Args::new([project_id.clone(), project_secret.clone(), phone.clone()]),
            )
            .await?;
        } else {
            let users = call(
                world,
                "plugins.platforms.photon.auth:list_users",
                Args::new([project_id.clone(), project_secret.clone()]),
            )
            .await?;
            user = if equal(
                world,
                &call(world, "builtins:len", Args::new([users.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &users, &Val::Int(0)).await?
            } else {
                Val::None
            };
        }
        let mut user_id = Val::None;
        if world.is_true(&user).await? {
            user_id = world.call(&user, "get", Args::new([text("id")])).await?;
            let dashboard_phone = call(
                world,
                "plugins.platforms.photon.auth:_normalize_phone",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = world
                            .call(&user, "get", Args::new([text("phoneNumber")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.auth:E164_RE")
                                .await?,
                            "match",
                            Args::new([dashboard_phone.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                phone = dashboard_phone.clone();
            }
            assigned = call(
                world,
                "plugins.platforms.photon.auth:user_assigned_line",
                Args::new([user.clone()]),
            )
            .await?;
        }
        let dashboard_id = call(
            world,
            "plugins.platforms.photon.auth:load_dashboard_project_id",
            Args::default(),
        )
        .await?;
        let dashboard_token = if !world.is_true(&assigned).await? {
            call(
                world,
                "plugins.platforms.photon.auth:load_photon_token",
                Args::default(),
            )
            .await?
        } else {
            Val::None
        };
        if world.is_true(&dashboard_token).await? && world.is_true(&dashboard_id).await? {
            let mut done_4 = block(async {
                let line = call(
                    world,
                    "plugins.platforms.photon.auth:get_imessage_line",
                    Args::new([dashboard_token.clone(), dashboard_id.clone()])
                        .with("create_if_missing", Val::Bool(false)),
                )
                .await?;
                if world.is_true(&line).await?
                    && world
                        .is_true(
                            &world
                                .call(&line, "get", Args::new([text("phoneNumber")]))
                                .await?,
                        )
                        .await?
                {
                    assigned = call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &line, &text("phoneNumber")).await?]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    let e = Val::from(error_5.clone());
                    done_4 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.photon.auth:logger")
                                    .await?,
                                "debug",
                                Args::new([
                                    text("photon: could not refresh iMessage line for status: %s"),
                                    e.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_4?;
        }
        call(
            world,
            "plugins.platforms.photon.auth:store_user_numbers",
            Args::default()
                .with("phone_number", phone.clone())
                .with("assigned_phone_number", assigned.clone())
                .with(
                    "user_id",
                    if world.is_true(&user_id).await? {
                        call(world, "builtins:str", Args::new([user_id.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .with("dashboard_project_id", dashboard_id.clone()),
        )
        .await?;
        Ok(Val::tuple([phone.clone(), assigned.clone()]))
    })
}

/// `plugins.platforms.photon.auth:_configured_operator_phone`
fn configured_operator_phone(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = call(
            world,
            "plugins.platforms.photon.auth:_normalize_phone",
            Args::new([{
                let first_1 = call(
                    world,
                    "plugins.platforms.photon.auth:_get_config_env_value",
                    Args::new([text("PHOTON_HOME_CHANNEL")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if world.is_true(&home).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.auth:E164_RE")
                                .await?,
                            "match",
                            Args::new([home.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(home.clone());
        }
        let allowed = {
            let first_2 = call(
                world,
                "plugins.platforms.photon.auth:_get_config_env_value",
                Args::new([text("PHOTON_ALLOWED_USERS")]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("")
            }
        };
        let candidates = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:map",
                    Args::new([
                        world
                            .look_up("plugins.platforms.photon.auth:_normalize_phone")
                            .await?,
                        call(
                            world,
                            "re:split",
                            Args::new([text("[,\\s]+"), allowed.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let n = thing_5;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("plugins.platforms.photon.auth:E164_RE")
                                    .await?,
                                "match",
                                Args::new([n.clone()]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_3.push(n.clone());
            }
            all_3
        });
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([candidates.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &candidates, &Val::Int(0)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `plugins.platforms.photon.auth:_get_config_env_value`
fn get_config_env_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let mut get_env_value = Val::None;
        let mut done_1 = block(async {
            get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "os:getenv", Args::new([key.clone()])).await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .call(&get_env_value, "__call__", Args::new([key.clone()]))
            .await
    })
}

/// `plugins.platforms.photon.auth:list_lines`
fn list_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let project_id = locals.take("project_id");
        call(
            world,
            "plugins.platforms.photon.auth:_dashboard_list",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("/api/projects/");
                    shown_1 += &shown(world, &project_id, ' ', "").await?;
                    shown_1.push_str("/lines");
                    Val::from(shown_1)
                },
                token.clone(),
            ]),
        )
        .await
    })
}

/// `plugins.platforms.photon.auth:add_line`
fn add_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let project_id = locals.take("project_id");
        let platform = locals.take("platform");
        let data = call(
            world,
            "plugins.platforms.photon.auth:_dashboard_post",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("/api/projects/");
                    shown_1 += &shown(world, &project_id, ' ', "").await?;
                    shown_1.push_str("/lines");
                    Val::from(shown_1)
                },
                {
                    let new_2 = NewDict::default();
                    new_2.put(text("platform"), platform.clone());
                    new_2.done()
                },
                token.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.photon.auth:_raise_on_error_key",
            Args::new([data.clone(), text("add-line")]),
        )
        .await?;
        Ok({
            let first_3 = world.call(&data, "get", Args::new([text("line")])).await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                data.clone()
            }
        })
    })
}

/// `plugins.platforms.photon.auth:get_imessage_line`
fn get_imessage_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let project_id = locals.take("project_id");
        let create_if_missing = locals.take("create_if_missing");
        let line = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "plugins.platforms.photon.auth:list_lines",
                    Args::new([token.clone(), project_id.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ln = thing_4;
                if !(equal(
                    world,
                    &world
                        .call(
                            &{
                                let first_5 = world
                                    .call(&ln, "get", Args::new([text("platform")]))
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            },
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &text("imessage"),
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(ln.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if !line.is_none() || !world.is_true(&create_if_missing).await? {
            return Ok(line.clone());
        }
        let mut done_6 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "plugins.platforms.photon.auth:add_line",
                    Args::new([token.clone(), project_id.clone()])
                        .with("platform", text("imessage")),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_7.clone());
                done_6 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.auth:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("photon: could not auto-provision iMessage line: %s"),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:print_credential_summary`
fn print_credential_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let emit = locals.take("emit");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.photon.auth:load_project_credentials",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let sid = part_1;
        let sec = part_2;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.photon.auth:load_user_numbers",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let phone = part_3;
        let assigned = part_4;
        let rows = list(vec![
            text("Photon iMessage status"),
            text("──────────────────────"),
            op(
                world,
                Op::Add,
                &text("  device token        : "),
                &if world
                    .is_true(
                        &call(
                            world,
                            "plugins.platforms.photon.auth:load_photon_token",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?
                {
                    text("✓ stored")
                } else {
                    text("✗ missing (run `hermes photon setup`)")
                },
            )
            .await?,
            op(
                world,
                Op::Add,
                &text("  project id          : "),
                &if world.is_true(&sid).await? {
                    sid.clone()
                } else {
                    text("✗ missing")
                },
            )
            .await?,
            op(
                world,
                Op::Add,
                &text("  project secret      : "),
                &if world.is_true(&sec).await? {
                    text("✓ stored")
                } else {
                    text("✗ missing")
                },
            )
            .await?,
            op(
                world,
                Op::Add,
                &text("  my number           : "),
                &if world.is_true(&phone).await? {
                    phone.clone()
                } else {
                    text("✗ missing (run `hermes photon setup --phone ...`)")
                },
            )
            .await?,
            op(
                world,
                Op::Add,
                &text("  assigned number     : "),
                &if world.is_true(&assigned).await? {
                    assigned.clone()
                } else {
                    text("✗ missing (run `hermes photon setup`)")
                },
            )
            .await?,
        ]);
        world
            .call(
                &emit,
                "__call__",
                Args::new([world
                    .call(&text("\n"), "join", Args::new([rows.clone()]))
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.auth:print_routing_status`
fn print_routing_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let emit = locals.take("emit");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.photon.auth:load_user_numbers",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let phone = part_1;
        let assigned = part_2;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.photon.auth:load_project_credentials",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let sid = part_3;
        let sec = part_4;
        if !(world.is_true(&phone).await?
            && world.is_true(&sid).await?
            && world.is_true(&sec).await?)
        {
            return Ok(Val::None);
        }
        let mut user = Val::None;
        let mut done_5 = block(async {
            user = call(
                world,
                "plugins.platforms.photon.auth:find_user_by_phone",
                Args::new([sid.clone(), sec.clone(), phone.clone()]).with(
                    "timeout",
                    world
                        .look_up("plugins.platforms.photon.auth:_STATUS_TIMEOUT_S")
                        .await?,
                ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world
                        .get(
                            &world.look_up("plugins.platforms.photon.auth:httpx").await?,
                            "HTTPError",
                        )
                        .await?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let e = Val::from(error_6.clone());
                done_5 = block(async {
                    world
                        .call(
                            &emit,
                            "__call__",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("  routing             : ? could not verify (");
                                shown_7 += &shown(
                                    world,
                                    &{
                                        let first_8 =
                                            call(world, "builtins:str", Args::new([e.clone()]))
                                                .await?;
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            world
                                                .get(
                                                    &call(
                                                        world,
                                                        "builtins:type",
                                                        Args::new([e.clone()]),
                                                    )
                                                    .await?,
                                                    "__name__",
                                                )
                                                .await?
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_7.push_str(")");
                                Val::from(shown_7)
                            }]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.photon.auth:user_opted_in",
                    Args::new([user.clone()]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &emit,
                    "__call__",
                    Args::new([text("  routing             : ✓ opted in (verified live)")]),
                )
                .await?;
        } else {
            let line = {
                let first_10 = call(
                    world,
                    "plugins.platforms.photon.auth:user_assigned_line",
                    Args::new([user.clone()]),
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    {
                        let first_9 = assigned.clone();
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("your assigned line")
                        }
                    }
                }
            };
            world
                .call(
                    &emit,
                    "__call__",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("  routing             : ✗ not opted in — text ");
                        shown_11 += &shown(world, &line, ' ', "").await?;
                        shown_11.push_str(" once from ");
                        shown_11 += &shown(world, &phone, ' ', "").await?;
                        shown_11.push_str(", then re-check");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("plugins.platforms.photon.auth:_save_auth", save_auth),
    code!(
        "plugins.platforms.photon.auth:_store_pool_record",
        store_pool_record
    ),
    code!(
        "plugins.platforms.photon.auth:load_photon_token",
        load_photon_token
    ),
    code!(
        "plugins.platforms.photon.auth:store_photon_token",
        store_photon_token
    ),
    code!(
        "plugins.platforms.photon.auth:clear_photon_token",
        clear_photon_token
    ),
    code!(
        "plugins.platforms.photon.auth:check_photon_token_valid",
        check_photon_token_valid
    ),
    code!(
        "plugins.platforms.photon.auth:load_dashboard_project_id",
        load_dashboard_project_id
    ),
    code!(
        "plugins.platforms.photon.auth:store_project_credentials",
        store_project_credentials
    ),
    code!(
        "plugins.platforms.photon.auth:store_user_numbers",
        store_user_numbers
    ),
    code!(
        "plugins.platforms.photon.auth:_persist_runtime_env",
        persist_runtime_env
    ),
    code!(
        "plugins.platforms.photon.auth:_dashboard_host",
        dashboard_host
    ),
    code!(
        "plugins.platforms.photon.auth:_spectrum_host",
        spectrum_host
    ),
    code!("plugins.platforms.photon.auth:_bearer", bearer),
    code!("plugins.platforms.photon.auth:_basic", basic),
    code!(
        "plugins.platforms.photon.auth:_require_httpx",
        require_httpx
    ),
    code!(
        "plugins.platforms.photon.auth:_dashboard_get",
        dashboard_get
    ),
    code!(
        "plugins.platforms.photon.auth:_dashboard_post",
        dashboard_post
    ),
    code!(
        "plugins.platforms.photon.auth:_response_error_detail",
        response_error_detail
    ),
    code!(
        "plugins.platforms.photon.auth:_raise_for_status",
        raise_for_status
    ),
    code!("plugins.platforms.photon.auth:_safe", safe),
    code!(
        "plugins.platforms.photon.auth:request_device_code",
        request_device_code
    ),
    code!(
        "plugins.platforms.photon.auth:poll_for_token",
        poll_for_token
    ),
    code!(
        "plugins.platforms.photon.auth:_device_response_token_candidates",
        device_response_token_candidates
    ),
    code!(
        "plugins.platforms.photon.auth:_clean_bearer_token",
        clean_bearer_token
    ),
    code!("plugins.platforms.photon.auth:_header_value", header_value),
    code!(
        "plugins.platforms.photon.auth:validate_photon_token",
        validate_photon_token
    ),
    code!(
        "plugins.platforms.photon.auth:_validated_dashboard_token",
        validated_dashboard_token
    ),
    code!(
        "plugins.platforms.photon.auth:login_device_flow",
        login_device_flow
    ),
    code!("plugins.platforms.photon.auth:_unwrap_list", unwrap_list),
    code!(
        "plugins.platforms.photon.auth:_dashboard_list",
        dashboard_list
    ),
    code!(
        "plugins.platforms.photon.auth:_raise_on_error_key",
        raise_on_error_key
    ),
    code!("plugins.platforms.photon.auth:list_projects", list_projects),
    code!(
        "plugins.platforms.photon.auth:find_project_by_name",
        find_project_by_name
    ),
    code!(
        "plugins.platforms.photon.auth:create_project",
        create_project
    ),
    code!(
        "plugins.platforms.photon.auth:regenerate_project_secret",
        regenerate_project_secret
    ),
    code!(
        "plugins.platforms.photon.auth:_normalize_phone",
        normalize_phone
    ),
    code!("plugins.platforms.photon.auth:list_users", list_users),
    code!(
        "plugins.platforms.photon.auth:find_user_by_phone",
        find_user_by_phone
    ),
    code!("plugins.platforms.photon.auth:create_user", create_user),
    code!(
        "plugins.platforms.photon.auth:register_user_if_absent",
        register_user_if_absent
    ),
    code!(
        "plugins.platforms.photon.auth:user_assigned_line",
        user_assigned_line
    ),
    code!("plugins.platforms.photon.auth:user_opted_in", user_opted_in),
    code!(
        "plugins.platforms.photon.auth:find_routable_user",
        find_routable_user
    ),
    code!(
        "plugins.platforms.photon.auth:wait_for_opted_in_user",
        wait_for_opted_in_user
    ),
    code!(
        "plugins.platforms.photon.auth:load_user_numbers",
        load_user_numbers
    ),
    code!(
        "plugins.platforms.photon.auth:refresh_user_numbers",
        refresh_user_numbers
    ),
    code!(
        "plugins.platforms.photon.auth:_configured_operator_phone",
        configured_operator_phone
    ),
    code!(
        "plugins.platforms.photon.auth:_get_config_env_value",
        get_config_env_value
    ),
    code!("plugins.platforms.photon.auth:list_lines", list_lines),
    code!("plugins.platforms.photon.auth:add_line", add_line),
    code!(
        "plugins.platforms.photon.auth:get_imessage_line",
        get_imessage_line
    ),
    code!(
        "plugins.platforms.photon.auth:print_credential_summary",
        print_credential_summary
    ),
    code!(
        "plugins.platforms.photon.auth:print_routing_status",
        print_routing_status
    ),
];
