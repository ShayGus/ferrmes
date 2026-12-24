//! `hermes_cli.kanban_db_graph` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_graph:inherit_creator_origin`
fn inherit_creator_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let creator_task_id = locals.take("creator_task_id");
        let created_at = locals.take("created_at");
        if !world.is_true(&creator_task_id).await? {
            return Ok(Val::None);
        }
        let inherit_notify_subs = world
            .look_up("hermes_cli.kanban_db:_inherit_notify_subs")
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE tasks SET session_id = COALESCE(session_id, (SELECT session_id FROM tasks WHERE id = ?)) WHERE id = ?"), Val::tuple([creator_task_id.clone(), task_id.clone()])])).await?;
        world
            .call(
                &inherit_notify_subs,
                "__call__",
                Args::new([
                    conn.clone(),
                    task_id.clone(),
                    Val::tuple([creator_task_id.clone()]),
                ])
                .with("created_at", created_at.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_graph:initial_task_state`
fn initial_task_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parents = locals.take("parents");
        let initial_status = locals.take("initial_status");
        let triage = locals.take("triage");
        let mut tenant = locals.take("tenant");
        let mut rows = NewDict::default().done();
        if world.is_true(&parents).await? {
            rows = {
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                op(
                                    world,
                                    Op::Add,
                                    &op(
                                        world,
                                        Op::Add,
                                        &text("SELECT id, status, tenant FROM tasks WHERE id IN ("),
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
                                                        Args::new([parents.clone()]),
                                                    )
                                                    .await?,
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                    )
                                    .await?,
                                    &text(")"),
                                )
                                .await?,
                                parents.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    new_1.put(item(world, &row, &text("id")).await?, row.clone());
                }
                new_1.done()
            };
            let missing = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &parents).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let pid = thing_6;
                    if !(!contains(world, &rows, &pid).await?) {
                        continue;
                    }
                    all_4.push(pid.clone());
                }
                all_4
            });
            if world.is_true(&missing).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("unknown parent task(s): ");
                            shown_7 += &shown(
                                world,
                                &world
                                    .call(&text(", "), "join", Args::new([missing.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if tenant.is_none() {
                tenant = {
                    let mut found_8 = None;
                    let mut each_10 = Each::of(world, &parents).await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let pid = thing_11;
                        if !(world
                            .is_true(
                                &item(world, &item(world, &rows, &pid).await?, &text("tenant"))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        found_8 = Some(
                            item(world, &item(world, &rows, &pid).await?, &text("tenant")).await?,
                        );
                        break 'search_9;
                    }
                    match found_8 {
                        Some(found_8) => found_8,
                        None => Val::None,
                    }
                };
            }
        }
        if equal(world, &initial_status, &text("blocked")).await? {
            return Ok(Val::tuple([text("blocked"), tenant.clone()]));
        }
        if world.is_true(&triage).await? {
            return Ok(Val::tuple([text("triage"), tenant.clone()]));
        }
        if {
            let mut found_12 = false;
            let mut each_14 =
                Each::of(world, &world.call(&rows, "values", Args::default()).await?).await?;
            'search_13: while let Some(thing_15) = each_14.next(world).await? {
                let row = thing_15;
                if !equal(
                    world,
                    &item(world, &row, &text("status")).await?,
                    &text("done"),
                )
                .await?
                {
                    found_12 = true;
                    break 'search_13;
                }
            }
            found_12
        } {
            return Ok(Val::tuple([text("todo"), tenant.clone()]));
        }
        Ok(Val::tuple([text("ready"), tenant.clone()]))
    })
}

/// `hermes_cli.kanban_db_graph:_validate_children_graph`
fn validate_children_graph(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let children = locals.take("children");
        let mut p = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([children.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let idx = part_3;
            let child = part_4;
            if !(world
                .is_instance(&child, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("child[");
                            shown_5 += &shown(world, &idx, ' ', "").await?;
                            shown_5.push_str("] is not a dict");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let title = world
                .call(&child, "get", Args::new([text("title")]))
                .await?;
            if !(world
                .is_instance(&title, &world.name("builtins:str")?)
                .await?)
                || !(world
                    .is_true(&world.call(&title, "strip", Args::default()).await?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("child[");
                            shown_6 += &shown(world, &idx, ' ', "").await?;
                            shown_6.push_str("].title is required");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let parents_idx = {
                let first_7 = world
                    .call(&child, "get", Args::new([text("parents")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    list(vec![])
                }
            };
            if !(world
                .is_instance(&parents_idx, &world.name("builtins:list")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("child[");
                            shown_8 += &shown(world, &idx, ' ', "").await?;
                            shown_8.push_str("].parents must be a list");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let mut each_9 = Each::of(world, &parents_idx).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                p = thing_10;
                if !(world.is_instance(&p, &world.name("builtins:int")?).await?)
                    || (ordered(world, &p, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
                    || (ordered(
                        world,
                        &p,
                        &call(world, "builtins:len", Args::new([children.clone()])).await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_11 = String::new();
                                shown_11.push_str("child[");
                                shown_11 += &shown(world, &idx, ' ', "").await?;
                                shown_11.push_str("].parents[");
                                shown_11 += &shown(world, &p, ' ', "").await?;
                                shown_11.push_str("] is not a valid index into children");
                                Val::from(shown_11)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                if equal(world, &p, &idx).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_12 = String::new();
                                shown_12.push_str("child[");
                                shown_12 += &shown(world, &idx, ' ', "").await?;
                                shown_12.push_str("] cannot list itself as a parent");
                                Val::from(shown_12)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
        }
        let in_deg = op(
            world,
            Op::Mul,
            &list(vec![Val::Int(0)]),
            &call(world, "builtins:len", Args::new([children.clone()])).await?,
        )
        .await?;
        let adj = list({
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(world, &children).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let _unused = thing_15;
                all_13.push(list(vec![]));
            }
            all_13
        });
        let mut each_16 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([children.clone()])).await?,
        )
        .await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let [part_18, part_19] = unpack(world, &thing_17).await?;
            let i = part_18;
            let c = part_19;
            let mut each_20 = Each::of(world, &{
                let first_22 = world.call(&c, "get", Args::new([text("parents")])).await?;
                if world.is_true(&first_22).await? {
                    first_22
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_21) = each_20.next(world).await? {
                p = thing_21;
                world
                    .call(
                        &item(world, &adj, &p).await?,
                        "append",
                        Args::new([i.clone()]),
                    )
                    .await?;
                let own_23 = in_deg.clone();
                let index_24 = i.clone();
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_23, &index_24).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_23, &index_24, new).await?;
            }
        }
        let queue = list({
            let mut all_25 = Vec::new();
            let mut each_26 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([call(world, "builtins:len", Args::new([children.clone()])).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_27) = each_26.next(world).await? {
                let i_2 = thing_27;
                if !(equal(world, &item(world, &in_deg, &i_2).await?, &Val::Int(0)).await?) {
                    continue;
                }
                all_25.push(i_2.clone());
            }
            all_25
        });
        let mut seen = Val::Int(0);
        let mut nb = Val::None;
        while world.is_true(&queue).await? {
            seen = change(world, Op::Add, &seen, &Val::Int(1)).await?;
            let mut each_28 = Each::of(
                world,
                &item(
                    world,
                    &adj,
                    &world.call(&queue, "pop", Args::default()).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_29) = each_28.next(world).await? {
                nb = thing_29;
                let own_30 = in_deg.clone();
                let index_31 = nb.clone();
                let new = change(
                    world,
                    Op::Sub,
                    &item(world, &own_30, &index_31).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_30, &index_31, new).await?;
                if equal(world, &item(world, &in_deg, &nb).await?, &Val::Int(0)).await? {
                    world
                        .call(&queue, "append", Args::new([nb.clone()]))
                        .await?;
                }
            }
        }
        if !equal(
            world,
            &seen,
            &call(world, "builtins:len", Args::new([children.clone()])).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "cyclic dependency detected in decomposed children list",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_graph:decompose_triage_task`
fn decompose_triage_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut root_assignee = locals.take("root_assignee");
        let children = locals.take("children");
        let author = locals.take("author");
        let auto_promote = locals.take("auto_promote");
        let canonical_assignee = world
            .look_up("hermes_cli.kanban_db:_canonical_assignee")
            .await?;
        let link = world.look_up("hermes_cli.kanban_db:_link").await?;
        let append_event = world.look_up("hermes_cli.kanban_db:_append_event").await?;
        let insert_comment = world
            .look_up("hermes_cli.kanban_db:_insert_comment")
            .await?;
        let write_txn = world.look_up("hermes_cli.kanban_db:write_txn").await?;
        let recompute_ready = world
            .look_up("hermes_cli.kanban_db:recompute_ready")
            .await?;
        if !world.is_true(&children).await? {
            return Ok(Val::None);
        }
        if !root_assignee.is_none() {
            root_assignee = world
                .call(
                    &canonical_assignee,
                    "__call__",
                    Args::new([root_assignee.clone()]),
                )
                .await?;
        }
        call(
            world,
            "hermes_cli.kanban_db_graph:_validate_children_graph",
            Args::new([children.clone()]),
        )
        .await?;
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let mut child_ids = Val::None;
        let scope_1 = world
            .call(&write_txn, "__call__", Args::new([conn.clone()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let root_row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, status, tenant, workspace_kind, workspace_path FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if root_row.is_none() || (!equal(world, &item(world, &root_row, &text("status")).await?, &text("triage")).await?) {
return Ok(Flow::Return(Val::None));
}
if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM task_events WHERE task_id = ? AND kind = 'decomposed' LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Flow::Return(Val::None));
}
child_ids = list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &children).await?;
while let Some(thing_5) = each_4.next(world).await? {
let child_2 = thing_5;
all_3.push(call(world, "hermes_cli.kanban_db_graph:_insert_decomposed_child", Args::new([conn.clone(), task_id.clone(), root_row.clone(), child_2.clone(), author.clone(), now.clone()])).await?);
}
all_3 });
let mut p_idx = Val::None;
let mut parent_id = Val::None;
let mut child_id = Val::None;
let mut each_6 = Each::of(world, &call(world, "builtins:enumerate", Args::new([children.clone()])).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let [part_8, part_9] = unpack(world, &thing_7).await?;
let idx = part_8;
let child = part_9;
let mut each_10 = Each::of(world, &{ let first_12 = world.call(&child, "get", Args::new([text("parents")])).await?;
if world.is_true(&first_12).await? { first_12 } else { list(vec![]) } }).await?;
while let Some(thing_11) = each_10.next(world).await? {
p_idx = thing_11;
let [part_13, part_14] = unpack(world, &Val::tuple([item(world, &child_ids, &p_idx).await?, item(world, &child_ids, &idx).await?])).await?;
parent_id = part_13;
child_id = part_14;
world.call(&link, "__call__", Args::new([conn.clone(), parent_id.clone(), child_id.clone()])).await?;
world.call(&append_event, "__call__", Args::new([conn.clone(), child_id.clone(), text("linked"), { let new_15 = NewDict::default();
new_15.put(text("parent"), parent_id.clone());
new_15.put(text("child"), child_id.clone());
new_15.done() }])).await?;
}
}
let mut each_16 = Each::of(world, &child_ids).await?;
while let Some(thing_17) = each_16.next(world).await? {
let cid = thing_17;
world.call(&link, "__call__", Args::new([conn.clone(), cid.clone(), task_id.clone()])).await?;
}
let sets = list(vec![text("status = 'todo'")]);
let params = list(vec![]);
if !root_assignee.is_none() {
world.call(&sets, "append", Args::new([text("assignee = ?")])).await?;
world.call(&params, "append", Args::new([root_assignee.clone()])).await?;
}
world.call(&params, "append", Args::new([task_id.clone()])).await?;
world.call(&conn, "execute", Args::new([{ let mut shown_18 = String::new();
shown_18.push_str("UPDATE tasks SET ");
shown_18 += &shown(world, &world.call(&text(", "), "join", Args::new([sets.clone()])).await?, ' ', "").await?;
shown_18.push_str(" WHERE id = ?");
Val::from(shown_18) }, call(world, "builtins:tuple", Args::new([params.clone()])).await?])).await?;
if world.is_true(&author).await? && world.is_true(&world.call(&author, "strip", Args::default()).await?).await? {
world.call(&insert_comment, "__call__", Args::new([conn.clone(), task_id.clone(), world.call(&author, "strip", Args::default()).await?, op(world, Op::Add, &op(world, Op::Add, &text("Decomposed into "), &world.call(&text(", "), "join", Args::new([child_ids.clone()])).await?).await?, &text(". Root will wake when all children complete.")).await?, now.clone()])).await?;
}
world.call(&append_event, "__call__", Args::new([conn.clone(), task_id.clone(), text("decomposed"), { let new_19 = NewDict::default();
new_19.put(text("child_ids"), child_ids.clone());
new_19.put(text("root_assignee"), root_assignee.clone());
new_19.done() }])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&auto_promote).await? {
            world
                .call(&recompute_ready, "__call__", Args::new([conn.clone()]))
                .await?;
        }
        Ok(child_ids.clone())
    })
}

