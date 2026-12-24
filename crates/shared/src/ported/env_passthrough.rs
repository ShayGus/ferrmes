//! `terminal_backends.env_passthrough` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.env_passthrough:_get_allowed`
fn get_allowed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("terminal_backends.env_passthrough:_allowed_env_vars")
            .await
    })
}

/// `terminal_backends.env_passthrough:_is_hermes_provider_credential`
fn is_hermes_provider_credential(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut is_always_strip = Val::None;
        let mut is_hermes_internal_secret = Val::None;
        let mut is_provider_env_blocklisted = Val::None;
        let mut done_1 = block(async {
            is_always_strip = world
                .look_up("terminal_backends.local_env_policy:_is_always_strip")
                .await?;
            is_hermes_internal_secret = world
                .look_up("terminal_backends.local_env_policy:_is_hermes_internal_secret")
                .await?;
            is_provider_env_blocklisted = world
                .look_up("terminal_backends.local_env_policy:_is_provider_env_blocklisted")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
world.call(&world.look_up("terminal_backends.env_passthrough:logger").await?, "warning", Args::new([text("env passthrough: provider credential blocklist import failed; failing closed and refusing passthrough registration for %r: %s"), name.clone(), e.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_4 = world
                .call(
                    &is_hermes_internal_secret,
                    "__call__",
                    Args::new([name.clone()]),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_3 = world
                        .call(&is_always_strip, "__call__", Args::new([name.clone()]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        world
                            .call(
                                &is_provider_env_blocklisted,
                                "__call__",
                                Args::new([name.clone()]),
                            )
                            .await?
                    }
                }
            }
        })
    })
}

/// `terminal_backends.env_passthrough:register_env_passthrough`
fn register_env_passthrough(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let var_names = locals.take("var_names");
        let names = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &var_names).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let n = thing_3;
                all_1.push(world.call(&n, "strip", Args::default()).await?);
            }
            all_1
        });
        let mut each_4 = Each::of(world, &call(world, "terminal_backends.env_passthrough:_accepted", Args::new([names.clone(), text("env passthrough: refusing to register Hermes provider credential %r (blocked by _HERMES_PROVIDER_ENV_BLOCKLIST). Skills must not override the execute_code sandbox's credential scrubbing; see GHSA-rhgp-j443-p4rf.")])).await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let name = thing_5;
            world
                .call(
                    &call(
                        world,
                        "terminal_backends.env_passthrough:_get_allowed",
                        Args::default(),
                    )
                    .await?,
                    "add",
                    Args::new([name.clone()]),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("terminal_backends.env_passthrough:logger")
                        .await?,
                    "debug",
                    Args::new([text("env passthrough: registered %s"), name.clone()]),
                )
                .await?;
        }
        Ok(list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &names).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let n = thing_8;
                if !(world.is_true(&n).await?
                    && (!contains(
                        world,
                        &call(
                            world,
                            "terminal_backends.env_passthrough:_get_allowed",
                            Args::default(),
                        )
                        .await?,
                        &n,
                    )
                    .await?))
                {
                    continue;
                }
                all_6.push(n.clone());
            }
            all_6
        }))
    })
}

