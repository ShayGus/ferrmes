//! `hermes_cli.config_credential_values` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_credential_values:_is_marker_word`
fn is_marker_word(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let lowered = world.call(&candidate, "lower", Args::default()).await?;
        Ok({
            let first_2 = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("hermes_cli.config_credential_values:_BARE_MASKS")
                        .await?,
                    &lowered,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(
                            &lowered,
                            "startswith",
                            Args::new([Val::tuple([text("«redacted"), text("[redacted")])]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(world, "builtins:bool", Args::new([world.call(&world.look_up("hermes_cli.config_credential_values:_FENCED_REDACTED_RE").await?, "fullmatch", Args::new([candidate.clone()])).await?])).await?
                    }
                }
            }
        })
    })
}

/// `hermes_cli.config_credential_values:_is_bare_mask`
fn is_bare_mask(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let shapes = locals.take("shapes");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:_is_marker_word",
                    Args::new([candidate.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_2 = shapes.clone();
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_1 = world
                            .call(
                                &world
                                    .look_up("hermes_cli.config_credential_values:_STARS_RE")
                                    .await?,
                                "fullmatch",
                                Args::new([candidate.clone()]),
                            )
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli.config_credential_values:_ELLIPSIS_MASK_RE",
                                        )
                                        .await?,
                                    "fullmatch",
                                    Args::new([candidate.clone()]),
                                )
                                .await?
                        }
                    }]),
                )
                .await?
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.config_credential_values:_mask_candidate`
fn mask_candidate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(text(""));
        }
        let mut candidate = world
            .call(
                &world.call(&value, "strip", Args::default()).await?,
                "strip",
                Args::new([text("\"'")]),
            )
            .await?;
        let scheme = world
            .call(
                &world
                    .look_up("hermes_cli.config_credential_values:_AUTH_SCHEME_RE")
                    .await?,
                "match",
                Args::new([candidate.clone()]),
            )
            .await?;
        if world.is_true(&scheme).await? {
            candidate = item(
                world,
                &candidate,
                &slice(
                    world,
                    world.call(&scheme, "end", Args::default()).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
        }
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.config_credential_values:_ENV_REF_RE")
                                .await?,
                            "fullmatch",
                            Args::new([candidate.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                text("")
            } else {
                candidate.clone()
            },
        )
    })
}

/// `hermes_cli.config_credential_values:is_redacted_credential_value`
fn is_redacted_credential_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let shapes = locals.take("shapes");
        let candidate = call(
            world,
            "hermes_cli.config_credential_values:_mask_candidate",
            Args::new([value.clone()]),
        )
        .await?;
        if !world.is_true(&candidate).await? {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:_is_marker_word",
                    Args::new([candidate.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &world.call(&candidate, "split", Args::default()).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let token = thing_4;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_credential_values:_is_masked_token",
                            Args::new([token.clone(), shapes.clone()]),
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
        }))
    })
}

/// `hermes_cli.config_credential_values:_is_masked_token`
fn is_masked_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let shapes = locals.take("shapes");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:_is_bare_mask",
                    Args::new([candidate.clone()]).with("shapes", shapes.clone()),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let prefix = world
            .call(
                &world
                    .look_up("hermes_cli.config_credential_values:_KEPT_PREFIX_RE")
                    .await?,
                "match",
                Args::new([candidate.clone()]),
            )
            .await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([prefix.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.config_credential_values:_is_bare_mask",
                    Args::new([item(
                        world,
                        &candidate,
                        &slice(
                            world,
                            world.call(&prefix, "end", Args::default()).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?])
                    .with("shapes", shapes.clone()),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.config_credential_values:_is_password_name`
