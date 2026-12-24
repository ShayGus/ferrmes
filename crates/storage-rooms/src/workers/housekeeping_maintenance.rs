//! `persistence.housekeeping.maintenance` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.housekeeping.maintenance:_digest_values`
fn digest_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        let h = call(
            world,
            "hashlib:blake2b",
            Args::default().with("digest_size", Val::Int(12)),
        )
        .await?;
        world
            .call(
                &h,
                "update",
                Args::new([world
                    .call(
                        &call(world, "builtins:repr", Args::new([values.clone()])).await?,
                        "encode",
                        Args::new([text("utf-8"), text("backslashreplace")]),
                    )
                    .await?]),
            )
            .await?;
        world.call(&h, "digest", Args::default()).await
    })
}

/// `persistence.housekeeping.maintenance:session_fingerprints`
fn session_fingerprints(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let fields = locals.take("fields");
        let id_idx = world
            .call(&fields, "index", Args::new([text("id")]))
            .await?;
        let placement_indices = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([fields.clone()])).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let i = part_4;
                    let col = part_5;
                    if !(contains(
                        world,
                        &world
                            .look_up(
                                "persistence.housekeeping.maintenance:SESSION_PLACEMENT_FIELDS",
                            )
                            .await?,
                        &col,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(i.clone());
                }
                all_1
            })]),
        )
        .await?;
        let msg_idx = if contains(world, &fields, &text("message_count")).await? {
            world
                .call(&fields, "index", Args::new([text("message_count")]))
                .await?
        } else {
            Val::Int(-1)
        };
        let end_idx = if contains(world, &fields, &text("end_reason")).await? {
            world
                .call(&fields, "index", Args::new([text("end_reason")]))
                .await?
        } else {
            Val::Int(-1)
        };
        let parent_idx = if contains(world, &fields, &text("parent_session_id")).await? {
            world
                .call(&fields, "index", Args::new([text("parent_session_id")]))
                .await?
        } else {
            Val::Int(-1)
        };
        let result = NewDict::default().done();
        let mut each_6 = Each::of(world, &rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let mut row = thing_7;
            row = call(world, "builtins:tuple", Args::new([row.clone()])).await?;
            let sid = item(world, &row, &id_idx).await?;
            if !world.is_true(&sid).await? {
                continue;
            }
            let mut placement_vals = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &placement_indices).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let i = thing_10;
                        all_8.push(item(world, &row, &i).await?);
                    }
                    all_8
                })]),
            )
            .await?;
            if ordered(world, &msg_idx, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                placement_vals = Val::tuple({
                    let mut all_11 = Vec::new();
                    all_11.extend(world.items(&placement_vals).await?);
                    all_11.push(
                        call(
                            world,
                            "builtins:bool",
                            Args::new([Val::Bool(
                                ordered(
                                    world,
                                    &{
                                        let first_12 = item(world, &row, &msg_idx).await?;
                                        if world.is_true(&first_12).await? {
                                            first_12
                                        } else {
                                            Val::Int(0)
                                        }
                                    },
                                    &Val::Int(0),
                                    std::cmp::Ordering::is_gt,
                                )
                                .await?,
                            )]),
                        )
                        .await?,
                    );
                    all_11
                });
            }
            let new_15 = call(
                world,
                "persistence.housekeeping.maintenance:SessionFingerprint",
                Args::default()
                    .with(
                        "content",
                        call(
                            world,
                            "persistence.housekeeping.maintenance:_digest_values",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "placement",
                        call(
                            world,
                            "persistence.housekeeping.maintenance:_digest_values",
                            Args::new([placement_vals.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "end_reason",
                        if ordered(world, &end_idx, &Val::Int(0), std::cmp::Ordering::is_ge).await?
                        {
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_13 = item(world, &row, &end_idx).await?;
                                    if world.is_true(&first_13).await? {
                                        first_13
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?
                        } else {
                            text("")
                        },
                    )
                    .with(
                        "parent_session_id",
                        if ordered(world, &parent_idx, &Val::Int(0), std::cmp::Ordering::is_ge)
                            .await?
                        {
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_14 = item(world, &row, &parent_idx).await?;
                                    if world.is_true(&first_14).await? {
                                        first_14
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?
                        } else {
                            text("")
                        },
                    ),
            )
            .await?;
            put_item(
                world,
                &result,
                &call(world, "builtins:str", Args::new([sid.clone()])).await?,
                new_15,
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `persistence.housekeeping.maintenance:SessionExportRow.as_dict`
fn session_export_row_as_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let out = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &item(
                    world,
                    &call(
                        world,
                        "persistence.housekeeping.maintenance:fields",
                        Args::new([this.clone()]),
                    )
                    .await?,
                    &slice(world, Val::None, Val::Int(-3), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let f = thing_3;
                new_1.put(
                    world.get(&f, "name").await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), world.get(&f, "name").await?]),
                    )
                    .await?,
                );
            }
            new_1.done()
        };
        let extras = Val::tuple([
            Val::tuple([text("last_active"), world.get(&this, "last_active").await?]),
            Val::tuple([text("_reset_from"), world.get(&this, "reset_from").await?]),
            Val::tuple([
                text("_branched_from"),
                world.get(&this, "branched_from").await?,
            ]),
        ]);
        world
            .call(
                &out,
                "update",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &extras).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let key = part_7;
                        let value = part_8;
                        if !!value.is_none() {
                            continue;
                        }
                        all_4.push(Val::tuple([key.clone(), value.clone()]));
                    }
                    all_4
                })]),
            )
            .await?;
        Ok(out.clone())
    })
}

