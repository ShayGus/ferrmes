//! `cron.jobs_tristate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_tristate:normalize_catch_up`
fn normalize_catch_up(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none()
            || world
                .is_instance(&value, &world.name("builtins:bool")?)
                .await?
        {
            return Ok(value.clone());
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([text(
                    "catch_up must be true, false, or null (use the default).",
                )]),
            )
            .await?,
        )
        .await);
    })
}

/// `cron.jobs_tristate:normalize_wrap_response`
fn normalize_wrap_response(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none()
            || world
                .is_instance(&value, &world.name("builtins:bool")?)
                .await?
        {
            return Ok(value.clone());
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([text(
                    "wrap_response must be true, false, or null (inherit cron.wrap_response).",
                )]),
            )
            .await?,
        )
        .await);
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.jobs_tristate:normalize_catch_up", normalize_catch_up),
    code!(
        "cron.jobs_tristate:normalize_wrap_response",
        normalize_wrap_response
    ),
];
