//! `cron.scheduler_delivery_unloaded` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_delivery_unloaded:_saved_home_channel`
fn saved_home_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let merged_platform_block = world
            .look_up("hermes_cli.left_core_migration.homes:_merged_platform_block")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let block_ = world
            .call(
                &merged_platform_block,
                "__call__",
                Args::new([
                    world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?,
                    platform_name.clone(),
                ]),
            )
            .await?;
        let home = if world
            .is_instance(&block_, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&block_, "get", Args::new([text("home_channel")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&home, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(&home, "get", Args::new([text("chat_id")]))
                            .await?,
                    )
                    .await?
            {
                home.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `cron.scheduler_delivery_unloaded:_unloaded_home_platforms`
fn unloaded_home_platforms(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_loader = world.look_up("gateway.config_loader").await?;
        let platform_registry = world
            .look_up("gateway.platform_registry:platform_registry")
            .await?;
        let left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let moved = call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &left_core).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let f = thing_3;
                    if !(world.is_true(&world.get(&f, "platform").await?).await?) {
                        continue;
                    }
                    all_1.push(world.get(&f, "platform").await?);
                }
                all_1
            })]),
        )
        .await?;
        let saved = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &config_loader,
                                    "platform_blocks",
                                    Args::new([world
                                        .call(&get_hermes_home, "__call__", Args::default())
                                        .await?])
                                    .with("also", moved.clone()),
                                )
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let name = part_7;
                    let block_ = part_8;
                    if !(world
                        .is_instance(
                            &world
                                .call(&block_, "get", Args::new([text("home_channel")]))
                                .await?,
                            &world.name("builtins:dict")?,
                        )
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &item(world, &block_, &text("home_channel")).await?,
                                        "get",
                                        Args::new([text("chat_id")]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_4.push(name.clone());
                }
                all_4
            })]),
        )
        .await?;
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world
                        .look_up("cron.scheduler_delivery_unloaded:_delivery")
                        .await?,
                    "_iter_home_target_platforms",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let core_homes = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &world
                    .get(
                        &world
                            .look_up("cron.scheduler_delivery_unloaded:_delivery")
                            .await?,
                        "_KNOWN_DELIVERY_PLATFORMS",
                    )
                    .await?,
                &world
                    .get(
                        &world
                            .look_up("cron.scheduler_delivery_unloaded:_delivery")
                            .await?,
                        "_NON_PUSH_ORIGIN_PLATFORMS",
                    )
                    .await?,
            )
            .await?,
            &world
                .look_up("cron.scheduler_delivery_unloaded:_CORE_HOME_PLATFORMS")
                .await?,
        )
        .await?;
        Ok(list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &saved).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let n = thing_11;
                if !((!contains(world, &core_homes, &n).await?)
                    && (world
                        .call(&platform_registry, "get", Args::new([n.clone()]))
                        .await?
                        .is_none()))
                {
                    continue;
                }
                all_9.push(n.clone());
            }
            all_9
        }))
    })
}

/// `cron.scheduler_delivery_unloaded:_unloaded_home_error`
fn unloaded_home_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let platform_install_hint = world
            .look_up("hermes_cli.left_core_migration:platform_install_hint")
            .await?;
        let remedy = {
            let first_2 = world
                .call(
                    &platform_install_hint,
                    "__call__",
                    Args::new([platform_name.clone()]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(". Install or enable the plugin that provides '");
                    shown_1 += &shown(world, &platform_name, ' ', "").await?;
                    shown_1.push_str("' (`hermes plugins list`)");
                    Val::from(shown_1)
                }
            }
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &platform_name, ' ', "").await?;
            shown_3.push_str(" home channel skipped: no loaded plugin provides the platform");
            shown_3 += &shown(world, &remedy, ' ', "").await?;
            shown_3.push_str(", or remove platforms.");
            shown_3 += &shown(world, &platform_name, ' ', "").await?;
            shown_3.push_str(".home_channel from config.yaml");
            Val::from(shown_3)
        })
    })
}

