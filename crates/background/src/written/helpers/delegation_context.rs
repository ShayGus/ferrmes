//! `agent.delegation_context` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.delegation_context:is_delegated_child_context`
fn is_delegated_child_context(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("agent.delegation_context:_DELEGATED_CHILD_CONTEXT")
                        .await?,
                    "get",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.delegation_context:is_dispatcher_owned_worker_context`
fn is_dispatcher_owned_worker_context(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "agent.delegation_context:is_delegated_child_process_context",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up(
                                        "agent.delegation_context:_NON_DISPATCHER_OWNED_CONTEXT",
                                    )
                                    .await?,
                                "get",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?),
        ))
    })
}

/// `agent.delegation_context:explicit_board_intent_is_pinned`
fn explicit_board_intent_is_pinned(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("agent.delegation_context:_DELEGATED_CHILD_CONTEXT")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([world
                        .look_up("agent.delegation_context:DELEGATED_CHILD_ENV_MARKER")
                        .await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &{
                        let first_1 = call(
                            world,
                            "os:environ.get",
                            Args::new([text("HERMES_KANBAN_TASK")]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.delegation_context:owned_kanban_task`
fn owned_kanban_task(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.delegation_context:is_dispatcher_owned_worker_context",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_KANBAN_TASK")]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `agent.delegation_context:is_delegated_child_process_context`
fn is_delegated_child_process_context(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &world
                            .look_up("agent.delegation_context:_DELEGATED_CHILD_CONTEXT")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "os:environ.get",
                        Args::new([world
                            .look_up("agent.delegation_context:DELEGATED_CHILD_ENV_MARKER")
                            .await?]),
                    )
                    .await?]),
                )
                .await?
            }
        })
    })
}

/// `agent.delegation_context:_fenced_kanban_root`
fn fenced_kanban_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let kanban_home = world.look_up("hermes_cli.kanban_db:kanban_home").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&kanban_home, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("1")));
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

/// `agent.delegation_context:scrub_kanban_env`
fn scrub_kanban_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let cleaned = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&env, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(!contains(
                    world,
                    &world
                        .look_up("agent.delegation_context:KANBAN_ENV_KEYS")
                        .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        };
        if equal(
            world,
            &world
                .call(&cleaned, "get", Args::new([text("HERMES_SESSION_SOURCE")]))
                .await?,
            &text("kanban"),
        )
        .await?
        {
            remove_item(world, &cleaned, &text("HERMES_SESSION_SOURCE")).await?;
        }
        let inherited = call(
            world,
            "builtins:str",
            Args::new([{
                let first_6 = world
                    .call(
                        &env,
                        "get",
                        Args::new([world
                            .look_up("agent.delegation_context:DELEGATED_CHILD_ENV_MARKER")
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let new_7 =
            if world.is_true(&inherited).await? && (!equal(world, &inherited, &text("1")).await?) {
                inherited.clone()
            } else {
                call(
                    world,
                    "agent.delegation_context:_fenced_kanban_root",
                    Args::default(),
                )
                .await?
            };
        put_item(
            world,
            &cleaned,
            &world
                .look_up("agent.delegation_context:DELEGATED_CHILD_ENV_MARKER")
                .await?,
            new_7,
        )
        .await?;
        Ok(cleaned.clone())
    })
}

/// `agent.delegation_context:kanban_path_is_fenced`
fn kanban_path_is_fenced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("agent.delegation_context:_DELEGATED_CHILD_CONTEXT")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let marker = call(
            world,
            "os:environ.get",
            Args::new([
                world
                    .look_up("agent.delegation_context:DELEGATED_CHILD_ENV_MARKER")
                    .await?,
                text(""),
            ]),
        )
        .await?;
        if !world.is_true(&marker).await? {
            return Ok(Val::Bool(false));
        }
        if equal(world, &marker, &text("1")).await? {
            return Ok(Val::Bool(true));
        }
        let path_2 = world.look_up("pathlib:Path").await?;
        let target = world
            .call(
                &world
                    .call(
                        &world
                            .call(&path_2, "__call__", Args::new([path.clone()]))
                            .await?,
                        "expanduser",
                        Args::default(),
                    )
                    .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let pinned = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_KANBAN_DB"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&pinned).await?
            && (equal(
                world,
                &target,
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(&path_2, "__call__", Args::new([pinned.clone()]))
                                    .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            world
                .call(
                    &target,
                    "relative_to",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(&path_2, "__call__", Args::new([marker.clone()]))
                                        .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `agent.delegation_context:delegated_child_subprocess_env`
fn delegated_child_subprocess_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.delegation_context:is_delegated_child_process_context",
                    Args::default(),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_KANBAN_TASK")]),
                    )
                    .await?,
                )
                .await?
            || (world.is_true(&env).await?
                && (world
                    .is_true(
                        &world
                            .call(&env, "get", Args::new([text("HERMES_KANBAN_TASK")]))
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &env,
                                    "get",
                                    Args::new([world
                                        .look_up(
                                            "agent.delegation_context:DELEGATED_CHILD_ENV_MARKER",
                                        )
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)))
        {
            return Ok(if env.is_none() {
                Val::None
            } else {
                call(world, "builtins:dict", Args::new([env.clone()])).await?
            });
        }
        call(
            world,
            "agent.delegation_context:scrub_kanban_env",
            Args::new([if env.is_none() {
                world.look_up("os:environ").await?
            } else {
                env.clone()
            }]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.delegation_context:is_delegated_child_context",
        is_delegated_child_context
    ),
    code!(
        "agent.delegation_context:is_dispatcher_owned_worker_context",
        is_dispatcher_owned_worker_context
    ),
    code!(
        "agent.delegation_context:explicit_board_intent_is_pinned",
        explicit_board_intent_is_pinned
    ),
    code!(
        "agent.delegation_context:owned_kanban_task",
        owned_kanban_task
    ),
    code!(
        "agent.delegation_context:is_delegated_child_process_context",
        is_delegated_child_process_context
    ),
    code!(
        "agent.delegation_context:_fenced_kanban_root",
        fenced_kanban_root
    ),
    code!(
        "agent.delegation_context:scrub_kanban_env",
        scrub_kanban_env
    ),
    code!(
        "agent.delegation_context:kanban_path_is_fenced",
        kanban_path_is_fenced
    ),
    code!(
        "agent.delegation_context:delegated_child_subprocess_env",
        delegated_child_subprocess_env
    ),
];
