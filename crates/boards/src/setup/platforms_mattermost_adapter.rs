//! `plugins.platforms.mattermost.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.mattermost.adapter:interactive_setup`
fn interactive_setup(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let remove_env_value = world.look_up("hermes_cli.config:remove_env_value").await?;
        let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
        let prompt = world.look_up("hermes_cli.cli_output:prompt").await?;
        let print_header = world.look_up("hermes_cli.cli_output:print_header").await?;
        let print_info = Shared::of(world.look_up("hermes_cli.cli_output:print_info").await?);
        let print_success = world.look_up("hermes_cli.cli_output:print_success").await?;
        let declines_reconfigure = world
            .look_up("hermes_cli.setup_platforms:declines_reconfigure")
            .await?;
        let info = world.closure(
            "plugins.platforms.mattermost.adapter:interactive_setup.<locals>.info",
            &[],
            interactive_setup_info,
            vec![Param {
                name: "lines",
                kind: "*",
                default: None,
            }],
            &[("print_info", &print_info)],
        );
        world
            .call(&print_header, "__call__", Args::new([text("Mattermost")]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &declines_reconfigure,
                        "__call__",
                        Args::new([
                            text("Mattermost"),
                            text("Reconfigure Mattermost?"),
                            text("MATTERMOST_TOKEN"),
                        ]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &info,
                "__call__",
                Args::new([
                    text("Works with any self-hosted Mattermost instance."),
                    text("   1. In Mattermost: Integrations → Bot Accounts → Add Bot Account"),
                    text("   2. Copy the bot token"),
                ]),
            )
            .await?;
        call(world, "builtins:print", Args::default()).await?;
        let mm_url = world
            .call(
                &prompt,
                "__call__",
                Args::new([text("Mattermost server URL (e.g. https://mm.example.com)")]),
            )
            .await?;
        if world.is_true(&mm_url).await? {
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([
                        text("MATTERMOST_URL"),
                        world
                            .call(&mm_url, "rstrip", Args::new([text("/")]))
                            .await?,
                    ]),
                )
                .await?;
        }
        let token = world
            .call(
                &prompt,
                "__call__",
                Args::new([text("Bot token")]).with("password", Val::Bool(true)),
            )
            .await?;
        if !world.is_true(&token).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &save_env_value,
                "__call__",
                Args::new([text("MATTERMOST_TOKEN"), token.clone()]),
            )
            .await?;
        world
            .call(
                &print_success,
                "__call__",
                Args::new([text("Mattermost token saved")]),
            )
            .await?;
        call(world, "builtins:print", Args::default()).await?;
        world.call(&info, "__call__", Args::new([text("🔒 Security: Restrict who can use your bot"), text("   Find your user ID (the profile dialog does not show it):"), text("   Admins: System Console → User Management → Users → open your user."), text("   Anyone: while logged in, open <server>/api/v4/users/me in a browser tab."), text("   With the bot token: GET <server>/api/v4/users/username/<your-username>."), text("   Copy the \"id\" field. /users/me with the bot token returns the bot's ID.")])).await?;
        call(world, "builtins:print", Args::default()).await?;
        let allowed_users = world
            .call(
                &prompt,
                "__call__",
                Args::new([text(
                    "Allowed user IDs (comma-separated, leave empty for open access)",
                )]),
            )
            .await?;
        if world.is_true(&allowed_users).await? {
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([
                        text("MATTERMOST_ALLOWED_USERS"),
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
                    Args::new([text("Mattermost allowlist configured")]),
                )
                .await?;
        } else {
            world
                .call(
                    &print_info.get(),
                    "__call__",
                    Args::new([text(
                        "⚠️  No allowlist set - anyone who can message the bot can use it!",
                    )]),
                )
                .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        world.call(&info, "__call__", Args::new([text("📬 Home Channel: where Hermes delivers cron job results and notifications."), text("   To get a channel ID: click channel name → View Info → copy the ID"), text("   You can also set this later by typing /sethome in a Mattermost channel.")])).await?;
        let home_channel = world
            .call(
                &world
                    .call(
                        &prompt,
                        "__call__",
                        Args::new([text(
                            "Home channel ID (leave empty to set later with /sethome)",
                        )]),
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
                    Args::new([text("MATTERMOST_HOME_CHANNEL"), home_channel.clone()]),
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(
                        &remove_env_value,
                        "__call__",
                        Args::new([text("MATTERMOST_HOME_CHANNEL")]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &print_info.get(),
                    "__call__",
                    Args::new([text("Home channel cleared.")]),
                )
                .await?;
        }
        world
            .call(
                &print_info.get(),
                "__call__",
                Args::new([text("   Open config in your editor:  hermes config edit")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.mattermost.adapter:interactive_setup.<locals>.info`
fn interactive_setup_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let print_info = locals.shared("print_info");
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            world
                .call(&print_info.get(), "__call__", Args::new([line.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.mattermost.adapter:interactive_setup",
    interactive_setup
)];
