//! `hermes_cli.approval_mode` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.approval_mode:_effective_mode`
fn effective_mode(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_approval_mode = world.look_up("approval.context:_get_approval_mode").await?;
        world
            .call(&get_approval_mode, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.approval_mode:run_approval_mode_command`
fn run_approval_mode_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let requested_mode = locals.take("requested_mode");
        let current = call(
            world,
            "hermes_cli.approval_mode:_effective_mode",
            Args::default(),
        )
        .await?;
        let requested = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = requested_mode.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&requested).await? {
            return call(
                world,
                "hermes_cli.approval_mode:ApprovalModeResult",
                Args::new([Val::Bool(true), current.clone(), Val::Bool(false), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("Approval mode: ");
                    shown_2 += &shown(world, &current, ' ', "").await?;
                    shown_2.push_str(" (persistent profile setting).");
                    Val::from(shown_2)
                }]),
            )
            .await;
        }
        if !contains(
            world,
            &world
                .look_up("hermes_cli.approval_mode:VALID_APPROVAL_MODES")
                .await?,
            &requested,
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.approval_mode:ApprovalModeResult",
                Args::new([
                    Val::Bool(false),
                    current.clone(),
                    Val::Bool(false),
                    text("Usage: /approvals [manual|smart|off]"),
                ]),
            )
            .await;
        }
        let set_config_value = world.look_up("hermes_cli.config:set_config_value").await?;
        let output = call(world, "hermes_cli.approval_mode:StringIO", Args::default()).await?;
        let mut done_3 = block(async {
            let scope_4 = call(
                world,
                "hermes_cli.approval_mode:redirect_stdout",
                Args::new([output.clone()]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                let scope_6 = call(
                    world,
                    "hermes_cli.approval_mode:redirect_stderr",
                    Args::new([output.clone()]),
                )
                .await?;
                enter(world, &scope_6).await?;
                let done_7 = block(async {
                    world
                        .call(
                            &set_config_value,
                            "__call__",
                            Args::new([text("approvals.mode"), requested.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:SystemExit")?).await? {
                done_3 = block(async {
                    let detail = {
                        let first_9 = world
                            .call(
                                &world.call(&output, "getvalue", Args::default()).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("Approval mode is managed and cannot be changed.")
                        }
                    };
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.approval_mode:ApprovalModeResult",
                            Args::new([
                                Val::Bool(false),
                                current.clone(),
                                Val::Bool(false),
                                detail.clone(),
                            ]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_8.clone());
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.approval_mode:ApprovalModeResult",
                            Args::new([Val::Bool(false), current.clone(), Val::Bool(false), {
                                let mut shown_10 = String::new();
                                shown_10.push_str("Failed to save approval mode: ");
                                shown_10 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_10)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let effective = call(
            world,
            "hermes_cli.approval_mode:_effective_mode",
            Args::default(),
        )
        .await?;
        if !equal(world, &effective, &requested).await? {
            return call(
                world,
                "hermes_cli.approval_mode:ApprovalModeResult",
                Args::new([Val::Bool(false), effective.clone(), Val::Bool(false), {
                    let mut shown_11 = String::new();
                    shown_11.push_str("Approval mode remains ");
                    shown_11 += &shown(world, &effective, ' ', "").await?;
                    shown_11.push_str("; the requested value did not become effective.");
                    Val::from(shown_11)
                }]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.approval_mode:ApprovalModeResult",
            Args::new([
                Val::Bool(true),
                effective.clone(),
                Val::Bool(!equal(world, &effective, &current).await?),
                {
                    let mut shown_12 = String::new();
                    shown_12.push_str("Approval mode: ");
                    shown_12 += &shown(world, &effective, ' ', "").await?;
                    shown_12.push_str(" (persistent profile setting).");
                    Val::from(shown_12)
                },
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.approval_mode:_effective_mode", effective_mode),
    code!(
        "hermes_cli.approval_mode:run_approval_mode_command",
        run_approval_mode_command
    ),
];
