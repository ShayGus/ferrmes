//! `persistence_assembly` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence_assembly:store_schema_version`
fn store_schema_version(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schema_version = world
            .look_up("persistence.sqlite._schema_ddl:SCHEMA_VERSION")
            .await?;
        call(world, "builtins:int", Args::new([schema_version.clone()])).await
    })
}

/// `persistence_assembly:transcript_write_patience_s`
fn transcript_write_patience_s(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let storeholder = world
            .look_up("persistence.sqlite._holder:StoreHolder")
            .await?;
        world
            .get(&storeholder, "_TRANSCRIPT_WRITE_PATIENCE_S")
            .await
    })
}

/// `persistence_assembly:Persistence.__init__`
fn persistence_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope = locals.take("scope");
        let read_only = locals.take("read_only");
        let bind = locals.take("bind");
        let release = locals.take("release");
        world.set(&this, "scope", scope.clone()).await?;
        world.set(&this, "read_only", read_only.clone()).await?;
        world.set(&this, "_bind", bind.clone()).await?;
        world.set(&this, "_release", release.clone()).await?;
        world.set(&this, "_store", Val::None).await?;
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence_assembly:Persistence.__getattr__`
fn persistence_getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        if !contains(
            world,
            &world.look_up("persistence_assembly:_FORWARDED").await?,
            &name,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(world, "builtins:AttributeError", Args::new([name.clone()])).await?,
            )
            .await);
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                world.call(&this, "_bound_store", Args::default()).await?,
                name.clone(),
            ]),
        )
        .await
    })
}

/// `persistence_assembly:Persistence.require_open`
fn persistence_require_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_release").await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("persistence handle used after close")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence_assembly:Persistence._bound_store`
fn persistence_bound_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.call(&this, "require_open", Args::default()).await?;
            if world.get(&this, "_store").await?.is_none() {
                world
                    .set(
                        &this,
                        "_store",
                        world.call(&this, "_bind", Args::default()).await?,
                    )
                    .await?;
            }
            return Ok(Flow::Return(world.get(&this, "_store").await?));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence_assembly:Persistence.serves_same_store`
fn persistence_serves_same_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        world
            .call(
                &world.call(&this, "_bound_store", Args::default()).await?,
                "serves_same_store",
                Args::new([world.call(&other, "_bound_store", Args::default()).await?]),
            )
            .await
    })
}

/// `persistence_assembly:Persistence.close`
fn persistence_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut release = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([world.get(&this, "_release").await?, Val::None]),
            )
            .await?;
            release = part_3;
            world.set(&this, "_release", part_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !release.is_none() {
            world.call(&release, "__call__", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence_assembly:Persistence.__enter__`
fn persistence_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let this = locals.take("self");
        Ok(this.clone())
    })
}

