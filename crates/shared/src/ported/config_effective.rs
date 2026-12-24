//! `hermes_cli.config_effective` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_effective:_record_parsed_user_raw`
fn record_parsed_user_raw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let path_key = locals.take("path_key");
        let user_sig = locals.take("user_sig");
        let raw = locals.take("raw");
        let backup = locals.take("backup");
        let allow_backup = locals.take("allow_backup");
        if !world.is_true(&backup).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &world.look_up("hermes_cli.config_effective:_config").await?,
                "_raw_config_cache_store",
                Args::new([
                    path_key.clone(),
                    user_sig.clone(),
                    call(world, "copy:deepcopy", Args::new([raw.clone()])).await?,
                ]),
            )
            .await?;
        let new_1 = call(world, "copy:deepcopy", Args::new([raw.clone()])).await?;
        put_item(
            world,
            &world
                .look_up("hermes_cli.config_effective:_LAST_GOOD_USER_RAW")
                .await?,
            &path_key,
            new_1,
        )
        .await?;
        let write_backup = if allow_backup.is_none() {
            Val::Bool(
                equal(
                    world,
                    &config_path,
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_effective:_config").await?,
                            "get_config_path",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            )
        } else {
            allow_backup.clone()
        };
        if world.is_true(&write_backup).await? {
            let backup_config = world
                .look_up("hermes_cli.config_backups:backup_config")
                .await?;
            world
                .call(
                    &backup_config,
                    "__call__",
                    Args::new([config_path.clone(), text("good")]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_effective:_store_effective_cache`
fn store_effective_cache(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path_key = locals.take("path_key");
        let cache_sig = locals.take("cache_sig");
        let effective = locals.take("effective");
        let env_snapshot = locals.take("env_snapshot");
        let root_is_mapping = locals.take("root_is_mapping");
        let recovered = locals.take("recovered");
        let backup = locals.take("backup");
        if !world.is_true(&backup).await? {
            return Ok(Val::None);
        }
        if !cache_sig.is_none() && !world.is_true(&recovered).await? {
            let new_2 = Val::tuple({
                let mut all_1 = Vec::new();
                all_1.extend(world.items(&cache_sig).await?);
                all_1.push(call(world, "copy:deepcopy", Args::new([effective.clone()])).await?);
                all_1.push(env_snapshot.clone());
                all_1.push(root_is_mapping.clone());
                all_1
            });
            put_item(
                world,
                &world
                    .look_up("hermes_cli.config_effective:_EFFECTIVE_CACHE")
                    .await?,
                &path_key,
                new_2,
            )
            .await?;
        } else {
            world
                .call(
                    &world
                        .look_up("hermes_cli.config_effective:_EFFECTIVE_CACHE")
                        .await?,
                    "pop",
                    Args::new([path_key.clone(), Val::None]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_effective:_effective_cache_hit`
fn effective_cache_hit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path_key = locals.take("path_key");
        let cache_sig = locals.take("cache_sig");
        let payload = call(
            world,
            "hermes_cli.config_effective:versioned_cache_entry",
            Args::new([
                world
                    .look_up("hermes_cli.config_effective:_EFFECTIVE_CACHE")
                    .await?,
                path_key.clone(),
                cache_sig.clone(),
            ]),
        )
        .await?;
        if payload.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_effective:env_snapshot_current",
                        Args::new([item(world, &payload, &Val::Int(1)).await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            item(world, &payload, &Val::Int(0)).await?,
            item(world, &payload, &Val::Int(1)).await?,
            item(world, &payload, &Val::Int(2)).await?,
        ]))
    })
}

/// `hermes_cli.config_effective:_unlocked_effective_hit`
fn unlocked_effective_hit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let path_key = locals.take("path_key");
        let fail_closed = locals.take("fail_closed");
        let mut cache_sig = Val::None;
        if (!contains(
            world,
            &world
                .look_up("hermes_cli.config_effective:_EFFECTIVE_CACHE")
                .await?,
            &path_key,
        )
        .await?)
            || !(world
                .is_true(&{
                    cache_sig = item(
                        world,
                        &world
                            .call(
                                &world.look_up("hermes_cli.config_effective:_config").await?,
                                "_load_config_cache_sig",
                                Args::new([config_path.clone()]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?;
                    cache_sig.clone()
                })
                .await?)
        {
            return Ok(Val::None);
        }
        let mut hit = Val::None;
        if {
            hit = call(
                world,
                "hermes_cli.config_effective:_effective_cache_hit",
                Args::new([path_key.clone(), cache_sig.clone()]),
            )
            .await?;
            hit.clone()
        }
        .is_none()
        {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3] = unpack(world, &hit).await?;
        let effective = part_1;
        let _unused = part_2;
        let root_is_mapping = part_3;
        Ok(
            if world.is_true(&fail_closed).await?
                && (!matches!(root_is_mapping.clone(), Val::Bool(true)))
            {
                Val::None
            } else {
                call(world, "copy:deepcopy", Args::new([effective.clone()])).await?
            },
        )
    })
}

/// `hermes_cli.config_effective:load_root_config`
fn load_root_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configlayer = world.look_up("hermes_cli.config_store:ConfigLayer").await?;
        let configstore = world.look_up("hermes_cli.config_store:ConfigStore").await?;
        world
            .call(
                &world.call(&configstore, "root", Args::default()).await?,
                "read",
                Args::new([world.get(&configlayer, "MERGED").await?]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_effective:_record_parsed_user_raw",
        record_parsed_user_raw
    ),
    code!(
        "hermes_cli.config_effective:_store_effective_cache",
        store_effective_cache
    ),
    code!(
        "hermes_cli.config_effective:_effective_cache_hit",
        effective_cache_hit
    ),
    code!(
        "hermes_cli.config_effective:_unlocked_effective_hit",
        unlocked_effective_hit
    ),
    code!(
        "hermes_cli.config_effective:load_root_config",
        load_root_config
    ),
];
