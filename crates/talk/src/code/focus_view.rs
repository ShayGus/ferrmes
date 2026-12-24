//! `hermes_cli.focus_view` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.focus_view:normalize_tool_progress_mode`
fn normalize_tool_progress_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mode = locals.take("mode");
        let default = locals.take("default");
        if matches!(mode.clone(), Val::Bool(false)) {
            return Ok(text("off"));
        }
        if matches!(mode.clone(), Val::Bool(true)) {
            return Ok(text("all"));
        }
        let text_ = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = mode.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(
            if (contains(
                world,
                &world
                    .look_up("hermes_cli.focus_view:TOOL_PROGRESS_MODES")
                    .await?,
                &text_,
            )
            .await?)
                || (equal(world, &text_, &text("log")).await?)
            {
                text_.clone()
            } else {
                default.clone()
            },
        )
    })
}

/// `hermes_cli.focus_view:resolve_focus_arg`
fn resolve_focus_arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let arg = locals.take("arg");
        let current = locals.take("current");
        let text_ = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = arg.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(world, &Val::tuple([text(""), text("toggle")]), &text_).await? {
            return Ok(Val::tuple([
                text("set"),
                Val::Bool(
                    !(world
                        .is_true(&call(world, "builtins:bool", Args::new([current.clone()])).await?)
                        .await?),
                ),
            ]));
        }
        world
            .call(
                &world.look_up("hermes_cli.focus_view:_FOCUS_WORDS").await?,
                "get",
                Args::new([text_.clone(), Val::tuple([text("usage"), Val::None])]),
            )
            .await
    })
}

/// `hermes_cli.focus_view:would_display_tool_line`
fn would_display_tool_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mode = locals.take("mode");
        let function_name = locals.take("function_name");
        let last_tool_name = locals.take("last_tool_name");
        if !world.is_true(&function_name).await? {
            return Ok(Val::Bool(false));
        }
        let normalized = call(
            world,
            "hermes_cli.focus_view:normalize_tool_progress_mode",
            Args::new([mode.clone()]),
        )
        .await?;
        Ok(Val::Bool(
            (contains(
                world,
                &world
                    .look_up("hermes_cli.focus_view:TOOL_PROGRESS_VISIBLE_MODES")
                    .await?,
                &normalized,
            )
            .await?)
                && !((equal(world, &normalized, &text("new")).await?)
                    && (equal(world, &function_name, &last_tool_name).await?)),
        ))
    })
}

/// `hermes_cli.focus_view:format_hidden_line`
fn format_hidden_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let count = locals.take("count");
        let mut n = Val::None;
        let mut done_1 = block(async {
            n = call(world, "builtins:int", Args::new([count.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &n, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("⋯ ");
                    shown_3 += &shown(world, &n, ' ', "").await?;
                    shown_3.push_str(" ");
                    shown_3 += &shown(
                        world,
                        &if equal(world, &n, &Val::Int(1)).await? {
                            text("tool line")
                        } else {
                            text("tool lines")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(" hidden · /verbose focus off to show");
                    Val::from(shown_3)
                }
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.focus_view:focus_statusbar_segment`
fn focus_statusbar_segment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        Ok(if world.is_true(&enabled).await? {
            world
                .look_up("hermes_cli.focus_view:FOCUS_STATUSBAR_LABEL")
                .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.focus_view:format_focus_status`
fn format_focus_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        let configured_mode = locals.take("configured_mode");
        let mode = world
            .call(
                &call(
                    world,
                    "hermes_cli.focus_view:normalize_tool_progress_mode",
                    Args::new([configured_mode.clone()]),
                )
                .await?,
                "upper",
                Args::default(),
            )
            .await?;
        if world.is_true(&enabled).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("Focus view: ON — only your prompt and the final response.\n  /verbose focus off restores tool progress: ");
                shown_1 += &shown(world, &mode, ' ', "").await?;
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("Focus view: OFF — tool progress: ");
            shown_2 += &shown(world, &mode, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.focus_view:format_focus_toggle_message`
fn format_focus_toggle_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        let configured_mode = locals.take("configured_mode");
        if world.is_true(&enabled).await? {
            return Ok(text(
                "Focus view enabled — just your prompt and the final response",
            ));
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Focus view disabled — tool progress: ");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.focus_view:normalize_tool_progress_mode",
                            Args::new([configured_mode.clone()]),
                        )
                        .await?,
                        "upper",
                        Args::default(),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.focus_view:normalize_tool_progress_mode",
        normalize_tool_progress_mode
    ),
    code!("hermes_cli.focus_view:resolve_focus_arg", resolve_focus_arg),
    code!(
        "hermes_cli.focus_view:would_display_tool_line",
        would_display_tool_line
    ),
    code!(
        "hermes_cli.focus_view:format_hidden_line",
        format_hidden_line
    ),
    code!(
        "hermes_cli.focus_view:focus_statusbar_segment",
        focus_statusbar_segment
    ),
    code!(
        "hermes_cli.focus_view:format_focus_status",
        format_focus_status
    ),
    code!(
        "hermes_cli.focus_view:format_focus_toggle_message",
        format_focus_toggle_message
    ),
];
