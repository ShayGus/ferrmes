//! `persistence.sqlite.gateway.routing` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway.routing:_topic_binding_from_row`
fn topic_binding_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let known = world
            .get(
                &world
                    .look_up("persistence.sqlite.gateway.routing:TopicBinding")
                    .await?,
                "__dataclass_fields__",
            )
            .await?;
        call(
            world,
            "persistence.sqlite.gateway.routing:TopicBinding",
            Args::default()
                .all_named(
                    &{
                        let new_1 = NewDict::default();
                        let mut each_2 = Each::of(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:dict", Args::new([row.clone()])).await?,
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_4, part_5] = unpack(world, &thing_3).await?;
                            let key = part_4;
                            let value = part_5;
                            if !(contains(world, &known, &key).await?) {
                                continue;
                            }
                            new_1.put(key.clone(), value.clone());
                        }
                        new_1.done()
                    },
                    world,
                )
                .await?,
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.__init__`
fn sqlite_routing_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._own_profile_name`
fn sqlite_routing_repository_own_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.gateway.routing:_own_profile_name",
            Args::new([world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read`
fn sqlite_routing_repository_topic_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = locals.take("read");
        let empty = locals.take("empty");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&read, "__call__", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if !contains(
                        world,
                        &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        &text("no such column: profile_name"),
                    )
                    .await?
                    {
                        return Ok(Flow::Return(empty.clone()));
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            call(
                world,
                "persistence.sqlite.gateway.routing:apply_telegram_topic_migration",
                Args::new([world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world
                        .look_up("persistence.sqlite.gateway.routing:StateDbReplacedError")
                        .await?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
world.call(&world.look_up("persistence.sqlite.gateway.routing:logger").await?, "warning", Args::new([text("telegram topic tables are pre-v3 and the heal failed; reading as empty")]).with("exc_info", error_4.clone())).await?;
return Ok(Flow::Return(empty.clone()));
}).await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&read, "__call__", Args::default()).await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_one`
fn sqlite_routing_repository_topic_read_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        world.call(&this.get(), "_topic_read", Args::new([world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_one.<locals>.<lambda>", &[], sqlite_routing_repository_topic_read_one_lambda, vec![], &[("params", &params), ("self", &this), ("sql", &sql)]), Val::None])).await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_one.<locals>.<lambda>`
fn sqlite_routing_repository_topic_read_one_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.shared("params");
        let this = locals.shared("self");
        let sql = locals.shared("sql");
        Ok(world
            .call(
                &world
                    .call(
                        &world.get(&this.get(), "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
                "_read_one",
                Args::new([sql.get(), params.get()]),
            )
            .await?)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_all`
fn sqlite_routing_repository_topic_read_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        world.call(&this.get(), "_topic_read", Args::new([world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_all.<locals>.<lambda>", &[], sqlite_routing_repository_topic_read_all_lambda, vec![], &[("params", &params), ("self", &this), ("sql", &sql)]), list(vec![])])).await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_all.<locals>.<lambda>`
fn sqlite_routing_repository_topic_read_all_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.shared("params");
        let this = locals.shared("self");
        let sql = locals.shared("sql");
        Ok(world
            .call(
                &world
                    .call(
                        &world.get(&this.get(), "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
                "_read_all",
                Args::new([sql.get(), params.get()]),
            )
            .await?)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._routing_entries_for_sessions`
fn sqlite_routing_repository_routing_entries_for_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let found = list(vec![]);
        if !world.is_true(&session_ids).await? {
            return Ok(found.clone());
        }
        let mut entry = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_all",
                    Args::new([text(
                        "SELECT scope, session_key, entry_json FROM gateway_routing",
                    )]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let mut done_3 = block(async {
                entry = call(
                    world,
                    "json:loads",
                    Args::new([{
                        let first_4 = item(world, &row, &text("entry_json")).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("{}")
                        }
                    }]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:RecursionError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
                && (contains(
                    world,
                    &session_ids,
                    &world
                        .call(&entry, "get", Args::new([text("session_id")]))
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([
                            item(world, &row, &text("scope")).await?,
                            item(world, &row, &text("session_key")).await?,
                            item(world, &entry, &text("session_id")).await?,
                        ])]),
                    )
                    .await?;
            }
        }
        Ok(found.clone())
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._delete_routing_entries_for_sessions`
fn sqlite_routing_repository_delete_routing_entries_for_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_routing_entries_for_sessions",
                        Args::new([session_ids.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_write_rowcount", Args::new([text("DELETE FROM gateway_routing WHERE (CASE WHEN json_valid(entry_json) THEN CASE WHEN json_type(entry_json) = 'object' THEN json_extract(entry_json, '$.session_id') END END) IN (SELECT value FROM json_each(?))"), Val::tuple([call(world, "json:dumps", Args::new([call(world, "builtins:sorted", Args::new([session_ids.clone()])).await?])).await?])])).await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.upsert_routing_entry`
fn sqlite_routing_repository_upsert_routing_entry(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let entry_json = locals.take("entry_json");
        let routing_scope = locals.take("routing_scope");
        if !world.is_true(&session_key).await? || !world.is_true(&entry_json).await? {
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
world.call(&holder, "_write_sql", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at)\n                   SELECT :scope, :key, :entry, :now WHERE NOT ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.gateway.routing:ROUTE_RETIRED_SQL").await?, ' ', "").await?;
shown_3.push_str("\n                   ON CONFLICT(scope, session_key) DO UPDATE SET\n                       entry_json = excluded.entry_json,\n                       updated_at = excluded.updated_at");
Val::from(shown_3) }, { let new_4 = NewDict::default();
new_4.put(text("scope"), routing_scope.clone());
new_4.put(text("key"), session_key.clone());
new_4.all(&call(world, "persistence.sqlite.gateway.routing:route_retired_params", Args::new([session_key.clone(), entry_json.clone(), call(world, "time:time", Args::default()).await?])).await?, world).await?;
new_4.done() }])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.replace_routing_entries`
fn sqlite_routing_repository_replace_routing_entries(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entries = locals.take("entries");
        let routing_scope = locals.shared("routing_scope");
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let routes = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&entries, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(world.is_true(&k).await? && world.is_true(&v).await?) {
                    continue;
                }
                all_1.push(Val::tuple([k.clone(), v.clone()]));
            }
            all_1
        });
        let batches = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.routing:route_save_batches",
                Args::new([
                    routes.clone(),
                    world
                        .look_up("persistence.sqlite.gateway.routing:_SAVE_BATCH")
                        .await?,
                ]),
            )
            .await?,
        );
        let keys = Shared::of(
            call(
                world,
                "json:dumps",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &routes).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let k = part_9;
                        let _unused = part_10;
                        all_6.push(k.clone());
                    }
                    all_6
                })]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository.replace_routing_entries.<locals>._do", &[], sqlite_routing_repository_replace_routing_entries_do, vec![Param { name: "conn", kind: "", default: None }], &[("batches", &batches), ("keys", &keys), ("now", &now), ("routing_scope", &routing_scope)]);
        let scope_11 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_11).await?;
        let done_12 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_11, done_12).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.replace_routing_entries.<locals>._do`
fn sqlite_routing_repository_replace_routing_entries_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let batches = locals.shared("batches");
        let keys = locals.shared("keys");
        let now = locals.shared("now");
        let routing_scope = locals.shared("routing_scope");
        let mut retired = list(vec![]);
        let mut wanted = Val::None;
        let mut each_1 = Each::of(world, &batches.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            wanted = thing_2;
            retired = change(world, Op::Add, &retired, &call(world, "json:loads", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.routing:ROUTE_RETIRED_MANY_SQL").await?, call(world, "persistence.sqlite.gateway.routing:route_retired_many_params", Args::new([wanted.clone(), now.get()])).await?])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?).await?;
        }
        let skip = call(world, "json:dumps", Args::new([retired.clone()])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite.gateway.routing:ROUTE_SAVE_DELETE_SQL")
                        .await?,
                    {
                        let new_3 = NewDict::default();
                        new_3.put(text("scope"), routing_scope.get());
                        new_3.put(text("keys"), keys.get());
                        new_3.put(text("retired"), skip.clone());
                        new_3.done()
                    },
                ]),
            )
            .await?;
        let mut each_4 = Each::of(world, &batches.get()).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            wanted = thing_5;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        world
                            .look_up("persistence.sqlite.gateway.routing:ROUTE_SAVE_UPSERT_SQL")
                            .await?,
                        {
                            let new_6 = NewDict::default();
                            new_6.put(text("scope"), routing_scope.get());
                            new_6.put(text("now"), now.get());
                            new_6.put(text("wanted"), wanted.clone());
                            new_6.put(text("retired"), skip.clone());
                            new_6.done()
                        },
                    ]),
                )
                .await?;
        }
        call(world, "builtins:set", Args::new([retired.clone()])).await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.fence_retired_routes`
fn sqlite_routing_repository_fence_retired_routes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let namespace = locals.shared("namespace");
        let expiring = locals.shared("expiring");
        let ids = Shared::of(
            call(
                world,
                "builtins:sorted",
                Args::new([set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &session_ids).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let sid = thing_3;
                        if !world.is_true(&sid).await? {
                            continue;
                        }
                        all_1.push(call(world, "builtins:str", Args::new([sid.clone()])).await?);
                    }
                    all_1
                })
                .await?]),
            )
            .await?,
        );
        if !world.is_true(&ids.get()).await? {
            return Ok(Val::None);
        }
        let do_ = world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository.fence_retired_routes.<locals>._do", &[], sqlite_routing_repository_fence_retired_routes_do, vec![Param { name: "conn", kind: "", default: None }], &[("expiring", &expiring), ("ids", &ids), ("namespace", &namespace)]);
        let scope_4 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            world
                .call(&holder, "_execute_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.fence_retired_routes.<locals>._do`
fn sqlite_routing_repository_fence_retired_routes_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expiring = locals.shared("expiring");
        let ids = locals.shared("ids");
        let namespace = locals.shared("namespace");
        call(
            world,
            "persistence.sqlite.gateway.routing:fence_shared_routes",
            Args::new([conn.clone(), namespace.get(), ids.get()]).with("expiring", expiring.get()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.record_session_peer`
fn sqlite_routing_repository_record_session_peer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let source = locals.shared("source");
        let user_id = locals.shared("user_id");
        let session_key = locals.shared("session_key");
        let chat_id = locals.shared("chat_id");
        let chat_type = locals.shared("chat_type");
        let thread_id = locals.shared("thread_id");
        let display_name = locals.shared("display_name");
        let origin_json = locals.shared("origin_json");
        let include_compression_ancestors = locals.take("include_compression_ancestors");
        let messaging_lane = locals.shared("messaging_lane");
        let transport_profile = locals.shared("transport_profile");
        if !world.is_true(&session_id.get()).await? || !world.is_true(&session_key.get()).await? {
            return Ok(Val::None);
        }
        let identity = Val::tuple([
            session_key.get(),
            source.get(),
            user_id.get(),
            chat_id.get(),
            chat_type.get(),
            thread_id.get(),
            display_name.get(),
            origin_json.get(),
            transport_profile.get(),
        ]);
        let ancestors = Shared::of(include_compression_ancestors.clone());
        let query_params = Shared::of(if world.is_true(&ancestors.get()).await? {
            list({
                let mut all_1 = Vec::new();
                all_1.push(session_id.get());
                all_1.extend(world.items(&identity).await?);
                all_1
            })
        } else {
            list({
                let mut all_2 = Vec::new();
                all_2.extend(world.items(&identity).await?);
                all_2.push(session_id.get());
                all_2
            })
        });
        let owner = Shared::of(Val::None);
        let do_ = world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository.record_session_peer.<locals>._do", &[], sqlite_routing_repository_record_session_peer_do, vec![Param { name: "conn", kind: "", default: None }], &[("ancestors", &ancestors), ("chat_id", &chat_id), ("chat_type", &chat_type), ("display_name", &display_name), ("messaging_lane", &messaging_lane), ("origin_json", &origin_json), ("owner", &owner), ("query_params", &query_params), ("session_id", &session_id), ("session_key", &session_key), ("source", &source), ("thread_id", &thread_id), ("transport_profile", &transport_profile), ("user_id", &user_id)]);
        let scope_3 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            owner.set(
                call(
                    world,
                    "persistence.sqlite.gateway.routing:_own_profile_name",
                    Args::new([holder.clone()]),
                )
                .await?,
            );
            world
                .call(&holder, "_execute_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.record_session_peer.<locals>._do`
fn sqlite_routing_repository_record_session_peer_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let ancestors = locals.shared("ancestors");
        let chat_id = locals.shared("chat_id");
        let chat_type = locals.shared("chat_type");
        let display_name = locals.shared("display_name");
        let messaging_lane = locals.shared("messaging_lane");
        let origin_json = locals.shared("origin_json");
        let owner = locals.shared("owner");
        let query_params = locals.shared("query_params");
        let session_id = locals.shared("session_id");
        let session_key = locals.shared("session_key");
        let source = locals.shared("source");
        let thread_id = locals.shared("thread_id");
        let transport_profile = locals.shared("transport_profile");
        let user_id = locals.shared("user_id");
        world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1 += &shown(world, &if world.is_true(&ancestors.get()).await? { world.look_up("persistence.sqlite.gateway.routing:_COMPRESSION_LINEAGE_CTE").await? } else { text("") }, ' ', "").await?;
shown_1.push_str("\n                   UPDATE sessions\n                   SET session_key = ?, source = ?, user_id = ?, chat_id = ?,\n                       chat_type = ?, thread_id = ?,\n                       display_name = COALESCE(?, display_name),\n                       origin_json = COALESCE(?, origin_json),\n                       transport_profile = COALESCE(?, transport_profile)\n                   ");
shown_1 += &shown(world, &if world.is_true(&ancestors.get()).await? { text("WHERE id IN (SELECT id FROM compression_lineage)") } else { text("WHERE id = ?") }, ' ', "").await?;
Val::from(shown_1) }, query_params.get()])).await?;
        if world.is_true(&ancestors.get()).await? {
            if world.is_true(&messaging_lane.get()).await? {
                let moved = set(world, { let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_5 = String::new();
shown_5 += &shown(world, &world.look_up("persistence.sqlite.gateway.routing:_COMPRESSION_LINEAGE_CTE").await?, ' ', "").await?;
shown_5.push_str(" SELECT id FROM compression_lineage");
Val::from(shown_5) }, Val::tuple([session_id.get()])])).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let row = thing_4;
all_2.push(item(world, &row, &Val::Int(0)).await?);
}
all_2 }).await?;
                call(
                    world,
                    "persistence.sqlite.gateway.routing:hand_off_conversations",
                    Args::new([
                        conn.clone(),
                        call(
                            world,
                            "persistence.sqlite.gateway.routing:moved_receipts",
                            Args::new([conn.clone(), moved.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        if world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM sessions WHERE id = ? LIMIT 1"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            world.call(&conn, "execute", Args::new([text("INSERT INTO sessions (\n                               id, source, created_source, user_id, session_key, chat_id,\n                               chat_type, thread_id, display_name, origin_json,\n                               profile_name, transport_profile, started_at\n                           )\n                           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)\n                           ON CONFLICT(id) DO UPDATE SET\n                               session_key = COALESCE(sessions.session_key, excluded.session_key),\n                               chat_id = COALESCE(sessions.chat_id, excluded.chat_id),\n                               chat_type = COALESCE(sessions.chat_type, excluded.chat_type),\n                               thread_id = COALESCE(sessions.thread_id, excluded.thread_id),\n                               display_name = COALESCE(sessions.display_name, excluded.display_name),\n                               origin_json = COALESCE(sessions.origin_json, excluded.origin_json),\n                               transport_profile = COALESCE(sessions.transport_profile, excluded.transport_profile),\n                               created_source = COALESCE(sessions.created_source, excluded.created_source)"), Val::tuple([session_id.get(), source.get(), source.get(), user_id.get(), session_key.get(), chat_id.get(), chat_type.get(), thread_id.get(), display_name.get(), origin_json.get(), owner.get(), transport_profile.get(), call(world, "time:time", Args::default()).await?])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.adopt_orphan`
fn sqlite_routing_repository_adopt_orphan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let orphan_id = locals.shared("orphan_id");
        let donor_id = locals.shared("donor_id");
        if !world.is_true(&orphan_id.get()).await?
            || !world.is_true(&donor_id.get()).await?
            || (equal(world, &orphan_id.get(), &donor_id.get()).await?)
        {
            return Ok(Val::Bool(false));
        }
        let owner = Shared::of(
            world
                .call(&this, "_own_profile_name", Args::default())
                .await?,
        );
        let do_ = world.closure(
            "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.adopt_orphan.<locals>._do",
            &[],
            sqlite_routing_repository_adopt_orphan_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("donor_id", &donor_id),
                ("orphan_id", &orphan_id),
                ("owner", &owner),
            ],
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.adopt_orphan.<locals>._do`
fn sqlite_routing_repository_adopt_orphan_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let donor_id = locals.shared("donor_id");
        let orphan_id = locals.shared("orphan_id");
        let owner = locals.shared("owner");
        let donor = world.call(&world.call(&conn, "execute", Args::new([text("SELECT session_key, chat_id, chat_type, thread_id, user_id, origin_json, display_name, source, profile_name FROM sessions WHERE id = ?"), Val::tuple([donor_id.get()])])).await?, "fetchone", Args::default()).await?;
        let orphan = world.call(&world.call(&conn, "execute", Args::new([text("SELECT session_key, source, profile_name FROM sessions WHERE id = ?"), Val::tuple([orphan_id.get()])])).await?, "fetchone", Args::default()).await?;
        if donor.is_none()
            || orphan.is_none()
            || !(world
                .is_true(&item(world, &donor, &text("session_key")).await?)
                .await?)
            || world
                .is_true(&item(world, &orphan, &text("session_key")).await?)
                .await?
            || (!equal(
                world,
                &{
                    let first_1 = item(world, &donor, &text("source")).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                &{
                    let first_2 = item(world, &orphan, &text("source")).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                },
            )
            .await?)
            || (!owner.get().is_none()
                && (!equal(
                    world,
                    &{
                        let first_3 = item(world, &donor, &text("profile_name")).await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            owner.get()
                        }
                    },
                    &{
                        let first_4 = item(world, &orphan, &text("profile_name")).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            owner.get()
                        }
                    },
                )
                .await?))
        {
            return Ok(Val::Bool(false));
        }
        world.call(&conn, "execute", Args::new([text("UPDATE sessions\n                      SET session_key = ?,\n                          chat_id = COALESCE(chat_id, ?),\n                          chat_type = COALESCE(chat_type, ?),\n                          thread_id = COALESCE(thread_id, ?),\n                          user_id = COALESCE(user_id, ?),\n                          origin_json = COALESCE(origin_json, ?),\n                          display_name = COALESCE(display_name, ?),\n                          parent_session_id = COALESCE(parent_session_id, ?)\n                    WHERE id = ? AND session_key IS NULL"), Val::tuple([item(world, &donor, &text("session_key")).await?, item(world, &donor, &text("chat_id")).await?, item(world, &donor, &text("chat_type")).await?, item(world, &donor, &text("thread_id")).await?, item(world, &donor, &text("user_id")).await?, item(world, &donor, &text("origin_json")).await?, item(world, &donor, &text("display_name")).await?, donor_id.get(), orphan_id.get()])])).await?;
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET ended_at = COALESCE(ended_at, ?), end_reason = 'superseded_by_repair' WHERE id = ?"), Val::tuple([call(world, "time:time", Args::default()).await?, donor_id.get()])])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.prune_never_active`
fn sqlite_routing_repository_prune_never_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let older_than_days = locals.take("older_than_days");
        let artifacts = locals.take("artifacts");
        let media_root = locals.take("media_root");
        let candidates = world
            .call(
                &this,
                "never_active_keyed_sessions",
                Args::default().with("older_than_days", older_than_days.clone()),
            )
            .await?;
        let mut ids = Val::None;
        let mut routed_before = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_ctx",
                    Args::default(),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                ids = set(world, {
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &candidates).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let row = thing_8;
                        if !(equal(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.gateway.routing:owned_lineage_ids",
                                Args::new([
                                    conn.clone(),
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([world.get(&row, "session_id").await?]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                            &list(vec![
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&row, "session_id").await?]),
                                )
                                .await?,
                            ]),
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_6.push(
                            call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&row, "session_id").await?]),
                            )
                            .await?,
                        );
                    }
                    all_6
                })
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            if !world.is_true(&ids).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.gateway.routing:NeverActivePrune",
                        Args::new([
                            Val::Int(0),
                            Val::Int(0),
                            Val::Int(0),
                            Val::tuple([]),
                            Val::tuple([]),
                        ]),
                    )
                    .await?,
                ));
            }
            routed_before = world
                .call(
                    &this,
                    "_routing_entries_for_sessions",
                    Args::new([ids.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let outcome = world
            .call(
                &world.get(&this, "_store.sessions").await?,
                "delete_many",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(
                        world,
                        &call(world, "builtins:sorted", Args::new([ids.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let sid = thing_11;
                        all_9.push(
                            call(
                                world,
                                "persistence.sqlite.gateway.routing:SessionId",
                                Args::new([sid.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_9
                })])
                .with("skip_guarded", Val::Bool(true))
                .with("media_root", media_root.clone()),
            )
            .await?;
        if !artifacts.is_none() {
            world
                .call(
                    &artifacts,
                    "remove_for",
                    Args::new([world.get(&outcome, "removed_ids").await?]),
                )
                .await?;
        }
        let kept = set(world, {
            let mut all_12 = Vec::new();
            let mut each_13 =
                Each::of(world, &world.get(&outcome, "skipped_guarded").await?).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let sid = thing_14;
                all_12.push(call(world, "builtins:str", Args::new([sid.clone()])).await?);
            }
            all_12
        })
        .await?;
        let routing_deleted = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(world, &routed_before).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let [part_18, part_19, part_20] = unpack(world, &thing_17).await?;
                    let _unused = part_18;
                    let _unused = part_19;
                    let sid = part_20;
                    if !(!contains(world, &kept, &sid).await?) {
                        continue;
                    }
                    all_15.push(Val::Int(1));
                }
                all_15
            })]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.routing:NeverActivePrune",
            Args::new([
                world.get(&outcome, "deleted").await?,
                routing_deleted.clone(),
                call(world, "builtins:len", Args::new([kept.clone()])).await?,
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_21 = Vec::new();
                        let mut each_22 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([op(world, Op::Sub, &ids, &kept).await?]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_23) = each_22.next(world).await? {
                            let sid = thing_23;
                            all_21.push(
                                call(
                                    world,
                                    "persistence.sqlite.gateway.routing:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_21
                    })]),
                )
                .await?,
                call(
                    world,
                    "builtins:tuple",
                    Args::new([call(
                        world,
                        "builtins:sorted",
                        Args::new([world.get(&outcome, "removed_ids").await?]),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.sweep_routing_entries_for_sessions`
fn sqlite_routing_repository_sweep_routing_entries_for_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &this,
                        "_delete_routing_entries_for_sessions",
                        Args::new([set(world, {
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(world, &session_ids).await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let sid = thing_5;
                                all_3.push(
                                    call(world, "builtins:str", Args::new([sid.clone()])).await?,
                                );
                            }
                            all_3
                        })
                        .await?]),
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

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.prepare_topic_storage`
fn sqlite_routing_repository_prepare_topic_storage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.gateway.routing:apply_telegram_topic_migration",
                Args::new([world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.enable_topic_mode`
fn sqlite_routing_repository_enable_topic_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let user_id = locals.take("user_id");
        let mut profile_name = locals.take("profile_name");
        let has_topics_enabled = locals.take("has_topics_enabled");
        let allows_users_to_create_topics = locals.take("allows_users_to_create_topics");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
call(world, "persistence.sqlite.gateway.routing:apply_telegram_topic_migration", Args::new([holder.clone()])).await?;
let now = call(world, "time:time", Args::default()).await?;
profile_name = call(world, "persistence.sqlite.gateway.routing:normalize_topic_profile_name", Args::new([profile_name.clone()])).await?;
let to_int = world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository.enable_topic_mode.<locals>._to_int", &[], sqlite_routing_repository_enable_topic_mode_to_int, vec![Param { name: "value", kind: "", default: None }], &[]);
world.call(&holder, "_write_sql", Args::new([text("\n                INSERT INTO telegram_dm_topic_mode (\n                    profile_name, chat_id, user_id, enabled, activated_at, updated_at,\n                    has_topics_enabled, allows_users_to_create_topics,\n                    capability_checked_at\n                ) VALUES (?, ?, ?, 1, ?, ?, ?, ?, ?)\n                ON CONFLICT(profile_name, chat_id) DO UPDATE SET\n                    user_id = excluded.user_id,\n                    enabled = 1,\n                    updated_at = excluded.updated_at,\n                    has_topics_enabled = excluded.has_topics_enabled,\n                    allows_users_to_create_topics = excluded.allows_users_to_create_topics,\n                    capability_checked_at = excluded.capability_checked_at\n                "), Val::tuple([profile_name.clone(), call(world, "builtins:str", Args::new([chat_id.clone()])).await?, call(world, "builtins:str", Args::new([user_id.clone()])).await?, now.clone(), now.clone(), world.call(&to_int, "__call__", Args::new([has_topics_enabled.clone()])).await?, world.call(&to_int, "__call__", Args::new([allows_users_to_create_topics.clone()])).await?, now.clone()])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.enable_topic_mode.<locals>._to_int`
fn sqlite_routing_repository_enable_topic_mode_to_int(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(if value.is_none() {
            Val::None
        } else {
            if world.is_true(&value).await? {
                Val::Int(1)
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.disable_topic_mode`
fn sqlite_routing_repository_disable_topic_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.shared("chat_id");
        let profile_name = locals.shared("profile_name");
        let clear_bindings = locals.shared("clear_bindings");
        profile_name.set(
            call(
                world,
                "persistence.sqlite.gateway.routing:normalize_topic_profile_name",
                Args::new([profile_name.get()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository.disable_topic_mode.<locals>._do", &[], sqlite_routing_repository_disable_topic_mode_do, vec![Param { name: "conn", kind: "", default: None }], &[("chat_id", &chat_id), ("clear_bindings", &clear_bindings), ("profile_name", &profile_name)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            world
                .call(&holder, "_execute_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.disable_topic_mode.<locals>._do`
fn sqlite_routing_repository_disable_topic_mode_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let chat_id = locals.shared("chat_id");
        let clear_bindings = locals.shared("clear_bindings");
        let profile_name = locals.shared("profile_name");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.look_up("sqlite3:OperationalError").await?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&conn, "execute", Args::new([text("UPDATE telegram_dm_topic_mode SET enabled = 0, updated_at = ? WHERE profile_name = ? AND chat_id = ?"), Val::tuple([call(world, "time:time", Args::default()).await?, profile_name.get(), call(world, "builtins:str", Args::new([chat_id.get()])).await?])])).await?;
if world.is_true(&clear_bindings.get()).await? {
world.call(&conn, "execute", Args::new([text("DELETE FROM telegram_dm_topic_bindings WHERE profile_name = ? AND chat_id = ?"), Val::tuple([profile_name.get(), call(world, "builtins:str", Args::new([chat_id.get()])).await?])])).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.delete_topic_binding`
fn sqlite_routing_repository_delete_topic_binding(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.shared("chat_id");
        let thread_id = locals.shared("thread_id");
        let profile_name = locals.shared("profile_name");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:str", Args::new([chat_id.get()])).await?,
                call(world, "builtins:str", Args::new([thread_id.get()])).await?,
            ]),
        )
        .await?;
        chat_id.set(part_1);
        thread_id.set(part_2);
        profile_name.set(
            call(
                world,
                "persistence.sqlite.gateway.routing:normalize_topic_profile_name",
                Args::new([profile_name.get()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository.delete_topic_binding.<locals>._do", &[], sqlite_routing_repository_delete_topic_binding_do, vec![Param { name: "conn", kind: "", default: None }], &[("chat_id", &chat_id), ("profile_name", &profile_name), ("thread_id", &thread_id)]);
        let scope_3 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.delete_topic_binding.<locals>._do`
fn sqlite_routing_repository_delete_topic_binding_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let chat_id = locals.shared("chat_id");
        let profile_name = locals.shared("profile_name");
        let thread_id = locals.shared("thread_id");
        let mut deleted = Val::None;
        let mut done_1 = block(async {
deleted = { let first_2 = world.get(&world.call(&conn, "execute", Args::new([text("\n                    DELETE FROM telegram_dm_topic_bindings\n                    WHERE profile_name = ? AND chat_id = ? AND thread_id = ?\n                    "), Val::tuple([profile_name.get(), chat_id.get(), thread_id.get()])])).await?, "rowcount").await?;
if world.is_true(&first_2).await? { first_2 } else { Val::Int(0) } };
Ok(Flow::Next)
}).await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&deleted).await? {
            return Ok(Val::Int(0));
        }
        let scope_4 = call(
            world,
            "contextlib:suppress",
            Args::new([world.look_up("sqlite3:OperationalError").await?]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
let remaining = world.call(&world.call(&conn, "execute", Args::new([text("\n                    SELECT 1 FROM telegram_dm_topic_bindings\n                    WHERE profile_name = ? AND chat_id = ? LIMIT 1\n                    "), Val::tuple([profile_name.get(), chat_id.get()])])).await?, "fetchone", Args::default()).await?;
if remaining.is_none() {
world.call(&conn, "execute", Args::new([text("UPDATE telegram_dm_topic_mode SET enabled = 0, updated_at = ? WHERE profile_name = ? AND chat_id = ?"), Val::tuple([call(world, "time:time", Args::default()).await?, profile_name.get(), chat_id.get()])])).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_4, done_5).await?;
        Ok(deleted.clone())
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.bind_topic`
fn sqlite_routing_repository_bind_topic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.shared("chat_id");
        let thread_id = locals.shared("thread_id");
        let user_id = locals.shared("user_id");
        let session_key = locals.shared("session_key");
        let session_id = locals.shared("session_id");
        let managed_mode = locals.shared("managed_mode");
        let profile_name = locals.shared("profile_name");
        let expected_session_id = locals.shared("expected_session_id");
        let move_session = locals.shared("move_session");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
call(world, "persistence.sqlite.gateway.routing:apply_telegram_topic_migration", Args::new([holder.clone()])).await?;
let now = Shared::of(call(world, "time:time", Args::default()).await?);
let [part_3, part_4, part_5] = unpack(world, &Val::tuple([call(world, "builtins:str", Args::new([chat_id.get()])).await?, call(world, "builtins:str", Args::new([thread_id.get()])).await?, call(world, "builtins:str", Args::new([user_id.get()])).await?])).await?;
chat_id.set(part_3);
thread_id.set(part_4);
user_id.set(part_5);
let [part_6, part_7] = unpack(world, &Val::tuple([call(world, "builtins:str", Args::new([session_key.get()])).await?, call(world, "builtins:str", Args::new([session_id.get()])).await?])).await?;
session_key.set(part_6);
session_id.set(part_7);
profile_name.set(call(world, "persistence.sqlite.gateway.routing:normalize_topic_profile_name", Args::new([profile_name.get()])).await?);
let do_ = world.closure("persistence.sqlite.gateway.routing:SQLiteRoutingRepository.bind_topic.<locals>._do", &[], sqlite_routing_repository_bind_topic_do, vec![Param { name: "conn", kind: "", default: None }], &[("chat_id", &chat_id), ("expected_session_id", &expected_session_id), ("managed_mode", &managed_mode), ("move_session", &move_session), ("now", &now), ("profile_name", &profile_name), ("session_id", &session_id), ("session_key", &session_key), ("thread_id", &thread_id), ("user_id", &user_id)]);
let mut done_8 = block(async {
return Ok(Flow::Return(world.call(&holder, "_execute_write", Args::new([do_.clone()])).await?));
}).await;
if let Err(error_9) = &done_8 {
let error_9 = error_9.clone();
if takes(world, &error_9, &world.look_up("sqlite3:IntegrityError").await?).await? {
let exc = Val::from(error_9.clone());
done_8 = block(async {
if !contains(world, &call(world, "builtins:str", Args::new([exc.clone()])).await?, &text("FOREIGN KEY")).await? {
return Err(error_9.clone());
}
return Err(raised_from(world, &call(world, "persistence.sqlite.gateway.routing:SessionRowMissing", Args::new([call(world, "persistence.sqlite.gateway.routing:SessionId", Args::new([session_id.get()])).await?])).await?, &exc).await);
}).await;
}
}
match done_8? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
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

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.bind_topic.<locals>._do`
fn sqlite_routing_repository_bind_topic_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let chat_id = locals.shared("chat_id");
        let expected_session_id = locals.shared("expected_session_id");
        let managed_mode = locals.shared("managed_mode");
        let move_session = locals.shared("move_session");
        let now = locals.shared("now");
        let profile_name = locals.shared("profile_name");
        let session_id = locals.shared("session_id");
        let session_key = locals.shared("session_key");
        let thread_id = locals.shared("thread_id");
        let user_id = locals.shared("user_id");
        if !expected_session_id.get().is_none() {
            let current = world.call(&world.call(&conn, "execute", Args::new([text("SELECT session_id FROM telegram_dm_topic_bindings WHERE profile_name = ? AND chat_id = ? AND thread_id = ?"), Val::tuple([profile_name.get(), chat_id.get(), thread_id.get()])])).await?, "fetchone", Args::default()).await?;
            if current.is_none()
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &current, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([expected_session_id.get()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
        }
        let existing_session = world.call(&world.call(&conn, "execute", Args::new([text("\n                    SELECT profile_name, chat_id, thread_id\n                    FROM telegram_dm_topic_bindings\n                    WHERE session_id = ?\n                    "), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if !existing_session.is_none() {
            let [part_1, part_2, part_3] = unpack(world, &existing_session).await?;
            let linked_profile = part_1;
            let linked_chat = part_2;
            let linked_thread = part_3;
            let linked = Val::tuple([
                call(world, "builtins:str", Args::new([linked_profile.clone()])).await?,
                call(world, "builtins:str", Args::new([linked_chat.clone()])).await?,
                call(world, "builtins:str", Args::new([linked_thread.clone()])).await?,
            ]);
            if !equal(
                world,
                &linked,
                &Val::tuple([profile_name.get(), chat_id.get(), thread_id.get()]),
            )
            .await?
            {
                if !world.is_true(&move_session.get()).await?
                    || (!equal(
                        world,
                        &item(world, &linked, &Val::Int(0)).await?,
                        &profile_name.get(),
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.gateway.routing:TopicAlreadyLinked",
                            Args::new([session_id.get()]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM telegram_dm_topic_bindings WHERE session_id = ?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?;
            }
        }
        world.call(&conn, "execute", Args::new([text("\n                    INSERT INTO telegram_dm_topic_bindings (\n                        profile_name, chat_id, thread_id, user_id, session_key, session_id,\n                        managed_mode, linked_at, updated_at\n                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)\n                    ON CONFLICT(profile_name, chat_id, thread_id) DO UPDATE SET\n                        user_id = excluded.user_id,\n                        session_key = excluded.session_key,\n                        session_id = excluded.session_id,\n                        managed_mode = excluded.managed_mode,\n                        updated_at = excluded.updated_at\n                    "), Val::tuple([profile_name.get(), chat_id.get(), thread_id.get(), user_id.get(), session_key.get(), session_id.get(), managed_mode.get(), now.get(), now.get()])])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.route_retired`
fn sqlite_routing_repository_route_retired(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let entry_json = locals.take("entry_json");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
return Ok(Flow::Return(call(world, "builtins:bool", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &text("SELECT "), &world.look_up("persistence.sqlite.gateway.routing:ROUTE_RETIRED_SQL").await?).await?, call(world, "persistence.sqlite.gateway.routing:route_retired_params", Args::new([session_key.clone(), entry_json.clone(), call(world, "time:time", Args::default()).await?])).await?])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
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

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.load_routing_entries`
fn sqlite_routing_repository_load_routing_entries(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let routing_scope = locals.take("routing_scope");
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            rows = world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([
                        text("SELECT session_key, entry_json FROM gateway_routing WHERE scope = ?"),
                        Val::tuple([routing_scope.clone()]),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let r = thing_5;
                new_3.put(
                    item(world, &r, &text("session_key")).await?,
                    item(world, &r, &text("entry_json")).await?,
                );
            }
            new_3.done()
        })
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.routing_entry_for_session`
fn sqlite_routing_repository_routing_entry_for_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            rows = world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([text("SELECT entry_json FROM gateway_routing")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let mut entry = Val::None;
        let mut each_3 = Each::of(world, &rows).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let row = thing_4;
            let mut done_5 = block(async {
                entry = call(
                    world,
                    "json:loads",
                    Args::new([{
                        let first_6 = item(world, &row, &text("entry_json")).await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            text("{}")
                        }
                    }]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_5 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:RecursionError")?,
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
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
                && (equal(
                    world,
                    &world
                        .call(&entry, "get", Args::new([text("session_id")]))
                        .await?,
                    &session_id,
                )
                .await?)
            {
                return Ok(entry.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository._recovered`
fn sqlite_routing_repository_recovered(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let data = call(
            world,
            "persistence.sqlite.gateway.routing:_session_row_dict",
            Args::new([row.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.routing:RecoveredPeerSession",
            Args::default()
                .with(
                    "session",
                    call(
                        world,
                        "persistence.sqlite.gateway.routing:session_record",
                        Args::new([data.clone()]),
                    )
                    .await?,
                )
                .with(
                    "has_messages",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &data, &text("_has_messages")).await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.latest_session_for_peer`
fn sqlite_routing_repository_latest_session_for_peer(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let user_id = locals.take("user_id");
        let session_key = locals.take("session_key");
        let chat_id = locals.take("chat_id");
        let chat_type = locals.take("chat_type");
        let thread_id = locals.take("thread_id");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    world
                                        .look_up(
                                            "persistence.sqlite.gateway.routing:_PEER_BY_KEY_SQL",
                                        )
                                        .await?,
                                    Val::tuple([session_key.clone(), source.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                if !row.is_none() {
                    return Ok(Flow::Return(
                        world
                            .call(&this, "_recovered", Args::new([row.clone()]))
                            .await?,
                    ));
                }
                if chat_id.is_none() || chat_type.is_none() {
                    return Ok(Flow::Return(Val::None));
                }
                let owner = call(
                    world,
                    "persistence.sqlite.gateway.routing:_own_profile_name",
                    Args::new([holder.clone()]),
                )
                .await?;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    world
                                        .look_up(
                                            "persistence.sqlite.gateway.routing:_PEER_BY_TUPLE_SQL",
                                        )
                                        .await?,
                                    Val::tuple([
                                        source.clone(),
                                        user_id.clone(),
                                        chat_id.clone(),
                                        chat_type.clone(),
                                        thread_id.clone(),
                                        owner.clone(),
                                        owner.clone(),
                                        owner.clone(),
                                        owner.clone(),
                                        owner.clone(),
                                        owner.clone(),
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
            match leave(world, &scope_3, done_4).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(if world.is_true(&row).await? {
            world
                .call(&this, "_recovered", Args::new([row.clone()]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.session_for_origin`
fn sqlite_routing_repository_session_for_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let user_id = locals.take("user_id");
        if !world.is_true(&platform).await?
            || (contains(world, &Val::tuple([Val::None, text("")]), &chat_id).await?)
        {
            return Ok(Val::None);
        }
        let mut query = text(
            "\n            SELECT id, user_id, started_at FROM sessions\n            WHERE LOWER(source) = LOWER(?)\n              AND session_key IS NOT NULL\n              AND chat_id = ?\n              AND ended_at IS NULL\n        ",
        );
        let params = list(vec![
            platform.clone(),
            call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
        ]);
        if !thread_id.is_none() {
            query = change(
                world,
                Op::Add,
                &query,
                &text(" AND COALESCE(thread_id, '') = ?"),
            )
            .await?;
            world
                .call(
                    &params,
                    "append",
                    Args::new([call(world, "builtins:str", Args::new([thread_id.clone()])).await?]),
                )
                .await?;
        }
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?;
            rows = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &holder,
                            "_read_all",
                            Args::new([
                                op(world, Op::Add, &query, &text(" ORDER BY started_at DESC"))
                                    .await?,
                                params.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let r = thing_5;
                    all_3.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
                }
                all_3
            });
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !world.is_true(&rows).await? {
            return Ok(Val::None);
        }
        if world.is_true(&user_id).await? {
            let exact = list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &rows).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let r = thing_8;
                    if !(equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_9 =
                                    world.call(&r, "get", Args::new([text("user_id")])).await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        &call(world, "builtins:str", Args::new([user_id.clone()])).await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_6.push(r.clone());
                }
                all_6
            });
            if world.is_true(&exact).await? {
                return call(
                    world,
                    "builtins:str",
                    Args::new([item(
                        world,
                        &item(world, &exact, &Val::Int(0)).await?,
                        &text("id"),
                    )
                    .await?]),
                )
                .await;
            }
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Val::None);
            }
        } else if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([set(world, {
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(
                        world,
                        &world
                            .iterator(&list({
                                let mut all_13 = Vec::new();
                                let mut each_14 = Each::of(world, &rows).await?;
                                while let Some(thing_15) = each_14.next(world).await? {
                                    let r = thing_15;
                                    all_13.push(
                                        world
                                            .call(
                                                &call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([{
                                                        let first_16 = world
                                                            .call(
                                                                &r,
                                                                "get",
                                                                Args::new([text("user_id")]),
                                                            )
                                                            .await?;
                                                        if world.is_true(&first_16).await? {
                                                            first_16
                                                        } else {
                                                            text("")
                                                        }
                                                    }]),
                                                )
                                                .await?,
                                                "strip",
                                                Args::default(),
                                            )
                                            .await?,
                                    );
                                }
                                all_13
                            }))
                            .await?,
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let u = thing_12;
                        if !world.is_true(&u).await? {
                            continue;
                        }
                        all_10.push(u.clone());
                    }
                    all_10
                })
                .await?]),
            )
            .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:str",
            Args::new([item(world, &item(world, &rows, &Val::Int(0)).await?, &text("id")).await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.orphaned_sessions`
fn sqlite_routing_repository_orphaned_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let max_gap_s = locals.take("max_gap_s");
        let gap = if max_gap_s.is_none() {
            world
                .look_up("persistence.sqlite.gateway.routing:ORPHAN_ADOPTION_MAX_GAP_S")
                .await?
        } else {
            call(world, "builtins:float", Args::new([max_gap_s.clone()])).await?
        };
        let owner = world
            .call(&this, "_own_profile_name", Args::default())
            .await?;
        let records = list(vec![]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let mut evidence = Val::None;
let mut started = Val::None;
let mut candidates = Val::None;
let mut each_6 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.routing:_ORPHANS_SQL").await?])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let orphan = thing_7;
let mut donor = Val::None;
let mut reason = text("");
let orphan_owner = { let first_8 = item(world, &orphan, &text("profile_name")).await?;
if world.is_true(&first_8).await? { first_8 } else { owner.clone() } };
if world.is_true(&item(world, &orphan, &text("parent_session_id")).await?).await? {
evidence = text("lineage");
donor = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.routing:_ORPHAN_LINEAGE_DONOR_SQL").await?, Val::tuple([item(world, &orphan, &text("parent_session_id")).await?, item(world, &orphan, &text("source")).await?, owner.clone(), owner.clone(), orphan_owner.clone()])])).await?, "fetchone", Args::default()).await?;
if donor.is_none() {
reason = text("parent session carries no gateway identity of this source");
}
}
else {
evidence = text("contiguity");
started = { let first_9 = item(world, &orphan, &text("started_at")).await?;
if world.is_true(&first_9).await? { first_9 } else { Val::Int(0) } };
candidates = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.routing:_ORPHAN_CONTIGUITY_DONORS_SQL").await?, Val::tuple([item(world, &orphan, &text("id")).await?, item(world, &orphan, &text("source")).await?, item(world, &orphan, &text("user_id")).await?, item(world, &orphan, &text("user_id")).await?, op(world, Op::Sub, &started, &gap).await?, op(world, Op::Add, &started, &gap).await?, item(world, &orphan, &text("last_active")).await?, owner.clone(), owner.clone(), orphan_owner.clone()])])).await?, "fetchall", Args::default()).await?;
if !world.is_true(&candidates).await? {
reason = { let mut shown_10 = String::new();
shown_10.push_str("no keyed predecessor fell quiet within ");
shown_10 += &shown(world, &gap, ' ', ".0f").await?;
shown_10.push_str("s of this session's start");
Val::from(shown_10) };
} else if ordered(world, &call(world, "builtins:len", Args::new([candidates.clone()])).await?, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
reason = text("ambiguous: more than one keyed predecessor matches this window");
}
else {
donor = item(world, &candidates, &Val::Int(0)).await?;
}
}
world.call(&records, "append", Args::new([{ let new_11 = NewDict::default();
new_11.put(text("orphan_id"), item(world, &orphan, &text("id")).await?);
new_11.put(text("source"), item(world, &orphan, &text("source")).await?);
new_11.put(text("message_count"), item(world, &orphan, &text("message_count")).await?);
new_11.put(text("started_at"), item(world, &orphan, &text("started_at")).await?);
new_11.put(text("last_active"), item(world, &orphan, &text("last_active")).await?);
new_11.put(text("donor_id"), if world.is_true(&donor).await? { item(world, &donor, &text("id")).await? } else { Val::None });
new_11.put(text("session_key"), if world.is_true(&donor).await? { item(world, &donor, &text("session_key")).await? } else { Val::None });
new_11.put(text("evidence"), if world.is_true(&donor).await? { evidence.clone() } else { text("") });
new_11.put(text("adoptable"), Val::Bool(!donor.is_none()));
new_11.put(text("reason"), reason.clone());
new_11.done() }])).await?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        let contested = set(world, {
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &records).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let r = thing_14;
                if !(world
                    .is_true(&item(world, &r, &text("adoptable")).await?)
                    .await?
                    && (ordered(
                        world,
                        &call(
                            world,
                            "builtins:sum",
                            Args::new([list({
                                let mut all_15 = Vec::new();
                                let mut each_16 = Each::of(world, &records).await?;
                                while let Some(thing_17) = each_16.next(world).await? {
                                    let x = thing_17;
                                    if !(equal(
                                        world,
                                        &item(world, &x, &text("donor_id")).await?,
                                        &item(world, &r, &text("donor_id")).await?,
                                    )
                                    .await?)
                                    {
                                        continue;
                                    }
                                    all_15.push(Val::Int(1));
                                }
                                all_15
                            })]),
                        )
                        .await?,
                        &Val::Int(1),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?))
                {
                    continue;
                }
                all_12.push(item(world, &r, &text("donor_id")).await?);
            }
            all_12
        })
        .await?;
        let mut each_18 = Each::of(world, &records).await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let record = thing_19;
            if contains(
                world,
                &contested,
                &item(world, &record, &text("donor_id")).await?,
            )
            .await?
            {
                put_item(world, &record, &text("adoptable"), Val::Bool(false)).await?;
                put_item(
                    world,
                    &record,
                    &text("reason"),
                    text("ambiguous: more than one unkeyed session claims this predecessor"),
                )
                .await?;
            }
        }
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_20 = Vec::new();
                let mut each_21 = Each::of(world, &records).await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let record_2 = thing_22;
                    all_20.push(
                        call(
                            world,
                            "persistence.sqlite.gateway.routing:OrphanReport",
                            Args::default().all_named(&record_2, world).await?,
                        )
                        .await?,
                    );
                }
                all_20
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.never_active_keyed_sessions`
fn sqlite_routing_repository_never_active_keyed_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let older_than_days = locals.take("older_than_days");
        if ordered(
            world,
            &older_than_days,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("older_than_days must be >= 0, got ");
shown_1 += &shown(world, &older_than_days, 'r', "").await?;
shown_1.push_str(": a negative retention builds a future cutoff that matches every never-active keyed row.");
Val::from(shown_1) }])).await?).await);
        }
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &op(
                world,
                Op::Mul,
                &call(
                    world,
                    "builtins:float",
                    Args::new([older_than_days.clone()]),
                )
                .await?,
                &Val::Float(86400.0),
            )
            .await?,
        )
        .await?;
        let mut rows = Val::None;
        let scope_2 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
rows = world.call(&holder, "_read_all", Args::new([text("\n                SELECT s.id, s.session_key, s.source, s.chat_id,\n                       s.chat_type, s.user_id, s.started_at\n                  FROM sessions s\n                 WHERE s.session_key IS NOT NULL\n                   AND s.ended_at IS NULL\n                   AND s.title IS NULL\n                   AND s.last_activity_at IS NULL\n                   AND COALESCE(s.message_count, 0) = 0\n                   AND COALESCE(s.tool_call_count, 0) = 0\n                   AND COALESCE(s.api_call_count, 0) = 0\n                   AND COALESCE(s.input_tokens, 0) = 0\n                   AND COALESCE(s.output_tokens, 0) = 0\n                   AND COALESCE(s.pinned, 0) = 0\n                   AND COALESCE(s.archived, 0) = 0\n                   AND s.started_at IS NOT NULL\n                   AND s.started_at < ?\n                   AND NOT EXISTS (\n                           SELECT 1 FROM messages m WHERE m.session_id = s.id\n                       )\n                 ORDER BY s.started_at\n                "), Val::tuple([cutoff.clone()])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &rows).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let r = thing_6;
                    all_4.push(
                        call(
                            world,
                            "persistence.sqlite.gateway.routing:NeverActiveSession",
                            Args::default()
                                .with("session_id", item(world, &r, &text("id")).await?)
                                .with("session_key", item(world, &r, &text("session_key")).await?)
                                .with("source", item(world, &r, &text("source")).await?)
                                .with("chat_id", item(world, &r, &text("chat_id")).await?)
                                .with("chat_type", item(world, &r, &text("chat_type")).await?)
                                .with("user_id", item(world, &r, &text("user_id")).await?)
                                .with("started_at", item(world, &r, &text("started_at")).await?),
                        )
                        .await?,
                    );
                }
                all_4
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.is_topic_mode_enabled`
fn sqlite_routing_repository_is_topic_mode_enabled(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let user_id = locals.take("user_id");
        let mut profile_name = locals.take("profile_name");
        profile_name = call(
            world,
            "persistence.sqlite.gateway.routing:normalize_topic_profile_name",
            Args::new([profile_name.clone()]),
        )
        .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&this, "_topic_read_one", Args::new([text("\n                    SELECT enabled FROM telegram_dm_topic_mode\n                    WHERE profile_name = ? AND chat_id = ? AND user_id = ?\n                    "), Val::tuple([profile_name.clone(), call(world, "builtins:str", Args::new([chat_id.clone()])).await?, call(world, "builtins:str", Args::new([user_id.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if !row.is_none() {
            call(
                world,
                "builtins:bool",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Bool(false)
        })
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.get_topic_binding`
fn sqlite_routing_repository_get_topic_binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let mut profile_name = locals.take("profile_name");
        profile_name = call(
            world,
            "persistence.sqlite.gateway.routing:normalize_topic_profile_name",
            Args::new([profile_name.clone()]),
        )
        .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&this, "_topic_read_one", Args::new([text("\n                    SELECT * FROM telegram_dm_topic_bindings\n                    WHERE profile_name = ? AND chat_id = ? AND thread_id = ?\n                    "), Val::tuple([profile_name.clone(), call(world, "builtins:str", Args::new([chat_id.clone()])).await?, call(world, "builtins:str", Args::new([thread_id.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.gateway.routing:_topic_binding_from_row",
                Args::new([row.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.list_topic_bindings_for_chat`
fn sqlite_routing_repository_list_topic_bindings_for_chat(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let mut profile_name = locals.take("profile_name");
        profile_name = call(
            world,
            "persistence.sqlite.gateway.routing:normalize_topic_profile_name",
            Args::new([profile_name.clone()]),
        )
        .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
rows = world.call(&this, "_topic_read_all", Args::new([text("SELECT * FROM telegram_dm_topic_bindings WHERE profile_name = ? AND chat_id = ? ORDER BY updated_at DESC"), Val::tuple([profile_name.clone(), call(world, "builtins:str", Args::new([chat_id.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.gateway.routing:_topic_binding_from_row",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.get_topic_binding_for_session`
fn sqlite_routing_repository_get_topic_binding_for_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&this, "_topic_read_one", Args::new([text("\n                    SELECT * FROM telegram_dm_topic_bindings\n                    WHERE session_id = ?\n                    "), Val::tuple([call(world, "builtins:str", Args::new([session_id.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.gateway.routing:_topic_binding_from_row",
                Args::new([row.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.gateway.routing:SQLiteRoutingRepository.is_session_linked_to_topic`
fn sqlite_routing_repository_is_session_linked_to_topic(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.routing:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&this, "_topic_read_one", Args::new([text("\n                    SELECT 1 FROM telegram_dm_topic_bindings\n                    WHERE session_id = ?\n                    LIMIT 1\n                    "), Val::tuple([call(world, "builtins:str", Args::new([session_id.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool(!row.is_none()))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway.routing:_topic_binding_from_row",
        topic_binding_from_row
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.__init__",
        sqlite_routing_repository_init
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._own_profile_name",
        sqlite_routing_repository_own_profile_name
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read",
        sqlite_routing_repository_topic_read
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_one",
        sqlite_routing_repository_topic_read_one
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_one.<locals>.<lambda>",
        sqlite_routing_repository_topic_read_one_lambda
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_all",
        sqlite_routing_repository_topic_read_all
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._topic_read_all.<locals>.<lambda>",
        sqlite_routing_repository_topic_read_all_lambda
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._routing_entries_for_sessions",
        sqlite_routing_repository_routing_entries_for_sessions
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._delete_routing_entries_for_sessions",
        sqlite_routing_repository_delete_routing_entries_for_sessions
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.upsert_routing_entry",
        sqlite_routing_repository_upsert_routing_entry
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.replace_routing_entries",
        sqlite_routing_repository_replace_routing_entries
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.replace_routing_entries.<locals>._do",
        sqlite_routing_repository_replace_routing_entries_do
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.fence_retired_routes",
        sqlite_routing_repository_fence_retired_routes
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.fence_retired_routes.<locals>._do",
        sqlite_routing_repository_fence_retired_routes_do
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.record_session_peer",
        sqlite_routing_repository_record_session_peer
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.record_session_peer.<locals>._do",
        sqlite_routing_repository_record_session_peer_do
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.adopt_orphan",
        sqlite_routing_repository_adopt_orphan
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.adopt_orphan.<locals>._do",
        sqlite_routing_repository_adopt_orphan_do
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.prune_never_active",
        sqlite_routing_repository_prune_never_active
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.sweep_routing_entries_for_sessions",
        sqlite_routing_repository_sweep_routing_entries_for_sessions
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.prepare_topic_storage",
        sqlite_routing_repository_prepare_topic_storage
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.enable_topic_mode",
        sqlite_routing_repository_enable_topic_mode
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.enable_topic_mode.<locals>._to_int",
        sqlite_routing_repository_enable_topic_mode_to_int
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.disable_topic_mode",
        sqlite_routing_repository_disable_topic_mode
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.disable_topic_mode.<locals>._do",
        sqlite_routing_repository_disable_topic_mode_do
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.delete_topic_binding",
        sqlite_routing_repository_delete_topic_binding
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.delete_topic_binding.<locals>._do",
        sqlite_routing_repository_delete_topic_binding_do
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.bind_topic",
        sqlite_routing_repository_bind_topic
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.bind_topic.<locals>._do",
        sqlite_routing_repository_bind_topic_do
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.route_retired",
        sqlite_routing_repository_route_retired
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.load_routing_entries",
        sqlite_routing_repository_load_routing_entries
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.routing_entry_for_session",
        sqlite_routing_repository_routing_entry_for_session
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository._recovered",
        sqlite_routing_repository_recovered
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.latest_session_for_peer",
        sqlite_routing_repository_latest_session_for_peer
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.session_for_origin",
        sqlite_routing_repository_session_for_origin
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.orphaned_sessions",
        sqlite_routing_repository_orphaned_sessions
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.never_active_keyed_sessions",
        sqlite_routing_repository_never_active_keyed_sessions
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.is_topic_mode_enabled",
        sqlite_routing_repository_is_topic_mode_enabled
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.get_topic_binding",
        sqlite_routing_repository_get_topic_binding
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.list_topic_bindings_for_chat",
        sqlite_routing_repository_list_topic_bindings_for_chat
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.get_topic_binding_for_session",
        sqlite_routing_repository_get_topic_binding_for_session
    ),
    code!(
        "persistence.sqlite.gateway.routing:SQLiteRoutingRepository.is_session_linked_to_topic",
        sqlite_routing_repository_is_session_linked_to_topic
    ),
];
