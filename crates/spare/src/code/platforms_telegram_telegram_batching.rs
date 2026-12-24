//! `plugins.platforms.telegram.telegram_batching` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_batching:pad_inline_flags`
fn pad_inline_flags(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let flags = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("media_text_inlined"), list(vec![])]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        op(
            world,
            Op::Add,
            &flags,
            &op(
                world,
                Op::Mul,
                &list(vec![Val::None]),
                &op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&event, "media_urls").await?]),
                    )
                    .await?,
                    &call(world, "builtins:len", Args::new([flags.clone()])).await?,
                )
                .await?,
            )
            .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_batching:pad_inline_flags",
    pad_inline_flags
)];
