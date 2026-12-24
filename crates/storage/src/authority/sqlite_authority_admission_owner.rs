//! `persistence.sqlite.authority._admission_owner` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._admission_owner:authorize_admission`
fn authorize_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let replaces = locals.take("replaces");
        let supersedes = locals.take("supersedes");
        let api_target = locals.take("api_target");
        let rewrite = locals.take("rewrite");
        let hosted = locals.take("hosted");
        let fold = locals.take("fold");
        if !replaces.is_none() {
            call(
                world,
                "persistence.sqlite.authority._admission_owner:retire_replaced_input",
                Args::new([
                    conn.clone(),
                    world.get(&replaces, "admission_id").await?,
                    call(
                        world,
                        "persistence.sqlite.authority._admission_owner:replacement_binding",
                        Args::new([principal_id.clone(), session_id.clone(), request_id.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        if !supersedes.is_none() {
            call(
                world,
                "persistence.sqlite.authority._admission_owner:_replace_queued",
                Args::new([conn.clone(), supersedes.clone(), session_id.clone()]),
            )
            .await?;
        }
        if !api_target.is_none() {
            call(
                world,
                "persistence.sqlite.authority._admission_owner:_admit_target",
                Args::new([
                    session_id.clone(),
                    request_id.clone(),
                    call(
                        world,
                        "builtins:dict",
                        Args::new([world.get(&api_target, "settings").await?]),
                    )
                    .await?,
                    conn.clone(),
                ])
                .with("client_key", world.get(&api_target, "client_key").await?),
            )
            .await?;
        }
        if !rewrite.is_none() {
            call(
                world,
                "persistence.sqlite.authority._admission_owner:_retry_rewrite",
                Args::new([holder.clone(), conn.clone(), rewrite.clone()]),
            )
            .await?;
        }
        if !hosted.is_none() {
            call(
                world,
                "persistence.sqlite.authority._admission_owner:_hosted_authorize_write",
                Args::new([conn.clone(), epoch.clone(), hosted.clone()]),
            )
            .await?;
        }
        if !fold.is_none() {
            call(
                world,
                "persistence.sqlite.authority._admission_owner:_fold_queued",
                Args::new([
                    conn.clone(),
                    world.get(&fold, "admission_id").await?,
                    session_id.clone(),
                    world.get(&fold, "skip_ids").await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:_replace_queued`
fn replace_queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let session_id = locals.take("session_id");
        let changed = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='terminal',outcome='cancelled' WHERE admission_id=? AND target_session_id=? AND status='queued'"), Val::tuple([admission_id.clone(), session_id.clone()])])).await?, "rowcount").await?;
        if !equal(world, &changed, &Val::Int(1)).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_owner:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:_fold_queued`
fn fold_queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let session_id = locals.take("session_id");
        let skip = locals.take("skip");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT seq, payload_json FROM session_admissions WHERE admission_id=? AND target_session_id=? AND status='queued'"), Val::tuple([admission_id.clone(), session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let later = {
            let first_1 = row.clone();
            if world.is_true(&first_1).await? {
                world.call(&world.call(&conn, "execute", Args::new([text("SELECT admission_id FROM session_admissions WHERE target_session_id=? AND status='queued' AND seq>?"), Val::tuple([session_id.clone(), item(world, &row, &Val::Int(0)).await?])])).await?, "fetchall", Args::default()).await?
            } else {
                first_1
            }
        };
        if row.is_none() || {
            let mut found_2 = false;
            let mut each_4 = Each::of(world, &later).await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let other = thing_5;
                if !contains(world, &skip, &item(world, &other, &Val::Int(0)).await?).await? {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_owner:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.authority._admission_owner:_replace_queued",
            Args::new([conn.clone(), admission_id.clone(), session_id.clone()]),
        )
        .await?;
        let payload = call(
            world,
            "persistence.sqlite.authority._admission_owner:folded_payload",
            Args::new([call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(1)).await?]),
            )
            .await?]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE session_admissions SET payload_json=? WHERE admission_id=?"),
                    Val::tuple([
                        call(
                            world,
                            "persistence.sqlite.authority._admission_owner:_sqlite_payload_json",
                            Args::new([payload.clone()]),
                        )
                        .await?,
                        admission_id.clone(),
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:_admit_target`
fn admit_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let settings = locals.take("settings");
        let conn = locals.take("conn");
        let client_key = locals.take("client_key");
        call(
            world,
            "persistence.sqlite.authority._admission_owner:_one_target",
            Args::new([session_id.clone(), request_id.clone(), conn.clone()])
                .with("client_key", client_key.clone()),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._admission_owner:_SETTINGS_PREFIX").await?, &session_id).await?, call(world, "persistence.sqlite.authority._admission_owner:_json", Args::new([settings.clone()])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:_one_target`
fn one_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let conn = locals.take("conn");
        let client_key = locals.take("client_key");
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE principal_id='api' AND request_id=? AND target_session_id!=? LIMIT 1"), Val::tuple([request_id.clone(), session_id.clone()])])).await?, "fetchone", Args::default()).await?).await? {
return Err(raised(world, &call(world, "persistence.sqlite.authority._admission_owner:AuthorityRefusal", Args::new([text("admission_conflict")])).await?).await);
}
        if !world.is_true(&client_key).await? {
            return Ok(Val::None);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_owner:terminal_api_admissions",
                    Args::new([conn.clone(), request_id.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let row = thing_4;
                if !equal(
                    world,
                    &item(world, &row, &text("target_session_id")).await?,
                    &session_id,
                )
                .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_owner:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:_retry_rewrite`
fn retry_rewrite(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let rewrite = locals.take("rewrite");
        let mut done_1 = block(async {
if world.is_instance(&rewrite, &world.look_up("persistence.sqlite.authority._admission_owner:CarrierRewind").await?).await? {
let rewind_in_transaction = world.look_up("persistence.sqlite.conversation._store.mutation_transcript:rewind_in_transaction").await?;
world.call(&rewind_in_transaction, "__call__", Args::new([holder.clone(), conn.clone(), world.get(&rewrite, "session_id").await?, world.get(&rewrite, "target_row_id").await?]).with("preserve_compaction_handoff", Val::Bool(true)).with("expected_active_ids", call(world, "builtins:list", Args::new([world.get(&rewrite, "expected_active_ids").await?])).await?).with("expected_target_content", world.get(&rewrite, "expected_target_content").await?)).await?;
} else if world.is_instance(&rewrite, &world.look_up("persistence.sqlite.authority._admission_owner:ActiveReplace").await?).await? {
let replace_messages_in_transaction = world.look_up("persistence.sqlite.conversation._store.messages:replace_messages_in_transaction").await?;
world.call(&replace_messages_in_transaction, "__call__", Args::new([holder.clone(), conn.clone(), world.get(&rewrite, "session_id").await?, list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.get(&rewrite, "messages").await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let m = thing_4;
all_2.push(call(world, "builtins:dict", Args::new([m.clone()])).await?);
}
all_2 })]).with("active_only", Val::Bool(true)).with("reject_active_turn_lease", Val::Bool(true)).with("expected_active_ids", call(world, "builtins:list", Args::new([world.get(&rewrite, "expected_active_ids").await?])).await?)).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world
                        .look_up("persistence.sqlite.authority._admission_owner:AuthorityRefusal")
                        .await?,
                    world.look_up("sqlite3:OperationalError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_5.clone());
                })
                .await;
            } else if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.authority._admission_owner:RetryRewriteRefused",
                            Args::new([
                                world.get(&rewrite, "session_id").await?,
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:_hosted_authorize_write`
fn hosted_authorize_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let guard = locals.take("guard");
        let member_authorized_locked = world
            .look_up("persistence.sqlite.gateway.hosted_rooms:_member_authorized_locked")
            .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_owner:_epoch",
            Args::new([conn.clone(), epoch.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &member_authorized_locked,
                        "__call__",
                        Args::new([conn.clone(), guard.clone()]).with("operation", text("submit")),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_owner:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:close_discarded_turn`
fn close_discarded_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let row = locals.take("row");
        let notice = locals.take("notice");
        let replace_after = locals.take("replace_after");
        let display_metadata = locals.take("display_metadata");
        let time = world.look_up("time").await?;
        let failed_turn_display_kind = world
            .look_up("session_rules.turns:FAILED_TURN_DISPLAY_KIND")
            .await?;
        let partial_failed_turn_notice = world
            .look_up("session_rules.turns:PARTIAL_FAILED_TURN_NOTICE")
            .await?;
        let needs_discard_boundary = world
            .look_up("session_rules.turns:needs_discard_boundary")
            .await?;
        let append_messages_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.messages:_append_messages_in_transaction",
            )
            .await?;
        let encode_display_metadata = world
            .look_up("persistence.sqlite.conversation._store.messages:_encode_display_metadata")
            .await?;
        let canonical_chain = world
            .look_up("persistence.sqlite.authority._admission_store:_canonical_chain")
            .await?;
        let local_physical_target = world
            .look_up("persistence.sqlite.authority._local:local_physical_target")
            .await?;
        let target = item(
            world,
            &world
                .call(
                    &canonical_chain,
                    "__call__",
                    Args::new([
                        conn.clone(),
                        world
                            .call(
                                &local_physical_target,
                                "__call__",
                                Args::new([
                                    conn.clone(),
                                    item(world, &row, &text("target_session_id")).await?,
                                ]),
                            )
                            .await?,
                    ]),
                )
                .await?,
            &Val::Int(-1),
        )
        .await?;
        let tail = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role, tool_calls, id, display_kind FROM messages WHERE session_id=? AND active=1 AND role NOT IN ('session_meta','system') ORDER BY id DESC LIMIT 1"), Val::tuple([target.clone()])])).await?, "fetchone", Args::default()).await?;
        if !notice.is_none()
            && (is_same(
                &call(world, "builtins:type", Args::new([replace_after.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            && !tail.is_none()
            && (equal(
                world,
                &item(world, &tail, &Val::Int(0)).await?,
                &text("assistant"),
            )
            .await?)
            && (equal(
                world,
                &item(world, &tail, &Val::Int(3)).await?,
                &failed_turn_display_kind,
            )
            .await?)
            && (ordered(
                world,
                &item(world, &tail, &Val::Int(2)).await?,
                &replace_after,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE messages SET content=?, display_metadata=? WHERE id=?"),
                        Val::tuple([
                            notice.clone(),
                            world
                                .call(
                                    &encode_display_metadata,
                                    "__call__",
                                    Args::new([display_metadata.clone()]),
                                )
                                .await?,
                            item(world, &tail, &Val::Int(2)).await?,
                        ]),
                    ]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        if notice.is_none()
            && (tail.is_none()
                || !(world
                    .is_true(
                        &world
                            .call(
                                &needs_discard_boundary,
                                "__call__",
                                Args::new([
                                    item(world, &tail, &Val::Int(0)).await?,
                                    item(world, &tail, &Val::Int(2)).await?,
                                    item(world, &row, &text("transcript_mark")).await?,
                                ])
                                .with(
                                    "has_tool_calls",
                                    Val::Bool(
                                        !contains(
                                            world,
                                            &Val::tuple([Val::None, text(""), text("[]")]),
                                            &item(world, &tail, &Val::Int(1)).await?,
                                        )
                                        .await?,
                                    ),
                                ),
                            )
                            .await?,
                    )
                    .await?))
        {
            return Ok(Val::Bool(false));
        }
        let boundary = {
            let new_1 = NewDict::default();
            new_1.put(text("role"), text("assistant"));
            new_1.put(text("content"), {
                let first_2 = notice.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    partial_failed_turn_notice.clone()
                }
            });
            new_1.put(
                text("timestamp"),
                world.call(&time, "time", Args::default()).await?,
            );
            new_1.put(text("display_kind"), failed_turn_display_kind.clone());
            new_1.done()
        };
        if world.is_true(&display_metadata).await? {
            put_item(
                world,
                &boundary,
                &text("display_metadata"),
                display_metadata.clone(),
            )
            .await?;
        }
        world
            .call(
                &append_messages_in_transaction,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    target.clone(),
                    list(vec![boundary.clone()]),
                ]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.authority._admission_owner:_mark_unknown`
fn mark_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let transfers = locals.shared("transfers");
        let write = world.closure(
            "persistence.sqlite.authority._admission_owner:_mark_unknown.<locals>.write",
            &[],
            mark_unknown_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("admission_id", &admission_id),
                ("epoch", &epoch),
                ("generation", &generation),
                ("transfers", &transfers),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_owner:_mark_unknown.<locals>.write`
fn mark_unknown_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        let transfers = locals.shared("transfers");
        call(
            world,
            "persistence.sqlite.authority._admission_owner:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let current = call(
            world,
            "persistence.sqlite.authority._admission_owner:_admission",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        if (!equal(
            world,
            &item(world, &current, &text("owner_epoch")).await?,
            &epoch.get(),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &current, &text("generation")).await?,
                &generation.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_owner:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if contains(
            world,
            &set(world, vec![text("terminal"), text("unknown")]).await?,
            &item(world, &current, &text("status")).await?,
        )
        .await?
        {
            return item(world, &current, &text("status")).await;
        }
        if !equal(
            world,
            &item(world, &current, &text("status")).await?,
            &text("started"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_owner:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.authority._admission_owner:_execution_rows",
                Args::new([conn.clone(), current.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let member = thing_2;
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='unknown' WHERE admission_id=? AND status='started'"), Val::tuple([item(world, &member, &text("admission_id")).await?])])).await?;
        }
        call(
            world,
            "persistence.sqlite.authority._admission_owner:settle_steer_transfers",
            Args::new([conn.clone()])
                .with("epoch", epoch.get())
                .with("generation", generation.get())
                .with("transfers", transfers.get())
                .with("outcome", text("unknown")),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    Val::tuple([item(world, &current, &text("target_session_id")).await?]),
                ]),
            )
            .await?;
        Ok(text("unknown"))
    })
}

/// `persistence.sqlite.authority._admission_owner:finish_result_precheck`
fn finish_result_precheck(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
call(world, "persistence.sqlite.authority._admission_owner:_epoch", Args::new([conn.clone(), epoch.clone()])).await?;
let current = call(world, "persistence.sqlite.authority._admission_owner:_admission", Args::new([conn.clone(), admission_id.clone()])).await?;
if (!equal(world, &item(world, &current, &text("owner_epoch")).await?, &epoch).await?) || (!equal(world, &item(world, &current, &text("generation")).await?, &generation).await?) {
return Err(raised(world, &call(world, "persistence.sqlite.authority._admission_owner:AuthorityRefusal", Args::new([text("stale_generation")])).await?).await);
}
if equal(world, &item(world, &current, &text("status")).await?, &text("terminal")).await? {
let saved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._admission_owner:RESULT_PREFIX").await?, &admission_id).await?])])).await?, "fetchone", Args::default()).await?;
if saved.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.authority._admission_owner:AuthorityRefusal", Args::new([text("storage_unavailable")])).await?).await);
}
return Ok(Flow::Return(Val::tuple([call(world, "persistence.sqlite.authority._admission_owner:_row", Args::new([current.clone()])).await?, call(world, "persistence.sqlite.authority._admission_owner:load_result", Args::new([item(world, &saved, &Val::Int(0)).await?])).await?])));
}
return Ok(Flow::Return(Val::tuple([call(world, "persistence.sqlite.authority._admission_owner:_row", Args::new([current.clone()])).await?, Val::None])));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:admission_result`
fn admission_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let admission_id = locals.take("admission_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let row = call(world, "persistence.sqlite.authority._admission_owner:_admission", Args::new([conn.clone(), admission_id.clone()])).await?;
if !equal(world, &item(world, &row, &text("status")).await?, &text("terminal")).await? {
return Ok(Flow::Return(Val::None));
}
let saved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._admission_owner:RESULT_PREFIX").await?, &admission_id).await?])])).await?, "fetchone", Args::default()).await?;
return Ok(Flow::Return(if world.is_true(&saved).await? { Val::tuple([call(world, "persistence.sqlite.authority._admission_owner:_row", Args::new([row.clone()])).await?, call(world, "persistence.sqlite.authority._admission_owner:load_result", Args::new([item(world, &saved, &Val::Int(0)).await?])).await?]) } else { Val::None }));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:match_admissions`
fn match_admissions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let request_id = locals.take("request_id");
        let admission_id = locals.take("admission_id");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let include_retired = locals.take("include_retired");
        let given = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("principal_id"), principal_id.clone()]),
                    Val::tuple([text("target_session_id"), session_id.clone()]),
                    Val::tuple([text("request_id"), request_id.clone()]),
                    Val::tuple([text("admission_id"), admission_id.clone()]),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let column = part_4;
                let value = part_5;
                if !!value.is_none() {
                    continue;
                }
                all_1.push(Val::tuple([column.clone(), value.clone()]));
            }
            all_1
        });
        let where_ = world
            .call(
                &text(" AND "),
                "join",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &given).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let column = part_9;
                        let _unused = part_10;
                        all_6.push({
                            let mut shown_11 = String::new();
                            shown_11 += &shown(world, &column, ' ', "").await?;
                            shown_11.push_str("=?");
                            Val::from(shown_11)
                        });
                    }
                    all_6
                })]),
            )
            .await?;
        let mut rows = Val::None;
        let scope_12 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_14 = enter(world, &scope_12).await?;
        let done_13 = block(async {
let conn = entered_14;
rows = list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("SELECT * FROM session_admissions"), &if world.is_true(&where_).await? { op(world, Op::Add, &text(" WHERE "), &where_).await? } else { text("") }).await?, &text(" ORDER BY seq")).await?, list({ let mut all_18 = Vec::new();
let mut each_19 = Each::of(world, &given).await?;
while let Some(thing_20) = each_19.next(world).await? {
let [part_21, part_22] = unpack(world, &thing_20).await?;
let _unused = part_21;
let value = part_22;
all_18.push(value.clone());
}
all_18 })])).await?).await?;
while let Some(thing_17) = each_16.next(world).await? {
let row = thing_17;
all_15.push(call(world, "persistence.sqlite.authority._admission_owner:_row", Args::new([row.clone()])).await?);
}
all_15 });
if world.is_true(&include_retired).await? && !request_id.is_none() {
world.call(&rows, "extend", Args::new([list({ let mut all_23 = Vec::new();
let mut each_24 = Each::of(world, &call(world, "persistence.sqlite.authority._admission_owner:terminal_api_admissions", Args::new([conn.clone(), request_id.clone()])).await?).await?;
while let Some(thing_25) = each_24.next(world).await? {
let row = thing_25;
if !({ let mut found_26 = true;
let mut each_28 = Each::of(world, &given).await?;
'search_27: while let Some(thing_29) = each_28.next(world).await? {
let [part_30, part_31] = unpack(world, &thing_29).await?;
let column = part_30;
let value = part_31;
if !(equal(world, &item(world, &row, &column).await?, &value).await?) {
found_26 = false;
break 'search_27;
}
}
found_26 }) { continue; }
all_23.push(call(world, "persistence.sqlite.authority._admission_owner:_row", Args::new([row.clone()])).await?);
}
all_23 })])).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_12, done_13).await?;
        Ok(rows.clone())
    })
}

/// `persistence.sqlite.authority._admission_owner:pending_targets`
fn pending_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut statuses = locals.take("statuses");
        let principal_id = locals.take("principal_id");
        statuses = call(world, "builtins:sorted", Args::new([statuses.clone()])).await?;
        let sql = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("SELECT DISTINCT target_session_id FROM session_admissions WHERE "),
                &if !principal_id.is_none() {
                    text("principal_id=? AND ")
                } else {
                    text("")
                },
            )
            .await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("status IN (");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &text(","),
                            "join",
                            Args::new([op(
                                world,
                                Op::Mul,
                                &text("?"),
                                &call(world, "builtins:len", Args::new([statuses.clone()])).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            },
        )
        .await?;
        let params = op(
            world,
            Op::Add,
            &if !principal_id.is_none() {
                Val::tuple([principal_id.clone()])
            } else {
                Val::tuple([])
            },
            &call(world, "builtins:tuple", Args::new([statuses.clone()])).await?,
        )
        .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(
                            &holder,
                            "_read_all",
                            Args::new([sql.clone(), params.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let row = thing_4;
                    all_2.push(item(world, &row, &Val::Int(0)).await?);
                }
                all_2
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_owner:list_unknown`
fn list_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
return Ok(Flow::Return(list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE status='unknown' ORDER BY seq")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let r = thing_6;
all_4.push(call(world, "persistence.sqlite.authority._admission_owner:_row", Args::new([r.clone()])).await?);
}
all_4 })));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:has_pending`
fn has_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let mut statuses = locals.take("statuses");
        let [part_1, part_2] = unpack(world, &Val::tuple([list(vec![]), list(vec![])])).await?;
        let clauses = part_1;
        let params = part_2;
        if world.is_true(&session_ids).await? {
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("target_session_id IN (");
                        shown_3 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([op(
                                        world,
                                        Op::Mul,
                                        &text("?"),
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([session_ids.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([session_ids.clone()]))
                .await?;
        }
        if !statuses.is_none() {
            statuses = call(world, "builtins:sorted", Args::new([statuses.clone()])).await?;
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("status IN (");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([op(
                                        world,
                                        Op::Mul,
                                        &text("?"),
                                        &call(world, "builtins:len", Args::new([statuses.clone()]))
                                            .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([statuses.clone()]))
                .await?;
        }
        let sql = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("SELECT 1 FROM session_admissions"),
                &if world.is_true(&clauses).await? {
                    op(
                        world,
                        Op::Add,
                        &text(" WHERE "),
                        &world
                            .call(&text(" AND "), "join", Args::new([clauses.clone()]))
                            .await?,
                    )
                    .await?
                } else {
                    text("")
                },
            )
            .await?,
            &text(" LIMIT 1"),
        )
        .await?;
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([sql.clone(), params.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_owner:_busy`
fn busy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let target = locals.take("target");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
return Ok(Flow::Return(Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._admission_owner:_BUSY_SQL").await?, Val::tuple([session_id.clone(), session_id.clone(), target.clone()])])).await?, "fetchone", Args::default()).await?.is_none())));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:webhook_ingress_payloads`
fn webhook_ingress_payloads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let chat_id = locals.take("chat_id");
        let query = text(
            "SELECT payload_json FROM session_admissions\n        WHERE json_extract(payload_json, '$.native_text_v1.source.chat_id')=?\n          AND json_extract(payload_json, '$.native_text_v1.source.platform')='webhook'\n          AND json_extract(payload_json, '$.native_text_v1.automation') IS NULL",
        );
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &holder,
                        "_read_all",
                        Args::new([query.clone(), Val::tuple([chat_id.clone()])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &text("payload_json")).await?]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.authority._admission_owner:unfinalized_webhook_admissions`
fn unfinalized_webhook_admissions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let rows = world.call(&holder, "_read_all", Args::new([text("\n        SELECT a.admission_id FROM sessions AS s\n        JOIN session_admissions AS a ON a.target_session_id=s.id\n        WHERE s.source='webhook' AND s.ended_at IS NULL\n          AND a.status='terminal' AND a.generation IS NOT NULL\n          AND json_extract(a.payload_json, '$.native_text_v1.source.platform')='webhook'\n          AND json_extract(a.payload_json, '$.native_text_v1.automation') IS NULL\n        ")])).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &text("admission_id")).await?);
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.authority._admission_owner:terminal_ids`
fn terminal_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let admission_ids = locals.take("admission_ids");
        let mut terminal = list(vec![]);
        let ids = list({
            let mut all_1 = Vec::new();
            all_1.extend(world.items(&admission_ids).await?);
            all_1
        });
        let scope_2 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
let canon = entered_4;
let mut each_5 = Each::of(world, &call(world, "builtins:range", Args::new([Val::Int(0), call(world, "builtins:len", Args::new([ids.clone()])).await?, Val::Int(500)])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let start = thing_6;
let chunk = item(world, &ids, &slice(world, start.clone(), op(world, Op::Add, &start, &Val::Int(500)).await?, Val::None).await?).await?;
let marks = world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([chunk.clone()])).await?).await?])).await?;
terminal = change(world, Op::Add, &terminal, &list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&canon, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT admission_id FROM session_admissions WHERE status='terminal' AND admission_id IN (");
shown_10 += &shown(world, &marks, ' ', "").await?;
shown_10.push_str(")");
Val::from(shown_10) }, chunk.clone()])).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(item(world, &row, &Val::Int(0)).await?);
}
all_7 })).await?;
terminal = change(world, Op::Add, &terminal, &list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &world.call(&canon, "execute", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("SELECT key FROM state_meta WHERE key IN (");
shown_14 += &shown(world, &marks, ' ', "").await?;
shown_14.push_str(")");
Val::from(shown_14) }, list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &chunk).await?;
while let Some(thing_17) = each_16.next(world).await? {
let admission_id = thing_17;
all_15.push(op(world, Op::Add, &world.look_up("persistence.sqlite.authority._admission_owner:ADMISSION_PREFIX").await?, &admission_id).await?);
}
all_15 })])).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let row = thing_13;
all_11.push(item(world, &item(world, &row, &Val::Int(0)).await?, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.authority._admission_owner:ADMISSION_PREFIX").await?])).await?, Val::None, Val::None).await?).await?);
}
all_11 })).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        call(world, "builtins:frozenset", Args::new([terminal.clone()])).await
    })
}