/// `persistence_assembly:Persistence.__exit__`
fn persistence_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "close", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence_assembly:profile_scope`
fn profile_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let home = locals.take("home");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let named_profile_home = world.look_up("hermes_constants:named_profile_home").await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        let mut target = Val::None;
        if !home.is_none() {
            target = call(
                world,
                "persistence_assembly:Path",
                Args::new([home.clone()]),
            )
            .await?;
        } else if !profile.is_none() && (!equal(world, &profile, &text("default")).await?) {
            target = op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?,
                    &text("profiles"),
                )
                .await?,
                &profile,
            )
            .await?;
        } else if equal(world, &profile, &text("default")).await? {
            target = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
        } else {
            target = world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?;
        }
        let canonical = call(
            world,
            "persistence_assembly:_canonical_dir",
            Args::new([target.clone()]),
        )
        .await?;
        let name = world
            .call(
                &profile_name_for_home,
                "__call__",
                Args::new([canonical.clone()]),
            )
            .await?;
        if !name.is_none()
            && (!equal(world, &name, &text("default")).await?)
            && (equal(
                world,
                &{
                    let first_1 = world
                        .call(
                            &named_profile_home,
                            "__call__",
                            Args::new([canonical.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        canonical.clone()
                    }
                },
                &canonical,
            )
            .await?)
        {
            return call(
                world,
                "persistence_assembly:ProfileScope",
                Args::default()
                    .with("profile_dir", canonical.clone())
                    .with("name", name.clone()),
            )
            .await;
        }
        call(
            world,
            "persistence_assembly:ProfileScope",
            Args::default()
                .with("profile_dir", canonical.clone())
                .with("name", text("default")),
        )
        .await
    })
}

/// `persistence_assembly:store_owner_name`
fn store_owner_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let mut done_1 = block(async {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            let root = world
                .call(
                    &world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            let folder = world
                .call(
                    &call(
                        world,
                        "persistence_assembly:Path",
                        Args::new([profile_dir.clone()]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            if equal(world, &folder, &root).await? {
                return Ok(Flow::Return(text("default")));
            }
            if (equal(
                world,
                &world.get(&folder, "parent").await?,
                &op(world, Op::Div, &root, &text("profiles")).await?,
            )
            .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "re:fullmatch",
                            Args::new([
                                text("[a-z0-9][a-z0-9_-]{0,63}"),
                                world.get(&folder, "name").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(world.get(&folder, "name").await?));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "logging:getLogger",
                                Args::new([text("hermes_state")]),
                            )
                            .await?,
                            "debug",
                            Args::new([text("own-profile derivation failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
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

/// `persistence_assembly:_provider_for_home`
fn provider_for_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let mut section = Val::None;
        if equal(
            world,
            &world
                .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                .await?,
            &world
                .call(
                    &hermes_home_key,
                    "__call__",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?,
        )
        .await?
        {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            section = world
                .call(
                    &world
                        .call(&load_config_readonly, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([text("persistence")]),
                )
                .await?;
        } else {
            let config_path = op(world, Op::Div, &home, &text("config.yaml")).await?;
            let load_yaml_file_readonly = world.look_up("utils:load_yaml_file_readonly").await?;
            let mut loaded = Val::None;
            let mut done_1 = block(async {
                loaded = world
                    .call(
                        &load_yaml_file_readonly,
                        "__call__",
                        Args::new([config_path.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        loaded = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
            if world
                .is_instance(&loaded, &world.name("builtins:dict")?)
                .await?
            {
                section = world
                    .call(&loaded, "get", Args::new([text("persistence")]))
                    .await?;
            }
        }
        let mut provider = text("sqlite");
        if world
            .is_instance(&section, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&section, "get", Args::new([text("provider")]))
                        .await?,
                )
                .await?
        {
            provider = call(
                world,
                "builtins:str",
                Args::new([item(world, &section, &text("provider")).await?]),
            )
            .await?;
        }
        if !contains(
            world,
            &world
                .look_up("persistence_assembly:_KNOWN_PROVIDERS")
                .await?,
            &provider,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("unknown persistence provider ");
                        shown_3 += &shown(world, &provider, 'r', "").await?;
                        shown_3.push_str(" for ");
                        shown_3 += &shown(world, &home, ' ', "").await?;
                        shown_3.push_str(" (known: ");
                        shown_3 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world
                                        .look_up("persistence_assembly:_KNOWN_PROVIDERS")
                                        .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(provider.clone())
    })
}

/// `persistence_assembly:_assemble`
fn assemble(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let stores = locals.take("stores");
        let read_only = locals.take("read_only");
        let read_patience_s = locals.take("read_patience_s");
        let check_drift = locals.take("check_drift");
        let record_init_error = locals.take("record_init_error");
        if equal(world, &provider, &text("sqlite")).await? {
            let sqlitebackend = world.look_up("persistence.sqlite:SQLiteBackend").await?;
            return world
                .call(
                    &sqlitebackend,
                    "__call__",
                    Args::new([stores.clone()])
                        .with("read_only", read_only.clone())
                        .with("read_patience_s", read_patience_s.clone())
                        .with("check_drift", check_drift.clone())
                        .with("record_init_error", record_init_error.clone()),
                )
                .await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("unknown persistence provider ");
                    shown_1 += &shown(world, &provider, 'r', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence_assembly:_state_db`
