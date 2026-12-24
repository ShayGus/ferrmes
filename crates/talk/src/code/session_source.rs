//! `agent.session_source` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.session_source:create_surface`
fn create_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        Ok(if equal(world, &source, &text("desktop")).await? {
            text("gui")
        } else {
            source.clone()
        })
    })
}

/// `agent.session_source:session_source_for`
fn session_source_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let mut source = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "agent.session_source:get_session_env",
                            Args::new([text("HERMES_SESSION_SOURCE"), text("")]),
                        )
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
            .await?;
        let single_query = Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "agent.session_source:get_session_env",
                    Args::new([text("HERMES_SINGLE_QUERY_SESSION"), text("")]),
                )
                .await?,
                &text("1"),
            )
            .await?,
        );
        let explicit = Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "agent.session_source:get_session_env",
                    Args::new([text("HERMES_SESSION_SOURCE_EXPLICIT"), text("")]),
                )
                .await?,
                &text("1"),
            )
            .await?,
        );
        if world.is_true(&single_query).await?
            && !world.is_true(&explicit).await?
            && (contains(
                world,
                &world
                    .look_up("agent.session_source:UI_TRANSPORT_SOURCES")
                    .await?,
                &source,
            )
            .await?)
        {
            source = text("");
        }
        if world.is_true(&single_query).await?
            && !world.is_true(&source).await?
            && (equal(
                world,
                &{
                    let first_2 = platform.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("cli")
                    }
                },
                &text("cli"),
            )
            .await?)
        {
            return world.look_up("agent.session_source:ONESHOT_SOURCE").await;
        }
        Ok({
            let first_4 = source.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_3 = platform.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("cli")
                    }
                }
            }
        })
    })
}

/// `agent.session_source:turn_daybreak_surface`
fn turn_daybreak_surface(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_active_subagent_parent = world
            .look_up("agent.subagent_lifecycle:get_active_subagent_parent")
            .await?;
        let verdict = call(
            world,
            "builtins:getattr",
            Args::new([
                world
                    .call(&get_active_subagent_parent, "__call__", Args::default())
                    .await?,
                text("daybreak_surface"),
                Val::None,
            ]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&verdict, &world.name("builtins:bool")?)
                .await?
            {
                verdict.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.session_source:is_attended`
fn is_attended(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let platform = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("platform"), Val::None]),
        )
        .await?;
        if !world.is_true(&platform).await? || (equal(world, &platform, &text("subagent")).await?) {
            return Ok(Val::Bool(false));
        }
        let finite_turn_required = world
            .look_up("gateway.session_finite:finite_turn_required")
            .await?;
        if matches!(
            world
                .call(&finite_turn_required, "__call__", Args::default())
                .await?,
            Val::Bool(true)
        ) {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("agent.session_source:ATTENDED_SOURCES")
                    .await?,
                &call(
                    world,
                    "agent.session_source:session_source_for",
                    Args::new([platform.clone()]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.session_source:create_surface", create_surface),
    code!(
        "agent.session_source:session_source_for",
        session_source_for
    ),
    code!(
        "agent.session_source:turn_daybreak_surface",
        turn_daybreak_surface
    ),
    code!("agent.session_source:is_attended", is_attended),
];