/// `hermes_cli.kanban_db_graph:_insert_decomposed_child`
fn insert_decomposed_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let root_id = locals.take("root_id");
        let root_row = locals.take("root_row");
        let child = locals.take("child");
        let author = locals.take("author");
        let now = locals.take("now");
        let new_task_id = world.look_up("hermes_cli.kanban_db:_new_task_id").await?;
        let canonical_assignee = world
            .look_up("hermes_cli.kanban_db:_canonical_assignee")
            .await?;
        let append_event = world.look_up("hermes_cli.kanban_db:_append_event").await?;
        let root_ws_kind = {
            let first_1 = item(world, &root_row, &text("workspace_kind")).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("scratch")
            }
        };
        let child_ws_kind = {
            let first_2 = world
                .call(&child, "get", Args::new([text("workspace_kind")]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                root_ws_kind.clone()
            }
        };
        let mut child_ws_path = Val::None;
        if world
            .is_true(
                &world
                    .call(&child, "get", Args::new([text("workspace_path")]))
                    .await?,
            )
            .await?
        {
            child_ws_path = world
                .call(&child, "get", Args::new([text("workspace_path")]))
                .await?;
        } else if equal(world, &child_ws_kind, &text("worktree")).await? {
            child_ws_path = Val::None;
        } else if equal(world, &child_ws_kind, &root_ws_kind).await? {
            child_ws_path = item(world, &root_row, &text("workspace_path")).await?;
        } else {
            child_ws_path = Val::None;
        }
        let new_id = world
            .call(&new_task_id, "__call__", Args::default())
            .await?;
        let body = world.call(&child, "get", Args::new([text("body")])).await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO tasks (id, title, body, assignee, status, workspace_kind,  workspace_path, tenant, created_at, created_by) VALUES (?, ?, ?, ?, 'todo', ?, ?, ?, ?, ?)"), Val::tuple([new_id.clone(), world.call(&item(world, &child, &text("title")).await?, "strip", Args::default()).await?, if world.is_instance(&body, &world.name("builtins:str")?).await? { body.clone() } else { Val::None }, world.call(&canonical_assignee, "__call__", Args::new([world.call(&child, "get", Args::new([text("assignee")])).await?])).await?, child_ws_kind.clone(), child_ws_path.clone(), item(world, &root_row, &text("tenant")).await?, now.clone(), { let first_3 = author.clone();
if world.is_true(&first_3).await? { first_3 } else { text("decomposer") } }])])).await?;
        world
            .call(
                &append_event,
                "__call__",
                Args::new([conn.clone(), new_id.clone(), text("created"), {
                    let new_4 = NewDict::default();
                    new_4.put(text("by"), {
                        let first_5 = author.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("decomposer")
                        }
                    });
                    new_4.put(text("from_decompose_of"), root_id.clone());
                    new_4.done()
                }]),
            )
            .await?;
        call(
            world,
            "hermes_cli.kanban_db_graph:inherit_creator_origin",
            Args::new([conn.clone(), new_id.clone(), root_id.clone()])
                .with("created_at", now.clone()),
        )
        .await?;
        Ok(new_id.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_graph:inherit_creator_origin",
        inherit_creator_origin
    ),
    code!(
        "hermes_cli.kanban_db_graph:initial_task_state",
        initial_task_state
    ),
    code!(
        "hermes_cli.kanban_db_graph:_validate_children_graph",
        validate_children_graph
    ),
    code!(
        "hermes_cli.kanban_db_graph:decompose_triage_task",
        decompose_triage_task
    ),
    code!(
        "hermes_cli.kanban_db_graph:_insert_decomposed_child",
        insert_decomposed_child
    ),
];
