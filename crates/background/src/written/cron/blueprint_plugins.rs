//! `cron.blueprint_plugins` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.blueprint_plugins:_text`
fn text_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&value, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str(" must be a non-empty string");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.call(&value, "strip", Args::default()).await
    })
}

/// `cron.blueprint_plugins:plugin_blueprints`
fn plugin_blueprints(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
            let get_plugin_manager = world
                .look_up("hermes_cli.plugins:get_plugin_manager")
                .await?;
            world
                .call(&discover_plugins, "__call__", Args::default())
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(&get_plugin_manager, "__call__", Args::default())
                            .await?,
                        "list_automation_blueprints",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.blueprint_plugins:logger").await?,
                            "warning",
                            Args::new([text("plugin automation blueprints unavailable")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(list(vec![])));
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

pub(super) static NAMES: Names = &[
    code!("cron.blueprint_plugins:_text", text_),
    code!(
        "cron.blueprint_plugins:plugin_blueprints",
        plugin_blueprints
    ),
];
