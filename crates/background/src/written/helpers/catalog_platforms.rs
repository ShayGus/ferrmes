//! `hermes_cli.catalog_platforms` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.catalog_platforms:_configured`
fn configured(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let home = locals.take("home");
        let home_env = world
            .look_up("hermes_cli.left_core_migration.homes:_home_env")
            .await?;
        let names = world.get(&entry, "capabilities.requires_env").await?;
        Ok({
            let first_5 = call(world, "builtins:bool", Args::new([names.clone()])).await?;
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = true;
                    let mut each_3 = Each::of(world, &names).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let name = thing_4;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &home_env,
                                        "__call__",
                                        Args::new([home.clone(), name.clone()])
                                            .with("process_env", Val::Bool(true)),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            found_1 = false;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `hermes_cli.catalog_platforms:_served_env`
fn served_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugins_listed = world
            .look_up("hermes_cli.left_core_migration.homes:_plugins_listed")
            .await?;
        let collect_directory_manifests = world
            .look_up("hermes_cli.plugins_discovery:collect_directory_manifests")
            .await?;
        let bind_profile_scope = world
            .look_up("agent.runtime_scope:bind_profile_scope")
            .await?;
        let manifest_identity = world
            .look_up("hermes_cli.plugin_identity:manifest_identity")
            .await?;
        let mut manifests = Val::None;
        let scope_1 = world
            .call(
                &bind_profile_scope,
                "__call__",
                Args::new([home.clone()]).with("hydrate_secrets", Val::Bool(false)),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            manifests = world
                .call(&collect_directory_manifests, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let served = call(world, "builtins:set", Args::default()).await?;
        let mut item_ = Val::None;
        let mut name = Val::None;
        let mut each_3 = Each::of(world, &manifests).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let manifest = thing_4;
            if (!equal(
                world,
                &world.get(&manifest, "kind").await?,
                &text("platform"),
            )
            .await?)
                || world
                    .is_true(
                        &item(
                            world,
                            &world
                                .call(
                                    &plugins_listed,
                                    "__call__",
                                    Args::new([
                                        home.clone(),
                                        world
                                            .call(
                                                &manifest_identity,
                                                "__call__",
                                                Args::new([manifest.clone()]),
                                            )
                                            .await?,
                                    ]),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            let mut each_5 = Each::of(world, &world.get(&manifest, "requires_env").await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                item_ = thing_6;
                name = if world
                    .is_instance(&item_, &world.name("builtins:dict")?)
                    .await?
                {
                    world.call(&item_, "get", Args::new([text("name")])).await?
                } else {
                    item_.clone()
                };
                if world
                    .is_instance(&name, &world.name("builtins:str")?)
                    .await?
                {
                    world
                        .call(&served, "add", Args::new([name.clone()]))
                        .await?;
                }
            }
        }
        Ok(served.clone())
    })
}

/// `hermes_cli.catalog_platforms:_catalog_entries`
fn catalog_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let allow_network = locals.take("allow_network");
        let load_catalog = world
            .look_up("hermes_cli.plugin_catalog:load_catalog")
            .await?;
        let load_catalog_cached = world
            .look_up("hermes_cli.plugin_catalog:load_catalog_cached")
            .await?;
        let load_catalog_live = world
            .look_up("hermes_cli.plugin_catalog:load_catalog_live")
            .await?;
        if world.is_true(&allow_network).await? {
            return world
                .call(&load_catalog_live, "__call__", Args::default())
                .await;
        }
        let cached = world
            .call(&load_catalog_cached, "__call__", Args::default())
            .await?;
        Ok(if !cached.is_none() {
            cached.clone()
        } else {
            world
                .call(&load_catalog, "__call__", Args::default())
                .await?
        })
    })
}

/// `hermes_cli.catalog_platforms:_left_core_env`
fn left_core_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &left_core).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let feature = thing_3;
                if !(world
                    .is_true(&world.get(&feature, "platform").await?)
                    .await?)
                {
                    continue;
                }
                let mut each_4 = Each::of(world, &world.get(&feature, "enable_env").await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let name = thing_5;
                    all_1.push(name.clone());
                }
            }
            all_1
        })
        .await
    })
}

