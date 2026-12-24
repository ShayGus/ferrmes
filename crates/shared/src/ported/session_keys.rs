//! `session_keys` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_keys:profile_from_session_key`
fn profile_from_session_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        let parts = world
            .call(
                &call(world, "builtins:str", Args::new([session_key.clone()])).await?,
                "split",
                Args::new([text(":")]),
            )
            .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &text("agent"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "session_keys:profile_from_session_key_namespace",
            Args::new([{
                let first_1 = item(world, &parts, &Val::Int(1)).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("main")
                }
            }]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "session_keys:profile_from_session_key",
    profile_from_session_key
)];
