//! `agent.interpreter_shutdown` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.interpreter_shutdown:interpreter_shutting_down`
fn interpreter_shutting_down(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if world
            .is_true(&call(world, "sys:is_finalizing", Args::default()).await?)
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !exc.is_none()
                && (contains(
                    world,
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &text("cannot schedule new futures"),
                )
                .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.interpreter_shutdown:interpreter_shutting_down",
    interpreter_shutting_down
)];
