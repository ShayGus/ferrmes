//! `agent.oneshot_footprint` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.oneshot_footprint:is_single_query_session`
fn is_single_query_session(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut active_policy = Val::None;
        let mut done_1 = block(async {
            active_policy = world
                .look_up("gateway.session_policy:active_policy")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                let policy = world
                    .call(&active_policy, "__call__", Args::default())
                    .await?;
                if !policy.is_none() {
                    return Ok(Flow::Return(Val::Bool(
                        equal(
                            world,
                            &world.get(&policy, "source").await?,
                            &text("oneshot"),
                        )
                        .await?,
                    )));
                }
                Ok(Flow::Next)
            })
            .await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut get_session_env = Val::None;
        let mut done_3 = block(async {
            get_session_env = world
                .look_up("gateway.session_context:get_session_env")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    let os = world.look_up("os").await?;
                    get_session_env = world.get(&os, "environ.get").await?;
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
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = world
                            .call(
                                &get_session_env,
                                "__call__",
                                Args::new([text("HERMES_SINGLE_QUERY_SESSION"), text("")]),
                            )
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                &text("1"),
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.oneshot_footprint:is_single_query_session",
    is_single_query_session
)];
