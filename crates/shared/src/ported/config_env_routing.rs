//! `hermes_cli.config_env_routing` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_env_routing:note_loaded_plugin_env`
fn note_loaded_plugin_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let names = world
            .call(
                &world
                    .look_up("hermes_cli.config_env_routing:_LOADED_PLUGIN_ENV")
                    .await?,
                "setdefault",
                Args::new([
                    call(
                        world,
                        "hermes_cli.config_env_routing:hermes_home_key",
                        Args::default(),
                    )
                    .await?,
                    call(world, "builtins:set", Args::default()).await?,
                ]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.extend(
                    world
                        .items(&world.get(&manifest, "requires_env").await?)
                        .await?,
                );
                all_3.extend(
                    world
                        .items(&world.get(&manifest, "optional_env").await?)
                        .await?,
                );
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let name = if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&entry, "get", Args::new([text("name")])).await?
            } else {
                entry.clone()
            };
            if world
                .is_instance(&name, &world.name("builtins:str")?)
                .await?
                && world.is_true(&name).await?
            {
                world.call(&names, "add", Args::new([name.clone()])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_env_routing:loaded_plugin_env`
fn loaded_plugin_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([world
                .call(
                    &world
                        .look_up("hermes_cli.config_env_routing:_LOADED_PLUGIN_ENV")
                        .await?,
                    "get",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.config_env_routing:hermes_home_key",
                            Args::default(),
                        )
                        .await?,
                        Val::tuple([]),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.config_env_routing:is_registered_env_name`
fn is_registered_env_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let extra_env_keys = world.look_up("hermes_cli.config:_EXTRA_ENV_KEYS").await?;
        let optional_env_vars = world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?;
        let is_setup_hidden_env = world
            .look_up("hermes_cli.setup_hidden_env:is_setup_hidden_env")
            .await?;
        Ok({
            let first_2 = Val::Bool(contains(world, &optional_env_vars, &name).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(contains(world, &extra_env_keys, &name).await?);
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(&is_setup_hidden_env, "__call__", Args::new([name.clone()]))
                            .await?
                    }
                }
            }
        })
    })
}

/// `hermes_cli.config_env_routing:is_env_setting_key`
fn is_env_setting_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        if contains(world, &key, &text(".")).await? {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.config_env_routing:_ENV_SHAPE_RE")
                            .await?,
                        "match",
                        Args::new([key.clone()]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.config_env_routing:is_registered_env_name",
                    Args::new([world.call(&key, "upper", Args::default()).await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.config_env_routing:_drop_config_yaml_copies`
fn drop_config_yaml_copies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let write_user_config = world
            .look_up("hermes_cli.config:_write_user_config")
            .await?;
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        let user_config_edit = world.look_up("hermes_cli.config:user_config_edit").await?;
        let config_path = world
            .call(&get_config_path, "__call__", Args::default())
            .await?;
        let mut stale = Val::None;
        let scope_1 = world
            .call(
                &user_config_edit,
                "__call__",
                Args::new([config_path.clone()]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let user_config = entered_3;
            stale = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &set(
                        world,
                        vec![
                            key.clone(),
                            world.call(&key, "upper", Args::default()).await?,
                        ],
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let name_2 = thing_6;
                    if !(contains(world, &user_config, &name_2).await?) {
                        continue;
                    }
                    all_4.push(name_2.clone());
                }
                all_4
            });
            let mut each_7 = Each::of(world, &stale).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let name = thing_8;
                remove_item(world, &user_config, &name).await?;
            }
            if world.is_true(&stale).await? {
                world
                    .call(
                        &write_user_config,
                        "__call__",
                        Args::new([config_path.clone(), user_config.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:bool", Args::new([stale.clone()])).await
    })
}

/// `hermes_cli.config_env_routing:save_env_setting`
fn save_env_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let require_env_writable = world
            .look_up("hermes_cli.config:require_env_writable")
            .await?;
        let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
        world
            .call(
                &require_env_writable,
                "__call__",
                Args::new([
                    world.call(&key, "upper", Args::default()).await?,
                    text("set"),
                ]),
            )
            .await?;
        world
            .call(
                &save_env_value,
                "__call__",
                Args::new([
                    world.call(&key, "upper", Args::default()).await?,
                    value.clone(),
                ]),
            )
            .await?;
        call(
            world,
            "hermes_cli.config_env_routing:_drop_config_yaml_copies",
            Args::new([key.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_env_routing:remove_env_setting`
fn remove_env_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let remove_env_value = world.look_up("hermes_cli.config:remove_env_value").await?;
        let require_env_writable = world
            .look_up("hermes_cli.config:require_env_writable")
            .await?;
        world
            .call(
                &require_env_writable,
                "__call__",
                Args::new([
                    world.call(&key, "upper", Args::default()).await?,
                    text("remove"),
                ]),
            )
            .await?;
        let removed = world
            .call(
                &remove_env_value,
                "__call__",
                Args::new([world.call(&key, "upper", Args::default()).await?]),
            )
            .await?;
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.config_env_routing:_drop_config_yaml_copies",
                Args::new([key.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                removed.clone()
            }
        })
    })
}

/// `hermes_cli.config_env_routing:read_env_setting`
fn read_env_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
        let read_raw_config_readonly = world
            .look_up("hermes_cli.config:read_raw_config_readonly")
            .await?;
        let mut value = world
            .call(
                &get_env_value,
                "__call__",
                Args::new([world.call(&key, "upper", Args::default()).await?]),
            )
            .await?;
        if value.is_none() {
            value = world
                .call(
                    &world
                        .call(&read_raw_config_readonly, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !value.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("  (note: ");
                        shown_1 += &shown(world, &key, ' ', "").await?;
                        shown_1.push_str(
                            " is a stale top-level config.yaml copy; `hermes config set ",
                        );
                        shown_1 += &shown(world, &key, ' ', "").await?;
                        shown_1.push_str(" <value>` moves it to .env, `hermes config unset ");
                        shown_1 += &shown(world, &key, ' ', "").await?;
                        shown_1.push_str("` removes it)");
                        Val::from(shown_1)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
            }
        }
        Ok(value.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_env_routing:note_loaded_plugin_env",
        note_loaded_plugin_env
    ),
    code!(
        "hermes_cli.config_env_routing:loaded_plugin_env",
        loaded_plugin_env
    ),
    code!(
        "hermes_cli.config_env_routing:is_registered_env_name",
        is_registered_env_name
    ),
    code!(
        "hermes_cli.config_env_routing:is_env_setting_key",
        is_env_setting_key
    ),
    code!(
        "hermes_cli.config_env_routing:_drop_config_yaml_copies",
        drop_config_yaml_copies
    ),
    code!(
        "hermes_cli.config_env_routing:save_env_setting",
        save_env_setting
    ),
    code!(
        "hermes_cli.config_env_routing:remove_env_setting",
        remove_env_setting
    ),
    code!(
        "hermes_cli.config_env_routing:read_env_setting",
        read_env_setting
    ),
];
