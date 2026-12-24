//! `hermes_cli.terminal_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.terminal_env:_pick_terminal_key`
fn pick_terminal_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg_key = locals.take("cfg_key");
        let env_var = locals.take("env_var");
        let raw = locals.take("raw");
        let defaults = locals.take("defaults");
        let env_in = locals.take("env_in");
        let should_override = locals.take("should_override");
        let raw_ok = {
            let first_1 = Val::Bool(contains(world, &raw, &cfg_key).await?);
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.terminal_env:terminal_config_value_is_bridgeable",
                    Args::new([cfg_key.clone(), item(world, &raw, &cfg_key).await?]),
                )
                .await?
            } else {
                first_1
            }
        };
        if world.is_true(&should_override).await? && world.is_true(&raw_ok).await? {
            return Ok(Val::tuple([
                item(world, &raw, &cfg_key).await?,
                text("config"),
            ]));
        }
        if contains(world, &env_in, &env_var).await? {
            return Ok(Val::tuple([
                item(world, &env_in, &env_var).await?,
                text("env"),
            ]));
        }
        if world.is_true(&raw_ok).await? {
            return Ok(Val::tuple([
                item(world, &raw, &cfg_key).await?,
                text("default"),
            ]));
        }
        if (contains(world, &defaults, &cfg_key).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.terminal_env:terminal_config_value_is_bridgeable",
                        Args::new([cfg_key.clone(), item(world, &defaults, &cfg_key).await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::tuple([
                item(world, &defaults, &cfg_key).await?,
                text("default"),
            ]));
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.terminal_env:_pick_terminal_key",
    pick_terminal_key
)];
