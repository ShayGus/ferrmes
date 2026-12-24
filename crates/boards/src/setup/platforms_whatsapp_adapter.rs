//! `plugins.platforms.whatsapp.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.whatsapp.adapter:interactive_setup`
fn interactive_setup(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
        let remove_env_value = world.look_up("hermes_cli.config:remove_env_value").await?;
        let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
        let prompt = world.look_up("hermes_cli.cli_output:prompt").await?;
        let prompt_yes_no = world.look_up("hermes_cli.cli_output:prompt_yes_no").await?;
        let print_header = world.look_up("hermes_cli.cli_output:print_header").await?;
        let print_info = world.look_up("hermes_cli.cli_output:print_info").await?;
        let print_success = world.look_up("hermes_cli.cli_output:print_success").await?;
        world
            .call(&print_header, "__call__", Args::new([text("WhatsApp")]))
            .await?;
        world
            .call(
                &print_info,
                "__call__",
                Args::new([text(
                    "WhatsApp uses a local Node.js bridge (WhatsApp Web client).",
                )]),
            )
            .await?;
        world
            .call(
                &print_info,
                "__call__",
                Args::new([text(
                    "Start the bridge separately; the gateway connects to it over HTTP.",
                )]),
            )
            .await?;
        if contains(
            world,
            &set(world, vec![text("true"), text("1"), text("yes")]).await?,
            &world
                .call(
                    &{
                        let first_1 = world
                            .call(
                                &get_env_value,
                                "__call__",
                                Args::new([text("WHATSAPP_ENABLED")]),
                            )
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            world
                .call(
                    &print_info,
                    "__call__",
                    Args::new([text("WhatsApp: already enabled")]),
                )
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &prompt_yes_no,
                            "__call__",
                            Args::new([text("Reconfigure WhatsApp?"), Val::Bool(false)]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::None);
            }
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &prompt_yes_no,
                        "__call__",
                        Args::new([text("Enable WhatsApp?"), Val::Bool(true)]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([text("WHATSAPP_ENABLED"), text("false")]),
                )
                .await?;
            world
                .call(
                    &print_info,
                    "__call__",
                    Args::new([text("WhatsApp left disabled")]),
                )
                .await?;
            return Ok(Val::None);
        }
        world
            .call(
                &save_env_value,
                "__call__",
                Args::new([text("WHATSAPP_ENABLED"), text("true")]),
            )
            .await?;
        world
            .call(
                &print_success,
                "__call__",
                Args::new([text("WhatsApp enabled")]),
            )
            .await?;
        let allowed_users = world
            .call(
                &prompt,
                "__call__",
                Args::new([text(
                    "Allowed user IDs (comma-separated, leave empty for no allowlist)",
                )]),
            )
            .await?;
        if world.is_true(&allowed_users).await? {
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([
                        text("WHATSAPP_ALLOWED_USERS"),
                        world
                            .call(&allowed_users, "replace", Args::new([text(" "), text("")]))
                            .await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &print_success,
                    "__call__",
                    Args::new([text("WhatsApp allowlist configured")]),
                )
                .await?;
        }
        let home_channel = world
            .call(
                &world
                    .call(
                        &prompt,
                        "__call__",
                        Args::new([text("Home chat ID for cron delivery (leave empty to skip)")]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&home_channel).await? {
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([text("WHATSAPP_HOME_CHANNEL"), home_channel.clone()]),
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(
                        &remove_env_value,
                        "__call__",
                        Args::new([text("WHATSAPP_HOME_CHANNEL")]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &print_info,
                    "__call__",
                    Args::new([text("Home channel cleared.")]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.whatsapp.adapter:interactive_setup",
    interactive_setup
)];
