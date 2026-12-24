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
        "agent.delegation_context:owned_kanban_task",
        owned_kanban_task
    ),
    code!(
        "agent.delegation_context:is_delegated_child_process_context",
        is_delegated_child_process_context
    ),
];
