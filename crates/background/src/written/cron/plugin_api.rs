//! `cron.plugin_api` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.plugin_api:__getattr__`
fn getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if equal(world, &name, &text("CronSchedulerRegistrationError")).await? {
            let cronschedulerregistrationerror = world
                .look_up("cron.scheduler:CronSchedulerRegistrationError")
                .await?;
            return Ok(cronschedulerregistrationerror.clone());
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:AttributeError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("module ");
                    shown_1 += &shown(world, &text("cron.plugin_api"), 'r', "").await?;
                    shown_1.push_str(" has no attribute ");
                    shown_1 += &shown(world, &name, 'r', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

pub(super) static NAMES: Names = &[code!("cron.plugin_api:__getattr__", getattr)];
