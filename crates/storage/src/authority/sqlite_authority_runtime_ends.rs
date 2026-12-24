//! `persistence.sqlite.authority._runtime_ends` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._runtime_ends:_profile_home_of`
fn profile_home_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let raw = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([holder.clone(), text("db_path"), text("")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !world.is_true(&raw).await?
            || (equal(world, &raw, &text(":memory:")).await?)
            || world
                .is_true(
                    &world
                        .call(&raw, "startswith", Args::new([text("file:")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        world
            .get(
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_ends:Path",
                    Args::new([raw.clone()]),
                )
                .await?,
                "parent",
            )
            .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:_assert_profile_unowned`
fn assert_profile_unowned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let canonical_home = world
            .look_up("gateway.runtime_ownership:canonical_home")
            .await?;
        let held_by_this_process = world
            .look_up("gateway.runtime_ownership:held_by_this_process")
            .await?;
        let runtime_lock_held_elsewhere = world
            .look_up("gateway.runtime_ownership:runtime_lock_held_elsewhere")
            .await?;
        let live_pid_from_record = world
            .look_up("gateway.status:_live_pid_from_record")
            .await?;
        let read_gateway_lock_record = world
            .look_up("gateway.status:_read_gateway_lock_record")
            .await?;
        let mut home = call(
            world,
            "persistence.sqlite.authority._runtime_ends:_profile_home_of",
            Args::new([holder.clone()]),
        )
        .await?;
        if home.is_none() {
            return Ok(Val::None);
        }
        home = world
            .call(&canonical_home, "__call__", Args::new([home.clone()]))
            .await?;
        let lock_path = op(world, Op::Div, &home, &text("gateway.lock")).await?;
        if world
            .is_true(
                &world
                    .call(&held_by_this_process, "__call__", Args::new([home.clone()]))
                    .await?,
            )
            .await?
            || !(world
                .is_true(&world.call(&lock_path, "exists", Args::default()).await?)
                .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &runtime_lock_held_elsewhere,
                            "__call__",
                            Args::new([home.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let record = world
            .call(
                &read_gateway_lock_record,
                "__call__",
                Args::new([lock_path.clone()]),
            )
            .await?;
        let owner = if world.is_true(&record).await? {
            world
                .call(
                    &live_pid_from_record,
                    "__call__",
                    Args::new([record.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        return Err(raised(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_ends:AuthorityRefusal",
                Args::new([text("ownership_conflict")])
                    .with("field", text("runtime_epoch"))
                    .with("detail", {
                        let mut shown_1 = String::new();
                        shown_1.push_str("profile ");
                        shown_1 += &shown(world, &home, ' ', "").await?;
                        shown_1.push_str(" is owned by ");
                        shown_1 += &shown(
                            world,
                            &if world.is_true(&owner).await? {
                                {
                                    let mut shown_2 = String::new();
                                    shown_2.push_str("pid ");
                                    shown_2 += &shown(world, &owner, ' ', "").await?;
                                    Val::from(shown_2)
                                }
                            } else {
                                text("another process")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.authority._runtime_ends:begin_runtime_epoch`
fn begin_runtime_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let instance_id = locals.shared("instance_id");
        call(
            world,
            "persistence.sqlite.authority._runtime_ends:_text",
            Args::new([instance_id.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._runtime_ends:_assert_profile_unowned",
            Args::new([holder.clone()]),
        )
        .await?;
        let write = world.closure(
            "persistence.sqlite.authority._runtime_ends:begin_runtime_epoch.<locals>.write",
            &[],
            begin_runtime_epoch_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("instance_id", &instance_id)],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:begin_runtime_epoch.<locals>.write`
fn begin_runtime_epoch_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let instance_id = locals.shared("instance_id");
        call(
            world,
            "persistence.sqlite.authority._runtime_ends:activate_for_running_build",
            Args::new([conn.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO runtime_epoch(singleton,epoch,instance_id) VALUES(1,1,?)\n            ON CONFLICT(singleton) DO UPDATE SET epoch=runtime_epoch.epoch+1, instance_id=excluded.instance_id"), Val::tuple([instance_id.get()])])).await?;
        item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("SELECT epoch FROM runtime_epoch WHERE singleton=1")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:current_epoch`
fn current_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut row = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("SELECT epoch FROM runtime_epoch WHERE singleton=1")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority._runtime_ends:_persist_close`
fn persist_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let record = locals.shared("record");
        let close_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.retirement:VIEWER_CLOSE_PREFIX")
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._runtime_ends:_persist_close.<locals>.write",
            &[],
            persist_close_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("CLOSE_PREFIX", &close_prefix),
                ("epoch", &epoch),
                ("record", &record),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_ends:_persist_close.<locals>.write`
fn persist_close_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let close_prefix = locals.shared("CLOSE_PREFIX");
        let epoch = locals.shared("epoch");
        let record = locals.shared("record");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._runtime_ends:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &close_prefix.get(), &session_id.get()).await?, record.get()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_ends:forget_persisted_close`
fn forget_persisted_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let record = locals.shared("record");
        let close_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.retirement:VIEWER_CLOSE_PREFIX")
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._runtime_ends:forget_persisted_close.<locals>.write",
            &[],
            forget_persisted_close_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("CLOSE_PREFIX", &close_prefix),
                ("epoch", &epoch),
                ("record", &record),
                ("session_id", &session_id),
            ],
        );
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&holder, "_execute_write", Args::new([write.clone()]))
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:forget_persisted_close.<locals>.write`
fn forget_persisted_close_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let close_prefix = locals.shared("CLOSE_PREFIX");
        let epoch = locals.shared("epoch");
        let record = locals.shared("record");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._runtime_ends:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        world
            .get(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM state_meta WHERE key=? AND value=?"),
                            Val::tuple([
                                op(world, Op::Add, &close_prefix.get(), &session_id.get()).await?,
                                record.get(),
                            ]),
                        ]),
                    )
                    .await?,
                "rowcount",
            )
            .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:forget_finished_closes`
fn forget_finished_closes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let policy_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
                .await?,
        );
        let close_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.retirement:VIEWER_CLOSE_PREFIX")
                .await?,
        );
        let start = Shared::of(
            op(
                world,
                Op::Add,
                &call(world, "builtins:len", Args::new([close_prefix.get()])).await?,
                &Val::Int(1),
            )
            .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._runtime_ends:forget_finished_closes.<locals>.write",
            &[],
            forget_finished_closes_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("CLOSE_PREFIX", &close_prefix),
                ("POLICY_PREFIX", &policy_prefix),
                ("epoch", &epoch),
                ("start", &start),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:forget_finished_closes.<locals>.write`
fn forget_finished_closes_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let close_prefix = locals.shared("CLOSE_PREFIX");
        let policy_prefix = locals.shared("POLICY_PREFIX");
        let epoch = locals.shared("epoch");
        let start = locals.shared("start");
        call(
            world,
            "persistence.sqlite.authority._runtime_ends:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        world.get(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._runtime_ends:_FINISHED_CLOSES_SQL").await?, Val::tuple([policy_prefix.get(), start.get(), op(world, Op::Add, &close_prefix.get(), &text("%")).await?, start.get(), start.get()])])).await?, "rowcount").await
    })
}

