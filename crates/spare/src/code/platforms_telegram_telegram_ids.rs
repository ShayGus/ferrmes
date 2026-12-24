//! `plugins.platforms.telegram.telegram_ids` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_ids:normalize_telegram_chat_id`
fn normalize_telegram_chat_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_id = locals.take("chat_id");
        let chat_id_str = world
            .call(
                &call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:int", Args::new([chat_id_str.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(chat_id_str.clone()));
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
    "plugins.platforms.telegram.telegram_ids:normalize_telegram_chat_id",
    normalize_telegram_chat_id
)];