fn is_password_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("hermes_cli.config_credential_values:_PASSWORD_NAME_RE")
                        .await?,
                    "search",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &key,
                                                "rsplit",
                                                Args::new([text("."), Val::Int(1)]),
                                            )
                                            .await?,
                                        &Val::Int(-1),
                                    )
                                    .await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            "replace",
                            Args::new([text("-"), text("_")]),
                        )
                        .await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.config_credential_values:_masks_of`
fn masks_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored = locals.take("stored");
        if !(world
            .is_instance(&stored, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&stored).await?
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.config_credential_values:_ENV_REF_RE")
                                .await?,
                            "fullmatch",
                            Args::new([world.call(&stored, "strip", Args::default()).await?]),
                        )
                        .await?,
                )
                .await?
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let mask_token = world.look_up("agent.redact:_mask_token").await?;
        let mask_token_nonreusable = world
            .look_up("agent.redact:_mask_token_nonreusable")
            .await?;
        let mask_secret = world.look_up("agent.redact:mask_secret").await?;
        set(
            world,
            vec![
                text("***"),
                world
                    .call(&mask_secret, "__call__", Args::new([stored.clone()]))
                    .await?,
                world
                    .call(&mask_token, "__call__", Args::new([stored.clone()]))
                    .await?,
                world
                    .call(
                        &mask_token_nonreusable,
                        "__call__",
                        Args::new([stored.clone()]),
                    )
                    .await?,
            ],
        )
        .await
    })
}

/// `hermes_cli.config_credential_values:_may_be_mask`
fn may_be_mask(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:is_redacted_credential_value",
                    Args::new([value.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_2 = call(
                world,
                "hermes_cli.config_credential_values:_is_password_name",
                Args::new([key.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        world
                            .is_instance(&value, &world.name("builtins:str")?)
                            .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(contains(world, &value, &text("...")).await?)
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.config_credential_values:_is_mask_write_back`
fn is_mask_write_back(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let stored = locals.take("stored");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:_is_password_name",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.config_credential_values:is_redacted_credential_value",
                Args::new([value.clone()]),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:is_redacted_credential_value",
                    Args::new([value.clone()]).with("shapes", Val::Bool(false)),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let candidate = call(
            world,
            "hermes_cli.config_credential_values:_mask_candidate",
            Args::new([value.clone()]),
        )
        .await?;
        let olds = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &stored).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let old = thing_3;
                if !(world
                    .is_instance(&old, &world.name("builtins:str")?)
                    .await?
                    && (!equal(world, &old, &value).await?))
                {
                    continue;
                }
                all_1.push(old.clone());
            }
            all_1
        });
        Ok({
            let first_8 = call(world, "builtins:bool", Args::new([candidate.clone()])).await?;
            if world.is_true(&first_8).await? {
                Val::Bool({
                    let mut found_4 = false;
                    let mut each_6 = Each::of(world, &olds).await?;
                    'search_5: while let Some(thing_7) = each_6.next(world).await? {
                        let old = thing_7;
                        if (contains(
                            world,
                            &call(
                                world,
                                "hermes_cli.config_credential_values:_masks_of",
                                Args::new([old.clone()]),
                            )
                            .await?,
                            &candidate,
                        )
                        .await?)
                        {
                            found_4 = true;
                            break 'search_5;
                        }
                    }
                    found_4
                })
            } else {
                first_8
            }
        })
    })
}

/// `hermes_cli.config_credential_values:_is_credential_env_name`
fn is_credential_env_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let optional_env_vars = world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?;
        let is_secret_config_key = world
            .look_up("hermes_cli.config:_is_secret_config_key")
            .await?;
        let meta = world
            .call(
                &optional_env_vars,
                "get",
                Args::new([world.call(&key, "upper", Args::default()).await?]),
            )
            .await?;
        Ok({
            let first_2 = world
                .call(&is_secret_config_key, "__call__", Args::new([key.clone()]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        world
                            .is_instance(&meta, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(matches!(
                            world
                                .call(&meta, "get", Args::new([text("password")]))
                                .await?,
                            Val::Bool(true)
                        ))
                    } else {
                        first_1
                    }
                }
            }
        })
    })
}

