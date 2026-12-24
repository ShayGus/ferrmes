//! `persistence.sqlite.conversation._store.todo` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.todo:get_latest_todo_result`
fn get_latest_todo_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut max_chars = locals.take("max_chars");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        if max_chars.is_none() {
            let max_todo_result_chars = world
                .look_up("persistence.sqlite.conversation._store.rules:MAX_TODO_RESULT_CHARS")
                .await?;
            max_chars = max_todo_result_chars.clone();
        }
        let session_ids = call(
            world,
            "persistence.sqlite.conversation._store.todo:_resume_lineage_ids",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let removed = call(world, "persistence.sqlite.conversation._store.todo:_removed_todo_copies", Args::new([holder.clone(), conn.clone(), session_ids.clone()])).await?;
let mut rows = Val::None;
let mut row = Val::None;
let call_id = Shared::of(Val::None);
let mut prior = Val::None;
let mut calls = Val::None;
let mut is_todo_call = Val::None;
let mut paired = Val::None;
let mut data = Val::None;
let mut each_4 = Each::of(world, &call(world, "builtins:reversed", Args::new([session_ids.clone()])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let sid = thing_5;
let mut before_id = op(world, Op::Sub, &op(world, Op::Pow, &Val::Int(2), &Val::Int(63)).await?, &Val::Int(1)).await?;
loop {
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT id, role, content, timestamp, tool_call_id, tool_calls, tool_name, message_uid, absorbed_message_uids FROM messages INDEXED BY idx_messages_session_id WHERE session_id = ? AND id < ? AND role = 'tool' AND ");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.todo:_TODO_TOOLS").await?, ' ', "").await?;
shown_6.push_str(" AND (active = 1 OR compacted = 1) AND length(content) <= ? ORDER BY id DESC LIMIT 100");
Val::from(shown_6) }, Val::tuple([sid.clone(), before_id.clone(), max_chars.clone()])])).await?, "fetchall", Args::default()).await?;
if !world.is_true(&rows).await? {
break;
}
let mut each_7 = Each::of(world, &rows).await?;
while let Some(thing_8) = each_7.next(world).await? {
row = thing_8;
call_id.set(item(world, &row, &text("tool_call_id")).await?);
if !world.is_true(&call_id.get()).await? || world.is_true(&call(world, "persistence.sqlite.conversation._store.todo:_todo_copy_removed", Args::new([holder.clone(), row.clone(), removed.clone()])).await?).await? {
continue;
}
prior = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role, tool_calls FROM messages INDEXED BY idx_messages_session_id WHERE session_id = ? AND id < ? AND role IN ('assistant', 'user', 'system') AND (active = 1 OR compacted = 1) ORDER BY id DESC LIMIT 1"), Val::tuple([sid.clone(), item(world, &row, &text("id")).await?])])).await?, "fetchone", Args::default()).await?;
if prior.is_none() || (!equal(world, &item(world, &prior, &text("role")).await?, &text("assistant")).await?) {
continue;
}
let mut done_9 = block(async {
calls = if world.is_true(&item(world, &prior, &text("tool_calls")).await?).await? { call(world, "json:loads", Args::new([item(world, &prior, &text("tool_calls")).await?])).await? } else { list(vec![]) };
is_todo_call = world.closure("persistence.sqlite.conversation._store.todo:get_latest_todo_result.<locals>.is_todo_call", &[], get_latest_todo_result_is_todo_call, vec![Param { name: "call", kind: "", default: None }], &[("call_id", &call_id)]);
paired = { let first_14 = Val::Bool(world.is_instance(&calls, &world.name("builtins:list")?).await?);
if world.is_true(&first_14).await? { Val::Bool({ let mut found_10 = false;
let mut each_12 = Each::of(world, &calls).await?;
'search_11: while let Some(thing_13) = each_12.next(world).await? {
let call_ = thing_13;
if world.is_true(&world.call(&is_todo_call, "__call__", Args::new([call_.clone()])).await?).await? {
found_10 = true;
break 'search_11;
}
}
found_10 }) } else { first_14 } };
if !world.is_true(&paired).await? {
return Ok(Flow::Continue);
}
data = call(world, "json:loads", Args::new([item(world, &row, &text("content")).await?])).await?;
if !(world.is_instance(&data, &world.name("builtins:dict")?).await?) || !(world.is_instance(&world.call(&data, "get", Args::new([text("todos")])).await?, &world.name("builtins:list")?).await?) {
return Ok(Flow::Continue);
}
call(world, "builtins:int", Args::new([{ let first_15 = world.call(&data, "get", Args::new([text("revision")])).await?;
if world.is_true(&first_15).await? { first_15 } else { Val::Int(0) } }])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_16) = &done_9 {
let error_16 = error_16.clone();
if takes(world, &error_16, &Val::tuple([world.name("builtins:ValueError")?, world.name("builtins:TypeError")?])).await? {
done_9 = block(async {
return Ok(Flow::Continue);
}).await;
}
}
match done_9? {
Flow::Continue => continue,
Flow::Next | Flow::Return(_) | Flow::Break => {}
}
return Ok(Flow::Return(item(world, &row, &text("content")).await?));
}
before_id = item(world, &item(world, &rows, &Val::Int(-1)).await?, &text("id")).await?;
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.todo:get_latest_todo_result.<locals>.is_todo_call`
fn get_latest_todo_result_is_todo_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let call_ = locals.take("call");
        let call_id = locals.shared("call_id");
        if !(world
            .is_instance(&call_, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world.call(&call_, "get", Args::new([text("id")])).await?,
                &call_id.get(),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let function = world
            .call(&call_, "get", Args::new([text("function")]))
            .await?;
        if !(world
            .is_instance(&function, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if contains(
            world,
            &Val::tuple([text("todo_list"), text("todo")]),
            &world
                .call(&function, "get", Args::new([text("name")]))
                .await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if !equal(
            world,
            &world
                .call(&function, "get", Args::new([text("name")]))
                .await?,
            &text("tool_call"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut arguments = world
            .call(&function, "get", Args::new([text("arguments")]))
            .await?;
        if world
            .is_instance(&arguments, &world.name("builtins:str")?)
            .await?
        {
            arguments = call(world, "json:loads", Args::new([arguments.clone()])).await?;
        }
        if !(world
            .is_instance(&arguments, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let inner_calls = world
            .call(&arguments, "get", Args::new([text("calls")]))
            .await?;
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&inner_calls, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &inner_calls).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let inner = thing_4;
                        if world
                            .is_instance(&inner, &world.name("builtins:dict")?)
                            .await?
                            && (contains(
                                world,
                                &Val::tuple([text("todo_list"), text("todo")]),
                                &world.call(&inner, "get", Args::new([text("name")])).await?,
                            )
                            .await?)
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.todo:_todo_copies`
fn todo_copies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = locals.take("row");
        let identity = locals.take("identity");
        let uid_list = world
            .look_up("persistence.sqlite.conversation._store.identity:_uid_list")
            .await?;
        let hashed = {
            let first_1 = identity.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.conversation._store.todo:_display_identity",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.todo:_display_dedupe_key",
                        Args::new([holder.clone(), row.clone()]),
                    )
                    .await?]),
                )
                .await?
            }
        };
        Ok(list({
            let mut all_2 = Vec::new();
            all_2.push(hashed.clone());
            all_2.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(
                                    world,
                                    &Val::tuple({
                                        let mut all_6 = Vec::new();
                                        all_6.push(item(world, &row, &text("message_uid")).await?);
                                        all_6.extend(
                                            world
                                                .items(
                                                    &world
                                                        .call(
                                                            &uid_list,
                                                            "__call__",
                                                            Args::new([item(
                                                                world,
                                                                &row,
                                                                &text("absorbed_message_uids"),
                                                            )
                                                            .await?]),
                                                        )
                                                        .await?,
                                                )
                                                .await?,
                                        );
                                        all_6
                                    }),
                                )
                                .await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let uid = thing_5;
                                    if !world.is_true(&uid).await? {
                                        continue;
                                    }
                                    all_3.push(Val::tuple([text("uid"), uid.clone()]));
                                }
                                all_3
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_2
        }))
    })
}

