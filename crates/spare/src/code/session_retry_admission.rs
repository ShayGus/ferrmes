//! `gateway.session_retry_admission` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_retry_admission:take`
fn take(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let store = locals.take("store");
        let rewrite = world
            .call(
                &world
                    .look_up("gateway.session_retry_admission:_bound")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if rewrite.is_none()
            || world.is_true(&world.get(&rewrite, "taken").await?).await?
            || (!is_same(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("source"), Val::None]),
                )
                .await?,
                &world.get(&rewrite, "source").await?,
            ))
            || (!is_same(&world.get(&rewrite, "store").await?, &store))
        {
            return Ok(Val::None);
        }
        world.set(&rewrite, "taken", Val::Bool(true)).await?;
        Ok(rewrite.clone())
    })
}

pub(super) static NAMES: Names = &[code!("gateway.session_retry_admission:take", take)];
