//! `plugins.platforms.telegram.telegram_send_errors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_send_errors:rich_failure_result`
fn rich_failure_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let safe_error = locals.take("safe_error");
        let fields = locals.take("fields");
        let result = call(
            world,
            "plugins.platforms.telegram.telegram_send_errors:maybe_delivered_result",
            Args::new([error.clone(), safe_error.clone()])
                .all_named(&fields, world)
                .await?,
        )
        .await?;
        if contains(
            world,
            &Val::tuple([
                world
                    .look_up("plugins.platforms.telegram.telegram_send_errors:UNSENT")
                    .await?,
                world
                    .look_up("plugins.platforms.telegram.telegram_send_errors:FLOOD")
                    .await?,
            ]),
            &call(
                world,
                "plugins.platforms.telegram.telegram_send_errors:send_error_kind",
                Args::new([error.clone()]),
            )
            .await?,
        )
        .await?
        {
            world
                .set(&result, "raw_response", {
                    let new_1 = NewDict::default();
                    new_1
                        .all(
                            &{
                                let first_2 = world.get(&result, "raw_response").await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            world,
                        )
                        .await?;
                    new_1.put(text("never_sent"), Val::Bool(true));
                    new_1.done()
                })
                .await?;
        }
        Ok(result.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_send_errors:rich_failure_result",
    rich_failure_result
)];
