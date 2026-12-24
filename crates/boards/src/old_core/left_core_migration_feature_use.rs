//! `hermes_cli.left_core_migration.feature_use` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.feature_use:spotify_in_use`
fn spotify_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let providers = world
            .call(
                &call(
                    world,
                    "hermes_cli.left_core_migration.feature_use:_auth_store",
                    Args::new([home.clone()]),
                )
                .await?,
                "get",
                Args::new([text("providers")]),
            )
            .await?;
        let state = if world
            .is_instance(&providers, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&providers, "get", Args::new([text("spotify")]))
                .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&state, &world.name("builtins:dict")?)
            .await?
            && (world
                .is_true(
                    &world
                        .call(&state, "get", Args::new([text("access_token")]))
                        .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(&state, "get", Args::new([text("refresh_token")]))
                            .await?,
                    )
                    .await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.left_core_migration.feature_use:_toolset_listed",
            Args::new([
                call(
                    world,
                    "hermes_cli.left_core_migration.feature_use:_read_config",
                    Args::new([home.clone()]),
                )
                .await?,
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([set(world, vec![text("spotify")]).await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.feature_use:langfuse_in_use`
fn langfuse_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "hermes_cli.left_core_migration.feature_use:_bundled_plugin_selected",
            Args::new([home.clone(), text("langfuse")]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.feature_use:google_meet_in_use`
fn google_meet_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        Ok({
            let first_1 = item(
                world,
                &call(
                    world,
                    "hermes_cli.left_core_migration.feature_use:_plugins_listed",
                    Args::new([home.clone(), Val::tuple([text("google_meet")])]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &item(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.left_core_migration.feature_use:_plugin_lists",
                                    Args::new([home.clone(), text("google-meet")]),
                                )
                                .await?,
                                &Val::Int(1),
                            )
                            .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.left_core_migration.feature_use:teams_pipeline_selected`
fn teams_pipeline_selected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let config_loader = world.look_up("gateway.config_loader").await?;
        let mut done_1 = block(async {
            world
                .call(
                    &config_loader,
                    "read_yaml_layers",
                    Args::new([home.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("hermes_cli.left_core_migration.feature_use:logger").await?, "debug", Args::new([text("left-core: unreadable config for %s; keeping the last pipeline decision"), home.clone()]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.left_core_migration.feature_use:teams_pipeline_in_use",
            Args::new([home.clone()]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.feature_use:teams_pipeline_in_use`
fn teams_pipeline_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "hermes_cli.left_core_migration.feature_use:_bundled_plugin_selected",
            Args::new([home.clone(), text("teams-pipeline")]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.feature_use:singularity_in_use`
fn singularity_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        let config_loader = world.look_up("gateway.config_loader").await?;
        let mut terminal = Val::None;
        let mut done_1 = block(async {
            terminal = world
                .call(
                    &world
                        .call(
                            &config_loader,
                            "read_yaml_layers",
                            Args::new([home.clone()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("terminal")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.feature_use:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core: unreadable config for %s"), home.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    terminal = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        terminal = if world
            .is_instance(&terminal, &world.name("builtins:dict")?)
            .await?
        {
            terminal.clone()
        } else {
            NewDict::default().done()
        };
        let mut configured = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_4 = world
                            .call(&terminal, "get", Args::new([text("backend")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            {
                                let first_3 = world
                                    .call(&terminal, "get", Args::new([text("env_type")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&configured).await? {
            let resolve_home_dotenv = world
                .look_up("hermes_cli.env_loader:resolve_home_dotenv")
                .await?;
            configured = world
                .call(
                    &world
                        .call(
                            &world
                                .call(&resolve_home_dotenv, "__call__", Args::new([home.clone()]))
                                .await?,
                            "get",
                            Args::new([text("TERMINAL_ENV"), text("")]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
        }
        if !world.is_true(&configured).await? && world.is_true(&process_env).await? {
            let get_routing_process_hermes_home = world
                .look_up("hermes_constants:get_routing_process_hermes_home")
                .await?;
            let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
            if equal(
                world,
                &world
                    .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                    .await?,
                &world
                    .call(
                        &hermes_home_key,
                        "__call__",
                        Args::new([world
                            .call(
                                &get_routing_process_hermes_home,
                                "__call__",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await?
            {
                configured = world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("TERMINAL_ENV"), text("")]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
            }
        }
        Ok(Val::Bool(
            equal(
                world,
                &world.call(&configured, "lower", Args::default()).await?,
                &text("singularity"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.left_core_migration.feature_use:agent_imports_in_use`
fn agent_imports_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        world
            .call(
                &op(world, Op::Div, &home, &text("import-sync.json")).await?,
                "is_file",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.feature_use:camofox_in_use`
fn camofox_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        let is_truthy_value = world.look_up("utils:is_truthy_value").await?;
        let mut browser = world
            .call(
                &call(
                    world,
                    "hermes_cli.left_core_migration.feature_use:_read_config",
                    Args::new([home.clone()]),
                )
                .await?,
                "get",
                Args::new([text("browser")]),
            )
            .await?;
        browser = if world
            .is_instance(&browser, &world.name("builtins:dict")?)
            .await?
        {
            browser.clone()
        } else {
            NewDict::default().done()
        };
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&browser, "get", Args::new([text("cdp_url")]))
                                    .await?;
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
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.feature_use:_home_env",
                        Args::new([home.clone(), text("BROWSER_CDP_URL")])
                            .with("process_env", process_env.clone()),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &is_truthy_value,
                        "__call__",
                        Args::new([world
                            .call(&browser, "get", Args::new([text("use_gateway")]))
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let provider = world
            .call(&browser, "get", Args::new([text("cloud_provider")]))
            .await?;
        let selected = if !provider.is_none() {
            world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([provider.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        if world.is_true(&selected).await? {
            return Ok(Val::Bool(equal(world, &selected, &text("camofox")).await?));
        }
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "hermes_cli.left_core_migration.feature_use:_home_env",
                Args::new([home.clone(), text("CAMOFOX_URL")])
                    .with("process_env", process_env.clone()),
            )
            .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.feature_use:spotify_in_use",
        spotify_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.feature_use:langfuse_in_use",
        langfuse_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.feature_use:google_meet_in_use",
        google_meet_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.feature_use:teams_pipeline_selected",
        teams_pipeline_selected
    ),
    code!(
        "hermes_cli.left_core_migration.feature_use:teams_pipeline_in_use",
        teams_pipeline_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.feature_use:singularity_in_use",
        singularity_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.feature_use:agent_imports_in_use",
        agent_imports_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.feature_use:camofox_in_use",
        camofox_in_use
    ),
];
