//! `hermes_cli.projects_db` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.projects_db:shared_projects_root`
fn shared_projects_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let base = if !home.is_none() {
            call(
                world,
                "hermes_cli.projects_db:Path",
                Args::new([home.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.projects_db:get_hermes_home",
                Args::default(),
            )
            .await?
        };
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.projects_db:profile_layout_root",
                Args::new([base.clone()]),
            )
            .await?,
            {
                let first_1 = call(
                    world,
                    "hermes_cli.projects_db:profile_layout_name",
                    Args::new([base.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("default")
                }
            },
        ]))
    })
}

/// `hermes_cli.projects_db:current_profile`
fn current_profile(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        item(
            world,
            &call(
                world,
                "hermes_cli.projects_db:shared_projects_root",
                Args::default(),
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `hermes_cli.projects_db:_profile_name`
fn profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        Ok(if world.is_true(&profile).await? {
            world
                .call(
                    &world.look_up("hermes_cli.projects_db:profiles").await?,
                    "normalize_profile_name",
                    Args::new([profile.clone()]),
                )
                .await?
        } else {
            call(
                world,
                "hermes_cli.projects_db:current_profile",
                Args::default(),
            )
            .await?
        })
    })
}

/// `hermes_cli.projects_db:_table_exists`
fn table_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let name = locals.take("name");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text(
                                    "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?",
                                ),
                                Val::tuple([name.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.projects_db:_legacy_value`
fn legacy_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let key = locals.take("key");
        let default = locals.take("default");
        Ok(
            if contains(
                world,
                &world.call(&row, "keys", Args::default()).await?,
                &key,
            )
            .await?
            {
                item(world, &row, &key).await?
            } else {
                default.clone()
            },
        )
    })
}

/// `hermes_cli.projects_db:_migration_signature`
fn migration_signature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = world.call(&path, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&st, "st_mtime_ns").await?, ' ', "").await?;
            shown_3.push_str(":");
            shown_3 += &shown(world, &world.get(&st, "st_size").await?, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.projects_db:_backfill_legacy_rows`
fn backfill_legacy_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let unattached = Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM projects p WHERE NOT EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id) LIMIT 1")])).await?, "fetchone", Args::default()).await?.is_none());
        let active = call(
            world,
            "hermes_cli.projects_db:_get_meta",
            Args::new([
                conn.clone(),
                world
                    .look_up("hermes_cli.projects_db:_ACTIVE_META_KEY")
                    .await?,
            ]),
        )
        .await?;
        let needs_active = call(world, "builtins:bool", Args::new([{ let first_2 = active.clone();
if world.is_true(&first_2).await? { { let first_1 = Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM projects WHERE id = ?"), Val::tuple([active.clone()])])).await?, "fetchone", Args::default()).await?.is_none());
if world.is_true(&first_1).await? { Val::Bool(world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM project_active_by_profile WHERE profile = 'default'")])).await?, "fetchone", Args::default()).await?.is_none()) } else { first_1 } } } else { first_2 } }])).await?;
        if !world.is_true(&unattached).await? && !world.is_true(&needs_active).await? {
            return Ok(Val::None);
        }
        let scope_3 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
if world.is_true(&unattached).await? {
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_agents (project_id, profile, added_at) SELECT p.id, 'default', p.created_at FROM projects p WHERE NOT EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id)")])).await?;
}
if world.is_true(&needs_active).await? {
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_active_by_profile (profile, project_id) VALUES ('default', ?)"), Val::tuple([active.clone()])])).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:_migration_slug`
fn migration_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let slug = locals.take("slug");
        let profile = locals.take("profile");
        let candidate = {
            let first_1 = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = slug.clone();
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("project")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("project")
            }
        };
        if world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM projects WHERE slug = ?"),
                            Val::tuple([candidate.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            return Ok(candidate.clone());
        }
        let suffixed = world
            .call(
                &{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &candidate,
                                    &slice(
                                        world,
                                        Val::None,
                                        op(
                                            world,
                                            Op::Sub,
                                            &op(
                                                world,
                                                Op::Sub,
                                                &Val::Int(64),
                                                &call(
                                                    world,
                                                    "builtins:len",
                                                    Args::new([profile.clone()]),
                                                )
                                                .await?,
                                            )
                                            .await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                "rstrip",
                                Args::new([text("-_")]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("-");
                    shown_3 += &shown(world, &profile, ' ', "").await?;
                    Val::from(shown_3)
                },
                "strip",
                Args::new([text("-_")]),
            )
            .await?;
        call(
            world,
            "hermes_cli.projects_db:_unique_slug",
            Args::new([conn.clone(), {
                let first_5 = suffixed.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("project-");
                        shown_4 += &shown(world, &profile, ' ', "").await?;
                        Val::from(shown_4)
                    }
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.projects_db:_import_legacy_profile`
fn import_legacy_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let legacy = locals.take("legacy");
        let profile = locals.take("profile");
        let signature = locals.take("signature");
        let mut legacy_conn = Val::None;
        let mut done_1 = block(async {
            legacy_conn = call(
                world,
                "sqlite3:connect",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &world
                            .call(
                                &world.call(&legacy, "resolve", Args::default()).await?,
                                "as_uri",
                                Args::default(),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("?mode=ro");
                    Val::from(shown_2)
                }])
                .with("uri", Val::Bool(true))
                .with("timeout", Val::Float(2.0)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.look_up("sqlite3:Error").await?).await? {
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
        world
            .set(
                &legacy_conn,
                "row_factory",
                world.look_up("sqlite3:Row").await?,
            )
            .await?;
        let mut projects = Val::None;
        let mut folders = Val::None;
        let mut repos = Val::None;
        let mut active = Val::None;
        let mut row = Val::None;
        let mut done_4 = block(async {
if !(world.is_true(&call(world, "hermes_cli.projects_db:_table_exists", Args::new([legacy_conn.clone(), text("projects")])).await?).await?) {
return Ok(Flow::Return(Val::None));
}
projects = world.call(&world.call(&legacy_conn, "execute", Args::new([text("SELECT * FROM projects")])).await?, "fetchall", Args::default()).await?;
folders = if world.is_true(&call(world, "hermes_cli.projects_db:_table_exists", Args::new([legacy_conn.clone(), text("project_folders")])).await?).await? { world.call(&world.call(&legacy_conn, "execute", Args::new([text("SELECT * FROM project_folders")])).await?, "fetchall", Args::default()).await? } else { list(vec![]) };
repos = if world.is_true(&call(world, "hermes_cli.projects_db:_table_exists", Args::new([legacy_conn.clone(), text("discovered_repos")])).await?).await? { world.call(&world.call(&legacy_conn, "execute", Args::new([text("SELECT * FROM discovered_repos")])).await?, "fetchall", Args::default()).await? } else { list(vec![]) };
active = if world.is_true(&call(world, "hermes_cli.projects_db:_table_exists", Args::new([legacy_conn.clone(), text("project_meta")])).await?).await? { call(world, "hermes_cli.projects_db:_get_meta", Args::new([legacy_conn.clone(), world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?])).await? } else { Val::None };
if !world.is_true(&active).await? && world.is_true(&call(world, "hermes_cli.projects_db:_table_exists", Args::new([legacy_conn.clone(), text("project_active_by_profile")])).await?).await? {
row = world.call(&world.call(&legacy_conn, "execute", Args::new([text("SELECT project_id FROM project_active_by_profile WHERE profile = ?"), Val::tuple([profile.clone()])])).await?, "fetchone", Args::default()).await?;
active = if world.is_true(&row).await? { item(world, &row, &Val::Int(0)).await? } else { Val::None };
}
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.look_up("sqlite3:Error").await?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        block(async {
            world.call(&legacy_conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let key = {
            let mut shown_7 = String::new();
            shown_7.push_str("migrated_profile:");
            shown_7 += &shown(world, &profile, ' ', "").await?;
            Val::from(shown_7)
        };
        let now = call(world, "hermes_cli.projects_db:_now", Args::default()).await?;
        let imported = call(world, "builtins:set", Args::default()).await?;
        let scope_8 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
if equal(world, &call(world, "hermes_cli.projects_db:_get_meta", Args::new([conn.clone(), key.clone()])).await?, &signature).await? {
return Ok(Flow::Return(Val::None));
}
let mut pid = Val::None;
let mut each_10 = Each::of(world, &projects).await?;
while let Some(thing_11) = each_10.next(world).await? {
row = thing_11;
pid = call(world, "builtins:str", Args::new([item(world, &row, &text("id")).await?])).await?;
world.call(&imported, "add", Args::new([pid.clone()])).await?;
if world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM projects WHERE id = ?"), Val::tuple([pid.clone()])])).await?, "fetchone", Args::default()).await?.is_none() {
world.call(&conn, "execute", Args::new([text("INSERT INTO projects (id, slug, name, description, icon, color, board_slug, primary_path, created_at, archived) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"), Val::tuple([pid.clone(), call(world, "hermes_cli.projects_db:_migration_slug", Args::new([conn.clone(), call(world, "builtins:str", Args::new([{ let first_12 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("slug")])).await?;
if world.is_true(&first_12).await? { first_12 } else { text("project") } }])).await?, profile.clone()])).await?, { let first_13 = item(world, &row, &text("name")).await?;
if world.is_true(&first_13).await? { first_13 } else { pid.clone() } }, call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("description")])).await?, call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("icon")])).await?, call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("color")])).await?, call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("board_slug")])).await?, call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("primary_path")])).await?, call(world, "builtins:int", Args::new([{ let first_14 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("created_at")])).await?;
if world.is_true(&first_14).await? { first_14 } else { now.clone() } }])).await?, call(world, "builtins:int", Args::new([{ let first_15 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("archived")])).await?;
if world.is_true(&first_15).await? { first_15 } else { Val::Int(0) } }])).await?])])).await?;
}
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_agents (project_id, profile, added_at) VALUES (?, ?, ?)"), Val::tuple([pid.clone(), profile.clone(), call(world, "builtins:int", Args::new([{ let first_16 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([row.clone(), text("created_at")])).await?;
if world.is_true(&first_16).await? { first_16 } else { now.clone() } }])).await?])])).await?;
}
let mut each_17 = Each::of(world, &folders).await?;
while let Some(thing_18) = each_17.next(world).await? {
let folder = thing_18;
pid = call(world, "builtins:str", Args::new([item(world, &folder, &text("project_id")).await?])).await?;
if contains(world, &imported, &pid).await? {
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_folders (project_id, path, label, is_primary, added_at) VALUES (?, ?, ?, ?, ?)"), Val::tuple([pid.clone(), item(world, &folder, &text("path")).await?, call(world, "hermes_cli.projects_db:_legacy_value", Args::new([folder.clone(), text("label")])).await?, call(world, "builtins:int", Args::new([{ let first_19 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([folder.clone(), text("is_primary")])).await?;
if world.is_true(&first_19).await? { first_19 } else { Val::Int(0) } }])).await?, call(world, "builtins:int", Args::new([{ let first_20 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([folder.clone(), text("added_at")])).await?;
if world.is_true(&first_20).await? { first_20 } else { now.clone() } }])).await?])])).await?;
}
}
let mut each_21 = Each::of(world, &repos).await?;
while let Some(thing_22) = each_21.next(world).await? {
let repo = thing_22;
let root = call(world, "builtins:str", Args::new([{ let first_23 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([repo.clone(), text("root")])).await?;
if world.is_true(&first_23).await? { first_23 } else { text("") } }])).await?;
if world.is_true(&root).await? {
world.call(&conn, "execute", Args::new([text("INSERT INTO profile_repos (profile, root, label, last_seen) VALUES (?, ?, ?, ?) ON CONFLICT(profile, root) DO UPDATE SET label = excluded.label, last_seen = excluded.last_seen"), Val::tuple([profile.clone(), root.clone(), call(world, "hermes_cli.projects_db:_legacy_value", Args::new([repo.clone(), text("label")])).await?, call(world, "builtins:int", Args::new([{ let first_24 = call(world, "hermes_cli.projects_db:_legacy_value", Args::new([repo.clone(), text("last_seen")])).await?;
if world.is_true(&first_24).await? { first_24 } else { now.clone() } }])).await?])])).await?;
}
}
if world.is_true(&active).await? && (contains(world, &imported, &call(world, "builtins:str", Args::new([active.clone()])).await?).await?) && !(world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM project_active_by_profile WHERE profile = ?"), Val::tuple([profile.clone()])])).await?, "fetchone", Args::default()).await?).await?) {
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_active_by_profile (profile, project_id) VALUES (?, ?)"), Val::tuple([profile.clone(), active.clone()])])).await?;
}
call(world, "hermes_cli.projects_db:_upsert_meta_locked", Args::new([conn.clone(), key.clone(), signature.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:_maybe_migrate_profile`
fn maybe_migrate_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let host_root = locals.take("host_root");
        let profile = locals.take("profile");
        if equal(world, &profile, &text("default")).await? {
            return Ok(Val::None);
        }
        let legacy = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(world, Op::Div, &host_root, &text("profiles")).await?,
                &profile,
            )
            .await?,
            &text("projects.db"),
        )
        .await?;
        let signature = call(
            world,
            "hermes_cli.projects_db:_migration_signature",
            Args::new([legacy.clone()]),
        )
        .await?;
        if signature.is_none() {
            return Ok(Val::None);
        }
        if equal(
            world,
            &call(
                world,
                "hermes_cli.projects_db:_get_meta",
                Args::new([conn.clone(), {
                    let mut shown_1 = String::new();
                    shown_1.push_str("migrated_profile:");
                    shown_1 += &shown(world, &profile, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
            &signature,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.projects_db:_import_legacy_profile",
            Args::new([
                conn.clone(),
                legacy.clone(),
                profile.clone(),
                signature.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:_slugify`
fn slugify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let s = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("[^a-z0-9]+"),
                        text("-"),
                        world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_1 = name.clone();
                                                if world.is_true(&first_1).await? {
                                                    first_1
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
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
                "strip",
                Args::new([text("-_")]),
            )
            .await?;
        Ok({
            let first_2 = world
                .call(
                    &item(
                        world,
                        &s,
                        &slice(world, Val::None, Val::Int(64), Val::None).await?,
                    )
                    .await?,
                    "strip",
                    Args::new([text("-_")]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("project")
            }
        })
    })
}

/// `hermes_cli.projects_db:normalize_slug`
fn normalize_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let s = if !slug.is_none() {
            world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([slug.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        if !world.is_true(&s).await? {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.projects_db:_SLUG_RE").await?,
                        "match",
                        Args::new([s.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("invalid project slug ");
shown_1 += &shown(world, &slug, 'r', "").await?;
shown_1.push_str(": must be 1-64 chars, lowercase alphanumerics / hyphens / underscores, not starting with '-' or '_'");
Val::from(shown_1) }])).await?).await);
        }
        Ok(s.clone())
    })
}

/// `hermes_cli.projects_db:_now`
fn now(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await
    })
}

/// `hermes_cli.projects_db:_normalize_path`
fn normalize_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let p = call(
            world,
            "posixpath:abspath",
            Args::new([call(
                world,
                "posixpath:expanduser",
                Args::new([world
                    .call(
                        &call(world, "builtins:str", Args::new([path.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await?;
        Ok({
            let first_1 = world.call(&p, "rstrip", Args::new([text("/\\")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                p.clone()
            }
        })
    })
}

/// `hermes_cli.projects_db:connect`
fn connect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let profile = locals.take("profile");
        let migrate = locals.shared("migrate");
        let mut path = Val::None;
        let host_root = Shared::of(Val::None);
        if !db_path.is_none() {
            path = call(
                world,
                "hermes_cli.projects_db:Path",
                Args::new([db_path.clone()]),
            )
            .await?;
            host_root.set(world.get(&path, "parent").await?);
        } else {
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.projects_db:shared_projects_root",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            host_root.set(part_1);
            let _unused = part_2;
            path = op(world, Op::Div, &host_root.get(), &text("projects.db")).await?;
        }
        let active_profile = Shared::of(if !profile.is_none() {
            call(
                world,
                "hermes_cli.projects_db:_profile_name",
                Args::new([profile.clone()]),
            )
            .await?
        } else {
            if !db_path.is_none() {
                text("default")
            } else {
                call(
                    world,
                    "hermes_cli.projects_db:current_profile",
                    Args::default(),
                )
                .await?
            }
        });
        let resolved = Shared::of(
            call(
                world,
                "builtins:str",
                Args::new([world.call(&path, "resolve", Args::default()).await?]),
            )
            .await?,
        );
        let initialize = world.closure(
            "hermes_cli.projects_db:connect.<locals>._initialize",
            &[],
            connect_initialize,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("active_profile", &active_profile),
                ("host_root", &host_root),
                ("migrate", &migrate),
                ("resolved", &resolved),
            ],
        );
        call(
            world,
            "hermes_cli.projects_db:open_db",
            Args::new([path.clone()])
                .with("db_label", text("projects.db"))
                .with("foreign_keys", Val::Bool(true))
                .with("initialize", initialize.clone()),
        )
        .await
    })
}

/// `hermes_cli.projects_db:connect.<locals>._initialize`
fn connect_initialize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let active_profile = locals.shared("active_profile");
        let host_root = locals.shared("host_root");
        let migrate = locals.shared("migrate");
        let resolved = locals.shared("resolved");
        if !contains(
            world,
            &world
                .look_up("hermes_cli.projects_db:_INITIALIZED_PATHS")
                .await?,
            &resolved.get(),
        )
        .await?
        {
            world
                .call(
                    &conn,
                    "executescript",
                    Args::new([world.look_up("hermes_cli.projects_db:SCHEMA_SQL").await?]),
                )
                .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.projects_db:_table_exists",
                        Args::new([conn.clone(), text("discovered_repos")]),
                    )
                    .await?,
                )
                .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.projects_db:_get_meta",
                            Args::new([conn.clone(), text("repos_imported")]),
                        )
                        .await?,
                    )
                    .await?)
            {
                let scope_1 = call(
                    world,
                    "hermes_cli.projects_db:write_txn",
                    Args::new([conn.clone()]),
                )
                .await?;
                enter(world, &scope_1).await?;
                let done_2 = block(async {
if !(world.is_true(&call(world, "hermes_cli.projects_db:_get_meta", Args::new([conn.clone(), text("repos_imported")])).await?).await?) {
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO profile_repos SELECT 'default', root, label, last_seen FROM discovered_repos")])).await?;
call(world, "hermes_cli.projects_db:_upsert_meta_locked", Args::new([conn.clone(), text("repos_imported"), text("1")])).await?;
}
Ok(Flow::Next)
}).await;
                leave(world, &scope_1, done_2).await?;
            }
            let cols = set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("PRAGMA table_info(projects)")]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(item(world, &row, &text("name")).await?);
                }
                all_3
            })
            .await?;
            let mut each_6 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.projects_db:_OPTIONAL_PROJECT_COLUMNS")
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let col = thing_7;
                if !contains(world, &cols, &col).await? {
                    call(
                        world,
                        "hermes_cli.projects_db:_add_column_if_missing",
                        Args::new([conn.clone(), text("projects"), col.clone(), {
                            let mut shown_8 = String::new();
                            shown_8 += &shown(world, &col, ' ', "").await?;
                            shown_8.push_str(" TEXT");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
                }
            }
            world
                .call(
                    &world
                        .look_up("hermes_cli.projects_db:_INITIALIZED_PATHS")
                        .await?,
                    "add",
                    Args::new([resolved.get()]),
                )
                .await?;
        }
        call(
            world,
            "hermes_cli.projects_db:_backfill_legacy_rows",
            Args::new([conn.clone()]),
        )
        .await?;
        if world.is_true(&migrate.get()).await? {
            call(
                world,
                "hermes_cli.projects_db:_maybe_migrate_profile",
                Args::new([conn.clone(), host_root.get(), active_profile.get()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:connect_closing`
fn connect_closing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let profile = locals.take("profile");
        let migrate = locals.take("migrate");
        let conn = call(
            world,
            "hermes_cli.projects_db:connect",
            Args::default()
                .with("db_path", db_path.clone())
                .with("profile", profile.clone())
                .with("migrate", migrate.clone()),
        )
        .await?;
        let done_1 = block(async {
            locals.give(conn.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world.call(&conn, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:ProjectFolder.to_dict`
fn project_folder_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("path"), world.get(&this, "path").await?);
            new_1.put(text("label"), world.get(&this, "label").await?);
            new_1.put(
                text("is_primary"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "is_primary").await?]),
                )
                .await?,
            );
            new_1.put(text("added_at"), world.get(&this, "added_at").await?);
            new_1.done()
        })
    })
}

/// `hermes_cli.projects_db:Project.to_dict`
fn project_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let d = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple({
                    let mut all_4 = Vec::new();
                    all_4.push(text("id"));
                    all_4.push(text("slug"));
                    all_4.push(text("name"));
                    all_4.extend(
                        world
                            .items(
                                &world
                                    .look_up("hermes_cli.projects_db:_OPTIONAL_ROW_FIELDS")
                                    .await?,
                            )
                            .await?,
                    );
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k = thing_3;
                new_1.put(
                    k.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), k.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        };
        Ok({
            let new_5 = NewDict::default();
            new_5.all(&d, world).await?;
            new_5.put(
                text("archived"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "archived").await?]),
                )
                .await?,
            );
            new_5.put(text("created_at"), world.get(&this, "created_at").await?);
            new_5.put(
                text("folders"),
                list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &world.get(&this, "folders").await?).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let f = thing_8;
                        all_6.push(world.call(&f, "to_dict", Args::default()).await?);
                    }
                    all_6
                }),
            );
            new_5.put(
                text("agents"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "agents").await?]),
                )
                .await?,
            );
            new_5.done()
        })
    })
}

/// `hermes_cli.projects_db:_project_agents`
fn project_agents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT profile FROM project_agents WHERE project_id = ? ORDER BY profile ASC"), Val::tuple([project_id.clone()])])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &text("profile")).await?);
            }
            all_1
        }))
    })
}

/// `hermes_cli.projects_db:_load_project`
fn load_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let keys = world.call(&row, "keys", Args::default()).await?;
        let folders = world.call(&world.call(&conn, "execute", Args::new([text("SELECT path, label, is_primary, added_at FROM project_folders WHERE project_id = ? ORDER BY is_primary DESC, added_at ASC"), Val::tuple([item(world, &row, &text("id")).await?])])).await?, "fetchall", Args::default()).await?;
        call(
            world,
            "hermes_cli.projects_db:Project",
            Args::default()
                .with("id", item(world, &row, &text("id")).await?)
                .with("slug", item(world, &row, &text("slug")).await?)
                .with("name", item(world, &row, &text("name")).await?)
                .with("created_at", item(world, &row, &text("created_at")).await?)
                .with(
                    "archived",
                    if contains(world, &keys, &text("archived")).await? {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([item(world, &row, &text("archived")).await?]),
                        )
                        .await?
                    } else {
                        Val::Bool(false)
                    },
                )
                .with(
                    "folders",
                    list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &folders).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let r = thing_3;
                            all_1.push(
                                call(
                                    world,
                                    "hermes_cli.projects_db:ProjectFolder",
                                    Args::new([
                                        item(world, &r, &text("path")).await?,
                                        item(world, &r, &text("label")).await?,
                                        call(
                                            world,
                                            "builtins:bool",
                                            Args::new(
                                                [item(world, &r, &text("is_primary")).await?],
                                            ),
                                        )
                                        .await?,
                                        item(world, &r, &text("added_at")).await?,
                                    ]),
                                )
                                .await?,
                            );
                        }
                        all_1
                    }),
                )
                .with(
                    "agents",
                    call(
                        world,
                        "hermes_cli.projects_db:_project_agents",
                        Args::new([conn.clone(), item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                )
                .all_named(
                    &{
                        let new_4 = NewDict::default();
                        let mut each_5 = Each::of(
                            world,
                            &world
                                .look_up("hermes_cli.projects_db:_OPTIONAL_ROW_FIELDS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let f = thing_6;
                            if !(contains(world, &keys, &f).await?) {
                                continue;
                            }
                            new_4.put(f.clone(), item(world, &row, &f).await?);
                        }
                        new_4.done()
                    },
                    world,
                )
                .await?,
        )
        .await
    })
}

/// `hermes_cli.projects_db:_unique_slug`
fn unique_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let candidate = locals.take("candidate");
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::Int(1), candidate.clone()])).await?;
        let mut n = part_1;
        let mut slug = part_2;
        while !world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM projects WHERE slug = ?"),
                            Val::tuple([slug.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            n = change(world, Op::Add, &n, &Val::Int(1)).await?;
            slug = op(
                world,
                Op::Add,
                &world
                    .call(
                        &item(
                            world,
                            &candidate,
                            &slice(
                                world,
                                Val::None,
                                op(
                                    world,
                                    Op::Sub,
                                    &Val::Int(64),
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([{
                                            let mut shown_3 = String::new();
                                            shown_3.push_str("-");
                                            shown_3 += &shown(world, &n, ' ', "").await?;
                                            Val::from(shown_3)
                                        }]),
                                    )
                                    .await?,
                                )
                                .await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "rstrip",
                        Args::new([text("-_")]),
                    )
                    .await?,
                &{
                    let mut shown_4 = String::new();
                    shown_4.push_str("-");
                    shown_4 += &shown(world, &n, ' ', "").await?;
                    Val::from(shown_4)
                },
            )
            .await?;
        }
        Ok(slug.clone())
    })
}

/// `hermes_cli.projects_db:_primary_path_key`
fn primary_path_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "hermes_cli.projects_db:_normalize_path",
                Args::new([path.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.projects_db:find_by_primary_path`
fn find_by_primary_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let path = locals.take("path");
        let include_archived = locals.take("include_archived");
        let profile = locals.take("profile");
        let key = call(
            world,
            "hermes_cli.projects_db:_primary_path_key",
            Args::new([path.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &if world.is_true(&key).await? {
                call(
                    world,
                    "hermes_cli.projects_db:list_projects",
                    Args::new([conn.clone()])
                        .with("include_archived", include_archived.clone())
                        .with("profile", profile.clone()),
                )
                .await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let proj = thing_2;
            let primary = {
                let first_7 = world.get(&proj, "primary_path").await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    {
                        let mut found_3 = None;
                        let mut each_5 =
                            Each::of(world, &world.get(&proj, "folders").await?).await?;
                        'search_4: while let Some(thing_6) = each_5.next(world).await? {
                            let f = thing_6;
                            if !(world.is_true(&world.get(&f, "is_primary").await?).await?) {
                                continue;
                            }
                            found_3 = Some(world.get(&f, "path").await?);
                            break 'search_4;
                        }
                        match found_3 {
                            Some(found_3) => found_3,
                            None => {
                                if world.is_true(&world.get(&proj, "folders").await?).await? {
                                    world
                                        .get(
                                            &item(
                                                world,
                                                &world.get(&proj, "folders").await?,
                                                &Val::Int(0),
                                            )
                                            .await?,
                                            "path",
                                        )
                                        .await?
                                } else {
                                    Val::None
                                }
                            }
                        }
                    }
                }
            };
            if world.is_true(&primary).await?
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.projects_db:_primary_path_key",
                        Args::new([primary.clone()]),
                    )
                    .await?,
                    &key,
                )
                .await?)
            {
                return Ok(proj.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:_canonical_agent_names`
fn canonical_agent_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agents = locals.take("agents");
        if world
            .is_instance(
                &agents,
                &Val::tuple([world.name("builtins:str")?, world.name("builtins:bytes")?]),
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "agents must be a sequence of profile names, not a single string",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let names = list(vec![]);
        let mut each_1 = Each::of(world, &agents).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let agent = thing_2;
            let name = world
                .call(
                    &world.look_up("hermes_cli.projects_db:profiles").await?,
                    "normalize_profile_name",
                    Args::new([agent.clone()]),
                )
                .await?;
            world
                .call(
                    &world.look_up("hermes_cli.projects_db:profiles").await?,
                    "validate_profile_name",
                    Args::new([name.clone()]),
                )
                .await?;
            if !contains(world, &names, &name).await? {
                world
                    .call(&names, "append", Args::new([name.clone()]))
                    .await?;
            }
        }
        call(world, "builtins:sorted", Args::new([names.clone()])).await
    })
}

/// `hermes_cli.projects_db:create_project`
fn create_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut name = locals.take("name");
        let slug = locals.take("slug");
        let folders = locals.take("folders");
        let primary_path = locals.take("primary_path");
        let description = locals.take("description");
        let icon = locals.take("icon");
        let color = locals.take("color");
        let board_slug = locals.take("board_slug");
        let allow_duplicate_path = locals.take("allow_duplicate_path");
        let agents = locals.take("agents");
        let profile = locals.take("profile");
        name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = name.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&name).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("project name must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        let caller = call(
            world,
            "hermes_cli.projects_db:_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        let attached = if agents.is_none() {
            list(vec![caller.clone()])
        } else {
            call(
                world,
                "hermes_cli.projects_db:_canonical_agent_names",
                Args::new([agents.clone()]),
            )
            .await?
        };
        if !world.is_true(&attached).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("a project must be attached to at least one agent")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(world, &attached, &caller).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("the creating agent '");
                        shown_2 += &shown(world, &caller, ' ', "").await?;
                        shown_2.push_str("' must be one of the project's agents");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let slug_candidate = if world.is_true(&slug).await? {
            call(
                world,
                "hermes_cli.projects_db:normalize_slug",
                Args::new([slug.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.projects_db:_slugify",
                Args::new([name.clone()]),
            )
            .await?
        };
        let pid = op(
            world,
            Op::Add,
            &text("p_"),
            &call(world, "secrets:token_hex", Args::new([Val::Int(4)])).await?,
        )
        .await?;
        let now = call(world, "hermes_cli.projects_db:_now", Args::default()).await?;
        let folder_paths = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:map",
                                Args::new([
                                    world
                                        .look_up("hermes_cli.projects_db:_normalize_path")
                                        .await?,
                                    {
                                        let first_6 = folders.clone();
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            list(vec![])
                                        }
                                    },
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let p = thing_5;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_3.push(p.clone());
                        }
                        all_3
                    })]),
                )
                .await?]),
        )
        .await?;
        let mut primary = if world.is_true(&primary_path).await? {
            call(
                world,
                "hermes_cli.projects_db:_normalize_path",
                Args::new([primary_path.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if world.is_true(&primary).await? && (!contains(world, &folder_paths, &primary).await?) {
            world
                .call(
                    &folder_paths,
                    "insert",
                    Args::new([Val::Int(0), primary.clone()]),
                )
                .await?;
        }
        if primary.is_none() && world.is_true(&folder_paths).await? {
            primary = item(world, &folder_paths, &Val::Int(0)).await?;
        }
        let mut existing = Val::None;
        if world.is_true(&primary).await? && !world.is_true(&allow_duplicate_path).await? {
            let mut each_7 = Each::of(world, &attached).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let agent = thing_8;
                existing = call(
                    world,
                    "hermes_cli.projects_db:find_by_primary_path",
                    Args::new([conn.clone(), primary.clone()]).with("profile", agent.clone()),
                )
                .await?;
                if !existing.is_none() {
                    break;
                }
            }
        }
        if !existing.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("folder already belongs to project '");
                        shown_9 +=
                            &shown(world, &world.get(&existing, "slug").await?, ' ', "").await?;
                        shown_9.push_str("' (");
                        shown_9 +=
                            &shown(world, &world.get(&existing, "id").await?, ' ', "").await?;
                        shown_9.push_str("); switch to it instead of creating a duplicate");
                        Val::from(shown_9)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let scope_10 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_10).await?;
        let done_11 = block(async {
world.call(&conn, "execute", Args::new([text("INSERT INTO projects (id, slug, name, description, icon, color, board_slug,  primary_path, created_at, archived) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0)"), Val::tuple([pid.clone(), call(world, "hermes_cli.projects_db:_unique_slug", Args::new([conn.clone(), slug_candidate.clone()])).await?, name.clone(), description.clone(), icon.clone(), color.clone(), if world.is_true(&board_slug).await? { call(world, "hermes_cli.projects_db:normalize_slug", Args::new([board_slug.clone()])).await? } else { Val::None }, primary.clone(), now.clone()])])).await?;
world.call(&conn, "executemany", Args::new([text("INSERT INTO project_folders (project_id, path, label, is_primary, added_at) VALUES (?, ?, ?, ?, ?)"), list({ let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &folder_paths).await?;
while let Some(thing_14) = each_13.next(world).await? {
let path = thing_14;
all_12.push(Val::tuple([pid.clone(), path.clone(), Val::None, if equal(world, &path, &primary).await? { Val::Int(1) } else { Val::Int(0) }, now.clone()]));
}
all_12 })])).await?;
world.call(&conn, "executemany", Args::new([text("INSERT OR IGNORE INTO project_agents (project_id, profile, added_at) VALUES (?, ?, ?)"), list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &attached).await?;
while let Some(thing_17) = each_16.next(world).await? {
let agent_2 = thing_17;
all_15.push(Val::tuple([pid.clone(), agent_2.clone(), now.clone()]));
}
all_15 })])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_10, done_11).await?;
        Ok(pid.clone())
    })
}

/// `hermes_cli.projects_db:list_projects`
fn list_projects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let include_archived = locals.take("include_archived");
        let profile = locals.take("profile");
        let name = call(
            world,
            "hermes_cli.projects_db:_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        let sql = op(world, Op::Add, &op(world, Op::Add, &text("SELECT p.* FROM projects p WHERE EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id AND pa.profile = ?)"), &if world.is_true(&include_archived).await? { text("") } else { text(" AND p.archived = 0") }).await?, &text(" ORDER BY p.created_at ASC")).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([sql.clone(), Val::tuple([name.clone()])]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    call(
                        world,
                        "hermes_cli.projects_db:_load_project",
                        Args::new([conn.clone(), r.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.projects_db:_open_project_row`
fn open_project_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let project_id = locals.take("project_id");
        let columns = locals.take("columns");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.projects_db:shared_projects_root",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let root = part_1;
        let name = part_2;
        let shared = op(world, Op::Div, &root, &text("projects.db")).await?;
        let legacy = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.projects_db:Path",
                Args::new([home.clone()]),
            )
            .await?,
            &text("projects.db"),
        )
        .await?;
        let shared_file = world.call(&shared, "is_file", Args::default()).await?;
        let legacy_file = world.call(&legacy, "is_file", Args::default()).await?;
        let mut had_agents_table = Val::Bool(false);
        let mut conn = Val::None;
        if world.is_true(&shared_file).await? {
            let mut done_3 = block(async {
                conn = call(
                    world,
                    "sqlite3:connect",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(
                            world,
                            &world
                                .call(
                                    &world.call(&shared, "resolve", Args::default()).await?,
                                    "as_uri",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str("?mode=ro");
                        Val::from(shown_4)
                    }])
                    .with("uri", Val::Bool(true))
                    .with("timeout", Val::Float(2.0)),
                )
                .await?;
                world
                    .set(&conn, "row_factory", world.look_up("sqlite3:Row").await?)
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.look_up("sqlite3:Error").await?).await? {
                    done_3 = block(async {
                        conn = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
            if !conn.is_none() {
                let mut done_6 = block(async {
had_agents_table = call(world, "hermes_cli.projects_db:_table_exists", Args::new([conn.clone(), text("project_agents")])).await?;
if world.is_true(&had_agents_table).await? || (equal(world, &name, &text("default")).await?) {
let row = if world.is_true(&had_agents_table).await? { world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT ");
shown_7 += &shown(world, &columns, ' ', "").await?;
shown_7.push_str(" FROM projects p JOIN project_agents pa ON pa.project_id = p.id WHERE p.id = ? AND pa.profile = ?");
Val::from(shown_7) }, Val::tuple([project_id.clone(), name.clone()])])).await?, "fetchone", Args::default()).await? } else { world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("SELECT ");
shown_8 += &shown(world, &columns, ' ', "").await?;
shown_8.push_str(" FROM projects WHERE id = ?");
Val::from(shown_8) }, Val::tuple([project_id.clone()])])).await?, "fetchone", Args::default()).await? };
let migrated = { let first_10 = had_agents_table.clone();
if world.is_true(&first_10).await? { Val::Bool(!call(world, "hermes_cli.projects_db:_get_meta", Args::new([conn.clone(), { let mut shown_9 = String::new();
shown_9.push_str("migrated_profile:");
shown_9 += &shown(world, &name, ' ', "").await?;
Val::from(shown_9) }])).await?.is_none()) } else { first_10 } };
let authoritative = { let first_13 = Val::Bool(!row.is_none());
if world.is_true(&first_13).await? { first_13 } else { { let first_12 = Val::Bool(equal(world, &name, &text("default")).await?);
if world.is_true(&first_12).await? { first_12 } else { { let first_11 = migrated.clone();
if world.is_true(&first_11).await? { first_11 } else { Val::Bool(!world.is_true(&legacy_file).await?) } } } } } };
if world.is_true(&authoritative).await? {
return Ok(Flow::Return(row.clone()));
}
}
Ok(Flow::Next)
}).await;
                if let Err(error_14) = &done_6 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.look_up("sqlite3:Error").await?).await? {
                        done_6 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                block(async {
                    world.call(&conn, "close", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await?;
                match done_6? {
                    Flow::Return(value) => return Ok(value),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
            }
        }
        if world.is_true(&legacy_file).await? {
            let mut done_16 = block(async {
                conn = call(
                    world,
                    "sqlite3:connect",
                    Args::new([{
                        let mut shown_17 = String::new();
                        shown_17 += &shown(
                            world,
                            &world
                                .call(
                                    &world.call(&legacy, "resolve", Args::default()).await?,
                                    "as_uri",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_17.push_str("?mode=ro");
                        Val::from(shown_17)
                    }])
                    .with("uri", Val::Bool(true))
                    .with("timeout", Val::Float(2.0)),
                )
                .await?;
                world
                    .set(&conn, "row_factory", world.look_up("sqlite3:Row").await?)
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_18) = &done_16 {
                let error_18 = error_18.clone();
                if takes(world, &error_18, &world.look_up("sqlite3:Error").await?).await? {
                    done_16 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_16? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            let mut done_19 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        {
                                            let mut shown_20 = String::new();
                                            shown_20.push_str("SELECT ");
                                            shown_20 += &shown(world, &columns, ' ', "").await?;
                                            shown_20.push_str(" FROM projects WHERE id = ?");
                                            Val::from(shown_20)
                                        },
                                        Val::tuple([project_id.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_21) = &done_19 {
                let error_21 = error_21.clone();
                if takes(world, &error_21, &world.look_up("sqlite3:Error").await?).await? {
                    done_19 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            block(async {
                world.call(&conn, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            match done_19? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:is_active_project_id`
fn is_active_project_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let project_id = locals.take("project_id");
        if !(world
            .is_instance(&project_id, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&project_id, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let row = call(
            world,
            "hermes_cli.projects_db:_open_project_row",
            Args::new([home.clone(), project_id.clone(), text("archived")]),
        )
        .await?;
        Ok(Val::Bool(
            !row.is_none()
                && !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:bool",
                            Args::new([item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?,
                    )
                    .await?),
        ))
    })
}

/// `hermes_cli.projects_db:active_project_primary_path`
fn active_project_primary_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let project_id = locals.take("project_id");
        if !(world
            .is_instance(&project_id, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&project_id, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let row = call(
            world,
            "hermes_cli.projects_db:_open_project_row",
            Args::new([
                home.clone(),
                project_id.clone(),
                text("primary_path, archived"),
            ]),
        )
        .await?;
        let path = if !row.is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &row, &Val::Int(1)).await?]),
                    )
                    .await?,
                )
                .await?)
        {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&path, &world.name("builtins:str")?)
                .await?
                && world.is_true(&path).await?
                && world
                    .is_true(&call(world, "posixpath:isdir", Args::new([path.clone()])).await?)
                    .await?
            {
                path.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.projects_db:get_project`
fn get_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let id_or_slug = locals.take("id_or_slug");
        let profile = locals.take("profile");
        let name = call(
            world,
            "hermes_cli.projects_db:_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        let row = {
            let first_1 = world.call(&world.call(&conn, "execute", Args::new([text("SELECT p.* FROM projects p WHERE p.id = ? AND EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id AND pa.profile = ?)"), Val::tuple([id_or_slug.clone(), name.clone()])])).await?, "fetchone", Args::default()).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.call(&world.call(&conn, "execute", Args::new([text("SELECT p.* FROM projects p WHERE p.slug = ? AND EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id AND pa.profile = ?)"), Val::tuple([world.call(&call(world, "builtins:str", Args::new([id_or_slug.clone()])).await?, "lower", Args::default()).await?, name.clone()])])).await?, "fetchone", Args::default()).await?
            }
        };
        Ok(if row.is_none() {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.projects_db:_load_project",
                Args::new([conn.clone(), row.clone()]),
            )
            .await?
        })
    })
}

/// `hermes_cli.projects_db:_profile_project_rows`
fn profile_project_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let where_ = locals.take("where");
        let params = locals.take("params");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.projects_db:profiles").await?,
                        "profile_exists",
                        Args::new([profile.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let home = world
            .call(
                &world.look_up("hermes_cli.projects_db:profiles").await?,
                "get_profile_dir",
                Args::new([profile.clone()]),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.projects_db:shared_projects_root",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let root = part_1;
        let name = part_2;
        let shared = op(world, Op::Div, &root, &text("projects.db")).await?;
        let legacy = op(world, Op::Div, &home, &text("projects.db")).await?;
        if (!equal(world, &name, &text("default")).await?)
            && world
                .is_true(&world.call(&legacy, "is_file", Args::default()).await?)
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.projects_db:profiles").await?,
                            "profile_exists",
                            Args::new([name.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            let mut done_3 = block(async {
                let scope_4 = call(
                    world,
                    "hermes_cli.projects_db:connect_closing",
                    Args::default()
                        .with("db_path", shared.clone())
                        .with("profile", name.clone()),
                )
                .await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async { Ok(Flow::Next) }).await;
                leave(world, &scope_4, done_5).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.look_up("sqlite3:Error").await?,
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_3?;
        }
        let db_path = if world
            .is_true(&world.call(&shared, "is_file", Args::default()).await?)
            .await?
        {
            shared.clone()
        } else {
            legacy.clone()
        };
        if !(world
            .is_true(&world.call(&db_path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let mut conn = Val::None;
        let mut done_7 = block(async {
            conn = call(
                world,
                "sqlite3:connect",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8 += &shown(
                        world,
                        &world
                            .call(
                                &world.call(&db_path, "resolve", Args::default()).await?,
                                "as_uri",
                                Args::default(),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_8.push_str("?mode=ro");
                    Val::from(shown_8)
                }])
                .with("uri", Val::Bool(true))
                .with("timeout", Val::Float(2.0)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_7 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.look_up("sqlite3:Error").await?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .set(&conn, "row_factory", world.look_up("sqlite3:Row").await?)
            .await?;
        let mut done_10 = block(async {
if world.is_true(&call(world, "hermes_cli.projects_db:_table_exists", Args::new([conn.clone(), text("project_agents")])).await?).await? {
return Ok(Flow::Return(world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("SELECT ");
shown_11 += &shown(world, &world.look_up("hermes_cli.projects_db:_PROFILE_PROJECT_COLUMNS").await?, ' ', "").await?;
shown_11.push_str(" FROM projects p WHERE ");
shown_11 += &shown(world, &where_, ' ', "").await?;
shown_11.push_str(" AND EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id AND pa.profile = ?) ORDER BY p.created_at ASC");
Val::from(shown_11) }, Val::tuple({ let mut all_12 = Vec::new();
all_12.extend(world.items(&params).await?);
all_12.push(name.clone());
all_12 })])).await?, "fetchall", Args::default()).await?));
}
if (equal(world, &db_path, &shared).await?) && (!equal(world, &name, &text("default")).await?) {
return Ok(Flow::Return(list(vec![])));
}
return Ok(Flow::Return(world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("SELECT ");
shown_13 += &shown(world, &world.look_up("hermes_cli.projects_db:_PROFILE_PROJECT_COLUMNS").await?, ' ', "").await?;
shown_13.push_str(" FROM projects p WHERE ");
shown_13 += &shown(world, &where_, ' ', "").await?;
shown_13.push_str(" ORDER BY p.created_at ASC");
Val::from(shown_13) }, params.clone()])).await?, "fetchall", Args::default()).await?));
}).await;
        if let Err(error_14) = &done_10 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.look_up("sqlite3:Error").await?).await? {
                done_10 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_10? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:_profile_project`
fn profile_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(
            world,
            "hermes_cli.projects_db:Project",
            Args::default()
                .with("id", item(world, &row, &text("id")).await?)
                .with("slug", item(world, &row, &text("slug")).await?)
                .with("name", item(world, &row, &text("name")).await?)
                .with("created_at", Val::Int(0))
                .with("primary_path", {
                    let first_1 = item(world, &row, &text("primary_path")).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                }),
        )
        .await
    })
}

/// `hermes_cli.projects_db:get_profile_project`
fn get_profile_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let id_or_slug = locals.take("id_or_slug");
        let ref_ = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = id_or_slug.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&ref_).await? {
            return Ok(Val::None);
        }
        let rows = {
            let first_2 = call(
                world,
                "hermes_cli.projects_db:_profile_project_rows",
                Args::new([
                    profile.clone(),
                    text("p.archived = 0 AND p.id = ?"),
                    Val::tuple([ref_.clone()]),
                ]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "hermes_cli.projects_db:_profile_project_rows",
                    Args::new([
                        profile.clone(),
                        text("p.archived = 0 AND p.slug = ?"),
                        Val::tuple([world.call(&ref_, "lower", Args::default()).await?]),
                    ]),
                )
                .await?
            }
        };
        Ok(if world.is_true(&rows).await? {
            call(
                world,
                "hermes_cli.projects_db:_profile_project",
                Args::new([item(world, &rows, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.projects_db:update_project`
fn update_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let mut name = locals.take("name");
        let description = locals.take("description");
        let icon = locals.take("icon");
        let color = locals.take("color");
        let mut board_slug = locals.take("board_slug");
        let profile = locals.take("profile");
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]).with("profile", profile.clone()),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        if !name.is_none() {
            name = world
                .call(
                    &call(world, "builtins:str", Args::new([name.clone()])).await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&name).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("project name must not be empty")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !board_slug.is_none() {
            board_slug = if world
                .is_true(&world.call(&board_slug, "strip", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "hermes_cli.projects_db:normalize_slug",
                    Args::new([board_slug.clone()]),
                )
                .await?
            } else {
                text("")
            };
        }
        let fields = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("name"), name.clone(), name.clone()]),
                    Val::tuple([
                        text("description"),
                        description.clone(),
                        description.clone(),
                    ]),
                    Val::tuple([text("icon"), icon.clone(), {
                        let first_4 = icon.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::None
                        }
                    }]),
                    Val::tuple([text("color"), color.clone(), {
                        let first_5 = color.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::None
                        }
                    }]),
                    Val::tuple([text("board_slug"), board_slug.clone(), {
                        let first_6 = board_slug.clone();
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            Val::None
                        }
                    }]),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_7, part_8, part_9] = unpack(world, &thing_3).await?;
                let col = part_7;
                let given = part_8;
                let stored = part_9;
                if !!given.is_none() {
                    continue;
                }
                all_1.push(Val::tuple([col.clone(), given.clone(), stored.clone()]));
            }
            all_1
        });
        if !world.is_true(&fields).await? {
            return Ok(Val::Bool(false));
        }
        let sets = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(world, &fields).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let [part_13, part_14, part_15] = unpack(world, &thing_12).await?;
                        let col = part_13;
                        let _unused = part_14;
                        let _unused = part_15;
                        all_10.push({
                            let mut shown_16 = String::new();
                            shown_16 += &shown(world, &col, ' ', "").await?;
                            shown_16.push_str(" = ?");
                            Val::from(shown_16)
                        });
                    }
                    all_10
                })]),
            )
            .await?;
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "hermes_cli.projects_db:_execute_rowcount",
                    Args::new([
                        conn.clone(),
                        {
                            let mut shown_17 = String::new();
                            shown_17.push_str("UPDATE projects SET ");
                            shown_17 += &shown(world, &sets, ' ', "").await?;
                            shown_17.push_str(" WHERE id = ?");
                            Val::from(shown_17)
                        },
                        op(
                            world,
                            Op::Add,
                            &list({
                                let mut all_18 = Vec::new();
                                let mut each_19 = Each::of(world, &fields).await?;
                                while let Some(thing_20) = each_19.next(world).await? {
                                    let f = thing_20;
                                    all_18.push(item(world, &f, &Val::Int(2)).await?);
                                }
                                all_18
                            }),
                            &list(vec![project_id.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.projects_db:_execute_rowcount`
fn execute_rowcount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let mut cur = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            cur = world
                .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        world.get(&cur, "rowcount").await
    })
}

/// `hermes_cli.projects_db:add_folder`
fn add_folder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let path = locals.take("path");
        let label = locals.take("label");
        let is_primary = locals.take("is_primary");
        let norm = call(
            world,
            "hermes_cli.projects_db:_normalize_path",
            Args::new([path.clone()]),
        )
        .await?;
        if !world.is_true(&norm).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("folder path must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]),
        )
        .await?
        .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("no such project: ");
                        shown_1 += &shown(world, &project_id, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let scope_2 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_folders (project_id, path, label, is_primary, added_at) VALUES (?, ?, ?, 0, ?)"), Val::tuple([project_id.clone(), norm.clone(), label.clone(), call(world, "hermes_cli.projects_db:_now", Args::default()).await?])])).await?;
if !label.is_none() {
world.call(&conn, "execute", Args::new([text("UPDATE project_folders SET label = ? WHERE project_id = ? AND path = ?"), Val::tuple([label.clone(), project_id.clone(), norm.clone()])])).await?;
}
if world.is_true(&is_primary).await? || (world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM project_folders WHERE project_id = ? AND is_primary = 1"), Val::tuple([project_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none()) {
call(world, "hermes_cli.projects_db:_set_primary_locked", Args::new([conn.clone(), project_id.clone(), norm.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        Ok(norm.clone())
    })
}

/// `hermes_cli.projects_db:remove_folder`
fn remove_folder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let path = locals.take("path");
        let profile = locals.take("profile");
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]).with("profile", profile.clone()),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let norm = call(
            world,
            "hermes_cli.projects_db:_normalize_path",
            Args::new([path.clone()]),
        )
        .await?;
        let mut cur = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let was_primary = world.call(&world.call(&conn, "execute", Args::new([text("SELECT is_primary FROM project_folders WHERE project_id = ? AND path = ?"), Val::tuple([project_id.clone(), norm.clone()])])).await?, "fetchone", Args::default()).await?;
cur = world.call(&conn, "execute", Args::new([text("DELETE FROM project_folders WHERE project_id = ? AND path = ?"), Val::tuple([project_id.clone(), norm.clone()])])).await?;
if !was_primary.is_none() && world.is_true(&item(world, &was_primary, &text("is_primary")).await?).await? {
let nxt = world.call(&world.call(&conn, "execute", Args::new([text("SELECT path FROM project_folders WHERE project_id = ? ORDER BY added_at ASC LIMIT 1"), Val::tuple([project_id.clone()])])).await?, "fetchone", Args::default()).await?;
if world.is_true(&nxt).await? && world.is_true(&item(world, &nxt, &text("path")).await?).await? {
call(world, "hermes_cli.projects_db:_set_primary_locked", Args::new([conn.clone(), project_id.clone(), item(world, &nxt, &text("path")).await?])).await?;
}
else {
world.call(&conn, "execute", Args::new([text("UPDATE projects SET primary_path = NULL WHERE id = ?"), Val::tuple([project_id.clone()])])).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.projects_db:_set_primary_locked`
fn set_primary_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let path = locals.take("path");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE project_folders SET is_primary = 0 WHERE project_id = ?"),
                    Val::tuple([project_id.clone()]),
                ]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE project_folders SET is_primary = 1 WHERE project_id = ? AND path = ?"), Val::tuple([project_id.clone(), path.clone()])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE projects SET primary_path = ? WHERE id = ?"),
                    Val::tuple([path.clone(), project_id.clone()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:set_primary`
fn set_primary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let path = locals.take("path");
        let profile = locals.take("profile");
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]).with("profile", profile.clone()),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let norm = call(
            world,
            "hermes_cli.projects_db:_normalize_path",
            Args::new([path.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM project_folders WHERE project_id = ? AND path = ?"), Val::tuple([project_id.clone(), norm.clone()])])).await?, "fetchone", Args::default()).await?.is_none() {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "hermes_cli.projects_db:_set_primary_locked", Args::new([conn.clone(), project_id.clone(), norm.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.projects_db:archive_project`
fn archive_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let profile = locals.take("profile");
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]).with("profile", profile.clone()),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "hermes_cli.projects_db:_execute_rowcount",
                    Args::new([
                        conn.clone(),
                        text("UPDATE projects SET archived = 1 WHERE id = ?"),
                        Val::tuple([project_id.clone()]),
                    ]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.projects_db:restore_project`
fn restore_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let profile = locals.take("profile");
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]).with("profile", profile.clone()),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "hermes_cli.projects_db:_execute_rowcount",
                    Args::new([
                        conn.clone(),
                        text("UPDATE projects SET archived = 0 WHERE id = ?"),
                        Val::tuple([project_id.clone()]),
                    ]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.projects_db:delete_project`
fn delete_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let profile = locals.take("profile");
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]).with("profile", profile.clone()),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let mut cur = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            cur = world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM projects WHERE id = ?"),
                        Val::tuple([project_id.clone()]),
                    ]),
                )
                .await?;
            if (ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.projects_db:_get_meta",
                        Args::new([
                            conn.clone(),
                            world
                                .look_up("hermes_cli.projects_db:_ACTIVE_META_KEY")
                                .await?,
                        ]),
                    )
                    .await?,
                    &project_id,
                )
                .await?)
            {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM project_meta WHERE key = ?"),
                            Val::tuple([world
                                .look_up("hermes_cli.projects_db:_ACTIVE_META_KEY")
                                .await?]),
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.projects_db:set_project_agents`
fn set_project_agents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let agents = locals.take("agents");
        let profile = locals.take("profile");
        let names = call(
            world,
            "hermes_cli.projects_db:_canonical_agent_names",
            Args::new([agents.clone()]),
        )
        .await?;
        if !world.is_true(&names).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("a project must be attached to at least one agent")]),
                )
                .await?,
            )
            .await);
        }
        if call(
            world,
            "hermes_cli.projects_db:get_project",
            Args::new([conn.clone(), project_id.clone()]).with("profile", profile.clone()),
        )
        .await?
        .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("no such project: ");
                        shown_1 += &shown(world, &project_id, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let now = call(world, "hermes_cli.projects_db:_now", Args::default()).await?;
        let scope_2 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
let existing = set(world, { let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT profile FROM project_agents WHERE project_id = ?"), Val::tuple([project_id.clone()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let r = thing_6;
all_4.push(item(world, &r, &text("profile")).await?);
}
all_4 }).await?;
let added = call(world, "builtins:sorted", Args::new([op(world, Op::Sub, &call(world, "builtins:set", Args::new([names.clone()])).await?, &existing).await?])).await?;
let removed = call(world, "builtins:sorted", Args::new([op(world, Op::Sub, &existing, &call(world, "builtins:set", Args::new([names.clone()])).await?).await?])).await?;
if world.is_true(&added).await? {
world.call(&conn, "executemany", Args::new([text("INSERT OR IGNORE INTO project_agents (project_id, profile, added_at) VALUES (?, ?, ?)"), list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &added).await?;
while let Some(thing_9) = each_8.next(world).await? {
let name = thing_9;
all_7.push(Val::tuple([project_id.clone(), name.clone(), now.clone()]));
}
all_7 })])).await?;
}
if world.is_true(&removed).await? {
world.call(&conn, "executemany", Args::new([text("DELETE FROM project_agents WHERE project_id = ? AND profile = ?"), list({ let mut all_10 = Vec::new();
let mut each_11 = Each::of(world, &removed).await?;
while let Some(thing_12) = each_11.next(world).await? {
let name = thing_12;
all_10.push(Val::tuple([project_id.clone(), name.clone()]));
}
all_10 })])).await?;
world.call(&conn, "executemany", Args::new([text("UPDATE project_active_by_profile SET project_id = NULL WHERE profile = ? AND project_id = ?"), list({ let mut all_13 = Vec::new();
let mut each_14 = Each::of(world, &removed).await?;
while let Some(thing_15) = each_14.next(world).await? {
let name = thing_15;
all_13.push(Val::tuple([name.clone(), project_id.clone()]));
}
all_13 })])).await?;
if (contains(world, &removed, &text("default")).await?) && (equal(world, &call(world, "hermes_cli.projects_db:_get_meta", Args::new([conn.clone(), world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?])).await?, &project_id).await?) {
world.call(&conn, "execute", Args::new([text("DELETE FROM project_meta WHERE key = ?"), Val::tuple([world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?])])).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        call(
            world,
            "hermes_cli.projects_db:_load_project",
            Args::new([
                conn.clone(),
                world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT * FROM projects WHERE id = ?"),
                                    Val::tuple([project_id.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.projects_db:_read_agent_projects`
fn read_agent_projects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let keep_ids = locals.take("keep_ids");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.projects_db:shared_projects_root",
                Args::new([source.clone()]),
            )
            .await?,
        )
        .await?;
        let root = part_1;
        let owner = part_2;
        let shared = op(world, Op::Div, &root, &text("projects.db")).await?;
        if !world.is_true(&keep_ids).await? {
            let scope_3 = call(
                world,
                "hermes_cli.projects_db:connect_closing",
                Args::new([shared.clone()]).with("profile", owner.clone()),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let src = entered_5;
                return Ok(Flow::Return(Val::tuple([
                    call(
                        world,
                        "hermes_cli.projects_db:list_projects",
                        Args::new([src.clone()])
                            .with("include_archived", Val::Bool(true))
                            .with("profile", owner.clone()),
                    )
                    .await?,
                    call(
                        world,
                        "hermes_cli.projects_db:get_active_id",
                        Args::new([src.clone()]).with("profile", owner.clone()),
                    )
                    .await?,
                ])));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let tempfile = world.look_up("tempfile").await?;
        let snapshot_db = Shared::of(world.look_up("hermes_cli.backup:_snapshot_db").await?);
        let snapshot_of = world.closure(
            "hermes_cli.projects_db:_read_agent_projects.<locals>.snapshot_of",
            &[],
            read_agent_projects_snapshot_of,
            vec![
                Param {
                    name: "db",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "target",
                    kind: "",
                    default: None,
                },
            ],
            &[("_snapshot_db", &snapshot_db)],
        );
        let legacy = op(world, Op::Div, &source, &text("projects.db")).await?;
        let scope_6 = world
            .call(&tempfile, "TemporaryDirectory", Args::default())
            .await?;
        let entered_8 = enter(world, &scope_6).await?;
        let done_7 = block(async {
            let scratch = entered_8;
            let [part_9, part_10] = unpack(
                world,
                &Val::tuple([
                    op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_cli.projects_db:Path",
                            Args::new([scratch.clone()]),
                        )
                        .await?,
                        &text("projects.db"),
                    )
                    .await?,
                    op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_cli.projects_db:Path",
                            Args::new([scratch.clone()]),
                        )
                        .await?,
                        &text("legacy.db"),
                    )
                    .await?,
                ]),
            )
            .await?;
            let snapshot = part_9;
            let legacy_copy = part_10;
            if world
                .is_true(&world.call(&shared, "is_file", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &snapshot_of,
                        "__call__",
                        Args::new([shared.clone(), snapshot.clone()]),
                    )
                    .await?;
            }
            let signature = if (!equal(world, &owner, &text("default")).await?)
                && world
                    .is_true(&world.call(&legacy, "is_file", Args::default()).await?)
                    .await?
            {
                call(
                    world,
                    "hermes_cli.projects_db:_migration_signature",
                    Args::new([legacy.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            if world.is_true(&signature).await? {
                world
                    .call(
                        &snapshot_of,
                        "__call__",
                        Args::new([legacy.clone(), legacy_copy.clone()]),
                    )
                    .await?;
            }
            let scope_11 = call(
                world,
                "hermes_cli.projects_db:connect_closing",
                Args::new([snapshot.clone()])
                    .with("profile", owner.clone())
                    .with("migrate", Val::Bool(false)),
            )
            .await?;
            let entered_13 = enter(world, &scope_11).await?;
            let done_12 = block(async {
                let conn = entered_13;
                if world.is_true(&signature).await? {
                    call(
                        world,
                        "hermes_cli.projects_db:_import_legacy_profile",
                        Args::new([
                            conn.clone(),
                            legacy_copy.clone(),
                            owner.clone(),
                            signature.clone(),
                        ]),
                    )
                    .await?;
                }
                return Ok(Flow::Return(Val::tuple([
                    call(
                        world,
                        "hermes_cli.projects_db:list_projects",
                        Args::new([conn.clone()])
                            .with("include_archived", Val::Bool(true))
                            .with("profile", owner.clone()),
                    )
                    .await?,
                    call(
                        world,
                        "hermes_cli.projects_db:get_active_id",
                        Args::new([conn.clone()]).with("profile", owner.clone()),
                    )
                    .await?,
                ])));
            })
            .await;
            match leave(world, &scope_11, done_12).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:_read_agent_projects.<locals>.snapshot_of`
fn read_agent_projects_snapshot_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let target = locals.take("target");
        let snapshot_db = locals.shared("_snapshot_db");
        if !(world
            .is_true(
                &world
                    .call(
                        &snapshot_db.get(),
                        "__call__",
                        Args::new([db.clone(), target.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Could not take a consistent copy of ");
                        shown_1 += &shown(world, &db, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:clone_profile_projects`
fn clone_profile_projects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let staging = locals.take("staging");
        let keep_ids = locals.take("keep_ids");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.projects_db:shared_projects_root",
                Args::new([source.clone()]),
            )
            .await?,
        )
        .await?;
        let root = part_1;
        let _owner = part_2;
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &root, &text("projects.db")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &source, &text("projects.db")).await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.projects_db:_read_agent_projects",
                Args::new([source.clone(), keep_ids.clone()]),
            )
            .await?,
        )
        .await?;
        let projects = part_3;
        let active = part_4;
        if !world.is_true(&projects).await? {
            return Ok(Val::None);
        }
        let scope_5 = call(
            world,
            "hermes_cli.projects_db:connect_closing",
            Args::new([op(world, Op::Div, &staging, &text("projects.db")).await?])
                .with("migrate", Val::Bool(false)),
        )
        .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
let dst = entered_7;
let scope_8 = call(world, "hermes_cli.projects_db:write_txn", Args::new([dst.clone()])).await?;
enter(world, &scope_8).await?;
let done_9 = block(async {
let mut each_10 = Each::of(world, &projects).await?;
while let Some(thing_11) = each_10.next(world).await? {
let project = thing_11;
let pid = if world.is_true(&keep_ids).await? { world.get(&project, "id").await? } else { op(world, Op::Add, &text("p_"), &call(world, "secrets:token_hex", Args::new([Val::Int(4)])).await?).await? };
world.call(&dst, "execute", Args::new([text("INSERT INTO projects (id, slug, name, description, icon, color, board_slug, primary_path, created_at, archived) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"), Val::tuple([pid.clone(), world.get(&project, "slug").await?, world.get(&project, "name").await?, world.get(&project, "description").await?, world.get(&project, "icon").await?, world.get(&project, "color").await?, world.get(&project, "board_slug").await?, world.get(&project, "primary_path").await?, world.get(&project, "created_at").await?, world.get(&project, "archived").await?])])).await?;
world.call(&dst, "executemany", Args::new([text("INSERT INTO project_folders (project_id, path, label, is_primary, added_at) VALUES (?, ?, ?, ?, ?)"), list({ let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &world.get(&project, "folders").await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let f = thing_14;
all_12.push(Val::tuple([pid.clone(), world.get(&f, "path").await?, world.get(&f, "label").await?, world.get(&f, "is_primary").await?, world.get(&f, "added_at").await?]));
}
all_12 })])).await?;
if equal(world, &world.get(&project, "id").await?, &active).await? {
call(world, "hermes_cli.projects_db:_upsert_meta_locked", Args::new([dst.clone(), world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?, pid.clone()])).await?;
}
}
Ok(Flow::Next)
}).await;
leave(world, &scope_8, done_9).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_5, done_6).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:detach_profile`
fn detach_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let name = world
            .call(
                &world.look_up("hermes_cli.projects_db:profiles").await?,
                "normalize_profile_name",
                Args::new([profile.clone()]),
            )
            .await?;
        if equal(world, &name, &text("default")).await? {
            return Ok(Val::Int(0));
        }
        let home = world
            .call(
                &world.look_up("hermes_cli.projects_db:profiles").await?,
                "get_profile_dir",
                Args::new([name.clone()]),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.projects_db:shared_projects_root",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let root = part_1;
        let _unused = part_2;
        let db_path = op(world, Op::Div, &root, &text("projects.db")).await?;
        if !(world
            .is_true(&world.call(&db_path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let mut orphaned = Val::None;
        let scope_3 = call(
            world,
            "hermes_cli.projects_db:connect_closing",
            Args::default()
                .with("db_path", db_path.clone())
                .with("profile", name.clone())
                .with("migrate", Val::Bool(false)),
        )
        .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
let conn = entered_5;
let scope_6 = call(world, "hermes_cli.projects_db:write_txn", Args::new([conn.clone()])).await?;
enter(world, &scope_6).await?;
let done_7 = block(async {
world.call(&conn, "execute", Args::new([text("DELETE FROM profile_repos WHERE profile = ?"), Val::tuple([name.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("DELETE FROM project_meta WHERE key = ?"), Val::tuple([call(world, "hermes_cli.projects_db:_policy_slot", Args::new([name.clone()])).await?])])).await?;
world.call(&conn, "execute", Args::new([text("DELETE FROM project_agents WHERE profile = ?"), Val::tuple([name.clone()])])).await?;
orphaned = list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT p.id FROM projects p WHERE NOT EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id)")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let row = thing_10;
all_8.push(item(world, &row, &text("id")).await?);
}
all_8 });
if world.is_true(&orphaned).await? {
world.call(&conn, "executemany", Args::new([text("DELETE FROM projects WHERE id = ?"), list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &orphaned).await?;
while let Some(thing_13) = each_12.next(world).await? {
let pid = thing_13;
all_11.push(Val::tuple([pid.clone()]));
}
all_11 })])).await?;
}
world.call(&conn, "execute", Args::new([text("DELETE FROM project_active_by_profile WHERE profile = ?"), Val::tuple([name.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("DELETE FROM project_meta WHERE key = ?"), Val::tuple([{ let mut shown_14 = String::new();
shown_14.push_str("migrated_profile:");
shown_14 += &shown(world, &name, ' ', "").await?;
Val::from(shown_14) }])])).await?;
let active = call(world, "hermes_cli.projects_db:_get_meta", Args::new([conn.clone(), world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?])).await?;
if world.is_true(&active).await? && (world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM projects WHERE id = ?"), Val::tuple([active.clone()])])).await?, "fetchone", Args::default()).await?.is_none()) {
world.call(&conn, "execute", Args::new([text("DELETE FROM project_meta WHERE key = ?"), Val::tuple([world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?])])).await?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_6, done_7).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        call(world, "builtins:len", Args::new([orphaned.clone()])).await
    })
}

/// `hermes_cli.projects_db:rename_profile_agents`
fn rename_profile_agents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_profile = locals.take("old_profile");
        let new_profile = locals.take("new_profile");
        let old = world
            .call(
                &world.look_up("hermes_cli.projects_db:profiles").await?,
                "normalize_profile_name",
                Args::new([old_profile.clone()]),
            )
            .await?;
        let new = world
            .call(
                &world.look_up("hermes_cli.projects_db:profiles").await?,
                "normalize_profile_name",
                Args::new([new_profile.clone()]),
            )
            .await?;
        if (equal(world, &old, &text("default")).await?)
            || (equal(world, &new, &text("default")).await?)
            || (equal(world, &old, &new).await?)
        {
            return Ok(Val::None);
        }
        let home = world
            .call(
                &world.look_up("hermes_cli.projects_db:profiles").await?,
                "get_profile_dir",
                Args::new([new.clone()]),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.projects_db:shared_projects_root",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let root = part_1;
        let _unused = part_2;
        let db_path = op(world, Op::Div, &root, &text("projects.db")).await?;
        if !(world
            .is_true(&world.call(&db_path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let scope_3 = call(
            world,
            "hermes_cli.projects_db:connect_closing",
            Args::default()
                .with("db_path", db_path.clone())
                .with("profile", new.clone())
                .with("migrate", Val::Bool(false)),
        )
        .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
let conn = entered_5;
let scope_6 = call(world, "hermes_cli.projects_db:write_txn", Args::new([conn.clone()])).await?;
enter(world, &scope_6).await?;
let done_7 = block(async {
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_agents (project_id, profile, added_at) SELECT project_id, ?, added_at FROM project_agents WHERE profile = ?"), Val::tuple([new.clone(), old.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("DELETE FROM project_agents WHERE profile = ?"), Val::tuple([old.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO project_active_by_profile (profile, project_id) SELECT ?, project_id FROM project_active_by_profile WHERE profile = ?"), Val::tuple([new.clone(), old.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("DELETE FROM project_active_by_profile WHERE profile = ?"), Val::tuple([old.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("UPDATE OR REPLACE profile_repos SET profile = ? WHERE profile = ?"), Val::tuple([new.clone(), old.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("UPDATE OR REPLACE project_meta SET key = ? WHERE key = ?"), Val::tuple([call(world, "hermes_cli.projects_db:_policy_slot", Args::new([new.clone()])).await?, call(world, "hermes_cli.projects_db:_policy_slot", Args::new([old.clone()])).await?])])).await?;
let marker = call(world, "hermes_cli.projects_db:_get_meta", Args::new([conn.clone(), { let mut shown_8 = String::new();
shown_8.push_str("migrated_profile:");
shown_8 += &shown(world, &old, ' ', "").await?;
Val::from(shown_8) }])).await?;
if world.is_true(&marker).await? && (call(world, "hermes_cli.projects_db:_get_meta", Args::new([conn.clone(), { let mut shown_10 = String::new();
shown_10.push_str("migrated_profile:");
shown_10 += &shown(world, &new, ' ', "").await?;
Val::from(shown_10) }])).await?.is_none()) {
call(world, "hermes_cli.projects_db:_upsert_meta_locked", Args::new([conn.clone(), { let mut shown_9 = String::new();
shown_9.push_str("migrated_profile:");
shown_9 += &shown(world, &new, ' ', "").await?;
Val::from(shown_9) }, marker.clone()])).await?;
}
world.call(&conn, "execute", Args::new([text("DELETE FROM project_meta WHERE key = ?"), Val::tuple([{ let mut shown_11 = String::new();
shown_11.push_str("migrated_profile:");
shown_11 += &shown(world, &old, ' ', "").await?;
Val::from(shown_11) }])])).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_6, done_7).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:try_detach_profile`
fn try_detach_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.projects_db:detach_profile",
                Args::new([profile.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.projects_db:try_rename_profile_agents`
fn try_rename_profile_agents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_profile = locals.take("old_profile");
        let new_profile = locals.take("new_profile");
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.projects_db:rename_profile_agents",
                Args::new([old_profile.clone(), new_profile.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.projects_db:_upsert_meta_locked`
fn upsert_meta_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let value = locals.take("value");
        world.call(&conn, "execute", Args::new([text("INSERT INTO project_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([key.clone(), value.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:_get_meta`
fn get_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM project_meta WHERE key = ?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &text("value")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.projects_db:set_active`
fn set_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let project_id = locals.take("project_id");
        let profile = locals.take("profile");
        let name = call(
            world,
            "hermes_cli.projects_db:_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        if !project_id.is_none()
            && (call(
                world,
                "hermes_cli.projects_db:get_project",
                Args::new([conn.clone(), project_id.clone()]).with("profile", name.clone()),
            )
            .await?
            .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("no such project: ");
                        shown_1 += &shown(world, &project_id, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let scope_2 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
if project_id.is_none() {
world.call(&conn, "execute", Args::new([text("DELETE FROM project_active_by_profile WHERE profile = ?"), Val::tuple([name.clone()])])).await?;
}
else {
world.call(&conn, "execute", Args::new([text("INSERT INTO project_active_by_profile (profile, project_id) VALUES (?, ?) ON CONFLICT(profile) DO UPDATE SET project_id = excluded.project_id"), Val::tuple([name.clone(), project_id.clone()])])).await?;
}
if equal(world, &name, &text("default")).await? {
if project_id.is_none() {
world.call(&conn, "execute", Args::new([text("DELETE FROM project_meta WHERE key = ?"), Val::tuple([world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?])])).await?;
}
else {
call(world, "hermes_cli.projects_db:_upsert_meta_locked", Args::new([conn.clone(), world.look_up("hermes_cli.projects_db:_ACTIVE_META_KEY").await?, project_id.clone()])).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:get_active_id`
fn get_active_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let profile = locals.take("profile");
        let name = call(
            world,
            "hermes_cli.projects_db:_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT project_id FROM project_active_by_profile WHERE profile = ?"), Val::tuple([name.clone()])])).await?, "fetchone", Args::default()).await?;
        if !row.is_none() {
            return item(world, &row, &text("project_id")).await;
        }
        Ok(if equal(world, &name, &text("default")).await? {
            call(
                world,
                "hermes_cli.projects_db:_get_meta",
                Args::new([
                    conn.clone(),
                    world
                        .look_up("hermes_cli.projects_db:_ACTIVE_META_KEY")
                        .await?,
                ]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.projects_db:_policy_slot`
fn policy_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        Ok(if equal(world, &profile, &text("default")).await? {
            world
                .look_up("hermes_cli.projects_db:_DISCOVERY_POLICY_META_KEY")
                .await?
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("repo_discovery_policy:");
                shown_1 += &shown(world, &profile, ' ', "").await?;
                Val::from(shown_1)
            }
        })
    })
}

/// `hermes_cli.projects_db:get_discovery_policy_key`
fn get_discovery_policy_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "hermes_cli.projects_db:_get_meta",
            Args::new([
                conn.clone(),
                call(
                    world,
                    "hermes_cli.projects_db:_policy_slot",
                    Args::new([call(
                        world,
                        "hermes_cli.projects_db:current_profile",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.projects_db:_clear_repos_locked`
fn clear_repos_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let clear = locals.take("clear");
        let policy_key = locals.take("policy_key");
        if world.is_true(&clear).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM profile_repos WHERE profile = ?"),
                        Val::tuple([call(
                            world,
                            "hermes_cli.projects_db:current_profile",
                            Args::default(),
                        )
                        .await?]),
                    ]),
                )
                .await?;
        }
        if !policy_key.is_none() {
            call(
                world,
                "hermes_cli.projects_db:_upsert_meta_locked",
                Args::new([
                    conn.clone(),
                    call(
                        world,
                        "hermes_cli.projects_db:_policy_slot",
                        Args::new([call(
                            world,
                            "hermes_cli.projects_db:current_profile",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                    policy_key.clone(),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:reconcile_discovered_repos_policy`
fn reconcile_discovered_repos_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let policy_key = locals.take("policy_key");
        let preserve_unversioned = locals.take("preserve_unversioned");
        let current = call(
            world,
            "hermes_cli.projects_db:get_discovery_policy_key",
            Args::new([conn.clone()]),
        )
        .await?;
        if equal(world, &current, &policy_key).await? {
            return Ok(Val::Bool(false));
        }
        let cleared = Val::Bool(!current.is_none() || !world.is_true(&preserve_unversioned).await?);
        let scope_1 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.projects_db:_clear_repos_locked",
                Args::new([conn.clone(), cleared.clone(), policy_key.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(cleared.clone())
    })
}

/// `hermes_cli.projects_db:clear_discovered_repos`
fn clear_discovered_repos(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let policy_key = locals.take("policy_key");
        let scope_1 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.projects_db:_clear_repos_locked",
                Args::new([conn.clone(), Val::Bool(true), policy_key.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.projects_db:record_discovered_repos`
fn record_discovered_repos(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let repos = locals.take("repos");
        let replace = locals.take("replace");
        let policy_key = locals.take("policy_key");
        let only_if_current_policy = locals.take("only_if_current_policy");
        let now = call(world, "hermes_cli.projects_db:_now", Args::default()).await?;
        let rows = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &repos).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let [part_7, part_8] = unpack(world, &thing_6).await?;
                            let root = part_7;
                            let label = part_8;
                            all_4.push(Val::tuple([
                                call(
                                    world,
                                    "hermes_cli.projects_db:_normalize_path",
                                    Args::new([root.clone()]),
                                )
                                .await?,
                                label.clone(),
                            ]));
                        }
                        all_4
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_3).await?;
                let norm = part_9;
                let label = part_10;
                if !world.is_true(&norm).await? {
                    continue;
                }
                all_1.push(Val::tuple([
                    norm.clone(),
                    {
                        let first_12 = label.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            {
                                let first_11 =
                                    call(world, "posixpath:basename", Args::new([norm.clone()]))
                                        .await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    norm.clone()
                                }
                            }
                        }
                    },
                    now.clone(),
                ]));
            }
            all_1
        });
        let scope_13 = call(
            world,
            "hermes_cli.projects_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_13).await?;
        let done_14 = block(async {
if world.is_true(&only_if_current_policy).await? && (!contains(world, &Val::tuple([Val::None, policy_key.clone()]), &call(world, "hermes_cli.projects_db:get_discovery_policy_key", Args::new([conn.clone()])).await?).await?) {
return Err(raised(world, &call(world, "hermes_cli.projects_db:DiscoveryPolicyChanged", Args::new([policy_key.clone()])).await?).await);
}
if world.is_true(&replace).await? {
call(world, "hermes_cli.projects_db:_clear_repos_locked", Args::new([conn.clone(), Val::Bool(true), Val::None])).await?;
}
if world.is_true(&rows).await? {
world.call(&conn, "executemany", Args::new([text("INSERT INTO profile_repos (profile, root, label, last_seen) VALUES (?, ?, ?, ?) ON CONFLICT(profile, root) DO UPDATE SET label = excluded.label, last_seen = excluded.last_seen"), list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &rows).await?;
while let Some(thing_17) = each_16.next(world).await? {
let row = thing_17;
all_15.push(Val::tuple({ let mut all_18 = Vec::new();
all_18.push(call(world, "hermes_cli.projects_db:current_profile", Args::default()).await?);
all_18.extend(world.items(&row).await?);
all_18 }));
}
all_15 })])).await?;
}
call(world, "hermes_cli.projects_db:_clear_repos_locked", Args::new([conn.clone(), Val::Bool(false), policy_key.clone()])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_13, done_14).await?;
        call(world, "builtins:len", Args::new([rows.clone()])).await
    })
}

/// `hermes_cli.projects_db:list_discovered_repos`
fn list_discovered_repos(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT root, label, last_seen FROM profile_repos WHERE profile = ? ORDER BY last_seen DESC"), Val::tuple([call(world, "hermes_cli.projects_db:current_profile", Args::default()).await?])])).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
            }
            all_1
        }))
    })
}

