//! `hermes_cli.config_worker_save` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_worker_save:merge_partial_save`
fn merge_partial_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let override_ = locals.take("override");
        let deep_merge = world.look_up("hermes_cli.config:_deep_merge").await?;
        let result = call(world, "copy:deepcopy", Args::new([override_.clone()])).await?;
        let mut each_1 =
            Each::of(world, &world.call(&raw, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            if !contains(world, &result, &key).await? {
                put_item(
                    world,
                    &result,
                    &key,
                    call(world, "copy:deepcopy", Args::new([value.clone()])).await?,
                )
                .await?;
            } else if world
                .is_instance(
                    &world.call(&result, "get", Args::new([key.clone()])).await?,
                    &world.name("builtins:dict")?,
                )
                .await?
                && world
                    .is_instance(&value, &world.name("builtins:dict")?)
                    .await?
            {
                put_item(
                    world,
                    &result,
                    &key,
                    world
                        .call(
                            &deep_merge,
                            "__call__",
                            Args::new([value.clone(), item(world, &result, &key).await?]),
                        )
                        .await?,
                )
                .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.config_worker_save:rebase_for_save`
fn rebase_for_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let live_raw = locals.take("live_raw");
        let merge_existing = locals.take("merge_existing");
        let config_2 = world.look_up("hermes_cli.config").await?;
        let snapshot = world
            .call(&config_2, "_worker_config_snapshot", Args::default())
            .await?;
        if !snapshot.is_none() {
            return call(
                world,
                "hermes_cli.config_worker_save:_three_way",
                Args::new([
                    {
                        let first_1 = live_raw.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            NewDict::default().done()
                        }
                    },
                    config.clone(),
                    world
                        .call(&config_2, "load_config", Args::default())
                        .await?,
                    call(
                        world,
                        "hermes_cli.config_worker_save:_frozen_for_deletion",
                        Args::new([snapshot.clone()]),
                    )
                    .await?,
                ]),
            )
            .await;
        }
        if world.is_true(&merge_existing).await? && world.is_true(&live_raw).await? {
            return call(
                world,
                "hermes_cli.config_worker_save:merge_partial_save",
                Args::new([live_raw.clone(), config.clone()]),
            )
            .await;
        }
        Ok(config.clone())
    })
}

/// `hermes_cli.config_worker_save:_frozen_for_deletion`
fn frozen_for_deletion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        let current_policy = world
            .look_up("agent.safe_worker_policy:_current_policy")
            .await?;
        let policy = world
            .call(&current_policy, "__call__", Args::default())
            .await?;
        if policy.is_none()
            || !(world
                .is_true(&world.get(&policy, "ignore_user_config").await?)
                .await?)
        {
            return Ok(snapshot.clone());
        }
        let default_config = world
            .look_up("hermes_cli.config_defaults:DEFAULT_CONFIG")
            .await?;
        call(
            world,
            "hermes_cli.config_worker_save:_schema_default_branch",
            Args::new([snapshot.clone(), default_config.clone()]),
        )
        .await
    })
}

/// `hermes_cli.config_worker_save:_schema_default_branch`
fn schema_default_branch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        let defaults = locals.take("defaults");
        if !(world
            .is_instance(&snapshot, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(&defaults, &world.name("builtins:dict")?)
                .await?)
        {
            return call(world, "copy:deepcopy", Args::new([snapshot.clone()])).await;
        }
        let kept = NewDict::default().done();
        let mut nested = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&snapshot, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            if !contains(world, &defaults, &key).await? {
                put_item(
                    world,
                    &kept,
                    &key,
                    call(world, "copy:deepcopy", Args::new([value.clone()])).await?,
                )
                .await?;
                continue;
            }
            let default = item(world, &defaults, &key).await?;
            if equal(world, &value, &default).await? {
                continue;
            }
            if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_instance(&default, &world.name("builtins:dict")?)
                    .await?
            {
                nested = call(
                    world,
                    "hermes_cli.config_worker_save:_schema_default_branch",
                    Args::new([value.clone(), default.clone()]),
                )
                .await?;
                if world.is_true(&nested).await? {
                    put_item(world, &kept, &key, nested.clone()).await?;
                }
            } else {
                put_item(
                    world,
                    &kept,
                    &key,
                    call(world, "copy:deepcopy", Args::new([value.clone()])).await?,
                )
                .await?;
            }
        }
        Ok(kept.clone())
    })
}

/// `hermes_cli.config_worker_save:_three_way`
fn three_way(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.take("live");
        let desired = locals.take("desired");
        let base = locals.take("base");
        let mut frozen = locals.take("frozen");
        if is_same(
            &frozen,
            &world
                .look_up("hermes_cli.config_worker_save:_SAME_AS_BASE")
                .await?,
        ) {
            frozen = base.clone();
        }
        if equal(world, &desired, &base).await? {
            return call(world, "copy:deepcopy", Args::new([live.clone()])).await;
        }
        if world
            .is_instance(&desired, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(&base, &world.name("builtins:dict")?)
                .await?
            && world
                .is_instance(&live, &world.name("builtins:dict")?)
                .await?
        {
            let frozen_map = if world
                .is_instance(&frozen, &world.name("builtins:dict")?)
                .await?
            {
                frozen.clone()
            } else {
                NewDict::default().done()
            };
            let merged = call(world, "copy:deepcopy", Args::new([live.clone()])).await?;
            let mut kind = Val::None;
            let mut current = Val::None;
            let mut each_1 = Each::of(
                world,
                &world.call(&desired, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key = part_3;
                let value = part_4;
                if !contains(world, &base, &key).await? {
                    put_item(
                        world,
                        &merged,
                        &key,
                        call(world, "copy:deepcopy", Args::new([value.clone()])).await?,
                    )
                    .await?;
                } else if !equal(world, &value, &item(world, &base, &key).await?).await? {
                    kind = if world
                        .is_instance(
                            &item(world, &base, &key).await?,
                            &world.name("builtins:dict")?,
                        )
                        .await?
                    {
                        world.name("builtins:dict")?
                    } else {
                        if world
                            .is_instance(
                                &item(world, &base, &key).await?,
                                &world.name("builtins:list")?,
                            )
                            .await?
                        {
                            world.name("builtins:list")?
                        } else {
                            Val::None
                        }
                    };
                    current = world.call(&live, "get", Args::new([key.clone()])).await?;
                    if !kind.is_none() && !(world.is_instance(&current, &kind).await?) {
                        if (contains(world, &live, &key).await?)
                            || (contains(world, &frozen_map, &key).await?)
                        {
                            continue;
                        }
                        current = call(
                            world,
                            "copy:deepcopy",
                            Args::new([item(world, &base, &key).await?]),
                        )
                        .await?;
                    }
                    put_item(
                        world,
                        &merged,
                        &key,
                        call(
                            world,
                            "hermes_cli.config_worker_save:_three_way",
                            Args::new([
                                current.clone(),
                                value.clone(),
                                item(world, &base, &key).await?,
                                world
                                    .call(
                                        &frozen_map,
                                        "get",
                                        Args::new([key.clone(), NewDict::default().done()]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
            return Ok(merged.clone());
        }
        if world
            .is_instance(&desired, &world.name("builtins:list")?)
            .await?
            && world
                .is_instance(&base, &world.name("builtins:list")?)
                .await?
            && world
                .is_instance(&live, &world.name("builtins:list")?)
                .await?
        {
            let removed = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &base).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let item_ = thing_7;
                    if !(!contains(world, &desired, &item_).await?) {
                        continue;
                    }
                    all_5.push(item_.clone());
                }
                all_5
            });
            let kept = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &live).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let item_ = thing_10;
                    if !(!contains(world, &removed, &item_).await?) {
                        continue;
                    }
                    all_8.push(item_.clone());
                }
                all_8
            });
            return op(
                world,
                Op::Add,
                &kept,
                &list({
                    let mut all_11 = Vec::new();
                    let mut each_12 = Each::of(world, &desired).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let item_ = thing_13;
                        if !((!contains(world, &base, &item_).await?)
                            && (!contains(world, &kept, &item_).await?))
                        {
                            continue;
                        }
                        all_11
                            .push(call(world, "copy:deepcopy", Args::new([item_.clone()])).await?);
                    }
                    all_11
                }),
            )
            .await;
        }
        call(world, "copy:deepcopy", Args::new([desired.clone()])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_worker_save:merge_partial_save",
        merge_partial_save
    ),
    code!(
        "hermes_cli.config_worker_save:rebase_for_save",
        rebase_for_save
    ),
    code!(
        "hermes_cli.config_worker_save:_frozen_for_deletion",
        frozen_for_deletion
    ),
    code!(
        "hermes_cli.config_worker_save:_schema_default_branch",
        schema_default_branch
    ),
    code!("hermes_cli.config_worker_save:_three_way", three_way),
];
