//! `tui_gateway.ws_legacy_fallback` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `tui_gateway.ws_legacy_fallback:legacy_fallback_allowed`
fn legacy_fallback_allowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let actor = locals.take("actor");
        let method = locals.take("method");
        let purpose_capabilities = world
            .look_up("gateway.runtime_bootstrap:_PURPOSE_CAPABILITIES")
            .await?;
        if contains(
            world,
            &world
                .look_up("tui_gateway.ws_legacy_fallback:_PROCESS_GLOBAL")
                .await?,
            &method,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &method,
                        "startswith",
                        Args::new([world
                            .look_up("tui_gateway.ws_legacy_fallback:_SESSION_NAMESPACES")
                            .await?]),
                    )
                    .await?,
            )
            .await?
            && (!contains(
                world,
                &world
                    .look_up("tui_gateway.ws_legacy_fallback:_SESSION_FALLBACK_ALLOWED")
                    .await?,
                &method,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &item(world, &purpose_capabilities, &text("interactive")).await?,
                &call(
                    world,
                    "builtins:frozenset",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "builtins:getattr",
                            Args::new([actor.clone(), text("capabilities"), Val::tuple([])]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::tuple([])
                        }
                    }]),
                )
                .await?,
                std::cmp::Ordering::is_le,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[code!(
    "tui_gateway.ws_legacy_fallback:legacy_fallback_allowed",
    legacy_fallback_allowed
)];
