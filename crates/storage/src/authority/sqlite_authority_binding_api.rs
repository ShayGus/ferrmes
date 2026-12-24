//! `persistence.sqlite.authority._binding_api` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._binding_api:declared_session`
fn declared_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let key = locals.take("key");
        let declared_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:API_DECLARED_PREFIX")
            .await?;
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
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([op(world, Op::Add, &declared_prefix, &key).await?]),
                            ]),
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
        if world.is_true(&row).await? {
            return item(world, &row, &Val::Int(0)).await;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._binding_api:bind_api`
fn bind_api(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let route = locals.shared("route");
        let storage_source = locals.shared("storage_source");
        let title = locals.shared("title");
        let declared_key = locals.shared("declared_key");
        let caller_key = locals.shared("caller_key");
        let source = locals.shared("source");
        let entry = locals.shared("entry");
        let receipt = locals.shared("receipt");
        let now = locals.shared("now");
        let gate = locals.shared("gate");
        let walked_from = locals.shared("walked_from");
        let binding_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.local:API_BINDING_PREFIX")
                .await?,
        );
        let declared_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.local:API_DECLARED_PREFIX")
                .await?,
        );
        receipt.set(call(world, "builtins:dict", Args::new([receipt.get()])).await?);
        let write = world.closure(
            "persistence.sqlite.authority._binding_api:bind_api.<locals>.write",
            &[],
            bind_api_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("_BINDING_PREFIX", &binding_prefix),
                ("_DECLARED_PREFIX", &declared_prefix),
                ("caller_key", &caller_key),
                ("declared_key", &declared_key),
                ("entry", &entry),
                ("epoch", &epoch),
                ("gate", &gate),
                ("now", &now),
                ("receipt", &receipt),
                ("route", &route),
                ("session_id", &session_id),
                ("source", &source),
                ("storage_source", &storage_source),
                ("title", &title),
                ("walked_from", &walked_from),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._binding_api:bind_api.<locals>.write`
fn bind_api_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let binding_prefix = locals.shared("_BINDING_PREFIX");
        let declared_prefix = locals.shared("_DECLARED_PREFIX");
        let caller_key = locals.shared("caller_key");
        let declared_key = locals.shared("declared_key");
        let entry = locals.shared("entry");
        let epoch = locals.shared("epoch");
        let gate = locals.shared("gate");
        let now = locals.shared("now");
        let receipt = locals.shared("receipt");
        let route = locals.shared("route");
        let session_id = locals.shared("session_id");
        let source = locals.shared("source");
        let storage_source = locals.shared("storage_source");
        let title = locals.shared("title");
        let walked_from = locals.shared("walked_from");
        call(
            world,
            "persistence.sqlite.authority._binding_api:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._binding_api:raise_gate",
            Args::new([gate.get()]),
        )
        .await?;
        let retired_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX")
            .await?;
        let keep_passed_fences = world
            .look_up("persistence.sqlite.authority._runtime_retirement:keep_passed_fences")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM state_meta WHERE key=?"),
                                    Val::tuple([op(
                                        world,
                                        Op::Add,
                                        &retired_prefix,
                                        &session_id.get(),
                                    )
                                    .await?]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&walked_from.get()).await? && !(world.is_true(&world.call(&keep_passed_fences, "__call__", Args::new([conn.clone(), call(world, "persistence.sqlite.authority._binding_api:partial", Args::new([world.look_up("persistence.sqlite.authority._binding_api:api_generation_id").await?, walked_from.get()])).await?, session_id.get()])).await?).await?) {
return Err(raised(world, &call(world, "persistence.sqlite.authority._binding_api:AuthorityRefusal", Args::new([text("chain_moved")])).await?).await);
}
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(
                                world,
                                Op::Add,
                                &binding_prefix.get(),
                                &session_id.get(),
                            )
                            .await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !saved.is_none() {
            let binding = call(
                world,
                "json:loads",
                Args::new([item(world, &saved, &Val::Int(0)).await?]),
            )
            .await?;
            if !equal(
                world,
                &world
                    .call(
                        &binding,
                        "get",
                        Args::new([text("storage_source"), text("api_server")]),
                    )
                    .await?,
                &storage_source.get(),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&declared_key.get()).await?
                && (!equal(
                    world,
                    &world
                        .call(&binding, "get", Args::new([text("declared_key")]))
                        .await?,
                    &declared_key.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        if world.is_true(&declared_key.get()).await? {
            let existing_declared = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([op(
                                    world,
                                    Op::Add,
                                    &declared_prefix.get(),
                                    &declared_key.get(),
                                )
                                .await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if world.is_true(&existing_declared).await?
                && (!equal(
                    world,
                    &item(world, &existing_declared, &Val::Int(0)).await?,
                    &session_id.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO NOTHING"), Val::tuple([op(world, Op::Add, &declared_prefix.get(), &declared_key.get()).await?, session_id.get()])])).await?;
        }
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT source,session_key,title FROM sessions WHERE id=?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !row.is_none()
            && (!equal(
                world,
                &item(world, &row, &text("source")).await?,
                &storage_source.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        if equal(world, &storage_source.get(), &text("bot_room")).await? {
            if !row.is_none()
                && (!equal(
                    world,
                    &item(world, &row, &text("title")).await?,
                    &title.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM sessions WHERE title=? AND id!=?"),
                                        Val::tuple([title.get(), session_id.get()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let legacy_key = {
            let first_1 = declared_key.get();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                caller_key.get()
            }
        };
        if !row.is_none()
            && (!contains(
                world,
                &Val::tuple([Val::None, text(""), route.get()]),
                &item(world, &row, &text("session_key")).await?,
            )
            .await?)
        {
            if !world.is_true(&legacy_key).await?
                || (!equal(
                    world,
                    &item(world, &row, &text("session_key")).await?,
                    &legacy_key,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            let owner = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([op(
                                    world,
                                    Op::Add,
                                    &declared_prefix.get(),
                                    &legacy_key,
                                )
                                .await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if !owner.is_none()
                && (!equal(
                    world,
                    &item(world, &owner, &Val::Int(0)).await?,
                    &session_id.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO NOTHING"), Val::tuple([op(world, Op::Add, &declared_prefix.get(), &legacy_key).await?, session_id.get()])])).await?;
            let new_2 = legacy_key.clone();
            put_item(world, &receipt.get(), &text("declared_key"), new_2).await?;
        }
        let existing = world.call(&world.call(&conn, "execute", Args::new([text("SELECT entry_json FROM gateway_routing WHERE scope='' AND session_key=?"), Val::tuple([route.get()])])).await?, "fetchone", Args::default()).await?;
        let held = if !existing.is_none() {
            item(
                world,
                &call(
                    world,
                    "json:loads",
                    Args::new([item(world, &existing, &Val::Int(0)).await?]),
                )
                .await?,
                &text("session_id"),
            )
            .await?
        } else {
            session_id.get()
        };
        if (!equal(world, &held, &session_id.get()).await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._binding_api:_heal_replacement",
                        Args::new([conn.clone(), session_id.get(), held.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._binding_api:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO sessions(id,source,title,hidden,started_at) VALUES(?,?,?,?,?)\n                        ON CONFLICT(id) DO NOTHING"), Val::tuple([session_id.get(), storage_source.get(), title.get(), call(world, "builtins:int", Args::new([Val::Bool(equal(world, &storage_source.get(), &text("bot_room")).await?)])).await?, now.get()])])).await?;
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET session_key=?,chat_id=?,user_id=?,chat_type=?,origin_json=? WHERE id=?"), Val::tuple([route.get(), session_id.get(), item(world, &source.get(), &text("user_id")).await?, text("dm"), call(world, "persistence.sqlite.authority._binding_api:_json", Args::new([source.get()])).await?, session_id.get()])])).await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO gateway_routing(scope,session_key,entry_json,updated_at) VALUES('',?,?,?) ON CONFLICT(scope,session_key) DO UPDATE SET entry_json=excluded.entry_json"), Val::tuple([route.get(), call(world, "persistence.sqlite.authority._binding_api:_json", Args::new([entry.get()])).await?, now.get()])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([
                        op(world, Op::Add, &binding_prefix.get(), &session_id.get()).await?,
                        call(
                            world,
                            "persistence.sqlite.authority._binding_api:_json",
                            Args::new([receipt.get()]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._binding_api:_heal_replacement`
fn heal_replacement(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let caller = locals.take("caller");
        let holder = locals.take("holder");
        let binding_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:API_BINDING_PREFIX")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM state_meta WHERE key=?"),
                                    Val::tuple([
                                        op(world, Op::Add, &binding_prefix, &holder).await?
                                    ]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite.authority._binding_api:logger")
                    .await?,
                "warning",
                Args::new([
                    text("API route of %s taken back from heal replacement %s"),
                    caller.clone(),
                    holder.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.authority._binding_api:api_binding_receipt`
fn api_binding_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let binding_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:API_BINDING_PREFIX")
            .await?;
        let mut saved = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            saved = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([
                                    op(world, Op::Add, &binding_prefix, &session_id).await?
                                ]),
                            ]),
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
        Ok(if world.is_true(&saved).await? {
            call(
                world,
                "json:loads",
                Args::new([item(world, &saved, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._binding_api:declared_session",
        declared_session
    ),
    code!(
        "persistence.sqlite.authority._binding_api:bind_api",
        bind_api
    ),
    code!(
        "persistence.sqlite.authority._binding_api:bind_api.<locals>.write",
        bind_api_write
    ),
    code!(
        "persistence.sqlite.authority._binding_api:_heal_replacement",
        heal_replacement
    ),
    code!(
        "persistence.sqlite.authority._binding_api:api_binding_receipt",
        api_binding_receipt
    ),
];
