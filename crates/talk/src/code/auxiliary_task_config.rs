//! `agent.auxiliary_task_config` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.auxiliary_task_config:session_auxiliary_scope`
fn session_auxiliary_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auxiliary = locals.take("auxiliary");
        let token = world
            .call(
                &world
                    .look_up("agent.auxiliary_task_config:_SESSION_AUXILIARY")
                    .await?,
                "set",
                Args::new([
                    if world
                        .is_instance(&auxiliary, &world.name("builtins:dict")?)
                        .await?
                    {
                        auxiliary.clone()
                    } else {
                        NewDict::default().done()
                    },
                ]),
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
                    &world
                        .look_up("agent.auxiliary_task_config:_SESSION_AUXILIARY")
                        .await?,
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

/// `agent.auxiliary_task_config:authoritative_auxiliary_task`
fn authoritative_auxiliary_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        Ok(
            if world
                .is_instance(
                    &task,
                    &world
                        .look_up("agent.auxiliary_task_config:AuthoritativeAuxiliaryTask")
                        .await?,
                )
                .await?
            {
                task.clone()
            } else {
                call(
                    world,
                    "agent.auxiliary_task_config:AuthoritativeAuxiliaryTask",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = task.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?]),
                )
                .await?
            },
        )
    })
}

/// `agent.auxiliary_task_config:_get_auxiliary_task_config`
fn get_auxiliary_task_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let seen = locals.take("_seen");
        if !world.is_true(&task).await? {
            return Ok(NewDict::default().done());
        }
        let config = call(
            world,
            "agent.auxiliary_task_config:_task_config",
            Args::new([
                call(world, "builtins:str", Args::new([task.clone()])).await?,
                seen.clone(),
            ]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([task.clone(), text("route_authoritative"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&config, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let key = part_4;
                    let value = part_5;
                    if !(!contains(
                        world,
                        &world
                            .look_up("agent.auxiliary_task_config:_AUX_ROUTE_KEYS")
                            .await?,
                        &key,
                    )
                    .await?)
                    {
                        continue;
                    }
                    new_1.put(key.clone(), value.clone());
                }
                new_1.done()
            });
        }
        Ok(config.clone())
    })
}

