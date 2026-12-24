//! `session_rules.surfaces` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.surfaces:created_surface`
fn created_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        if contains(
            world,
            &world
                .look_up("session_rules.surfaces:_NOT_A_SURFACE")
                .await?,
            &label,
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok(
            if contains(
                world,
                &world
                    .look_up("session_rules.surfaces:STORED_AS_LOCAL")
                    .await?,
                &label,
            )
            .await?
            {
                item(
                    world,
                    &world.look_up("session_rules.surfaces:SURFACES").await?,
                    &label,
                )
                .await?
            } else {
                label.clone()
            },
        )
    })
}

pub(super) static NAMES: Names = &[code!(
    "session_rules.surfaces:created_surface",
    created_surface
)];
