//! `hermes_cli.profile_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.profile_identity:migrate_profile_identity`
fn migrate_profile_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_name = locals.take("old_name");
        let new_name = locals.take("new_name");
        let canon_valid = world.look_up("hermes_cli.profiles:_canon_valid").await?;
        let live_default_multiplexer = world
            .look_up("hermes_cli.profiles:_live_default_multiplexer")
            .await?;
        let unknown_profile_error = world
            .look_up("hermes_cli.profiles:_unknown_profile_error")
            .await?;
        let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
        let old_canon = world
            .call(&canon_valid, "__call__", Args::new([old_name.clone()]))
            .await?;
        let new_canon = world
            .call(&canon_valid, "__call__", Args::new([new_name.clone()]))
            .await?;
        if contains(
            world,
            &Val::tuple([old_canon.clone(), new_canon.clone()]),
            &text("default"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Identity migration applies to named profiles only.")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(&get_profile_dir, "__call__", Args::new([new_canon.clone()]))
                            .await?,
                        "is_dir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &unknown_profile_error,
                        "__call__",
                        Args::new([new_canon.clone()]),
                    )
                    .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_cli.profile_identity:_migrate_profile_identity",
            Args::new([
                old_canon.clone(),
                new_canon.clone(),
                world
                    .call(&live_default_multiplexer, "__call__", Args::default())
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.profile_identity:purge_profile_identity`
fn purge_profile_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let canon_valid = world.look_up("hermes_cli.profiles:_canon_valid").await?;
        let live_default_multiplexer = world
            .look_up("hermes_cli.profiles:_live_default_multiplexer")
            .await?;
        let profile_exists = world.look_up("hermes_cli.profiles:profile_exists").await?;
        let canon = world
            .call(&canon_valid, "__call__", Args::new([profile.clone()]))
            .await?;
        if equal(world, &canon, &text("default")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Identity purge applies to named profiles only.")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(&profile_exists, "__call__", Args::new([canon.clone()]))
                    .await?,
            )
            .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Profile '");
shown_1 += &shown(world, &canon, ' ', "").await?;
shown_1.push_str("' exists; purge-identity only settles the identity of a delete that has already completed.");
Val::from(shown_1) }])).await?).await);
        }
        call(
            world,
            "hermes_cli.profile_identity:_purge_profile_identity",
            Args::new([
                canon.clone(),
                world
                    .call(&live_default_multiplexer, "__call__", Args::default())
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.profile_identity:_purge_profile_identity`
fn purge_profile_identity_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let live_mux = locals.take("live_mux");
        let mut get_default_hermes_root = Val::None;
        let mut root = Val::None;
        let mut exc = Val::None;
        if world.is_true(&live_mux).await? {
            get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            root = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
            let mut answer = Val::None;
            let mut reason = Val::None;
            let mut done_1 = block(async {
                let purge_gateway_profile_identity = world
                    .look_up("gateway.control_socket:purge_gateway_profile_identity")
                    .await?;
                answer = world
                    .call(
                        &purge_gateway_profile_identity,
                        "__call__",
                        Args::new([root.clone(), canon.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        reason = {
                            let mut shown_3 = String::new();
                            shown_3 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str(": ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_1, Ok(Flow::Next)) {
                done_1 = block(async {
if world.is_instance(&answer, &world.name("builtins:dict")?).await? && matches!(world.call(&answer, "get", Args::new([text("ok")])).await?, Val::Bool(true)) {
return Ok(Flow::Return(Val::Bool(true)));
}
reason = call(world, "hermes_cli.profile_identity:_control_answer_failure", Args::new([answer.clone()])).await?;
if answer.is_none() && world.is_true(&call(world, "hermes_cli.profile_identity:_gateway_accepts_profile_identity_verb", Args::new([root.clone()])).await?).await? {
reason = change(world, Op::Add, &reason, &text(" — the gateway is running but does not implement 'purge-profile-identity' (an older process than this CLI)")).await?;
}
Ok(Flow::Next)
}).await;
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            call(world, "builtins:print", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("⚠ Profile was deleted, but the live gateway could not purge its session identity (");
shown_4 += &shown(world, &reason, ' ', "").await?;
shown_4.push_str("). Restart the gateway, then run:\n    hermes profile purge-identity ");
shown_4 += &shown(world, &canon, ' ', "").await?;
Val::from(shown_4) }]).with("file", world.look_up("sys:stderr").await?)).await?;
            return Ok(Val::Bool(false));
        }
        let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
        get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let open_persistence = world
            .look_up("persistence_assembly:open_persistence")
            .await?;
        let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
        let store_exists = world.look_up("persistence_assembly:store_exists").await?;
        let store_location = world.look_up("persistence_assembly:store_location").await?;
        root = world
            .call(&get_default_hermes_root, "__call__", Args::default())
            .await?;
        let mut purged = Val::Bool(true);
        let mut each_5 = Each::of(
            world,
            &Val::tuple([
                world
                    .call(
                        &profile_scope,
                        "__call__",
                        Args::default().with("home", root.clone()),
                    )
                    .await?,
                world
                    .call(
                        &profile_scope,
                        "__call__",
                        Args::default().with(
                            "home",
                            world
                                .call(&get_profile_dir, "__call__", Args::new([canon.clone()]))
                                .await?,
                        ),
                    )
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let scope = thing_6;
            if !(world
                .is_true(
                    &world
                        .call(&store_exists, "__call__", Args::new([scope.clone()]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let mut store = Val::None;
            let mut done_7 = block(async {
                store = world
                    .call(&open_persistence, "__call__", Args::new([scope.clone()]))
                    .await?;
                world
                    .call(
                        &world.get(&store, "profile_identity").await?,
                        "purge_profile",
                        Args::new([canon.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_8.clone());
                    done_7 = block(async {
                        purged = Val::Bool(false);
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str(
                                    "⚠ Profile was deleted, but identity purge failed for ",
                                );
                                shown_9 += &shown(
                                    world,
                                    &{
                                        let first_10 = world
                                            .call(
                                                &store_location,
                                                "__call__",
                                                Args::new([scope.clone()]),
                                            )
                                            .await?;
                                        if world.is_true(&first_10).await? {
                                            first_10
                                        } else {
                                            world.get(&scope, "profile_dir").await?
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_9.push_str(": ");
                                shown_9 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.profile_identity:_store_error_text",
                                        Args::new([exc.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_9)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            block(async {
                if !store.is_none() {
                    let scope_12 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_12).await?;
                    let done_13 = block(async {
                        world.call(&store, "close", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_12, done_13).await?;
                }
                Ok(Flow::Next)
            })
            .await?;
            done_7?;
        }
        Ok(purged.clone())
    })
}

/// `hermes_cli.profile_identity:_store_error_text`
fn store_error_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let profileidentitycollision = world
            .look_up("persistence:ProfileIdentityCollision")
            .await?;
        let error_type_name = world.look_up("storage_user_copy:error_type_name").await?;
        let name = if world.is_instance(&exc, &profileidentitycollision).await? {
            world
                .get(&world.name("builtins:ValueError")?, "__name__")
                .await?
        } else {
            world
                .call(&error_type_name, "__call__", Args::new([exc.clone()]))
                .await?
        };
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &name, ' ', "").await?;
            shown_1.push_str(": ");
            shown_1 += &shown(world, &exc, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.profile_identity:_control_answer_failure`
fn control_answer_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let answer = locals.take("answer");
        if world
            .is_instance(&answer, &world.name("builtins:dict")?)
            .await?
        {
            let failure = {
                let first_2 = world
                    .call(&answer, "get", Args::new([text("error")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let first_1 = world
                            .call(&answer, "get", Args::new([text("message")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world
                                .call(&answer, "get", Args::new([text("detail")]))
                                .await?
                        }
                    }
                }
            };
            return Ok(if world.is_true(&failure).await? {
                call(world, "builtins:str", Args::new([failure.clone()])).await?
            } else {
                call(world, "builtins:repr", Args::new([answer.clone()])).await?
            });
        }
        if !answer.is_none() {
            return call(world, "builtins:repr", Args::new([answer.clone()])).await;
        }
        Ok(text("no response from gateway control socket"))
    })
}

/// `hermes_cli.profile_identity:_gateway_accepts_profile_identity_verb`
fn gateway_accepts_profile_identity_verb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut done_1 = block(async {
            let identify_gateway = world
                .look_up("gateway.control_socket:identify_gateway")
                .await?;
            return Ok(Flow::Return(Val::Bool(
                !world
                    .call(&identify_gateway, "__call__", Args::new([root.clone()]))
                    .await?
                    .is_none(),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profile_identity:_migrate_checkpoint_identity`
fn migrate_checkpoint_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_canon = locals.take("old_canon");
        let new_canon = locals.take("new_canon");
        let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
        let migrate_profile_checkpoint_projects = world
            .look_up("agent.checkpoints.manager_profile_rename:migrate_profile_checkpoint_projects")
            .await?;
        let old_dir = world
            .call(&get_profile_dir, "__call__", Args::new([old_canon.clone()]))
            .await?;
        let new_dir = world
            .call(&get_profile_dir, "__call__", Args::new([new_canon.clone()]))
            .await?;
        let result = world
            .call(
                &migrate_profile_checkpoint_projects,
                "__call__",
                Args::new([old_dir.clone(), new_dir.clone()]),
            )
            .await?;
        if world
            .is_true(&item(world, &result, &text("migrated")).await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("✓ Checkpoint identity updated: ");
                    shown_1 += &shown(
                        world,
                        &item(world, &result, &text("migrated")).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" project(s)");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        }
        if !(world
            .is_true(&item(world, &result, &text("errors")).await?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str(
                    "⚠ Profile was renamed, but checkpoint identity migration failed for ",
                );
                shown_2 += &shown(
                    world,
                    &item(world, &result, &text("errors")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" project(s). Retry with:\n    hermes profile migrate-identity ");
                shown_2 += &shown(world, &old_canon, ' ', "").await?;
                shown_2.push_str(" ");
                shown_2 += &shown(world, &new_canon, ' ', "").await?;
                Val::from(shown_2)
            }])
            .with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.profile_identity:_migrate_kanban_board_owners`
fn migrate_kanban_board_owners(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_canon = locals.take("old_canon");
        let new_canon = locals.take("new_canon");
        let retarget_project_owner = world
            .look_up("hermes_cli.kanban_db_boards:retarget_project_owner")
            .await?;
        let mut changed = Val::None;
        let mut done_1 = block(async {
            changed = world
                .call(
                    &retarget_project_owner,
                    "__call__",
                    Args::new([old_canon.clone(), new_canon.clone()]),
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
                    call(world, "builtins:print", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("⚠ Profile was renamed, but Kanban board project owners were not updated (");
shown_3 += &shown(world, &exc, ' ', "").await?;
shown_3.push_str("). Retry with:\n    hermes profile migrate-identity ");
shown_3 += &shown(world, &old_canon, ' ', "").await?;
shown_3.push_str(" ");
shown_3 += &shown(world, &new_canon, ' ', "").await?;
Val::from(shown_3) }]).with("file", world.look_up("sys:stderr").await?)).await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&changed).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("✓ Kanban board project owner updated: ");
                    shown_4 += &shown(
                        world,
                        &world
                            .call(&text(", "), "join", Args::new([changed.clone()]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.profile_identity:_migrate_profile_identity`
fn migrate_profile_identity_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_canon = locals.take("old_canon");
        let new_canon = locals.take("new_canon");
        let live_mux = locals.take("live_mux");
        let mut checkpoint_migrated = call(
            world,
            "hermes_cli.profile_identity:_migrate_checkpoint_identity",
            Args::new([old_canon.clone(), new_canon.clone()]),
        )
        .await?;
        checkpoint_migrated = {
            let first_1 = call(
                world,
                "hermes_cli.profile_identity:_migrate_kanban_board_owners",
                Args::new([old_canon.clone(), new_canon.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                checkpoint_migrated.clone()
            } else {
                first_1
            }
        };
        let mut get_default_hermes_root = Val::None;
        let mut root = Val::None;
        let mut exc = Val::None;
        if world.is_true(&live_mux).await? {
            get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            root = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
            let mut answer = Val::None;
            let mut reason = Val::None;
            let mut done_2 = block(async {
                let migrate_gateway_profile_identity = world
                    .look_up("gateway.control_socket:migrate_gateway_profile_identity")
                    .await?;
                answer = world
                    .call(
                        &migrate_gateway_profile_identity,
                        "__call__",
                        Args::new([root.clone(), old_canon.clone(), new_canon.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_3.clone());
                    done_2 = block(async {
                        reason = {
                            let mut shown_4 = String::new();
                            shown_4 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str(": ");
                            shown_4 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_4)
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_2, Ok(Flow::Next)) {
                done_2 = block(async {
if world.is_instance(&answer, &world.name("builtins:dict")?).await? && matches!(world.call(&answer, "get", Args::new([text("ok")])).await?, Val::Bool(true)) {
return Ok(Flow::Return(checkpoint_migrated.clone()));
}
reason = call(world, "hermes_cli.profile_identity:_control_answer_failure", Args::new([answer.clone()])).await?;
if answer.is_none() && world.is_true(&call(world, "hermes_cli.profile_identity:_gateway_accepts_profile_identity_verb", Args::new([root.clone()])).await?).await? {
reason = change(world, Op::Add, &reason, &text(" — the gateway is running but does not implement 'migrate-profile-identity' (an older process than this CLI)")).await?;
}
Ok(Flow::Next)
}).await;
            }
            match done_2? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            call(world, "builtins:print", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("⚠ Profile was renamed, but the live gateway could not migrate session identity (");
shown_5 += &shown(world, &reason, ' ', "").await?;
shown_5.push_str("). Restart the gateway, then run:\n    hermes profile migrate-identity ");
shown_5 += &shown(world, &old_canon, ' ', "").await?;
shown_5.push_str(" ");
shown_5 += &shown(world, &new_canon, ' ', "").await?;
Val::from(shown_5) }]).with("file", world.look_up("sys:stderr").await?)).await?;
            return Ok(Val::Bool(false));
        }
        let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
        get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let open_persistence = world
            .look_up("persistence_assembly:open_persistence")
            .await?;
        let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
        let store_exists = world.look_up("persistence_assembly:store_exists").await?;
        let store_location = world.look_up("persistence_assembly:store_location").await?;
        root = world
            .call(&get_default_hermes_root, "__call__", Args::default())
            .await?;
        let mut migrated = checkpoint_migrated.clone();
        let mut each_6 = Each::of(
            world,
            &Val::tuple([
                world
                    .call(
                        &profile_scope,
                        "__call__",
                        Args::default().with("home", root.clone()),
                    )
                    .await?,
                world
                    .call(
                        &profile_scope,
                        "__call__",
                        Args::default().with(
                            "home",
                            world
                                .call(&get_profile_dir, "__call__", Args::new([new_canon.clone()]))
                                .await?,
                        ),
                    )
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let scope = thing_7;
            if !(world
                .is_true(
                    &world
                        .call(&store_exists, "__call__", Args::new([scope.clone()]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let mut store = Val::None;
            let mut done_8 = block(async {
                store = world
                    .call(&open_persistence, "__call__", Args::new([scope.clone()]))
                    .await?;
                world
                    .call(
                        &world.get(&store, "profile_identity").await?,
                        "rekey_profile",
                        Args::new([old_canon.clone(), new_canon.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_9.clone());
                    done_8 = block(async {
                        migrated = Val::Bool(false);
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str(
                                    "⚠ Profile was renamed, but identity migration failed for ",
                                );
                                shown_10 += &shown(
                                    world,
                                    &{
                                        let first_11 = world
                                            .call(
                                                &store_location,
                                                "__call__",
                                                Args::new([scope.clone()]),
                                            )
                                            .await?;
                                        if world.is_true(&first_11).await? {
                                            first_11
                                        } else {
                                            world.get(&scope, "profile_dir").await?
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_10.push_str(": ");
                                shown_10 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.profile_identity:_store_error_text",
                                        Args::new([exc.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_10)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            block(async {
                if !store.is_none() {
                    let scope_13 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_13).await?;
                    let done_14 = block(async {
                        world.call(&store, "close", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_13, done_14).await?;
                }
                Ok(Flow::Next)
            })
            .await?;
            done_8?;
        }
        Ok(migrated.clone())
    })
}

/// `hermes_cli.profile_identity:_record_profile_rename`
fn record_profile_rename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let new_dir = locals.take("new_dir");
        let old_canon = locals.take("old_canon");
        let profiles = world.look_up("hermes_cli.profiles").await?;
        let mut done_1 = block(async {
            let mut history = {
                let first_2 = world
                    .call(
                        &world
                            .call(&profiles, "read_profile_meta", Args::new([new_dir.clone()]))
                            .await?,
                        "get",
                        Args::new([text("previous_names")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    list(vec![])
                }
            };
            if !contains(world, &history, &old_canon).await? {
                history = list({
                    let mut all_3 = Vec::new();
                    all_3.extend(world.items(&history).await?);
                    all_3.push(old_canon.clone());
                    all_3
                });
            }
            world
                .call(
                    &profiles,
                    "write_profile_meta",
                    Args::new([new_dir.clone()]).with("previous_names", history.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.get(&profiles, "logger").await?,
                            "debug",
                            Args::new([
                                text("profile rename: could not record previous name %r in %s: %s"),
                                old_canon.clone(),
                                new_dir.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.profile_identity:migrate_profile_identity",
        migrate_profile_identity
    ),
    code!(
        "hermes_cli.profile_identity:purge_profile_identity",
        purge_profile_identity
    ),
    code!(
        "hermes_cli.profile_identity:_purge_profile_identity",
        purge_profile_identity_2
    ),
    code!(
        "hermes_cli.profile_identity:_store_error_text",
        store_error_text
    ),
    code!(
        "hermes_cli.profile_identity:_control_answer_failure",
        control_answer_failure
    ),
    code!(
        "hermes_cli.profile_identity:_gateway_accepts_profile_identity_verb",
        gateway_accepts_profile_identity_verb
    ),
    code!(
        "hermes_cli.profile_identity:_migrate_checkpoint_identity",
        migrate_checkpoint_identity
    ),
    code!(
        "hermes_cli.profile_identity:_migrate_kanban_board_owners",
        migrate_kanban_board_owners
    ),
    code!(
        "hermes_cli.profile_identity:_migrate_profile_identity",
        migrate_profile_identity_2
    ),
    code!(
        "hermes_cli.profile_identity:_record_profile_rename",
        record_profile_rename
    ),
];
