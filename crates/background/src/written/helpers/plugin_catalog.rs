//! `hermes_cli.plugin_catalog` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.plugin_catalog:is_allowed_image_url`
fn is_allowed_image_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let urlsplit = world.look_up("urllib.parse:urlsplit").await?;
        let parts = world
            .call(&urlsplit, "__call__", Args::new([url.clone()]))
            .await?;
        let host = world
            .call(
                &{
                    let first_1 = world.get(&parts, "hostname").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let first_4 =
                Val::Bool(equal(world, &world.get(&parts, "scheme").await?, &text("https")).await?);
            if world.is_true(&first_4).await? {
                {
                    let first_3 = call(world, "builtins:bool", Args::new([host.clone()])).await?;
                    if world.is_true(&first_3).await? {
                        {
                            let first_2 = Val::Bool(
                                contains(
                                    world,
                                    &world
                                        .look_up("hermes_cli.plugin_catalog:IMAGE_HOSTS")
                                        .await?,
                                    &host,
                                )
                                .await?,
                            );
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                world
                                    .call(
                                        &host,
                                        "endswith",
                                        Args::new([world
                                            .look_up("hermes_cli.plugin_catalog:IMAGE_HOST_SUFFIX")
                                            .await?]),
                                    )
                                    .await?
                            }
                        }
                    } else {
                        first_3
                    }
                }
            } else {
                first_4
            }
        })
    })
}

/// `hermes_cli.plugin_catalog:is_https_url`
fn is_https_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let urlsplit = world.look_up("urllib.parse:urlsplit").await?;
        let mut parts = Val::None;
        let mut done_1 = block(async {
            parts = world
                .call(&urlsplit, "__call__", Args::new([url.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok({
            let first_4 =
                Val::Bool(equal(world, &world.get(&parts, "scheme").await?, &text("https")).await?);
            if world.is_true(&first_4).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &{
                                let first_3 = world.get(&parts, "hostname").await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_4
            }
        })
    })
}

/// `hermes_cli.plugin_catalog:_default_here`
fn default_here(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if matches!(raw.clone(), Val::Bool(true)) {
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&raw, "strip", Args::default()).await?)
                .await?)
            || !({
                let mut found_1 = true;
                let mut each_3 = Each::of(
                    world,
                    &world.call(&raw, "split", Args::new([text(",")])).await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let clause = thing_4;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli.plugin_catalog:_DEFAULT_SPEC_CLAUSE_RE",
                                        )
                                        .await?,
                                    "match",
                                    Args::new([clause.clone()]),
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
        {
            return Ok(Val::Bool(false));
        }
        let requires_hermes_error = world
            .look_up("hermes_cli.plugins_manifest:requires_hermes_error")
            .await?;
        Ok(Val::Bool(
            world
                .call(
                    &requires_hermes_error,
                    "__call__",
                    Args::new([{
                        let new_5 = NewDict::default();
                        new_5.put(text("requires_hermes"), raw.clone());
                        new_5.done()
                    }]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.plugin_catalog:PluginCatalogEntry.install_identifier`
fn plugin_catalog_entry_install_identifier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if world.is_true(&world.get(&this, "subdir").await?).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &world.get(&this, "repo").await?, ' ', "").await?;
                    shown_1.push_str("#");
                    shown_1 += &shown(world, &world.get(&this, "subdir").await?, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                world.get(&this, "repo").await?
            },
        )
    })
}

/// `hermes_cli.plugin_catalog:PluginCatalogEntry.to_dict`
fn plugin_catalog_entry_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let caps = world.get(&this, "capabilities").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("name"), world.get(&this, "name").await?);
            new_1.put(text("repo"), world.get(&this, "repo").await?);
            new_1.put(text("sha"), world.get(&this, "sha").await?);
            new_1.put(text("description"), world.get(&this, "description").await?);
            new_1.put(text("maintainer"), world.get(&this, "maintainer").await?);
            new_1.put(text("tier"), world.get(&this, "tier").await?);
            new_1.put(text("category"), world.get(&this, "category").await?);
            new_1.put(
                text("requires_hermes"),
                world.get(&this, "requires_hermes").await?,
            );
            new_1.put(text("subdir"), world.get(&this, "subdir").await?);
            new_1.put(text("docs_url"), world.get(&this, "docs_url").await?);
            new_1.put(text("version"), world.get(&this, "version").await?);
            new_1.put(text("image"), world.get(&this, "image").await?);
            new_1.put(
                text("screenshots"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "screenshots").await?]),
                )
                .await?,
            );
            new_1.put(text("readme"), world.get(&this, "readme").await?);
            new_1.put(
                text("platforms"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "platforms").await?]),
                )
                .await?,
            );
            new_1.put(text("title"), world.get(&this, "title").await?);
            new_1.put(text("onboarding"), world.get(&this, "onboarding").await?);
            new_1.put(text("default"), world.get(&this, "default").await?);
            new_1.put(text("capabilities"), {
                let new_2 = NewDict::default();
                new_2.put(
                    text("provides_tools"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&caps, "provides_tools").await?]),
                    )
                    .await?,
                );
                new_2.put(
                    text("provides_hooks"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&caps, "provides_hooks").await?]),
                    )
                    .await?,
                );
                new_2.put(
                    text("provides_middleware"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&caps, "provides_middleware").await?]),
                    )
                    .await?,
                );
                new_2.put(
                    text("requires_env"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&caps, "requires_env").await?]),
                    )
                    .await?,
                );
                new_2.done()
            });
            new_1.put(
                text("known_issues"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "known_issues").await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.plugin_catalog:get_catalog_dir`
fn get_catalog_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.plugin_catalog:Path",
                Args::new([call(
                    world,
                    "hermes_cli.plugin_catalog:project_root_str",
                    Args::default(),
                )
                .await?]),
            )
            .await?,
            &text("plugin-catalog"),
        )
        .await
    })
}

/// `hermes_cli.plugin_catalog:_str_list`
fn str_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &raw).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let x = thing_3;
                        if !(world
                            .is_instance(
                                &x,
                                &Val::tuple([
                                    world.name("builtins:str")?,
                                    world.name("builtins:int")?,
                                    world.name("builtins:float")?,
                                ]),
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(call(world, "builtins:str", Args::new([x.clone()])).await?);
                    }
                    all_1
                })
            } else {
                list(vec![])
            },
        )
    })
}

