//! `hermes_cli.config_language` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_language:resolve_display_language`
fn resolve_display_language(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let reset_language_cache = world.look_up("agent.i18n:reset_language_cache").await?;
        let resolve_language_id = world.look_up("agent.i18n:resolve_language_id").await?;
        let mut done_1 = block(async {
            let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
            world
                .call(&discover_plugins, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&reset_language_cache, "__call__", Args::default())
            .await?;
        world
            .call(&resolve_language_id, "__call__", Args::new([value.clone()]))
            .await
    })
}

/// `hermes_cli.config_language:display_language_error`
fn display_language_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([value.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !call(
            world,
            "hermes_cli.config_language:resolve_display_language",
            Args::new([value.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::None);
        }
        let supported_languages = world.look_up("agent.i18n:supported_languages").await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("✗ Unknown language ");
            shown_1 += &shown(world, &value, 'r', "").await?;
            shown_1.push_str(" for ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.config_language:DISPLAY_LANGUAGE_KEY")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(". Available: ");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([world
                            .call(&supported_languages, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(".\n  Install a language pack plugin (hermes plugins install <pack>) or drop <HERMES_HOME>/locales/<id>.yaml to add one.");
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_language:resolve_display_language",
        resolve_display_language
    ),
    code!(
        "hermes_cli.config_language:display_language_error",
        display_language_error
    ),
];
