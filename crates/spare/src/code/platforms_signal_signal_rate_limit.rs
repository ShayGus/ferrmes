//! `plugins.platforms.signal.signal_rate_limit` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.signal.signal_rate_limit:_extract_retry_after_seconds`
fn extract_retry_after_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let err = locals.take("err");
        if world
            .is_instance(&err, &world.name("builtins:dict")?)
            .await?
        {
            let results = {
                let first_1 = world
                    .call(
                        &{
                            let first_2 = world
                                .call(
                                    &{
                                        let first_3 = world
                                            .call(&err, "get", Args::new([text("data")]))
                                            .await?;
                                        if world.is_true(&first_3).await? {
                                            first_3
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("response")]),
                                )
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("results")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            };
            let mut candidates = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &results).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let r = thing_6;
                    if !(world.is_instance(&r, &world.name("builtins:dict")?).await?
                        && world
                            .is_true(
                                &world
                                    .call(&r, "get", Args::new([text("retryAfterSeconds")]))
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_4.push(
                        call(
                            world,
                            "plugins.platforms.signal.signal_rate_limit:parse_retry_after_seconds",
                            Args::new([world
                                .call(&r, "get", Args::new([text("retryAfterSeconds")]))
                                .await?]),
                        )
                        .await?,
                    );
                }
                all_4
            });
            if world
                .is_true(&{
                    candidates = list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &candidates).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let c = thing_9;
                            if !!c.is_none() {
                                continue;
                            }
                            all_7.push(c.clone());
                        }
                        all_7
                    });
                    candidates.clone()
                })
                .await?
            {
                return call(world, "builtins:max", Args::new([candidates.clone()])).await;
            }
        }
        let match_ = world
            .call(
                &world
                    .look_up("plugins.platforms.signal.signal_rate_limit:_RETRY_AFTER_RE")
                    .await?,
                "search",
                Args::new([call(
                    world,
                    "plugins.platforms.signal.signal_rate_limit:_error_message",
                    Args::new([err.clone()]),
                )
                .await?]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            call(
                world,
                "plugins.platforms.signal.signal_rate_limit:parse_retry_after_seconds",
                Args::new([world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.signal.signal_rate_limit:_extract_retry_after_seconds",
    extract_retry_after_seconds
)];
