//! `cron.dispatch_hold` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.dispatch_hold:read`
fn read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        let mut done_1 = block(async {
            let data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "cron.dispatch_hold:Path",
                                Args::new([cron_dir.clone()]),
                            )
                            .await?,
                            &world.look_up("cron.dispatch_hold:_FILE").await?,
                        )
                        .await?,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            return Ok(Flow::Return({
                let new_2 = NewDict::default();
                new_2.put(
                    text("since"),
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &data, &text("since")).await?]),
                    )
                    .await?,
                );
                new_2.put(
                    text("last"),
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &data, &text("last")).await?]),
                    )
                    .await?,
                );
                new_2.done()
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:KeyError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.dispatch_hold:grace_starts_at`
fn grace_starts_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        let due_at = locals.take("due_at");
        let grace = locals.take("grace");
        let held = call(
            world,
            "cron.dispatch_hold:read",
            Args::new([cron_dir.clone()]),
        )
        .await?;
        if world.is_true(&held).await?
            && ('compare: {
                let side_3 = op(
                    world,
                    Op::Sub,
                    &item(world, &held, &text("since")).await?,
                    &grace,
                )
                .await?;
                let side_1 = due_at.clone();
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = op(
                    world,
                    Op::Add,
                    &item(world, &held, &text("last")).await?,
                    &world
                        .look_up("cron.dispatch_hold:TICK_SLACK_SECONDS")
                        .await?,
                )
                .await?;
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
            && (ordered(
                world,
                &due_at,
                &op(
                    world,
                    Op::Sub,
                    &item(world, &held, &text("last")).await?,
                    &world
                        .look_up("cron.dispatch_hold:MAX_EXTENSION_SECONDS")
                        .await?,
                )
                .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return call(
                world,
                "builtins:max",
                Args::new([
                    due_at.clone(),
                    op(
                        world,
                        Op::Add,
                        &item(world, &held, &text("last")).await?,
                        &world
                            .look_up("cron.dispatch_hold:TICK_SLACK_SECONDS")
                            .await?,
                    )
                    .await?,
                ]),
            )
            .await;
        }
        Ok(due_at.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.dispatch_hold:read", read),
    code!("cron.dispatch_hold:grace_starts_at", grace_starts_at),
];
