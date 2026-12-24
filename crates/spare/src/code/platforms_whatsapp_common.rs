//! `gateway.platforms.whatsapp_common` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._select_allowlist`
fn whats_app_behavior_mixin_select_allowlist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        let config_keys = locals.take("config_keys");
        let env_keys = locals.take("env_keys");
        let read_env = locals.take("read_env");
        let mut each_1 = Each::of(world, &config_keys).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if contains(world, &extra, &key).await? {
                return Ok(Val::tuple([
                    text("config"),
                    world.call(&extra, "get", Args::new([key.clone()])).await?,
                ]));
            }
        }
        let mut each_3 = Each::of(world, &env_keys).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let env = thing_4;
            let raw = world
                .call(&read_env, "__call__", Args::new([env.clone()]))
                .await?;
            if world.is_true(&raw).await? {
                return Ok(Val::tuple([env.clone(), raw.clone()]));
            }
        }
        Ok(Val::tuple([Val::None, Val::None]))
    })
}

/// `gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._register_lid_mapping_dir`
fn whats_app_behavior_mixin_register_lid_mapping_dir(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let session_dir = locals.take("session_dir");
        let register_bridge_session_dir = world
            .look_up("gateway.whatsapp_identity:register_bridge_session_dir")
            .await?;
        world
            .call(
                &register_bridge_session_dir,
                "__call__",
                Args::new([profile_home.clone(), session_dir.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.platforms.whatsapp_common:locate_whatsapp_bridge_dir`
fn locate_whatsapp_bridge_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let project_root_str = world
            .look_up("hermes_cli._startup_fast:project_root_str")
            .await?;
        let is_bundled_payload = world
            .look_up("hermes_cli.steward:is_bundled_payload")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let root = if !project_root.is_none() {
            call(
                world,
                "gateway.platforms.whatsapp_common:Path",
                Args::new([project_root.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "gateway.platforms.whatsapp_common:Path",
                Args::new([world
                    .call(&project_root_str, "__call__", Args::default())
                    .await?]),
            )
            .await?
        };
        let install_bridge = op(
            world,
            Op::Div,
            &op(world, Op::Div, &root, &text("scripts")).await?,
            &text("whatsapp-bridge"),
        )
        .await?;
        let hermes_home_bridge = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                &text("scripts"),
            )
            .await?,
            &text("whatsapp-bridge"),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&is_bundled_payload, "__call__", Args::new([root.clone()]))
                    .await?,
            )
            .await?
        {
            return Ok(hermes_home_bridge.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "os:access",
                    Args::new([install_bridge.clone(), world.look_up("os:W_OK").await?]),
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(
                    &world
                        .call(&hermes_home_bridge, "exists", Args::default())
                        .await?,
                )
                .await?)
        {
            return Ok(install_bridge.clone());
        }
        Ok(hermes_home_bridge.clone())
    })
}

/// `gateway.platforms.whatsapp_common:apply_web_version_env`
fn apply_web_version_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let value = locals.take("value");
        let pin = call(
            world,
            "gateway.platforms.whatsapp_common:whatsapp_web_version",
            Args::new([value.clone()]),
        )
        .await?;
        if world.is_true(&pin).await? {
            let new_1 = pin.clone();
            put_item(
                world,
                &env,
                &world
                    .look_up("gateway.platforms.whatsapp_common:WEB_VERSION_ENV")
                    .await?,
                new_1,
            )
            .await?;
        } else {
            world
                .call(
                    &env,
                    "pop",
                    Args::new([
                        world
                            .look_up("gateway.platforms.whatsapp_common:WEB_VERSION_ENV")
                            .await?,
                        Val::None,
                    ]),
                )
                .await?;
        }
        Ok(env.clone())
    })
}

/// `gateway.platforms.whatsapp_common:resolve_whatsapp_bridge_dir`
fn resolve_whatsapp_bridge_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let shutil = world.look_up("shutil").await?;
        let project_root_str = world
            .look_up("hermes_cli._startup_fast:project_root_str")
            .await?;
        let is_bundled_payload = world
            .look_up("hermes_cli.steward:is_bundled_payload")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        let project_root = call(
            world,
            "gateway.platforms.whatsapp_common:Path",
            Args::new([world
                .call(&project_root_str, "__call__", Args::default())
                .await?]),
        )
        .await?;
        let install_bridge = op(
            world,
            Op::Div,
            &op(world, Op::Div, &project_root, &text("scripts")).await?,
            &text("whatsapp-bridge"),
        )
        .await?;
        let hermes_home_bridge = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                &text("scripts"),
            )
            .await?,
            &text("whatsapp-bridge"),
        )
        .await?;
        let bundled = world
            .call(
                &is_bundled_payload,
                "__call__",
                Args::new([project_root.clone()]),
            )
            .await?;
        if !world.is_true(&bundled).await? {
            let mut done_1 = block(async {
                world
                    .call(
                        &op(world, Op::Div, &install_bridge, &text(".write_test")).await?,
                        "touch",
                        Args::default(),
                    )
                    .await?;
                world
                    .call(
                        &op(world, Op::Div, &install_bridge, &text(".write_test")).await?,
                        "unlink",
                        Args::default(),
                    )
                    .await?;
                return Ok(Flow::Return(install_bridge.clone()));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(
                &world
                    .call(&hermes_home_bridge, "exists", Args::default())
                    .await?,
            )
            .await?
        {
            let mut done_3 = block(async {
                world
                    .call(
                        &shutil,
                        "copytree",
                        Args::new([install_bridge.clone(), hermes_home_bridge.clone()])
                            .with("dirs_exist_ok", Val::Bool(true))
                            .with(
                                "ignore",
                                world
                                    .call(
                                        &shutil,
                                        "ignore_patterns",
                                        Args::new([text("node_modules")]),
                                    )
                                    .await?,
                            ),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.get(&shutil, "Error").await?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(hermes_home_bridge.clone());
        }
        let mut done_5 = block(async {
            world
                .call(
                    &mkdir_under_hermes_home,
                    "__call__",
                    Args::new([world.get(&hermes_home_bridge, "parent").await?]),
                )
                .await?;
            world
                .call(
                    &shutil,
                    "copytree",
                    Args::new([install_bridge.clone(), hermes_home_bridge.clone()])
                        .with("dirs_exist_ok", Val::Bool(false)),
                )
                .await?;
            return Ok(Flow::Return(hermes_home_bridge.clone()));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
if world.is_true(&bundled).await? {
return Err(raised_from(world, &call(world, "gateway.platforms.whatsapp_common:WhatsAppBridgeUnavailable", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Cannot copy the WhatsApp bridge out of the desktop app into ");
shown_7 += &shown(world, &hermes_home_bridge, ' ', "").await?;
shown_7.push_str(": ");
shown_7 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_7) }])).await?, &exc).await);
}
return Ok(Flow::Return(install_bridge.clone()));
}).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._select_allowlist",
        whats_app_behavior_mixin_select_allowlist
    ),
    code!(
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._register_lid_mapping_dir",
        whats_app_behavior_mixin_register_lid_mapping_dir
    ),
    code!(
        "gateway.platforms.whatsapp_common:locate_whatsapp_bridge_dir",
        locate_whatsapp_bridge_dir
    ),
    code!(
        "gateway.platforms.whatsapp_common:apply_web_version_env",
        apply_web_version_env
    ),
    code!(
        "gateway.platforms.whatsapp_common:resolve_whatsapp_bridge_dir",
        resolve_whatsapp_bridge_dir
    ),
];
