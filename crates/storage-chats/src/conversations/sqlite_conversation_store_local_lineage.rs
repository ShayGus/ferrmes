//! `persistence.sqlite.conversation._store.local_lineage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.local_lineage:validate_local_lineage`
fn validate_local_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let receipt = locals.take("receipt");
        let chain_step_sql = world
            .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL")
            .await?;
        let local_session_id = world
            .look_up("persistence.authority.bindings:local_session_id")
            .await?;
        if (!contains(world, &receipt, &text("legacy_session_id")).await?)
            && (!equal(
                world,
                &item(world, &receipt, &text("session_id")).await?,
                &world
                    .call(
                        &local_session_id,
                        "__call__",
                        Args::new([
                            item(world, &receipt, &text("profile_id")).await?,
                            item(world, &receipt, &text("principal_id")).await?,
                            item(world, &receipt, &text("request_id")).await?,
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
                    "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let legacy_lineage_root = world
            .look_up("persistence.sqlite.conversation._store.local_migration:legacy_lineage_root")
            .await?;
        let root = world
            .call(
                &legacy_lineage_root,
                "__call__",
                Args::new([conn.clone(), receipt.clone()]),
            )
            .await?;
        let lineage = world
            .call(
                &receipt,
                "get",
                Args::new([text("lineage"), list(vec![root.clone()])]),
            )
            .await?;
        if !(world
            .is_instance(&lineage, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&lineage).await?
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(world, "builtins:set", Args::new([lineage.clone()])).await?]),
                )
                .await?,
                &call(world, "builtins:len", Args::new([lineage.clone()])).await?,
            )
            .await?)
            || (!equal(world, &item(world, &lineage, &Val::Int(0)).await?, &root).await?)
            || (!equal(
                world,
                &item(world, &lineage, &Val::Int(-1)).await?,
                &item(
                    world,
                    &item(world, &receipt, &text("entry")).await?,
                    &text("session_id"),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let mut valid = Val::None;
        let mut tip = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "itertools:pairwise", Args::new([lineage.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let parent_id = part_3;
            let child_id = part_4;
            let parent = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT end_reason FROM sessions WHERE id=?"),
                                Val::tuple([parent_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            let child = world.call(&world.call(&conn, "execute", Args::new([text("SELECT parent_session_id,model_config FROM sessions WHERE id=?"), Val::tuple([child_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if parent.is_none()
                || child.is_none()
                || (!equal(
                    world,
                    &item(world, &child, &text("parent_session_id")).await?,
                    &parent_id,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                        Args::new([text("storage_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            if equal(
                world,
                &item(world, &parent, &text("end_reason")).await?,
                &text("session_reset"),
            )
            .await?
            {
                valid = Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "json:loads",
                                    Args::new([{
                                        let first_5 =
                                            item(world, &child, &text("model_config")).await?;
                                        if world.is_true(&first_5).await? {
                                            first_5
                                        } else {
                                            text("{}")
                                        }
                                    }]),
                                )
                                .await?,
                                "get",
                                Args::new([text("_reset_from")]),
                            )
                            .await?,
                        &parent_id,
                    )
                    .await?,
                );
            } else {
                tip = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    chain_step_sql.clone(),
                                    Val::tuple([parent_id.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                valid = Val::Bool(
                    (equal(
                        world,
                        &item(world, &parent, &text("end_reason")).await?,
                        &text("compression"),
                    )
                    .await?)
                        && !tip.is_none()
                        && (equal(world, &item(world, &tip, &text("id")).await?, &child_id)
                            .await?),
                );
            }
            if !world.is_true(&valid).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                        Args::new([text("storage_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            chain_step_sql.clone(),
                            Val::tuple([item(world, &lineage, &Val::Int(-1)).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        item(world, &lineage, &Val::Int(-1)).await
    })
}

/// `persistence.sqlite.conversation._store.local_lineage:_routed_entry`
fn routed_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let route = locals.take("route");
        let tip = locals.take("tip");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT entry_json FROM gateway_routing WHERE scope='' AND session_key=?"), Val::tuple([route.clone()])])).await?, "fetchone", Args::default()).await?;
        let routed = if world.is_true(&row).await? {
            call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        };
        Ok(
            if !routed.is_none()
                && (equal(
                    world,
                    &item(world, &routed, &text("session_id")).await?,
                    &tip,
                )
                .await?)
            {
                routed.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.local_lineage:_commit_local_target`
fn commit_local_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let receipt = locals.take("receipt");
        let routed = locals.take("routed");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text(
                        "UPDATE gateway_routing SET entry_json=? WHERE scope='' AND session_key=?",
                    ),
                    Val::tuple([
                        call(
                            world,
                            "persistence.sqlite.conversation._store.local_lineage:_json",
                            Args::new([routed.clone()]),
                        )
                        .await?,
                        item(world, &receipt, &text("route")).await?,
                    ]),
                ]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE state_meta SET value=? WHERE key=?"), Val::tuple([call(world, "persistence.sqlite.conversation._store.local_lineage:_json", Args::new([receipt.clone()])).await?, op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.local_lineage:POLICY_PREFIX").await?, &item(world, &receipt, &text("session_id")).await?).await?])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    Val::tuple([item(world, &receipt, &text("session_id")).await?]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.local_lineage:advance_local_target`
fn advance_local_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_session_id = locals.take("parent_session_id");
        let child_session_id = locals.take("child_session_id");
        let entry = locals.take("entry");
        let parent = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([parent_session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let logical_id = if world.is_true(&parent).await? {
            item(world, &parent, &text("chat_id")).await?
        } else {
            Val::None
        };
        if !world.is_true(&logical_id).await? {
            return Ok(Val::None);
        }
        let key = op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.conversation._store.local_lineage:POLICY_PREFIX")
                .await?,
            &logical_id,
        )
        .await?;
        let raw = world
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
        if raw.is_none() {
            let legacy_prefix = world
                .look_up("persistence.sqlite.conversation._store.local_migration:LEGACY_PREFIX")
                .await?;
            let legacy = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM state_meta WHERE key=?"),
                                Val::tuple(
                                    [op(world, Op::Add, &legacy_prefix, &logical_id).await?],
                                ),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&logical_id, "startswith", Args::new([text("local-")]))
                        .await?,
                )
                .await?
                || world.is_true(&legacy).await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                        Args::new([text("storage_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        let mut receipt = Val::None;
        let mut candidate = Val::None;
        let mut done_1 = block(async {
            receipt = call(
                world,
                "json:loads",
                Args::new([item(world, &raw, &Val::Int(0)).await?]),
            )
            .await?;
            if (!equal(
                world,
                &item(world, &receipt, &text("session_id")).await?,
                &logical_id,
            )
            .await?)
                || (!equal(
                    world,
                    &item(
                        world,
                        &item(world, &receipt, &text("entry")).await?,
                        &text("session_id"),
                    )
                    .await?,
                    &parent_session_id,
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &receipt, &text("principal_id")).await?,
                    &item(world, &parent, &text("user_id")).await?,
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &receipt, &text("route")).await?,
                    &item(world, &parent, &text("session_key")).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                        Args::new([text("storage_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            let routed = call(
                world,
                "persistence.sqlite.conversation._store.local_lineage:_routed_entry",
                Args::new([
                    conn.clone(),
                    item(world, &receipt, &text("route")).await?,
                    parent_session_id.clone(),
                ]),
            )
            .await?;
            if routed.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            candidate = call(
                world,
                "builtins:dict",
                Args::new([{
                    let first_2 = entry.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        routed.clone()
                    }
                }])
                .with("session_id", child_session_id.clone()),
            )
            .await?;
            put_item(world, &receipt, &text("entry"), candidate.clone()).await?;
            put_item(
                world,
                &receipt,
                &text("lineage"),
                list({
                    let mut all_3 = Vec::new();
                    all_3.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &receipt,
                                        "get",
                                        Args::new([
                                            text("lineage"),
                                            list(vec![logical_id.clone()]),
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_3.push(child_session_id.clone());
                    all_3
                }),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.conversation._store.local_lineage:validate_local_lineage",
                Args::new([conn.clone(), receipt.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
if world.is_instance(&exc, &world.look_up("persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal").await?).await? {
return Err(error_4.clone());
}
return Err(raised_from(world, &call(world, "persistence.sqlite.conversation._store.local_lineage:AuthorityRefusal", Args::new([text("storage_unavailable")])).await?, &exc).await);
}).await;
            }
        }
        done_1?;
        call(
            world,
            "persistence.sqlite.conversation._store.local_lineage:_commit_local_target",
            Args::new([conn.clone(), receipt.clone(), candidate.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.local_lineage:validate_local_lineage",
        validate_local_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.local_lineage:_routed_entry",
        routed_entry
    ),
    code!(
        "persistence.sqlite.conversation._store.local_lineage:_commit_local_target",
        commit_local_target
    ),
    code!(
        "persistence.sqlite.conversation._store.local_lineage:advance_local_target",
        advance_local_target
    ),
];