/// `hermes_cli.plugin_catalog:_reviewed_scan_finding`
fn reviewed_scan_finding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:set", Args::new([raw.clone()])).await?,
                &set(
                    world,
                    vec![
                        text("pattern_id"),
                        text("file"),
                        text("lines"),
                        text("reason"),
                    ],
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([
                item(world, &raw, &text("pattern_id")).await?,
                item(world, &raw, &text("file")).await?,
                item(world, &raw, &text("lines")).await?,
                item(world, &raw, &text("reason")).await?,
            ]),
        )
        .await?;
        let pattern_id = part_1;
        let file = part_2;
        let lines = part_3;
        let reason = part_4;
        if !(world
            .is_instance(&pattern_id, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.plugin_catalog:_PATTERN_ID_RE")
                                .await?,
                            "match",
                            Args::new([pattern_id.clone()]),
                        )
                        .await?,
                )
                .await?
            && world
                .is_instance(&file, &world.name("builtins:str")?)
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.plugin_catalog:_REVIEWED_FILE_RE")
                                .await?,
                            "match",
                            Args::new([file.clone()]),
                        )
                        .await?,
                )
                .await?
            && !({
                let mut found_5 = false;
                let mut each_7 = Each::of(
                    world,
                    &world.call(&file, "split", Args::new([text("/")])).await?,
                )
                .await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let seg = thing_8;
                    if contains(world, &Val::tuple([text("."), text("..")]), &seg).await? {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            })
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.plugin_catalog:_reviewed_lines",
                        Args::new([lines.clone()]),
                    )
                    .await?,
                )
                .await?
            && world
                .is_instance(&reason, &world.name("builtins:str")?)
                .await?
            && world
                .is_true(&world.call(&reason, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.plugin_catalog:ReviewedScanFinding",
            Args::new([
                pattern_id.clone(),
                file.clone(),
                call(world, "builtins:tuple", Args::new([lines.clone()])).await?,
                world.call(&reason, "strip", Args::default()).await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.plugin_catalog:_reviewed_lines`
fn reviewed_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        Ok({
            let first_7 = Val::Bool(
                world
                    .is_instance(&lines, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_7).await? {
                {
                    let first_6 = call(world, "builtins:bool", Args::new([lines.clone()])).await?;
                    if world.is_true(&first_6).await? {
                        {
                            let first_1 = Val::Bool({
                                let mut found_2 = true;
                                let mut each_4 = Each::of(world, &lines).await?;
                                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                                    let n = thing_5;
                                    if !((is_same(
                                        &call(world, "builtins:type", Args::new([n.clone()]))
                                            .await?,
                                        &world.name("builtins:int")?,
                                    )) && (ordered(
                                        world,
                                        &n,
                                        &Val::Int(0),
                                        std::cmp::Ordering::is_gt,
                                    )
                                    .await?))
                                    {
                                        found_2 = false;
                                        break 'search_3;
                                    }
                                }
                                found_2
                            });
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    equal(
                                        world,
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([call(
                                                world,
                                                "builtins:set",
                                                Args::new([lines.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                        &call(world, "builtins:len", Args::new([lines.clone()]))
                                            .await?,
                                    )
                                    .await?,
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_6
                    }
                }
            } else {
                first_7
            }
        })
    })
}

/// `hermes_cli.plugin_catalog:_reviewed_scan_findings`
fn reviewed_scan_findings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let label = locals.take("label");
        let items = if world
            .is_instance(&raw, &world.name("builtins:list")?)
            .await?
        {
            raw.clone()
        } else {
            list(vec![])
        };
        let parsed = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:map",
                        Args::new([
                            world
                                .look_up("hermes_cli.plugin_catalog:_reviewed_scan_finding")
                                .await?,
                            items.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    if !!r.is_none() {
                        continue;
                    }
                    all_1.push(r.clone());
                }
                all_1
            })]),
        )
        .await?;
        if (!equal(
            world,
            &call(world, "builtins:len", Args::new([parsed.clone()])).await?,
            &call(world, "builtins:len", Args::new([items.clone()])).await?,
        )
        .await?)
            || (!raw.is_none()
                && !(world
                    .is_instance(&raw, &world.name("builtins:list")?)
                    .await?))
        {
            world
                .call(
                    &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                    "warning",
                    Args::new([
                        text(
                            "Plugin catalog: %s: ignoring malformed reviewed_scan_findings item(s)",
                        ),
                        label.clone(),
                    ]),
                )
                .await?;
        }
        Ok(parsed.clone())
    })
}

/// `hermes_cli.plugin_catalog:entry_from_mapping`
fn entry_from_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let label = locals.take("label");
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            world
                .call(
                    &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                    "warning",
                    Args::new([
                        text("Plugin catalog: %s: entry must be a mapping"),
                        label.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let name = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world.call(&data, "get", Args::new([text("name")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let repo = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = world.call(&data, "get", Args::new([text("repo")])).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let sha = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 =
                                    world.call(&data, "get", Args::new([text("sha")])).await?;
                                if world.is_true(&first_3).await? {
                                    first_3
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
            .await?;
        let tier = call(
            world,
            "builtins:str",
            Args::new([{
                let first_4 = world.call(&data, "get", Args::new([text("tier")])).await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("community")
                }
            }]),
        )
        .await?;
        let category = call(
            world,
            "builtins:str",
            Args::new([{
                let first_5 = world
                    .call(&data, "get", Args::new([text("category")]))
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("desktop")
                }
            }]),
        )
        .await?;
        let problem = if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.plugin_catalog:_NAME_RE").await?,
                        "match",
                        Args::new([name.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            {
                let mut shown_6 = String::new();
                shown_6.push_str("invalid name ");
                shown_6 += &shown(world, &name, 'r', "").await?;
                shown_6.push_str(" (must match [a-z0-9_-]{1,64})");
                Val::from(shown_6)
            }
        } else {
            if !(world
                .is_true(
                    &world
                        .call(&repo, "startswith", Args::new([text("https://")]))
                        .await?,
                )
                .await?)
            {
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str("repo must be an https:// URL (got ");
                    shown_7 += &shown(world, &repo, 'r', "").await?;
                    shown_7.push_str(")");
                    Val::from(shown_7)
                }
            } else {
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.plugin_catalog:_SHA_RE").await?,
                                "match",
                                Args::new([sha.clone()]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("sha must be a full 40-character hex commit SHA (got ");
                        shown_8 += &shown(
                            world,
                            &world.call(&data, "get", Args::new([text("sha")])).await?,
                            'r',
                            "",
                        )
                        .await?;
                        shown_8.push_str(")");
                        Val::from(shown_8)
                    }
                } else {
                    if !contains(
                        world,
                        &world
                            .look_up("hermes_cli.plugin_catalog:CATALOG_TIERS")
                            .await?,
                        &tier,
                    )
                    .await?
                    {
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("tier must be one of ");
                            shown_9 += &shown(
                                world,
                                &world
                                    .call(
                                        &text("/"),
                                        "join",
                                        Args::new([world
                                            .look_up("hermes_cli.plugin_catalog:CATALOG_TIERS")
                                            .await?]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_9.push_str(" (got ");
                            shown_9 += &shown(world, &tier, 'r', "").await?;
                            shown_9.push_str(")");
                            Val::from(shown_9)
                        }
                    } else {
                        if !contains(
                            world,
                            &world
                                .look_up("hermes_cli.plugin_catalog:CATALOG_CATEGORIES")
                                .await?,
                            &category,
                        )
                        .await?
                        {
                            {
                                let mut shown_10 = String::new();
                                shown_10.push_str("category must be one of ");
                                shown_10 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &text("/"),
                                            "join",
                                            Args::new([world
                                                .look_up(
                                                    "hermes_cli.plugin_catalog:CATALOG_CATEGORIES",
                                                )
                                                .await?]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_10.push_str(" (got ");
                                shown_10 += &shown(world, &category, 'r', "").await?;
                                shown_10.push_str(")");
                                Val::from(shown_10)
                            }
                        } else {
                            Val::None
                        }
                    }
                }
            }
        };
        if world.is_true(&problem).await? {
            world
                .call(
                    &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                    "warning",
                    Args::new([
                        text("Plugin catalog: %s: %s"),
                        label.clone(),
                        problem.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let caps_raw = world
            .call(&data, "get", Args::new([text("capabilities")]))
            .await?;
        let caps = if world
            .is_instance(&caps_raw, &world.name("builtins:dict")?)
            .await?
        {
            caps_raw.clone()
        } else {
            NewDict::default().done()
        };
        let mut version = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_11 = world
                            .call(&data, "get", Args::new([text("version")]))
                            .await?;
                        if world.is_true(&first_11).await? {
                            first_11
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
        if world.is_true(&version).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.plugin_catalog:_VERSION_RE")
                                .await?,
                            "match",
                            Args::new([version.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            world.call(&world.look_up("hermes_cli.plugin_catalog:logger").await?, "warning", Args::new([text("Plugin catalog: %s: ignoring version %r (max 32 chars of [A-Za-z0-9._+-])"), label.clone(), version.clone()])).await?;
            version = text("");
        }
        let mut image = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_12 = world.call(&data, "get", Args::new([text("image")])).await?;
                        if world.is_true(&first_12).await? {
                            first_12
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
        if world.is_true(&image).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.plugin_catalog:is_allowed_image_url",
                        Args::new([image.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            world.call(&world.look_up("hermes_cli.plugin_catalog:logger").await?, "warning", Args::new([text("Plugin catalog: %s: ignoring image %r (must be https on a GitHub host)"), label.clone(), image.clone()])).await?;
            image = text("");
        }
        let mut docs_url = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_13 = world
                            .call(&data, "get", Args::new([text("docs_url")]))
                            .await?;
                        if world.is_true(&first_13).await? {
                            first_13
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
        if world.is_true(&docs_url).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.plugin_catalog:is_https_url",
                        Args::new([docs_url.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            world
                .call(
                    &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                    "warning",
                    Args::new([
                        text("Plugin catalog: %s: ignoring docs_url %r (must be an https URL)"),
                        label.clone(),
                        docs_url.clone(),
                    ]),
                )
                .await?;
            docs_url = text("");
        }
        let mut default = call(
            world,
            "hermes_cli.plugin_catalog:_default_here",
            Args::new([world
                .call(&data, "get", Args::new([text("default")]))
                .await?]),
        )
        .await?;
        if world.is_true(&default).await?
            && (!contains(
                world,
                &world
                    .look_up("hermes_cli.plugin_catalog:DEFAULT_TIERS")
                    .await?,
                &tier,
            )
            .await?)
        {
            world.call(&world.look_up("hermes_cli.plugin_catalog:logger").await?, "warning", Args::new([text("Plugin catalog: %s: ignoring default: true (tier %s; only %s entries ship by default)"), label.clone(), tier.clone(), world.call(&text("/"), "join", Args::new([call(world, "builtins:sorted", Args::new([world.look_up("hermes_cli.plugin_catalog:DEFAULT_TIERS").await?])).await?])).await?])).await?;
            default = Val::Bool(false);
        }
        let screenshots = list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.plugin_catalog:_str_list",
                    Args::new([world
                        .call(&data, "get", Args::new([text("screenshots")]))
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let s = thing_16;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.plugin_catalog:is_allowed_image_url",
                            Args::new([s.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_14.push(s.clone());
            }
            all_14
        });
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([screenshots.clone()])).await?,
            &call(
                world,
                "builtins:len",
                Args::new([call(
                    world,
                    "hermes_cli.plugin_catalog:_str_list",
                    Args::new([world
                        .call(&data, "get", Args::new([text("screenshots")]))
                        .await?]),
                )
                .await?]),
            )
            .await?,
        )
        .await?
        {
            world
                .call(
                    &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                    "warning",
                    Args::new([
                        text("Plugin catalog: %s: ignoring screenshots off GitHub hosts"),
                        label.clone(),
                    ]),
                )
                .await?;
        }
        call(
            world,
            "hermes_cli.plugin_catalog:PluginCatalogEntry",
            Args::default()
                .with("name", name.clone())
                .with("repo", repo.clone())
                .with("sha", sha.clone())
                .with(
                    "description",
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_17 = world
                                        .call(&data, "get", Args::new([text("description")]))
                                        .await?;
                                    if world.is_true(&first_17).await? {
                                        first_17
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
                .with(
                    "maintainer",
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_18 = world
                                        .call(&data, "get", Args::new([text("maintainer")]))
                                        .await?;
                                    if world.is_true(&first_18).await? {
                                        first_18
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
                .with("tier", tier.clone())
                .with("category", category.clone())
                .with(
                    "requires_hermes",
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_19 = world
                                        .call(&data, "get", Args::new([text("requires_hermes")]))
                                        .await?;
                                    if world.is_true(&first_19).await? {
                                        first_19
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
                .with(
                    "subdir",
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_20 = world
                                        .call(&data, "get", Args::new([text("subdir")]))
                                        .await?;
                                    if world.is_true(&first_20).await? {
                                        first_20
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
                .with("docs_url", docs_url.clone())
                .with("version", version.clone())
                .with("image", image.clone())
                .with("screenshots", screenshots.clone())
                .with(
                    "readme",
                    Val::Bool(!matches!(
                        world
                            .call(&data, "get", Args::new([text("readme")]))
                            .await?,
                        Val::Bool(false)
                    )),
                )
                .with(
                    "platforms",
                    call(
                        world,
                        "hermes_cli.plugin_catalog:_str_list",
                        Args::new([world
                            .call(&data, "get", Args::new([text("platforms")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "title",
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_21 = world
                                        .call(&data, "get", Args::new([text("title")]))
                                        .await?;
                                    if world.is_true(&first_21).await? {
                                        first_21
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
                .with(
                    "onboarding",
                    Val::Bool(matches!(
                        world
                            .call(&data, "get", Args::new([text("onboarding")]))
                            .await?,
                        Val::Bool(true)
                    )),
                )
                .with("default", default.clone())
                .with(
                    "known_issues",
                    call(
                        world,
                        "hermes_cli.plugin_catalog:_str_list",
                        Args::new([world
                            .call(&data, "get", Args::new([text("known_issues")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "reviewed_scan_findings",
                    call(
                        world,
                        "hermes_cli.plugin_catalog:_reviewed_scan_findings",
                        Args::new([
                            world
                                .call(&data, "get", Args::new([text("reviewed_scan_findings")]))
                                .await?,
                            label.clone(),
                        ]),
                    )
                    .await?,
                )
                .with(
                    "capabilities",
                    call(
                        world,
                        "hermes_cli.plugin_catalog:CatalogCapabilities",
                        Args::default()
                            .with(
                                "provides_tools",
                                call(
                                    world,
                                    "hermes_cli.plugin_catalog:_str_list",
                                    Args::new([world
                                        .call(&caps, "get", Args::new([text("provides_tools")]))
                                        .await?]),
                                )
                                .await?,
                            )
                            .with(
                                "provides_hooks",
                                call(
                                    world,
                                    "hermes_cli.plugin_catalog:_str_list",
                                    Args::new([world
                                        .call(&caps, "get", Args::new([text("provides_hooks")]))
                                        .await?]),
                                )
                                .await?,
                            )
                            .with(
                                "provides_middleware",
                                call(
                                    world,
                                    "hermes_cli.plugin_catalog:_str_list",
                                    Args::new([world
                                        .call(
                                            &caps,
                                            "get",
                                            Args::new([text("provides_middleware")]),
                                        )
                                        .await?]),
                                )
                                .await?,
                            )
                            .with(
                                "requires_env",
                                call(
                                    world,
                                    "hermes_cli.plugin_catalog:_str_list",
                                    Args::new([world
                                        .call(&caps, "get", Args::new([text("requires_env")]))
                                        .await?]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `hermes_cli.plugin_catalog:_read_yaml`
fn read_yaml(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let file_cache_version = world.look_up("utils:file_cache_version").await?;
        let mut data = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.plugin_catalog:_YAML_CACHE_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut done_3 = block(async {
                let signature = world
                    .call(&file_cache_version, "__call__", Args::new([path.clone()]))
                    .await?;
                let cached = world
                    .call(
                        &world
                            .look_up("hermes_cli.plugin_catalog:_YAML_CACHE")
                            .await?,
                        "get",
                        Args::new([path.clone()]),
                    )
                    .await?;
                if !cached.is_none()
                    && (equal(
                        world,
                        &item(world, &cached, &Val::Int(0)).await?,
                        &signature,
                    )
                    .await?)
                {
                    data = item(world, &cached, &Val::Int(1)).await?;
                } else {
                    data = {
                        let first_4 = world
                            .call(
                                &world.look_up("hermes_cli.plugin_catalog:yaml").await?,
                                "safe_load",
                                Args::new([world
                                    .call(
                                        &path,
                                        "read_text",
                                        Args::default().with("encoding", text("utf-8-sig")),
                                    )
                                    .await?]),
                            )
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            NewDict::default().done()
                        }
                    };
                    if ordered(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world
                                .look_up("hermes_cli.plugin_catalog:_YAML_CACHE")
                                .await?]),
                        )
                        .await?,
                        &world
                            .look_up("hermes_cli.plugin_catalog:_YAML_CACHE_MAX")
                            .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.plugin_catalog:_YAML_CACHE")
                                    .await?,
                                "clear",
                                Args::default(),
                            )
                            .await?;
                    }
                    let new_5 = Val::tuple([signature.clone(), data.clone()]);
                    put_item(
                        world,
                        &world
                            .look_up("hermes_cli.plugin_catalog:_YAML_CACHE")
                            .await?,
                        &path,
                        new_5,
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_6.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                                "warning",
                                Args::new([
                                    text("Plugin catalog: failed to read %s: %s"),
                                    path.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_3? {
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
        call(world, "copy:deepcopy", Args::new([data.clone()])).await
    })
}

/// `hermes_cli.plugin_catalog:load_catalog`
fn load_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let catalog_dir = locals.take("catalog_dir");
        let root = {
            let first_1 = catalog_dir.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.plugin_catalog:get_catalog_dir",
                    Args::default(),
                )
                .await?
            }
        };
        if !(world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let entries = list(vec![]);
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(&root, "glob", Args::new([text("*.yaml")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let path = thing_3;
            if equal(
                world,
                &world.get(&path, "name").await?,
                &text("removed.yaml"),
            )
            .await?
            {
                continue;
            }
            let data = call(
                world,
                "hermes_cli.plugin_catalog:_read_yaml",
                Args::new([path.clone()]),
            )
            .await?;
            let entry = if !data.is_none() {
                call(
                    world,
                    "hermes_cli.plugin_catalog:entry_from_mapping",
                    Args::new([
                        data.clone(),
                        call(world, "builtins:str", Args::new([path.clone()])).await?,
                    ]),
                )
                .await?
            } else {
                Val::None
            };
            if !entry.is_none() {
                world
                    .call(&entries, "append", Args::new([entry.clone()]))
                    .await?;
            }
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.plugin_catalog:_live_cache_path`
fn live_cache_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                &text("cache"),
            )
            .await?,
            &text("plugin-catalog.json"),
        )
        .await
    })
}

