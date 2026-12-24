//! `agent.session_client_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.session_client_env:configured_names`
fn configured_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let terminal = if world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&config, "get", Args::new([text("terminal")]))
                .await?
        } else {
            Val::None
        };
        let raw = if world
            .is_instance(&terminal, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &terminal,
                    "get",
                    Args::new([world.look_up("agent.session_client_env:CONFIG_KEY").await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:list")?)
                .await?
            {
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &raw).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let name = thing_3;
                            if !(world
                                .is_instance(&name, &world.name("builtins:str")?)
                                .await?
                                && world
                                    .is_true(&world.call(&name, "strip", Args::default()).await?)
                                    .await?)
                            {
                                continue;
                            }
                            all_1.push(world.call(&name, "strip", Args::default()).await?);
                        }
                        all_1
                    })]),
                )
                .await?
            } else {
                call(world, "builtins:frozenset", Args::default()).await?
            },
        )
    })
}

/// `agent.session_client_env:_travels`
fn travels(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let secret = locals.take("secret");
        let hidden = if secret.is_none() {
            call(
                world,
                "agent.session_client_env:is_secret_env_name",
                Args::new([name.clone()]),
            )
            .await?
        } else {
            Val::Bool({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &secret).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let s = thing_4;
                    if (contains(
                        world,
                        &world.call(&name, "upper", Args::default()).await?,
                        &s,
                    )
                    .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        };
        Ok(Val::Bool(
            !world.is_true(&hidden).await?
                && !(world
                    .is_true(
                        &world
                            .call(&name, "startswith", Args::new([text("HERMES_")]))
                            .await?,
                    )
                    .await?),
        ))
    })
}

/// `agent.session_client_env:_kept`
fn kept(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let rules = locals.take("rules");
        Ok({
            let first_3 = Val::Bool(
                contains(
                    world,
                    &item(world, &rules, &text("behaviour")).await?,
                    &name,
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = call(
                        world,
                        "agent.session_client_env:_travels",
                        Args::new([name.clone(), item(world, &rules, &text("secret")).await?]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                contains(world, &item(world, &rules, &text("names")).await?, &name)
                                    .await?,
                            );
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                world
                                    .call(
                                        &name,
                                        "startswith",
                                        Args::new([call(
                                            world,
                                            "builtins:tuple",
                                            Args::new([
                                                item(world, &rules, &text("prefixes")).await?
                                            ]),
                                        )
                                        .await?]),
                                    )
                                    .await?
                            }
                        }
                    } else {
                        first_2
                    }
                }
            }
        })
    })
}

/// `agent.session_client_env:collect_client_env`
fn collect_client_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut environ = locals.take("environ");
        let config = locals.take("config");
        environ = if environ.is_none() {
            world.look_up("os:environ").await?
        } else {
            environ.clone()
        };
        let rules = call(
            world,
            "agent.session_client_env:client_env_rules",
            Args::new([config.clone()]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&environ, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let value = part_5;
                if !(world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "agent.session_client_env:_kept",
                                Args::new([name.clone(), rules.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                new_1.put(name.clone(), value.clone());
            }
            new_1.done()
        })
    })
}

