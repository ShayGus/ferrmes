//! `persistence.sqlite.housekeeping.profile_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.housekeeping.profile_identity:_optional_table_columns`
fn optional_table_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let existing = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name IN (?, ?, ?)"), world.look_up("persistence.sqlite.housekeeping.profile_identity:_OPTIONAL_TABLE_NAMES").await?])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await?;
        Ok({
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.housekeeping.profile_identity:_OPTIONAL_TABLE_NAMES",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let table = thing_6;
                if !(contains(world, &existing, &table).await?) {
                    continue;
                }
                new_4.put(
                    table.clone(),
                    set(world, {
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([{
                                        let mut shown_10 = String::new();
                                        shown_10.push_str("PRAGMA table_info('");
                                        shown_10 += &shown(world, &table, ' ', "").await?;
                                        shown_10.push_str("')");
                                        Val::from(shown_10)
                                    }]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let row = thing_9;
                            all_7.push(item(world, &row, &Val::Int(1)).await?);
                        }
                        all_7
                    })
                    .await?,
                );
            }
            new_4.done()
        })
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_moved_key`
fn moved_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let old = locals.take("old");
        let new = locals.take("new");
        let old_ns = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:profile_namespace",
            Args::new([old.clone()]),
        )
        .await?;
        if world
            .is_instance(&key, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&key, "startswith", Args::new([old_ns.clone()]))
                        .await?,
                )
                .await?
        {
            return op(
                world,
                Op::Add,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:profile_namespace",
                    Args::new([new.clone()]),
                )
                .await?,
                &item(
                    world,
                    &key,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([old_ns.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_rekey_entry`