/// `hermes_cli.plugin_catalog:_stale_live_cache`
fn stale_live_cache(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cache = locals.take("cache");
        let mut done_1 = block(async {
            if !(world
                .is_true(&world.call(&cache, "is_file", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &cache,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            if !(world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &world
                        .get(
                            &world.call(&cache, "stat", Args::default()).await?,
                            "st_mtime",
                        )
                        .await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli.plugin_catalog:LIVE_CATALOG_MAX_STALE_SECONDS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                data = {
                    let new_2 = NewDict::default();
                    new_2.all(&data, world).await?;
                    new_2.put(text("entries"), list(vec![]));
                    new_2.done()
                };
            }
            return Ok(Flow::Return(data.clone()));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.plugin_catalog:_download_live_catalog`
fn download_live_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let httpx = locals.take("httpx");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &world
                .look_up("hermes_cli.plugin_catalog:_DOWNLOAD_DEADLINE_SECONDS")
                .await?,
        )
        .await?;
        let mut failure = call(
            world,
            "builtins:ValueError",
            Args::new([text("live catalog: no URL configured")]),
        )
        .await?;
        let mut body = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.plugin_catalog:LIVE_CATALOG_URLS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let url = thing_2;
            let mut done_3 = block(async {
                body = call(
                    world,
                    "hermes_cli.plugin_catalog:_download_from",
                    Args::new([httpx.clone(), url.clone(), deadline.clone()]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.plugin_catalog:_check_live_payload",
                    Args::new([body.clone()]),
                )
                .await?;
                return Ok(Flow::Return(body.clone()));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.get(&httpx, "HTTPError").await?,
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                        world.look_up("zlib:error").await?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                                "debug",
                                Args::new([
                                    text("Plugin catalog: %s failed: %s"),
                                    url.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        failure = exc.clone();
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        return Err(raised(world, &failure).await);
    })
}

/// `hermes_cli.plugin_catalog:_check_live_payload`
fn check_live_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let data = call(world, "json:loads", Args::new([body.clone()])).await?;
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(
                    &world
                        .call(&data, "get", Args::new([text("entries")]))
                        .await?,
                    &world.name("builtins:list")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("unexpected live catalog payload")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.plugin_catalog:_download_from`
fn download_from(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let httpx = locals.take("httpx");
        let mut url = locals.take("url");
        let deadline = locals.take("deadline");
        let mut resp = Val::None;
        let mut target = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .look_up("hermes_cli.plugin_catalog:_MAX_LIVE_REDIRECTS")
                        .await?,
                    &Val::Int(1),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _hop = thing_2;
            let timeout = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.1),
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            world
                                .look_up("hermes_cli.plugin_catalog:_REQUEST_TIMEOUT")
                                .await?,
                            op(
                                world,
                                Op::Sub,
                                &deadline,
                                &call(world, "time:monotonic", Args::default()).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let scope_3 = world
                .call(
                    &httpx,
                    "stream",
                    Args::new([text("GET"), url.clone()])
                        .with("headers", {
                            let new_5 = NewDict::default();
                            new_5.put(text("Accept-Encoding"), text("gzip"));
                            new_5.done()
                        })
                        .with("timeout", timeout.clone())
                        .with("follow_redirects", Val::Bool(false)),
                )
                .await?;
            let entered_6 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                resp = entered_6;
                if !world.get(&resp, "next_request").await?.is_none() {
                    target = world.get(&resp, "next_request.url").await?;
                    if (!equal(world, &world.get(&target, "scheme").await?, &text("https")).await?)
                        || (!contains(
                            world,
                            &world
                                .look_up("hermes_cli.plugin_catalog:_LIVE_CATALOG_HOSTS")
                                .await?,
                            &world.get(&target, "host").await?,
                        )
                        .await?)
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([{
                                    let mut shown_7 = String::new();
                                    shown_7.push_str(
                                        "live catalog redirected off the catalog hosts: ",
                                    );
                                    shown_7 += &shown(world, &target, ' ', "").await?;
                                    Val::from(shown_7)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    url = call(world, "builtins:str", Args::new([target.clone()])).await?;
                    return Ok(Flow::Continue);
                }
                world
                    .call(&resp, "raise_for_status", Args::default())
                    .await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.plugin_catalog:_read_capped",
                        Args::new([resp.clone(), deadline.clone()]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([text("live catalog: too many redirects")]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.plugin_catalog:_read_capped`
fn read_capped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resp = locals.take("resp");
        let deadline = locals.take("deadline");
        let encoding = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world.get(&resp, "headers").await?,
                                "get",
                                Args::new([text("content-encoding"), text("identity")]),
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
        if !contains(
            world,
            &Val::tuple([text("identity"), text("gzip")]),
            &encoding,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("live catalog: unsupported content-encoding ");
                        shown_1 += &shown(world, &encoding, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let inflate = if equal(world, &encoding, &text("gzip")).await? {
            call(
                world,
                "zlib:decompressobj",
                Args::new([op(
                    world,
                    Op::Add,
                    &Val::Int(16),
                    &world.look_up("zlib:MAX_WBITS").await?,
                )
                .await?]),
            )
            .await?
        } else {
            Val::None
        };
        let mut body = call(world, "builtins:bytearray", Args::default()).await?;
        let mut raw_len = Val::Int(0);
        let mut each_2 = Each::of(
            world,
            &world.call(&resp, "iter_raw", Args::default()).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let mut chunk = thing_3;
            raw_len = change(
                world,
                Op::Add,
                &raw_len,
                &call(world, "builtins:len", Args::new([chunk.clone()])).await?,
            )
            .await?;
            if inflate.is_none() {
                body = change(world, Op::Add, &body, &chunk).await?;
            }
            while !inflate.is_none()
                && world.is_true(&chunk).await?
                && !(world.is_true(&world.get(&inflate, "eof").await?).await?)
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([body.clone()])).await?,
                    &world
                        .look_up("hermes_cli.plugin_catalog:_MAX_LIVE_BYTES")
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                body = change(
                    world,
                    Op::Add,
                    &body,
                    &world
                        .call(
                            &inflate,
                            "decompress",
                            Args::new([
                                chunk.clone(),
                                op(
                                    world,
                                    Op::Sub,
                                    &op(
                                        world,
                                        Op::Add,
                                        &world
                                            .look_up("hermes_cli.plugin_catalog:_MAX_LIVE_BYTES")
                                            .await?,
                                        &Val::Int(1),
                                    )
                                    .await?,
                                    &call(world, "builtins:len", Args::new([body.clone()])).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
                chunk = world.get(&inflate, "unconsumed_tail").await?;
            }
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([body.clone()])).await?,
                &world
                    .look_up("hermes_cli.plugin_catalog:_MAX_LIVE_BYTES")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
                || (ordered(
                    world,
                    &raw_len,
                    &world
                        .look_up("hermes_cli.plugin_catalog:_MAX_LIVE_BYTES")
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("live catalog payload too large")]),
                    )
                    .await?,
                )
                .await);
            }
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TimeoutError",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("live catalog download exceeded ");
                            shown_4 += &shown(
                                world,
                                &world
                                    .look_up("hermes_cli.plugin_catalog:_DOWNLOAD_DEADLINE_SECONDS")
                                    .await?,
                                ' ',
                                "g",
                            )
                            .await?;
                            shown_4.push_str("s");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !inflate.is_none() && !(world.is_true(&world.get(&inflate, "eof").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("live catalog: truncated gzip body")]),
                )
                .await?,
            )
            .await);
        }
        call(world, "builtins:bytes", Args::new([body.clone()])).await
    })
}

/// `hermes_cli.plugin_catalog:fetch_live_catalog`
fn fetch_live_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        let cache = call(
            world,
            "hermes_cli.plugin_catalog:_live_cache_path",
            Args::default(),
        )
        .await?;
        let mut data = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            if !world.is_true(&force).await?
                && world
                    .is_true(&world.call(&cache, "is_file", Args::default()).await?)
                    .await?
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "time:time", Args::default()).await?,
                        &world
                            .get(
                                &world.call(&cache, "stat", Args::default()).await?,
                                "st_mtime",
                            )
                            .await?,
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.plugin_catalog:LIVE_CATALOG_TTL_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                data = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &cache,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
                put_global(
                    world,
                    "hermes_cli.plugin_catalog",
                    "_live_fetch_failed_until",
                    Val::Float(0.0),
                )
                .await?;
                return Ok(Flow::Return(data.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                            "debug",
                            Args::new([
                                text("Plugin catalog: unreadable live cache %s: %s"),
                                cache.clone(),
                                exc.clone(),
                            ]),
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
        if !world.is_true(&force).await?
            && (ordered(
                world,
                &call(world, "time:time", Args::default()).await?,
                &world
                    .look_up("hermes_cli.plugin_catalog:_live_fetch_failed_until")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.plugin_catalog:_stale_live_cache",
                Args::new([cache.clone()]),
            )
            .await;
        }
        let mut done_3 = block(async {
            let httpx = world.look_up("httpx").await?;
            let mkdir_under_hermes_home = world
                .look_up("hermes_constants:mkdir_under_hermes_home")
                .await?;
            let atomic_write_text = world.look_up("utils:atomic_write_text").await?;
            data = call(
                world,
                "json:loads",
                Args::new([call(
                    world,
                    "hermes_cli.plugin_catalog:_download_live_catalog",
                    Args::new([httpx.clone()]),
                )
                .await?]),
            )
            .await?;
            if !(world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?)
                || !(world
                    .is_instance(
                        &world
                            .call(&data, "get", Args::new([text("entries")]))
                            .await?,
                        &world.name("builtins:list")?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("unexpected live catalog payload")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &mkdir_under_hermes_home,
                    "__call__",
                    Args::new([world.get(&cache, "parent").await?]),
                )
                .await?;
            world
                .call(
                    &atomic_write_text,
                    "__call__",
                    Args::new([
                        cache.clone(),
                        call(world, "json:dumps", Args::new([data.clone()])).await?,
                    ])
                    .with("tmp_prefix", {
                        let mut shown_4 = String::new();
                        shown_4 +=
                            &shown(world, &world.get(&cache, "name").await?, ' ', "").await?;
                        shown_4.push_str(".tmp-");
                        Val::from(shown_4)
                    }),
                )
                .await?;
            put_global(
                world,
                "hermes_cli.plugin_catalog",
                "_live_fetch_failed_until",
                Val::Float(0.0),
            )
            .await?;
            return Ok(Flow::Return(data.clone()));
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_5.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                            "debug",
                            Args::new([text("Plugin catalog: live fetch failed: %s"), exc.clone()]),
                        )
                        .await?;
                    put_global(
                        world,
                        "hermes_cli.plugin_catalog",
                        "_live_fetch_failed_until",
                        op(
                            world,
                            Op::Add,
                            &call(world, "time:time", Args::default()).await?,
                            &world
                                .look_up(
                                    "hermes_cli.plugin_catalog:LIVE_CATALOG_FAILURE_TTL_SECONDS",
                                )
                                .await?,
                        )
                        .await?,
                    )
                    .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.plugin_catalog:_stale_live_cache",
                            Args::new([cache.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.plugin_catalog:in_tree_catalog_time`
fn in_tree_catalog_time(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(
            world,
            &world
                .look_up("hermes_cli.plugin_catalog:_in_tree_catalog_time")
                .await?,
            &Val::Float(-1.0),
        )
        .await?
        {
            return world
                .look_up("hermes_cli.plugin_catalog:_in_tree_catalog_time")
                .await;
        }
        let root = world
            .get(
                &call(
                    world,
                    "hermes_cli.plugin_catalog:get_catalog_dir",
                    Args::default(),
                )
                .await?,
                "parent",
            )
            .await?;
        let mut resolved = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &root, &text(".git")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            let mut done_1 = block(async {
                let bounded_git_probe = world
                    .look_up("hermes_cli._subprocess_compat:bounded_git_probe")
                    .await?;
                let out = world
                    .call(
                        &bounded_git_probe,
                        "__call__",
                        Args::new([list(vec![
                            text("git"),
                            text("-C"),
                            call(world, "builtins:str", Args::new([root.clone()])).await?,
                            text("log"),
                            text("-1"),
                            text("--format=%ct"),
                            text("--"),
                            text("plugin-catalog"),
                        ])])
                        .with("timeout", Val::Int(10)),
                    )
                    .await?;
                resolved = if world.is_true(&out).await? {
                    call(world, "builtins:float", Args::new([out.clone()])).await?
                } else {
                    Val::None
                };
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
                                &world.look_up("hermes_cli.plugin_catalog:logger").await?,
                                "debug",
                                Args::new([
                                    text("Plugin catalog: could not date the in-tree catalog: %s"),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
            if resolved.is_none() {
                resolved = call(
                    world,
                    "hermes_cli.plugin_catalog:_catalog_worktree_mtime",
                    Args::default(),
                )
                .await?;
            }
        }
        put_global(
            world,
            "hermes_cli.plugin_catalog",
            "_in_tree_catalog_time",
            resolved.clone(),
        )
        .await?;
        Ok(resolved.clone())
    })
}

/// `hermes_cli.plugin_catalog:_catalog_worktree_mtime`
fn catalog_worktree_mtime(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut times = Val::None;
        let mut done_1 = block(async {
            times = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.plugin_catalog:get_catalog_dir",
                                Args::default(),
                            )
                            .await?,
                            "rglob",
                            Args::new([text("*")]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !(world
                        .is_true(&world.call(&p, "is_file", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_2.push(
                        world
                            .get(&world.call(&p, "stat", Args::default()).await?, "st_mtime")
                            .await?,
                    );
                }
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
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
        Ok(if world.is_true(&times).await? {
            call(world, "builtins:max", Args::new([times.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.plugin_catalog:_live_generated_time`
fn live_generated_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let raw = world
            .call(&data, "get", Args::new([text("generated_at")]))
            .await?;
        if !(world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&raw).await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let datetime = world.look_up("datetime:datetime").await?;
            let _timezone = world.look_up("datetime:timezone").await?;
            let parsed = world
                .call(&datetime, "fromisoformat", Args::new([raw.clone()]))
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &if world.is_true(&world.get(&parsed, "tzinfo").await?).await? {
                            parsed.clone()
                        } else {
                            world
                                .call(
                                    &parsed,
                                    "replace",
                                    Args::default().with(
                                        "tzinfo",
                                        world.look_up("hermes_cli.plugin_catalog:UTC").await?,
                                    ),
                                )
                                .await?
                        },
                        "timestamp",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.plugin_catalog:_prefer_in_tree_entry`
fn prefer_in_tree_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tree = locals.take("tree");
        let live = locals.take("live");
        let tree_is_newer = locals.take("tree_is_newer");
        if equal(
            world,
            &world.get(&tree, "sha").await?,
            &world.get(&live, "sha").await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if !tree_is_newer.is_none() {
            return Ok(tree_is_newer.clone());
        }
        if world.is_true(&world.get(&tree, "version").await?).await?
            && world.is_true(&world.get(&live, "version").await?).await?
        {
            let mut done_1 = block(async {
                let version = world.look_up("packaging.version:Version").await?;
                return Ok(Flow::Return(Val::Bool(
                    ordered(
                        world,
                        &world
                            .call(
                                &version,
                                "__call__",
                                Args::new([world.get(&tree, "version").await?]),
                            )
                            .await?,
                        &world
                            .call(
                                &version,
                                "__call__",
                                Args::new([world.get(&live, "version").await?]),
                            )
                            .await?,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?,
                )));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.plugin_catalog:entries_from_live_payload`
fn entries_from_live_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let raw_entries = world
            .call(&data, "get", Args::new([text("entries")]))
            .await?;
        if !(world
            .is_instance(&raw_entries, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&raw_entries).await?
        {
            return Ok(Val::None);
        }
        let mut e = Val::None;
        let entries = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([raw_entries.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let i = part_4;
                let raw = part_5;
                if !(!{
                    e = call(
                        world,
                        "hermes_cli.plugin_catalog:entry_from_mapping",
                        Args::new([raw.clone(), {
                            let mut shown_6 = String::new();
                            shown_6 += &shown(
                                world,
                                &item(
                                    world,
                                    &world
                                        .look_up("hermes_cli.plugin_catalog:LIVE_CATALOG_URLS")
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6.push_str("#");
                            shown_6 += &shown(world, &i, ' ', "").await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
                    e.clone()
                }
                .is_none())
                {
                    continue;
                }
                all_1.push(e.clone());
            }
            all_1
        });
        if !world.is_true(&entries).await? {
            return Ok(Val::None);
        }
        let in_tree = {
            let new_7 = NewDict::default();
            let mut each_8 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.plugin_catalog:load_catalog",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let e_2 = thing_9;
                new_7.put(world.get(&e_2, "name").await?, e_2.clone());
            }
            new_7.done()
        };
        let [part_10, part_11] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.plugin_catalog:_live_generated_time",
                    Args::new([data.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.plugin_catalog:in_tree_catalog_time",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        let live_t = part_10;
        let tree_t = part_11;
        let tree_is_newer = if !live_t.is_none() && !tree_t.is_none() {
            Val::Bool(ordered(world, &tree_t, &live_t, std::cmp::Ordering::is_gt).await?)
        } else {
            Val::None
        };
        let raw_by_name = {
            let new_12 = NewDict::default();
            let mut each_13 = Each::of(world, &raw_entries).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let raw = thing_14;
                if !(world
                    .is_instance(&raw, &world.name("builtins:dict")?)
                    .await?)
                {
                    continue;
                }
                new_12.put(
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.call(&raw, "get", Args::new([text("name")])).await?]),
                    )
                    .await?,
                    raw.clone(),
                );
            }
            new_12.done()
        };
        Ok(list({
            let mut all_15 = Vec::new();
            let mut each_16 = Each::of(world, &entries).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let e_2 = thing_17;
                all_15.push(
                    if (contains(world, &in_tree, &world.get(&e_2, "name").await?).await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.plugin_catalog:_prefer_in_tree_entry",
                                    Args::new([
                                        item(world, &in_tree, &world.get(&e_2, "name").await?)
                                            .await?,
                                        e_2.clone(),
                                        tree_is_newer.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        item(world, &in_tree, &world.get(&e_2, "name").await?).await?
                    } else {
                        call(
                            world,
                            "hermes_cli.plugin_catalog:_with_curated_fields",
                            Args::new([
                                e_2.clone(),
                                world
                                    .call(
                                        &in_tree,
                                        "get",
                                        Args::new([world.get(&e_2, "name").await?]),
                                    )
                                    .await?,
                                {
                                    let first_18 = world
                                        .call(
                                            &raw_by_name,
                                            "get",
                                            Args::new([world.get(&e_2, "name").await?]),
                                        )
                                        .await?;
                                    if world.is_true(&first_18).await? {
                                        first_18
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                            ]),
                        )
                        .await?
                    },
                );
            }
            all_15
        }))
    })
}

/// `hermes_cli.plugin_catalog:load_catalog_cached`
fn load_catalog_cached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let max_age = locals.take("max_age");
        let cache = call(
            world,
            "hermes_cli.plugin_catalog:_live_cache_path",
            Args::default(),
        )
        .await?;
        let mut data = Val::None;
        let mut done_1 = block(async {
            if ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &world
                        .get(
                            &world.call(&cache, "stat", Args::default()).await?,
                            "st_mtime",
                        )
                        .await?,
                )
                .await?,
                &max_age,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &cache,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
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
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.plugin_catalog:entries_from_live_payload",
            Args::new([data.clone()]),
        )
        .await
    })
}

/// `hermes_cli.plugin_catalog:refresh_catalog_once`
fn refresh_catalog_once(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .call(
                &world
                    .look_up("hermes_cli.plugin_catalog:_update_catalog")
                    .await?,
                "get",
                Args::default(),
            )
            .await?
            .is_none()
        {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.plugin_catalog:_update_catalog")
                    .await?,
                "set",
                Args::new([call(
                    world,
                    "hermes_cli.plugin_catalog:cache",
                    Args::new([world.closure(
                        "hermes_cli.plugin_catalog:refresh_catalog_once.<locals>.<lambda>",
                        &[],
                        refresh_catalog_once_lambda,
                        vec![],
                        &[],
                    )]),
                )
                .await?]),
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
                        .look_up("hermes_cli.plugin_catalog:_update_catalog")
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

/// `hermes_cli.plugin_catalog:refresh_catalog_once.<locals>.<lambda>`
fn refresh_catalog_once_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "hermes_cli.plugin_catalog:fetch_live_catalog",
            Args::default().with("force", Val::Bool(true)),
        )
        .await?)
    })
}

/// `hermes_cli.plugin_catalog:_catalog_payload`
fn catalog_payload(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &{
                    let first_1 = world
                        .call(
                            &world
                                .look_up("hermes_cli.plugin_catalog:_update_catalog")
                                .await?,
                            "get",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .look_up("hermes_cli.plugin_catalog:fetch_live_catalog")
                            .await?
                    }
                },
                "__call__",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.plugin_catalog:load_catalog_live`
fn load_catalog_live(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let merged = call(
            world,
            "hermes_cli.plugin_catalog:entries_from_live_payload",
            Args::new([call(
                world,
                "hermes_cli.plugin_catalog:_catalog_payload",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        if !merged.is_none() {
            return Ok(merged.clone());
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.plugin_catalog:load_catalog",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e = thing_3;
                all_1.push(
                    call(
                        world,
                        "dataclasses:replace",
                        Args::new([e.clone()]).with("shipped_fallback", Val::Bool(true)),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.plugin_catalog:_with_curated_fields`
fn with_curated_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.take("live");
        let tree = locals.take("tree");
        let raw = locals.take("raw");
        if tree.is_none()
            || (!equal(
                world,
                &world.get(&tree, "sha").await?,
                &world.get(&live, "sha").await?,
            )
            .await?)
        {
            return Ok(live.clone());
        }
        let missing = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.plugin_catalog:_CURATED_FIELDS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(!contains(world, &raw, &key).await?) {
                    continue;
                }
                new_1.put(
                    key.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([tree.clone(), key.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        };
        Ok(if world.is_true(&missing).await? {
            call(
                world,
                "dataclasses:replace",
                Args::new([live.clone()]).all_named(&missing, world).await?,
            )
            .await?
        } else {
            live.clone()
        })
    })
}

/// `hermes_cli.plugin_catalog:get_live_catalog_entry`
fn get_live_catalog_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.plugin_catalog:load_catalog_live",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let e = thing_4;
                if !(equal(world, &world.get(&e, "name").await?, &name).await?) {
                    continue;
                }
                found_1 = Some(e.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.plugin_catalog:is_allowed_image_url",
        is_allowed_image_url
    ),
    code!("hermes_cli.plugin_catalog:is_https_url", is_https_url),
    code!("hermes_cli.plugin_catalog:_default_here", default_here),
    code!(
        "hermes_cli.plugin_catalog:PluginCatalogEntry.install_identifier",
        plugin_catalog_entry_install_identifier
    ),
    code!(
        "hermes_cli.plugin_catalog:PluginCatalogEntry.to_dict",
        plugin_catalog_entry_to_dict
    ),
    code!("hermes_cli.plugin_catalog:get_catalog_dir", get_catalog_dir),
    code!("hermes_cli.plugin_catalog:_str_list", str_list),
    code!(
        "hermes_cli.plugin_catalog:_reviewed_scan_finding",
        reviewed_scan_finding
    ),
    code!("hermes_cli.plugin_catalog:_reviewed_lines", reviewed_lines),
    code!(
        "hermes_cli.plugin_catalog:_reviewed_scan_findings",
        reviewed_scan_findings
    ),
    code!(
        "hermes_cli.plugin_catalog:entry_from_mapping",
        entry_from_mapping
    ),
    code!("hermes_cli.plugin_catalog:_read_yaml", read_yaml),
    code!("hermes_cli.plugin_catalog:load_catalog", load_catalog),
    code!(
        "hermes_cli.plugin_catalog:_live_cache_path",
        live_cache_path
    ),
    code!(
        "hermes_cli.plugin_catalog:_stale_live_cache",
        stale_live_cache
    ),
    code!(
        "hermes_cli.plugin_catalog:_download_live_catalog",
        download_live_catalog
    ),
    code!(
        "hermes_cli.plugin_catalog:_check_live_payload",
        check_live_payload
    ),
    code!("hermes_cli.plugin_catalog:_download_from", download_from),
    code!("hermes_cli.plugin_catalog:_read_capped", read_capped),
    code!(
        "hermes_cli.plugin_catalog:fetch_live_catalog",
        fetch_live_catalog
    ),
    code!(
        "hermes_cli.plugin_catalog:in_tree_catalog_time",
        in_tree_catalog_time
    ),
    code!(
        "hermes_cli.plugin_catalog:_catalog_worktree_mtime",
        catalog_worktree_mtime
    ),
    code!(
        "hermes_cli.plugin_catalog:_live_generated_time",
        live_generated_time
    ),
    code!(
        "hermes_cli.plugin_catalog:_prefer_in_tree_entry",
        prefer_in_tree_entry
    ),
    code!(
        "hermes_cli.plugin_catalog:entries_from_live_payload",
        entries_from_live_payload
    ),
    code!(
        "hermes_cli.plugin_catalog:load_catalog_cached",
        load_catalog_cached
    ),
    code!(
        "hermes_cli.plugin_catalog:refresh_catalog_once",
        refresh_catalog_once
    ),
    code!(
        "hermes_cli.plugin_catalog:refresh_catalog_once.<locals>.<lambda>",
        refresh_catalog_once_lambda
    ),
    code!(
        "hermes_cli.plugin_catalog:_catalog_payload",
        catalog_payload
    ),
    code!(
        "hermes_cli.plugin_catalog:load_catalog_live",
        load_catalog_live
    ),
    code!(
        "hermes_cli.plugin_catalog:_with_curated_fields",
        with_curated_fields
    ),
    code!(
        "hermes_cli.plugin_catalog:get_live_catalog_entry",
        get_live_catalog_entry
    ),
];
