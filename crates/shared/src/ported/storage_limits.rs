//! `storage_limits` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `storage_limits:_configured_transcript_limit`
fn configured_transcript_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let fallback = locals.take("fallback");
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            let value = world
                .call(
                    &{
                        let first_2 = world
                            .call(
                                &world
                                    .call(&load_config_readonly, "__call__", Args::default())
                                    .await?,
                                "get",
                                Args::new([text("sessions")]),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if value.is_none() {
                return Ok(Flow::Return(fallback.clone()));
            }
            let limit = call(world, "builtins:int", Args::new([value.clone()])).await?;
            return Ok(Flow::Return(
                if ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                    limit.clone()
                } else {
                    fallback.clone()
                },
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(fallback.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `storage_limits:resolved_max_resume_messages`
fn resolved_max_resume_messages(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "storage_limits:_configured_transcript_limit",
            Args::new([text("max_resume_messages")]),
        )
        .await
    })
}

/// `storage_limits:resolved_max_export_messages`
fn resolved_max_export_messages(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "storage_limits:_configured_transcript_limit",
            Args::new([text("max_export_messages")]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "storage_limits:_configured_transcript_limit",
        configured_transcript_limit
    ),
    code!(
        "storage_limits:resolved_max_resume_messages",
        resolved_max_resume_messages
    ),
    code!(
        "storage_limits:resolved_max_export_messages",
        resolved_max_export_messages
    ),
];