/// `persistence.sqlite.authority._admission_owner:api_compaction_candidates`
fn api_compaction_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let candidates = world
            .look_up("persistence.sqlite.authority._admission_owner:_CANDIDATES")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(&conn, "execute", Args::new([candidates.clone()]))
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    all_4.push(item(world, &row, &Val::Int(0)).await?);
                }
                all_4
            })));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_owner:compact_api_payloads`
fn compact_api_payloads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let ids = locals.shared("ids");
        let candidates = Shared::of(
            world
                .look_up("persistence.sqlite.authority._admission_owner:_CANDIDATES")
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._admission_owner:compact_api_payloads.<locals>.write",
            &[],
            compact_api_payloads_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("candidates", &candidates), ("ids", &ids)],
        );
        Ok(if world.is_true(&ids.get()).await? {
            world
                .call(&holder, "_execute_write", Args::new([write.clone()]))
                .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.authority._admission_owner:compact_api_payloads.<locals>.write`
fn compact_api_payloads_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let candidates = locals.shared("candidates");
        let ids = locals.shared("ids");
        let mut compacted = Val::Int(0);
        let mut each_1 = Each::of(world, &ids.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row_id = thing_2;
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                op(
                                    world,
                                    Op::Add,
                                    &world
                                        .call(
                                            &candidates.get(),
                                            "replace",
                                            Args::new([
                                                text("SELECT admission_id"),
                                                text("SELECT payload_json, request_id"),
                                            ]),
                                        )
                                        .await?,
                                    &text(" AND admission_id=?"),
                                )
                                .await?,
                                Val::tuple([row_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if row.is_none() {
                continue;
            }
            let payload = call(
                world,
                "persistence.sqlite.authority._admission_owner:compacted_api_payload",
                Args::new([
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    item(world, &row, &Val::Int(1)).await?,
                ]),
            )
            .await?;
            if !payload.is_none() {
                world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET payload_json=? WHERE admission_id=?"), Val::tuple([call(world, "persistence.sqlite.authority._admission_owner:_sqlite_payload_json", Args::new([payload.clone()])).await?, row_id.clone()])])).await?;
                compacted = change(world, Op::Add, &compacted, &Val::Int(1)).await?;
            }
        }
        Ok(compacted.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._admission_owner:authorize_admission",
        authorize_admission
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_replace_queued",
        replace_queued
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_fold_queued",
        fold_queued
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_admit_target",
        admit_target
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_one_target",
        one_target
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_retry_rewrite",
        retry_rewrite
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_hosted_authorize_write",
        hosted_authorize_write
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:close_discarded_turn",
        close_discarded_turn
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_mark_unknown",
        mark_unknown
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:_mark_unknown.<locals>.write",
        mark_unknown_write
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:finish_result_precheck",
        finish_result_precheck
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:admission_result",
        admission_result
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:match_admissions",
        match_admissions
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:pending_targets",
        pending_targets
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:list_unknown",
        list_unknown
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:has_pending",
        has_pending
    ),
    code!("persistence.sqlite.authority._admission_owner:_busy", busy),
    code!(
        "persistence.sqlite.authority._admission_owner:webhook_ingress_payloads",
        webhook_ingress_payloads
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:unfinalized_webhook_admissions",
        unfinalized_webhook_admissions
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:terminal_ids",
        terminal_ids
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:api_compaction_candidates",
        api_compaction_candidates
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:compact_api_payloads",
        compact_api_payloads
    ),
    code!(
        "persistence.sqlite.authority._admission_owner:compact_api_payloads.<locals>.write",
        compact_api_payloads_write
    ),
];