/// `persistence.sqlite.conversation._store.todo:_removed_todo_copies`
fn removed_todo_copies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let removed = NewDict::default().done();
        let mut copy = Val::None;
        let mut each_1 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT id, role, timestamp, tool_call_id, tool_calls, tool_name, message_uid, absorbed_message_uids, display_identity, CASE WHEN display_identity IS NULL THEN content END AS content FROM messages WHERE session_id IN (");
shown_3 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([session_ids.clone()])).await?).await?])).await?, ' ', "").await?;
shown_3.push_str(") AND active = 0 AND compacted = 0 AND role = 'tool' AND ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.todo:_TODO_TOOLS").await?, ' ', "").await?;
Val::from(shown_3) }, call(world, "builtins:tuple", Args::new([session_ids.clone()])).await?])).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.todo:_todo_copies",
                    Args::new([
                        holder.clone(),
                        row.clone(),
                        item(world, &row, &text("display_identity")).await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                copy = thing_5;
                put_item(
                    world,
                    &removed,
                    &copy,
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            world
                                .call(&removed, "get", Args::new([copy.clone(), Val::Int(0)]))
                                .await?,
                            item(world, &row, &text("id")).await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(removed.clone())
    })
}

/// `persistence.sqlite.conversation._store.todo:_todo_copy_removed`
fn todo_copy_removed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = locals.take("row");
        let removed = locals.take("removed");
        Ok({
            let first_5 = call(world, "builtins:bool", Args::new([removed.clone()])).await?;
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.todo:_todo_copies",
                            Args::new([holder.clone(), row.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let copy = thing_4;
                        if ordered(
                            world,
                            &world
                                .call(&removed, "get", Args::new([copy.clone(), Val::Int(0)]))
                                .await?,
                            &item(world, &row, &text("id")).await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.todo:get_latest_todo_result",
        get_latest_todo_result
    ),
    code!(
        "persistence.sqlite.conversation._store.todo:get_latest_todo_result.<locals>.is_todo_call",
        get_latest_todo_result_is_todo_call
    ),
    code!(
        "persistence.sqlite.conversation._store.todo:_todo_copies",
        todo_copies
    ),
    code!(
        "persistence.sqlite.conversation._store.todo:_removed_todo_copies",
        removed_todo_copies
    ),
    code!(
        "persistence.sqlite.conversation._store.todo:_todo_copy_removed",
        todo_copy_removed
    ),
];
