//! `agent.onboarding` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.onboarding:busy_input_hint_cli`
fn busy_input_hint_cli(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mode = locals.take("mode");
        world
            .call(
                &world
                    .look_up("agent.onboarding:_BUSY_INPUT_HINTS_CLI")
                    .await?,
                "get",
                Args::new([
                    mode.clone(),
                    world
                        .look_up("agent.onboarding:_BUSY_INPUT_HINT_CLI_DEFAULT")
                        .await?,
                ]),
            )
            .await
    })
}

/// `agent.onboarding:tool_progress_hint_cli`
fn tool_progress_hint_cli(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        Ok(text(
            "(tip) That tool ran for a while. Use /verbose to cycle tool-progress display modes (all -> new -> off -> verbose). This tip only shows once.",
        ))
    })
}

/// `agent.onboarding:openclaw_residue_hint_cli`
fn openclaw_residue_hint_cli(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        Ok(text(
            "A legacy OpenClaw directory was detected at ~/.openclaw/.\nTo port your config, memory, and skills over to Hermes, run `hermes import-agent openclaw` (from the agent-importers plugin: `hermes plugins install agent-importers`).\nIf you've already migrated and want to archive the old directory, run `hermes claw cleanup` (renames it to ~/.openclaw.pre-migration — OpenClaw will stop working after this).\nThis tip only shows once.",
        ))
    })
}

/// `agent.onboarding:detect_openclaw_residue`
fn detect_openclaw_residue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &{
                                let first_2 = home.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    world
                                        .call(
                                            &world.look_up("agent.onboarding:Path").await?,
                                            "home",
                                            Args::default(),
                                        )
                                        .await?
                                }
                            },
                            &text(".openclaw"),
                        )
                        .await?,
                        "is_dir",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `agent.onboarding:_onboarding_section`
fn onboarding_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let onboarding = if world
            .is_instance(&config, &world.look_up("agent.onboarding:Mapping").await?)
            .await?
        {
            world
                .call(&config, "get", Args::new([text("onboarding")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(
                    &onboarding,
                    &world.look_up("agent.onboarding:Mapping").await?,
                )
                .await?
            {
                onboarding.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.onboarding:busy_input_hint_cli", busy_input_hint_cli),
    code!(
        "agent.onboarding:tool_progress_hint_cli",
        tool_progress_hint_cli
    ),
    code!(
        "agent.onboarding:openclaw_residue_hint_cli",
        openclaw_residue_hint_cli
    ),
    code!(
        "agent.onboarding:detect_openclaw_residue",
        detect_openclaw_residue
    ),
    code!("agent.onboarding:_onboarding_section", onboarding_section),
];
