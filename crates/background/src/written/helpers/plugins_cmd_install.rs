//! `hermes_cli.plugins_cmd_install` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.plugins_cmd_install:shared_dependency_answers`
fn shared_dependency_answers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.plugins_cmd_install:_shared_answers")
                    .await?,
                "set",
                Args::new([NewDict::default().done()]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.plugins_cmd_install:_shared_answers")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.plugins_cmd_install:_pc`
fn pc(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugins_cmd = world.look_up("hermes_cli.plugins_cmd").await?;
        Ok(plugins_cmd.clone())
    })
}

/// `hermes_cli.plugins_cmd_install:_known_issue_warnings`
fn known_issue_warnings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&entry, "known_issues").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let issue = thing_3;
                all_1.push({
                    let mut shown_4 = String::new();
                    shown_4.push_str("Known issue: ");
                    shown_4 += &shown(world, &issue, ' ', "").await?;
                    Val::from(shown_4)
                });
            }
            all_1
        }))
    })
}

/// `hermes_cli.plugins_cmd_install:scan_blocked_result`
fn scan_blocked_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let fields = Val::tuple([
            text("pattern_id"),
            text("severity"),
            text("category"),
            text("file"),
            text("line"),
            text("description"),
        ]);
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("ok"), Val::Bool(false));
            new_1.put(
                text("error"),
                call(world, "builtins:str", Args::new([exc.clone()])).await?,
            );
            new_1.put(text("scan_blocked"), Val::Bool(true));
            new_1.put(
                text("scan_verdict"),
                call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&exc, "scan_result").await?,
                        text("verdict"),
                        text("dangerous"),
                    ]),
                )
                .await?,
            );
            new_1.put(
                text("scan_findings"),
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &if !world.get(&exc, "scan_result").await?.is_none() {
                            world.get(&exc, "scan_result.findings").await?
                        } else {
                            Val::tuple([])
                        },
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let f = thing_4;
                        all_2.push({
                            let new_5 = NewDict::default();
                            let mut each_6 = Each::of(world, &fields).await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let k = thing_7;
                                new_5.put(
                                    k.clone(),
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([f.clone(), k.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            new_5.done()
                        });
                    }
                    all_2
                }),
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.plugins_cmd_install:recorded_install`
fn recorded_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install = locals.take("install");
        let catalog_name = locals.take("catalog_name");
        let identifier = locals.take("identifier");
        let record_extension_install = world
            .look_up("hermes_cli.observability.shared_metrics_events:record_extension_install")
            .await?;
        let source = if world.is_true(&catalog_name).await? {
            text("catalog")
        } else {
            if world
                .is_true(
                    &world
                        .call(&identifier, "startswith", Args::new([text("file://")]))
                        .await?,
                )
                .await?
            {
                text("local")
            } else {
                text("url")
            }
        };
        let before = call(
            world,
            "builtins:set",
            Args::new([world
                .call(
                    &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                    "_read_install_metadata",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = world.call(&install, "__call__", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &record_extension_install,
                            "__call__",
                            Args::default()
                                .with("kind", text("plugin"))
                                .with("source", source.clone())
                                .with("name", catalog_name.clone())
                                .with("outcome", text("failed"))
                                .with("error", exc.clone()),
                        )
                        .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        if !contains(world, &before, &item(world, &result, &Val::Int(2)).await?).await? {
            world
                .call(
                    &record_extension_install,
                    "__call__",
                    Args::default()
                        .with("kind", text("plugin"))
                        .with("source", source.clone())
                        .with("name", catalog_name.clone())
                        .with("outcome", text("success")),
                )
                .await?;
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.plugins_cmd_install:_catalog_install_on_disk`
fn catalog_install_on_disk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let catalog_name = locals.take("catalog_name");
        let ref_ = locals.take("ref");
        let inspected_sha = locals.take("inspected_sha");
        let catalog_install_record = world
            .look_up("hermes_cli.plugins_cmd_catalog:catalog_install_record")
            .await?;
        let target = world
            .call(
                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                "_catalog_installed_dir",
                Args::new([catalog_name.clone()]),
            )
            .await?;
        if target.is_none() {
            return Ok(Val::None);
        }
        let record = {
            let first_1 = world
                .call(
                    &catalog_install_record,
                    "__call__",
                    Args::new([target.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let installed_sha = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world.call(&record, "get", Args::new([text("sha")])).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if world.is_true(&ref_).await?
            && (!equal(
                world,
                &installed_sha,
                &world.call(&ref_, "lower", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if world.is_true(&inspected_sha).await?
            && (!contains(
                world,
                &op(
                    world,
                    Op::Sub,
                    &set(
                        world,
                        vec![
                            installed_sha.clone(),
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_3 = world
                                                .call(&record, "get", Args::new([text("pin")]))
                                                .await?;
                                            if world.is_true(&first_3).await? {
                                                first_3
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                        ],
                    )
                    .await?,
                    &set(world, vec![text("")]).await?,
                )
                .await?,
                &world.call(&inspected_sha, "lower", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let manifest = world
            .call(
                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                "_read_manifest",
                Args::new([target.clone()]),
            )
            .await?;
        let installed_name = {
            let first_4 = world
                .call(&manifest, "get", Args::new([text("name")]))
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                world.get(&target, "name").await?
            }
        };
        Ok(
            if world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &set(
                            world,
                            vec![installed_name.clone(), world.get(&target, "name").await?],
                        )
                        .await?,
                        &world
                            .call(
                                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                    .await?,
                                "_get_enabled_set",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?,
                )
                .await?
            {
                Val::None
            } else {
                Val::tuple([target.clone(), manifest.clone(), installed_name.clone()])
            },
        )
    })
}

/// `hermes_cli.plugins_cmd_install:_resolve_source`
fn resolve_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut identifier = locals.take("identifier");
        let catalog_name = locals.take("catalog_name");
        let catalog = world.look_up("hermes_cli.plugins_cmd_catalog").await?;
        let warnings = list(vec![]);
        let mut entry = Val::None;
        if world.is_true(&catalog_name).await? {
            entry = world
                .call(
                    &catalog,
                    "get_live_catalog_entry",
                    Args::new([catalog_name.clone()]),
                )
                .await?;
            if entry.is_none() {
                return Ok(Val::tuple([
                    Val::None,
                    identifier.clone(),
                    warnings.clone(),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("ok"), Val::Bool(false));
                        new_1.put(text("error"), {
                            let mut shown_2 = String::new();
                            shown_2.push_str("'");
                            shown_2 += &shown(world, &catalog_name, ' ', "").await?;
                            shown_2.push_str("' is not in the Hermes plugin catalog.");
                            Val::from(shown_2)
                        });
                        new_1.done()
                    },
                ]));
            }
            world
                .call(
                    &warnings,
                    "extend",
                    Args::new([call(
                        world,
                        "hermes_cli.plugins_cmd_install:_known_issue_warnings",
                        Args::new([entry.clone()]),
                    )
                    .await?]),
                )
                .await?;
            identifier = world.get(&entry, "install_identifier").await?;
        } else {
            world
                .call(
                    &warnings,
                    "append",
                    Args::new([text(
                        "Custom (unreviewed) source — not from the Hermes catalog.",
                    )]),
                )
                .await?;
        }
        let mut done_3 = block(async {
            let git_url = item(
                world,
                &world
                    .call(
                        &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                        "_resolve_git_url",
                        Args::new([identifier.clone()]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &git_url,
                            "startswith",
                            Args::new([Val::tuple([text("http://"), text("file://")])]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &warnings,
                        "append",
                        Args::new([text(
                            "Insecure URL scheme; prefer https:// or git@ for production installs.",
                        )]),
                    )
                    .await?;
            }
            world
                .call(
                    &catalog,
                    "raise_if_removed",
                    Args::new([identifier.clone(), git_url.clone()])
                        .all(
                            &if world.is_true(&entry).await? {
                                Val::tuple([world.get(&entry, "name").await?])
                            } else {
                                Val::tuple([])
                            },
                            world,
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            } else if takes(
                world,
                &error_4,
                &world
                    .get(
                        &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                        "PluginOperationError",
                    )
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        entry.clone(),
                        identifier.clone(),
                        warnings.clone(),
                        {
                            let new_5 = NewDict::default();
                            new_5.put(text("ok"), Val::Bool(false));
                            new_5.put(
                                text("error"),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            );
                            new_5.done()
                        },
                    ])));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            entry.clone(),
            identifier.clone(),
            warnings.clone(),
            Val::None,
        ]))
    })
}

/// `hermes_cli.plugins_cmd_install:_place_tree`
fn place_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        let identifier = locals.shared("identifier");
        let force = locals.shared("force");
        let ref_ = locals.shared("ref");
        let assume_deps_consent = locals.shared("assume_deps_consent");
        let step = locals.take("step");
        let inspected_sha = locals.shared("inspected_sha");
        let scan_notes = locals.shared("scan_notes");
        let capability_consent = locals.shared("capability_consent");
        let catalog = Shared::of(world.look_up("hermes_cli.plugins_cmd_catalog").await?);
        ref_.set({
            let first_1 = world
                .call(
                    &{
                        let first_2 = ref_.get();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        });
        inspected_sha.set(if world.is_true(&ref_.get()).await? {
            Val::None
        } else {
            inspected_sha.get()
        });
        let on_disk = if !entry.get().is_none() && !world.is_true(&force.get()).await? {
            call(
                world,
                "hermes_cli.plugins_cmd_install:_catalog_install_on_disk",
                Args::new([
                    world.get(&entry.get(), "name").await?,
                    ref_.get(),
                    inspected_sha.get(),
                ]),
            )
            .await?
        } else {
            Val::None
        };
        let mut exc = Val::None;
        if !on_disk.is_none() {
            if !capability_consent.get().is_none() {
                let validate_install_consent = world
                    .look_up("hermes_cli.plugin_capabilities:validate_install_consent")
                    .await?;
                let mut done_3 = block(async {
world.call(&validate_install_consent, "__call__", Args::new([item(world, &on_disk, &Val::Int(1)).await?, call(world, "hermes_cli.plugins_cmd_install:_installed_revision_for_consent", Args::new([item(world, &on_disk, &Val::Int(0)).await?, item(world, &on_disk, &Val::Int(2)).await?])).await?, capability_consent.get()])).await?;
Ok(Flow::Next)
}).await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(
                        world,
                        &error_4,
                        &world
                            .get(
                                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                    .await?,
                                "PluginSourceMoved",
                            )
                            .await?,
                    )
                    .await?
                    {
                        exc = Val::from(error_4.clone());
                        done_3 = block(async {
                            return Ok(Flow::Return({
                                let new_5 = NewDict::default();
                                new_5.put(text("ok"), Val::Bool(false));
                                new_5.put(
                                    text("error"),
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                );
                                new_5.put(text("source_moved"), Val::Bool(true));
                                new_5.done()
                            }));
                        })
                        .await;
                    }
                }
                match done_3? {
                    Flow::Return(value) => return Ok(value),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
            }
            return Ok(on_disk.clone());
        }
        let install = world.closure(
            "hermes_cli.plugins_cmd_install:_place_tree.<locals>._install",
            &[],
            place_tree_install,
            vec![],
            &[
                ("assume_deps_consent", &assume_deps_consent),
                ("capability_consent", &capability_consent),
                ("catalog", &catalog),
                ("entry", &entry),
                ("force", &force),
                ("identifier", &identifier),
                ("inspected_sha", &inspected_sha),
                ("ref", &ref_),
                ("scan_notes", &scan_notes),
            ],
        );
        world
            .call(
                &step,
                "__call__",
                Args::new([world
                    .get(
                        &world
                            .look_up("hermes_cli.plugins_cmd_install:InstallPhase")
                            .await?,
                        "downloading",
                    )
                    .await?]),
            )
            .await?;
        let mut done_6 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.plugins_cmd_install:recorded_install",
                    Args::new([install.clone()])
                        .with(
                            "catalog_name",
                            if !entry.get().is_none() {
                                world.get(&entry.get(), "name").await?
                            } else {
                                Val::None
                            },
                        )
                        .with("identifier", identifier.get()),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &world
                    .get(
                        &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                        "PluginScanBlocked",
                    )
                    .await?,
            )
            .await?
            {
                exc = Val::from(error_7.clone());
                done_6 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.plugins_cmd_install:scan_blocked_result",
                            Args::new([exc.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(
                world,
                &error_7,
                &world
                    .get(
                        &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                        "PluginOperationError",
                    )
                    .await?,
            )
            .await?
            {
                exc = Val::from(error_7.clone());
                done_6 = block(async {
                    return Ok(Flow::Return({
                        let new_8 = NewDict::default();
                        new_8.put(text("ok"), Val::Bool(false));
                        new_8.put(
                            text("error"),
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        );
                        new_8
                            .all(
                                &if world
                                    .is_instance(
                                        &exc,
                                        &world
                                            .get(
                                                &call(
                                                    world,
                                                    "hermes_cli.plugins_cmd_install:_pc",
                                                    Args::default(),
                                                )
                                                .await?,
                                                "PluginSourceMoved",
                                            )
                                            .await?,
                                    )
                                    .await?
                                {
                                    {
                                        let new_9 = NewDict::default();
                                        new_9.put(text("source_moved"), Val::Bool(true));
                                        new_9.done()
                                    }
                                } else {
                                    NewDict::default().done()
                                },
                                world,
                            )
                            .await?;
                        new_8.done()
                    }));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.plugins_cmd_install:_place_tree.<locals>._install`
fn place_tree_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let assume_deps_consent = locals.shared("assume_deps_consent");
        let capability_consent = locals.shared("capability_consent");
        let catalog = locals.shared("catalog");
        let entry = locals.shared("entry");
        let force = locals.shared("force");
        let identifier = locals.shared("identifier");
        let inspected_sha = locals.shared("inspected_sha");
        let ref_ = locals.shared("ref");
        let scan_notes = locals.shared("scan_notes");
        if !entry.get().is_none() {
            return world
                .call(
                    &catalog.get(),
                    "install_catalog_entry",
                    Args::new([entry.get()])
                        .with("force", force.get())
                        .with("ref", ref_.get())
                        .with("allow_removed", Val::Bool(false))
                        .with("assume_deps_consent", assume_deps_consent.get())
                        .with("inspected_sha", inspected_sha.get())
                        .with("scan_notes", scan_notes.get())
                        .with("capability_consent", capability_consent.get()),
                )
                .await;
        }
        world
            .call(
                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                "_install_plugin_core",
                Args::new([identifier.get()])
                    .with("force", force.get())
                    .with("ref", ref_.get())
                    .with("assume_deps_consent", assume_deps_consent.get())
                    .with("inspected_sha", inspected_sha.get())
                    .with("capability_consent", capability_consent.get()),
            )
            .await
    })
}

/// `hermes_cli.plugins_cmd_install:_enable_placed`
fn enable_placed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let installed_name = locals.take("installed_name");
        let deps = locals.take("deps");
        let step = locals.take("step");
        let unless_disabled = locals.take("unless_disabled");
        let admissionrefused = world
            .look_up("hermes_cli.plugins_admission:AdmissionRefused")
            .await?;
        let selectionraced = world
            .look_up("hermes_cli.plugins_admission:SelectionRaced")
            .await?;
        if world.is_true(&deps).await? {
            world
                .call(
                    &step,
                    "__call__",
                    Args::new([world
                        .get(
                            &world
                                .look_up("hermes_cli.plugins_cmd_install:InstallPhase")
                                .await?,
                            "python_packages",
                        )
                        .await?]),
                )
                .await?;
        }
        let mut enabled = Val::None;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([world
                        .look_up("hermes_cli.plugins_cmd_install:_ENABLE_RACE_ATTEMPTS")
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let attempt = thing_3;
                let mut done_4 = block(async {
                    enabled = world
                        .call(
                            &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                .await?,
                            "_set_plugin_enabled",
                            Args::new([installed_name.clone()])
                                .with("enable", Val::Bool(true))
                                .with("unless_disabled", unless_disabled.clone()),
                        )
                        .await?;
                    return Ok(Flow::Break);
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &selectionraced).await? {
                        done_4 = block(async {
                            if equal(
                                world,
                                &attempt,
                                &op(
                                    world,
                                    Op::Sub,
                                    &world
                                        .look_up(
                                            "hermes_cli.plugins_cmd_install:_ENABLE_RACE_ATTEMPTS",
                                        )
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            )
                            .await?
                            {
                                return Err(error_5.clone());
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Break => break,
                    Flow::Next | Flow::Return(_) | Flow::Continue => {}
                }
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
                    admissionrefused.clone(),
                    world
                        .get(
                            &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                .await?,
                            "PluginOperationError",
                        )
                        .await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let new_7 = NewDict::default();
                        new_7.put(text("ok"), Val::Bool(false));
                        new_7.put(text("error"), {
                            let mut shown_8 = String::new();
                            shown_8.push_str("enable refused: ");
                            shown_8 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_8)
                        });
                        new_7.put(text("plugin_name"), installed_name.clone());
                        new_7.put(text("enabled"), Val::Bool(false));
                        new_7
                            .all(
                                &if world.is_instance(&exc, &selectionraced).await? {
                                    {
                                        let new_9 = NewDict::default();
                                        new_9.put(text("raced"), Val::Bool(true));
                                        new_9.done()
                                    }
                                } else {
                                    NewDict::default().done()
                                },
                                world,
                            )
                            .await?;
                        new_7.done()
                    }));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_10 = NewDict::default();
            new_10.put(text("enabled"), enabled.clone());
            new_10.done()
        })
    })
}

/// `hermes_cli.plugins_cmd_install:dashboard_install_plugin`
fn dashboard_install_plugin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut identifier = locals.take("identifier");
        let force = locals.take("force");
        let enable = locals.take("enable");
        let catalog_name = locals.take("catalog_name");
        let ref_ = locals.take("ref");
        let mut assume_deps_consent = locals.take("assume_deps_consent");
        let on_step = locals.take("on_step");
        let inspected_sha = locals.take("inspected_sha");
        let unattended = locals.take("unattended");
        let capability_consent = locals.take("capability_consent");
        if assume_deps_consent.is_none() {
            assume_deps_consent = {
                let first_1 = enable.clone();
                if world.is_true(&first_1).await? {
                    Val::Bool(!world.is_true(&force).await?)
                } else {
                    first_1
                }
            };
        }
        let step = {
            let first_2 = on_step.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world.closure(
                    "hermes_cli.plugins_cmd_install:dashboard_install_plugin.<locals>.<lambda>",
                    &[],
                    dashboard_install_plugin_lambda,
                    vec![Param {
                        name: "_phase",
                        kind: "",
                        default: None,
                    }],
                    &[],
                )
            }
        };
        if world.is_true(&inspected_sha).await? {
            let forget_inspection = world
                .look_up("hermes_cli.plugins_cmd_inspect:forget_inspection")
                .await?;
            world
                .call(
                    &forget_inspection,
                    "__call__",
                    Args::new([identifier.clone()]).with("catalog_name", catalog_name.clone()),
                )
                .await?;
        }
        let [part_3, part_4, part_5, part_6] = unpack(
            world,
            &call(
                world,
                "hermes_cli.plugins_cmd_install:_resolve_source",
                Args::new([identifier.clone(), catalog_name.clone()]),
            )
            .await?,
        )
        .await?;
        let entry = part_3;
        identifier = part_4;
        let warnings = part_5;
        let error = part_6;
        if !error.is_none() {
            return Ok(error.clone());
        }
        let install_origin = world
            .look_up("hermes_cli.observability.shared_metrics.install_origin:install_origin")
            .await?;
        let mut placed = Val::None;
        let scope_7 = if world.is_true(&unattended).await? {
            call(
                world,
                "hermes_cli.plugins_cmd_install:nullcontext",
                Args::default(),
            )
            .await?
        } else {
            world
                .call(&install_origin, "__call__", Args::new([text("user")]))
                .await?
        };
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            placed = call(
                world,
                "hermes_cli.plugins_cmd_install:_place_tree",
                Args::new([entry.clone(), identifier.clone()])
                    .with("force", force.clone())
                    .with("ref", ref_.clone())
                    .with("assume_deps_consent", assume_deps_consent.clone())
                    .with("step", step.clone())
                    .with("inspected_sha", inspected_sha.clone())
                    .with("scan_notes", warnings.clone())
                    .with("capability_consent", capability_consent.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_7, done_8).await?;
        if world
            .is_instance(&placed, &world.name("builtins:dict")?)
            .await?
        {
            return Ok(placed.clone());
        }
        let mut _unused = Val::None;
        let [part_9, part_10, part_11] = unpack(world, &placed).await?;
        let target = part_9;
        _unused = part_10;
        _unused = part_11;
        let plugin_update_lock = world
            .look_up("hermes_cli.plugins_auto_update:plugin_update_lock")
            .await?;
        let scope_12 = if !capability_consent.is_none() {
            world
                .call(&plugin_update_lock, "__call__", Args::new([target.clone()]))
                .await?
        } else {
            call(
                world,
                "hermes_cli.plugins_cmd_install:nullcontext",
                Args::default(),
            )
            .await?
        };
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.plugins_cmd_install:_finish_dashboard_install",
                    Args::new([placed.clone()])
                        .with("entry", entry.clone())
                        .with("warnings", warnings.clone())
                        .with("step", step.clone())
                        .with("enable", enable.clone())
                        .with("unattended", unattended.clone())
                        .with("capability_consent", capability_consent.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.plugins_cmd_install:dashboard_install_plugin.<locals>.<lambda>`
fn dashboard_install_plugin_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.plugins_cmd_install:_installed_revision_for_consent`
fn installed_revision_for_consent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let installed_name = locals.take("installed_name");
        if world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &target, &text(".git")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            let git_exe = world
                .call(
                    &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                    "_resolve_git_executable",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&git_exe).await? {
                return Ok(text(""));
            }
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                .await?,
                            "_git_head_revision",
                            Args::new([target.clone(), git_exe.clone()]),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world
                        .get(
                            &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                .await?,
                            "PluginOperationError",
                        )
                        .await?,
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(text("")));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let meta = world
            .call(
                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                "_read_install_metadata",
                Args::default(),
            )
            .await?;
        let record = {
            let first_3 = world
                .call(&meta, "get", Args::new([installed_name.clone()]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(&meta, "get", Args::new([world.get(&target, "name").await?]))
                    .await?
            }
        };
        let revision = if world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&record, "get", Args::new([text("revision")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&revision, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world.call(&revision, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.plugins_cmd_install:_finish_dashboard_install`
fn finish_dashboard_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let placed = locals.take("placed");
        let entry = locals.take("entry");
        let warnings = locals.take("warnings");
        let step = locals.take("step");
        let mut enable = locals.take("enable");
        let unattended = locals.take("unattended");
        let capability_consent = locals.take("capability_consent");
        let [part_1, part_2, part_3] = unpack(world, &placed).await?;
        let target = part_1;
        let mut installed_manifest = part_2;
        let installed_name = part_3;
        if !capability_consent.is_none() {
            let pending_capabilities = world
                .look_up("hermes_cli.plugin_capabilities:pending_capabilities")
                .await?;
            let record_consent = world
                .look_up("hermes_cli.plugin_capabilities:record_consent")
                .await?;
            let validate_install_consent = world
                .look_up("hermes_cli.plugin_capabilities:validate_install_consent")
                .await?;
            installed_manifest = world
                .call(
                    &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                    "_read_manifest",
                    Args::new([target.clone()]),
                )
                .await?;
            let installed_sha = call(
                world,
                "hermes_cli.plugins_cmd_install:_installed_revision_for_consent",
                Args::new([target.clone(), installed_name.clone()]),
            )
            .await?;
            let mut done_4 = block(async {
                world
                    .call(
                        &validate_install_consent,
                        "__call__",
                        Args::new([
                            installed_manifest.clone(),
                            installed_sha.clone(),
                            capability_consent.clone(),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &world
                        .get(
                            &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                .await?,
                            "PluginSourceMoved",
                        )
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_5.clone());
                    done_4 = block(async {
                        return Ok(Flow::Return({
                            let new_6 = NewDict::default();
                            new_6.put(text("ok"), Val::Bool(false));
                            new_6.put(
                                text("error"),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            );
                            new_6.put(text("source_moved"), Val::Bool(true));
                            new_6.done()
                        }));
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            let declared = world
                .call(
                    &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                    "_declared_capabilities_from_manifest",
                    Args::new([installed_manifest.clone(), installed_name.clone()]),
                )
                .await?;
            world
                .call(
                    &record_consent,
                    "__call__",
                    Args::new([
                        installed_name.clone(),
                        world
                            .call(
                                &pending_capabilities,
                                "__call__",
                                Args::new([installed_name.clone(), declared.clone()]),
                            )
                            .await?,
                        declared.clone(),
                    ]),
                )
                .await?;
        }
        let deps = world
            .call(
                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default()).await?,
                "_python_dependency_summary",
                Args::new([target.clone(), warnings.clone()]),
            )
            .await?;
        let mut needs_python_sync = Val::Bool(false);
        if world.is_true(&deps).await? {
            let needs_workspace_member = world
                .look_up("pm.plugin_declarations:needs_workspace_member")
                .await?;
            let read_python_declaration = world
                .look_up("pm.plugin_declarations:read_python_declaration")
                .await?;
            let enabled_member_dirs = world.look_up("pm.workspace:enabled_member_dirs").await?;
            let mut done_7 = block(async {
                let decl = world
                    .call(
                        &read_python_declaration,
                        "__call__",
                        Args::new([target.clone()]),
                    )
                    .await?;
                needs_python_sync = {
                    let first_9 = world
                        .call(
                            &needs_workspace_member,
                            "__call__",
                            Args::new([decl.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        {
                            let first_8 = world.get(&decl, "installs_packages").await?;
                            if world.is_true(&first_8).await? {
                                call(
                                    world,
                                    "builtins:bool",
                                    Args::new([world
                                        .call(&enabled_member_dirs, "__call__", Args::default())
                                        .await?]),
                                )
                                .await?
                            } else {
                                first_8
                            }
                        }
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_7 {
                let error_10 = error_10.clone();
                if takes(
                    world,
                    &error_10,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_7 = block(async {
                        needs_python_sync = Val::Bool(true);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_7?;
        }
        let mut kept_disabled = Val::Bool(false);
        if world.is_true(&enable).await? {
            let outcome = call(
                world,
                "hermes_cli.plugins_cmd_install:_enable_placed",
                Args::new([
                    installed_name.clone(),
                    needs_python_sync.clone(),
                    step.clone(),
                ])
                .with("unless_disabled", unattended.clone()),
            )
            .await?;
            if matches!(
                world.call(&outcome, "get", Args::new([text("ok")])).await?,
                Val::Bool(false)
            ) {
                return Ok(outcome.clone());
            }
            let [part_11, part_12] = unpack(
                world,
                &Val::tuple([
                    Val::Bool(
                        !(world
                            .is_true(&item(world, &outcome, &text("enabled")).await?)
                            .await?),
                    ),
                    item(world, &outcome, &text("enabled")).await?,
                ]),
            )
            .await?;
            kept_disabled = part_11;
            enable = part_12;
        }
        let ap = op(world, Op::Div, &target, &text("after-install.md")).await?;
        let activate_plugin_now = world
            .look_up("hermes_cli.plugins_activation:activate_plugin_now")
            .await?;
        if world.is_true(&enable).await? {
            world
                .call(
                    &step,
                    "__call__",
                    Args::new([world
                        .get(
                            &world
                                .look_up("hermes_cli.plugins_cmd_install:InstallPhase")
                                .await?,
                            "loading_tools",
                        )
                        .await?]),
                )
                .await?;
        }
        let activated = if world.is_true(&enable).await? {
            world
                .call(
                    &activate_plugin_now,
                    "__call__",
                    Args::new([installed_name.clone()]),
                )
                .await?
        } else {
            {
                let new_13 = NewDict::default();
                new_13.put(text("gateway_reloaded"), Val::Bool(false));
                new_13.put(text("activation"), Val::None);
                new_13.put(text("restart_required"), Val::Bool(false));
                new_13.done()
            }
        };
        Ok({
            let new_14 = NewDict::default();
            new_14.put(text("ok"), Val::Bool(true));
            new_14.put(text("plugin_name"), installed_name.clone());
            new_14.put(text("warnings"), warnings.clone());
            new_14.put(text("python_dependencies"), deps.clone());
            new_14.put(
                text("missing_env"),
                list({
                    let mut all_15 = Vec::new();
                    let mut each_16 = Each::of(
                        world,
                        &world
                            .call(
                                &call(world, "hermes_cli.plugins_cmd_install:_pc", Args::default())
                                    .await?,
                                "_missing_env_specs",
                                Args::new([installed_manifest.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let s = thing_17;
                        all_15.push(item(world, &s, &text("name")).await?);
                    }
                    all_15
                }),
            );
            new_14.put(
                text("after_install_path"),
                if world
                    .is_true(&world.call(&ap, "exists", Args::default()).await?)
                    .await?
                {
                    call(world, "builtins:str", Args::new([ap.clone()])).await?
                } else {
                    Val::None
                },
            );
            new_14.put(text("enabled"), enable.clone());
            new_14.all(&activated, world).await?;
            new_14.put(
                text("known_issues"),
                if world.is_true(&entry).await? {
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&entry, "known_issues").await?]),
                    )
                    .await?
                } else {
                    list(vec![])
                },
            );
            new_14
                .all(
                    &if world.is_true(&kept_disabled).await? {
                        {
                            let new_18 = NewDict::default();
                            new_18.put(text("kept_disabled"), Val::Bool(true));
                            new_18.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_14.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.plugins_cmd_install:shared_dependency_answers",
        shared_dependency_answers
    ),
    code!("hermes_cli.plugins_cmd_install:_pc", pc),
    code!(
        "hermes_cli.plugins_cmd_install:_known_issue_warnings",
        known_issue_warnings
    ),
    code!(
        "hermes_cli.plugins_cmd_install:scan_blocked_result",
        scan_blocked_result
    ),
    code!(
        "hermes_cli.plugins_cmd_install:recorded_install",
        recorded_install
    ),
    code!(
        "hermes_cli.plugins_cmd_install:_catalog_install_on_disk",
        catalog_install_on_disk
    ),
    code!(
        "hermes_cli.plugins_cmd_install:_resolve_source",
        resolve_source
    ),
    code!("hermes_cli.plugins_cmd_install:_place_tree", place_tree),
    code!(
        "hermes_cli.plugins_cmd_install:_place_tree.<locals>._install",
        place_tree_install
    ),
    code!(
        "hermes_cli.plugins_cmd_install:_enable_placed",
        enable_placed
    ),
    code!(
        "hermes_cli.plugins_cmd_install:dashboard_install_plugin",
        dashboard_install_plugin
    ),
    code!(
        "hermes_cli.plugins_cmd_install:dashboard_install_plugin.<locals>.<lambda>",
        dashboard_install_plugin_lambda
    ),
    code!(
        "hermes_cli.plugins_cmd_install:_installed_revision_for_consent",
        installed_revision_for_consent
    ),
    code!(
        "hermes_cli.plugins_cmd_install:_finish_dashboard_install",
        finish_dashboard_install
    ),
];