/// `persistence.sqlite.authority._runtime_ends:stored_close`
fn stored_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let close_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:VIEWER_CLOSE_PREFIX")
            .await?;
        world
            .call(
                &holder,
                "get_meta",
                Args::new([op(world, Op::Add, &close_prefix, &session_id).await?]),
            )
            .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:stored_closes`
fn stored_closes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let close_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:VIEWER_CLOSE_PREFIX")
            .await?;
        let mut stored = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            stored = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT key, value FROM state_meta WHERE key LIKE ?"),
                                Val::tuple([op(world, Op::Add, &close_prefix, &text("%")).await?]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &stored).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let key = part_7;
                let record = part_8;
                all_4.push(Val::tuple([
                    item(
                        world,
                        &key,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([close_prefix.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    record.clone(),
                ]));
            }
            all_4
        }))
    })
}

/// `persistence.sqlite.authority._runtime_ends:pending_ledger_status`
fn pending_ledger_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let key = locals.take("key");
        let mut row = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
row = call(world, "builtins:next", Args::new([call(world, "builtins:iter", Args::new([world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._runtime_ends:_CANONICAL_PENDING_SQL").await?, Val::tuple([key.clone(), key.clone()])])).await?])).await?, Val::None])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            item(world, &row, &Val::Int(0)).await?
        })
    })
}

/// `persistence.sqlite.authority._runtime_ends:_end_unless_ledger_busy`
fn end_unless_ledger_busy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let session_key = locals.shared("session_key");
        let end_reason = locals.shared("end_reason");
        let local_lineage_owner = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.local:local_lineage_owner")
                .await?,
        );
        let end_and_bump = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.sessions:_end_and_bump")
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._runtime_ends:_end_unless_ledger_busy.<locals>.write",
            &[],
            end_unless_ledger_busy_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("_end_and_bump", &end_and_bump),
                ("end_reason", &end_reason),
                ("holder", &holder),
                ("local_lineage_owner", &local_lineage_owner),
                ("session_id", &session_id),
                ("session_key", &session_key),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:_end_unless_ledger_busy.<locals>.write`