/// `agent.auxiliary_task_config:_task_config`
fn task_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let seen = locals.take("_seen");
        let mut aux = world
            .call(
                &world
                    .look_up("agent.auxiliary_task_config:_SESSION_AUXILIARY")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if aux.is_none() {
            let mut config = Val::None;
            let mut done_1 = block(async {
                let load_config_readonly = world
                    .look_up("hermes_cli.config:load_config_readonly")
                    .await?;
                config = world
                    .call(&load_config_readonly, "__call__", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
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
            aux = if world
                .is_instance(&config, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &config,
                        "get",
                        Args::new([text("auxiliary"), NewDict::default().done()]),
                    )
                    .await?
            } else {
                NewDict::default().done()
            };
        }
        let mut task_config = if world
            .is_instance(&aux, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &aux,
                    "get",
                    Args::new([task.clone(), NewDict::default().done()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        if !(world
            .is_instance(&task_config, &world.name("builtins:dict")?)
            .await?)
        {
            task_config = NewDict::default().done();
        }
        let mut done_3 = block(async {
let get_plugin_auxiliary_tasks = world.look_up("hermes_cli.plugins:get_plugin_auxiliary_tasks").await?;
let entries = { let new_4 = NewDict::default();
let mut each_5 = Each::of(world, &world.call(&get_plugin_auxiliary_tasks, "__call__", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let e = thing_6;
new_4.put(world.call(&e, "get", Args::new([text("key")])).await?, e.clone());
}
new_4.done() };
let entry = world.call(&entries, "get", Args::new([task.clone()])).await?;
if !entry.is_none() {
let defaults = { let first_7 = world.call(&entry, "get", Args::new([text("defaults")])).await?;
if world.is_true(&first_7).await? { first_7 } else { NewDict::default().done() } };
if world.is_instance(&defaults, &world.name("builtins:dict")?).await? {
let inherit = world.call(&entry, "get", Args::new([text("inherit_from")])).await?;
if world.is_true(&inherit).await? && (contains(world, &seen, &task).await?) {
world.call(&world.look_up("agent.auxiliary_task_config:logger").await?, "warning", Args::new([text("Auxiliary task %r has a circular inherit_from chain — ignoring inheritance"), task.clone()])).await?;
}
if !world.is_true(&inherit).await? || (contains(world, &seen, &task).await?) {
return Ok(Flow::Return({ let new_8 = NewDict::default();
new_8.all(&defaults, world).await?;
new_8.all(&task_config, world).await?;
new_8.done() }));
}
let mut base = call(world, "agent.auxiliary_task_config:_get_auxiliary_task_config", Args::new([inherit.clone(), op(world, Op::Or, &seen, &set(world, vec![task.clone()]).await?).await?])).await?;
if world.is_true(&call(world, "agent.auxiliary_task_config:_core_rooted", Args::new([inherit.clone(), entries.clone()])).await?).await? && !(world.is_true(&call(world, "agent.auxiliary_task_config:_holds_task_override", Args::new([world.call(&entry, "get", Args::new([text("plugin")])).await?])).await?).await?) {
base = { let new_9 = NewDict::default();
let mut each_10 = Each::of(world, &world.call(&base, "items", Args::default()).await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let [part_12, part_13] = unpack(world, &thing_11).await?;
let k = part_12;
let v = part_13;
if !(!contains(world, &world.look_up("agent.auxiliary_task_config:_INHERITED_ROUTE_KEYS").await?, &k).await?) { continue; }
new_9.put(k.clone(), v.clone());
}
new_9.done() };
}
return Ok(Flow::Return(call(world, "agent.auxiliary_task_config:_layer_over_inherited", Args::new([{ let new_14 = NewDict::default();
new_14.all(&base, world).await?;
new_14.all(&defaults, world).await?;
new_14.done() }, task_config.clone()])).await?));
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_15) = &done_3 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("agent.auxiliary_task_config:logger").await?,
                            "debug",
                            Args::new([
                                text("plugin auxiliary task lookup failed for %r"),
                                task.clone(),
                            ])
                            .with("exc_info", error_15.clone()),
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
        Ok(task_config.clone())
    })
}

/// `agent.auxiliary_task_config:_core_rooted`
fn core_rooted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut base = locals.take("base");
        let entries = locals.take("entries");
        let seen = call(world, "builtins:set", Args::default()).await?;
        while (contains(world, &entries, &base).await?) && (!contains(world, &seen, &base).await?) {
            world.call(&seen, "add", Args::new([base.clone()])).await?;
            base = world
                .call(
                    &item(world, &entries, &base).await?,
                    "get",
                    Args::new([text("inherit_from")]),
                )
                .await?;
            if !world.is_true(&base).await? {
                return Ok(Val::Bool(false));
            }
        }
        Ok(Val::Bool(!contains(world, &seen, &base).await?))
    })
}

/// `agent.auxiliary_task_config:_holds_task_override`
fn holds_task_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin_id = locals.take("plugin_id");
        let resolve_trust_policy = world
            .look_up("agent.plugin_llm:_resolve_trust_policy")
            .await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&plugin_id, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                world
                    .get(
                        &world
                            .call(
                                &resolve_trust_policy,
                                "__call__",
                                Args::new([plugin_id.clone()]),
                            )
                            .await?,
                        "allow_task_override",
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `agent.auxiliary_task_config:_layer_over_inherited`
fn layer_over_inherited(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let inherited = locals.take("inherited");
        let user = locals.take("user");
        let provider = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&user, "get", Args::new([text("provider")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let pinned = {
            let first_5 = Val::Bool(
                !contains(world, &Val::tuple([text(""), text("auto")]), &provider).await?,
            );
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let first_3 = call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_4 = world
                                            .call(&user, "get", Args::new([text("model")]))
                                            .await?;
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_2 = world
                                                .call(&user, "get", Args::new([text("base_url")]))
                                                .await?;
                                            if world.is_true(&first_2).await? {
                                                first_2
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?
                    }
                }
            }
        };
        let merged = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &world.call(&inherited, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let k = part_9;
                let v = part_10;
                if !(!(world.is_true(&pinned).await?
                    && (contains(
                        world,
                        &world
                            .look_up("agent.auxiliary_task_config:_AUX_ROUTE_KEYS")
                            .await?,
                        &k,
                    )
                    .await?)))
                {
                    continue;
                }
                new_6.put(k.clone(), v.clone());
            }
            new_6.done()
        };
        let mut each_11 =
            Each::of(world, &world.call(&user, "items", Args::default()).await?).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            let key = part_13;
            let value = part_14;
            if (equal(world, &value, &text("")).await?)
                && !(world.is_true(&pinned).await?
                    && (contains(
                        world,
                        &world
                            .look_up("agent.auxiliary_task_config:_AUX_ROUTE_KEYS")
                            .await?,
                        &key,
                    )
                    .await?))
            {
                continue;
            }
            if (equal(world, &key, &text("provider")).await?) && !world.is_true(&pinned).await? {
                continue;
            }
            put_item(world, &merged, &key, value.clone()).await?;
        }
        Ok(merged.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.auxiliary_task_config:session_auxiliary_scope",
        session_auxiliary_scope
    ),
    code!(
        "agent.auxiliary_task_config:authoritative_auxiliary_task",
        authoritative_auxiliary_task
    ),
    code!(
        "agent.auxiliary_task_config:_get_auxiliary_task_config",
        get_auxiliary_task_config
    ),
    code!("agent.auxiliary_task_config:_task_config", task_config),
    code!("agent.auxiliary_task_config:_core_rooted", core_rooted),
    code!(
        "agent.auxiliary_task_config:_holds_task_override",
        holds_task_override
    ),
    code!(
        "agent.auxiliary_task_config:_layer_over_inherited",
        layer_over_inherited
    ),
];