fn rekey_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let old = locals.take("old");
        let new = locals.take("new");
        let mut changed = Val::Bool(false);
        let mut session_key = Val::None;
        if !{
            session_key = call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:_moved_key",
                Args::new([
                    world
                        .call(&entry, "get", Args::new([text("session_key")]))
                        .await?,
                    old.clone(),
                    new.clone(),
                ]),
            )
            .await?;
            session_key.clone()
        }
        .is_none()
        {
            put_item(world, &entry, &text("session_key"), session_key.clone()).await?;
            changed = Val::Bool(true);
        }
        let origin = world
            .call(&entry, "get", Args::new([text("origin")]))
            .await?;
        if world
            .is_instance(&origin, &world.name("builtins:dict")?)
            .await?
            && (equal(
                world,
                &world
                    .call(&origin, "get", Args::new([text("profile")]))
                    .await?,
                &old,
            )
            .await?)
        {
            put_item(world, &origin, &text("profile"), new.clone()).await?;
            changed = Val::Bool(true);
        }
        Ok(changed.clone())
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_rebind_config_reference`
fn rebind_config_reference(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let homes = locals.take("homes");
        let prefix = world
            .look_up("gateway.session_policy_credentials:PREFIX")
            .await?;
        let policy = world
            .call(&payload, "get", Args::new([text("policy")]))
            .await?;
        if !(world
            .is_instance(&policy, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let ref_ = world
            .call(&policy, "get", Args::new([text("config_secret_ref")]))
            .await?;
        let source = if world
            .is_instance(&ref_, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&ref_, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
        {
            call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:_receipt",
                Args::new([item(
                    world,
                    &ref_,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?
        } else {
            Val::None
        };
        if source.is_none()
            || (!equal(
                world,
                &world
                    .call(&source, "get", Args::new([text("home")]))
                    .await?,
                &item(world, &homes, &Val::Int(0)).await?,
            )
            .await?)
            || (!equal(
                world,
                &world
                    .call(&source, "get", Args::new([text("profile")]))
                    .await?,
                &item(world, &homes, &Val::Int(0)).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        put_item(
            world,
            &policy,
            &text("config_secret_ref"),
            op(
                world,
                Op::Add,
                &prefix,
                &call(
                    world,
                    "json:dumps",
                    Args::new([call(
                        world,
                        "builtins:dict",
                        Args::new([source.clone()])
                            .with("home", item(world, &homes, &Val::Int(1)).await?)
                            .with("profile", item(world, &homes, &Val::Int(1)).await?),
                    )
                    .await?])
                    .with("sort_keys", Val::Bool(true)),
                )
                .await?,
            )
            .await?,
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_rekey_session_receipts`
fn rekey_session_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let prefix = locals.take("prefix");
        let old = locals.take("old");
        let new = locals.take("new");
        let homes = locals.take("homes");
        let mut rewritten = Val::Int(0);
        let rows = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT key, value FROM state_meta WHERE key GLOB ?"),
                            Val::tuple([op(world, Op::Add, &prefix, &text("*")).await?]),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        let mut payload = Val::None;
        let mut route = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let raw = part_4;
            if {
                payload = call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:_receipt",
                    Args::new([raw.clone()]),
                )
                .await?;
                payload.clone()
            }
            .is_none()
            {
                continue;
            }
            let mut changed = Val::Bool(false);
            if !{
                route = call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:_moved_key",
                    Args::new([
                        world
                            .call(&payload, "get", Args::new([text("route")]))
                            .await?,
                        old.clone(),
                        new.clone(),
                    ]),
                )
                .await?;
                route.clone()
            }
            .is_none()
            {
                put_item(world, &payload, &text("route"), route.clone()).await?;
                changed = Val::Bool(true);
            }
            let entry = world
                .call(&payload, "get", Args::new([text("entry")]))
                .await?;
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.housekeeping.profile_identity:_rekey_entry",
                            Args::new([entry.clone(), old.clone(), new.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                changed = Val::Bool(true);
            }
            if !homes.is_none() && world.is_true(&call(world, "persistence.sqlite.housekeeping.profile_identity:_rebind_config_reference", Args::new([payload.clone(), homes.clone()])).await?).await? {
changed = Val::Bool(true);
}
            if world.is_true(&changed).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE state_meta SET value=? WHERE key=?"),
                            Val::tuple([
                                call(
                                    world,
                                    "json:dumps",
                                    Args::new([payload.clone()])
                                        .with("ensure_ascii", Val::Bool(false)),
                                )
                                .await?,
                                key.clone(),
                            ]),
                        ]),
                    )
                    .await?;
                rewritten = change(world, Op::Add, &rewritten, &Val::Int(1)).await?;
            }
        }
        Ok(rewritten.clone())
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_pairs`
fn pairs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mapping = locals.take("mapping");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&mapping, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let old = part_4;
                let new = part_5;
                if !(world.is_true(&old).await?
                    && world.is_true(&new).await?
                    && (!equal(world, &old, &new).await?))
                {
                    continue;
                }
                all_1.push(Val::tuple([old.clone(), new.clone()]));
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_stored_forms`
fn stored_forms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        set(
            world,
            vec![
                text_.clone(),
                item(
                    world,
                    &call(world, "json:dumps", Args::new([text_.clone()])).await?,
                    &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                )
                .await?,
                item(
                    world,
                    &call(
                        world,
                        "json:dumps",
                        Args::new([text_.clone()]).with("ensure_ascii", Val::Bool(false)),
                    )
                    .await?,
                    &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                )
                .await?,
            ],
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_rewrite_strings`
fn rewrite_strings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let pairs = locals.take("pairs");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            return call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:rehome_text",
                Args::new([value.clone(), pairs.clone()]),
            )
            .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?
        {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &value).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let item_ = thing_3;
                    all_1.push(
                        call(
                            world,
                            "persistence.sqlite.housekeeping.profile_identity:_rewrite_strings",
                            Args::new([item_.clone(), pairs.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            }));
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            return Ok({
                let new_4 = NewDict::default();
                let mut each_5 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let key = part_7;
                    let item_ = part_8;
                    new_4.put(
                        key.clone(),
                        call(
                            world,
                            "persistence.sqlite.housekeeping.profile_identity:_rewrite_strings",
                            Args::new([item_.clone(), pairs.clone()]),
                        )
                        .await?,
                    );
                }
                new_4.done()
            });
        }
        Ok(value.clone())
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_rehomed`
fn rehomed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let pairs = locals.take("pairs");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(value.clone());
        }
        if world.is_true(&world.call(&value, "startswith", Args::new([world.look_up("persistence.sqlite.housekeeping.profile_identity:_CONTENT_JSON_PREFIX").await?])).await?).await? {
let mut decoded = Val::None;
let mut done_1 = block(async {
decoded = call(world, "json:loads", Args::new([item(world, &value, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.housekeeping.profile_identity:_CONTENT_JSON_PREFIX").await?])).await?, Val::None, Val::None).await?).await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_2) = &done_1 {
let error_2 = error_2.clone();
if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
done_1 = block(async {
return Ok(Flow::Return(call(world, "persistence.sqlite.housekeeping.profile_identity:rehome_text", Args::new([value.clone(), pairs.clone()])).await?));
}).await;
}
}
match done_1? {
Flow::Return(value) => return Ok(value),
Flow::Next | Flow::Break | Flow::Continue => {}
}
let rewritten = call(world, "persistence.sqlite.housekeeping.profile_identity:_rewrite_strings", Args::new([decoded.clone(), pairs.clone()])).await?;
return Ok(if equal(world, &rewritten, &decoded).await? { value.clone() } else { op(world, Op::Add, &world.look_up("persistence.sqlite.housekeeping.profile_identity:_CONTENT_JSON_PREFIX").await?, &call(world, "json:dumps", Args::new([rewritten.clone()])).await?).await? });
}
        call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:rehome_text",
            Args::new([value.clone(), pairs.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_rehome_messages`
fn rehome_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let pairs = locals.take("pairs");
        let columns = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA table_info('messages')")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row_2 = thing_3;
                all_1.push(item(world, &row_2, &Val::Int(1)).await?);
            }
            all_1
        })
        .await?;
        let present = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.housekeeping.profile_identity:_MESSAGE_TEXT_COLUMNS",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let column = thing_6;
                if !(contains(world, &columns, &column).await?) {
                    continue;
                }
                all_4.push(column.clone());
            }
            all_4
        });
        let forms = list(vec![]);
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([set(world, {
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &pairs).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let [part_12, part_13] = unpack(world, &thing_11).await?;
                        let old = part_12;
                        let _new = part_13;
                        let mut each_14 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.housekeeping.profile_identity:_stored_forms",
                                Args::new([old.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_15) = each_14.next(world).await? {
                            let form_2 = thing_15;
                            all_9.push(form_2.clone());
                        }
                    }
                    all_9
                })
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let form = thing_8;
            if !world.is_true(&forms).await?
                || !(world
                    .is_true(
                        &world
                            .call(
                                &form,
                                "startswith",
                                Args::new([item(world, &forms, &Val::Int(-1)).await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(&forms, "append", Args::new([form.clone()]))
                    .await?;
            }
        }
        let match_ = world
            .call(
                &text(" OR "),
                "join",
                Args::new([list({
                    let mut all_16 = Vec::new();
                    let mut each_17 = Each::of(world, &present).await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let column = thing_18;
                        let mut each_19 = Each::of(world, &forms).await?;
                        while let Some(thing_20) = each_19.next(world).await? {
                            let _form_2 = thing_20;
                            all_16.push({
                                let mut shown_21 = String::new();
                                shown_21.push_str("instr(");
                                shown_21 += &shown(world, &column, ' ', "").await?;
                                shown_21.push_str(", ?) > 0");
                                Val::from(shown_21)
                            });
                        }
                    }
                    all_16
                })]),
            )
            .await?;
        let params = list({
            let mut all_22 = Vec::new();
            let mut each_23 = Each::of(world, &present).await?;
            while let Some(thing_24) = each_23.next(world).await? {
                let _column = thing_24;
                let mut each_25 = Each::of(world, &forms).await?;
                while let Some(thing_26) = each_25.next(world).await? {
                    let form_2 = thing_26;
                    all_22.push(form_2.clone());
                }
            }
            all_22
        });
        let mut changed = Val::Int(0);
        let mut assignments = Val::None;
        let mut each_27 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_29 = String::new();
                                    shown_29.push_str("SELECT id, ");
                                    shown_29 += &shown(
                                        world,
                                        &world
                                            .call(&text(", "), "join", Args::new([present.clone()]))
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_29.push_str(" FROM messages WHERE ");
                                    shown_29 += &shown(world, &match_, ' ', "").await?;
                                    Val::from(shown_29)
                                },
                                params.clone(),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_28) = each_27.next(world).await? {
            let row = thing_28;
            let values = {
                let new_30 = NewDict::default();
                let mut each_31 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([present.clone()])).await?,
                )
                .await?;
                while let Some(thing_32) = each_31.next(world).await? {
                    let [part_33, part_34] = unpack(world, &thing_32).await?;
                    let index = part_33;
                    let column = part_34;
                    new_30.put(
                        column.clone(),
                        item(
                            world,
                            &row,
                            &op(world, Op::Add, &index, &Val::Int(1)).await?,
                        )
                        .await?,
                    );
                }
                new_30.done()
            };
            let updated = {
                let new_35 = NewDict::default();
                let mut each_36 =
                    Each::of(world, &world.call(&values, "items", Args::default()).await?).await?;
                while let Some(thing_37) = each_36.next(world).await? {
                    let [part_38, part_39] = unpack(world, &thing_37).await?;
                    let column = part_38;
                    let value = part_39;
                    new_35.put(
                        column.clone(),
                        call(
                            world,
                            "persistence.sqlite.housekeeping.profile_identity:_rehomed",
                            Args::new([value.clone(), pairs.clone()]),
                        )
                        .await?,
                    );
                }
                new_35.done()
            };
            let moved = {
                let new_40 = NewDict::default();
                let mut each_41 = Each::of(
                    world,
                    &world.call(&updated, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_42) = each_41.next(world).await? {
                    let [part_43, part_44] = unpack(world, &thing_42).await?;
                    let column = part_43;
                    let value = part_44;
                    if !(!equal(world, &value, &item(world, &values, &column).await?).await?) {
                        continue;
                    }
                    new_40.put(column.clone(), value.clone());
                }
                new_40.done()
            };
            if world.is_true(&moved).await? {
                assignments = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_45 = Vec::new();
                            let mut each_46 = Each::of(world, &moved).await?;
                            while let Some(thing_47) = each_46.next(world).await? {
                                let column = thing_47;
                                all_45.push({
                                    let mut shown_48 = String::new();
                                    shown_48 += &shown(world, &column, ' ', "").await?;
                                    shown_48.push_str(" = ?");
                                    Val::from(shown_48)
                                });
                            }
                            all_45
                        })]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_49 = String::new();
                                shown_49.push_str("UPDATE messages SET ");
                                shown_49 += &shown(world, &assignments, ' ', "").await?;
                                shown_49.push_str(" WHERE id = ?");
                                Val::from(shown_49)
                            },
                            Val::tuple({
                                let mut all_50 = Vec::new();
                                all_50.extend(
                                    world
                                        .items(
                                            &world.call(&moved, "values", Args::default()).await?,
                                        )
                                        .await?,
                                );
                                all_50.push(item(world, &row, &Val::Int(0)).await?);
                                all_50
                            }),
                        ]),
                    )
                    .await?;
                changed = change(world, Op::Add, &changed, &Val::Int(1)).await?;
            }
        }
        Ok(changed.clone())
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:_rebind_policy_homes`
fn rebind_policy_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let moved = locals.take("moved");
        let mut changed = Val::Int(0);
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT key, value FROM state_meta WHERE key GLOB ?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.housekeeping.profile_identity:POLICY_PREFIX").await?, &text("*")).await?])])).await?, "fetchall", Args::default()).await?;
        let mut payload = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let raw = part_4;
            if {
                payload = call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:_receipt",
                    Args::new([raw.clone()]),
                )
                .await?;
                payload.clone()
            }
            .is_none()
            {
                continue;
            }
            if {
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &moved).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let pair = thing_8;
                    if world.is_true(&call(world, "persistence.sqlite.housekeeping.profile_identity:_rebind_config_reference", Args::new([payload.clone(), pair.clone()])).await?).await? {
found_5 = true;
break 'search_6;
}
                }
                found_5
            } {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE state_meta SET value=? WHERE key=?"),
                            Val::tuple([
                                call(
                                    world,
                                    "json:dumps",
                                    Args::new([payload.clone()])
                                        .with("ensure_ascii", Val::Bool(false)),
                                )
                                .await?,
                                key.clone(),
                            ]),
                        ]),
                    )
                    .await?;
                changed = change(world, Op::Add, &changed, &Val::Int(1)).await?;
            }
        }
        Ok(changed.clone())
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.__init__`
fn sqlite_profile_identity_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rekey_profile`
fn sqlite_profile_identity_repository_rekey_profile(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let old_name = locals.take("old_name");
        let new_name = locals.take("new_name");
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &{
                            let first_1 = old_name.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                world
                    .call(
                        &{
                            let first_2 = new_name.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        let old = Shared::of(part_3);
        let new = Shared::of(part_4);
        let counts = Shared::of(NewDict::default().done());
        if !world.is_true(&old.get()).await?
            || !world.is_true(&new.get()).await?
            || (equal(world, &old.get(), &new.get()).await?)
        {
            return call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:ProfileRekeyCounts",
                Args::default(),
            )
            .await;
        }
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:profile_namespace",
                    Args::new([old.get()]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:profile_namespace",
                    Args::new([new.get()]),
                )
                .await?,
            ]),
        )
        .await?;
        let old_ns = Shared::of(part_5);
        let new_ns = Shared::of(part_6);
        let ns_len = Shared::of(call(world, "builtins:len", Args::new([old_ns.get()])).await?);
        let do_ = world.closure("persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rekey_profile.<locals>._do", &[], sqlite_profile_identity_repository_rekey_profile_do, vec![Param { name: "conn", kind: "", default: None }], &[("counts", &counts), ("new", &new), ("new_ns", &new_ns), ("ns_len", &ns_len), ("old", &old), ("old_ns", &old_ns), ("self", &this)]);
        let scope_7 = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this.get(), "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([do_.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_7, done_8).await?;
        call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:ProfileRekeyCounts",
            Args::default().all_named(&counts.get(), world).await?,
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rekey_profile.<locals>._do`
fn sqlite_profile_identity_repository_rekey_profile_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let counts = locals.shared("counts");
        let new = locals.shared("new");
        let new_ns = locals.shared("new_ns");
        let ns_len = locals.shared("ns_len");
        let old = locals.shared("old");
        let old_ns = locals.shared("old_ns");
        let this = locals.shared("self");
        let existing = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text(
                                    "SELECT name FROM sqlite_master WHERE type='table'",
                                )]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(0)).await?);
            }
            all_1
        })
        .await?;
        let topic_columns = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:_optional_table_columns",
            Args::new([conn.clone()]),
        )
        .await?;
        let mut collision = world.call(&world.call(&conn, "execute", Args::new([text("SELECT old.scope, ? || substr(old.session_key, ?) FROM gateway_routing AS old JOIN gateway_routing AS target ON target.scope = old.scope AND target.session_key = ? || substr(old.session_key, ?) WHERE substr(old.session_key, 1, ?) = ? LIMIT 1"), Val::tuple([new_ns.get(), op(world, Op::Add, &ns_len.get(), &Val::Int(1)).await?, new_ns.get(), op(world, Op::Add, &ns_len.get(), &Val::Int(1)).await?, ns_len.get(), old_ns.get()])])).await?, "fetchone", Args::default()).await?;
        if !collision.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:ProfileIdentityCollision",
                    Args::new([new.get(), {
                        let mut shown_4 = String::new();
                        shown_4.push_str("profile routing collision in scope ");
                        shown_4 += &shown(
                            world,
                            &item(world, &collision, &Val::Int(0)).await?,
                            'r',
                            "",
                        )
                        .await?;
                        shown_4.push_str(": ");
                        shown_4 += &shown(
                            world,
                            &item(world, &collision, &Val::Int(1)).await?,
                            'r',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut table = Val::None;
        let mut each_5 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("telegram_dm_topic_mode"),
                    Val::tuple([text("chat_id")]),
                ]),
                Val::tuple([
                    text("telegram_dm_topic_bindings"),
                    Val::tuple([text("chat_id"), text("thread_id")]),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            table = part_7;
            let columns = part_8;
            if !contains(
                world,
                &world
                    .call(
                        &topic_columns,
                        "get",
                        Args::new([
                            table.clone(),
                            call(world, "builtins:set", Args::default()).await?,
                        ]),
                    )
                    .await?,
                &text("profile_name"),
            )
            .await?
            {
                continue;
            }
            let equality = world
                .call(
                    &text(" AND "),
                    "join",
                    Args::new([list({
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(world, &columns).await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let column = thing_11;
                            all_9.push({
                                let mut shown_12 = String::new();
                                shown_12.push_str("target.");
                                shown_12 += &shown(world, &column, ' ', "").await?;
                                shown_12.push_str(" = old.");
                                shown_12 += &shown(world, &column, ' ', "").await?;
                                Val::from(shown_12)
                            });
                        }
                        all_9
                    })]),
                )
                .await?;
            collision = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_13 = String::new();
                                    shown_13.push_str("SELECT 1 FROM ");
                                    shown_13 += &shown(world, &table, ' ', "").await?;
                                    shown_13.push_str(" AS old JOIN ");
                                    shown_13 += &shown(world, &table, ' ', "").await?;
                                    shown_13.push_str(" AS target ON target.profile_name = ? AND ");
                                    shown_13 += &shown(world, &equality, ' ', "").await?;
                                    shown_13.push_str(" WHERE old.profile_name = ? LIMIT 1");
                                    Val::from(shown_13)
                                },
                                Val::tuple([new.get(), old.get()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if !collision.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.housekeeping.profile_identity:ProfileIdentityCollision",
                        Args::new([new.get(), {
                            let mut shown_14 = String::new();
                            shown_14.push_str("profile identity collision in ");
                            shown_14 += &shown(world, &table, ' ', "").await?;
                            Val::from(shown_14)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let new_15 = world
            .get(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE sessions SET profile_name = ? WHERE profile_name = ?"),
                            Val::tuple([new.get(), old.get()]),
                        ]),
                    )
                    .await?,
                "rowcount",
            )
            .await?;
        put_item(world, &counts.get(), &text("sessions_profile_name"), new_15).await?;
        let new_16 = world
            .get(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE gateway_heartbeats SET profile = ? WHERE profile = ?"),
                            Val::tuple([new.get(), old.get()]),
                        ]),
                    )
                    .await?,
                "rowcount",
            )
            .await?;
        put_item(
            world,
            &counts.get(),
            &text("gateway_heartbeats_profile"),
            new_16,
        )
        .await?;
        let new_17 = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET session_key = ? || substr(session_key, ?) WHERE substr(session_key, 1, ?) = ?"), Val::tuple([new_ns.get(), op(world, Op::Add, &ns_len.get(), &Val::Int(1)).await?, ns_len.get(), old_ns.get()])])).await?, "rowcount").await?;
        put_item(world, &counts.get(), &text("sessions_session_key"), new_17).await?;
        let mut origin_count = Val::Int(0);
        let mut payload = Val::None;
        let mut each_18 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, origin_json FROM sessions WHERE origin_json IS NOT NULL")])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let [part_20, part_21] = unpack(world, &thing_19).await?;
            let session_id = part_20;
            let origin_json = part_21;
            let mut done_22 = block(async {
                payload = call(world, "json:loads", Args::new([origin_json.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_23) = &done_22 {
                let error_23 = error_23.clone();
                if takes(
                    world,
                    &error_23,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    done_22 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_22? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if world
                .is_instance(&payload, &world.name("builtins:dict")?)
                .await?
                && (equal(
                    world,
                    &world
                        .call(&payload, "get", Args::new([text("profile")]))
                        .await?,
                    &old.get(),
                )
                .await?)
            {
                put_item(world, &payload, &text("profile"), new.get()).await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE sessions SET origin_json = ? WHERE id = ?"),
                            Val::tuple([
                                call(
                                    world,
                                    "json:dumps",
                                    Args::new([payload.clone()])
                                        .with("ensure_ascii", Val::Bool(false)),
                                )
                                .await?,
                                session_id.clone(),
                            ]),
                        ]),
                    )
                    .await?;
                origin_count = change(world, Op::Add, &origin_count, &Val::Int(1)).await?;
            }
        }
        let new_24 = origin_count.clone();
        put_item(world, &counts.get(), &text("sessions_origin_json"), new_24).await?;
        if contains(world, &existing, &text("delivery_obligations")).await? {
            if contains(
                world,
                &world
                    .call(
                        &topic_columns,
                        "get",
                        Args::new([
                            text("delivery_obligations"),
                            call(world, "builtins:set", Args::default()).await?,
                        ]),
                    )
                    .await?,
                &text("adapter_profile"),
            )
            .await?
            {
                let new_25 = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations SET adapter_profile = ? WHERE adapter_profile = ?"), Val::tuple([new.get(), old.get()])])).await?, "rowcount").await?;
                put_item(
                    world,
                    &counts.get(),
                    &text("delivery_obligations_adapter_profile"),
                    new_25,
                )
                .await?;
            }
            let new_26 = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations SET session_key = ? || substr(session_key, ?) WHERE substr(session_key, 1, ?) = ?"), Val::tuple([new_ns.get(), op(world, Op::Add, &ns_len.get(), &Val::Int(1)).await?, ns_len.get(), old_ns.get()])])).await?, "rowcount").await?;
            put_item(
                world,
                &counts.get(),
                &text("delivery_obligations_session_key"),
                new_26,
            )
            .await?;
        }
        let mut each_27 = Each::of(
            world,
            &Val::tuple([
                text("telegram_dm_topic_mode"),
                text("telegram_dm_topic_bindings"),
            ]),
        )
        .await?;
        while let Some(thing_28) = each_27.next(world).await? {
            table = thing_28;
            if contains(
                world,
                &world
                    .call(
                        &topic_columns,
                        "get",
                        Args::new([
                            table.clone(),
                            call(world, "builtins:set", Args::default()).await?,
                        ]),
                    )
                    .await?,
                &text("profile_name"),
            )
            .await?
            {
                let new_30 = world
                    .get(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    {
                                        let mut shown_29 = String::new();
                                        shown_29.push_str("UPDATE ");
                                        shown_29 += &shown(world, &table, ' ', "").await?;
                                        shown_29.push_str(
                                            " SET profile_name = ? WHERE profile_name = ?",
                                        );
                                        Val::from(shown_29)
                                    },
                                    Val::tuple([new.get(), old.get()]),
                                ]),
                            )
                            .await?,
                        "rowcount",
                    )
                    .await?;
                put_item(
                    world,
                    &counts.get(),
                    &{
                        let mut shown_31 = String::new();
                        shown_31 += &shown(world, &table, ' ', "").await?;
                        shown_31.push_str("_profile_name");
                        Val::from(shown_31)
                    },
                    new_30,
                )
                .await?;
            }
        }
        if contains(
            world,
            &world
                .call(
                    &topic_columns,
                    "get",
                    Args::new([
                        text("telegram_dm_topic_bindings"),
                        call(world, "builtins:set", Args::default()).await?,
                    ]),
                )
                .await?,
            &text("session_key"),
        )
        .await?
        {
            let new_32 = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE telegram_dm_topic_bindings SET session_key = ? || substr(session_key, ?) WHERE substr(session_key, 1, ?) = ?"), Val::tuple([new_ns.get(), op(world, Op::Add, &ns_len.get(), &Val::Int(1)).await?, ns_len.get(), old_ns.get()])])).await?, "rowcount").await?;
            put_item(
                world,
                &counts.get(),
                &text("telegram_dm_topic_bindings_session_key"),
                new_32,
            )
            .await?;
        }
        let routing = world.call(&world.call(&conn, "execute", Args::new([text("SELECT rowid, session_key, entry_json FROM gateway_routing WHERE substr(session_key, 1, ?) = ?"), Val::tuple([ns_len.get(), old_ns.get()])])).await?, "fetchall", Args::default()).await?;
        let mut each_33 = Each::of(world, &routing).await?;
        while let Some(thing_34) = each_33.next(world).await? {
            let [part_35, part_36, part_37] = unpack(world, &thing_34).await?;
            let rowid = part_35;
            let session_key = part_36;
            let entry_json = part_37;
            let new_session_key = op(
                world,
                Op::Add,
                &new_ns.get(),
                &item(
                    world,
                    &session_key,
                    &slice(world, ns_len.get(), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            let mut new_json = entry_json.clone();
            if world.is_true(&entry_json).await? {
                let mut done_38 = block(async {
                    payload = call(world, "json:loads", Args::new([entry_json.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_39) = &done_38 {
                    let error_39 = error_39.clone();
                    if takes(
                        world,
                        &error_39,
                        &Val::tuple([
                            world.name("builtins:ValueError")?,
                            world.name("builtins:TypeError")?,
                        ]),
                    )
                    .await?
                    {
                        done_38 = block(async {
                            payload = Val::None;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_38?;
                if world
                    .is_instance(&payload, &world.name("builtins:dict")?)
                    .await?
                {
                    call(
                        world,
                        "persistence.sqlite.housekeeping.profile_identity:_rekey_entry",
                        Args::new([payload.clone(), old.get(), new.get()]),
                    )
                    .await?;
                    new_json = call(
                        world,
                        "json:dumps",
                        Args::new([payload.clone()]).with("ensure_ascii", Val::Bool(false)),
                    )
                    .await?;
                }
            }
            world.call(&conn, "execute", Args::new([text("UPDATE gateway_routing SET session_key = ?, entry_json = ? WHERE rowid = ?"), Val::tuple([new_session_key.clone(), new_json.clone(), rowid.clone()])])).await?;
        }
        let new_40 = call(world, "builtins:len", Args::new([routing.clone()])).await?;
        put_item(world, &counts.get(), &text("gateway_routing"), new_40).await?;
        let new_41 = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:_rekey_session_receipts",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.housekeeping.profile_identity:API_BINDING_PREFIX")
                    .await?,
                old.get(),
                new.get(),
            ]),
        )
        .await?;
        put_item(world, &counts.get(), &text("api_binding_receipts"), new_41).await?;
        let home = world.get(&this.get(), "_store.scope.profile_dir").await?;
        let homes = if equal(world, &world.get(&home, "name").await?, &new.get()).await? {
            Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&home, "with_name", Args::new([old.get()]))
                        .await?]),
                )
                .await?,
                call(world, "builtins:str", Args::new([home.clone()])).await?,
            ])
        } else {
            Val::None
        };
        let new_42 = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:_rekey_session_receipts",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.housekeeping.profile_identity:POLICY_PREFIX")
                    .await?,
                old.get(),
                new.get(),
                homes.clone(),
            ]),
        )
        .await?;
        put_item(world, &counts.get(), &text("local_policy_receipts"), new_42).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.purge_profile`