/// `agent.session_client_env:accept_client_env`
fn accept_client_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let config = locals.take("config");
        let local = locals.take("local");
        call(
            world,
            "agent.session_client_env:normalise_client_env",
            Args::new([
                value.clone(),
                call(
                    world,
                    "agent.session_client_env:client_env_rules",
                    Args::new([config.clone()]).with("local", local.clone()),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.session_client_env:retry_matches`
fn retry_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let committed = locals.take("committed");
        let request = locals.take("request");
        let stored = world
            .call(&committed, "get", Args::new([text("client_env_json")]))
            .await?;
        if stored.is_none() || (!contains(world, &request, &text("client_env")).await?) {
            return Ok(Val::Bool(
                stored.is_none() && (!contains(world, &request, &text("client_env")).await?),
            ));
        }
        let rules = world
            .call(
                &committed,
                "get",
                Args::new([text("client_env_rules_json")]),
            )
            .await?;
        let mut sent = Val::None;
        let mut done_1 = block(async {
            sent = call(
                world,
                "agent.session_client_env:normalise_client_env",
                Args::new([
                    item(world, &request, &text("client_env")).await?,
                    if rules.is_none() {
                        Val::None
                    } else {
                        call(world, "json:loads", Args::new([rules.clone()])).await?
                    },
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok(Val::Bool(
            equal(
                world,
                &sent,
                &call(world, "json:loads", Args::new([stored.clone()])).await?,
            )
            .await?,
        ))
    })
}

/// `agent.session_client_env:bound_client_env`
fn bound_client_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bound = world
            .call(
                &world.look_up("agent.session_client_env:_BOUND").await?,
                "get",
                Args::default(),
            )
            .await?;
        Ok(if bound.is_none() {
            Val::None
        } else {
            item(world, &bound, &Val::Int(0)).await?
        })
    })
}

/// `agent.session_client_env:tool_env`
fn tool_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bound = world
            .call(
                &world.look_up("agent.session_client_env:_BOUND").await?,
                "get",
                Args::default(),
            )
            .await?;
        if bound.is_none()
            || !(world
                .is_true(&item(world, &bound, &Val::Int(1)).await?)
                .await?)
        {
            return Ok(NewDict::default().done());
        }
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &item(world, &bound, &Val::Int(0)).await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let value = part_5;
                if !((!contains(
                    world,
                    &world
                        .look_up("agent.session_client_env:BEHAVIOUR_ENV")
                        .await?,
                    &name,
                )
                .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "agent.session_client_env:_travels",
                                Args::new([name.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                new_1.put(name.clone(), value.clone());
            }
            new_1.done()
        })
    })
}

/// `agent.session_client_env:toolchain_environ`
fn toolchain_environ(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let env = call(
            world,
            "builtins:dict",
            Args::new([if base.is_none() {
                world.look_up("os:environ").await?
            } else {
                base.clone()
            }]),
        )
        .await?;
        let bound = world
            .call(
                &world.look_up("agent.session_client_env:_BOUND").await?,
                "get",
                Args::default(),
            )
            .await?;
        if bound.is_none() {
            return Ok(env.clone());
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.session_client_env:BEHAVIOUR_ENV")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if world
                .is_true(&item(world, &bound, &Val::Int(1)).await?)
                .await?
                || (!contains(
                    world,
                    &world
                        .look_up("agent.session_client_env:HOST_BEHAVIOUR")
                        .await?,
                    &name,
                )
                .await?)
            {
                world
                    .call(&env, "pop", Args::new([name.clone(), Val::None]))
                    .await?;
            }
        }
        if !(world
            .is_true(&item(world, &bound, &Val::Int(1)).await?)
            .await?)
        {
            return Ok(env.clone());
        }
        let rules = {
            let first_4 = item(world, &bound, &Val::Int(2)).await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let new_3 = NewDict::default();
                    new_3.put(
                        text("names"),
                        world.look_up("agent.session_client_env:TOOL_ENV").await?,
                    );
                    new_3.put(
                        text("prefixes"),
                        world
                            .look_up("agent.session_client_env:TOOL_ENV_PREFIXES")
                            .await?,
                    );
                    new_3.put(text("secret"), Val::None);
                    new_3.done()
                }
            }
        };
        let names = set(world, {
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &item(world, &rules, &text("names")).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let name_2 = thing_7;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "agent.session_client_env:_travels",
                            Args::new([
                                name_2.clone(),
                                item(world, &rules, &text("secret")).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_5.push(name_2.clone());
            }
            all_5
        })
        .await?;
        let prefixes = call(
            world,
            "builtins:tuple",
            Args::new([item(world, &rules, &text("prefixes")).await?]),
        )
        .await?;
        let kept = {
            let new_8 = NewDict::default();
            let mut each_9 =
                Each::of(world, &world.call(&env, "items", Args::default()).await?).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let k = part_11;
                let v = part_12;
                if !((equal(world, &k, &text("PATH")).await?)
                    || !((contains(world, &names, &k).await?)
                        || world
                            .is_true(
                                &world
                                    .call(&k, "startswith", Args::new([prefixes.clone()]))
                                    .await?,
                            )
                            .await?))
                {
                    continue;
                }
                new_8.put(k.clone(), v.clone());
            }
            new_8.done()
        };
        op(
            world,
            Op::Or,
            &kept,
            &call(world, "agent.session_client_env:tool_env", Args::default()).await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.session_client_env:configured_names",
        configured_names
    ),
    code!("agent.session_client_env:_travels", travels),
    code!("agent.session_client_env:_kept", kept),
    code!(
        "agent.session_client_env:collect_client_env",
        collect_client_env
    ),
    code!(
        "agent.session_client_env:accept_client_env",
        accept_client_env
    ),
    code!("agent.session_client_env:retry_matches", retry_matches),
    code!(
        "agent.session_client_env:bound_client_env",
        bound_client_env
    ),
    code!("agent.session_client_env:tool_env", tool_env),
    code!(
        "agent.session_client_env:toolchain_environ",
        toolchain_environ
    ),
];
