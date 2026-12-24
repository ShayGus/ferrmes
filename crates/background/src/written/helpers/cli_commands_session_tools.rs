//! `hermes_cli.cli_commands_session_tools` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.cli_commands_session_tools:_cp`
fn cp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let cprint = world.look_up("cli:_cprint").await?;
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            world
                .call(&cprint, "__call__", Args::new([line.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_commands_session_tools:_pr`
fn pr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_commands_session_tools:_save`
fn save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let save_config_value = world.look_up("cli:save_config_value").await?;
        world
            .call(
                &save_config_value,
                "__call__",
                Args::new([key.clone(), value.clone()]),
            )
            .await
    })
}

/// `hermes_cli.cli_commands_session_tools:_t`
fn t(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "hermes_cli.cli_commands_session_tools:t",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("cli.commands.");
                shown_1 += &shown(world, &key, ' ', "").await?;
                Val::from(shown_1)
            }])
            .all_named(&kwargs, world)
            .await?,
        )
        .await
    })
}

/// `hermes_cli.cli_commands_session_tools:_lines`
fn lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let pad = locals.take("pad");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&text_, "splitlines", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                all_1.push(if world.is_true(&line).await? {
                    {
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &pad, ' ', "").await?;
                        shown_4 += &shown(world, &line, ' ', "").await?;
                        Val::from(shown_4)
                    }
                } else {
                    text("")
                });
            }
            all_1
        }))
    })
}

/// `hermes_cli.cli_commands_session_tools:_probe`
fn probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let module = locals.take("module");
        let name = locals.take("name");
        let default = locals.take("default");
        let args_ = locals.take("args");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                call(
                                    world,
                                    "importlib:import_module",
                                    Args::new([module.clone()]),
                                )
                                .await?,
                                name.clone(),
                            ]),
                        )
                        .await?,
                        "__call__",
                        Args::default().all(&args_, world).await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `hermes_cli.cli_commands_session_tools:_say_block`
fn say_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        call(
            world,
            "hermes_cli.cli_commands_session_tools:_pr",
            Args::new([text("")])
                .all(&lines, world)
                .await?
                .and(text("")),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.cli_commands_session_tools:_cp", cp),
    code!("hermes_cli.cli_commands_session_tools:_pr", pr),
    code!("hermes_cli.cli_commands_session_tools:_save", save),
    code!("hermes_cli.cli_commands_session_tools:_t", t),
    code!("hermes_cli.cli_commands_session_tools:_lines", lines),
    code!("hermes_cli.cli_commands_session_tools:_probe", probe),
    code!(
        "hermes_cli.cli_commands_session_tools:_say_block",
        say_block
    ),
];
