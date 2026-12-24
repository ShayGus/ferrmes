//! `hermes_cli.config_issues` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_issues:_issue`
fn issue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let issues = locals.take("issues");
        let severity = locals.take("severity");
        let message = locals.take("message");
        let hint = locals.take("hint");
        world
            .call(
                &issues,
                "append",
                Args::new([call(
                    world,
                    "hermes_cli.config_issues:ConfigIssue",
                    Args::new([severity.clone(), message.clone(), hint.clone()]),
                )
                .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!("hermes_cli.config_issues:_issue", issue)];