/// `hermes_cli.config_credential_values:_stored_env_values`
fn stored_env_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let unscopedsecreterror = world
            .look_up("agent.secret_scope:UnscopedSecretError")
            .await?;
        let scoped_environ_get = world
            .look_up("hermes_cli.config:_scoped_environ_get")
            .await?;
        let load_env = world.look_up("hermes_cli.config:load_env").await?;
        let mut scoped = Val::None;
        let mut done_1 = block(async {
            scoped = world
                .call(&scoped_environ_get, "__call__", Args::new([key.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &unscopedsecreterror).await? {
                done_1 = block(async {
                    scoped = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            world
                .call(
                    &world.call(&load_env, "__call__", Args::default()).await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?,
            scoped.clone(),
        ]))
    })
}

/// `hermes_cli.config_credential_values:refuse_redacted_env_value`
fn refuse_redacted_env_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:_may_be_mask",
                    Args::new([key.clone(), value.clone()]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_credential_values:_is_credential_env_name",
                        Args::new([key.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_credential_values:_is_mask_write_back",
                    Args::new([
                        key.clone(),
                        value.clone(),
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.config_credential_values:_is_password_name",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            call(
                                world,
                                "hermes_cli.config_credential_values:_stored_env_values",
                                Args::new([key.clone()]),
                            )
                            .await?
                        } else {
                            Val::tuple([])
                        },
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Refusing to save ");
shown_1 += &shown(world, &world.call(&key, "upper", Args::default()).await?, ' ', "").await?;
shown_1.push_str(": the value is a redacted display mask, not the credential. Enter the real secret (or leave it unchanged).");
Val::from(shown_1) }])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_credential_values:_list_item_identity`
fn list_item_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        if world
            .is_instance(&item_, &world.name("builtins:dict")?)
            .await?
        {
            let mut each_1 =
                Each::of(world, &Val::tuple([text("name"), text("id"), text("key")])).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let field = thing_2;
                if world
                    .is_instance(
                        &world
                            .call(&item_, "get", Args::new([field.clone()]))
                            .await?,
                        &Val::tuple([world.name("builtins:str")?, world.name("builtins:int")?]),
                    )
                    .await?
                {
                    return Ok({
                        let mut shown_3 = String::new();
                        shown_3.push_str("[");
                        shown_3 += &shown(world, &field, ' ', "").await?;
                        shown_3.push_str("=");
                        shown_3 +=
                            &shown(world, &item(world, &item_, &field).await?, ' ', "").await?;
                        shown_3.push_str("]");
                        Val::from(shown_3)
                    });
                }
            }
        }
        Ok(text("[*]"))
    })
}

/// `hermes_cli.config_credential_values:_credential_leaves`
fn credential_leaves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let doc = locals.take("doc");
        let path = locals.take("path");
        let where_ = locals.take("where");
        let is_secret_config_key = world
            .look_up("hermes_cli.config:_is_secret_config_key")
            .await?;
        let mut items = Val::None;
        if world
            .is_instance(&doc, &world.name("builtins:dict")?)
            .await?
        {
            items = world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 =
                        Each::of(world, &world.call(&doc, "items", Args::default()).await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let k = part_4;
                        let v = part_5;
                        all_1.push(Val::tuple([
                            call(world, "builtins:str", Args::new([k.clone()])).await?,
                            call(world, "builtins:str", Args::new([k.clone()])).await?,
                            v.clone(),
                        ]));
                    }
                    all_1
                }))
                .await?;
        } else if world
            .is_instance(&doc, &world.name("builtins:list")?)
            .await?
        {
            items = world
                .iterator(&list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &call(world, "builtins:enumerate", Args::new([doc.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let i = part_9;
                        let v = part_10;
                        all_6.push(Val::tuple([
                            call(world, "builtins:str", Args::new([i.clone()])).await?,
                            call(
                                world,
                                "hermes_cli.config_credential_values:_list_item_identity",
                                Args::new([v.clone()]),
                            )
                            .await?,
                            v.clone(),
                        ]));
                    }
                    all_6
                }))
                .await?;
        } else {
            return Ok(Val::None);
        }
        let mut each_11 = Each::of(world, &items).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14, part_15] = unpack(world, &thing_12).await?;
            let key = part_13;
            let loc = part_14;
            let child = part_15;
            if world
                .is_true(
                    &world
                        .call(&is_secret_config_key, "__call__", Args::new([key.clone()]))
                        .await?,
                )
                .await?
                && !(world
                    .is_instance(
                        &child,
                        &Val::tuple([world.name("builtins:dict")?, world.name("builtins:list")?]),
                    )
                    .await?)
            {
                locals
                    .give(Val::tuple([
                        world
                            .call(
                                &text("."),
                                "join",
                                Args::new([
                                    op(world, Op::Add, &path, &Val::tuple([key.clone()])).await?
                                ]),
                            )
                            .await?,
                        op(world, Op::Add, &where_, &Val::tuple([loc.clone()])).await?,
                        child.clone(),
                    ]))
                    .await?;
            } else {
                drop({
                    let mut each_16 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.config_credential_values:_credential_leaves",
                            Args::new([
                                child.clone(),
                                op(world, Op::Add, &path, &Val::tuple([key.clone()])).await?,
                                op(world, Op::Add, &where_, &Val::tuple([loc.clone()])).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        locals.give(thing_17).await?;
                    }
                    Val::None
                });
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_credential_values:refuse_redacted_config_credentials`
fn refuse_redacted_config_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let new = locals.take("new");
        let read_old = locals.take("read_old");
        let masked = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.config_credential_values:_credential_leaves",
                    Args::new([new.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let leaf = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_credential_values:_may_be_mask",
                            Args::new([
                                item(world, &leaf, &Val::Int(0)).await?,
                                item(world, &leaf, &Val::Int(2)).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(leaf.clone());
            }
            all_1
        });
        if !world.is_true(&masked).await? {
            return Ok(Val::None);
        }
        let on_disk = NewDict::default().done();
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_credential_values:_credential_leaves",
                Args::new([world.call(&read_old, "__call__", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
            let _unused = part_6;
            let where_ = part_7;
            let value = part_8;
            world
                .call(
                    &world
                        .call(
                            &on_disk,
                            "setdefault",
                            Args::new([where_.clone(), list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([value.clone()]),
                )
                .await?;
        }
        let bad = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &masked).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13, part_14] = unpack(world, &thing_11).await?;
                let path = part_12;
                let where__2 = part_13;
                let value_2 = part_14;
                if !((!contains(
                    world,
                    &world
                        .call(
                            &on_disk,
                            "get",
                            Args::new([where__2.clone(), Val::tuple([])]),
                        )
                        .await?,
                    &value_2,
                )
                .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.config_credential_values:_is_mask_write_back",
                                Args::new([
                                    path.clone(),
                                    value_2.clone(),
                                    world
                                        .call(
                                            &on_disk,
                                            "get",
                                            Args::new([where__2.clone(), Val::tuple([])]),
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_9.push(path.clone());
            }
            all_9
        });
        if world.is_true(&bad).await? {
            let configvalueerror = world
                .look_up("hermes_cli.config_backend:ConfigValueError")
                .await?;
            let shown_ = op(
                world,
                Op::Add,
                &world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([item(
                            world,
                            &bad,
                            &slice(world, Val::None, Val::Int(5), Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?,
                &if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([bad.clone()])).await?,
                    &Val::Int(5),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    {
                        let mut shown_15 = String::new();
                        shown_15.push_str(", +");
                        shown_15 += &shown(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:len", Args::new([bad.clone()])).await?,
                                &Val::Int(5),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_15.push_str(" more");
                        Val::from(shown_15)
                    }
                } else {
                    text("")
                },
            )
            .await?;
            return Err(raised(world, &world.call(&configvalueerror, "__call__", Args::new([{ let mut shown_16 = String::new();
shown_16.push_str("Refusing to save redacted credential mask(s) at ");
shown_16 += &shown(world, &shown_, ' ', "").await?;
shown_16.push_str(": a masked display value is not the credential. Enter the real secret or a ${ENV_VAR} reference.");
Val::from(shown_16) }])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_credential_values:_holds_mask`
fn holds_mask(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let key = locals.take("key");
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            return Ok(Val::Bool({
                let mut found_1 = false;
                let mut each_3 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let k = part_5;
                    let v = part_6;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.config_credential_values:_holds_mask",
                                Args::new([
                                    v.clone(),
                                    call(world, "builtins:str", Args::new([k.clone()])).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }));
        }
        if world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?
        {
            return Ok(Val::Bool({
                let mut found_7 = false;
                let mut each_9 = Each::of(world, &value).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let v = thing_10;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.config_credential_values:_holds_mask",
                                Args::new([v.clone(), key.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_7 = true;
                        break 'search_8;
                    }
                }
                found_7
            }));
        }
        call(
            world,
            "hermes_cli.config_credential_values:_may_be_mask",
            Args::new([key.clone(), value.clone()]),
        )
        .await
    })
}

/// `hermes_cli.config_credential_values:refuse_redacted_config_sets`
fn refuse_redacted_config_sets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sets = locals.take("sets");
        let read_old = locals.take("read_old");
        if !({
            let mut found_1 = false;
            let mut each_3 =
                Each::of(world, &world.call(&sets, "items", Args::default()).await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let key = part_5;
                let value_2 = part_6;
                if (world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_credential_values:_holds_mask",
                            Args::new([value_2.clone(), key.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(Val::None);
        }
        let split_key_path = world.look_up("hermes_cli.config:_split_key_path").await?;
        let doc = NewDict::default().done();
        let mut part = Val::None;
        let mut child = Val::None;
        let mut each_7 =
            Each::of(world, &world.call(&sets, "items", Args::default()).await?).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let dotted = part_9;
            let value = part_10;
            let [part_12, part_13] = unpack_rest(
                world,
                &{
                    let first_11 = world
                        .call(&split_key_path, "__call__", Args::new([dotted.clone()]))
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        list(vec![dotted.clone()])
                    }
                },
                0,
            )
            .await?;
            let parents = part_12;
            let leaf = part_13;
            let mut node = doc.clone();
            let mut each_14 = Each::of(world, &parents).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                part = thing_15;
                child = world
                    .call(
                        &node,
                        "setdefault",
                        Args::new([part.clone(), NewDict::default().done()]),
                    )
                    .await?;
                node = if world
                    .is_instance(&child, &world.name("builtins:dict")?)
                    .await?
                {
                    child.clone()
                } else {
                    NewDict::default().done()
                };
            }
            put_item(world, &node, &leaf, value.clone()).await?;
        }
        call(
            world,
            "hermes_cli.config_credential_values:refuse_redacted_config_credentials",
            Args::new([doc.clone(), read_old.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_credential_values:_is_ascii_credential_env_name`
fn is_ascii_credential_env_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let meta = world
            .call(
                &world
                    .look_up("hermes_cli.config_credential_values:OPTIONAL_ENV_VARS")
                    .await?,
                "get",
                Args::new([world.call(&key, "upper", Args::default()).await?]),
            )
            .await?;
        if world
            .is_instance(&meta, &world.name("builtins:dict")?)
            .await?
            && matches!(
                world
                    .call(&meta, "get", Args::new([text("password")]))
                    .await?,
                Val::Bool(true)
            )
        {
            return Ok(Val::Bool(true));
        }
        world
            .call(
                &world.call(&key, "upper", Args::default()).await?,
                "endswith",
                Args::new([world
                    .look_up("hermes_cli.config_credential_values:_HEADER_CREDENTIAL_SUFFIXES")
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.config_credential_values:normalize_env_value_for_write`
fn normalize_env_value_for_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let mut value = locals.take("value");
        let credential = call(
            world,
            "hermes_cli.config_credential_values:_is_ascii_credential_env_name",
            Args::new([key.clone()]),
        )
        .await?;
        value = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &value).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let ch = thing_3;
                        if !(((ordered(world, &ch, &text(" "), std::cmp::Ordering::is_ge).await?)
                            || ((equal(world, &ch, &text("\t")).await?)
                                && !world.is_true(&credential).await?))
                            && (!contains(
                                world,
                                &world
                                    .look_up(
                                        "hermes_cli.config_credential_values:_UNWRITABLE_CHARS",
                                    )
                                    .await?,
                                &ch,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_1.push(ch.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        call(
            world,
            "hermes_cli.config_credential_values:refuse_redacted_env_value",
            Args::new([key.clone(), value.clone()]),
        )
        .await?;
        Ok(if world.is_true(&credential).await? {
            call(
                world,
                "hermes_cli.config_credential_values:_check_non_ascii_credential",
                Args::new([key.clone(), value.clone()]),
            )
            .await?
        } else {
            value.clone()
        })
    })
}

/// `hermes_cli.config_credential_values:_check_non_ascii_credential`
fn check_non_ascii_credential(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        if world
            .is_true(&world.call(&value, "isascii", Args::default()).await?)
            .await?
        {
            return Ok(value.clone());
        }
        let bad_chars = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([value.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let i = part_4;
                let ch = part_5;
                if !(ordered(
                    world,
                    &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                    &Val::Int(127),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                {
                    continue;
                }
                all_1.push({
                    let mut shown_6 = String::new();
                    shown_6.push_str("  position ");
                    shown_6 += &shown(world, &i, ' ', "").await?;
                    shown_6.push_str(": ");
                    shown_6 += &shown(world, &ch, 'r', "").await?;
                    shown_6.push_str(" (U+");
                    shown_6 += &shown(
                        world,
                        &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                        ' ',
                        "04X",
                    )
                    .await?;
                    shown_6.push_str(")");
                    Val::from(shown_6)
                });
            }
            all_1
        });
        let sanitized = world
            .call(
                &world
                    .call(
                        &value,
                        "encode",
                        Args::new([text("ascii")]).with("errors", text("ignore")),
                    )
                    .await?,
                "decode",
                Args::new([text("ascii")]),
            )
            .await?;
        call(world, "builtins:print", Args::new([op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_7 = String::new();
shown_7.push_str("\n  Warning: ");
shown_7 += &shown(world, &key, ' ', "").await?;
shown_7.push_str(" contains non-ASCII characters that will break API requests.\n  This usually happens when copy-pasting from a PDF, rich-text editor,\n  or web page that substitutes lookalike Unicode glyphs for ASCII letters.\n\n");
Val::from(shown_7) }, &world.call(&text("\n"), "join", Args::new([list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &item(world, &bad_chars, &slice(world, Val::None, Val::Int(5), Val::None).await?).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let line = thing_10;
all_8.push({ let mut shown_11 = String::new();
shown_11.push_str("  ");
shown_11 += &shown(world, &line, ' ', "").await?;
Val::from(shown_11) });
}
all_8 })])).await?).await?, &if ordered(world, &call(world, "builtins:len", Args::new([bad_chars.clone()])).await?, &Val::Int(5), std::cmp::Ordering::is_gt).await? { text("\n  ... and more") } else { text("") }).await?, &text("\n\n  The non-ASCII characters have been stripped automatically.\n  If authentication fails, re-copy the key from the provider's dashboard.\n")).await?]).with("file", world.look_up("sys:stderr").await?)).await?;
        Ok(sanitized.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_credential_values:_is_marker_word",
        is_marker_word
    ),
    code!(
        "hermes_cli.config_credential_values:_is_bare_mask",
        is_bare_mask
    ),
    code!(
        "hermes_cli.config_credential_values:_mask_candidate",
        mask_candidate
    ),
    code!(
        "hermes_cli.config_credential_values:is_redacted_credential_value",
        is_redacted_credential_value
    ),
    code!(
        "hermes_cli.config_credential_values:_is_masked_token",
        is_masked_token
    ),
    code!(
        "hermes_cli.config_credential_values:_is_password_name",
        is_password_name
    ),
    code!("hermes_cli.config_credential_values:_masks_of", masks_of),
    code!(
        "hermes_cli.config_credential_values:_may_be_mask",
        may_be_mask
    ),
    code!(
        "hermes_cli.config_credential_values:_is_mask_write_back",
        is_mask_write_back
    ),
    code!(
        "hermes_cli.config_credential_values:_is_credential_env_name",
        is_credential_env_name
    ),
    code!(
        "hermes_cli.config_credential_values:_stored_env_values",
        stored_env_values
    ),
    code!(
        "hermes_cli.config_credential_values:refuse_redacted_env_value",
        refuse_redacted_env_value
    ),
    code!(
        "hermes_cli.config_credential_values:_list_item_identity",
        list_item_identity
    ),
    code!(
        "hermes_cli.config_credential_values:_credential_leaves",
        credential_leaves
    ),
    code!(
        "hermes_cli.config_credential_values:refuse_redacted_config_credentials",
        refuse_redacted_config_credentials
    ),
    code!(
        "hermes_cli.config_credential_values:_holds_mask",
        holds_mask
    ),
    code!(
        "hermes_cli.config_credential_values:refuse_redacted_config_sets",
        refuse_redacted_config_sets
    ),
    code!(
        "hermes_cli.config_credential_values:_is_ascii_credential_env_name",
        is_ascii_credential_env_name
    ),
    code!(
        "hermes_cli.config_credential_values:normalize_env_value_for_write",
        normalize_env_value_for_write
    ),
    code!(
        "hermes_cli.config_credential_values:_check_non_ascii_credential",
        check_non_ascii_credential
    ),
];
