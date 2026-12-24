//! `gateway.session_vault_prompt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_vault_prompt:release_unlocks`
fn release_unlocks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let mut done_1 = block(async {
            let unlock = world.look_up("agent.vault_backends.unlock").await?;
            world
                .call(&unlock, "release_session", Args::new([session_id.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_vault_prompt:logger").await?,
                            "debug",
                            Args::new([text("vault manager lock on session close failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.session_vault_prompt:release_unlocks",
    release_unlocks
)];
