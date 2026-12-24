//! `plugins.platforms.telegram.telegram_context` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_context:group_trigger_text`
fn group_trigger_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let message = locals.take("message");
        let text_ = locals.take("text");
        if world
            .is_true(
                &world
                    .call(&adapter, "_is_group_chat", Args::new([message.clone()]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "plugins.platforms.telegram.telegram_context:mentions_other_participants",
                        Args::new([adapter.clone(), message.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text_.clone());
        }
        world
            .call(
                &adapter,
                "_clean_bot_trigger_text",
                Args::new([text_.clone()]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_context:group_trigger_text",
    group_trigger_text
)];
