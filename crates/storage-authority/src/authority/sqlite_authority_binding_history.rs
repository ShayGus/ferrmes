//! `persistence.sqlite.authority._binding_history` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._binding_history:_history_row`
fn history_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let owner = locals.take("owner");
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &item(world, &row, &text("source")).await?,
                    &text("import"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.authority._binding_history:legacy_history_row",
                    Args::new([
                        call(world, "builtins:dict", Args::new([row.clone()])).await?,
                        owner.clone(),
                    ]),
                )
                .await?
            }
        })
    })
}

/// `persistence.sqlite.authority._binding_history:_owner_user`
fn owner_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let owner = locals.take("owner");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_history:legacy_account_label",
                        Args::new([
                            call(world, "builtins:dict", Args::new([row.clone()])).await?,
                            owner.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                Val::None
            } else {
                item(world, &row, &text("user_id")).await?
            },
        )
    })
}

/// `persistence.sqlite.authority._binding_history:import_history_control`
fn import_history_control(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actor = locals.take("actor");
        let session_ids = locals.take("session_ids");
        let binding = call(
            world,
            "json:dumps",
            Args::new([list(vec![
                world.get(&actor, "profile_id").await?,
                world.get(&actor, "subject").await?,
            ])])
            .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await?;
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            if world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM sessions WHERE id=?"),
                                Val::tuple([sid.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none()
            {
                world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?)"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._binding_history:BINDING_PREFIX").await?, &sid).await?, binding.clone()])])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._binding_history:authorize_history`
fn authorize_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actor = locals.take("actor");
        let session_id = locals.take("session_id");
        let claim = locals.take("claim");
        let owner = locals.take("owner");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(&item(world, &row, &text("session_key")).await?)
            .await?
            || world
                .is_true(&item(world, &row, &text("chat_id")).await?)
                .await?
            || world
                .is_true(&item(world, &row, &text("origin_json")).await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let key = op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.authority._binding_history:BINDING_PREFIX")
                .await?,
            &session_id,
        )
        .await?;
        let binding = call(
            world,
            "json:dumps",
            Args::new([list(vec![
                world.get(&actor, "profile_id").await?,
                world.get(&actor, "subject").await?,
            ])])
            .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await?;
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !saved.is_none() {
            if !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_history:binding_names",
                        Args::new([
                            item(world, &saved, &Val::Int(0)).await?,
                            world.get(&actor, "subject").await?,
                            owner.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_history:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority._binding_history:_history_row",
                    Args::new([row.clone(), owner.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority._binding_history:_owner_user",
                    Args::new([row.clone(), owner.clone()]),
                )
                .await?,
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_history:login_owned_by",
                        Args::new([
                            call(world, "builtins:dict", Args::new([row.clone()])).await?,
                            world.get(&actor, "subject").await?,
                            owner.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._binding_history:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(&world.get(&actor, "may_create").await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._binding_history:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&claim).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                        Val::tuple([key.clone(), binding.clone()]),
                    ]),
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.authority._binding_history:history_binding`
fn history_binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let saved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._binding_history:BINDING_PREFIX").await?, &session_id).await?])])).await?, "fetchone", Args::default()).await?;
        Ok(if world.is_true(&saved).await? {
            item(world, &saved, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority._binding_history:history_bindings`
fn history_bindings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let keys = call(
            world,
            "json:dumps",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &session_ids).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let sid = thing_3;
                    all_1.push(
                        op(
                            world,
                            Op::Add,
                            &world
                                .look_up(
                                    "persistence.sqlite.authority._binding_history:BINDING_PREFIX",
                                )
                                .await?,
                            &sid,
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await?;
        let saved = call(world, "builtins:dict", Args::new([world.call(&world.call(&conn, "execute", Args::new([text("SELECT key, value FROM state_meta WHERE key IN (SELECT value FROM json_each(?))"), Val::tuple([keys.clone()])])).await?, "fetchall", Args::default()).await?])).await?;
        Ok({
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &session_ids).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let sid = thing_6;
                new_4.put(sid.clone(), world.call(&saved, "get", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._binding_history:BINDING_PREFIX").await?, &sid).await?])).await?);
            }
            new_4.done()
        })
    })
}

/// `persistence.sqlite.authority._binding_history:same_history_owner`
fn same_history_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let anchor_id = locals.take("anchor_id");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        let columns =
            text("SELECT source,user_id,session_key,chat_id,origin_json FROM sessions WHERE id=?");
        let [part_4, part_5] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 =
                        Each::of(world, &Val::tuple([anchor_id.clone(), session_id.clone()]))
                            .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let sid = thing_3;
                        all_1.push(
                            world
                                .call(
                                    &world
                                        .call(
                                            &conn,
                                            "execute",
                                            Args::new([columns.clone(), Val::tuple([sid.clone()])]),
                                        )
                                        .await?,
                                    "fetchone",
                                    Args::default(),
                                )
                                .await?,
                        );
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let anchor = part_4;
        let row = part_5;
        if anchor.is_none() || row.is_none() {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(&item(world, &row, &text("session_key")).await?)
            .await?
            || world
                .is_true(&item(world, &row, &text("chat_id")).await?)
                .await?
            || world
                .is_true(&item(world, &row, &text("origin_json")).await?)
                .await?
        {
            return Ok(Val::Bool(
                equal(
                    world,
                    &item(
                        world,
                        &call(world, "builtins:tuple", Args::new([row.clone()])).await?,
                        &slice(world, Val::Int(1), Val::Int(4), Val::None).await?,
                    )
                    .await?,
                    &item(
                        world,
                        &call(world, "builtins:tuple", Args::new([anchor.clone()])).await?,
                        &slice(world, Val::Int(1), Val::Int(4), Val::None).await?,
                    )
                    .await?,
                )
                .await?,
            ));
        }
        let binding = call(
            world,
            "persistence.sqlite.authority._binding_history:history_binding",
            Args::new([conn.clone(), session_id.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority._binding_history:bindings_agree",
                    Args::new([
                        binding.clone(),
                        call(
                            world,
                            "persistence.sqlite.authority._binding_history:history_binding",
                            Args::new([conn.clone(), anchor_id.clone()]),
                        )
                        .await?,
                        owner.clone(),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let routeless_peer = Val::Bool(
            (equal(
                world,
                &item(world, &row, &text("source")).await?,
                &item(world, &anchor, &text("source")).await?,
            )
            .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:any",
                            Args::new([item(
                                world,
                                &call(world, "builtins:tuple", Args::new([anchor.clone()])).await?,
                                &slice(world, Val::Int(2), Val::Int(5), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?),
        );
        let row_owner = call(
            world,
            "persistence.sqlite.authority._binding_history:_owner_user",
            Args::new([row.clone(), owner.clone()]),
        )
        .await?;
        Ok({
            let first_10 = Val::Bool(!binding.is_none());
            if world.is_true(&first_10).await? {
                first_10
            } else {
                {
                    let first_8 = {
                        let first_9 = call(
                            world,
                            "persistence.sqlite.authority._binding_history:_history_row",
                            Args::new([row.clone(), owner.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            routeless_peer.clone()
                        }
                    };
                    if world.is_true(&first_8).await? {
                        {
                            let first_7 = Val::Bool(
                                contains(world, &Val::tuple([Val::None, text("")]), &row_owner)
                                    .await?,
                            );
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                {
                                    let first_6 = call(world, "persistence.sqlite.authority._binding_history:owners_agree", Args::new([row_owner.clone(), item(world, &anchor, &text("user_id")).await?, owner.clone()])).await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        call(world, "persistence.sqlite.authority._binding_history:login_owned_by", Args::new([call(world, "builtins:dict", Args::new([row.clone()])).await?, item(world, &anchor, &text("user_id")).await?, owner.clone()])).await?
                                    }
                                }
                            }
                        }
                    } else {
                        first_8
                    }
                }
            }
        })
    })
}

/// `persistence.sqlite.authority._binding_history:require_history_claim`
fn require_history_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let actor = locals.take("actor");
        let sid = locals.take("sid");
        let native_transport = locals.take("native_transport");
        let owner = locals.take("owner");
        let own_profile_name = world
            .look_up("persistence.sqlite.conversation._store.sessions:_own_profile_name")
            .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([sid.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none()
            || world
                .is_true(&item(world, &row, &text("session_key")).await?)
                .await?
            || world
                .is_true(&item(world, &row, &text("chat_id")).await?)
                .await?
            || world
                .is_true(&item(world, &row, &text("origin_json")).await?)
                .await?
        {
            return Ok(Val::None);
        }
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._binding_history:BINDING_PREFIX").await?, &sid).await?])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Val::None);
}
        let own_profile = Val::Bool(
            contains(
                world,
                &Val::tuple([Val::None, text(""), {
                    let first_1 = world
                        .call(&own_profile_name, "__call__", Args::new([holder.clone()]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("default")
                    }
                }]),
                &item(world, &row, &text("profile_name")).await?,
            )
            .await?,
        );
        if world.is_true(&own_profile).await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_history:_owner_user",
                        Args::new([row.clone(), owner.clone()]),
                    )
                    .await?,
                )
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_history:login_owned_by",
                        Args::new([
                            call(world, "builtins:dict", Args::new([row.clone()])).await?,
                            world.get(&actor, "subject").await?,
                            owner.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if !world.is_true(&native_transport).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._binding_history:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._binding_history:authorize_history_read`
fn authorize_history_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let actor = locals.take("actor");
        let session_id = locals.take("session_id");
        let native_transport = locals.take("native_transport");
        let owner = locals.take("owner");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            if !native_transport.is_none() {
                call(
                    world,
                    "persistence.sqlite.authority._binding_history:require_history_claim",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        actor.clone(),
                        session_id.clone(),
                        native_transport.clone(),
                        owner.clone(),
                    ]),
                )
                .await?;
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority._binding_history:authorize_history",
                    Args::new([conn.clone(), actor.clone(), session_id.clone()])
                        .with("owner", owner.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._binding_history:_history_row",
        history_row
    ),
    code!(
        "persistence.sqlite.authority._binding_history:_owner_user",
        owner_user
    ),
    code!(
        "persistence.sqlite.authority._binding_history:import_history_control",
        import_history_control
    ),
    code!(
        "persistence.sqlite.authority._binding_history:authorize_history",
        authorize_history
    ),
    code!(
        "persistence.sqlite.authority._binding_history:history_binding",
        history_binding
    ),
    code!(
        "persistence.sqlite.authority._binding_history:history_bindings",
        history_bindings
    ),
    code!(
        "persistence.sqlite.authority._binding_history:same_history_owner",
        same_history_owner
    ),
    code!(
        "persistence.sqlite.authority._binding_history:require_history_claim",
        require_history_claim
    ),
    code!(
        "persistence.sqlite.authority._binding_history:authorize_history_read",
        authorize_history_read
    ),
];