/// `persistence.housekeeping.maintenance:ForeignOrigin.__post_init__`
fn foreign_origin_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "tool").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("ForeignOrigin.tool must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if !(world.is_true(&world.get(&this, "path").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("ForeignOrigin.path must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.housekeeping.maintenance:ForeignOrigin.as_dict`
fn foreign_origin_as_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("tool"), world.get(&this, "tool").await?);
            new_1.put(text("path"), world.get(&this, "path").await?);
            new_1.put(
                text("foreign_session_id"),
                world.get(&this, "foreign_session_id").await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.housekeeping.maintenance:ForeignTurn.__post_init__`
fn foreign_turn_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "role").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("ForeignTurn.role must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.prune_sessions`
fn session_maintenance_prune_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.prune_empty_ghost_sessions`
fn session_maintenance_prune_empty_ghost_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.prune_stale_open_empty_sessions`
fn session_maintenance_prune_stale_open_empty_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.sweep_orphaned_sessions`
fn session_maintenance_sweep_orphaned_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.compact_settled_results`
fn session_maintenance_compact_settled_results(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.auto_archive_lineage`
fn session_maintenance_auto_archive_lineage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.import_foreign_history`
fn session_maintenance_import_foreign_history(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.register_backend_heartbeat`
fn session_maintenance_register_backend_heartbeat(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.clear_backend_heartbeat`
fn session_maintenance_clear_backend_heartbeat(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.import_sessions`
fn session_maintenance_import_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.list_prune_candidates`
fn session_maintenance_list_prune_candidates(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.count_prune_matches`
fn session_maintenance_count_prune_matches(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.count_open_prune_matches`
fn session_maintenance_count_open_prune_matches(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.prune_reclaim_estimate`
fn session_maintenance_prune_reclaim_estimate(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.list_idle_archive_candidates`
fn session_maintenance_list_idle_archive_candidates(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.export_session`
fn session_maintenance_export_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.export_session_lineage`
fn session_maintenance_export_session_lineage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.export_all`
fn session_maintenance_export_all(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.assert_export_safe`
fn session_maintenance_assert_export_safe(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.find_foreign_import`
fn session_maintenance_find_foreign_import(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.session_projection_revision`
fn session_maintenance_session_projection_revision(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.session_projection_digest`
fn session_maintenance_session_projection_digest(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.session_change_window`
fn session_maintenance_session_change_window(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.retained_tree_is_live`
fn session_maintenance_retained_tree_is_live(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.maintenance:SessionMaintenance.tree_served_sessions`
fn session_maintenance_tree_served_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.housekeeping.maintenance:_digest_values",
        digest_values
    ),
    code!(
        "persistence.housekeeping.maintenance:session_fingerprints",
        session_fingerprints
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionExportRow.as_dict",
        session_export_row_as_dict
    ),
    code!(
        "persistence.housekeeping.maintenance:ForeignOrigin.__post_init__",
        foreign_origin_post_init
    ),
    code!(
        "persistence.housekeeping.maintenance:ForeignOrigin.as_dict",
        foreign_origin_as_dict
    ),
    code!(
        "persistence.housekeeping.maintenance:ForeignTurn.__post_init__",
        foreign_turn_post_init
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.prune_sessions",
        session_maintenance_prune_sessions
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.prune_empty_ghost_sessions",
        session_maintenance_prune_empty_ghost_sessions
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.prune_stale_open_empty_sessions",
        session_maintenance_prune_stale_open_empty_sessions
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.sweep_orphaned_sessions",
        session_maintenance_sweep_orphaned_sessions
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.compact_settled_results",
        session_maintenance_compact_settled_results
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.auto_archive_lineage",
        session_maintenance_auto_archive_lineage
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.import_foreign_history",
        session_maintenance_import_foreign_history
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.register_backend_heartbeat",
        session_maintenance_register_backend_heartbeat
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.clear_backend_heartbeat",
        session_maintenance_clear_backend_heartbeat
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.import_sessions",
        session_maintenance_import_sessions
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.list_prune_candidates",
        session_maintenance_list_prune_candidates
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.count_prune_matches",
        session_maintenance_count_prune_matches
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.count_open_prune_matches",
        session_maintenance_count_open_prune_matches
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.prune_reclaim_estimate",
        session_maintenance_prune_reclaim_estimate
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.list_idle_archive_candidates",
        session_maintenance_list_idle_archive_candidates
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.export_session",
        session_maintenance_export_session
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.export_session_lineage",
        session_maintenance_export_session_lineage
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.export_all",
        session_maintenance_export_all
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.assert_export_safe",
        session_maintenance_assert_export_safe
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.find_foreign_import",
        session_maintenance_find_foreign_import
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.session_projection_revision",
        session_maintenance_session_projection_revision
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.session_projection_digest",
        session_maintenance_session_projection_digest
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.session_change_window",
        session_maintenance_session_change_window
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.retained_tree_is_live",
        session_maintenance_retained_tree_is_live
    ),
    code!(
        "persistence.housekeeping.maintenance:SessionMaintenance.tree_served_sessions",
        session_maintenance_tree_served_sessions
    ),
];
