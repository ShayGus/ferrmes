//! `hermes_cli.home_layout` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.home_layout:HomeLayout.config_file`
fn home_layout_config_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("config.yaml"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.env_file`
fn home_layout_env_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text(".env"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.op_env_file`
fn home_layout_op_env_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text(".op.env"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.auth_file`
fn home_layout_auth_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("auth.json"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.soul_file`
fn home_layout_soul_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("SOUL.md"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.backups_dir`
fn home_layout_backups_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("backups"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.config_backups_dir`
fn home_layout_config_backups_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "backups_dir").await?,
            &text("config"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.vault_dir`
fn home_layout_vault_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("vault"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.mcp_tokens_dir`
fn home_layout_mcp_tokens_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("mcp-tokens"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.pairing_dir`
fn home_layout_pairing_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("pairing")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.whatsapp_session_dir`
fn home_layout_whatsapp_session_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("whatsapp_session")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.matrix_store_dir`
fn home_layout_matrix_store_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("matrix_store")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.state_db`
fn home_layout_state_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("state.db"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.sessions_dir`
fn home_layout_sessions_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("sessions"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.memories_dir`
fn home_layout_memories_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("memories"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.skills_dir`
fn home_layout_skills_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("skills"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.plugins_dir`
fn home_layout_plugins_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("plugins"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.skins_dir`
fn home_layout_skins_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("skins"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.hooks_dir`
fn home_layout_hooks_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("hooks"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.cron_dir`
fn home_layout_cron_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("cron"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.webapp_dir`
fn home_layout_webapp_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("webapp"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.browser_profile_dir`
fn home_layout_browser_profile_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("browser-profile"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.sticker_cache_file`
fn home_layout_sticker_cache_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("sticker_cache.json"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.cache_dir`
fn home_layout_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("cache"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.image_cache_dir`
fn home_layout_image_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("images")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.audio_cache_dir`
fn home_layout_audio_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("audio")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.video_cache_dir`
fn home_layout_video_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("videos")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.document_cache_dir`
fn home_layout_document_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("documents")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.screenshot_cache_dir`
fn home_layout_screenshot_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("screenshots")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.web_cache_dir`
fn home_layout_web_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "dir_for", Args::new([text("web")])).await
    })
}

/// `hermes_cli.home_layout:HomeLayout.exec_cache_dir`
fn home_layout_exec_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("exec")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.delegation_cache_dir`
fn home_layout_delegation_cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "dir_for", Args::new([text("delegation")]))
            .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.logs_dir`
fn home_layout_logs_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("logs"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.curator_logs_dir`
fn home_layout_curator_logs_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world.get(&this, "home").await?,
                &text("logs"),
            )
            .await?,
            &text("curator"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.runtime_dir`
fn home_layout_runtime_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &text("runtime"),
        )
        .await
    })
}

/// `hermes_cli.home_layout:HomeLayout.connector_downloads_dir`
fn home_layout_connector_downloads_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Div,
            &world.get(&this, "home").await?,
            &world
                .get(
                    &world
                        .look_up("hermes_cli.home_layout:hermes_constants")
                        .await?,
                    "CONNECTOR_DOWNLOADS_SUBDIR",
                )
                .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.home_layout:HomeLayout.config_file",
        home_layout_config_file
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.env_file",
        home_layout_env_file
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.op_env_file",
        home_layout_op_env_file
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.auth_file",
        home_layout_auth_file
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.soul_file",
        home_layout_soul_file
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.backups_dir",
        home_layout_backups_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.config_backups_dir",
        home_layout_config_backups_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.vault_dir",
        home_layout_vault_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.mcp_tokens_dir",
        home_layout_mcp_tokens_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.pairing_dir",
        home_layout_pairing_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.whatsapp_session_dir",
        home_layout_whatsapp_session_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.matrix_store_dir",
        home_layout_matrix_store_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.state_db",
        home_layout_state_db
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.sessions_dir",
        home_layout_sessions_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.memories_dir",
        home_layout_memories_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.skills_dir",
        home_layout_skills_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.plugins_dir",
        home_layout_plugins_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.skins_dir",
        home_layout_skins_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.hooks_dir",
        home_layout_hooks_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.cron_dir",
        home_layout_cron_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.webapp_dir",
        home_layout_webapp_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.browser_profile_dir",
        home_layout_browser_profile_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.sticker_cache_file",
        home_layout_sticker_cache_file
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.cache_dir",
        home_layout_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.image_cache_dir",
        home_layout_image_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.audio_cache_dir",
        home_layout_audio_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.video_cache_dir",
        home_layout_video_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.document_cache_dir",
        home_layout_document_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.screenshot_cache_dir",
        home_layout_screenshot_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.web_cache_dir",
        home_layout_web_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.exec_cache_dir",
        home_layout_exec_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.delegation_cache_dir",
        home_layout_delegation_cache_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.logs_dir",
        home_layout_logs_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.curator_logs_dir",
        home_layout_curator_logs_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.runtime_dir",
        home_layout_runtime_dir
    ),
    code!(
        "hermes_cli.home_layout:HomeLayout.connector_downloads_dir",
        home_layout_connector_downloads_dir
    ),
];
