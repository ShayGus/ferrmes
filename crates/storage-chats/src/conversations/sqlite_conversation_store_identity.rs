//! `persistence.sqlite.conversation._store.identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.identity:_live_or_column`
fn live_or_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let live_key = locals.take("live_key");
        let column = locals.take("column");
        Ok(if contains(world, &msg, &live_key).await? {
            world
                .call(&msg, "get", Args::new([live_key.clone()]))
                .await?
        } else {
            world.call(&msg, "get", Args::new([column.clone()])).await?
        })
    })
}

/// `persistence.sqlite.conversation._store.identity:_uid_list`
fn uid_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            value = call(
                world,
                "persistence.sqlite.conversation._store.identity:_json_or",
                Args::new([
                    value.clone(),
                    list(vec![]),
                    text("Failed to deserialize a message uid list, falling back to []"),
                ]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.identity:uid_list",
            Args::new([value.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.identity:_uid_map`
fn uid_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            value = call(
                world,
                "persistence.sqlite.conversation._store.identity:_json_or",
                Args::new([
                    value.clone(),
                    NewDict::default().done(),
                    text("Failed to deserialize a tool-call uid map, falling back to {}"),
                ]),
            )
            .await?;
        }
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(world.is_instance(&k, &world.name("builtins:str")?).await?
                    && world.is_true(&k).await?
                    && ((world.is_instance(&v, &world.name("builtins:str")?).await?
                        && world.is_true(&v).await?)
                        || (world.is_instance(&v, &world.name("builtins:list")?).await?
                            && world.is_true(&v).await?
                            && {
                                let mut found_6 = true;
                                let mut each_8 = Each::of(world, &v).await?;
                                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                                    let u = thing_9;
                                    if !(world
                                        .is_instance(&u, &world.name("builtins:str")?)
                                        .await?
                                        && world.is_true(&u).await?)
                                    {
                                        found_6 = false;
                                        break 'search_7;
                                    }
                                }
                                found_6
                            })))
                {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.identity:_tool_call_uid_map`
fn tool_call_uid_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        call(
            world,
            "persistence.sqlite.conversation._store.identity:_uid_map",
            Args::new([call(
                world,
                "persistence.sqlite.conversation._store.identity:_live_or_column",
                Args::new([
                    msg.clone(),
                    world
                        .look_up("persistence.sqlite.conversation._store.identity:TOOL_CALL_UIDS")
                        .await?,
                    text("tool_call_uids"),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.identity:_absorbed_uids_json`
fn absorbed_uids_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let uids = call(
            world,
            "persistence.sqlite.conversation._store.identity:_uid_list",
            Args::new([call(
                world,
                "persistence.sqlite.conversation._store.identity:_live_or_column",
                Args::new([
                    msg.clone(),
                    world
                        .look_up(
                            "persistence.sqlite.conversation._store.identity:ABSORBED_MESSAGE_UIDS",
                        )
                        .await?,
                    text("absorbed_message_uids"),
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(if world.is_true(&uids).await? {
            call(world, "json:dumps", Args::new([uids.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.identity:_tool_call_uids_json`
fn tool_call_uids_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let uids = call(
            world,
            "persistence.sqlite.conversation._store.identity:_tool_call_uid_map",
            Args::new([msg.clone()]),
        )
        .await?;
        Ok(if world.is_true(&uids).await? {
            call(
                world,
                "json:dumps",
                Args::new([uids.clone()]).with("sort_keys", Val::Bool(true)),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.identity:_tool_call_uid_or_none`
fn tool_call_uid_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let uid = call(
            world,
            "persistence.sqlite.conversation._store.identity:_live_or_column",
            Args::new([
                msg.clone(),
                world
                    .look_up("persistence.sqlite.conversation._store.identity:TOOL_CALL_UID")
                    .await?,
                text("tool_call_uid"),
            ]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&uid, &world.name("builtins:str")?)
                .await?
                && world.is_true(&uid).await?
            {
                uid.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.identity:_live_extends`
fn live_extends(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live_uid = locals.take("live_uid");
        let stored_uid = locals.take("stored_uid");
        let stored = if world
            .is_instance(&stored_uid, &world.name("builtins:list")?)
            .await?
        {
            stored_uid.clone()
        } else {
            list(vec![stored_uid.clone()])
        };
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&live_uid, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &item(
                            world,
                            &live_uid,
                            &slice(
                                world,
                                Val::None,
                                call(world, "builtins:len", Args::new([stored.clone()])).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        &stored,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.identity:_fill_missing_tool_call_uids`
fn fill_missing_tool_call_uids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let msg = locals.take("msg");
        let mut calls = Val::None;
        if !(world
            .is_true(&item(world, &row, &text("tool_call_uids")).await?)
            .await?)
            || !(world
                .is_instance(
                    &{
                        calls = world
                            .call(&msg, "get", Args::new([text("tool_calls")]))
                            .await?;
                        calls.clone()
                    },
                    &world.name("builtins:list")?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut live = world
            .call(
                &msg,
                "get",
                Args::new([world
                    .look_up("persistence.sqlite.conversation._store.identity:TOOL_CALL_UIDS")
                    .await?]),
            )
            .await?;
        live = if world
            .is_instance(&live, &world.name("builtins:dict")?)
            .await?
        {
            live.clone()
        } else {
            NewDict::default().done()
        };
        let named = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &calls).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let tc = thing_3;
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.identity:coalesce_tool_call_id",
                        Args::new([tc.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        let mut missing = Val::None;
        if world
            .is_true(&{
                missing = {
                    let new_6 = NewDict::default();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "persistence.sqlite.conversation._store.identity:_uid_map",
                                    Args::new([item(world, &row, &text("tool_call_uids")).await?]),
                                )
                                .await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let k = part_9;
                        let v = part_10;
                        if !((contains(world, &named, &k).await?)
                            && (!contains(world, &live, &k).await?))
                        {
                            continue;
                        }
                        new_6.put(k.clone(), v.clone());
                    }
                    new_6.done()
                };
                missing.clone()
            })
            .await?
        {
            let new_5 = {
                let new_4 = NewDict::default();
                new_4.all(&live, world).await?;
                new_4.all(&missing, world).await?;
                new_4.done()
            };
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation._store.identity:TOOL_CALL_UIDS")
                    .await?,
                new_5,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.identity:_restore_row_identity`
fn restore_row_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let msg = locals.take("msg");
        if world
            .is_true(
                &item(
                    world,
                    &row,
                    &world
                        .look_up("persistence.sqlite.conversation._store.identity:MESSAGE_UID")
                        .await?,
                )
                .await?,
            )
            .await?
        {
            let new_1 = item(
                world,
                &row,
                &world
                    .look_up("persistence.sqlite.conversation._store.identity:MESSAGE_UID")
                    .await?,
            )
            .await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation._store.identity:MESSAGE_UID")
                    .await?,
                new_1,
            )
            .await?;
        }
        let mut stored = Val::None;
        if world
            .is_true(&item(world, &row, &text("tool_call_uids")).await?)
            .await?
            && world
                .is_true(&{
                    stored = call(
                        world,
                        "persistence.sqlite.conversation._store.identity:_uid_map",
                        Args::new([item(world, &row, &text("tool_call_uids")).await?]),
                    )
                    .await?;
                    stored.clone()
                })
                .await?
        {
            let mut live = world
                .call(
                    &msg,
                    "get",
                    Args::new([world
                        .look_up("persistence.sqlite.conversation._store.identity:TOOL_CALL_UIDS")
                        .await?]),
                )
                .await?;
            live = if world
                .is_instance(&live, &world.name("builtins:dict")?)
                .await?
            {
                live.clone()
            } else {
                NewDict::default().done()
            };
            let new_8 = {
                let new_2 = NewDict::default();
                new_2.all(&live, world).await?;
                new_2.all(&{ let new_3 = NewDict::default();
let mut each_4 = Each::of(world, &world.call(&stored, "items", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7] = unpack(world, &thing_5).await?;
let call_id = part_6;
let uid = part_7;
if !(!(world.is_true(&call(world, "persistence.sqlite.conversation._store.identity:_live_extends", Args::new([world.call(&live, "get", Args::new([call_id.clone()])).await?, uid.clone()])).await?).await?)) { continue; }
new_3.put(call_id.clone(), uid.clone());
}
new_3.done() }, world).await?;
                new_2.done()
            };
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation._store.identity:TOOL_CALL_UIDS")
                    .await?,
                new_8,
            )
            .await?;
        }
        if world
            .is_true(&item(world, &row, &text("tool_call_uid")).await?)
            .await?
        {
            let new_9 = item(world, &row, &text("tool_call_uid")).await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation._store.identity:TOOL_CALL_UID")
                    .await?,
                new_9,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.identity:_restore_identity_columns`
fn restore_identity_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let msg = locals.take("msg");
        call(
            world,
            "persistence.sqlite.conversation._store.identity:_restore_row_identity",
            Args::new([row.clone(), msg.clone()]),
        )
        .await?;
        let mut absorbed = Val::None;
        if world
            .is_true(&item(world, &row, &text("absorbed_message_uids")).await?)
            .await?
            && world
                .is_true(&{
                    absorbed = call(
                        world,
                        "persistence.sqlite.conversation._store.identity:_uid_list",
                        Args::new([item(world, &row, &text("absorbed_message_uids")).await?]),
                    )
                    .await?;
                    absorbed.clone()
                })
                .await?
        {
            let new_1 = absorbed.clone();
            put_item(
                world,
                &msg,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.identity:ABSORBED_MESSAGE_UIDS",
                    )
                    .await?,
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.identity:_stable_tool_key`
fn stable_tool_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if !equal(
            world,
            &item(world, &row, &text("role")).await?,
            &text("assistant"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let calls = call(
            world,
            "persistence.sqlite.conversation._store.identity:_json_or",
            Args::new([
                {
                    let first_1 = item(world, &row, &text("tool_calls")).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("[]")
                    }
                },
                list(vec![]),
                text("Failed to deserialize tool_calls, falling back to []"),
            ]),
        )
        .await?;
        let call_ids = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &{
                    let first_5 = calls.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let tc = thing_4;
                    all_2.push(
                        call(
                            world,
                            "persistence.sqlite.conversation._store.identity:coalesce_tool_call_id",
                            Args::new([tc.clone()]),
                        )
                        .await?,
                    );
                }
                all_2
            })]),
        )
        .await?;
        if world.is_true(&call_ids).await?
            && world
                .is_true(&call(world, "builtins:all", Args::new([call_ids.clone()])).await?)
                .await?
        {
            return Ok(Val::tuple([
                text("assistant"),
                Val::None,
                item(world, &row, &text("timestamp")).await?,
                item(world, &row, &text("tool_call_id")).await?,
                call_ids.clone(),
                item(world, &row, &text("tool_name")).await?,
            ]));
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.identity:_live_or_column",
        live_or_column
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_uid_list",
        uid_list
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_uid_map",
        uid_map
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_tool_call_uid_map",
        tool_call_uid_map
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_absorbed_uids_json",
        absorbed_uids_json
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_tool_call_uids_json",
        tool_call_uids_json
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_tool_call_uid_or_none",
        tool_call_uid_or_none
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_live_extends",
        live_extends
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_fill_missing_tool_call_uids",
        fill_missing_tool_call_uids
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_restore_row_identity",
        restore_row_identity
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_restore_identity_columns",
        restore_identity_columns
    ),
    code!(
        "persistence.sqlite.conversation._store.identity:_stable_tool_key",
        stable_tool_key
    ),
];
