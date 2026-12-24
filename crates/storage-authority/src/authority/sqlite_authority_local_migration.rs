//! `persistence.sqlite.authority._local_migration` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._local_migration:bind_legacy_target`
fn bind_legacy_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let receipt = locals.take("receipt");
        let owner = locals.take("owner");
        let target = item(world, &receipt, &text("legacy_session_id")).await?;
        if !equal(
            world,
            &target,
            &item(world, &receipt, &text("session_id")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local_migration:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([target.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._local_migration:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        let own_profile_name = world
            .look_up("persistence.sqlite.conversation._store.sessions:_own_profile_name")
            .await?;
        call(
            world,
            "persistence.sqlite.authority._local_migration:validate_legacy_row",
            Args::new([
                world
                    .call(&own_profile_name, "__call__", Args::new([holder.clone()]))
                    .await?,
                call(world, "builtins:dict", Args::new([row.clone()])).await?,
            ])
            .with(
                "subject",
                item(world, &receipt, &text("principal_id")).await?,
            )
            .with("rule", owner.clone()),
        )
        .await?;
        let binding_prefix = world
            .look_up("persistence.sqlite.authority._binding_history:BINDING_PREFIX")
            .await?;
        let imported = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(world, Op::Add, &binding_prefix, &target).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if world.is_true(&imported).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._local_migration:binding_names",
                        Args::new([
                            item(world, &imported, &Val::Int(0)).await?,
                            item(world, &receipt, &text("principal_id")).await?,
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
                    "persistence.sqlite.authority._local_migration:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let chain_step_sql = world
            .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL")
            .await?;
        if !world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([chain_step_sql.clone(), Val::tuple([target.clone()])]),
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
                    "persistence.sqlite.authority._local_migration:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let require_idle = world
            .look_up("persistence.sqlite.authority._runtime_guards:require_idle")
            .await?;
        world
            .call(
                &require_idle,
                "__call__",
                Args::new([holder.clone(), conn.clone(), list(vec![target.clone()])]),
            )
            .await?;
        let session_turn_lease_key_on_conn = world.look_up("persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn").await?;
        let root = world
            .call(
                &session_turn_lease_key_on_conn,
                "__call__",
                Args::new([holder.clone(), conn.clone(), target.clone()]),
            )
            .await?;
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_turn_leases WHERE conversation_id=? AND expires_at>?"), Val::tuple([root.clone(), call(world, "time:time", Args::default()).await?])])).await?, "fetchone", Args::default()).await?).await? {
return Err(raised(world, &call(world, "persistence.sqlite.authority._local_migration:AuthorityRefusal", Args::new([text("runtime_coordination_required")])).await?).await);
}
        let legacy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local_migration:LEGACY_PREFIX")
            .await?;
        let key = op(world, Op::Add, &legacy_prefix, &target).await?;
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
                                    Val::tuple([key.clone()]),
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
                    "persistence.sqlite.authority._local_migration:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let source = item(
            world,
            &item(world, &receipt, &text("entry")).await?,
            &text("origin"),
        )
        .await?;
        let label = if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority._local_migration:client_history_row",
                    Args::new([
                        call(world, "builtins:dict", Args::new([row.clone()])).await?,
                        owner.clone(),
                    ]),
                )
                .await?,
            )
            .await?
        {
            text("desktop")
        } else {
            item(world, &row, &text("source")).await?
        };
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET source=?,session_key=?,chat_id=?,user_id=?,chat_type=?,origin_json=? WHERE id=?"), Val::tuple([label.clone(), item(world, &receipt, &text("route")).await?, item(world, &receipt, &text("session_id")).await?, item(world, &receipt, &text("principal_id")).await?, text("dm"), call(world, "persistence.sqlite.authority._local_migration:_json", Args::new([source.clone()])).await?, target.clone()])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([
                        key.clone(),
                        call(
                            world,
                            "persistence.sqlite.authority._local_migration:_json",
                            Args::new([{
                                let new_1 = NewDict::default();
                                new_1.put(
                                    text("session_id"),
                                    item(world, &receipt, &text("session_id")).await?,
                                );
                                new_1.put(
                                    text("profile_id"),
                                    item(world, &receipt, &text("profile_id")).await?,
                                );
                                new_1.put(
                                    text("principal_id"),
                                    item(world, &receipt, &text("principal_id")).await?,
                                );
                                new_1.put(text("legacy_session_id"), target.clone());
                                new_1.done()
                            }]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.authority._local_migration:bind_legacy_target",
    bind_legacy_target
)];