fn end_unless_ledger_busy_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let end_and_bump = locals.shared("_end_and_bump");
        let end_reason = locals.shared("end_reason");
        let holder = locals.shared("holder");
        let local_lineage_owner = locals.shared("local_lineage_owner");
        let session_id = locals.shared("session_id");
        let session_key = locals.shared("session_key");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT chat_id FROM sessions WHERE id=?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let ids = set(
            world,
            vec![
                session_id.get(),
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = session_key.get();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            ],
        )
        .await?;
        if !row.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = item(world, &row, &Val::Int(0)).await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "startswith",
                            Args::new([text("local-")]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &ids,
                    "add",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &ids,
                "add",
                Args::new([world
                    .call(
                        &local_lineage_owner.get(),
                        "__call__",
                        Args::new([conn.clone(), session_id.get()]),
                    )
                    .await?]),
            )
            .await?;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:filter",
                Args::new([Val::None, ids.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let sid = thing_4;
            if !world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._runtime_ends:_CANONICAL_PENDING_SQL").await?, Val::tuple([sid.clone(), sid.clone()])])).await?, "fetchone", Args::default()).await?.is_none() {
return Ok(Val::Bool(false));
}
        }
        world.call(&end_and_bump.get(), "__call__", Args::new([holder.get(), conn.clone(), text("UPDATE sessions SET ended_at = ?, end_reason = ? WHERE id = ? AND ended_at IS NULL"), Val::tuple([call(world, "time:time", Args::default()).await?, end_reason.get(), session_id.get()]), session_id.get(), end_reason.get()])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.authority._runtime_ends:finalize_webhook`
fn finalize_webhook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.take("session_id");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let admission_epoch = locals.shared("admission_epoch");
        let reason = locals.shared("reason");
        let end_and_bump = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.sessions:_end_and_bump")
                .await?,
        );
        let sid = Shared::of(session_id.clone());
        let write = world.closure(
            "persistence.sqlite.authority._runtime_ends:finalize_webhook.<locals>.write",
            &[],
            finalize_webhook_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("_end_and_bump", &end_and_bump),
                ("admission_epoch", &admission_epoch),
                ("admission_id", &admission_id),
                ("epoch", &epoch),
                ("generation", &generation),
                ("holder", &holder),
                ("reason", &reason),
                ("sid", &sid),
            ],
        );
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._runtime_ends:finalize_webhook.<locals>.write`
fn finalize_webhook_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let end_and_bump = locals.shared("_end_and_bump");
        let admission_epoch = locals.shared("admission_epoch");
        let admission_id = locals.shared("admission_id");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        let holder = locals.shared("holder");
        let reason = locals.shared("reason");
        let sid = locals.shared("sid");
        world.call(&end_and_bump.get(), "__call__", Args::new([holder.get(), conn.clone(), text("\n            UPDATE sessions SET ended_at=?, end_reason=?\n            WHERE id=? AND ended_at IS NULL AND runtime_generation=?\n              AND EXISTS (SELECT 1 FROM runtime_epoch WHERE singleton=1 AND epoch=?)\n              AND EXISTS (SELECT 1 FROM session_admissions WHERE admission_id=?\n                AND target_session_id=? AND status='terminal' AND generation=? AND owner_epoch=?)\n              AND NOT EXISTS (SELECT 1 FROM session_admissions WHERE target_session_id=? AND status!='terminal')\n            "), Val::tuple([call(world, "time:time", Args::default()).await?, reason.get(), sid.get(), generation.get(), epoch.get(), admission_id.get(), sid.get(), generation.get(), admission_epoch.get(), sid.get()]), sid.get(), reason.get()])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._runtime_ends:_profile_home_of",
        profile_home_of
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:_assert_profile_unowned",
        assert_profile_unowned
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:begin_runtime_epoch",
        begin_runtime_epoch
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:begin_runtime_epoch.<locals>.write",
        begin_runtime_epoch_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:current_epoch",
        current_epoch
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:_persist_close",
        persist_close
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:_persist_close.<locals>.write",
        persist_close_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:forget_persisted_close",
        forget_persisted_close
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:forget_persisted_close.<locals>.write",
        forget_persisted_close_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:forget_finished_closes",
        forget_finished_closes
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:forget_finished_closes.<locals>.write",
        forget_finished_closes_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:stored_close",
        stored_close
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:stored_closes",
        stored_closes
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:pending_ledger_status",
        pending_ledger_status
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:_end_unless_ledger_busy",
        end_unless_ledger_busy
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:_end_unless_ledger_busy.<locals>.write",
        end_unless_ledger_busy_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:finalize_webhook",
        finalize_webhook
    ),
    code!(
        "persistence.sqlite.authority._runtime_ends:finalize_webhook.<locals>.write",
        finalize_webhook_write
    ),
];
