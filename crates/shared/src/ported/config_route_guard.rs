//! `hermes_cli.config_route_guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_route_guard:_route_of`
fn route_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let p = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = provider.clone();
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
            .await?;
        Ok(Val::tuple([
            if equal(world, &p, &text("auto")).await? {
                text("")
            } else {
                p.clone()
            },
            call(
                world,
                "hermes_cli.config_route_guard:normalize_route_base_url",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = base_url.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.config_route_guard:clear_aux_credentials_on_route_change`
fn clear_aux_credentials_on_route_change(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.config_route_guard:_route_of",
                    Args::new([
                        world
                            .call(&entry, "get", Args::new([text("provider")]))
                            .await?,
                        world
                            .call(&entry, "get", Args::new([text("base_url")]))
                            .await?,
                    ]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.config_route_guard:_route_of",
                    Args::new([provider.clone(), base_url.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let old = part_1;
        let new = part_2;
        if (equal(world, &old, &new).await?)
            || ((equal(
                world,
                &item(world, &new, &Val::Int(0)).await?,
                &text("custom"),
            )
            .await?)
                && world
                    .is_true(&item(world, &new, &Val::Int(1)).await?)
                    .await?
                && world
                    .is_true(&item(world, &old, &Val::Int(1)).await?)
                    .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_route_guard:same_base_url_origin",
                            Args::new([
                                item(world, &old, &Val::Int(1)).await?,
                                item(world, &new, &Val::Int(1)).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?)
        {
            return Ok(Val::Bool(false));
        }
        let clear_model_endpoint_credentials = world
            .look_up("hermes_cli.config:clear_model_endpoint_credentials")
            .await?;
        world
            .call(
                &clear_model_endpoint_credentials,
                "__call__",
                Args::new([entry.clone()]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.config_route_guard:_url`
fn url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = value.clone();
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
                "rstrip",
                Args::new([text("/")]),
            )
            .await
    })
}

