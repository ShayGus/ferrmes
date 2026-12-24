//! `cron.incidents` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.incidents:_db_path`
fn db_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .get(
                        &world.look_up("cron.incidents:_executions").await?,
                        "EXECUTIONS_FILE",
                    )
                    .await?,
                world.look_up("cron.incidents:EXECUTIONS_FILE").await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let override_ = thing_2;
            if !override_.is_none() {
                return call(world, "cron.incidents:Path", Args::new([override_.clone()])).await;
            }
        }
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &call(world, "cron.incidents:get_hermes_home", Args::default()).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &text("cron"),
            )
            .await?,
            &text("executions.db"),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!("cron.incidents:_db_path", db_path)];