/// `hermes_cli.catalog_platforms:pending_entries`
fn pending_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let catalog = locals.take("_catalog");
        let installed_dir = world
            .look_up("hermes_cli.default_plugins:_installed_dir")
            .await?;
        let recorded = world
            .look_up("hermes_cli.default_plugins:_recorded")
            .await?;
        let fetch_allowed = world
            .look_up("hermes_cli.default_plugins:fetch_allowed")
            .await?;
        let left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        let plugins_listed = world
            .look_up("hermes_cli.left_core_migration.homes:_plugins_listed")
            .await?;
        let plugin_identity = world
            .look_up("hermes_cli.plugin_identity:plugin_identity")
            .await?;
        let owned = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &left_core).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let feature = thing_3;
                all_1.push(world.get(&feature, "plugin").await?);
            }
            all_1
        })
        .await?;
        let done = world
            .call(&recorded, "__call__", Args::new([home.clone()]))
            .await?;
        let catalog_2 = if !catalog.is_none() {
            catalog.clone()
        } else {
            call(
                world,
                "hermes_cli.catalog_platforms:_catalog_entries",
                Args::default().with(
                    "allow_network",
                    world
                        .call(&fetch_allowed, "__call__", Args::new([home.clone()]))
                        .await?,
                ),
            )
            .await?
        };
        let candidates = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &catalog_2).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let entry = thing_6;
                if !((equal(
                    world,
                    &world.get(&entry, "category").await?,
                    &text("platform"),
                )
                .await?)
                    && (!contains(world, &owned, &world.get(&entry, "name").await?).await?)
                    && (!contains(world, &done, &world.get(&entry, "name").await?).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.catalog_platforms:_configured",
                                Args::new([entry.clone(), home.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    && (world
                        .call(
                            &installed_dir,
                            "__call__",
                            Args::new([home.clone(), entry.clone()]),
                        )
                        .await?
                        .is_none())
                    && !(world
                        .is_true(
                            &item(
                                world,
                                &world
                                    .call(
                                        &plugins_listed,
                                        "__call__",
                                        Args::new([
                                            home.clone(),
                                            world
                                                .call(
                                                    &plugin_identity,
                                                    "__call__",
                                                    Args::new([world.get(&entry, "name").await?]),
                                                )
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_4.push(entry.clone());
            }
            all_4
        });
        let served = if world.is_true(&candidates).await? {
            op(
                world,
                Op::Or,
                &call(
                    world,
                    "hermes_cli.catalog_platforms:_served_env",
                    Args::new([home.clone()]),
                )
                .await?,
                &call(
                    world,
                    "hermes_cli.catalog_platforms:_left_core_env",
                    Args::default(),
                )
                .await?,
            )
            .await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        Ok(list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &candidates).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let entry = thing_9;
                if !(!(ordered(
                    world,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([world.get(&entry, "capabilities.requires_env").await?]),
                    )
                    .await?,
                    &served,
                    std::cmp::Ordering::is_le,
                )
                .await?))
                {
                    continue;
                }
                all_7.push(entry.clone());
            }
            all_7
        }))
    })
}

/// `hermes_cli.catalog_platforms:recover_in`
fn recover_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let report = locals.take("report");
        let settings_fingerprint = world
            .look_up("hermes_cli.left_core_migration:settings_fingerprint")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let key = world
            .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
            .await?;
        if equal(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.catalog_platforms:_attempted")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?,
            &world
                .call(&settings_fingerprint, "__call__", Args::new([home.clone()]))
                .await?,
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let mut installed = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let before = world
                .call(&settings_fingerprint, "__call__", Args::new([home.clone()]))
                .await?;
            installed = change(
                world,
                Op::Add,
                &installed,
                &call(
                    world,
                    "hermes_cli.catalog_platforms:_recover",
                    Args::new([home.clone()])
                        .with("report", report.clone())
                        .with("seen", seen.clone()),
                )
                .await?,
            )
            .await?;
            let new_3 = world
                .call(&settings_fingerprint, "__call__", Args::new([home.clone()]))
                .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.catalog_platforms:_attempted")
                    .await?,
                &key,
                new_3,
            )
            .await?;
            if equal(
                world,
                &item(
                    world,
                    &world
                        .look_up("hermes_cli.catalog_platforms:_attempted")
                        .await?,
                    &key,
                )
                .await?,
                &before,
            )
            .await?
            {
                break;
            }
        }
        Ok(installed.clone())
    })
}

