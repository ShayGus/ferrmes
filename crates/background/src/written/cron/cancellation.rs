//! `cron.cancellation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.cancellation:CancelRequest.set`
fn cancel_request_set(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "builtins:NotImplementedError",
                Args::new([text(
                    "a cancel request is set by the requesting process, not the run",
                )]),
            )
            .await?,
        )
        .await);
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.cancellation:CancelRequest.set",
    cancel_request_set
)];
