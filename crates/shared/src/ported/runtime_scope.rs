//! `agent.runtime_scope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.runtime_scope:_same_home`
fn same_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(&hermes_home_key, "__call__", Args::new([a.clone()]))
                    .await?,
                &world
                    .call(&hermes_home_key, "__call__", Args::new([b.clone()]))
                    .await?,
            )
            .await?,
        ))
    })
}

/// `agent.runtime_scope:_identity`
fn identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        Ok(Val::tuple([
            world.get(&scope, "tenant").await?,
            world.get(&scope, "agent").await?,
            world.get(&scope, "actor").await?,
            world.get(&scope, "owner").await?,
            world.get(&scope, "can_administer").await?,
        ]))
    })
}

/// `agent.runtime_scope:_refuse_inside_hosted`
fn refuse_inside_hosted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let what = locals.take("what");
        let unless = locals.take("unless");
        let current = call(world, "agent.runtime_scope:current_scope", Args::default()).await?;
        if current.is_none()
            || world
                .is_true(&world.get(&current, "is_local").await?)
                .await?
        {
            return Ok(Val::None);
        }
        if !unless.is_none()
            && (equal(
                world,
                &call(
                    world,
                    "agent.runtime_scope:_identity",
                    Args::new([unless.clone()]),
                )
                .await?,
                &call(
                    world,
                    "agent.runtime_scope:_identity",
                    Args::new([current.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        return Err(raised(
            world,
            &call(
                world,
                "agent.runtime_scope:ScopeSwitchRefused",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &what, ' ', "").await?;
                    shown_1.push_str(" inside a hosted scope (tenant=");
                    shown_1 +=
                        &shown(world, &world.get(&current, "tenant").await?, 'r', "").await?;
                    shown_1.push_str(", agent=");
                    shown_1 += &shown(world, &world.get(&current, "agent").await?, 'r', "").await?;
                    shown_1.push_str(
                        "); a hosted activity's agent is fixed by its signed inbound frame",
                    );
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `agent.runtime_scope:scope_for_profile`
fn scope_for_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "agent.runtime_scope:_refuse_inside_hosted",
            Args::new([text("a local profile bind")]),
        )
        .await?;
        let current = call(world, "agent.runtime_scope:current_scope", Args::default()).await?;
        if !current.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "agent.runtime_scope:_same_home",
                        Args::new([world.get(&current, "agent").await?, home.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(current.clone());
        }
        call(
            world,
            "agent.runtime_scope:Scope",
            Args::new([
                world.look_up("agent.runtime_scope:LOCAL_TENANT").await?,
                call(world, "builtins:str", Args::new([home.clone()])).await?,
                if !current.is_none() {
                    world.get(&current, "actor").await?
                } else {
                    world.look_up("agent.runtime_scope:LOCAL_OWNER").await?
                },
            ]),
        )
        .await
    })
}

/// `agent.runtime_scope:bind_state`
fn bind_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut scope = locals.take("scope");
        let mut secrets = locals.take("secrets");
        let hydrate_secrets = locals.take("hydrate_secrets");
        let stamp_home = locals.take("stamp_home");
        let env_overlay = locals.take("env_overlay");
        let home_override = locals.take("home_override");
        let terminal = locals.take("terminal");
        let mut terminal_policy = locals.take("terminal_policy");
        let defer_terminal = locals.take("defer_terminal");
        call(
            world,
            "agent.runtime_scope:_refuse_inside_hosted",
            Args::new([text("a bind of another scope")]).with("unless", scope.clone()),
        )
        .await?;
        let current = call(world, "agent.runtime_scope:current_scope", Args::default()).await?;
        if world
            .is_instance(
                &current,
                &world.look_up("agent.runtime_scope:TurnScope").await?,
            )
            .await?
            && !(world
                .is_true(&world.get(&current, "is_local").await?)
                .await?)
            && !(world
                .is_instance(
                    &scope,
                    &world.look_up("agent.runtime_scope:TurnScope").await?,
                )
                .await?)
        {
            scope = current.clone();
        }
        let home = Shared::of(world.call(&scope, "home", Args::default()).await?);
        if home.get().is_none() {
            return call(
                world,
                "agent.runtime_scope:push_state",
                Args::default()
                    .with("scope", scope.clone())
                    .with("home", Val::None)
                    .with("secrets", Val::None)
                    .with("terminal", Val::None),
            )
            .await;
        }
        let prepare_profile_terminal_scope = Shared::of(
            world
                .look_up("terminal_backends.terminal_scope:prepare_profile_terminal_scope")
                .await?,
        );
        let owner_secret_scope = world
            .look_up("tui_gateway.launch_profile_policy:owner_secret_scope")
            .await?;
        let fill_terminal = {
            let first_3 = Val::Bool(terminal_policy.is_none());
            if world.is_true(&first_3).await? {
                {
                    let first_2 = terminal.clone();
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(!world.is_true(&defer_terminal).await?);
                            if world.is_true(&first_1).await? {
                                Val::Bool(env_overlay.is_none())
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        };
        if secrets.is_none() || world.is_true(&fill_terminal).await? {
            let prepared_for = world.look_up("agent.prepared_scopes:prepared_for").await?;
            let prepared = {
                let first_4 = world
                    .call(&prepared_for, "__call__", Args::new([home.get()]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([secrets.clone(), terminal_policy.clone()])
                }
            };
            secrets = if secrets.is_none() {
                item(world, &prepared, &Val::Int(0)).await?
            } else {
                secrets.clone()
            };
            terminal_policy = if world.is_true(&fill_terminal).await? {
                item(world, &prepared, &Val::Int(1)).await?
            } else {
                terminal_policy.clone()
            };
        }
        if secrets.is_none() {
            let scope_5 = call(
                world,
                "agent.runtime_scope:push_state",
                Args::default().with("home", home.get()),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                if world.is_true(&hydrate_secrets).await? {
                    let hydrate_profile_secret_sources = world
                        .look_up("hermes_cli.env_loader:hydrate_profile_secret_sources")
                        .await?;
                    world
                        .call(
                            &hydrate_profile_secret_sources,
                            "__call__",
                            Args::new([call(
                                world,
                                "agent.runtime_scope:Path",
                                Args::new([home.get()]),
                            )
                            .await?]),
                        )
                        .await?;
                }
                secrets = world
                    .call(
                        &owner_secret_scope,
                        "__call__",
                        Args::new([call(
                            world,
                            "agent.runtime_scope:Path",
                            Args::new([home.get()]),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let kept = call(world, "agent.runtime_scope:current_state", Args::default()).await?;
        let bound_secrets = call(
            world,
            "agent.runtime_scope:BoundSecrets",
            Args::new([
                secrets.clone(),
                if world.is_true(&stamp_home).await? {
                    home.get()
                } else {
                    Val::None
                },
            ]),
        )
        .await?;
        let mut policy = Val::None;
        if !terminal_policy.is_none() {
            policy = terminal_policy.clone();
        } else if world.is_true(&terminal).await? && world.is_true(&defer_terminal).await? {
            let deferredterminalpolicy = world
                .look_up("terminal_backends.terminal_scope:DeferredTerminalPolicy")
                .await?;
            let overlay = Shared::of(if !env_overlay.is_none() {
                call(world, "builtins:dict", Args::new([env_overlay.clone()])).await?
            } else {
                Val::None
            });
            policy = world
                .call(
                    &deferredterminalpolicy,
                    "__call__",
                    Args::new([world.closure(
                        "agent.runtime_scope:bind_state.<locals>.<lambda>",
                        &[],
                        bind_state_lambda,
                        vec![],
                        &[
                            ("home", &home),
                            ("overlay", &overlay),
                            (
                                "prepare_profile_terminal_scope",
                                &prepare_profile_terminal_scope,
                            ),
                        ],
                    )]),
                )
                .await?;
        } else if world.is_true(&terminal).await? {
            let scope_7 = call(
                world,
                "agent.runtime_scope:push_state",
                Args::default()
                    .with("home", home.get())
                    .with("secrets", bound_secrets.clone()),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                policy = world
                    .call(
                        &prepare_profile_terminal_scope.get(),
                        "__call__",
                        Args::new([call(
                            world,
                            "agent.runtime_scope:Path",
                            Args::new([home.get()]),
                        )
                        .await?])
                        .with("env_overlay", env_overlay.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            policy = world.get(&kept, "terminal").await?;
        }
        call(
            world,
            "agent.runtime_scope:push_state",
            Args::default()
                .with("scope", scope.clone())
                .with(
                    "home",
                    if world.is_true(&home_override).await? {
                        home.get()
                    } else {
                        world.get(&kept, "home").await?
                    },
                )
                .with("secrets", bound_secrets.clone())
                .with("terminal", policy.clone()),
        )
        .await
    })
}

/// `agent.runtime_scope:bind_state.<locals>.<lambda>`
fn bind_state_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let overlay = locals.shared("overlay");
        let prepare_profile_terminal_scope = locals.shared("prepare_profile_terminal_scope");
        Ok(world
            .call(
                &prepare_profile_terminal_scope.get(),
                "__call__",
                Args::new([
                    call(world, "agent.runtime_scope:Path", Args::new([home.get()])).await?,
                ])
                .with("env_overlay", overlay.get()),
            )
            .await?)
    })
}

/// `agent.runtime_scope:_bind_whole_profile`
fn bind_whole_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        let secrets = locals.take("secrets");
        let hydrate_secrets = locals.take("hydrate_secrets");
        let env_overlay = locals.take("env_overlay");
        let defer_terminal = locals.take("defer_terminal");
        if world
            .is_true(
                &call(
                    world,
                    "agent.runtime_scope:is_process_home",
                    Args::new([call(
                        world,
                        "agent.runtime_scope:Path",
                        Args::new([world.get(&scope, "agent").await?]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            let launch_secret_scope = world
                .look_up("tui_gateway.launch_profile_policy:launch_secret_scope")
                .await?;
            let launch_terminal_env = world
                .look_up("tui_gateway.launch_profile_policy:launch_terminal_env")
                .await?;
            return call(
                world,
                "agent.runtime_scope:bind_state",
                Args::new([scope.clone()])
                    .with(
                        "secrets",
                        if secrets.is_none() {
                            world
                                .call(
                                    &launch_secret_scope,
                                    "__call__",
                                    Args::new([call(
                                        world,
                                        "agent.runtime_scope:Path",
                                        Args::new([world.get(&scope, "agent").await?]),
                                    )
                                    .await?]),
                                )
                                .await?
                        } else {
                            secrets.clone()
                        },
                    )
                    .with("stamp_home", Val::Bool(false))
                    .with(
                        "env_overlay",
                        if env_overlay.is_none() {
                            world
                                .call(&launch_terminal_env, "__call__", Args::default())
                                .await?
                        } else {
                            env_overlay.clone()
                        },
                    )
                    .with("defer_terminal", defer_terminal.clone()),
            )
            .await;
        }
        call(
            world,
            "agent.runtime_scope:bind_state",
            Args::new([scope.clone()])
                .with("secrets", secrets.clone())
                .with("hydrate_secrets", hydrate_secrets.clone())
                .with("env_overlay", env_overlay.clone())
                .with("defer_terminal", defer_terminal.clone()),
        )
        .await
    })
}

/// `agent.runtime_scope:bind_profile_scope`
fn bind_profile_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let hydrate_secrets = locals.take("hydrate_secrets");
        let scope = call(
            world,
            "agent.runtime_scope:scope_for_profile",
            Args::new([home.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "agent.runtime_scope:_bind_whole_profile",
            Args::new([scope.clone()]).with("hydrate_secrets", hydrate_secrets.clone()),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(scope.clone()).await?;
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

/// `agent.runtime_scope:claim_fence`
fn claim_fence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(
            world,
            "agent.runtime_scope:Fence",
            Args::new([
                item(world, &row, &text("owner_epoch")).await?,
                item(world, &row, &text("generation")).await?,
            ]),
        )
        .await
    })
}

/// `agent.runtime_scope:bind_turn`
fn bind_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let turn_id = locals.take("turn_id");
        let fence = locals.take("fence");
        let current = call(world, "agent.runtime_scope:current_scope", Args::default()).await?;
        if current.is_none() {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let turn = world
            .call(
                &current,
                "for_turn",
                Args::new([session_id.clone(), turn_id.clone(), fence.clone()]),
            )
            .await?;
        let scope_1 = call(
            world,
            "agent.runtime_scope:push_state",
            Args::default().with("scope", turn.clone()),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(turn.clone()).await?;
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

/// `agent.runtime_scope:legacy_switch`
fn legacy_switch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let secrets = locals.take("secrets");
        let env_overlay = locals.take("env_overlay");
        let current = call(world, "agent.runtime_scope:current_scope", Args::default()).await?;
        if current.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.runtime_scope:_refuse_inside_hosted",
            Args::new([text("a legacy profile setter tried to switch profiles")]),
        )
        .await?;
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        let target = if !home.is_none() {
            home.clone()
        } else {
            world
                .call(&get_process_hermes_home, "__call__", Args::default())
                .await?
        };
        if world
            .is_true(
                &call(
                    world,
                    "agent.runtime_scope:_same_home",
                    Args::new([world.get(&current, "agent").await?, target.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.runtime_scope:_bind_whole_profile",
            Args::new([call(
                world,
                "agent.runtime_scope:Scope",
                Args::new([
                    world.look_up("agent.runtime_scope:LOCAL_TENANT").await?,
                    call(world, "builtins:str", Args::new([target.clone()])).await?,
                    world.get(&current, "actor").await?,
                ]),
            )
            .await?])
            .with("secrets", secrets.clone())
            .with("hydrate_secrets", Val::Bool(false))
            .with("env_overlay", env_overlay.clone())
            .with("defer_terminal", Val::Bool(true)),
        )
        .await
    })
}

/// `agent.runtime_scope:owns_bound_scope`
fn owns_bound_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let current = call(world, "agent.runtime_scope:current_scope", Args::default()).await?;
        Ok({
            let first_3 = Val::Bool(!current.is_none());
            if world.is_true(&first_3).await? {
                {
                    let first_2 = world.get(&current, "is_local").await?;
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(!home.is_none());
                            if world.is_true(&first_1).await? {
                                call(
                                    world,
                                    "agent.runtime_scope:_same_home",
                                    Args::new([world.get(&current, "agent").await?, home.clone()]),
                                )
                                .await?
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `agent.runtime_scope:bind_terminal_policy`
fn bind_terminal_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let profile_home = locals.take("profile_home");
        let set_terminal_scope = world
            .look_up("terminal_backends.terminal_scope:set_terminal_scope")
            .await?;
        world
            .call(
                &set_terminal_scope,
                "__call__",
                Args::new([call(world, "builtins:dict", Args::new([policy.clone()])).await?])
                    .with("profile_home", profile_home.clone()),
            )
            .await
    })
}

/// `agent.runtime_scope:Profile.home`
fn profile_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "layout.home").await
    })
}

/// `agent.runtime_scope:Profile.for_home`
fn profile_for_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let home = locals.take("home");
        let configstore = world.look_up("hermes_cli.config_store:ConfigStore").await?;
        let homelayout = world.look_up("hermes_cli.home_layout:HomeLayout").await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        let layout = world
            .call(&homelayout, "for_home", Args::new([home.clone()]))
            .await?;
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("name", {
                        let first_1 = world
                            .call(
                                &profile_name_for_home,
                                "__call__",
                                Args::new([world.get(&layout, "home").await?]),
                            )
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("default")
                        }
                    })
                    .with("layout", layout.clone())
                    .with(
                        "config",
                        world
                            .call(
                                &configstore,
                                "for_home",
                                Args::new([world.get(&layout, "home").await?]),
                            )
                            .await?,
                    ),
            )
            .await
    })
}

/// `agent.runtime_scope:Profile.for_name`
fn profile_for_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let name = locals.take("name");
        let root = locals.take("root");
        let configstore = world.look_up("hermes_cli.config_store:ConfigStore").await?;
        let homelayout = world.look_up("hermes_cli.home_layout:HomeLayout").await?;
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let canonical = world
            .call(
                &normalize_profile_name,
                "__call__",
                Args::new([name.clone()]),
            )
            .await?;
        let layout = world
            .call(
                &homelayout,
                "for_profile",
                Args::new([canonical.clone()]).with("root", root.clone()),
            )
            .await?;
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("name", canonical.clone())
                    .with("layout", layout.clone())
                    .with(
                        "config",
                        world
                            .call(
                                &configstore,
                                "for_home",
                                Args::new([world.get(&layout, "home").await?]),
                            )
                            .await?,
                    ),
            )
            .await
    })
}

/// `agent.runtime_scope:Profile.current`
fn profile_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        call(
            world,
            "agent.runtime_scope:_refuse_inside_hosted",
            Args::new([text("Profile.current()")]),
        )
        .await?;
        let scope = call(world, "agent.runtime_scope:current_scope", Args::default()).await?;
        let mut home = Val::None;
        if !scope.is_none()
            && (!{
                home = world.call(&scope, "home", Args::default()).await?;
                home.clone()
            }
            .is_none())
        {
            return world
                .call(&cls, "for_home", Args::new([home.clone()]))
                .await;
        }
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        world
            .call(
                &cls,
                "for_home",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await
    })
}

/// `agent.runtime_scope:Profile.state`
fn profile_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "layout").await?,
                "profile_state",
                Args::default(),
            )
            .await
    })
}