fn state_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        op(
            world,
            Op::Div,
            &call(
                world,
                "persistence_assembly:Path",
                Args::new([world.get(&scope, "hermes_home_key").await?]),
            )
            .await?,
            &text("state.db"),
        )
        .await
    })
}

/// `persistence_assembly:_bind_shared`
fn bind_shared(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        let entry = locals.take("entry");
        let mut backend = Val::None;
        let scope_1 = world.look_up("persistence_assembly:_cache_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if item(world, &entry, &Val::Int(0)).await?.is_none() {
                put_item(
                    world,
                    &entry,
                    &Val::Int(0),
                    call(
                        world,
                        "persistence_assembly:_assemble",
                        Args::new([
                            call(
                                world,
                                "persistence_assembly:_provider_for_home",
                                Args::new([world.get(&scope, "profile_dir").await?]),
                            )
                            .await?,
                            {
                                let new_3 = NewDict::default();
                                new_3.put(
                                    world.get(&scope, "hermes_home_key").await?,
                                    call(
                                        world,
                                        "persistence_assembly:_state_db",
                                        Args::new([scope.clone()]),
                                    )
                                    .await?,
                                );
                                new_3.done()
                            },
                        ]),
                    )
                    .await?,
                )
                .await?;
            }
            backend = item(world, &entry, &Val::Int(0)).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        world
            .call(&backend, "open", Args::new([scope.clone()]))
            .await
    })
}

