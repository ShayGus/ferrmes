//! `persistence.sqlite.authority._local` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._local:commit_local_session`
fn commit_local_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let receipt = locals.shared("receipt");
        let client_request = locals.take("client_request");
        let created_source = locals.shared("created_source");
        let owner = locals.shared("owner");
        let request = Shared::of(client_request.clone());
        if request.get().is_none() {
            if !world
                .call(
                    &item(world, &receipt.get(), &text("policy")).await?,
                    "get",
                    Args::new([text("client_env_json")]),
                )
                .await?
                .is_none()
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._local:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            request.set(NewDict::default().done());
        }
        let encoded = Shared::of(
            call(
                world,
                "persistence.sqlite.authority._local:_json",
                Args::new([receipt.get()]),
            )
            .await?,
        );
        receipt.set(call(world, "json:loads", Args::new([encoded.get()])).await?);
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &receipt.get(), &text("session_id")).await?,
                item(world, &receipt.get(), &text("route")).await?,
            ]),
        )
        .await?;
        let sid = Shared::of(part_1);
        let route = Shared::of(part_2);
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let key = Shared::of(op(world, Op::Add, &policy_prefix, &sid.get()).await?);
        let write = world.closure(
            "persistence.sqlite.authority._local:commit_local_session.<locals>.write",
            &[],
            commit_local_session_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("created_source", &created_source),
                ("encoded", &encoded),
                ("epoch", &epoch),
                ("holder", &holder),
                ("key", &key),
                ("owner", &owner),
                ("receipt", &receipt),
                ("request", &request),
                ("route", &route),
                ("sid", &sid),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._local:commit_local_session.<locals>.write`
fn commit_local_session_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let created_source = locals.shared("created_source");
        let encoded = locals.shared("encoded");
        let epoch = locals.shared("epoch");
        let holder = locals.shared("holder");
        let key = locals.shared("key");
        let owner = locals.shared("owner");
        let receipt = locals.shared("receipt");
        let request = locals.shared("request");
        let route = locals.shared("route");
        let sid = locals.shared("sid");
        call(
            world,
            "persistence.sqlite.authority._local:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let old = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !old.is_none() {
            let mut saved = Val::None;
            let mut same = Val::None;
            let mut detail = Val::None;
            let mut done_1 = block(async {
                saved = call(
                    world,
                    "json:loads",
                    Args::new([item(world, &old, &Val::Int(0)).await?]),
                )
                .await?;
                same = Val::Bool({
                    let mut found_2 = true;
                    let mut each_4 = Each::of(
                        world,
                        &Val::tuple([
                            text("profile_id"),
                            text("principal_id"),
                            text("request_id"),
                            text("session_id"),
                            text("route"),
                        ]),
                    )
                    .await?;
                    'search_3: while let Some(thing_5) = each_4.next(world).await? {
                        let k = thing_5;
                        if !(equal(
                            world,
                            &item(world, &saved, &k).await?,
                            &item(world, &receipt.get(), &k).await?,
                        )
                        .await?)
                        {
                            found_2 = false;
                            break 'search_3;
                        }
                    }
                    found_2
                });
                detail = Val::None;
                if world.is_true(&same).await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite.authority._local:same_create_retry",
                                Args::new([
                                    item(world, &saved, &text("policy")).await?,
                                    item(
                                        world,
                                        &item(world, &receipt.get(), &text("policy")).await?,
                                        &text("request_json"),
                                    )
                                    .await?,
                                    request.get(),
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    detail = call(
                        world,
                        "persistence.sqlite.authority._local:refused_retry_detail",
                        Args::new([
                            item(world, &saved, &text("policy")).await?,
                            item(
                                world,
                                &item(world, &receipt.get(), &text("policy")).await?,
                                &text("request_json"),
                            )
                            .await?,
                            request.get(),
                        ]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:KeyError")?,
                    ]),
                )
                .await?
                {
                    let exc = Val::from(error_6.clone());
                    done_1 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.authority._local:AuthorityRefusal",
                                Args::new([text("storage_unavailable")]),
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
            if !world.is_true(&same).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._local:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&detail).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._local:AuthorityRefusal",
                        Args::new([text("invalid_params")])
                            .with("field", text("request_id"))
                            .with("detail", detail.clone()),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::tuple([saved.clone(), Val::Bool(false)]));
        }
        let retired_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX")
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
                                        op(world, Op::Add, &retired_prefix, &sid.get()).await?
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
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if (!contains(world, &receipt.get(), &text("legacy_session_id")).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM sessions WHERE id=?"),
                                        Val::tuple([sid.get()]),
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
                    "persistence.sqlite.authority._local:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM gateway_routing WHERE scope='' AND session_key=?"), Val::tuple([route.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Err(raised(world, &call(world, "persistence.sqlite.authority._local:AuthorityRefusal", Args::new([text("admission_conflict")])).await?).await);
}
        if contains(world, &receipt.get(), &text("legacy_session_id")).await? {
            let bind_legacy_target = world
                .look_up("persistence.sqlite.authority._local_migration:bind_legacy_target")
                .await?;
            world
                .call(
                    &bind_legacy_target,
                    "__call__",
                    Args::new([holder.get(), conn.clone(), receipt.get(), owner.get()]),
                )
                .await?;
        }
        let [part_7, part_8] = unpack(
            world,
            &Val::tuple([
                item(world, &receipt.get(), &text("policy")).await?,
                item(world, &receipt.get(), &text("entry")).await?,
            ]),
        )
        .await?;
        let policy = part_7;
        let entry = part_8;
        let datetime = world.look_up("datetime:datetime").await?;
        let started = world
            .call(
                &world
                    .call(
                        &datetime,
                        "fromisoformat",
                        Args::new([item(world, &entry, &text("created_at")).await?]),
                    )
                    .await?,
                "timestamp",
                Args::default(),
            )
            .await?;
        let created = {
            let first_9 = created_source.get();
            if world.is_true(&first_9).await? {
                first_9
            } else {
                Val::None
            }
        };
        let own_profile_name = world
            .look_up("persistence.sqlite.conversation._store.sessions:_own_profile_name")
            .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO sessions(id,source,created_source,user_id,session_key,chat_id,chat_type,\n            model,cwd,profile_name,origin_json,started_at,project_id) VALUES(?,?,?,?,?,?,'dm',?,?,?,?,?,?)\n            ON CONFLICT(id) DO NOTHING"), Val::tuple([sid.get(), item(world, &policy, &text("source")).await?, created.clone(), item(world, &receipt.get(), &text("principal_id")).await?, route.get(), item(world, &item(world, &entry, &text("origin")).await?, &text("chat_id")).await?, item(world, &policy, &text("model")).await?, call(world, "persistence.sqlite.authority._local:_row_cwd", Args::new([policy.clone()])).await?, world.call(&own_profile_name, "__call__", Args::new([holder.get()])).await?, call(world, "persistence.sqlite.authority._local:_json", Args::new([item(world, &entry, &text("origin")).await?])).await?, started.clone(), call(world, "persistence.sqlite.authority._local:_row_project_id", Args::new([policy.clone()])).await?])])).await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO gateway_routing(scope,session_key,entry_json,updated_at) VALUES('',?,?,?)"), Val::tuple([route.get(), call(world, "persistence.sqlite.authority._local:_json", Args::new([entry.clone()])).await?, started.clone()])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([key.get(), encoded.get()]),
                ]),
            )
            .await?;
        Ok(Val::tuple([receipt.get(), Val::Bool(true)]))
    })
}

/// `persistence.sqlite.authority._local:_row_cwd`
fn row_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let mut request = Val::None;
        let mut done_1 = block(async {
            request = call(
                world,
                "json:loads",
                Args::new([{
                    let first_2 = world
                        .call(&policy, "get", Args::new([text("request_json")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("{}")
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    request = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let value = if world
            .is_instance(&request, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&request, "get", Args::new([text("row_cwd")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if !(world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?)
            {
                item(world, &policy, &text("cwd")).await?
            } else {
                {
                    let first_4 = value.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::None
                    }
                }
            },
        )
    })
}

/// `persistence.sqlite.authority._local:_row_project_id`
fn row_project_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let mut request = Val::None;
        let mut done_1 = block(async {
            request = call(
                world,
                "json:loads",
                Args::new([{
                    let first_2 = world
                        .call(&policy, "get", Args::new([text("request_json")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("{}")
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    request = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let value = if world
            .is_instance(&request, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&request, "get", Args::new([text("project_id")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&value, "strip", Args::default()).await?)
                    .await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.authority._local:release_handed_off_receipts`
fn release_handed_off_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let lanes = locals.shared("lanes");
        let write = world.closure(
            "persistence.sqlite.authority._local:release_handed_off_receipts.<locals>.write",
            &[],
            release_handed_off_receipts_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("epoch", &epoch), ("lanes", &lanes)],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._local:release_handed_off_receipts.<locals>.write`
fn release_handed_off_receipts_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let lanes = locals.shared("lanes");
        call(
            world,
            "persistence.sqlite.authority._local:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let moved = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.authority._local:moved_receipts",
                            Args::new([conn.clone()]),
                        )
                        .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let owner = part_4;
                let [part_6, part_7] = unpack(world, &part_5).await?;
                let target = part_6;
                let source = part_7;
                if !(contains(world, &lanes.get(), &source).await?) {
                    continue;
                }
                new_1.put(owner.clone(), Val::tuple([target.clone(), source.clone()]));
            }
            new_1.done()
        };
        call(
            world,
            "persistence.sqlite.authority._local:hand_off_conversations",
            Args::new([conn.clone(), moved.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._local:local_receipt`
fn local_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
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
                                Val::tuple(
                                    [op(world, Op::Add, &policy_prefix, &session_id).await?],
                                ),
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
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let mut done_4 = block(async {
            let value = call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?;
            if !(world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("invalid receipt")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Flow::Return(value.clone()));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_4 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.authority._local:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:binding_record`
fn binding_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let mut done_1 = block(async {
            let lineage = world
                .call(
                    &receipt,
                    "get",
                    Args::new([
                        text("lineage"),
                        list(vec![item(world, &receipt, &text("session_id")).await?]),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority._local:SessionBinding",
                    Args::default()
                        .with(
                            "profile_id",
                            item(world, &receipt, &text("profile_id")).await?,
                        )
                        .with(
                            "principal_id",
                            item(world, &receipt, &text("principal_id")).await?,
                        )
                        .with(
                            "request_id",
                            item(world, &receipt, &text("request_id")).await?,
                        )
                        .with(
                            "session_id",
                            call(
                                world,
                                "persistence.sqlite.authority._local:SessionId",
                                Args::new([item(world, &receipt, &text("session_id")).await?]),
                            )
                            .await?,
                        )
                        .with("route", item(world, &receipt, &text("route")).await?)
                        .with("entry", item(world, &receipt, &text("entry")).await?)
                        .with("policy", item(world, &receipt, &text("policy")).await?)
                        .with(
                            "lineage",
                            call(
                                world,
                                "builtins:tuple",
                                Args::new([list({
                                    let mut all_2 = Vec::new();
                                    let mut each_3 = Each::of(world, &lineage).await?;
                                    while let Some(thing_4) = each_3.next(world).await? {
                                        let sid = thing_4;
                                        all_2.push(
                                            call(
                                                world,
                                                "persistence.sqlite.authority._local:SessionId",
                                                Args::new([sid.clone()]),
                                            )
                                            .await?,
                                        );
                                    }
                                    all_2
                                })]),
                            )
                            .await?,
                        )
                        .with(
                            "legacy_session_id",
                            world
                                .call(&receipt, "get", Args::new([text("legacy_session_id")]))
                                .await?,
                        ),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:KeyError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.authority._local:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:receipt_of`
fn receipt_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let binding = locals.take("binding");
        let receipt = {
            let new_1 = NewDict::default();
            new_1.put(text("profile_id"), world.get(&binding, "profile_id").await?);
            new_1.put(
                text("principal_id"),
                world.get(&binding, "principal_id").await?,
            );
            new_1.put(text("request_id"), world.get(&binding, "request_id").await?);
            new_1.put(text("session_id"), world.get(&binding, "session_id").await?);
            new_1.put(text("route"), world.get(&binding, "route").await?);
            new_1.put(
                text("entry"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.get(&binding, "entry").await?]),
                )
                .await?,
            );
            new_1.put(
                text("policy"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.get(&binding, "policy").await?]),
                )
                .await?,
            );
            new_1.done()
        };
        if !world.get(&binding, "legacy_session_id").await?.is_none() {
            put_item(
                world,
                &receipt,
                &text("legacy_session_id"),
                world.get(&binding, "legacy_session_id").await?,
            )
            .await?;
        }
        if !equal(
            world,
            &world.get(&binding, "lineage").await?,
            &Val::tuple([world.get(&binding, "session_id").await?]),
        )
        .await?
        {
            put_item(
                world,
                &receipt,
                &text("lineage"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&binding, "lineage").await?]),
                )
                .await?,
            )
            .await?;
        }
        call(
            world,
            "json:loads",
            Args::new([call(world, "json:dumps", Args::new([receipt.clone()])).await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._local:legacy_adoption_scan`
fn legacy_adoption_scan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let owner = locals.take("owner");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let legacy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local_migration:LEGACY_PREFIX")
            .await?;
        let local = call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([world
                    .look_up("persistence.sqlite.authority._local:LEGACY_LOCAL_SOURCES")
                    .await?]),
            )
            .await?]),
        )
        .await?;
        let refused = call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([call(
                    world,
                    "persistence.sqlite.authority._local:not_client_labels",
                    Args::new([owner.clone()]),
                )
                .await?]),
            )
            .await?]),
        )
        .await?;
        let mut ids = Val::None;
        let mut bound = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
ids = list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT id FROM sessions WHERE source IN (");
shown_7 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([local.clone()])).await?).await?])).await?, ' ', "").await?;
shown_7.push_str(") OR (source NOT IN (");
shown_7 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([refused.clone()])).await?).await?])).await?, ' ', "").await?;
shown_7.push_str(") AND ifnull(session_key,'')='' AND ifnull(chat_id,'')='' AND ifnull(origin_json,'')='') ORDER BY started_at, id");
Val::from(shown_7) }, op(world, Op::Add, &local, &refused).await?])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(item(world, &row, &Val::Int(0)).await?);
}
all_4 });
bound = set(world, { let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT key FROM state_meta WHERE key LIKE ? OR key LIKE ?"), Val::tuple([op(world, Op::Add, &policy_prefix, &text("%")).await?, op(world, Op::Add, &legacy_prefix, &text("%")).await?])])).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let row = thing_10;
all_8.push(item(world, &row, &Val::Int(0)).await?);
}
all_8 }).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([
            ids.clone(),
            set(world, {
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(world, &bound).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let key = thing_13;
                    let mut each_14 = Each::of(
                        world,
                        &Val::tuple([policy_prefix.clone(), legacy_prefix.clone()]),
                    )
                    .await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        let prefix = thing_15;
                        if !(world
                            .is_true(
                                &world
                                    .call(&key, "startswith", Args::new([prefix.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_11.push(
                            item(
                                world,
                                &key,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([prefix.clone()]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                        );
                    }
                }
                all_11
            })
            .await?,
        ]))
    })
}

/// `persistence.sqlite.authority._local:handoff_head`
fn handoff_head(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let get_compression_tip = world
            .look_up("persistence.sqlite.conversation._store.compression:get_compression_tip")
            .await?;
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let policy_target = world
            .look_up("persistence.sqlite.conversation._store.local:_policy_target")
            .await?;
        let local_lineage_owner = world
            .look_up("persistence.sqlite.conversation._store.local:local_lineage_owner")
            .await?;
        let mut owner = Val::None;
        let mut saved = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            owner = world
                .call(
                    &local_lineage_owner,
                    "__call__",
                    Args::new([conn.clone(), session_id.clone()]),
                )
                .await?;
            saved = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([op(world, Op::Add, &policy_prefix, &owner).await?]),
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
        let target = if world.is_true(&saved).await? {
            world
                .call(
                    &policy_target,
                    "__call__",
                    Args::new([item(world, &saved, &Val::Int(0)).await?]),
                )
                .await?
        } else {
            Val::None
        };
        let start = {
            let first_4 = target.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                session_id.clone()
            }
        };
        Ok(Val::tuple([
            if world.is_true(&target).await? {
                owner.clone()
            } else {
                Val::None
            },
            {
                let first_5 = world
                    .call(
                        &get_compression_tip,
                        "__call__",
                        Args::new([holder.clone(), start.clone()]),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    start.clone()
                }
            },
        ]))
    })
}

/// `persistence.sqlite.authority._local:local_receipt_ids`
fn local_receipt_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let close_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:VIEWER_CLOSE_PREFIX")
            .await?;
        let start = op(
            world,
            Op::Add,
            &call(world, "builtins:len", Args::new([policy_prefix.clone()])).await?,
            &Val::Int(1),
        )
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
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                world
                                    .look_up(
                                        "persistence.sqlite.authority._local:_BOOT_RECEIPTS_SQL",
                                    )
                                    .await?,
                                Val::tuple([start.clone(), close_prefix.clone(), start.clone()]),
                            ]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    all_4.push(
                        item(
                            world,
                            &item(world, &row, &Val::Int(0)).await?,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([policy_prefix.clone()]))
                                    .await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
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

/// `persistence.sqlite.authority._local:end_idle_local_session`
fn end_idle_local_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let target_id = locals.shared("target_id");
        let reason = locals.shared("reason");
        let end_and_bump = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.sessions:_end_and_bump")
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._local:end_idle_local_session.<locals>.write",
            &[],
            end_idle_local_session_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("_end_and_bump", &end_and_bump),
                ("epoch", &epoch),
                ("holder", &holder),
                ("reason", &reason),
                ("session_id", &session_id),
                ("target_id", &target_id),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._local:end_idle_local_session.<locals>.write`
fn end_idle_local_session_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let end_and_bump = locals.shared("_end_and_bump");
        let epoch = locals.shared("epoch");
        let holder = locals.shared("holder");
        let reason = locals.shared("reason");
        let session_id = locals.shared("session_id");
        let target_id = locals.shared("target_id");
        call(
            world,
            "persistence.sqlite.authority._local:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status IN ('queued','started','unknown')"), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Val::Int(0));
}
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM worker_executions WHERE session_id IN (?,?) AND status IN ('registered','running','unknown')"), Val::tuple([session_id.get(), target_id.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Val::Int(0));
}
        world.call(&end_and_bump.get(), "__call__", Args::new([holder.get(), conn.clone(), text("UPDATE sessions SET ended_at=?, end_reason=? WHERE id=? AND ended_at IS NULL"), Val::tuple([call(world, "time:time", Args::default()).await?, reason.get(), target_id.get()]), target_id.get(), reason.get()])).await
    })
}

