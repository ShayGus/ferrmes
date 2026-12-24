//! `hermes_cli.kanban_db_respawn_guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_respawn_guard:check_respawn_guard`
fn check_respawn_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let lane = locals.take("lane");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT last_failure_error FROM tasks WHERE id = ?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let rl_cooldown = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                    .await?,
                "_resolve_rate_limit_cooldown_seconds",
                Args::default(),
            )
            .await?;
        let latest_run = world.call(&world.call(&conn, "execute", Args::new([text("SELECT outcome, ended_at, metadata, error FROM task_runs WHERE task_id = ? AND ended_at IS NOT NULL ORDER BY ended_at DESC, id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let infrastructure = {
            let first_2 = Val::Bool(!latest_run.is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        equal(
                            world,
                            &item(world, &latest_run, &text("outcome")).await?,
                            &text("spawn_failed"),
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &world
                                        .call(
                                            &world
                                                .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                                                .await?,
                                            "_json_dict",
                                            Args::new([item(
                                                world,
                                                &latest_run,
                                                &text("metadata"),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    "get",
                                    Args::new([text("infrastructure")]),
                                )
                                .await?]),
                        )
                        .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        };
        let mut ended_at = if world.is_true(&infrastructure).await? {
            world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                        .await?,
                    "_to_epoch",
                    Args::new([item(world, &latest_run, &text("ended_at")).await?]),
                )
                .await?
        } else {
            Val::None
        };
        if (ordered(world, &rl_cooldown, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && !ended_at.is_none()
            && (ordered(
                world,
                &op(world, Op::Sub, &now, &ended_at).await?,
                &rl_cooldown,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(text("infrastructure_cooldown"));
        }
        if !latest_run.is_none()
            && (equal(
                world,
                &item(world, &latest_run, &text("outcome")).await?,
                &text("rate_limited"),
            )
            .await?)
        {
            if ordered(world, &rl_cooldown, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                return Ok(Val::None);
            }
            ended_at = world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                        .await?,
                    "_to_epoch",
                    Args::new([item(world, &latest_run, &text("ended_at")).await?]),
                )
                .await?;
            if !ended_at.is_none()
                && (ordered(
                    world,
                    &op(world, Op::Sub, &now, &ended_at).await?,
                    &rl_cooldown,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return Ok(text("rate_limit_cooldown"));
            }
            return Ok(Val::None);
        }
        let err = call(
            world,
            "hermes_cli.kanban_db_respawn_guard:_blocker_evidence",
            Args::new([
                item(world, &row, &text("last_failure_error")).await?,
                latest_run.clone(),
            ]),
        )
        .await?;
        let latest_outcome = if !latest_run.is_none() {
            item(world, &latest_run, &text("outcome")).await?
        } else {
            Val::None
        };
        if world.is_true(&err).await?
            && (!equal(world, &latest_outcome, &text("crashed")).await?)
            && !world.is_true(&infrastructure).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_db_respawn_guard:_RESPAWN_BLOCKER_RE")
                                .await?,
                            "search",
                            Args::new([err.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(text("blocker_auth"));
        }
        if equal(world, &lane, &text("review")).await? {
            return Ok(Val::None);
        }
        let success = call(world, "builtins:max", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &call(world, "hermes_cli.kanban_db_respawn_guard:_rows_since", Args::new([conn.clone(), text("task_runs"), task_id.clone(), op(world, Op::Sub, &now, &world.look_up("hermes_cli.kanban_db_respawn_guard:_RESPAWN_GUARD_SUCCESS_WINDOW").await?).await?, text("AND outcome = 'completed'")])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7] = unpack(world, &thing_5).await?;
let t = part_6;
let _unused = part_7;
all_3.push(t.clone());
}
all_3 })]).with("default", Val::None)).await?;
        if !success.is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "builtins:any",
                        Args::new([call(
                            world,
                            "hermes_cli.kanban_db_respawn_guard:_rows_since",
                            Args::new([
                                conn.clone(),
                                text("task_events"),
                                task_id.clone(),
                                success.clone(),
                                text(
                                    "AND kind IN ('status', 'promoted', 'unblocked', 'reclaimed')",
                                ),
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(text("recent_success"));
        }
        let pr_times = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_respawn_guard:_rows_since",
                    Args::new([
                        conn.clone(),
                        text("task_comments"),
                        task_id.clone(),
                        op(
                            world,
                            Op::Sub,
                            &now,
                            &world
                                .look_up(
                                    "hermes_cli.kanban_db_respawn_guard:_RESPAWN_GUARD_PR_WINDOW",
                                )
                                .await?,
                        )
                        .await?,
                    ])
                    .with("cols", text(", body"))
                    .with("unreadable", now.clone()),
                )
                .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let t = part_11;
                let c = part_12;
                if !(world.is_true(&world.call(&world.look_up("hermes_cli.kanban_db_respawn_guard:_RESPAWN_GUARD_PR_URL_RE").await?, "search", Args::new([{ let first_13 = world.call(&world.look_up("hermes_cli.kanban_db_respawn_guard:_kb").await?, "_lossy_text", Args::new([item(world, &c, &text("body")).await?])).await?;
if world.is_true(&first_13).await? { first_13 } else { text("") } }])).await?).await?) { continue; }
                all_8.push(t.clone());
            }
            all_8
        });
        if world.is_true(&pr_times).await? {
            if {
                let mut found_14 = false;
                let mut each_16 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_db_respawn_guard:_rows_since",
                        Args::new([
                            conn.clone(),
                            text("task_events"),
                            task_id.clone(),
                            call(world, "builtins:max", Args::new([pr_times.clone()])).await?,
                            text(
                                "AND kind IN ('assigned', 'changes_requested', 'review_reopened')",
                            ),
                        ])
                        .with("cols", text(", kind, payload"))
                        .with("strict", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?;
                'search_15: while let Some(thing_17) = each_16.next(world).await? {
                    let [part_18, part_19] = unpack(world, &thing_17).await?;
                    let _unused = part_18;
                    let e = part_19;
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_respawn_guard:_is_handoff_event",
                                Args::new([
                                    item(world, &e, &text("kind")).await?,
                                    item(world, &e, &text("payload")).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_14 = true;
                        break 'search_15;
                    }
                }
                found_14
            } {
                return Ok(Val::None);
            }
            return Ok(text("active_pr"));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_respawn_guard:_blocker_evidence`
fn blocker_evidence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        let latest_run = locals.take("latest_run");
        if stamp.is_none() {
            return Ok(Val::None);
        }
        if latest_run.is_none() {
            return world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                        .await?,
                    "_lossy_text",
                    Args::new([stamp.clone()]),
                )
                .await;
        }
        if !item(world, &latest_run, &text("error")).await?.is_none() {
            return world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                        .await?,
                    "_lossy_text",
                    Args::new([item(world, &latest_run, &text("error")).await?]),
                )
                .await;
        }
        Ok(
            if contains(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_respawn_guard:_STAMPING_OUTCOMES")
                    .await?,
                &item(world, &latest_run, &text("outcome")).await?,
            )
            .await?
            {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                            .await?,
                        "_lossy_text",
                        Args::new([stamp.clone()]),
                    )
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_db_respawn_guard:_rows_since`
fn rows_since(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let task_id = locals.take("task_id");
        let since = locals.take("since");
        let where_ = locals.take("where");
        let cols = locals.take("cols");
        let strict = locals.take("strict");
        let unreadable = locals.take("unreadable");
        let col = item(
            world,
            &world
                .look_up("hermes_cli.kanban_db_respawn_guard:_GUARD_TIME_COLS")
                .await?,
            &table,
        )
        .await?;
        let sql = {
            let mut shown_1 = String::new();
            shown_1.push_str("SELECT ");
            shown_1 += &shown(world, &col, ' ', "").await?;
            shown_1 += &shown(world, &cols, ' ', "").await?;
            shown_1.push_str(" FROM ");
            shown_1 += &shown(world, &table, ' ', "").await?;
            shown_1.push_str(" WHERE task_id = ? ");
            shown_1 += &shown(world, &where_, ' ', "").await?;
            shown_1.push_str(" AND ");
            shown_1 += &shown(world, &col, ' ', "").await?;
            shown_1.push_str(" ");
            shown_1 += &shown(
                world,
                &if world.is_true(&strict).await? {
                    text(">")
                } else {
                    text(">=")
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" ?");
            Val::from(shown_1)
        };
        let mut each_2 = Each::of(
            world,
            &world
                .call(
                    &conn,
                    "execute",
                    Args::new([sql.clone(), Val::tuple([task_id.clone(), since.clone()])]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let row = thing_3;
            let mut t = world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                        .await?,
                    "_to_epoch",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?;
            t = if t.is_none() {
                unreadable.clone()
            } else {
                t.clone()
            };
            if !t.is_none()
                && world
                    .is_true(&if world.is_true(&strict).await? {
                        Val::Bool(ordered(world, &t, &since, std::cmp::Ordering::is_gt).await?)
                    } else {
                        Val::Bool(ordered(world, &t, &since, std::cmp::Ordering::is_ge).await?)
                    })
                    .await?
            {
                locals.give(Val::tuple([t.clone(), row.clone()])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_respawn_guard:_is_handoff_event`
fn is_handoff_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let payload = locals.take("payload");
        if !equal(world, &kind, &text("assigned")).await? {
            return Ok(Val::Bool(true));
        }
        let data = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_respawn_guard:_kb")
                    .await?,
                "_json_or",
                Args::new([payload.clone(), NewDict::default().done()]),
            )
            .await?;
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
            || (equal(
                world,
                &world
                    .call(&data, "get", Args::new([text("source")]))
                    .await?,
                &text("kanban.default_assignee"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let to = world
            .call(&data, "get", Args::new([text("assignee")]))
            .await?;
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([to.clone()])).await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(contains(world, &data, &text("from")).await?);
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            !equal(world, &item(world, &data, &text("from")).await?, &to).await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_respawn_guard:check_respawn_guard",
        check_respawn_guard
    ),
    code!(
        "hermes_cli.kanban_db_respawn_guard:_blocker_evidence",
        blocker_evidence
    ),
    code!("hermes_cli.kanban_db_respawn_guard:_rows_since", rows_since),
    code!(
        "hermes_cli.kanban_db_respawn_guard:_is_handoff_event",
        is_handoff_event
    ),
];