/// `agent.runtime_scope:Profile.is_live`
fn profile_is_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profilestate = world.look_up("hermes_cli.home_layout:ProfileState").await?;
        Ok(Val::Bool(is_same(
            &world.call(&this, "state", Args::default()).await?,
            &world.get(&profilestate, "LIVE").await?,
        )))
    })
}

/// `agent.runtime_scope:Profile.secrets`
fn profile_secrets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let process_home = locals.take("process_home");
        let template_env = locals.take("template_env");
        let launch_env = locals.take("launch_env");
        let build_profile_secret_snapshot = world
            .look_up("hermes_cli.secret_snapshot:build_profile_secret_snapshot")
            .await?;
        world
            .call(
                &build_profile_secret_snapshot,
                "__call__",
                Args::new([world.get(&this, "home").await?])
                    .with("process_home", process_home.clone())
                    .with("template_env", template_env.clone())
                    .with("launch_env", launch_env.clone()),
            )
            .await
    })
}

/// `agent.runtime_scope:Profile.scope`
fn profile_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "agent.runtime_scope:scope_for_profile",
            Args::new([world.get(&this, "home").await?]),
        )
        .await
    })
}

/// `agent.runtime_scope:Profile.bind`
fn profile_bind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let hydrate_secrets = locals.take("hydrate_secrets");
        let scope_1 = call(
            world,
            "agent.runtime_scope:bind_profile_scope",
            Args::new([world.get(&this, "home").await?])
                .with("hydrate_secrets", hydrate_secrets.clone()),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let bound = entered_3;
            locals.give(bound.clone()).await?;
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

pub(super) static NAMES: Names = &[
    code!("agent.runtime_scope:_same_home", same_home),
    code!("agent.runtime_scope:_identity", identity),
    code!(
        "agent.runtime_scope:_refuse_inside_hosted",
        refuse_inside_hosted
    ),
    code!("agent.runtime_scope:scope_for_profile", scope_for_profile),
    code!("agent.runtime_scope:bind_state", bind_state),
    code!(
        "agent.runtime_scope:_bind_whole_profile",
        bind_whole_profile
    ),
    code!("agent.runtime_scope:bind_profile_scope", bind_profile_scope),
    code!("agent.runtime_scope:claim_fence", claim_fence),
    code!("agent.runtime_scope:bind_turn", bind_turn),
    code!("agent.runtime_scope:legacy_switch", legacy_switch),
    code!("agent.runtime_scope:owns_bound_scope", owns_bound_scope),
    code!(
        "agent.runtime_scope:bind_terminal_policy",
        bind_terminal_policy
    ),
    code!("agent.runtime_scope:Profile.home", profile_home),
    code!("agent.runtime_scope:Profile.for_home", profile_for_home),
    code!("agent.runtime_scope:Profile.for_name", profile_for_name),
    code!("agent.runtime_scope:Profile.current", profile_current),
    code!("agent.runtime_scope:Profile.state", profile_state),
    code!("agent.runtime_scope:Profile.is_live", profile_is_live),
    code!("agent.runtime_scope:Profile.secrets", profile_secrets),
    code!("agent.runtime_scope:Profile.scope", profile_scope),
    code!("agent.runtime_scope:Profile.bind", profile_bind),
];