/// `persistence_assembly:_release_shared`
fn release_shared(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let entry = locals.take("entry");
        let scope_1 = world.look_up("persistence_assembly:_cache_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = entry.clone();
            let index_4 = Val::Int(1);
            let new = change(
                world,
                Op::Sub,
                &item(world, &own_3, &index_4).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_3, &index_4, new).await?;
            if (ordered(
                world,
                &item(world, &entry, &Val::Int(1)).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                || (!is_same(
                    &world
                        .call(
                            &world.look_up("persistence_assembly:_shared").await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    &entry,
                ))
            {
                return Ok(Flow::Return(Val::None));
            }
            remove_item(
                world,
                &world.look_up("persistence_assembly:_shared").await?,
                &key,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !item(world, &entry, &Val::Int(0)).await?.is_none() {
            world
                .call(
                    &item(world, &entry, &Val::Int(0)).await?,
                    "close",
                    Args::default(),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence_assembly:open_persistence`
fn open_persistence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.shared("scope");
        let eager = locals.take("eager");
        let key = Shared::of(world.get(&scope.get(), "hermes_home_key").await?);
        let entry = Shared::of(Val::None);
        let scope_1 = world.look_up("persistence_assembly:_cache_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            entry.set(
                world
                    .call(
                        &world.look_up("persistence_assembly:_shared").await?,
                        "setdefault",
                        Args::new([key.get(), list(vec![Val::None, Val::Int(0)])]),
                    )
                    .await?,
            );
            let own_3 = entry.get();
            let index_4 = Val::Int(1);
            let new = change(
                world,
                Op::Add,
                &item(world, &own_3, &index_4).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_3, &index_4, new).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let persistence = call(
            world,
            "persistence_assembly:Persistence",
            Args::new([scope.get()])
                .with("read_only", Val::Bool(false))
                .with(
                    "bind",
                    world.closure(
                        "persistence_assembly:open_persistence.<locals>.<lambda>",
                        &[],
                        open_persistence_lambda,
                        vec![],
                        &[("entry", &entry), ("scope", &scope)],
                    ),
                )
                .with(
                    "release",
                    world.closure(
                        "persistence_assembly:open_persistence.<locals>.<lambda>",
                        &[],
                        open_persistence_lambda_2,
                        vec![],
                        &[("entry", &entry), ("key", &key)],
                    ),
                ),
        )
        .await?;
        if world.is_true(&eager).await? {
            let mut done_5 = block(async {
                world.call(&persistence, "ready", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                    done_5 = block(async {
                        world.call(&persistence, "close", Args::default()).await?;
                        return Err(error_6.clone());
                    })
                    .await;
                }
            }
            done_5?;
        }
        Ok(persistence.clone())
    })
}

/// `persistence_assembly:open_persistence.<locals>.<lambda>`
fn open_persistence_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        let scope = locals.shared("scope");
        Ok(call(
            world,
            "persistence_assembly:_bind_shared",
            Args::new([scope.get(), entry.get()]),
        )
        .await?)
    })
}

/// `persistence_assembly:open_persistence.<locals>.<lambda>`
fn open_persistence_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        let key = locals.shared("key");
        Ok(call(
            world,
            "persistence_assembly:_release_shared",
            Args::new([key.get(), entry.get()]),
        )
        .await?)
    })
}

/// `persistence_assembly:open_persistence_reader`
fn open_persistence_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let patience_s = locals.shared("patience_s");
        let check_drift = locals.shared("check_drift");
        let record_init_error = locals.shared("record_init_error");
        let path = if world
            .is_instance(&target, &world.look_up("persistence_assembly:Path").await?)
            .await?
            && ((equal(world, &world.get(&target, "name").await?, &text("state.db")).await?)
                || world
                    .is_true(&world.call(&target, "is_file", Args::default()).await?)
                    .await?)
        {
            target.clone()
        } else {
            Val::None
        };
        let scope = Shared::of(Val::None);
        if world
            .is_instance(&target, &world.look_up("persistence_assembly:Path").await?)
            .await?
        {
            scope.set(
                call(
                    world,
                    "persistence_assembly:profile_scope",
                    Args::default().with(
                        "home",
                        if !path.is_none() {
                            world.get(&path, "parent").await?
                        } else {
                            target.clone()
                        },
                    ),
                )
                .await?,
            );
        } else {
            scope.set(
                call(
                    world,
                    "persistence_assembly:profile_scope",
                    Args::new([target.clone()]),
                )
                .await?,
            );
        }
        let store = Shared::of(if !path.is_none() {
            world
                .call(
                    &world.call(&path, "expanduser", Args::default()).await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(false)),
                )
                .await?
        } else {
            call(
                world,
                "persistence_assembly:_state_db",
                Args::new([scope.get()]),
            )
            .await?
        });
        let backends = Shared::of(list(vec![]));
        let bind = world.closure(
            "persistence_assembly:open_persistence_reader.<locals>.bind",
            &[],
            open_persistence_reader_bind,
            vec![],
            &[
                ("backends", &backends),
                ("check_drift", &check_drift),
                ("patience_s", &patience_s),
                ("record_init_error", &record_init_error),
                ("scope", &scope),
                ("store", &store),
            ],
        );
        let release = world.closure(
            "persistence_assembly:open_persistence_reader.<locals>.release",
            &[],
            open_persistence_reader_release,
            vec![],
            &[("backends", &backends)],
        );
        let scope_1 = call(
            world,
            "persistence_assembly:Persistence",
            Args::new([scope.get()])
                .with("read_only", Val::Bool(true))
                .with("bind", bind.clone())
                .with("release", release.clone()),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let handle = entered_3;
            locals.give(handle.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence_assembly:open_persistence_reader.<locals>.bind`
fn open_persistence_reader_bind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backends = locals.shared("backends");
        let check_drift = locals.shared("check_drift");
        let patience_s = locals.shared("patience_s");
        let record_init_error = locals.shared("record_init_error");
        let scope = locals.shared("scope");
        let store = locals.shared("store");
        let backend = call(
            world,
            "persistence_assembly:_assemble",
            Args::new([
                call(
                    world,
                    "persistence_assembly:_provider_for_home",
                    Args::new([world.get(&scope.get(), "profile_dir").await?]),
                )
                .await?,
                {
                    let new_1 = NewDict::default();
                    new_1.put(
                        world.get(&scope.get(), "hermes_home_key").await?,
                        store.get(),
                    );
                    new_1.done()
                },
            ])
            .with("read_only", Val::Bool(true))
            .with("read_patience_s", patience_s.get())
            .with("check_drift", check_drift.get())
            .with("record_init_error", record_init_error.get()),
        )
        .await?;
        world
            .call(&backends.get(), "append", Args::new([backend.clone()]))
            .await?;
        world.call(&backend, "open", Args::new([scope.get()])).await
    })
}

/// `persistence_assembly:open_persistence_reader.<locals>.release`
fn open_persistence_reader_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backends = locals.shared("backends");
        let mut each_1 = Each::of(world, &backends.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let backend = thing_2;
            world.call(&backend, "close", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence_assembly:open_long_read`
fn open_long_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let patience_s = locals.shared("patience_s");
        let path = Shared::of(
            if world
                .is_instance(
                    &db,
                    &world.look_up("persistence_assembly:Persistence").await?,
                )
                .await?
                && !(world.is_true(&world.get(&db, "read_only").await?).await?)
            {
                call(
                    world,
                    "persistence_assembly:store_location",
                    Args::new([world.get(&db, "scope").await?]),
                )
                .await?
            } else {
                Val::None
            },
        );
        if !path.get().is_none() {
            world.call(&db, "require_open", Args::default()).await?;
        }
        if path.get().is_none()
            || !(world
                .is_true(&world.call(&path.get(), "is_file", Args::default()).await?)
                .await?)
        {
            locals.give(db.clone()).await?;
            return Ok(Val::None);
        }
        let mut provider = Val::None;
        let mut done_1 = block(async {
            provider = call(
                world,
                "persistence_assembly:_provider_for_home",
                Args::new([world.get(&db, "scope.profile_dir").await?]),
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    locals.give(db.clone()).await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !equal(world, &provider, &text("sqlite")).await? {
            locals.give(db.clone()).await?;
            return Ok(Val::None);
        }
        let side_reader = world
            .look_up("persistence.sqlite.long_read:side_reader")
            .await?;
        let scope_3 = world
            .call(
                &side_reader,
                "__call__",
                Args::new([
                    path.get(),
                    world.closure(
                        "persistence_assembly:open_long_read.<locals>.<lambda>",
                        &[],
                        open_long_read_lambda,
                        vec![],
                        &[("path", &path), ("patience_s", &patience_s)],
                    ),
                    world.closure(
                        "persistence_assembly:open_long_read.<locals>.<lambda>",
                        &[],
                        open_long_read_lambda_2,
                        vec![Param {
                            name: "r",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ]),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let reader = entered_5;
            locals
                .give(if reader.is_none() {
                    db.clone()
                } else {
                    reader.clone()
                })
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        Ok(Val::None)
    })
}

/// `persistence_assembly:open_long_read.<locals>.<lambda>`
fn open_long_read_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        let patience_s = locals.shared("patience_s");
        Ok(call(
            world,
            "persistence_assembly:open_persistence_reader",
            Args::new([path.get()])
                .with("patience_s", patience_s.get())
                .with("record_init_error", Val::Bool(false)),
        )
        .await?)
    })
}

/// `persistence_assembly:open_long_read.<locals>.<lambda>`
fn open_long_read_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        Ok(world.call(&r, "_bound_store", Args::default()).await?)
    })
}

/// `persistence_assembly:_admin_door`
fn admin_door(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let stores = locals.take("stores");
        let read_only = locals.take("read_only");
        let open_admin = locals.take("open_admin");
        let backend = call(
            world,
            "persistence_assembly:_assemble",
            Args::new([provider.clone(), stores.clone()]).with("read_only", read_only.clone()),
        )
        .await?;
        if !(world
            .is_true(&world.get(&backend, "capabilities.physical_admin").await?)
            .await?)
        {
            world.call(&backend, "close", Args::default()).await?;
            return call(
                world,
                "persistence_assembly:AdminUnsupported",
                Args::new([
                    world.look_up("persistence_assembly:PHYSICAL_ADMIN").await?,
                    provider.clone(),
                ]),
            )
            .await;
        }
        world
            .call(&open_admin, "__call__", Args::new([backend.clone()]))
            .await
    })
}

/// `persistence_assembly:open_store_admin`
fn open_store_admin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.shared("target");
        let read_only = locals.shared("read_only");
        let mut provider = locals.take("provider");
        let mut scope = Val::None;
        let mut path = Val::None;
        if world
            .is_instance(
                &target.get(),
                &world.look_up("persistence_assembly:ProfileScope").await?,
            )
            .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    target.get(),
                    call(
                        world,
                        "persistence_assembly:_state_db",
                        Args::new([target.get()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            scope = part_1;
            path = part_2;
            provider = call(
                world,
                "persistence_assembly:_provider_for_home",
                Args::new([world.get(&scope, "profile_dir").await?]),
            )
            .await?;
        } else {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            path = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "persistence_assembly:Path",
                                Args::new([target.get()]),
                            )
                            .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(false)),
                )
                .await?;
            scope = call(
                world,
                "persistence_assembly:profile_scope",
                Args::default().with("home", world.get(&path, "parent").await?),
            )
            .await?;
            if provider.is_none() {
                provider = call(
                    world,
                    "persistence_assembly:_provider_for_home",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            }
        }
        call(
            world,
            "persistence_assembly:_admin_door",
            Args::new([
                provider.clone(),
                {
                    let new_3 = NewDict::default();
                    new_3.put(world.get(&scope, "hermes_home_key").await?, path.clone());
                    new_3.done()
                },
                read_only.get(),
                world.closure(
                    "persistence_assembly:open_store_admin.<locals>.<lambda>",
                    &[],
                    open_store_admin_lambda,
                    vec![Param {
                        name: "backend",
                        kind: "",
                        default: None,
                    }],
                    &[("read_only", &read_only), ("target", &target)],
                ),
            ]),
        )
        .await
    })
}

/// `persistence_assembly:open_store_admin.<locals>.<lambda>`
fn open_store_admin_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let read_only = locals.shared("read_only");
        let target = locals.shared("target");
        Ok(world
            .call(
                &backend,
                "open_store_admin",
                Args::new([target.get()]).with("read_only", read_only.get()),
            )
            .await?)
    })
}

/// `persistence_assembly:open_profile_repair`
fn open_profile_repair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.shared("scope");
        let read_only = locals.shared("read_only");
        call(
            world,
            "persistence_assembly:_admin_door",
            Args::new([
                call(
                    world,
                    "persistence_assembly:_provider_for_home",
                    Args::new([world.get(&scope.get(), "profile_dir").await?]),
                )
                .await?,
                {
                    let new_1 = NewDict::default();
                    new_1.put(
                        world.get(&scope.get(), "hermes_home_key").await?,
                        call(
                            world,
                            "persistence_assembly:_state_db",
                            Args::new([scope.get()]),
                        )
                        .await?,
                    );
                    new_1.done()
                },
                read_only.get(),
                world.closure(
                    "persistence_assembly:open_profile_repair.<locals>.<lambda>",
                    &[],
                    open_profile_repair_lambda,
                    vec![Param {
                        name: "backend",
                        kind: "",
                        default: None,
                    }],
                    &[("read_only", &read_only), ("scope", &scope)],
                ),
            ]),
        )
        .await
    })
}

/// `persistence_assembly:open_profile_repair.<locals>.<lambda>`
fn open_profile_repair_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let read_only = locals.shared("read_only");
        let scope = locals.shared("scope");
        Ok(world
            .call(
                &backend,
                "open_profile_repair",
                Args::new([scope.get()]).with("read_only", read_only.get()),
            )
            .await?)
    })
}

/// `persistence_assembly:store_home_key`
fn store_home_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        if world
            .is_instance(
                &store,
                &world.look_up("persistence_assembly:Persistence").await?,
            )
            .await?
        {
            return world.get(&store, "scope.hermes_home_key").await;
        }
        let path = call(
            world,
            "builtins:getattr",
            Args::new([store.clone(), text("db_path"), Val::None]),
        )
        .await?;
        if path.is_none() {
            return Ok(Val::None);
        }
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        world
            .call(
                &hermes_home_key,
                "__call__",
                Args::new([world
                    .get(
                        &call(
                            world,
                            "persistence_assembly:Path",
                            Args::new([path.clone()]),
                        )
                        .await?,
                        "parent",
                    )
                    .await?]),
            )
            .await
    })
}

/// `persistence_assembly:store_location`
fn store_location(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        call(
            world,
            "persistence_assembly:_state_db",
            Args::new([scope.clone()]),
        )
        .await
    })
}

/// `persistence_assembly:storage_health`
fn storage_health(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        let sqlitestoragehealth = world
            .look_up("persistence.sqlite.services:SQLiteStorageHealth")
            .await?;
        world
            .call(
                &sqlitestoragehealth,
                "__call__",
                Args::new([call(
                    world,
                    "persistence_assembly:_state_db",
                    Args::new([scope.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `persistence_assembly:store_exists`
fn store_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        Ok(Val::Bool(
            !equal(
                world,
                &world
                    .get(
                        &world
                            .call(
                                &call(
                                    world,
                                    "persistence_assembly:storage_health",
                                    Args::new([scope.clone()]),
                                )
                                .await?,
                                "probe",
                                Args::default(),
                            )
                            .await?,
                        "detail",
                    )
                    .await?,
                &text("not initialized"),
            )
            .await?,
        ))
    })
}

/// `persistence_assembly:live_stores`
fn live_stores(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sqlitebackend = world.look_up("persistence.sqlite:SQLiteBackend").await?;
        let registry = world.look_up("persistence.sqlite._registry").await?;
        let scope_1 = world
            .call(&registry, "borrow_live_shared_session_dbs", Args::default())
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holders = entered_3;
            let handles = list(vec![]);
            let mut each_4 = Each::of(world, &holders).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let holder = thing_5;
                let scope = call(
                    world,
                    "persistence_assembly:profile_scope",
                    Args::default().with(
                        "home",
                        world
                            .get(
                                &call(
                                    world,
                                    "persistence_assembly:Path",
                                    Args::new([world.get(&holder, "db_path").await?]),
                                )
                                .await?,
                                "parent",
                            )
                            .await?,
                    ),
                )
                .await?;
                let backend = world
                    .call(
                        &sqlitebackend,
                        "lending",
                        Args::new([world.get(&scope, "hermes_home_key").await?, holder.clone()]),
                    )
                    .await?;
                world
                    .call(
                        &handles,
                        "append",
                        Args::new([call(
                            world,
                            "persistence_assembly:Persistence",
                            Args::new([scope.clone()])
                                .with("read_only", Val::Bool(false))
                                .with(
                                    "bind",
                                    world.closure(
                                        "persistence_assembly:live_stores.<locals>.<lambda>",
                                        &[],
                                        live_stores_lambda,
                                        vec![
                                            Param {
                                                name: "backend",
                                                kind: "",
                                                default: Some(backend.clone()),
                                            },
                                            Param {
                                                name: "scope",
                                                kind: "",
                                                default: Some(scope.clone()),
                                            },
                                        ],
                                        &[],
                                    ),
                                )
                                .with("release", world.get(&backend, "close").await?),
                        )
                        .await?]),
                    )
                    .await?;
            }
            let done_6 = block(async {
                locals.give(handles.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                let mut each_8 = Each::of(world, &handles).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let handle = thing_9;
                    world.call(&handle, "close", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await?;
            done_6?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence_assembly:live_stores.<locals>.<lambda>`
fn live_stores_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let scope = locals.take("scope");
        Ok(world
            .call(&backend, "open", Args::new([scope.clone()]))
            .await?)
    })
}

/// `persistence_assembly:close_stores_under`
fn close_stores_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let registry = world.look_up("persistence.sqlite._registry").await?;
        world
            .call(&registry, "close_all_under", Args::new([directory.clone()]))
            .await
    })
}

/// `persistence_assembly:close_all_stores`
fn close_all_stores(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry = world.look_up("persistence.sqlite._registry").await?;
        world.call(&registry, "close_all", Args::default()).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence_assembly:store_schema_version",
        store_schema_version
    ),
    code!(
        "persistence_assembly:transcript_write_patience_s",
        transcript_write_patience_s
    ),
    code!(
        "persistence_assembly:Persistence.__init__",
        persistence_init
    ),
    code!(
        "persistence_assembly:Persistence.__getattr__",
        persistence_getattr
    ),
    code!(
        "persistence_assembly:Persistence.require_open",
        persistence_require_open
    ),
    code!(
        "persistence_assembly:Persistence._bound_store",
        persistence_bound_store
    ),
    code!(
        "persistence_assembly:Persistence.serves_same_store",
        persistence_serves_same_store
    ),
    code!("persistence_assembly:Persistence.close", persistence_close),
    code!(
        "persistence_assembly:Persistence.__enter__",
        persistence_enter
    ),
    code!(
        "persistence_assembly:Persistence.__exit__",
        persistence_exit
    ),
    code!("persistence_assembly:profile_scope", profile_scope),
    code!("persistence_assembly:store_owner_name", store_owner_name),
    code!("persistence_assembly:_provider_for_home", provider_for_home),
    code!("persistence_assembly:_assemble", assemble),
    code!("persistence_assembly:_state_db", state_db),
    code!("persistence_assembly:_bind_shared", bind_shared),
    code!("persistence_assembly:_release_shared", release_shared),
    code!("persistence_assembly:open_persistence", open_persistence),
    code!(
        "persistence_assembly:open_persistence_reader",
        open_persistence_reader
    ),
    code!(
        "persistence_assembly:open_persistence_reader.<locals>.bind",
        open_persistence_reader_bind
    ),
    code!(
        "persistence_assembly:open_persistence_reader.<locals>.release",
        open_persistence_reader_release
    ),
    code!("persistence_assembly:open_long_read", open_long_read),
    code!("persistence_assembly:_admin_door", admin_door),
    code!("persistence_assembly:open_store_admin", open_store_admin),
    code!(
        "persistence_assembly:open_store_admin.<locals>.<lambda>",
        open_store_admin_lambda
    ),
    code!(
        "persistence_assembly:open_profile_repair",
        open_profile_repair
    ),
    code!(
        "persistence_assembly:open_profile_repair.<locals>.<lambda>",
        open_profile_repair_lambda
    ),
    code!("persistence_assembly:store_home_key", store_home_key),
    code!("persistence_assembly:store_location", store_location),
    code!("persistence_assembly:storage_health", storage_health),
    code!("persistence_assembly:store_exists", store_exists),
    code!("persistence_assembly:live_stores", live_stores),
    code!(
        "persistence_assembly:live_stores.<locals>.<lambda>",
        live_stores_lambda
    ),
    code!(
        "persistence_assembly:close_stores_under",
        close_stores_under
    ),
    code!("persistence_assembly:close_all_stores", close_all_stores),
];
