//! `hermes_cli.kanban_db_schedule` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_schedule:parse_until_iso`
fn parse_until_iso(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut done_1 = block(async {
            let mut stamp = call(
                world,
                "datetime:datetime.fromisoformat",
                Args::new([text_.clone()]),
            )
            .await?;
            let mut zone = Val::None;
            if (world.get(&stamp, "tzinfo").await?.is_none())
                && (!{
                    zone = call(
                        world,
                        "hermes_cli.kanban_db_schedule:get_timezone",
                        Args::default(),
                    )
                    .await?;
                    zone.clone()
                }
                .is_none())
            {
                stamp = world
                    .call(
                        &stamp,
                        "replace",
                        Args::default().with("tzinfo", zone.clone()),
                    )
                    .await?;
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([world.call(&stamp, "timestamp", Args::default()).await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OverflowError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_schedule:_marker_token`
fn marker_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &item(
                    world,
                    &call(
                        world,
                        "re:split",
                        Args::new([
                            text("[\\s,;]"),
                            world.call(&value, "strip", Args::default()).await?,
                        ])
                        .with("maxsplit", Val::Int(1)),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?,
                "strip",
                Args::new([text("`'\"()[]<>")]),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_schedule:parse_scheduled_marker`
fn parse_scheduled_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        text_ = {
            let first_1 = text_.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_schedule:_MARKER_TOKEN_RE")
                    .await?,
                "search",
                Args::new([text_.clone()]),
            )
            .await?;
        if token.is_none() {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let rest = item(
            world,
            &text_,
            &slice(
                world,
                world.call(&token, "end", Args::default()).await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        let sep = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_schedule:_MARKER_SEP_RE")
                    .await?,
                "match",
                Args::new([rest.clone()]),
            )
            .await?;
        if sep.is_none() {
            return Ok(Val::tuple([
                call(
                    world,
                    "hermes_cli.kanban_db_schedule:_marker_token",
                    Args::new([rest.clone()]),
                )
                .await?,
                Val::None,
            ]));
        }
        let value = world
            .call(
                &item(
                    world,
                    &rest,
                    &slice(
                        world,
                        world.call(&sep, "end", Args::default()).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                "lstrip",
                Args::new([world
                    .look_up("hermes_cli.kanban_db_schedule:_MARKER_LEAD_PUNCT")
                    .await?]),
            )
            .await?;
        let instant = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_schedule:_MARKER_INSTANT_RE")
                    .await?,
                "match",
                Args::new([value.clone()]),
            )
            .await?;
        if instant.is_none() {
            return Ok(Val::tuple([
                call(
                    world,
                    "hermes_cli.kanban_db_schedule:_marker_token",
                    Args::new([value.clone()]),
                )
                .await?,
                Val::None,
            ]));
        }
        let tail = item(
            world,
            &value,
            &slice(
                world,
                world.call(&instant, "end", Args::default()).await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        if world.is_true(&tail).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &item(world, &tail, &Val::Int(0)).await?,
                            "isspace",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            && (!contains(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_schedule:_MARKER_TAIL_PUNCT")
                    .await?,
                &item(world, &tail, &Val::Int(0)).await?,
            )
            .await?)
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "hermes_cli.kanban_db_schedule:_marker_token",
                    Args::new([value.clone()]),
                )
                .await?,
                Val::None,
            ]));
        }
        let after = world.call(&tail, "lstrip", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_schedule:_MARKER_UNREAD_RE")
                            .await?,
                        "match",
                        Args::new([after.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "hermes_cli.kanban_db_schedule:_marker_token",
                    Args::new([value.clone()]),
                )
                .await?,
                Val::None,
            ]));
        }
        let raw = world
            .call(&instant, "group", Args::new([Val::Int(0)]))
            .await?;
        let stamp = world
            .call(&raw, "replace", Args::new([text(","), text(".")]))
            .await?;
        Ok(Val::tuple([
            raw.clone(),
            call(
                world,
                "hermes_cli.kanban_db_schedule:parse_until_iso",
                Args::new([
                    if contains(
                        world,
                        &text("Zz"),
                        &item(world, &stamp, &Val::Int(-1)).await?,
                    )
                    .await?
                    {
                        op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &stamp,
                                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                            )
                            .await?,
                            &text("+00:00"),
                        )
                        .await?
                    } else {
                        stamp.clone()
                    },
                ]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_db_schedule:resolve_deadline`
fn resolve_deadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let mut until = locals.take("until");
        until = world
            .call(
                &{
                    let first_1 = until.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let mut deadline = Val::None;
        if world.is_true(&until).await? {
            deadline = call(
                world,
                "hermes_cli.kanban_db_schedule:parse_until_iso",
                Args::new([until.clone()]),
            )
            .await?;
            if deadline.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2.push_str("unparseable until ");
                            shown_2 += &shown(world, &until, 'r', "").await?;
                            shown_2.push_str(": expected ISO8601, e.g. 2026-10-14T09:30:00+03:00");
                            Val::from(shown_2)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(deadline.clone());
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_schedule:parse_scheduled_marker",
                Args::new([reason.clone()]),
            )
            .await?,
        )
        .await?;
        let raw = part_3;
        deadline = part_4;
        if !raw.is_none() && deadline.is_none() {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("unreadable SCHEDULED_UNTIL marker ");
shown_5 += &shown(world, &raw, 'r', "").await?;
shown_5.push_str(": expected SCHEDULED_UNTIL=<ISO8601>, e.g. SCHEDULED_UNTIL=2026-10-14T09:30:00+03:00");
Val::from(shown_5) }])).await?).await);
        }
        Ok(deadline.clone())
    })
}

/// `hermes_cli.kanban_db_schedule:backfill_scheduled_deadlines`
fn backfill_scheduled_deadlines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT t.id, e.payload FROM tasks t JOIN task_events e ON e.rowid = (  SELECT MAX(rowid) FROM task_events WHERE task_id = t.id AND kind = 'scheduled') WHERE t.status = 'scheduled' AND t.scheduled_until IS NULL")])).await?, "fetchall", Args::default()).await?;
        let mut reason = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let task_id = part_3;
            let payload = part_4;
            let mut done_5 = block(async {
                reason = world
                    .call(
                        &{
                            let first_6 = call(
                                world,
                                "json:loads",
                                Args::new([{
                                    let first_7 = payload.clone();
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("{}")
                                    }
                                }]),
                            )
                            .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("reason")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_5 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let [part_9, part_10] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_schedule:parse_scheduled_marker",
                    Args::new([
                        if world
                            .is_instance(&reason, &world.name("builtins:str")?)
                            .await?
                        {
                            reason.clone()
                        } else {
                            Val::None
                        },
                    ]),
                )
                .await?,
            )
            .await?;
            let _raw = part_9;
            let deadline = part_10;
            if !deadline.is_none() {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE tasks SET scheduled_until = ? WHERE id = ?"),
                            Val::tuple([deadline.clone(), task_id.clone()]),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_schedule:wake_due_scheduled`
fn wake_due_scheduled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.take("now");
        let kb = world.look_up("hermes_cli.kanban_db").await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, scheduled_until FROM tasks WHERE status = 'scheduled' AND scheduled_until <= ?"), Val::tuple([now.clone()])])).await?, "fetchall", Args::default()).await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let task_id = item(world, &row, &text("id")).await?;
            world
                .call(
                    &kb,
                    "_reclaim_dangling_run",
                    Args::new([conn.clone(), task_id.clone()])
                        .with("statuses", Val::tuple([text("scheduled")]))
                        .with("now", now.clone())
                        .with("note", text("invariant recovery on scheduled wake")),
                )
                .await?;
            let landing = world
                .call(
                    &kb,
                    "_landing_status_after_parents",
                    Args::new([conn.clone(), task_id.clone()]),
                )
                .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, scheduled_until = NULL, current_run_id = NULL, consecutive_failures = 0, last_failure_error = NULL WHERE id = ?"), Val::tuple([landing.clone(), task_id.clone()])])).await?;
            world
                .call(
                    &kb,
                    "_append_event",
                    Args::new([conn.clone(), task_id.clone(), text("unblocked"), {
                        let new_3 = NewDict::default();
                        new_3.put(text("reason"), text("scheduled deadline elapsed"));
                        new_3.put(text("status"), landing.clone());
                        new_3.put(
                            text("deadline"),
                            item(world, &row, &text("scheduled_until")).await?,
                        );
                        new_3.done()
                    }]),
                )
                .await?;
        }
        call(world, "builtins:len", Args::new([rows.clone()])).await
    })
}

/// `hermes_cli.kanban_db_schedule:schedule_task`
fn schedule_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let reason = locals.take("reason");
        let expected_run_id = locals.take("expected_run_id");
        let until = locals.take("until");
        let kb = world.look_up("hermes_cli.kanban_db").await?;
        let deadline = call(
            world,
            "hermes_cli.kanban_db_schedule:resolve_deadline",
            Args::new([reason.clone(), until.clone()]),
        )
        .await?;
        let scope_1 = world
            .call(&kb, "write_txn", Args::new([conn.clone()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let params = list(vec![deadline.clone(), task_id.clone()]);
let mut sql = text("\n            UPDATE tasks\n               SET status       = 'scheduled',\n                   claim_lock   = NULL,\n                   claim_expires= NULL,\n                   worker_pid   = NULL,\n                   scheduled_until = ?\n             WHERE id = ?\n               AND status IN ('todo', 'ready', 'running', 'blocked')\n        ");
if !expected_run_id.is_none() {
sql = change(world, Op::Add, &sql, &text(" AND current_run_id = ?")).await?;
world.call(&params, "append", Args::new([call(world, "builtins:int", Args::new([expected_run_id.clone()])).await?])).await?;
}
if !equal(world, &world.get(&world.call(&conn, "execute", Args::new([sql.clone(), params.clone()])).await?, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
let run_id = world.call(&kb, "_end_or_synthesize_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("scheduled")).with("status", text("scheduled")).with("summary", reason.clone()).with("synthesize", call(world, "builtins:bool", Args::new([reason.clone()])).await?)).await?;
let extra = if !deadline.is_none() { { let new_3 = NewDict::default();
new_3.put(text("scheduled_until"), deadline.clone());
new_3.done() } } else { NewDict::default().done() };
world.call(&kb, "_append_event", Args::new([conn.clone(), task_id.clone(), text("scheduled"), { let new_4 = NewDict::default();
new_4.put(text("reason"), reason.clone());
new_4.all(&extra, world).await?;
new_4.done() }]).with("run_id", run_id.clone())).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_schedule:parse_until_iso",
        parse_until_iso
    ),
    code!("hermes_cli.kanban_db_schedule:_marker_token", marker_token),
    code!(
        "hermes_cli.kanban_db_schedule:parse_scheduled_marker",
        parse_scheduled_marker
    ),
    code!(
        "hermes_cli.kanban_db_schedule:resolve_deadline",
        resolve_deadline
    ),
    code!(
        "hermes_cli.kanban_db_schedule:backfill_scheduled_deadlines",
        backfill_scheduled_deadlines
    ),
    code!(
        "hermes_cli.kanban_db_schedule:wake_due_scheduled",
        wake_due_scheduled
    ),
    code!("hermes_cli.kanban_db_schedule:schedule_task", schedule_task),
];