/// `hermes_cli.catalog_platforms:_recover`
fn recover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let report = locals.shared("report");
        let seen = locals.take("seen");
        let filter_defaults = world
            .look_up("hermes_cli.default_plugins:_filter_defaults")
            .await?;
        let fetch_allowed = world
            .look_up("hermes_cli.default_plugins:fetch_allowed")
            .await?;
        let install_defaults = world
            .look_up("hermes_cli.default_plugins:install_defaults")
            .await?;
        let installer_lock = world
            .look_up("hermes_cli.default_plugins:installer_lock")
            .await?;
        let installing_in_background = world
            .look_up("hermes_cli.default_plugins:installing_in_background")
            .await?;
        let startup_lock_wait = world
            .look_up("hermes_cli.left_core_migration:startup_lock_wait")
            .await?;
        let install_command = world
            .look_up("hermes_cli.memory_provider_migration:_install_command")
            .await?;
        let mut done_1 = block(async {
let allowed = world.call(&fetch_allowed, "__call__", Args::new([home.clone()])).await?;
let offline_catalog = if world.is_true(&allowed).await? { Val::None } else { call(world, "hermes_cli.catalog_platforms:_catalog_entries", Args::default().with("allow_network", Val::Bool(false))).await? };
let entries = list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &call(world, "hermes_cli.catalog_platforms:pending_entries", Args::new([home.clone()]).with("_catalog", offline_catalog.clone())).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let entry_2 = thing_4;
if !(!contains(world, &seen, &world.get(&entry_2, "name").await?).await?) { continue; }
all_2.push(entry_2.clone());
}
all_2 });
world.call(&seen, "update", Args::new([list({ let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &entries).await?;
while let Some(thing_7) = each_6.next(world).await? {
let entry_2 = thing_7;
all_5.push(world.get(&entry_2, "name").await?);
}
all_5 })])).await?;
if !world.is_true(&entries).await? {
return Ok(Flow::Return(list(vec![])));
}
let mut defaults = Val::None;
if world.is_true(&allowed).await? {
let default_entries = world.look_up("hermes_cli.default_plugins:default_entries").await?;
defaults = set(world, { let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.call(&default_entries, "__call__", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let entry_2 = thing_10;
all_8.push(world.get(&entry_2, "name").await?);
}
all_8 }).await?;
}
else {
defaults = set(world, { let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &world.call(&filter_defaults, "__call__", Args::new([{ let first_14 = offline_catalog.clone();
if world.is_true(&first_14).await? { first_14 } else { list(vec![]) } }])).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let entry_2 = thing_13;
all_11.push(world.get(&entry_2, "name").await?);
}
all_11 }).await?;
}
let unattended = if world.is_true(&allowed).await? { list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &entries).await?;
while let Some(thing_17) = each_16.next(world).await? {
let entry_2 = thing_17;
if !(contains(world, &defaults, &world.get(&entry_2, "name").await?).await?) { continue; }
all_15.push(entry_2.clone());
}
all_15 }) } else { list(vec![]) };
let mut each_18 = Each::of(world, &entries).await?;
while let Some(thing_19) = each_18.next(world).await? {
let entry = thing_19;
if contains(world, &unattended, &entry).await? {
continue;
}
let env = world.call(&text(", "), "join", Args::new([world.get(&entry, "capabilities.requires_env").await?])).await?;
let why = if contains(world, &defaults, &world.get(&entry, "name").await?).await? { text("security.allow_lazy_installs is off, so Hermes did not fetch it") } else { { let mut shown_20 = String::new();
shown_20.push_str("Hermes installs ");
shown_20 += &shown(world, &world.get(&entry, "tier").await?, ' ', "").await?;
shown_20.push_str("-tier plugins only when you ask");
Val::from(shown_20) } };
let label = if world.is_true(&world.get(&entry, "title").await?).await? { { let mut shown_21 = String::new();
shown_21.push_str(" for ");
shown_21 += &shown(world, &world.get(&entry, "title").await?, ' ', "").await?;
Val::from(shown_21) } } else { text("") };
world.call(&report.get(), "__call__", Args::new([{ let mut shown_22 = String::new();
shown_22.push_str("⚠ This profile sets ");
shown_22 += &shown(world, &env, ' ', "").await?;
shown_22.push_str(", but the '");
shown_22 += &shown(world, &world.get(&entry, "name").await?, ' ', "").await?;
shown_22.push_str("' platform plugin");
shown_22 += &shown(world, &label, ' ', "").await?;
shown_22.push_str(" is not installed, so the gateway does not serve it (");
shown_22 += &shown(world, &why, ' ', "").await?;
shown_22.push_str("). Run `");
shown_22 += &shown(world, &world.call(&install_command, "__call__", Args::new([world.get(&entry, "name").await?, home.clone()])).await?, ' ', "").await?;
shown_22.push_str("`.");
Val::from(shown_22) }])).await?;
}
if !world.is_true(&unattended).await? {
return Ok(Flow::Return(list(vec![])));
}
let mut outcome = Val::None;
let mut done_23 = block(async {
let scope_24 = world.call(&installer_lock, "__call__", Args::new([world.call(&startup_lock_wait, "__call__", Args::default().with("gateway_start", Val::Bool(true))).await?])).await?;
enter(world, &scope_24).await?;
let done_25 = block(async {
outcome = world.call(&install_defaults, "__call__", Args::new([home.clone()]).with("say", world.closure("hermes_cli.catalog_platforms:_recover.<locals>.<lambda>", &[], recover_lambda, vec![Param { name: "message", kind: "", default: None }], &[("report", &report)])).with("entries", unattended.clone())).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_24, done_25).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
if let Err(error_26) = &done_23 {
let error_26 = error_26.clone();
if takes(world, &error_26, &world.name("builtins:TimeoutError")?).await? {
done_23 = block(async {
let landing = list({ let mut all_27 = Vec::new();
let mut each_28 = Each::of(world, &unattended).await?;
while let Some(thing_29) = each_28.next(world).await? {
let entry_2 = thing_29;
if !(world.is_true(&world.call(&installing_in_background, "__call__", Args::new([home.clone(), world.get(&entry_2, "name").await?])).await?).await?) { continue; }
all_27.push(world.get(&entry_2, "name").await?);
}
all_27 });
if world.is_true(&landing).await? {
world.call(&report.get(), "__call__", Args::new([{ let mut shown_30 = String::new();
shown_30.push_str("ℹ ");
shown_30 += &shown(world, &world.call(&text(", "), "join", Args::new([call(world, "builtins:map", Args::new([world.name("builtins:repr")?, landing.clone()])).await?])).await?, ' ', "").await?;
shown_30.push_str(" is being installed in the background now; the running gateway connects it once it is ready (no restart needed).");
Val::from(shown_30) }])).await?;
}
let waiting = list({ let mut all_31 = Vec::new();
let mut each_32 = Each::of(world, &unattended).await?;
while let Some(thing_33) = each_32.next(world).await? {
let entry_2 = thing_33;
if !(!contains(world, &landing, &world.get(&entry_2, "name").await?).await?) { continue; }
all_31.push(world.get(&entry_2, "name").await?);
}
all_31 });
if world.is_true(&waiting).await? {
world.call(&report.get(), "__call__", Args::new([{ let mut shown_34 = String::new();
shown_34.push_str("⚠ Another Hermes process is still installing plugins, so ");
shown_34 += &shown(world, &world.call(&text(", "), "join", Args::new([call(world, "builtins:map", Args::new([world.name("builtins:repr")?, waiting.clone()])).await?])).await?, ' ', "").await?;
shown_34.push_str(" was not installed now; Hermes retries at the next gateway start.");
Val::from(shown_34) }])).await?;
}
return Ok(Flow::Return(list(vec![])));
}).await;
}
}
match done_23? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
return Ok(Flow::Return(call(world, "builtins:list", Args::new([item(world, &outcome, &text("installed")).await?])).await?));
}).await;
        if let Err(error_35) = &done_1 {
            let error_35 = error_35.clone();
            if takes(world, &error_35, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_35.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.catalog_platforms:logger").await?,
                            "warning",
                            Args::new([
                                text("catalog platform install failed for %s: %s"),
                                home.clone(),
                                exc.clone(),
                            ])
                            .with("exc_info", error_35.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.catalog_platforms:_recover.<locals>.<lambda>`
fn recover_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let report = locals.shared("report");
        Ok(world
            .call(
                &report.get(),
                "__call__",
                Args::new([world.call(&message, "strip", Args::default()).await?]),
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.catalog_platforms:_configured", configured),
    code!("hermes_cli.catalog_platforms:_served_env", served_env),
    code!(
        "hermes_cli.catalog_platforms:_catalog_entries",
        catalog_entries
    ),
    code!("hermes_cli.catalog_platforms:_left_core_env", left_core_env),
    code!(
        "hermes_cli.catalog_platforms:pending_entries",
        pending_entries
    ),
    code!("hermes_cli.catalog_platforms:recover_in", recover_in),
    code!("hermes_cli.catalog_platforms:_recover", recover),
];