/// `hermes_cli.projects_db:_main_clone_path`
fn main_clone_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let folders = locals.take("folders");
        let top = call(
            world,
            "hermes_cli.projects_db:git_toplevel",
            Args::new([target.clone()]),
        )
        .await?;
        if top.is_none() {
            return Ok(Val::None);
        }
        let main = call(
            world,
            "hermes_cli.projects_db:main_checkout",
            Args::new([top.clone()]).with("folders", folders.clone()),
        )
        .await?;
        if equal(
            world,
            &call(world, "posixpath:normcase", Args::new([main.clone()])).await?,
            &call(world, "posixpath:normcase", Args::new([top.clone()])).await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let rel = call(
            world,
            "posixpath:relpath",
            Args::new([
                call(world, "posixpath:realpath", Args::new([target.clone()])).await?,
                top.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.projects_db:_normalize_path",
            Args::new([
                if equal(world, &rel, &world.look_up("os:curdir").await?).await? {
                    main.clone()
                } else {
                    call(
                        world,
                        "posixpath:join",
                        Args::new([main.clone(), rel.clone()]),
                    )
                    .await?
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.projects_db:project_for_path`
fn project_for_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let path = locals.take("path");
        let include_archived = locals.take("include_archived");
        let profile = locals.take("profile");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = path.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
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
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let name = call(
            world,
            "hermes_cli.projects_db:_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT pf.project_id AS pid, pf.path AS folder, p.archived FROM project_folders pf JOIN projects p ON p.id = pf.project_id WHERE EXISTS (SELECT 1 FROM project_agents pa WHERE pa.project_id = pf.project_id AND pa.profile = ?)"), Val::tuple([name.clone()])])).await?, "fetchall", Args::default()).await?;
        let folders = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                if !(world.is_true(&include_archived).await?
                    || !(world
                        .is_true(&item(world, &r, &text("archived")).await?)
                        .await?))
                {
                    continue;
                }
                all_2.push(Val::tuple([
                    item(world, &r, &text("folder")).await?,
                    item(world, &r, &text("pid")).await?,
                ]));
            }
            all_2
        });
        let owner = world.closure(
            "hermes_cli.projects_db:project_for_path.<locals>.owner",
            &[],
            project_for_path_owner,
            vec![
                Param {
                    name: "target",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "candidates",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        let target = call(
            world,
            "hermes_cli.projects_db:_normalize_path",
            Args::new([path.clone()]),
        )
        .await?;
        let mut pid = world
            .call(
                &owner,
                "__call__",
                Args::new([target.clone(), folders.clone()]),
            )
            .await?;
        if !world.is_true(&pid).await? && world.is_true(&folders).await? {
            let main_path = call(
                world,
                "hermes_cli.projects_db:_main_clone_path",
                Args::new([
                    target.clone(),
                    list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &rows).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let r = thing_7;
                            all_5.push(item(world, &r, &text("folder")).await?);
                        }
                        all_5
                    }),
                ]),
            )
            .await?;
            if world.is_true(&main_path).await? {
                pid = world
                    .call(
                        &owner,
                        "__call__",
                        Args::new([
                            main_path.clone(),
                            list({
                                let mut all_8 = Vec::new();
                                let mut each_9 = Each::of(world, &folders).await?;
                                while let Some(thing_10) = each_9.next(world).await? {
                                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                                    let folder = part_11;
                                    let pid_2 = part_12;
                                    all_8.push(Val::tuple([
                                        call(
                                            world,
                                            "posixpath:realpath",
                                            Args::new([folder.clone()]),
                                        )
                                        .await?,
                                        pid_2.clone(),
                                    ]));
                                }
                                all_8
                            }),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(if world.is_true(&pid).await? {
            call(
                world,
                "hermes_cli.projects_db:get_project",
                Args::new([conn.clone(), pid.clone()]).with("profile", profile.clone()),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.projects_db:project_for_path.<locals>.owner`
fn project_for_path_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let candidates = locals.take("candidates");
        let matches = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &candidates).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let folder = part_4;
                    let pid = part_5;
                    if !((equal(world, &target, &folder).await?)
                        || world
                            .is_true(
                                &world
                                    .call(
                                        &target,
                                        "startswith",
                                        Args::new([op(
                                            world,
                                            Op::Add,
                                            &world
                                                .call(&folder, "rstrip", Args::new([text("/\\")]))
                                                .await?,
                                            &world.look_up("os:sep").await?,
                                        )
                                        .await?]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_1.push(Val::tuple([folder.clone(), pid.clone()]));
                }
                all_1
            }))
            .await?;
        item(world, &call(world, "builtins:max", Args::new([matches.clone()]).with("key", world.closure("hermes_cli.projects_db:project_for_path.<locals>.owner.<locals>.<lambda>", &[], project_for_path_owner_lambda, vec![Param { name: "match", kind: "", default: None }], &[])).with("default", Val::tuple([text(""), Val::None]))).await?, &Val::Int(1)).await
    })
}

/// `hermes_cli.projects_db:project_for_path.<locals>.owner.<locals>.<lambda>`
fn project_for_path_owner_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok(call(
            world,
            "builtins:len",
            Args::new([item(world, &match_, &Val::Int(0)).await?]),
        )
        .await?)
    })
}

