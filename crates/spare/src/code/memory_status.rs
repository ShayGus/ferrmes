//! `gateway.memory_status` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.memory_status:collect_memory_status`
fn collect_memory_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let now = locals.take("now");
        let moment = {
            let first_1 = now.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.look_up("gateway.memory_status:datetime").await?,
                        "now",
                        Args::new([world.look_up("gateway.memory_status:UTC").await?]),
                    )
                    .await?
            }
        };
        let status = {
            let new_2 = NewDict::default();
            new_2.put(text("pressure"), text("unknown"));
            new_2.put(text("gateway_rss_mb"), Val::None);
            new_2.put(text("system_total_mb"), Val::None);
            new_2.put(text("system_available_mb"), Val::None);
            new_2.put(text("swap_used_mb"), Val::None);
            new_2.put(text("sampled_at"), Val::None);
            new_2.put(text("last_boot_unclean"), Val::Bool(false));
            new_2.put(text("last_boot_suspected_oom"), Val::Bool(false));
            new_2.put(text("last_boot_watchdog_exit"), Val::Bool(false));
            new_2.put(text("last_boot_memory_starved"), Val::Bool(false));
            new_2.put(text("last_boot_oom_kill"), Val::None);
            new_2.put(text("boot_id"), Val::None);
            new_2.done()
        };
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "gateway.memory_status:_read_state_files",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let heartbeat = part_3;
        let sentinel = part_4;
        if world.is_true(&heartbeat).await? {
            let [part_5, part_6] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "gateway.memory_status:_parse_iso",
                        Args::new([world
                            .call(&heartbeat, "get", Args::new([text("updated_at")]))
                            .await?]),
                    )
                    .await?,
                    world
                        .call(&heartbeat, "get", Args::new([text("mem")]))
                        .await?,
                ]),
            )
            .await?;
            let sampled_at = part_5;
            let mem = part_6;
            if world
                .is_instance(&mem, &world.name("builtins:dict")?)
                .await?
            {
                let mut each_7 = Each::of(
                    world,
                    &Val::tuple([
                        Val::tuple([text("gateway_rss_mb"), text("rss_kib")]),
                        Val::tuple([text("system_total_mb"), text("mem_total_kib")]),
                        Val::tuple([text("system_available_mb"), text("mem_available_kib")]),
                        Val::tuple([text("swap_used_mb"), text("swap_used_kib")]),
                    ]),
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let dst = part_9;
                    let src = part_10;
                    put_item(
                        world,
                        &status,
                        &dst,
                        call(
                            world,
                            "gateway.memory_status:_mb",
                            Args::new([world.call(&mem, "get", Args::new([src.clone()])).await?]),
                        )
                        .await?,
                    )
                    .await?;
                }
                if !sampled_at.is_none() {
                    put_item(
                        world,
                        &status,
                        &text("sampled_at"),
                        world
                            .call(&sampled_at, "isoformat", Args::default())
                            .await?,
                    )
                    .await?;
                    if 'compare: {
                        let side_13 = Val::Int(0);
                        let side_11 = world
                            .call(
                                &op(world, Op::Sub, &moment, &sampled_at).await?,
                                "total_seconds",
                                Args::default(),
                            )
                            .await?;
                        if !(ordered(world, &side_13, &side_11, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_12 = world
                            .look_up("gateway.memory_status:_HEARTBEAT_FRESH_TTL_S")
                            .await?;
                        if !(ordered(world, &side_11, &side_12, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    } {
                        put_item(
                            world,
                            &status,
                            &text("pressure"),
                            call(
                                world,
                                "gateway.memory_status:classify_pressure",
                                Args::new([
                                    world
                                        .call(&mem, "get", Args::new([text("mem_available_kib")]))
                                        .await?,
                                    world
                                        .call(&mem, "get", Args::new([text("mem_total_kib")]))
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                    }
                }
            }
        }
        if world.is_true(&sentinel).await? {
            put_item(
                world,
                &status,
                &text("last_boot_unclean"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&sentinel, "get", Args::new([text("prior_unclean_exit")]))
                        .await?]),
                )
                .await?,
            )
            .await?;
            put_item(
                world,
                &status,
                &text("last_boot_suspected_oom"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&sentinel, "get", Args::new([text("prior_suspected_oom")]))
                        .await?]),
                )
                .await?,
            )
            .await?;
            let scope = world
                .call(&sentinel, "get", Args::new([text("prior_oom_kill_scope")]))
                .await?;
            put_item(
                world,
                &status,
                &text("last_boot_oom_kill"),
                if matches!(
                    world
                        .call(&sentinel, "get", Args::new([text("prior_oom_kill_seen")]))
                        .await?,
                    Val::Bool(true)
                ) && (contains(world, &Val::tuple([text("cgroup"), text("host")]), &scope)
                    .await?)
                {
                    scope.clone()
                } else {
                    Val::None
                },
            )
            .await?;
            let [part_14, part_15] = unpack(
                world,
                &call(
                    world,
                    "gateway.memory_status:_prior_watchdog_flags",
                    Args::new([sentinel.clone()]),
                )
                .await?,
            )
            .await?;
            put_item(world, &status, &text("last_boot_watchdog_exit"), part_14).await?;
            put_item(world, &status, &text("last_boot_memory_starved"), part_15).await?;
            let started_at = world
                .call(&sentinel, "get", Args::new([text("started_at")]))
                .await?;
            put_item(
                world,
                &status,
                &text("boot_id"),
                if world
                    .is_instance(&started_at, &world.name("builtins:str")?)
                    .await?
                    && world.is_true(&started_at).await?
                {
                    started_at.clone()
                } else {
                    Val::None
                },
            )
            .await?;
        }
        Ok(status.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.memory_status:collect_memory_status",
    collect_memory_status
)];
