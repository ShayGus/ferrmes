//! `plugins.platforms.telegram.telegram_dm_topic_send` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_dm_topic_send:topic_gone`
fn topic_gone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_id = locals.take("chat_id");
        let error = locals.take("error");
        let markers = if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.telegram.telegram_dm_topic_send:private_chat",
                    Args::new([chat_id.clone()]),
                )
                .await?,
            )
            .await?
        {
            Val::tuple([
                text("thread not found"),
                text("topic_deleted"),
                text("topic not found"),
                text("direct_messages_topic"),
            ])
        } else {
            Val::tuple([text("thread not found")])
        };
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &markers).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let m = thing_4;
                if (contains(
                    world,
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([error.clone()])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &m,
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_dm_topic_send:topic_gone",
    topic_gone
)];