/// `hermes_cli.projects_db:branch_name_for`
fn branch_name_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project = locals.take("project");
        let task_id = locals.take("task_id");
        let title = locals.take("title");
        let base = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &{
                    let first_2 = world.get(&project, "slug").await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        call(
                            world,
                            "hermes_cli.projects_db:_slugify",
                            Args::new([world.get(&project, "name").await?]),
                        )
                        .await?
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/");
            shown_1 += &shown(world, &task_id, ' ', "").await?;
            Val::from(shown_1)
        };
        let tslug = if world.is_true(&title).await? {
            world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &world
                                            .look_up("hermes_cli.projects_db:_BRANCH_SAFE_RE")
                                            .await?,
                                        "sub",
                                        Args::new([
                                            text("-"),
                                            world
                                                .call(
                                                    &world
                                                        .call(
                                                            &call(
                                                                world,
                                                                "builtins:str",
                                                                Args::new([title.clone()]),
                                                            )
                                                            .await?,
                                                            "strip",
                                                            Args::default(),
                                                        )
                                                        .await?,
                                                    "lower",
                                                    Args::default(),
                                                )
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                "strip",
                                Args::new([text("-")]),
                            )
                            .await?,
                        &slice(world, Val::None, Val::Int(40), Val::None).await?,
                    )
                    .await?,
                    "strip",
                    Args::new([text("-")]),
                )
                .await?
        } else {
            text("")
        };
        Ok(if world.is_true(&tslug).await? {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &base, ' ', "").await?;
                shown_3.push_str("-");
                shown_3 += &shown(world, &tslug, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            base.clone()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.projects_db:shared_projects_root",
        shared_projects_root
    ),
    code!("hermes_cli.projects_db:current_profile", current_profile),
    code!("hermes_cli.projects_db:_profile_name", profile_name),
    code!("hermes_cli.projects_db:_table_exists", table_exists),
    code!("hermes_cli.projects_db:_legacy_value", legacy_value),
    code!(
        "hermes_cli.projects_db:_migration_signature",
        migration_signature
    ),
    code!(
        "hermes_cli.projects_db:_backfill_legacy_rows",
        backfill_legacy_rows
    ),
    code!("hermes_cli.projects_db:_migration_slug", migration_slug),
    code!(
        "hermes_cli.projects_db:_import_legacy_profile",
        import_legacy_profile
    ),
    code!(
        "hermes_cli.projects_db:_maybe_migrate_profile",
        maybe_migrate_profile
    ),
    code!("hermes_cli.projects_db:_slugify", slugify),
    code!("hermes_cli.projects_db:normalize_slug", normalize_slug),
    code!("hermes_cli.projects_db:_now", now),
    code!("hermes_cli.projects_db:_normalize_path", normalize_path),
    code!("hermes_cli.projects_db:connect", connect),
    code!(
        "hermes_cli.projects_db:connect.<locals>._initialize",
        connect_initialize
    ),
    code!("hermes_cli.projects_db:connect_closing", connect_closing),
    code!(
        "hermes_cli.projects_db:ProjectFolder.to_dict",
        project_folder_to_dict
    ),
    code!("hermes_cli.projects_db:Project.to_dict", project_to_dict),
    code!("hermes_cli.projects_db:_project_agents", project_agents),
    code!("hermes_cli.projects_db:_load_project", load_project),
    code!("hermes_cli.projects_db:_unique_slug", unique_slug),
    code!("hermes_cli.projects_db:_primary_path_key", primary_path_key),
    code!(
        "hermes_cli.projects_db:find_by_primary_path",
        find_by_primary_path
    ),
    code!(
        "hermes_cli.projects_db:_canonical_agent_names",
        canonical_agent_names
    ),
    code!("hermes_cli.projects_db:create_project", create_project),
    code!("hermes_cli.projects_db:list_projects", list_projects),
    code!("hermes_cli.projects_db:_open_project_row", open_project_row),
    code!(
        "hermes_cli.projects_db:is_active_project_id",
        is_active_project_id
    ),
    code!(
        "hermes_cli.projects_db:active_project_primary_path",
        active_project_primary_path
    ),
    code!("hermes_cli.projects_db:get_project", get_project),
    code!(
        "hermes_cli.projects_db:_profile_project_rows",
        profile_project_rows
    ),
    code!("hermes_cli.projects_db:_profile_project", profile_project),
    code!(
        "hermes_cli.projects_db:get_profile_project",
        get_profile_project
    ),
    code!("hermes_cli.projects_db:update_project", update_project),
    code!("hermes_cli.projects_db:_execute_rowcount", execute_rowcount),
    code!("hermes_cli.projects_db:add_folder", add_folder),
    code!("hermes_cli.projects_db:remove_folder", remove_folder),
    code!(
        "hermes_cli.projects_db:_set_primary_locked",
        set_primary_locked
    ),
    code!("hermes_cli.projects_db:set_primary", set_primary),
    code!("hermes_cli.projects_db:archive_project", archive_project),
    code!("hermes_cli.projects_db:restore_project", restore_project),
    code!("hermes_cli.projects_db:delete_project", delete_project),
    code!(
        "hermes_cli.projects_db:set_project_agents",
        set_project_agents
    ),
    code!(
        "hermes_cli.projects_db:_read_agent_projects",
        read_agent_projects
    ),
    code!(
        "hermes_cli.projects_db:_read_agent_projects.<locals>.snapshot_of",
        read_agent_projects_snapshot_of
    ),
    code!(
        "hermes_cli.projects_db:clone_profile_projects",
        clone_profile_projects
    ),
    code!("hermes_cli.projects_db:detach_profile", detach_profile),
    code!(
        "hermes_cli.projects_db:rename_profile_agents",
        rename_profile_agents
    ),
    code!(
        "hermes_cli.projects_db:try_detach_profile",
        try_detach_profile
    ),
    code!(
        "hermes_cli.projects_db:try_rename_profile_agents",
        try_rename_profile_agents
    ),
    code!(
        "hermes_cli.projects_db:_upsert_meta_locked",
        upsert_meta_locked
    ),
    code!("hermes_cli.projects_db:_get_meta", get_meta),
    code!("hermes_cli.projects_db:set_active", set_active),
    code!("hermes_cli.projects_db:get_active_id", get_active_id),
    code!("hermes_cli.projects_db:_policy_slot", policy_slot),
    code!(
        "hermes_cli.projects_db:get_discovery_policy_key",
        get_discovery_policy_key
    ),
    code!(
        "hermes_cli.projects_db:_clear_repos_locked",
        clear_repos_locked
    ),
    code!(
        "hermes_cli.projects_db:reconcile_discovered_repos_policy",
        reconcile_discovered_repos_policy
    ),
    code!(
        "hermes_cli.projects_db:clear_discovered_repos",
        clear_discovered_repos
    ),
    code!(
        "hermes_cli.projects_db:record_discovered_repos",
        record_discovered_repos
    ),
    code!(
        "hermes_cli.projects_db:list_discovered_repos",
        list_discovered_repos
    ),
    code!("hermes_cli.projects_db:_main_clone_path", main_clone_path),
    code!("hermes_cli.projects_db:project_for_path", project_for_path),
    code!(
        "hermes_cli.projects_db:project_for_path.<locals>.owner",
        project_for_path_owner
    ),
    code!(
        "hermes_cli.projects_db:project_for_path.<locals>.owner.<locals>.<lambda>",
        project_for_path_owner_lambda
    ),
    code!("hermes_cli.projects_db:branch_name_for", branch_name_for),
];