/// `hermes_cli.config_route_guard:drop_carried_route_state`
fn drop_carried_route_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let new = locals.take("new");
        let config = locals.take("config");
        if !(world
            .is_instance(&old, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(&new, &world.name("builtins:dict")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let old_route = call(
            world,
            "hermes_cli.config_route_guard:_route_of",
            Args::new([
                world
                    .call(&old, "get", Args::new([text("provider")]))
                    .await?,
                world
                    .call(&old, "get", Args::new([text("base_url")]))
                    .await?,
            ]),
        )
        .await?;
        if equal(
            world,
            &old_route,
            &call(
                world,
                "hermes_cli.config_route_guard:_route_of",
                Args::new([
                    world
                        .call(&new, "get", Args::new([text("provider")]))
                        .await?,
                    world
                        .call(&new, "get", Args::new([text("base_url")]))
                        .await?,
                ]),
            )
            .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let base_url = call(
            world,
            "hermes_cli.config_route_guard:_url",
            Args::new([world
                .call(&new, "get", Args::new([text("base_url")]))
                .await?]),
        )
        .await?;
        let mut carried_url = {
            let first_1 = call(world, "builtins:bool", Args::new([base_url.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.config_route_guard:normalize_route_base_url",
                            Args::new([base_url.clone()]),
                        )
                        .await?,
                        &item(world, &old_route, &Val::Int(1)).await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        };
        if world.is_true(&carried_url).await?
            && (!equal(
                world,
                &item(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_route_guard:_route_of",
                        Args::new([
                            world
                                .call(&new, "get", Args::new([text("provider")]))
                                .await?,
                            text(""),
                        ]),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?,
                &item(world, &old_route, &Val::Int(0)).await?,
            )
            .await?)
        {
            let provider_owns_route = world
                .look_up("hermes_cli.route_identity:provider_owns_route")
                .await?;
            if !matches!(
                world
                    .call(
                        &provider_owns_route,
                        "__call__",
                        Args::new([
                            world
                                .call(&new, "get", Args::new([text("provider")]))
                                .await?,
                            base_url.clone(),
                            config.clone()
                        ])
                    )
                    .await?,
                Val::Bool(true)
            ) {
                world
                    .call(&new, "pop", Args::new([text("base_url")]))
                    .await?;
                carried_url = Val::Bool(false);
            }
        }
        if world.is_true(&carried_url).await? {
            return Ok(Val::None);
        }
        if (equal(
            world,
            &item(
                world,
                &call(
                    world,
                    "hermes_cli.config_route_guard:_route_of",
                    Args::new([
                        world
                            .call(&new, "get", Args::new([text("provider")]))
                            .await?,
                        text(""),
                    ]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?,
            &text("custom"),
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_route_guard:same_base_url_origin",
                        Args::new([
                            item(world, &old_route, &Val::Int(1)).await?,
                            base_url.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let fields = if equal(world, &old_route, &Val::tuple([text(""), text("")])).await? {
            item(
                world,
                &world
                    .look_up("hermes_cli.config_route_guard:_CARRIED_CREDENTIAL_FIELDS")
                    .await?,
                &slice(world, Val::Int(2), Val::None, Val::None).await?,
            )
            .await?
        } else {
            world
                .look_up("hermes_cli.config_route_guard:_CARRIED_CREDENTIAL_FIELDS")
                .await?
        };
        let expand_env_vars = world.look_up("hermes_cli.config:_expand_env_vars").await?;
        let mut each_2 = Each::of(world, &fields).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let key = thing_3;
            if (contains(world, &new, &key).await?)
                && (contains(
                    world,
                    &Val::tuple([
                        world.call(&old, "get", Args::new([key.clone()])).await?,
                        world
                            .call(
                                &expand_env_vars,
                                "__call__",
                                Args::new([world
                                    .call(&old, "get", Args::new([key.clone()]))
                                    .await?]),
                            )
                            .await?,
                    ]),
                    &item(world, &new, &key).await?,
                )
                .await?)
            {
                world.call(&new, "pop", Args::new([key.clone()])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_route_guard:_safe`
fn safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
        world
            .call(
                &redact_sensitive_text,
                "__call__",
                Args::new([call(world, "builtins:str", Args::new([value.clone()])).await?])
                    .with("force", Val::Bool(true))
                    .with("redact_url_credentials", Val::Bool(true)),
            )
            .await
    })
}

/// `hermes_cli.config_route_guard:stale_route_notice`
fn stale_route_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user_config = locals.take("user_config");
        let dotted_key = locals.take("dotted_key");
        let value = locals.take("value");
        let locate_nested = world.look_up("hermes_cli.config:_locate_nested").await?;
        let split_key_path = world.look_up("hermes_cli.config:_split_key_path").await?;
        let parts = world
            .call(
                &split_key_path,
                "__call__",
                Args::new([world.call(&dotted_key, "strip", Args::default()).await?]),
            )
            .await?;
        let mut block_ = Val::None;
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
        )
        .await?)
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &parts, &Val::Int(0)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("model"),
            )
            .await?)
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &parts, &Val::Int(1)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("provider"),
            )
            .await?)
        {
            let candidate = world
                .call(&user_config, "get", Args::new([text("model")]))
                .await?;
            block_ = if world
                .is_instance(&candidate, &world.name("builtins:dict")?)
                .await?
            {
                candidate.clone()
            } else {
                Val::None
            };
        } else if (equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(3),
        )
        .await?)
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &parts, &Val::Int(0)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("auxiliary"),
            )
            .await?)
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &parts, &Val::Int(2)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("provider"),
            )
            .await?)
        {
            let loc = world
                .call(
                    &locate_nested,
                    "__call__",
                    Args::new([
                        user_config.clone(),
                        item(
                            world,
                            &parts,
                            &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
            if !loc.is_none() {
                let candidate = item(
                    world,
                    &item(world, &loc, &Val::Int(1)).await?,
                    &item(world, &loc, &Val::Int(2)).await?,
                )
                .await?;
                block_ = if world
                    .is_instance(&candidate, &world.name("builtins:dict")?)
                    .await?
                {
                    candidate.clone()
                } else {
                    Val::None
                };
            }
        }
        if !(world
            .is_instance(&block_, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(text(""));
        }
        let raw_old = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&block_, "get", Args::new([text("provider")]))
                            .await?;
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
        let old_provider = {
            let first_2 = raw_old.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("the previous provider")
            }
        };
        if equal(
            world,
            &world.call(&raw_old, "lower", Args::default()).await?,
            &world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([value.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(text(""));
        }
        let drop_stale_model_route = world
            .look_up("hermes_cli.route_identity:drop_stale_model_route")
            .await?;
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &drop_stale_model_route,
                    "__call__",
                    Args::new([block_.clone(), value.clone(), user_config.clone()]),
                )
                .await?,
        )
        .await?;
        let popped = part_3;
        let unverified = part_4;
        let prefix = world
            .call(
                &text("."),
                "join",
                Args::new([item(
                    world,
                    &parts,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?]),
            )
            .await?;
        let mut dropped_keys = list(vec![]);
        let no_old_endpoint = Val::Bool(
            !world.is_true(&popped).await?
                && (contains(
                    world,
                    &Val::tuple([text(""), text("auto")]),
                    &world.call(&raw_old, "lower", Args::default()).await?,
                )
                .await?),
        );
        if (equal(
            world,
            &world
                .call(
                    &item(world, &parts, &Val::Int(0)).await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("auxiliary"),
        )
        .await?)
            && !world.is_true(&unverified).await?
            && !(world
                .is_true(
                    &world
                        .call(&block_, "get", Args::new([text("base_url")]))
                        .await?,
                )
                .await?)
        {
            let fields = if world.is_true(&no_old_endpoint).await? {
                item(
                    world,
                    &world
                        .look_up("hermes_cli.config_route_guard:_AUX_KEY_FIELDS")
                        .await?,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?
            } else {
                world
                    .look_up("hermes_cli.config_route_guard:_AUX_KEY_FIELDS")
                    .await?
            };
            dropped_keys = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &fields).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let k_2 = thing_7;
                    if !(!contains(
                        world,
                        &Val::tuple([Val::None, text("")]),
                        &world.call(&block_, "get", Args::new([k_2.clone()])).await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_5.push(k_2.clone());
                }
                all_5
            });
            let mut each_8 = Each::of(world, &dropped_keys).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let k = thing_9;
                world.call(&block_, "pop", Args::new([k.clone()])).await?;
            }
        }
        if world.is_true(&popped).await? || world.is_true(&dropped_keys).await? {
            let cleared = op(
                world,
                Op::Add,
                &list({
                    let mut all_10 = Vec::new();
                    let mut each_11 =
                        Each::of(world, &world.call(&popped, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let [part_13, part_14] = unpack(world, &thing_12).await?;
                        let k_2 = part_13;
                        let v = part_14;
                        all_10.push({
                            let mut shown_15 = String::new();
                            shown_15 += &shown(world, &prefix, ' ', "").await?;
                            shown_15.push_str(".");
                            shown_15 += &shown(world, &k_2, ' ', "").await?;
                            shown_15.push_str(" (");
                            shown_15 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.config_route_guard:_safe",
                                    Args::new([v.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_15.push_str(")");
                            Val::from(shown_15)
                        });
                    }
                    all_10
                }),
                &list({
                    let mut all_16 = Vec::new();
                    let mut each_17 = Each::of(world, &dropped_keys).await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let k_2 = thing_18;
                        all_16.push({
                            let mut shown_19 = String::new();
                            shown_19 += &shown(world, &prefix, ' ', "").await?;
                            shown_19.push_str(".");
                            shown_19 += &shown(world, &k_2, ' ', "").await?;
                            Val::from(shown_19)
                        });
                    }
                    all_16
                }),
            )
            .await?;
            return op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &text("  Cleared "),
                    &world
                        .call(&text(", "), "join", Args::new([cleared.clone()]))
                        .await?,
                )
                .await?,
                &{
                    let mut shown_20 = String::new();
                    shown_20.push_str(" — that route belonged to ");
                    shown_20 += &shown(world, &old_provider, ' ', "").await?;
                    shown_20.push_str(", not ");
                    shown_20 += &shown(world, &value, ' ', "").await?;
                    shown_20.push_str(". ");
                    shown_20 += &shown(world, &value, ' ', "").await?;
                    shown_20.push_str("'s endpoint resolves automatically; set ");
                    shown_20 += &shown(world, &prefix, ' ', "").await?;
                    shown_20.push_str(".base_url again if you meant a custom endpoint.");
                    Val::from(shown_20)
                },
            )
            .await;
        }
        if world.is_true(&unverified).await? {
            return call(
                world,
                "hermes_cli.config_route_guard:color",
                Args::new([
                    {
                        let mut shown_21 = String::new();
                        shown_21.push_str("⚠ ");
                        shown_21 += &shown(world, &prefix, ' ', "").await?;
                        shown_21.push_str(".base_url (");
                        shown_21 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.config_route_guard:_safe",
                                Args::new([world
                                    .call(&block_, "get", Args::new([text("base_url")]))
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_21.push_str(") was set under ");
                        shown_21 += &shown(world, &old_provider, ' ', "").await?;
                        shown_21.push_str(" and still applies to ");
                        shown_21 += &shown(world, &value, ' ', "").await?;
                        shown_21.push_str(" — requests go there. If it is not ");
                        shown_21 += &shown(world, &value, ' ', "").await?;
                        shown_21.push_str("'s endpoint: `hermes config unset ");
                        shown_21 += &shown(world, &prefix, ' ', "").await?;
                        shown_21.push_str(".base_url` (and ");
                        shown_21 += &shown(world, &prefix, ' ', "").await?;
                        shown_21.push_str(".api_mode).");
                        Val::from(shown_21)
                    },
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.config_route_guard:Colors")
                                .await?,
                            "YELLOW",
                        )
                        .await?,
                ]),
            )
            .await;
        }
        Ok(text(""))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config_route_guard:_route_of", route_of),
    code!(
        "hermes_cli.config_route_guard:clear_aux_credentials_on_route_change",
        clear_aux_credentials_on_route_change
    ),
    code!("hermes_cli.config_route_guard:_url", url),
    code!(
        "hermes_cli.config_route_guard:drop_carried_route_state",
        drop_carried_route_state
    ),
    code!("hermes_cli.config_route_guard:_safe", safe),
    code!(
        "hermes_cli.config_route_guard:stale_route_notice",
        stale_route_notice
    ),
];
