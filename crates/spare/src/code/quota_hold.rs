//! `cron.quota_hold` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.quota_hold:hold_notice`
fn hold_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let hold_seconds = locals.take("hold_seconds");
        if !world.is_true(&hold_seconds).await?
            || (!contains(
                world,
                &set(world, vec![text("cron"), text("interval")]).await?,
                &world
                    .call(
                        &{
                            let first_1 = world
                                .call(&job, "get", Args::new([text("schedule")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("kind")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        let window_end = call(
            world,
            "cron.quota_hold:_window_end",
            Args::new([hold_seconds.clone()]),
        )
        .await?;
        let hours = op(
            world,
            Op::Div,
            &call(world, "builtins:float", Args::new([hold_seconds.clone()])).await?,
            &Val::Float(3600.0),
        )
        .await?;
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("\nThe provider's usage window is closed for about ");
            shown_2 += &shown(world, &hours, ' ', ".1f").await?;
            shown_2.push_str("h. This job is held through ");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "cron.quota_hold:safe_strftime",
                    Args::new([window_end.clone(), text("%Y-%m-%d %H:%M %Z")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(" and resumes at the first safe opportunity afterwards; no further alerts are sent while the provider is unavailable.");
            Val::from(shown_2)
        })
    })
}

pub(super) static NAMES: Names = &[code!("cron.quota_hold:hold_notice", hold_notice)];
