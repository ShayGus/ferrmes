//! `agent.i18n_layers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.i18n_layers:normalize_language_id`
fn normalize_language_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &call(world, "builtins:str", Args::new([value.clone()]))
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        "replace",
                        Args::new([text("_"), text("-")]),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `agent.i18n_layers:is_language_id`
fn is_language_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world.look_up("agent.i18n_layers:_LANGUAGE_ID_RE").await?,
                    "match",
                    Args::new([call(
                        world,
                        "agent.i18n_layers:normalize_language_id",
                        Args::new([value.clone()]),
                    )
                    .await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.i18n_layers:flatten`
fn flatten(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let prefix = locals.take("prefix");
        let out = locals.take("out");
        let flat = if out.is_none() {
            NewDict::default().done()
        } else {
            out.clone()
        };
        if world
            .is_instance(&node, &world.look_up("agent.i18n_layers:Mapping").await?)
            .await?
        {
            let mut each_1 =
                Each::of(world, &world.call(&node, "items", Args::default()).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key = part_3;
                let value = part_4;
                call(
                    world,
                    "agent.i18n_layers:flatten",
                    Args::new([
                        value.clone(),
                        if world.is_true(&prefix).await? {
                            {
                                let mut shown_5 = String::new();
                                shown_5 += &shown(world, &prefix, ' ', "").await?;
                                shown_5.push_str(".");
                                shown_5 += &shown(world, &key, ' ', "").await?;
                                Val::from(shown_5)
                            }
                        } else {
                            call(world, "builtins:str", Args::new([key.clone()])).await?
                        },
                        flat.clone(),
                    ]),
                )
                .await?;
            }
        } else if world
            .is_instance(&node, &world.name("builtins:str")?)
            .await?
        {
            put_item(world, &flat, &prefix, node.clone()).await?;
        }
        Ok(flat.clone())
    })
}

/// `agent.i18n_layers:non_text_leaves`
fn non_text_leaves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let prefix = locals.take("prefix");
        if world
            .is_instance(&node, &world.look_up("agent.i18n_layers:Mapping").await?)
            .await?
        {
            let found = list(vec![]);
            let mut each_1 =
                Each::of(world, &world.call(&node, "items", Args::default()).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key = part_3;
                let value = part_4;
                world
                    .call(
                        &found,
                        "extend",
                        Args::new([call(
                            world,
                            "agent.i18n_layers:non_text_leaves",
                            Args::new([
                                value.clone(),
                                if world.is_true(&prefix).await? {
                                    {
                                        let mut shown_5 = String::new();
                                        shown_5 += &shown(world, &prefix, ' ', "").await?;
                                        shown_5.push_str(".");
                                        shown_5 += &shown(world, &key, ' ', "").await?;
                                        Val::from(shown_5)
                                    }
                                } else {
                                    call(world, "builtins:str", Args::new([key.clone()])).await?
                                },
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            return Ok(found.clone());
        }
        Ok(
            if world
                .is_instance(&node, &world.name("builtins:str")?)
                .await?
            {
                list(vec![])
            } else {
                list(vec![{
                    let first_6 = prefix.clone();
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        text("<root>")
                    }
                }])
            },
        )
    })
}

/// `agent.i18n_layers:parse_locale_file`
fn parse_locale_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let yaml = world.look_up("hermes_yaml").await?;
        let mut data = Val::None;
        let scope_1 = world
            .call(
                &call(world, "agent.i18n_layers:Path", Args::new([path.clone()])).await?,
                "open",
                Args::new([text("r")]).with("encoding", text("utf-8-sig")),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let handle = entered_3;
            data = world
                .call(&yaml, "safe_load", Args::new([handle.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if data.is_none() {
            return Ok(NewDict::default().done());
        }
        if !(world
            .is_instance(&data, &world.look_up("agent.i18n_layers:Mapping").await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &path, ' ', "").await?;
                        shown_4.push_str(": top level must be a mapping, got ");
                        shown_4 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([data.clone()]))
                                        .await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "agent.i18n_layers:flatten",
            Args::new([data.clone()]),
        )
        .await
    })
}

/// `agent.i18n_layers:load_locale_source`
fn load_locale_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        if world
            .is_instance(&source, &world.look_up("agent.i18n_layers:Mapping").await?)
            .await?
        {
            return call(
                world,
                "agent.i18n_layers:flatten",
                Args::new([source.clone()]),
            )
            .await;
        }
        if world
            .is_instance(
                &source,
                &Val::tuple([
                    world.name("builtins:str")?,
                    world.look_up("agent.i18n_layers:Path").await?,
                ]),
            )
            .await?
        {
            return call(
                world,
                "agent.i18n_layers:parse_locale_file",
                Args::new([
                    call(world, "agent.i18n_layers:Path", Args::new([source.clone()])).await?,
                ]),
            )
            .await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:TypeError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1
                        .push_str("locale source must be a mapping or a path to a YAML file, got ");
                    shown_1 += &shown(
                        world,
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([source.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `agent.i18n_layers:scan_locale_dir`
fn scan_locale_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut directory = locals.take("directory");
        directory = call(
            world,
            "agent.i18n_layers:Path",
            Args::new([directory.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let found = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.call(&directory, "iterdir", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let match_ = world
                .call(
                    &world.look_up("agent.i18n_layers:_LOCALE_FILE_RE").await?,
                    "match",
                    Args::new([world.get(&path, "name").await?]),
                )
                .await?;
            if match_.is_none()
                || !(world
                    .is_true(&world.call(&path, "is_file", Args::default()).await?)
                    .await?)
            {
                continue;
            }
            let surface = {
                let first_3 = world
                    .call(&match_, "group", Args::new([text("surface")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    world.look_up("agent.i18n_layers:CORE_SURFACE").await?
                }
            };
            if !contains(
                world,
                &world.look_up("agent.i18n_layers:SURFACES").await?,
                &surface,
            )
            .await?
            {
                world
                    .call(
                        &world.look_up("agent.i18n_layers:logger").await?,
                        "warning",
                        Args::new([
                            text(
                                "Ignoring locale file %s: unknown surface %r (expected one of %s)",
                            ),
                            path.clone(),
                            surface.clone(),
                            world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world
                                        .look_up("agent.i18n_layers:SURFACES")
                                        .await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                continue;
            }
            world
                .call(
                    &found,
                    "append",
                    Args::new([Val::tuple([
                        world
                            .call(&match_, "group", Args::new([text("lang")]))
                            .await?,
                        surface.clone(),
                        path.clone(),
                    ])]),
                )
                .await?;
        }
        Ok(found.clone())
    })
}

/// `agent.i18n_layers:_reset_facade`
fn reset_facade(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reset_language_cache = world.look_up("agent.i18n:reset_language_cache").await?;
        world
            .call(&reset_language_cache, "__call__", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `agent.i18n_layers:register_pack`
fn register_pack(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lang = locals.take("lang");
        let surface = locals.take("surface");
        let messages = locals.take("messages");
        let source = locals.take("source");
        let endonym = locals.take("endonym");
        let rtl = locals.take("rtl");
        let lang_id = call(
            world,
            "agent.i18n_layers:normalize_language_id",
            Args::new([lang.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.i18n_layers:is_language_id",
                    Args::new([lang_id.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("invalid language id ");
                        shown_1 += &shown(world, &lang, 'r', "").await?;
                        shown_1.push_str(" (expected e.g. 'pl', 'pt-br', 'zh-hant')");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world.look_up("agent.i18n_layers:SURFACES").await?,
            &surface,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("unknown locale surface ");
                        shown_2 += &shown(world, &surface, 'r', "").await?;
                        shown_2.push_str(" (expected one of ");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world
                                        .look_up("agent.i18n_layers:SURFACES")
                                        .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(")");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let entry = call(
            world,
            "agent.i18n_layers:PackEntry",
            Args::new([
                lang_id.clone(),
                surface.clone(),
                call(world, "builtins:dict", Args::new([messages.clone()])).await?,
                source.clone(),
                {
                    let first_3 = endonym.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                },
                call(world, "builtins:bool", Args::new([rtl.clone()])).await?,
                call(
                    world,
                    "builtins:next",
                    Args::new([world.look_up("agent.i18n_layers:_tokens").await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let scope_4 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            world
                .call(
                    &world.look_up("agent.i18n_layers:_packs").await?,
                    "append",
                    Args::new([entry.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "agent.i18n_layers:_reset_facade", Args::default()).await?;
        world
            .call(
                &world.look_up("agent.i18n_layers:logger").await?,
                "debug",
                Args::new([
                    text("i18n pack registered: %s/%s from %s (%d keys)"),
                    lang_id.clone(),
                    surface.clone(),
                    source.clone(),
                    call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&entry, "messages").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(entry.clone())
    })
}

/// `agent.i18n_layers:unregister_pack`
fn unregister_pack(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut done_3 = block(async {
                world
                    .call(
                        &world.look_up("agent.i18n_layers:_packs").await?,
                        "remove",
                        Args::new([entry.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "agent.i18n_layers:_reset_facade", Args::default()).await?;
        Ok(Val::Bool(true))
    })
}

/// `agent.i18n_layers:pack_layer`
fn pack_layer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lang = locals.take("lang");
        let surface = locals.take("surface");
        let key = Val::tuple([lang.clone(), surface.clone()]);
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let cached = world
                .call(
                    &world.look_up("agent.i18n_layers:_pack_cache").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !cached.is_none() {
                return Ok(Flow::Return(cached.clone()));
            }
            let merged = NewDict::default().done();
            let mut each_3 =
                Each::of(world, &world.look_up("agent.i18n_layers:_packs").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                if (equal(world, &world.get(&entry, "lang").await?, &lang).await?)
                    && (equal(world, &world.get(&entry, "surface").await?, &surface).await?)
                {
                    world
                        .call(
                            &merged,
                            "update",
                            Args::new([world.get(&entry, "messages").await?]),
                        )
                        .await?;
                }
            }
            let new_5 = merged.clone();
            put_item(
                world,
                &world.look_up("agent.i18n_layers:_pack_cache").await?,
                &key,
                new_5,
            )
            .await?;
            return Ok(Flow::Return(merged.clone()));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.i18n_layers:pack_surfaces`
fn pack_surfaces(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 =
                            Each::of(world, &world.look_up("agent.i18n_layers:_packs").await?)
                                .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let entry = thing_5;
                            all_3.push(Val::tuple([
                                world.get(&entry, "lang").await?,
                                world.get(&entry, "surface").await?,
                            ]));
                        }
                        all_3
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.i18n_layers:pack_languages`
fn pack_languages(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(world, "agent.i18n_layers:pack_surfaces", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let lang = part_4;
                    let _surface = part_5;
                    all_1.push(lang.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `agent.i18n_layers:pack_info`
fn pack_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lang = locals.take("lang");
        let mut entries = Val::None;
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            entries = list({
                let mut all_3 = Vec::new();
                let mut each_4 =
                    Each::of(world, &world.look_up("agent.i18n_layers:_packs").await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let entry = thing_5;
                    if !(equal(world, &world.get(&entry, "lang").await?, &lang).await?) {
                        continue;
                    }
                    all_3.push(entry.clone());
                }
                all_3
            });
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&entries).await? {
            return Ok(Val::None);
        }
        let endonym = {
            let mut found_6 = None;
            let mut each_8 = Each::of(
                world,
                &call(world, "builtins:reversed", Args::new([entries.clone()])).await?,
            )
            .await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let entry = thing_9;
                if !(world.is_true(&world.get(&entry, "endonym").await?).await?) {
                    continue;
                }
                found_6 = Some(world.get(&entry, "endonym").await?);
                break 'search_7;
            }
            match found_6 {
                Some(found_6) => found_6,
                None => Val::None,
            }
        };
        let rtl = {
            let mut found_10 = None;
            let mut each_12 = Each::of(
                world,
                &call(world, "builtins:reversed", Args::new([entries.clone()])).await?,
            )
            .await?;
            'search_11: while let Some(thing_13) = each_12.next(world).await? {
                let entry = thing_13;
                if !(!world.get(&entry, "endonym").await?.is_none()) {
                    continue;
                }
                found_10 = Some(world.get(&entry, "rtl").await?);
                break 'search_11;
            }
            match found_10 {
                Some(found_10) => found_10,
                None => {
                    world
                        .get(&item(world, &entries, &Val::Int(-1)).await?, "rtl")
                        .await?
                }
            }
        };
        Ok({
            let new_14 = NewDict::default();
            new_14.put(text("endonym"), endonym.clone());
            new_14.put(text("rtl"), rtl.clone());
            new_14.put(
                text("source"),
                world
                    .get(&item(world, &entries, &Val::Int(-1)).await?, "source")
                    .await?,
            );
            new_14.done()
        })
    })
}

/// `agent.i18n_layers:overlay_dir`
fn overlay_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Div,
            &call(world, "agent.i18n_layers:Path", Args::new([home.clone()])).await?,
            &text("locales"),
        )
        .await
    })
}

/// `agent.i18n_layers:overlay_layer`
fn overlay_layer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let lang = locals.take("lang");
        let surface = locals.take("surface");
        let key = Val::tuple([
            call(world, "builtins:str", Args::new([home.clone()])).await?,
            lang.clone(),
            surface.clone(),
        ]);
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let cached = world
                .call(
                    &world.look_up("agent.i18n_layers:_overlay_cache").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !cached.is_none() {
                return Ok(Flow::Return(cached.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let name = if equal(
            world,
            &surface,
            &world.look_up("agent.i18n_layers:CORE_SURFACE").await?,
        )
        .await?
        {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &lang, ' ', "").await?;
                shown_3.push_str(".yaml");
                Val::from(shown_3)
            }
        } else {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &lang, ' ', "").await?;
                shown_4.push_str(".");
                shown_4 += &shown(world, &surface, ' ', "").await?;
                shown_4.push_str(".yaml");
                Val::from(shown_4)
            }
        };
        let path = op(
            world,
            Op::Div,
            &call(
                world,
                "agent.i18n_layers:overlay_dir",
                Args::new([home.clone()]),
            )
            .await?,
            &name,
        )
        .await?;
        let mut flat = NewDict::default().done();
        if world
            .is_true(&world.call(&path, "is_file", Args::default()).await?)
            .await?
        {
            let mut done_5 = block(async {
                flat = call(
                    world,
                    "agent.i18n_layers:parse_locale_file",
                    Args::new([path.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("agent.i18n_layers:logger").await?,
                                "warning",
                                Args::new([
                                    text("Failed to load i18n overlay %s: %s"),
                                    path.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        flat = NewDict::default().done();
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let scope_7 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            let new_9 = flat.clone();
            put_item(
                world,
                &world.look_up("agent.i18n_layers:_overlay_cache").await?,
                &key,
                new_9,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(flat.clone())
    })
}

/// `agent.i18n_layers:overlay_surfaces`
fn overlay_surfaces(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let key = call(world, "builtins:str", Args::new([home.clone()])).await?;
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let cached = world
                .call(
                    &world
                        .look_up("agent.i18n_layers:_overlay_files_cache")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !cached.is_none() {
                return Ok(Flow::Return(cached.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let found = call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "agent.i18n_layers:scan_locale_dir",
                        Args::new([call(
                            world,
                            "agent.i18n_layers:overlay_dir",
                            Args::new([home.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
                    let lang = part_6;
                    let surface = part_7;
                    let _path = part_8;
                    all_3.push(Val::tuple([lang.clone(), surface.clone()]));
                }
                all_3
            })]),
        )
        .await?;
        let scope_9 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_9).await?;
        let done_10 = block(async {
            let new_11 = found.clone();
            put_item(
                world,
                &world
                    .look_up("agent.i18n_layers:_overlay_files_cache")
                    .await?,
                &key,
                new_11,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_9, done_10).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(found.clone())
    })
}

/// `agent.i18n_layers:overlay_languages`
fn overlay_languages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "agent.i18n_layers:overlay_surfaces",
                        Args::new([home.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let lang = part_4;
                    let _surface = part_5;
                    all_1.push(lang.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `agent.i18n_layers:surface_catalog`
fn surface_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let lang = locals.take("lang");
        let surface = locals.take("surface");
        let merged = call(
            world,
            "builtins:dict",
            Args::new([call(
                world,
                "agent.i18n_layers:overlay_layer",
                Args::new([home.clone(), lang.clone(), surface.clone()]),
            )
            .await?]),
        )
        .await?;
        world
            .call(
                &merged,
                "update",
                Args::new([call(
                    world,
                    "agent.i18n_layers:pack_layer",
                    Args::new([lang.clone(), surface.clone()]),
                )
                .await?]),
            )
            .await?;
        Ok(merged.clone())
    })
}

/// `agent.i18n_layers:layered_languages`
fn layered_languages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Or,
            &call(
                world,
                "agent.i18n_layers:overlay_languages",
                Args::new([home.clone()]),
            )
            .await?,
            &call(world, "agent.i18n_layers:pack_languages", Args::default()).await?,
        )
        .await
    })
}

/// `agent.i18n_layers:clear_cache`
fn clear_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("agent.i18n_layers:_pack_cache").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world.look_up("agent.i18n_layers:_overlay_cache").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("agent.i18n_layers:_overlay_files_cache")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.i18n_layers:_reset_registry_for_tests`
fn reset_registry_for_tests(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("agent.i18n_layers:_packs").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "agent.i18n_layers:clear_cache", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `agent.i18n_layers:registered_packs`
fn registered_packs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([world.look_up("agent.i18n_layers:_packs").await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.i18n_layers:normalize_language_id",
        normalize_language_id
    ),
    code!("agent.i18n_layers:is_language_id", is_language_id),
    code!("agent.i18n_layers:flatten", flatten),
    code!("agent.i18n_layers:non_text_leaves", non_text_leaves),
    code!("agent.i18n_layers:parse_locale_file", parse_locale_file),
    code!("agent.i18n_layers:load_locale_source", load_locale_source),
    code!("agent.i18n_layers:scan_locale_dir", scan_locale_dir),
    code!("agent.i18n_layers:_reset_facade", reset_facade),
    code!("agent.i18n_layers:register_pack", register_pack),
    code!("agent.i18n_layers:unregister_pack", unregister_pack),
    code!("agent.i18n_layers:pack_layer", pack_layer),
    code!("agent.i18n_layers:pack_surfaces", pack_surfaces),
    code!("agent.i18n_layers:pack_languages", pack_languages),
    code!("agent.i18n_layers:pack_info", pack_info),
    code!("agent.i18n_layers:overlay_dir", overlay_dir),
    code!("agent.i18n_layers:overlay_layer", overlay_layer),
    code!("agent.i18n_layers:overlay_surfaces", overlay_surfaces),
    code!("agent.i18n_layers:overlay_languages", overlay_languages),
    code!("agent.i18n_layers:surface_catalog", surface_catalog),
    code!("agent.i18n_layers:layered_languages", layered_languages),
    code!("agent.i18n_layers:clear_cache", clear_cache),
    code!(
        "agent.i18n_layers:_reset_registry_for_tests",
        reset_registry_for_tests
    ),
    code!("agent.i18n_layers:registered_packs", registered_packs),
];
