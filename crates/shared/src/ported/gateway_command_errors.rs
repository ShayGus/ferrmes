//! `hermes_cli.gateway_command_errors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_command_errors:SystemctlUnavailableError.__init__`
fn systemctl_unavailable_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value(
                            "hermes_cli.gateway_command_errors:SystemctlUnavailableError",
                        ),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("systemctl is not available on this system")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_command_errors:_verb_for`
fn verb_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let cmd = if world
            .is_instance(
                &world.get(&exc, "cmd").await?,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            world.get(&exc, "cmd").await?
        } else {
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&exc, "cmd").await?]),
                    )
                    .await?,
                    "split",
                    Args::default(),
                )
                .await?
        };
        let mut each_1 = Each::of(world, &cmd).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let token = thing_2;
            if contains(
                world,
                &Val::tuple([text("start"), text("stop"), text("restart")]),
                &token,
            )
            .await?
            {
                return Ok(token.clone());
            }
        }
        Ok(text("start"))
    })
}

/// `hermes_cli.gateway_command_errors:explain_service_failure`
fn explain_service_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if world
            .is_instance(
                &exc,
                &world
                    .look_up("hermes_cli.gateway_command_errors:SystemctlUnavailableError")
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "builtins:list",
                Args::new([world
                    .look_up("hermes_cli.gateway_command_errors:_NO_SYSTEMCTL_LINES")
                    .await?]),
            )
            .await;
        }
        if world
            .is_instance(&exc, &world.look_up("subprocess:CalledProcessError").await?)
            .await?
        {
            let lines = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_command_errors:_SYSTEMCTL_FAILED_LINES")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let line = thing_3;
                    all_1.push(
                        world
                            .call(
                                &line,
                                "format",
                                Args::default()
                                    .with(
                                        "verb",
                                        call(
                                            world,
                                            "hermes_cli.gateway_command_errors:_verb_for",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                    )
                                    .with(
                                        "journal",
                                        world
                                            .look_up(
                                                "hermes_cli.gateway_command_errors:_JOURNAL_HINT",
                                            )
                                            .await?,
                                    ),
                            )
                            .await?,
                    );
                }
                all_1
            });
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("Details: ");
                        shown_4 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            return Ok(lines.clone());
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_command_errors:SystemctlUnavailableError.__init__",
        systemctl_unavailable_error_init
    ),
    code!("hermes_cli.gateway_command_errors:_verb_for", verb_for),
    code!(
        "hermes_cli.gateway_command_errors:explain_service_failure",
        explain_service_failure
    ),
];