fn sqlite_profile_identity_repository_purge_profile(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        let routes_only = locals.shared("routes_only");
        let name = Shared::of(
            world
                .call(
                    &{
                        let first_1 = profile.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?,
        );
        let counts = Shared::of(NewDict::default().done());
        if !world.is_true(&name.get()).await? {
            return call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:ProfilePurgeCounts",
                Args::default(),
            )
            .await;
        }
        let ns = Shared::of(
            call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:profile_namespace",
                Args::new([name.get()]),
            )
            .await?,
        );
        let ns_len = Shared::of(call(world, "builtins:len", Args::new([ns.get()])).await?);
        let do_ = world.closure("persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.purge_profile.<locals>._do", &[], sqlite_profile_identity_repository_purge_profile_do, vec![Param { name: "conn", kind: "", default: None }], &[("counts", &counts), ("name", &name), ("ns", &ns), ("ns_len", &ns_len), ("routes_only", &routes_only)]);
        let scope_2 = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([do_.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:ProfilePurgeCounts",
            Args::default().all_named(&counts.get(), world).await?,
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.purge_profile.<locals>._do`
fn sqlite_profile_identity_repository_purge_profile_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let counts = locals.shared("counts");
        let name = locals.shared("name");
        let ns = locals.shared("ns");
        let ns_len = locals.shared("ns_len");
        let routes_only = locals.shared("routes_only");
        let existing = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text(
                                    "SELECT name FROM sqlite_master WHERE type='table'",
                                )]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(0)).await?);
            }
            all_1
        })
        .await?;
        let topic_columns = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:_optional_table_columns",
            Args::new([conn.clone()]),
        )
        .await?;
        if contains(world, &existing, &text("gateway_routing")).await? {
            let new_4 = world.get(&world.call(&conn, "execute", Args::new([text("DELETE FROM gateway_routing WHERE substr(session_key, 1, ?) = ?"), Val::tuple([ns_len.get(), ns.get()])])).await?, "rowcount").await?;
            put_item(world, &counts.get(), &text("gateway_routing"), new_4).await?;
        }
        if (contains(world, &existing, &text("gateway_heartbeats")).await?)
            && !world.is_true(&routes_only.get()).await?
        {
            let new_5 = world
                .get(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("DELETE FROM gateway_heartbeats WHERE profile = ?"),
                                Val::tuple([name.get()]),
                            ]),
                        )
                        .await?,
                    "rowcount",
                )
                .await?;
            put_item(world, &counts.get(), &text("gateway_heartbeats"), new_5).await?;
        }
        let mut by_profile = Val::None;
        let mut params = Val::None;
        if (contains(world, &existing, &text("delivery_obligations")).await?)
            && !world.is_true(&routes_only.get()).await?
        {
            by_profile = if contains(
                world,
                &world
                    .call(
                        &topic_columns,
                        "get",
                        Args::new([
                            text("delivery_obligations"),
                            call(world, "builtins:set", Args::default()).await?,
                        ]),
                    )
                    .await?,
                &text("adapter_profile"),
            )
            .await?
            {
                text("adapter_profile = ? OR ")
            } else {
                text("")
            };
            params = if world.is_true(&by_profile).await? {
                Val::tuple([
                    call(world, "time:time", Args::default()).await?,
                    name.get(),
                    ns_len.get(),
                    ns.get(),
                ])
            } else {
                Val::tuple([
                    call(world, "time:time", Args::default()).await?,
                    ns_len.get(),
                    ns.get(),
                ])
            };
            let new_7 = world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("UPDATE delivery_obligations SET state='abandoned', updated_at=? WHERE (");
shown_6 += &shown(world, &by_profile, ' ', "").await?;
shown_6.push_str("substr(session_key, 1, ?) = ?) AND state NOT IN ('delivered', 'abandoned')");
Val::from(shown_6) }, params.clone()])).await?, "rowcount").await?;
            put_item(world, &counts.get(), &text("delivery_obligations"), new_7).await?;
        }
        if contains(
            world,
            &world
                .call(
                    &topic_columns,
                    "get",
                    Args::new([
                        text("telegram_dm_topic_mode"),
                        call(world, "builtins:set", Args::default()).await?,
                    ]),
                )
                .await?,
            &text("profile_name"),
        )
        .await?
        {
            let new_8 = world
                .get(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("DELETE FROM telegram_dm_topic_mode WHERE profile_name = ?"),
                                Val::tuple([name.get()]),
                            ]),
                        )
                        .await?,
                    "rowcount",
                )
                .await?;
            put_item(world, &counts.get(), &text("telegram_dm_topic_mode"), new_8).await?;
        }
        let binding_columns = world
            .call(
                &topic_columns,
                "get",
                Args::new([
                    text("telegram_dm_topic_bindings"),
                    call(world, "builtins:set", Args::default()).await?,
                ]),
            )
            .await?;
        if contains(world, &binding_columns, &text("session_key")).await? {
            by_profile = if contains(world, &binding_columns, &text("profile_name")).await? {
                text("profile_name = ? OR ")
            } else {
                text("")
            };
            params = if world.is_true(&by_profile).await? {
                Val::tuple([name.get(), ns_len.get(), ns.get()])
            } else {
                Val::tuple([ns_len.get(), ns.get()])
            };
            let new_10 = world
                .get(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_9 = String::new();
                                    shown_9
                                        .push_str("DELETE FROM telegram_dm_topic_bindings WHERE ");
                                    shown_9 += &shown(world, &by_profile, ' ', "").await?;
                                    shown_9.push_str("substr(session_key, 1, ?) = ?");
                                    Val::from(shown_9)
                                },
                                params.clone(),
                            ]),
                        )
                        .await?,
                    "rowcount",
                )
                .await?;
            put_item(
                world,
                &counts.get(),
                &text("telegram_dm_topic_bindings"),
                new_10,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rehome_paths`
fn sqlite_profile_identity_repository_rehome_paths(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefixes = locals.take("prefixes");
        let homes = locals.take("homes");
        let pairs = Shared::of(
            call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:_pairs",
                Args::new([prefixes.clone()]),
            )
            .await?,
        );
        let moved = Shared::of(
            call(
                world,
                "persistence.sqlite.housekeeping.profile_identity:_pairs",
                Args::new([{
                    let first_1 = homes.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }]),
            )
            .await?,
        );
        let changed = Shared::of(list(vec![Val::Int(0)]));
        if !world.is_true(&pairs.get()).await? && !world.is_true(&moved.get()).await? {
            return Ok(Val::Int(0));
        }
        let do_ = world.closure("persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rehome_paths.<locals>._do", &[], sqlite_profile_identity_repository_rehome_paths_do, vec![Param { name: "conn", kind: "", default: None }], &[("changed", &changed), ("moved", &moved), ("pairs", &pairs)]);
        let scope_2 = call(
            world,
            "persistence.sqlite.housekeeping.profile_identity:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([do_.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        item(world, &changed.get(), &Val::Int(0)).await
    })
}

/// `persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rehome_paths.<locals>._do`
fn sqlite_profile_identity_repository_rehome_paths_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let changed = locals.shared("changed");
        let moved = locals.shared("moved");
        let pairs = locals.shared("pairs");
        if world.is_true(&pairs.get()).await? {
            let own_1 = changed.get();
            let index_2 = Val::Int(0);
            let new = change(
                world,
                Op::Add,
                &item(world, &own_1, &index_2).await?,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:_rehome_messages",
                    Args::new([conn.clone(), pairs.get()]),
                )
                .await?,
            )
            .await?;
            put_item(world, &own_1, &index_2, new).await?;
        }
        if world.is_true(&moved.get()).await? {
            let own_3 = changed.get();
            let index_4 = Val::Int(0);
            let new = change(
                world,
                Op::Add,
                &item(world, &own_3, &index_4).await?,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.profile_identity:_rebind_policy_homes",
                    Args::new([conn.clone(), moved.get()]),
                )
                .await?,
            )
            .await?;
            put_item(world, &own_3, &index_4, new).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_optional_table_columns",
        optional_table_columns
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_moved_key",
        moved_key
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_rekey_entry",
        rekey_entry
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_rebind_config_reference",
        rebind_config_reference
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_rekey_session_receipts",
        rekey_session_receipts
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_pairs",
        pairs
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_stored_forms",
        stored_forms
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_rewrite_strings",
        rewrite_strings
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_rehomed",
        rehomed
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_rehome_messages",
        rehome_messages
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:_rebind_policy_homes",
        rebind_policy_homes
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.__init__",
        sqlite_profile_identity_repository_init
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rekey_profile",
        sqlite_profile_identity_repository_rekey_profile
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rekey_profile.<locals>._do",
        sqlite_profile_identity_repository_rekey_profile_do
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.purge_profile",
        sqlite_profile_identity_repository_purge_profile
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.purge_profile.<locals>._do",
        sqlite_profile_identity_repository_purge_profile_do
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rehome_paths",
        sqlite_profile_identity_repository_rehome_paths
    ),
    code!(
        "persistence.sqlite.housekeeping.profile_identity:SQLiteProfileIdentityRepository.rehome_paths.<locals>._do",
        sqlite_profile_identity_repository_rehome_paths_do
    ),
];