/// `persistence.sqlite.authority._local:local_physical_target`
fn local_physical_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let validate_local_lineage = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:validate_local_lineage")
            .await?;
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(world, Op::Add, &policy_prefix, &session_id).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if saved.is_none() {
            return Ok(session_id.clone());
        }
        let receipt = call(
            world,
            "json:loads",
            Args::new([item(world, &saved, &Val::Int(0)).await?]),
        )
        .await?;
        if !equal(
            world,
            &item(world, &receipt, &text("session_id")).await?,
            &session_id,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &validate_local_lineage,
                "__call__",
                Args::new([conn.clone(), receipt.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite.authority._local:_untracked_steps`
fn untracked_steps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let tip = locals.take("tip");
        let lineage = locals.take("lineage");
        let chain_step_sql = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL")
                .await?,
        );
        let walk_compression_chain = world
            .look_up("persistence.sqlite.conversation._store.compression:_walk_compression_chain")
            .await?;
        let [part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([
                list(vec![]),
                set(world, {
                    let mut all_1 = Vec::new();
                    all_1.extend(world.items(&lineage).await?);
                    all_1.push(tip.clone());
                    all_1
                })
                .await?,
                tip.clone(),
            ]),
        )
        .await?;
        let steps = part_2;
        let seen = part_3;
        let mut current = part_4;
        loop {
            let batch = item(world, &world.call(&walk_compression_chain, "__call__", Args::new([current.clone(), world.closure("persistence.sqlite.authority._local:_untracked_steps.<locals>.<lambda>", &[], untracked_steps_lambda, vec![Param { name: "sid", kind: "", default: None }], &[("_CHAIN_STEP_SQL", &chain_step_sql), ("conn", &conn)])])).await?, &slice(world, Val::Int(1), Val::None, Val::None).await?).await?;
            if !world.is_true(&batch).await? {
                return Ok(steps.clone());
            }
            if world
                .is_true(
                    &world
                        .call(&seen, "intersection", Args::new([batch.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            world
                .call(&seen, "update", Args::new([batch.clone()]))
                .await?;
            world
                .call(&steps, "extend", Args::new([batch.clone()]))
                .await?;
            current = item(world, &batch, &Val::Int(-1)).await?;
        }
    })
}

/// `persistence.sqlite.authority._local:_untracked_steps.<locals>.<lambda>`
fn untracked_steps_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sid = locals.take("sid");
        let chain_step_sql = locals.shared("_CHAIN_STEP_SQL");
        let conn = locals.shared("conn");
        Ok(world
            .call(
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([chain_step_sql.get(), Val::tuple([sid.clone()])]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?)
    })
}

/// `persistence.sqlite.authority._local:adoptable_compression`
fn adoptable_compression(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let receipt = locals.take("receipt");
        let routed_entry = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:_routed_entry")
            .await?;
        let tip = item(
            world,
            &item(world, &receipt, &text("entry")).await?,
            &text("session_id"),
        )
        .await?;
        let children = call(
            world,
            "persistence.sqlite.authority._local:_untracked_steps",
            Args::new([
                conn.clone(),
                tip.clone(),
                world
                    .call(
                        &receipt,
                        "get",
                        Args::new([
                            text("lineage"),
                            list(vec![item(world, &receipt, &text("session_id")).await?]),
                        ]),
                    )
                    .await?,
            ]),
        )
        .await?;
        if !world.is_true(&children).await? {
            return Ok(Val::None);
        }
        let identity = Val::tuple([
            item(world, &receipt, &text("route")).await?,
            item(world, &receipt, &text("session_id")).await?,
            item(world, &receipt, &text("principal_id")).await?,
        ]);
        let mut each_1 = Each::of(world, &children).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let child_id = thing_2;
            let child = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT session_key,chat_id,user_id FROM sessions WHERE id=?"),
                                Val::tuple([child_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if !equal(
                world,
                &call(world, "builtins:tuple", Args::new([child.clone()])).await?,
                &identity,
            )
            .await?
            {
                return Ok(Val::None);
            }
        }
        let routed = world
            .call(
                &routed_entry,
                "__call__",
                Args::new([
                    conn.clone(),
                    item(world, &receipt, &text("route")).await?,
                    tip.clone(),
                ]),
            )
            .await?;
        Ok(if !routed.is_none() {
            Val::tuple([children.clone(), routed.clone()])
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority._local:compression_adoptable`
fn compression_adoptable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let receipt = locals.take("receipt");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(Val::Bool(
                !call(
                    world,
                    "persistence.sqlite.authority._local:adoptable_compression",
                    Args::new([conn.clone(), receipt.clone()]),
                )
                .await?
                .is_none(),
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:with_adopted_compression`
fn with_adopted_compression(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let children = locals.take("children");
        call(
            world,
            "builtins:dict",
            Args::new([receipt.clone()])
                .with(
                    "entry",
                    call(
                        world,
                        "builtins:dict",
                        Args::new([item(world, &receipt, &text("entry")).await?])
                            .with("session_id", item(world, &children, &Val::Int(-1)).await?),
                    )
                    .await?,
                )
                .with(
                    "lineage",
                    list({
                        let mut all_1 = Vec::new();
                        all_1.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &receipt,
                                            "get",
                                            Args::new([
                                                text("lineage"),
                                                list(vec![
                                                    item(world, &receipt, &text("session_id"))
                                                        .await?,
                                                ]),
                                            ]),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_1.extend(world.items(&children).await?);
                        all_1
                    }),
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority._local:restorable`
fn restorable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut receipt = locals.take("receipt");
        let validate_local_lineage = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:validate_local_lineage")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let adoptable = call(
                world,
                "persistence.sqlite.authority._local:adoptable_compression",
                Args::new([conn.clone(), receipt.clone()]),
            )
            .await?;
            if !adoptable.is_none() {
                receipt = call(
                    world,
                    "persistence.sqlite.authority._local:with_adopted_compression",
                    Args::new([
                        receipt.clone(),
                        item(world, &adoptable, &Val::Int(0)).await?,
                    ]),
                )
                .await?;
            }
            world
                .call(
                    &validate_local_lineage,
                    "__call__",
                    Args::new([conn.clone(), receipt.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(receipt.clone())
    })
}

/// `persistence.sqlite.authority._local:adopt_untracked_compression`
fn adopt_untracked_compression(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let expected = locals.shared("expected");
        let policy_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
                .await?,
        );
        let commit_local_target = Shared::of(
            world
                .look_up(
                    "persistence.sqlite.conversation._store.local_lineage:_commit_local_target",
                )
                .await?,
        );
        let validate_local_lineage = Shared::of(
            world
                .look_up(
                    "persistence.sqlite.conversation._store.local_lineage:validate_local_lineage",
                )
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._local:adopt_untracked_compression.<locals>.write",
            &[],
            adopt_untracked_compression_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("POLICY_PREFIX", &policy_prefix),
                ("_commit_local_target", &commit_local_target),
                ("epoch", &epoch),
                ("expected", &expected),
                ("session_id", &session_id),
                ("validate_local_lineage", &validate_local_lineage),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:adopt_untracked_compression.<locals>.write`
fn adopt_untracked_compression_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let policy_prefix = locals.shared("POLICY_PREFIX");
        let commit_local_target = locals.shared("_commit_local_target");
        let epoch = locals.shared("epoch");
        let expected = locals.shared("expected");
        let session_id = locals.shared("session_id");
        let validate_local_lineage = locals.shared("validate_local_lineage");
        call(
            world,
            "persistence.sqlite.authority._local:_epoch",
            Args::new([conn.clone(), epoch.get()]),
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
                            Val::tuple([op(
                                world,
                                Op::Add,
                                &policy_prefix.get(),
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
        let mut receipt = call(
            world,
            "json:loads",
            Args::new([item(world, &saved, &Val::Int(0)).await?]),
        )
        .await?;
        let mut done_1 = block(async {
            if !equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local:binding_record",
                    Args::new([receipt.clone()]),
                )
                .await?,
                &expected.get(),
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite.authority._local:AuthorityRefusal")
                    .await?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let adoptable = call(
            world,
            "persistence.sqlite.authority._local:adoptable_compression",
            Args::new([conn.clone(), receipt.clone()]),
        )
        .await?;
        if adoptable.is_none() {
            return Ok(Val::None);
        }
        let [part_3, part_4] = unpack(world, &adoptable).await?;
        let children = part_3;
        let routed = part_4;
        receipt = call(
            world,
            "persistence.sqlite.authority._local:with_adopted_compression",
            Args::new([receipt.clone(), children.clone()]),
        )
        .await?;
        world
            .call(
                &validate_local_lineage.get(),
                "__call__",
                Args::new([conn.clone(), receipt.clone()]),
            )
            .await?;
        world
            .call(
                &commit_local_target.get(),
                "__call__",
                Args::new([
                    conn.clone(),
                    receipt.clone(),
                    call(
                        world,
                        "builtins:dict",
                        Args::new([routed.clone()])
                            .with("session_id", item(world, &children, &Val::Int(-1)).await?),
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:reset_local_target`
fn reset_local_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let parent_session_id = locals.shared("parent_session_id");
        let entry = locals.shared("entry");
        let publish_child_session_row = Shared::of(
            world
                .look_up(
                    "persistence.sqlite.conversation._store.compression:_publish_child_session_row",
                )
                .await?,
        );
        let policy_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
                .await?,
        );
        let advance_local_target = Shared::of(
            world
                .look_up(
                    "persistence.sqlite.conversation._store.local_lineage:advance_local_target",
                )
                .await?,
        );
        let validate_local_lineage = Shared::of(
            world
                .look_up(
                    "persistence.sqlite.conversation._store.local_lineage:validate_local_lineage",
                )
                .await?,
        );
        let bump_conversation_generation = Shared::of(
            world
                .look_up(
                    "persistence.sqlite.conversation._store.messages:_bump_conversation_generation",
                )
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._local:reset_local_target.<locals>.write",
            &[],
            reset_local_target_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("POLICY_PREFIX", &policy_prefix),
                (
                    "_bump_conversation_generation",
                    &bump_conversation_generation,
                ),
                ("_publish_child_session_row", &publish_child_session_row),
                ("advance_local_target", &advance_local_target),
                ("entry", &entry),
                ("epoch", &epoch),
                ("holder", &holder),
                ("parent_session_id", &parent_session_id),
                ("validate_local_lineage", &validate_local_lineage),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:reset_local_target.<locals>.write`
fn reset_local_target_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let policy_prefix = locals.shared("POLICY_PREFIX");
        let bump_conversation_generation = locals.shared("_bump_conversation_generation");
        let publish_child_session_row = locals.shared("_publish_child_session_row");
        let advance_local_target = locals.shared("advance_local_target");
        let entry = locals.shared("entry");
        let epoch = locals.shared("epoch");
        let holder = locals.shared("holder");
        let parent_session_id = locals.shared("parent_session_id");
        let validate_local_lineage = locals.shared("validate_local_lineage");
        call(
            world,
            "persistence.sqlite.authority._local:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let parent = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([parent_session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if parent.is_none()
            || (equal(
                world,
                &item(world, &parent, &text("end_reason")).await?,
                &text("compression"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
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
                                &policy_prefix.get(),
                                &item(world, &parent, &text("chat_id")).await?,
                            )
                            .await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if saved.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let receipt = call(
            world,
            "json:loads",
            Args::new([item(world, &saved, &Val::Int(0)).await?]),
        )
        .await?;
        let logical_id = item(world, &receipt, &text("session_id")).await?;
        if !equal(
            world,
            &world
                .call(
                    &validate_local_lineage.get(),
                    "__call__",
                    Args::new([conn.clone(), receipt.clone()]),
                )
                .await?,
            &parent_session_id.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let require_not_executing = world
            .look_up("persistence.sqlite.authority._runtime_guards:require_not_executing")
            .await?;
        world
            .call(
                &require_not_executing,
                "__call__",
                Args::new([
                    conn.clone(),
                    call(
                        world,
                        "builtins:list",
                        Args::new([
                            set(world, vec![logical_id.clone(), parent_session_id.get()]).await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let policy = item(world, &receipt, &text("policy")).await?;
        world
            .call(
                &publish_child_session_row.get(),
                "__call__",
                Args::new([holder.get(), conn.clone(), parent.clone()])
                    .with("parent_session_id", parent_session_id.get())
                    .with(
                        "child_session_id",
                        item(world, &entry.get(), &text("session_id")).await?,
                    )
                    .with("source", item(world, &policy, &text("source")).await?)
                    .with("model", item(world, &policy, &text("model")).await?)
                    .with("model_config", {
                        let new_1 = NewDict::default();
                        new_1.put(text("_reset_from"), parent_session_id.get());
                        new_1.done()
                    })
                    .with("system_prompt", Val::None)
                    .with("cwd", item(world, &policy, &text("cwd")).await?)
                    .with(
                        "profile_name",
                        item(world, &parent, &text("profile_name")).await?,
                    ),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET ended_at=?,end_reason='session_reset' WHERE id=?"),
                    Val::tuple([
                        call(world, "time:time", Args::default()).await?,
                        parent_session_id.get(),
                    ]),
                ]),
            )
            .await?;
        world
            .call(
                &bump_conversation_generation.get(),
                "__call__",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    parent_session_id.get(),
                    text("session_reset"),
                ]),
            )
            .await?;
        world
            .call(
                &advance_local_target.get(),
                "__call__",
                Args::new([
                    conn.clone(),
                    parent_session_id.get(),
                    item(world, &entry.get(), &text("session_id")).await?,
                ])
                .with("entry", entry.get()),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_generation=runtime_generation+1 WHERE id=?"),
                    Val::tuple([logical_id.clone()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:unused_session`
fn unused_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        Ok(Val::Bool(world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages WHERE session_id=? UNION ALL SELECT 1 FROM session_admissions WHERE target_session_id=? UNION ALL SELECT 1 FROM worker_executions WHERE session_id=? UNION ALL SELECT 1 FROM sessions WHERE parent_session_id=? LIMIT 1"), Val::tuple([session_id.clone(), session_id.clone(), session_id.clone(), session_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none()))
    })
}

/// `persistence.sqlite.authority._local:target_has_history`
fn target_has_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.authority._local:unused_session",
                            Args::new([conn.clone(), session_id.clone()]),
                        )
                        .await?,
                    )
                    .await?),
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._local:local_session_ids`
fn local_session_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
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
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT key FROM state_meta WHERE key LIKE ?"),
                                Val::tuple([op(world, Op::Add, &policy_prefix, &text("%")).await?]),
                            ]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    all_4.push(
                        item(
                            world,
                            &item(world, &row, &Val::Int(0)).await?,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([policy_prefix.clone()]))
                                    .await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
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

/// `persistence.sqlite.authority._local:acp_candidate_ids`
fn acp_candidate_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
return Ok(Flow::Return(list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT id FROM sessions WHERE source='acp' OR (source='local' AND (created_source='acp' OR (created_source IS NULL AND ended_at IS NULL AND EXISTS (SELECT 1 FROM state_meta WHERE key = ? || sessions.id))))"), Val::tuple([policy_prefix.clone()])])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(item(world, &row, &Val::Int(0)).await?);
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

/// `persistence.sqlite.authority._local:local_lineages`
fn local_lineages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let found = list(vec![]);
        let mut rows = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            rows = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key GLOB ?"),
                                Val::tuple([op(world, Op::Add, &policy_prefix, &text("*")).await?]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let mut receipt = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6] = unpack(world, &thing_5).await?;
            let raw = part_6;
            let mut done_7 = block(async {
                receipt = call(world, "json:loads", Args::new([raw.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_7 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let owner = if world
                .is_instance(&receipt, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&receipt, "get", Args::new([text("session_id")]))
                    .await?
            } else {
                Val::None
            };
            let lineage = if world
                .is_instance(&owner, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(&receipt, "get", Args::new([text("lineage")]))
                    .await?
            } else {
                Val::None
            };
            if world
                .is_instance(&lineage, &world.name("builtins:list")?)
                .await?
            {
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([
                            owner.clone(),
                            list({
                                let mut all_9 = Vec::new();
                                let mut each_10 = Each::of(world, &lineage).await?;
                                while let Some(thing_11) = each_10.next(world).await? {
                                    let physical = thing_11;
                                    if !(world
                                        .is_instance(&physical, &world.name("builtins:str")?)
                                        .await?)
                                    {
                                        continue;
                                    }
                                    all_9.push(physical.clone());
                                }
                                all_9
                            }),
                        ])]),
                    )
                    .await?;
            }
        }
        Ok(found.clone())
    })
}

/// `persistence.sqlite.authority._local:binding_marks`
fn binding_marks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let lineage_of = locals.take("lineage_of");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let local_lineage_owner = world
            .look_up("persistence.sqlite.conversation._store.local:local_lineage_owner")
            .await?;
        let legacy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local_migration:LEGACY_PREFIX")
            .await?;
        let mut policy = Val::None;
        let mut legacy = Val::None;
        let mut owner = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            policy = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM state_meta WHERE key=?"),
                                Val::tuple(
                                    [op(world, Op::Add, &policy_prefix, &session_id).await?],
                                ),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            legacy = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM state_meta WHERE key=?"),
                                Val::tuple(
                                    [op(world, Op::Add, &legacy_prefix, &session_id).await?],
                                ),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            owner = if world.is_true(&lineage_of).await?
                && (world.is_true(&policy).await? || world.is_true(&legacy).await?)
            {
                world
                    .call(
                        &local_lineage_owner,
                        "__call__",
                        Args::new([conn.clone(), lineage_of.clone()]),
                    )
                    .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([
            Val::Bool(!policy.is_none()),
            Val::Bool(!legacy.is_none()),
            owner.clone(),
        ]))
    })
}

/// `persistence.sqlite.authority._local:lineage_owner`
fn lineage_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let local_lineage_owner = world
            .look_up("persistence.sqlite.conversation._store.local:local_lineage_owner")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &local_lineage_owner,
                        "__call__",
                        Args::new([conn.clone(), session_id.clone()]),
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

/// `persistence.sqlite.authority._local:conversation_ids`
fn conversation_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let local_conversation_ids = world
            .look_up("persistence.sqlite.conversation._store.local:local_conversation_ids")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &local_conversation_ids,
                        "__call__",
                        Args::new([conn.clone(), session_id.clone()]),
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

/// `persistence.sqlite.authority._local:validate_lineage`
fn validate_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let receipt = locals.take("receipt");
        let validate_local_lineage = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:validate_local_lineage")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &validate_local_lineage,
                        "__call__",
                        Args::new([conn.clone(), receipt.clone()]),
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
        "persistence.sqlite.authority._local:commit_local_session",
        commit_local_session
    ),
    code!(
        "persistence.sqlite.authority._local:commit_local_session.<locals>.write",
        commit_local_session_write
    ),
    code!("persistence.sqlite.authority._local:_row_cwd", row_cwd),
    code!(
        "persistence.sqlite.authority._local:_row_project_id",
        row_project_id
    ),
    code!(
        "persistence.sqlite.authority._local:release_handed_off_receipts",
        release_handed_off_receipts
    ),
    code!(
        "persistence.sqlite.authority._local:release_handed_off_receipts.<locals>.write",
        release_handed_off_receipts_write
    ),
    code!(
        "persistence.sqlite.authority._local:local_receipt",
        local_receipt
    ),
    code!(
        "persistence.sqlite.authority._local:binding_record",
        binding_record
    ),
    code!("persistence.sqlite.authority._local:receipt_of", receipt_of),
    code!(
        "persistence.sqlite.authority._local:legacy_adoption_scan",
        legacy_adoption_scan
    ),
    code!(
        "persistence.sqlite.authority._local:handoff_head",
        handoff_head
    ),
    code!(
        "persistence.sqlite.authority._local:local_receipt_ids",
        local_receipt_ids
    ),
    code!(
        "persistence.sqlite.authority._local:end_idle_local_session",
        end_idle_local_session
    ),
    code!(
        "persistence.sqlite.authority._local:end_idle_local_session.<locals>.write",
        end_idle_local_session_write
    ),
    code!(
        "persistence.sqlite.authority._local:local_physical_target",
        local_physical_target
    ),
    code!(
        "persistence.sqlite.authority._local:_untracked_steps",
        untracked_steps
    ),
    code!(
        "persistence.sqlite.authority._local:_untracked_steps.<locals>.<lambda>",
        untracked_steps_lambda
    ),
    code!(
        "persistence.sqlite.authority._local:adoptable_compression",
        adoptable_compression
    ),
    code!(
        "persistence.sqlite.authority._local:compression_adoptable",
        compression_adoptable
    ),
    code!(
        "persistence.sqlite.authority._local:with_adopted_compression",
        with_adopted_compression
    ),
    code!("persistence.sqlite.authority._local:restorable", restorable),
    code!(
        "persistence.sqlite.authority._local:adopt_untracked_compression",
        adopt_untracked_compression
    ),
    code!(
        "persistence.sqlite.authority._local:adopt_untracked_compression.<locals>.write",
        adopt_untracked_compression_write
    ),
    code!(
        "persistence.sqlite.authority._local:reset_local_target",
        reset_local_target
    ),
    code!(
        "persistence.sqlite.authority._local:reset_local_target.<locals>.write",
        reset_local_target_write
    ),
    code!(
        "persistence.sqlite.authority._local:unused_session",
        unused_session
    ),
    code!(
        "persistence.sqlite.authority._local:target_has_history",
        target_has_history
    ),
    code!(
        "persistence.sqlite.authority._local:local_session_ids",
        local_session_ids
    ),
    code!(
        "persistence.sqlite.authority._local:acp_candidate_ids",
        acp_candidate_ids
    ),
    code!(
        "persistence.sqlite.authority._local:local_lineages",
        local_lineages
    ),
    code!(
        "persistence.sqlite.authority._local:binding_marks",
        binding_marks
    ),
    code!(
        "persistence.sqlite.authority._local:lineage_owner",
        lineage_owner
    ),
    code!(
        "persistence.sqlite.authority._local:conversation_ids",
        conversation_ids
    ),
    code!(
        "persistence.sqlite.authority._local:validate_lineage",
        validate_lineage
    ),
];
