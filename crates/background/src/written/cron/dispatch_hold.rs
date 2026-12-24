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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!("cron.dispatch_hold:read", read)];
