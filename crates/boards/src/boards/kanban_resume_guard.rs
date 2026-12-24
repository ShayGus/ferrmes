//! `hermes_cli.kanban_resume_guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_resume_guard:_dispatcher_owned_run`
fn dispatcher_owned_run(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut get_session_env = Val::None;
        let mut done_1 = block(async {
            get_session_env = world
                .look_up("gateway.session_context:get_session_env")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    get_session_env = world.look_up("os:environ.get").await?;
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
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 = world
                                .call(
                                    &get_session_env,
                                    "__call__",
                                    Args::new([text("HERMES_KANBAN_TASK"), text("")]),
                                )
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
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
        .await
    })
}

/// `hermes_cli.kanban_resume_guard:kanban_resume_refusal`
fn kanban_resume_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let persistence = locals.take("persistence");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_resume_guard:_dispatcher_owned_run",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let probe = if persistence.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([db.clone(), text("is_kanban_owned_session"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        if persistence.is_none() && probe.is_none() {
            return Ok(Val::None);
        }
        let mut owned = Val::None;
        let mut done_1 = block(async {
            owned = if !probe.is_none() {
                world
                    .call(&probe, "__call__", Args::new([session_id.clone()]))
                    .await?
            } else {
                world
                    .call(
                        &world.get(&persistence, "sessions").await?,
                        "is_kanban_owned",
                        Args::new([session_id.clone()]),
                    )
                    .await?
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_resume_guard:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("kanban resume probe failed for %s (proceeding unclassified)"),
                                session_id.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        if !matches!(owned.clone(), Val::Bool(true)) {
            return Ok(Val::None);
        }
        let t = world.look_up("agent.i18n:t").await?;
        world
            .call(
                &t,
                "__call__",
                Args::new([text("cli.resume.kanban_owned")]).with("session_id", session_id.clone()),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_resume_guard:_dispatcher_owned_run",
        dispatcher_owned_run
    ),
    code!(
        "hermes_cli.kanban_resume_guard:kanban_resume_refusal",
        kanban_resume_refusal
    ),
];