/// `cron.scheduler_delivery_unloaded:_note_unloaded_homes`
fn note_unloaded_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        let skipped = locals.take("skipped");
        let mut error = Val::None;
        let mut each_1 = Each::of(world, &names).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if !skipped.is_none()
                && (!contains(world, &skipped, &{
                    error = call(
                        world,
                        "cron.scheduler_delivery_unloaded:_unloaded_home_error",
                        Args::new([name.clone()]),
                    )
                    .await?;
                    error.clone()
                })
                .await?)
            {
                world
                    .call(&skipped, "append", Args::new([error.clone()]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery_unloaded:moved_platform_hint`
fn moved_platform_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let platform_registry = world
            .look_up("gateway.platform_registry:platform_registry")
            .await?;
        let platform_install_hint = world
            .look_up("hermes_cli.left_core_migration:platform_install_hint")
            .await?;
        let name = world
            .call(
                &world.call(&platform_name, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(&platform_registry, "get", Args::new([name.clone()]))
                        .await?,
                )
                .await?
            {
                text("")
            } else {
                world
                    .call(
                        &platform_install_hint,
                        "__call__",
                        Args::new([name.clone()]),
                    )
                    .await?
            },
        )
    })
}

/// `cron.scheduler_delivery_unloaded:_primary_registration`
fn primary_registration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_key = locals.take("platform_key");
        let platform_registry = world
            .look_up("gateway.platform_registry:platform_registry")
            .await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        item(
            world,
            &world
                .call(
                    &platform_registry,
                    "snapshot_registration",
                    Args::new([platform_key.clone()]).with(
                        "scope",
                        world
                            .call(
                                &hermes_home_key,
                                "__call__",
                                Args::new([world
                                    .call(&get_default_hermes_root, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?,
                    ),
                )
                .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `cron.scheduler_delivery_unloaded:_moved_platform_ref`
fn moved_platform_ref(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_key = locals.take("platform_key");
        let ref_ = locals.take("ref");
        let entry_parsed_target = world
            .look_up("gateway.outbound.targets:entry_parsed_target")
            .await?;
        let validated_target = world
            .look_up("gateway.outbound.targets:validated_target")
            .await?;
        let entry = call(
            world,
            "cron.scheduler_delivery_unloaded:_primary_registration",
            Args::new([platform_key.clone()]),
        )
        .await?;
        let mut claimed = Val::None;
        if !{
            claimed = world
                .call(
                    &entry_parsed_target,
                    "__call__",
                    Args::new([entry.clone(), platform_key.clone(), ref_.clone()]),
                )
                .await?;
            claimed.clone()
        }
        .is_none()
        {
            return Ok(claimed.clone());
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&ref_, "partition", Args::new([text(":")]))
                .await?,
        )
        .await?;
        let chat_id = part_1;
        let _unused = part_2;
        let thread_id = part_3;
        world
            .call(
                &validated_target,
                "__call__",
                Args::new([
                    entry.clone(),
                    platform_key.clone(),
                    ref_.clone(),
                    chat_id.clone(),
                    {
                        let first_4 = thread_id.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::None
                        }
                    },
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_delivery_unloaded:_saved_home_channel",
        saved_home_channel
    ),
    code!(
        "cron.scheduler_delivery_unloaded:_unloaded_home_platforms",
        unloaded_home_platforms
    ),
    code!(
        "cron.scheduler_delivery_unloaded:_unloaded_home_error",
        unloaded_home_error
    ),
    code!(
        "cron.scheduler_delivery_unloaded:_note_unloaded_homes",
        note_unloaded_homes
    ),
    code!(
        "cron.scheduler_delivery_unloaded:moved_platform_hint",
        moved_platform_hint
    ),
    code!(
        "cron.scheduler_delivery_unloaded:_primary_registration",
        primary_registration
    ),
    code!(
        "cron.scheduler_delivery_unloaded:_moved_platform_ref",
        moved_platform_ref
    ),
];