/// `terminal_backends.env_passthrough:_accepted`
fn accepted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        let refusal_msg = locals.take("refusal_msg");
        let mut each_1 = Each::of(world, &names).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if !world.is_true(&name).await? {
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.env_passthrough:_is_hermes_provider_credential",
                        Args::new([name.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("terminal_backends.env_passthrough:logger")
                            .await?,
                        "warning",
                        Args::new([refusal_msg.clone(), name.clone()]),
                    )
                    .await?;
                continue;
            }
            locals.give(name.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.env_passthrough:_load_config_passthrough`
fn load_config_passthrough(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let mut home_key = Val::None;
        let mut done_1 = block(async {
            home_key = world
                .call(&hermes_home_key, "__call__", Args::default())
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
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    home_key = text("");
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
        let cached = world
            .call(
                &world
                    .look_up("terminal_backends.env_passthrough:_config_passthrough")
                    .await?,
                "get",
                Args::new([home_key.clone()]),
            )
            .await?;
        if !cached.is_none() {
            return Ok(cached.clone());
        }
        let result = call(world, "builtins:set", Args::default()).await?;
        let mut done_3 = block(async {
let load_user_config_effective = world.look_up("hermes_cli.config_effective:load_user_config_effective").await?;
let passthrough = call(world, "terminal_backends.env_passthrough:cfg_get", Args::new([world.call(&load_user_config_effective, "__call__", Args::default()).await?, text("terminal"), text("env_passthrough")])).await?;
let items = if world.is_instance(&passthrough, &world.name("builtins:list")?).await? { passthrough.clone() } else { Val::tuple([]) };
world.call(&result, "update", Args::new([call(world, "terminal_backends.env_passthrough:_accepted", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &items).await?;
while let Some(thing_6) = each_5.next(world).await? {
let i = thing_6;
if !(world.is_instance(&i, &world.name("builtins:str")?).await?) { continue; }
all_4.push(world.call(&i, "strip", Args::default()).await?);
}
all_4 }), text("env passthrough: refusing to register Hermes provider credential %r from config.yaml (blocked by _HERMES_PROVIDER_ENV_BLOCKLIST). Operator configuration must not override the execute_code sandbox's credential scrubbing; see GHSA-rhgp-j443-p4rf.")])).await?])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_7) = &done_3 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_7.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("terminal_backends.env_passthrough:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("Could not read tools.env_passthrough from config: %s"),
                                e.clone(),
                            ]),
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
        let new_8 = call(world, "builtins:frozenset", Args::new([result.clone()])).await?;
        put_item(
            world,
            &world
                .look_up("terminal_backends.env_passthrough:_config_passthrough")
                .await?,
            &home_key,
            new_8,
        )
        .await?;
        item(
            world,
            &world
                .look_up("terminal_backends.env_passthrough:_config_passthrough")
                .await?,
            &home_key,
        )
        .await
    })
}

/// `terminal_backends.env_passthrough:is_env_passthrough`
fn is_env_passthrough(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let var_name = locals.take("var_name");
        Ok({
            let first_1 = Val::Bool(
                (contains(
                    world,
                    &call(
                        world,
                        "terminal_backends.env_passthrough:_get_allowed",
                        Args::default(),
                    )
                    .await?,
                    &var_name,
                )
                .await?)
                    || (contains(
                        world,
                        &call(
                            world,
                            "terminal_backends.env_passthrough:_load_config_passthrough",
                            Args::default(),
                        )
                        .await?,
                        &var_name,
                    )
                    .await?),
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.env_passthrough:_is_hermes_provider_credential",
                                Args::new([var_name.clone()]),
                            )
                            .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `terminal_backends.env_passthrough:get_all_passthrough`
fn get_all_passthrough(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &op(
                        world,
                        Op::Or,
                        &call(
                            world,
                            "builtins:frozenset",
                            Args::new([call(
                                world,
                                "terminal_backends.env_passthrough:_get_allowed",
                                Args::default(),
                            )
                            .await?]),
                        )
                        .await?,
                        &call(
                            world,
                            "terminal_backends.env_passthrough:_load_config_passthrough",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let name = thing_3;
                    if !(!(world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.env_passthrough:_is_hermes_provider_credential",
                                Args::new([name.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(name.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `terminal_backends.env_passthrough:resolve_passthrough_value`
fn resolve_passthrough_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let fallback = locals.take("fallback");
        if world
            .is_true(
                &call(
                    world,
                    "terminal_backends.env_passthrough:is_global_env",
                    Args::new([name.clone()]),
                )
                .await?,
            )
            .await?
            && !fallback.is_none()
        {
            return Ok(fallback.clone());
        }
        let multiplex_active = world
            .call(
                &world
                    .look_up("terminal_backends.env_passthrough:secret_scope")
                    .await?,
                "is_multiplex_active",
                Args::default(),
            )
            .await?;
        if world
            .call(
                &world
                    .look_up("terminal_backends.env_passthrough:secret_scope")
                    .await?,
                "current_secret_scope",
                Args::default(),
            )
            .await?
            .is_none()
        {
            return Ok(if world.is_true(&multiplex_active).await? {
                world
                    .call(
                        &world
                            .look_up("terminal_backends.env_passthrough:secret_scope")
                            .await?,
                        "get_secret",
                        Args::new([name.clone()]),
                    )
                    .await?
            } else {
                fallback.clone()
            });
        }
        world
            .call(
                &world
                    .look_up("terminal_backends.env_passthrough:secret_scope")
                    .await?,
                "get_secret",
                Args::new([
                    name.clone(),
                    if world.is_true(&multiplex_active).await? {
                        Val::None
                    } else {
                        fallback.clone()
                    },
                ]),
            )
            .await
    })
}

/// `terminal_backends.env_passthrough:scoped_passthrough_additions`
fn scoped_passthrough_additions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut present = locals.take("present");
        let scope = world
            .call(
                &world
                    .look_up("terminal_backends.env_passthrough:secret_scope")
                    .await?,
                "current_secret_scope",
                Args::default(),
            )
            .await?;
        if !world.is_true(&scope).await? {
            return Ok(NewDict::default().done());
        }
        present = call(world, "builtins:set", Args::new([present.clone()])).await?;
        let additions = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "terminal_backends.env_passthrough:get_all_passthrough",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if (contains(world, &present, &name).await?)
                || world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.env_passthrough:is_global_env",
                            Args::new([name.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            let value = world.call(&scope, "get", Args::new([name.clone()])).await?;
            if !value.is_none() {
                put_item(world, &additions, &name, value.clone()).await?;
            }
        }
        Ok(additions.clone())
    })
}

/// `terminal_backends.env_passthrough:clear_env_passthrough`
fn clear_env_passthrough(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &call(
                    world,
                    "terminal_backends.env_passthrough:_get_allowed",
                    Args::default(),
                )
                .await?,
                "clear",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "terminal_backends.env_passthrough:_get_allowed",
        get_allowed
    ),
    code!(
        "terminal_backends.env_passthrough:_is_hermes_provider_credential",
        is_hermes_provider_credential
    ),
    code!(
        "terminal_backends.env_passthrough:register_env_passthrough",
        register_env_passthrough
    ),
    code!("terminal_backends.env_passthrough:_accepted", accepted),
    code!(
        "terminal_backends.env_passthrough:_load_config_passthrough",
        load_config_passthrough
    ),
    code!(
        "terminal_backends.env_passthrough:is_env_passthrough",
        is_env_passthrough
    ),
    code!(
        "terminal_backends.env_passthrough:get_all_passthrough",
        get_all_passthrough
    ),
    code!(
        "terminal_backends.env_passthrough:resolve_passthrough_value",
        resolve_passthrough_value
    ),
    code!(
        "terminal_backends.env_passthrough:scoped_passthrough_additions",
        scoped_passthrough_additions
    ),
    code!(
        "terminal_backends.env_passthrough:clear_env_passthrough",
        clear_env_passthrough
    ),
];
