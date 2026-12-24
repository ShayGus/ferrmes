//! `hermes_cli.steward` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.steward:steward_update_message`
fn steward_update_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let steward = locals.take("steward");
        let message = world
            .call(
                &world
                    .look_up("hermes_cli.steward:STEWARD_UPDATE_MESSAGES")
                    .await?,
                "get",
                Args::new([steward.clone()]),
            )
            .await?;
        if !message.is_none() {
            return Ok(message.clone());
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.steward:_STEWARD_UPDATE_FALLBACK")
                    .await?,
                "format",
                Args::default().with("steward", steward.clone()),
            )
            .await
    })
}

/// `hermes_cli.steward:steward_uninstall_message`
fn steward_uninstall_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let steward = locals.take("steward");
        let platform = locals.take("platform");
        if equal(
            world,
            &steward,
            &world.look_up("hermes_cli.steward:STEWARD_DESKTOP").await?,
        )
        .await?
        {
            let key = if !platform.is_none() {
                platform.clone()
            } else {
                world.look_up("sys:platform").await?
            };
            return world
                .call(
                    &world
                        .look_up("hermes_cli.steward:_STEWARD_DESKTOP_UNINSTALL_BY_PLATFORM")
                        .await?,
                    "get",
                    Args::new([
                        key.clone(),
                        world
                            .look_up("hermes_cli.steward:_STEWARD_DESKTOP_UNINSTALL_DEFAULT")
                            .await?,
                    ]),
                )
                .await;
        }
        let message = world
            .call(
                &world
                    .look_up("hermes_cli.steward:_STEWARD_UNINSTALL_MESSAGES")
                    .await?,
                "get",
                Args::new([steward.clone()]),
            )
            .await?;
        if !message.is_none() {
            return Ok(message.clone());
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.steward:_STEWARD_UNINSTALL_FALLBACK")
                    .await?,
                "format",
                Args::default().with("steward", steward.clone()),
            )
            .await
    })
}

/// `hermes_cli.steward:classify_install`
fn classify_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let steward = call(
            world,
            "hermes_cli.steward:sealed_steward",
            Args::new([project_root.clone()]),
        )
        .await?;
        if steward.is_none() {
            return Ok(Val::tuple([text("git"), Val::Bool(true)]));
        }
        Ok(Val::tuple([steward.clone(), Val::Bool(false)]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.steward:steward_update_message",
        steward_update_message
    ),
    code!(
        "hermes_cli.steward:steward_uninstall_message",
        steward_uninstall_message
    ),
    code!("hermes_cli.steward:classify_install", classify_install),
];
