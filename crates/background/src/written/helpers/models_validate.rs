//! `hermes_cli.models_validate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.models_validate:_verdict`
fn verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let accepted = locals.take("accepted");
        let persist = locals.take("persist");
        let recognized = locals.take("recognized");
        let message = locals.take("message");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("accepted"), accepted.clone());
            new_1.put(text("persist"), persist.clone());
            new_1.put(text("recognized"), recognized.clone());
            new_1.put(text("message"), message.clone());
            new_1.done()
        })
    })
}

/// `hermes_cli.models_validate:_accept`
fn accept(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.models_validate:_verdict",
            Args::new([Val::Bool(true), Val::Bool(true), Val::Bool(true), Val::None]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_accept_with_note`
fn accept_with_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "hermes_cli.models_validate:_verdict",
            Args::new([
                Val::Bool(true),
                Val::Bool(true),
                Val::Bool(true),
                message.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_reject`
fn reject(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "hermes_cli.models_validate:_verdict",
            Args::new([
                Val::Bool(false),
                Val::Bool(false),
                Val::Bool(false),
                message.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_soft_accept`
fn soft_accept(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "hermes_cli.models_validate:_verdict",
            Args::new([
                Val::Bool(true),
                Val::Bool(true),
                Val::Bool(false),
                message.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_Match.verdict`
fn match_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if world.is_true(&world.get(&this, "exact").await?).await? {
            call(world, "hermes_cli.models_validate:_accept", Args::default()).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.models_validate:_match_in_catalog`
fn match_in_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut query = locals.take("query");
        let candidates = locals.take("candidates");
        let case_insensitive = locals.take("case_insensitive");
        let mut suggest_query = locals.take("suggest_query");
        let suggest_cutoff = locals.take("suggest_cutoff");
        let suggest_label = locals.take("suggest_label");
        let mut pool = call(world, "builtins:list", Args::new([candidates.clone()])).await?;
        let display = Shared::of(Val::None);
        if suggest_query.is_none() {
            suggest_query = query.clone();
        }
        if world.is_true(&case_insensitive).await? {
            display.set({
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(world, &pool).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let c = thing_3;
                    new_1.put(world.call(&c, "lower", Args::default()).await?, c.clone());
                }
                new_1.done()
            });
            pool = call(world, "builtins:list", Args::new([display.get()])).await?;
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    world.call(&query, "lower", Args::default()).await?,
                    world.call(&suggest_query, "lower", Args::default()).await?,
                ]),
            )
            .await?;
            query = part_4;
            suggest_query = part_5;
        }
        let show = world.closure(
            "hermes_cli.models_validate:_match_in_catalog.<locals>._show",
            &[],
            match_in_catalog_show,
            vec![Param {
                name: "cid",
                kind: "",
                default: None,
            }],
            &[("display", &display)],
        );
        if contains(
            world,
            &call(world, "builtins:set", Args::new([pool.clone()])).await?,
            &query,
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.models_validate:_Match",
                Args::default().with("exact", Val::Bool(true)),
            )
            .await;
        }
        let suggestions = call(
            world,
            "hermes_cli.models_validate:get_close_matches",
            Args::new([suggest_query.clone(), pool.clone()])
                .with("n", Val::Int(3))
                .with("cutoff", suggest_cutoff.clone()),
        )
        .await?;
        if !world.is_true(&suggestions).await? {
            return call(world, "hermes_cli.models_validate:_Match", Args::default()).await;
        }
        call(
            world,
            "hermes_cli.models_validate:_Match",
            Args::default().with(
                "suggestion_text",
                op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_6 = String::new();
                        shown_6.push_str("\n  ");
                        shown_6 += &shown(world, &suggest_label, ' ', "").await?;
                        shown_6.push_str(": ");
                        Val::from(shown_6)
                    },
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(world, &suggestions).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let s = thing_9;
                                    all_7.push({
                                        let mut shown_10 = String::new();
                                        shown_10.push_str("`");
                                        shown_10 += &shown(
                                            world,
                                            &world
                                                .call(&show, "__call__", Args::new([s.clone()]))
                                                .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_10.push_str("`");
                                        Val::from(shown_10)
                                    });
                                }
                                all_7
                            })]),
                        )
                        .await?,
                )
                .await?,
            ),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_match_in_catalog.<locals>._show`
fn match_in_catalog_show(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cid = locals.take("cid");
        let display = locals.shared("display");
        Ok(if !display.get().is_none() {
            item(world, &display.get(), &cid).await?
        } else {
            cid.clone()
        })
    })
}

/// `hermes_cli.models_validate:_validate_moa`
fn validate_moa(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let normalize_moa_config = world
                .look_up("hermes_cli.moa_config:normalize_moa_config")
                .await?;
            let cfg = world
                .call(
                    &normalize_moa_config,
                    "__call__",
                    Args::new([{
                        let first_2 = world
                            .call(
                                &world
                                    .call(&load_config, "__call__", Args::default())
                                    .await?,
                                "get",
                                Args::new([text("moa")]),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    }]),
                )
                .await?;
            if contains(
                world,
                &item(world, &cfg, &text("presets")).await?,
                &world.get(&req, "requested").await?,
            )
            .await?
            {
                return Ok(Flow::Return(
                    call(world, "hermes_cli.models_validate:_accept", Args::default()).await?,
                ));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.models_validate:_reject",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("MoA preset `");
                        shown_3 +=
                            &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                        shown_3.push_str("` was not found. Run `hermes moa list`.");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.models_validate:_reject",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("Could not read MoA presets: ");
                                shown_5 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                    ));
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

/// `hermes_cli.models_validate:_reject_whitespace`
fn reject_whitespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &world.get(&req, "requested").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ch = thing_4;
                if world
                    .is_true(&world.call(&ch, "isspace", Args::default()).await?)
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } && !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.models_validate:_whitespace_allowed",
                    Args::new([req.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.models_validate:_reject",
                Args::new([text("Model names cannot contain spaces.")]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.models_validate:_provider_token`
fn provider_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        world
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
            .await
    })
}

/// `hermes_cli.models_validate:_is_self_hosted_provider`
fn is_self_hosted_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let raw = call(
            world,
            "hermes_cli.models_validate:_provider_token",
            Args::new([provider.clone()]),
        )
        .await?;
        if !world.is_true(&raw).await? {
            return Ok(Val::Bool(false));
        }
        if (equal(world, &raw, &text("custom")).await?)
            || world
                .is_true(
                    &world
                        .call(&raw, "startswith", Args::new([text("custom:")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let m = world.look_up("hermes_cli.models").await?;
        let normalized = world
            .call(&m, "normalize_provider", Args::new([raw.clone()]))
            .await?;
        if (equal(world, &normalized, &text("custom")).await?)
            || world
                .is_true(
                    &world
                        .call(&normalized, "startswith", Args::new([text("custom:")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            (contains(
                world,
                &world
                    .look_up("hermes_cli.models_validate:_SELF_HOSTED_PROVIDERS")
                    .await?,
                &raw,
            )
            .await?)
                || (contains(
                    world,
                    &world
                        .look_up("hermes_cli.models_validate:_SELF_HOSTED_PROVIDERS")
                        .await?,
                    &normalized,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.models_validate:_non_public_host`
fn non_public_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut host = locals.take("host");
        host = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = host.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "rstrip",
                Args::new([text(".")]),
            )
            .await?;
        if !world.is_true(&host).await?
            || (contains(
                world,
                &set(
                    world,
                    vec![
                        text("localhost"),
                        text("127.0.0.1"),
                        text("::1"),
                        text("0.0.0.0"),
                    ],
                )
                .await?,
                &host,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(&host, "endswith", Args::new([text(".localhost")]))
                        .await?,
                )
                .await?
        {
            return call(world, "builtins:bool", Args::new([host.clone()])).await;
        }
        if world
            .is_true(
                &world
                    .call(
                        &host,
                        "endswith",
                        Args::new([Val::tuple([
                            text(".local"),
                            text(".lan"),
                            text(".internal"),
                            text(".home"),
                            text(".localdomain"),
                        ])]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if !contains(world, &host, &text(".")).await? {
            return Ok(Val::Bool(true));
        }
        let parts = world.call(&host, "split", Args::new([text(".")])).await?;
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(4),
        )
        .await?)
            && {
                let mut found_8 = true;
                let mut each_10 = Each::of(world, &parts).await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let part = thing_11;
                    if !(world
                        .is_true(&world.call(&part, "isdigit", Args::default()).await?)
                        .await?)
                    {
                        found_8 = false;
                        break 'search_9;
                    }
                }
                found_8
            }
        {
            let octets = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &parts).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let part = thing_4;
                    all_2.push(call(world, "builtins:int", Args::new([part.clone()])).await?);
                }
                all_2
            });
            if (contains(
                world,
                &set(world, vec![Val::Int(10), Val::Int(127)]).await?,
                &item(world, &octets, &Val::Int(0)).await?,
            )
            .await?)
                || ((equal(
                    world,
                    &item(world, &octets, &Val::Int(0)).await?,
                    &Val::Int(192),
                )
                .await?)
                    && (equal(
                        world,
                        &item(world, &octets, &Val::Int(1)).await?,
                        &Val::Int(168),
                    )
                    .await?))
            {
                return Ok(Val::Bool(true));
            }
            if (equal(
                world,
                &item(world, &octets, &Val::Int(0)).await?,
                &Val::Int(172),
            )
            .await?)
                && ('compare: {
                    let side_7 = Val::Int(16);
                    let side_5 = item(world, &octets, &Val::Int(1)).await?;
                    if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_6 = Val::Int(31);
                    if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.models_validate:_stock_host`
fn stock_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let get_provider = world.look_up("hermes_cli.providers:get_provider").await?;
        let base_url_hostname = world.look_up("utils:base_url_hostname").await?;
        let token = call(
            world,
            "hermes_cli.models_validate:_provider_token",
            Args::new([provider.clone()]),
        )
        .await?;
        if !world.is_true(&token).await? {
            return Ok(text(""));
        }
        let mut pdef = Val::None;
        let mut done_1 = block(async {
            pdef = world
                .call(
                    &get_provider,
                    "__call__",
                    Args::new([token.clone()]).with("allow_network", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        if pdef.is_none()
            || (!equal(
                world,
                &call(
                    world,
                    "hermes_cli.models_validate:_provider_token",
                    Args::new([world.get(&pdef, "id").await?]),
                )
                .await?,
                &token,
            )
            .await?)
        {
            return Ok(text(""));
        }
        world
            .call(
                &base_url_hostname,
                "__call__",
                Args::new([{
                    let first_3 = world.get(&pdef, "base_url").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                }]),
            )
            .await
    })
}

/// `hermes_cli.models_validate:provider_allows_model_whitespace`
fn provider_allows_model_whitespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.models_validate:_is_self_hosted_provider",
                    Args::new([provider.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let url = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = base_url.clone();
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
        if !world.is_true(&url).await? {
            return Ok(Val::Bool(false));
        }
        let base_url_hostname = world.look_up("utils:base_url_hostname").await?;
        let host = world
            .call(&base_url_hostname, "__call__", Args::new([url.clone()]))
            .await?;
        if !world.is_true(&host).await? {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.models_validate:_non_public_host",
                    Args::new([host.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let raw = call(
            world,
            "hermes_cli.models_validate:_provider_token",
            Args::new([provider.clone()]),
        )
        .await?;
        let m = world.look_up("hermes_cli.models").await?;
        let normalized = if world.is_true(&raw).await? {
            world
                .call(&m, "normalize_provider", Args::new([raw.clone()]))
                .await?
        } else {
            text("")
        };
        let stock = call(
            world,
            "hermes_cli.models_validate:_stock_host",
            Args::new([{
                let first_2 = normalized.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    raw.clone()
                }
            }]),
        )
        .await?;
        Ok({
            let first_3 = call(world, "builtins:bool", Args::new([stock.clone()])).await?;
            if world.is_true(&first_3).await? {
                Val::Bool(!equal(world, &host, &stock).await?)
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.models_validate:_whitespace_allowed`
fn whitespace_allowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.models_validate:_is_self_hosted_provider",
                    Args::new([world.get(&req, "normalized").await?]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.models_validate:_is_self_hosted_provider",
                        Args::new([world.get(&req, "provider").await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.models_validate:provider_allows_model_whitespace",
            Args::new([
                {
                    let first_1 = world.get(&req, "provider").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.get(&req, "normalized").await?
                    }
                },
                world.get(&req, "base_url").await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:offered_model_ids`
fn offered_model_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let models = locals.take("models");
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let ids = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = models.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.models_validate:provider_allows_model_whitespace",
                    Args::new([provider.clone(), base_url.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(ids.clone());
        }
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &ids).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let model_id = thing_4;
                if !(!(world
                    .is_instance(&model_id, &world.name("builtins:str")?)
                    .await?
                    && {
                        let mut found_5 = false;
                        let mut each_7 = Each::of(world, &model_id).await?;
                        'search_6: while let Some(thing_8) = each_7.next(world).await? {
                            let ch = thing_8;
                            if world
                                .is_true(&world.call(&ch, "isspace", Args::default()).await?)
                                .await?
                            {
                                found_5 = true;
                                break 'search_6;
                            }
                        }
                        found_5
                    }))
                {
                    continue;
                }
                all_2.push(model_id.clone());
            }
            all_2
        }))
    })
}

/// `hermes_cli.models_validate:drop_unofferable_model_ids`
fn drop_unofferable_model_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let mut filtered = Val::None;
        let mut removed = Val::None;
        let mut total = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            if !(world
                .is_instance(&row, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let provider = world.call(&row, "get", Args::new([text("slug")])).await?;
            let base_url = {
                let first_3 = world
                    .call(&row, "get", Args::new([text("api_url")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    world
                        .call(&row, "get", Args::new([text("base_url")]))
                        .await?
                }
            };
            let models = world.call(&row, "get", Args::new([text("models")])).await?;
            if world
                .is_instance(&models, &world.name("builtins:list")?)
                .await?
            {
                filtered = call(
                    world,
                    "hermes_cli.models_validate:offered_model_ids",
                    Args::new([models.clone(), provider.clone(), base_url.clone()]),
                )
                .await?;
                removed = op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([models.clone()])).await?,
                    &call(world, "builtins:len", Args::new([filtered.clone()])).await?,
                )
                .await?;
                if world.is_true(&removed).await? {
                    put_item(world, &row, &text("models"), filtered.clone()).await?;
                    total = world
                        .call(&row, "get", Args::new([text("total_models")]))
                        .await?;
                    if world
                        .is_instance(&total, &world.name("builtins:int")?)
                        .await?
                    {
                        put_item(
                            world,
                            &row,
                            &text("total_models"),
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Int(0),
                                    op(world, Op::Sub, &total, &removed).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                    }
                }
            }
            let featured = world
                .call(&row, "get", Args::new([text("featured_models")]))
                .await?;
            if world
                .is_instance(&featured, &world.name("builtins:list")?)
                .await?
            {
                put_item(
                    world,
                    &row,
                    &text("featured_models"),
                    call(
                        world,
                        "hermes_cli.models_validate:offered_model_ids",
                        Args::new([featured.clone(), provider.clone(), base_url.clone()]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.models_validate:_parse_openrouter_preset`
fn parse_openrouter_preset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let marker = text("@preset/");
        if !contains(world, &world.get(&req, "requested").await?, &marker).await? {
            return Ok(Val::None);
        }
        let mut preset_slug = Val::None;
        let mut preset_base = Val::None;
        if !equal(
            world,
            &world
                .call(
                    &world.get(&req, "requested").await?,
                    "count",
                    Args::new([marker.clone()]),
                )
                .await?,
            &Val::Int(1),
        )
        .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([text(""), world.get(&req, "requested").await?]),
            )
            .await?;
            preset_slug = part_1;
            preset_base = part_2;
        } else {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &world.get(&req, "requested").await?,
                        "split",
                        Args::new([marker.clone(), Val::Int(1)]),
                    )
                    .await?,
            )
            .await?;
            preset_base = part_3;
            preset_slug = part_4;
        }
        if call(
            world,
            "re:fullmatch",
            Args::new([text("[A-Za-z0-9._~-]+"), preset_slug.clone()]),
        )
        .await?
        .is_none()
        {
            return call(world, "hermes_cli.models_validate:_reject", Args::new([text("OpenRouter preset slugs must be non-empty URL-safe identifiers using only letters, digits, '.', '_', '~', or '-'.")])).await;
        }
        if !world.is_true(&preset_base).await? {
            return call(
                world,
                "hermes_cli.models_validate:_soft_accept",
                Args::new([Val::None]),
            )
            .await;
        }
        world.set(&req, "lookup", preset_base.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.models_validate:_validate_lmstudio`
fn validate_lmstudio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let ml = world.look_up("hermes_cli.models_local").await?;
        let autherror = world.look_up("hermes_cli.auth:AuthError").await?;
        let mut models = Val::None;
        let mut done_1 = block(async {
            models = world
                .call(
                    &ml,
                    "probe_lmstudio_models",
                    Args::default()
                        .with("api_key", world.get(&req, "api_key").await?)
                        .with("base_url", world.get(&req, "base_url").await?),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &autherror).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
return Ok(Flow::Return(call(world, "hermes_cli.models_validate:_reject", Args::new([{ let mut shown_3 = String::new();
shown_3 += &shown(world, &exc, ' ', "").await?;
shown_3.push_str(" Set `LM_API_KEY` (or update it) to match the server's bearer token.");
Val::from(shown_3) }])).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if models.is_none() {
            return call(
                world,
                "hermes_cli.models_validate:_reject",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Could not reach LM Studio's `/api/v1/models` to validate `");
                    shown_4 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                    shown_4.push_str("`.");
                    Val::from(shown_4)
                }]),
            )
            .await;
        }
        if !world.is_true(&models).await? {
            return call(
                world,
                "hermes_cli.models_validate:_reject",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str(
                        "LM Studio is reachable but no chat-capable models are loaded. Load `",
                    );
                    shown_5 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                    shown_5.push_str("` in LM Studio (Developer tab → Load Model) and try again.");
                    Val::from(shown_5)
                }]),
            )
            .await;
        }
        if contains(
            world,
            &call(world, "builtins:set", Args::new([models.clone()])).await?,
            &world.get(&req, "lookup").await?,
        )
        .await?
        {
            return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
        }
        call(
            world,
            "hermes_cli.models_validate:_reject",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("Model `");
                shown_6 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                shown_6.push_str("` was not found in LM Studio's model listing.");
                Val::from(shown_6)
            }]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_ollama_probe_headers`
fn ollama_probe_headers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let m = world.look_up("hermes_cli.models").await?;
        let ml = world.look_up("hermes_cli.models_local").await?;
        let configured_ollama_base_url = world
            .look_up("hermes_cli.models_local:_configured_ollama_base_url")
            .await?;
        let drop_authorization = world
            .look_up("hermes_cli.models_local:_drop_authorization")
            .await?;
        let configured_base = world
            .call(&configured_ollama_base_url, "__call__", Args::default())
            .await?;
        let configured_allowed = {
            let first_2 = Val::Bool(!world.is_true(&configured_base).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(
                        &ml,
                        "_same_ollama_native_root",
                        Args::new([
                            {
                                let first_1 = world.get(&req, "base_url").await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            configured_base.clone(),
                        ]),
                    )
                    .await?
            }
        };
        let configured = if world.is_true(&configured_allowed).await? {
            world
                .call(
                    &m,
                    "_get_ollama_native_headers",
                    Args::new([world.get(&req, "base_url").await?])
                        .with("api_key", world.get(&req, "api_key").await?),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        if world.get(&req, "headers").await?.is_none() {
            return Ok(configured.clone());
        }
        let out = call(world, "builtins:dict", Args::new([configured.clone()])).await?;
        world
            .call(&drop_authorization, "__call__", Args::new([out.clone()]))
            .await?;
        world
            .call(
                &out,
                "update",
                Args::new([world.get(&req, "headers").await?]),
            )
            .await?;
        if world.is_true(&world.get(&req, "api_key").await?).await?
            && !({
                let mut found_4 = false;
                let mut each_6 = Each::of(world, &world.get(&req, "headers").await?).await?;
                'search_5: while let Some(thing_7) = each_6.next(world).await? {
                    let key = thing_7;
                    if equal(
                        world,
                        &world.call(&key, "lower", Args::default()).await?,
                        &text("authorization"),
                    )
                    .await?
                    {
                        found_4 = true;
                        break 'search_5;
                    }
                }
                found_4
            })
        {
            world
                .call(&drop_authorization, "__call__", Args::new([out.clone()]))
                .await?;
            put_item(world, &out, &text("Authorization"), {
                let mut shown_3 = String::new();
                shown_3.push_str("Bearer ");
                shown_3 += &shown(world, &world.get(&req, "api_key").await?, ' ', "").await?;
                Val::from(shown_3)
            })
            .await?;
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.models_validate:_validate_ollama_native`
fn validate_ollama_native(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let m = world.look_up("hermes_cli.models").await?;
        let ml = world.look_up("hermes_cli.models_local").await?;
        if (equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = world.get(&req, "provider").await?;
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
            &text("ollama"),
        )
        .await?)
            && !(world.is_true(&world.get(&req, "base_url").await?).await?)
        {
            world
                .set(
                    &req,
                    "base_url",
                    world
                        .call(&m, "_get_ollama_base_url", Args::default())
                        .await?,
                )
                .await?;
        }
        let headers = call(
            world,
            "hermes_cli.models_validate:_ollama_probe_headers",
            Args::new([req.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &ml,
                        "should_use_ollama_native_catalog",
                        Args::new([
                            world.get(&req, "provider").await?,
                            world.get(&req, "base_url").await?,
                        ])
                        .with("headers", headers.clone()),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut models = world
            .call(
                &ml,
                "probe_ollama_local_models",
                Args::new([world.get(&req, "base_url").await?]).with("headers", headers.clone()),
            )
            .await?;
        if models.is_none() {
            models = world
                .call(
                    &world
                        .call(
                            &m,
                            "probe_api_models",
                            Args::new([
                                world.get(&req, "api_key").await?,
                                world
                                    .call(
                                        &ml,
                                        "_normalize_openai_base_url",
                                        Args::new([world.get(&req, "base_url").await?]),
                                    )
                                    .await?,
                            ])
                            .with("request_headers", headers.clone()),
                        )
                        .await?,
                    "get",
                    Args::new([text("models")]),
                )
                .await?;
        }
        if models.is_none() {
            return call(world, "hermes_cli.models_validate:_soft_accept", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("Note: could not reach this Ollama endpoint's `/api/tags` model listing to validate `");
shown_2 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_2.push_str("`. Hermes will save the model name, but local Ollama model discovery could not verify it.");
Val::from(shown_2) }])).await;
        }
        let match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, models.clone()])
                .with("suggest_label", text("Similar local Ollama models")),
        )
        .await?;
        if world.is_true(&world.get(&match_, "exact").await?).await? {
            return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
        }
        let empty_hint = if !world.is_true(&models).await? {
            text(" No models are currently listed by `/api/tags`.")
        } else {
            text("")
        };
        call(
            world,
            "hermes_cli.models_validate:_soft_accept",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("Note: `");
                shown_3 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                shown_3.push_str(
                    "` was not found in this Ollama endpoint's `/api/tags` model listing.",
                );
                shown_3 += &shown(world, &empty_hint, ' ', "").await?;
                shown_3.push_str(
                    " It may still work if the server supports hidden or aliased models.",
                );
                shown_3 += &shown(
                    world,
                    &world.get(&match_, "suggestion_text").await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            }]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_validate_custom`
fn validate_custom(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let m = world.look_up("hermes_cli.models").await?;
        let anthropic_style = Val::Bool(
            equal(
                world,
                &world.get(&req, "api_mode").await?,
                &text("anthropic_messages"),
            )
            .await?,
        );
        let probe_kwargs = if world.is_true(&anthropic_style).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(text("api_mode"), world.get(&req, "api_mode").await?);
                new_1.done()
            }
        } else {
            NewDict::default().done()
        };
        let probe = world
            .call(
                &m,
                "probe_api_models",
                Args::new([
                    world.get(&req, "api_key").await?,
                    world.get(&req, "base_url").await?,
                ])
                .with("request_headers", world.get(&req, "headers").await?)
                .all_named(&probe_kwargs, world)
                .await?,
            )
            .await?;
        let api_models = world
            .call(&probe, "get", Args::new([text("models")]))
            .await?;
        let mut message = Val::None;
        if !api_models.is_none() {
            let match_ = call(
                world,
                "hermes_cli.models_validate:_match_in_catalog",
                Args::new([world.get(&req, "lookup").await?, api_models.clone()])
                    .with("suggest_query", world.get(&req, "requested").await?),
            )
            .await?;
            let verdict = world
                .call(&match_, "verdict", Args::new([req.clone()]))
                .await?;
            if !verdict.is_none() {
                return Ok(verdict.clone());
            }
            message = {
                let mut shown_2 = String::new();
                shown_2.push_str("Note: `");
                shown_2 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                shown_2.push_str("` was not found in this custom endpoint's model listing (");
                shown_2 += &shown(
                    world,
                    &world
                        .call(&probe, "get", Args::new([text("probed_url")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(
                    "). It may still work if the server supports hidden or aliased models.",
                );
                shown_2 += &shown(
                    world,
                    &world.get(&match_, "suggestion_text").await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            };
            if world
                .is_true(
                    &world
                        .call(&probe, "get", Args::new([text("used_fallback")]))
                        .await?,
                )
                .await?
            {
                message = change(world, Op::Add, &message, &{
                    let mut shown_3 = String::new();
                    shown_3.push_str("\n  Endpoint verification succeeded after trying `");
                    shown_3 += &shown(
                        world,
                        &world
                            .call(&probe, "get", Args::new([text("resolved_base_url")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("`. Consider saving that as your base URL.");
                    Val::from(shown_3)
                })
                .await?;
            }
            return call(
                world,
                "hermes_cli.models_validate:_soft_accept",
                Args::new([message.clone()]),
            )
            .await;
        }
        let accepted = Val::Bool(
            contains(
                world,
                &Val::tuple([text("chat_completions"), text("anthropic_messages")]),
                &world.get(&req, "api_mode").await?,
            )
            .await?,
        );
        message = {
            let mut shown_4 = String::new();
            shown_4.push_str("Note: could not reach this custom endpoint's model listing at `");
            shown_4 += &shown(
                world,
                &world
                    .call(&probe, "get", Args::new([text("probed_url")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push_str("`. ");
            Val::from(shown_4)
        };
        if world.is_true(&accepted).await? {
            message = change(world, Op::Add, &message, &{ let mut shown_5 = String::new();
shown_5.push_str("`");
shown_5 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_5.push_str("` was accepted without verification — if this endpoint does not serve it, inference will fail; check the provider's model catalog or the model name.");
Val::from(shown_5) }).await?;
        } else {
            message = change(world, Op::Add, &message, &{
                let mut shown_6 = String::new();
                shown_6.push_str("`");
                shown_6 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                shown_6.push_str(
                    "` was not saved; the endpoint should expose `/models` for verification.",
                );
                Val::from(shown_6)
            })
            .await?;
        }
        if world
            .is_true(
                &world
                    .call(&probe, "get", Args::new([text("suggested_base_url")]))
                    .await?,
            )
            .await?
        {
            message = change(world, Op::Add, &message, &{
                let mut shown_7 = String::new();
                shown_7.push_str("\n  If this server expects `/v1`, try base URL: `");
                shown_7 += &shown(
                    world,
                    &world
                        .call(&probe, "get", Args::new([text("suggested_base_url")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str("`");
                Val::from(shown_7)
            })
            .await?;
        }
        call(
            world,
            "hermes_cli.models_validate:_verdict",
            Args::new([
                accepted.clone(),
                Val::Bool(true),
                Val::Bool(false),
                message.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_static_catalog`
fn static_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        let m = world.look_up("hermes_cli.models").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&m, "provider_model_ids", Args::new([normalized.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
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

/// `hermes_cli.models_validate:_validate_static_catalog`
fn validate_static_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let catalog = call(
            world,
            "hermes_cli.models_validate:_static_catalog",
            Args::new([world.get(&req, "normalized").await?]),
        )
        .await?;
        if equal(
            world,
            &world.get(&req, "normalized").await?,
            &text("openai-codex"),
        )
        .await?
        {
            let codex_context_variant_suffix = world
                .look_up("agent.model_metadata:CODEX_CONTEXT_VARIANT_SUFFIX")
                .await?;
            let is_codex_context_variant = world
                .look_up("agent.model_metadata:is_codex_context_variant")
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &world.get(&req, "lookup").await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            "endswith",
                            Args::new([codex_context_variant_suffix.clone()]),
                        )
                        .await?,
                )
                .await?
                && (!contains(
                    world,
                    &call(world, "builtins:set", Args::new([catalog.clone()])).await?,
                    &world.get(&req, "lookup").await?,
                )
                .await?)
            {
                if world
                    .is_true(
                        &world
                            .call(
                                &is_codex_context_variant,
                                "__call__",
                                Args::new([world.get(&req, "lookup").await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return call(world, "hermes_cli.models_validate:_accept", Args::default())
                        .await;
                }
                let base_guess = item(
                    world,
                    &world.get(&req, "lookup").await?,
                    &slice(
                        world,
                        Val::None,
                        negative(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([codex_context_variant_suffix.clone()]),
                            )
                            .await?,
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                return call(world, "hermes_cli.models_validate:_reject", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("`");
shown_1 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_1.push_str("` is not a valid large-context variant — `");
shown_1 += &shown(world, &base_guess, ' ', "").await?;
shown_1.push_str("` enforces the standard 272K window on Codex, so no `-900k` option exists for it. Pick the base model, or a verified variant from the `/model` picker (e.g. `gpt-5.6-sol-900k`).");
Val::from(shown_1) }])).await;
            }
        }
        if !world.is_true(&catalog).await? {
            return Ok(Val::None);
        }
        let match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, catalog.clone()]),
        )
        .await?;
        let verdict = world
            .call(&match_, "verdict", Args::new([req.clone()]))
            .await?;
        if !verdict.is_none() {
            return Ok(verdict.clone());
        }
        let label = item(
            world,
            &world
                .look_up("hermes_cli.models_validate:_STATIC_LABELS")
                .await?,
            &world.get(&req, "normalized").await?,
        )
        .await?;
        let prefixes = world
            .call(
                &world
                    .look_up("hermes_cli.models_validate:_STATIC_FAMILY_PREFIXES")
                    .await?,
                "get",
                Args::new([world.get(&req, "normalized").await?, Val::tuple([])]),
            )
            .await?;
        let lower = world
            .call(
                &world
                    .call(&world.get(&req, "lookup").await?, "strip", Args::default())
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if world.is_true(&prefixes).await?
            && !({
                let mut found_3 = false;
                let mut each_5 = Each::of(world, &prefixes).await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let p = thing_6;
                    if world
                        .is_true(
                            &world
                                .call(&lower, "startswith", Args::new([p.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            })
        {
            return call(world, "hermes_cli.models_validate:_reject", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("`");
shown_2 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_2.push_str("` doesn't look like a ");
shown_2 += &shown(world, &label, ' ', "").await?;
shown_2.push_str(" model and isn't in its listing, so it was not accepted. If it belongs to another configured provider, switch with `--provider <slug>` (or select it from the `/model` picker).");
shown_2 += &shown(world, &world.get(&match_, "suggestion_text").await?, ' ', "").await?;
Val::from(shown_2) }])).await;
        }
        call(world, "hermes_cli.models_validate:_soft_accept", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Note: `");
shown_7 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_7.push_str("` was not found in the ");
shown_7 += &shown(world, &label, ' ', "").await?;
shown_7.push_str(" model listing. It may still work if your account has access to a newer or hidden model ID.");
shown_7 += &shown(world, &world.get(&match_, "suggestion_text").await?, ' ', "").await?;
Val::from(shown_7) }])).await
    })
}

/// `hermes_cli.models_validate:_validate_minimax`
fn validate_minimax(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let catalog = call(
            world,
            "hermes_cli.models_validate:_static_catalog",
            Args::new([world.get(&req, "normalized").await?]),
        )
        .await?;
        if !world.is_true(&catalog).await? {
            return Ok(Val::None);
        }
        let match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, catalog.clone()])
                .with("case_insensitive", Val::Bool(true)),
        )
        .await?;
        Ok({
            let first_2 = world
                .call(&match_, "verdict", Args::new([req.clone()]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(world, "hermes_cli.models_validate:_soft_accept", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Note: `");
shown_1 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_1.push_str("` was not found in the MiniMax catalog.");
shown_1 += &shown(world, &world.get(&match_, "suggestion_text").await?, ' ', "").await?;
shown_1.push_str("\n  MiniMax does not expose a /models endpoint, so Hermes cannot verify the model name.\n  The model may still work if it exists on the server.");
Val::from(shown_1) }])).await?
            }
        })
    })
}

/// `hermes_cli.models_validate:_validate_anthropic`
fn validate_anthropic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let m = world.look_up("hermes_cli.models").await?;
        let models = world
            .call(
                &m,
                "_fetch_anthropic_models",
                Args::default()
                    .with("base_url", {
                        let first_1 = world.get(&req, "base_url").await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::None
                        }
                    })
                    .with("api_key", {
                        let first_2 = world.get(&req, "api_key").await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::None
                        }
                    }),
            )
            .await?;
        if models.is_none() {
            return Ok(Val::None);
        }
        let match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, models.clone()])
                .with("suggest_query", world.get(&req, "requested").await?),
        )
        .await?;
        Ok({
            let first_4 = world
                .call(&match_, "verdict", Args::new([req.clone()]))
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(world, "hermes_cli.models_validate:_soft_accept", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Note: `");
shown_3 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_3.push_str("` was not found in Anthropic's /v1/models listing. It may still work if you have early-access or snapshot IDs.");
shown_3 += &shown(world, &world.get(&match_, "suggestion_text").await?, ' ', "").await?;
Val::from(shown_3) }])).await?
            }
        })
    })
}

/// `hermes_cli.models_validate:_validate_anthropic_messages`
fn validate_anthropic_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let m = world.look_up("hermes_cli.models").await?;
        let models = world
            .call(
                &m,
                "fetch_api_models",
                Args::new([
                    world.get(&req, "api_key").await?,
                    world.get(&req, "base_url").await?,
                ])
                .with("api_mode", world.get(&req, "api_mode").await?),
            )
            .await?;
        if models.is_none() {
            return call(world, "hermes_cli.models_validate:_soft_accept", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Note: could not verify `");
shown_1 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_1.push_str("` against this endpoint's model listing.  Many Anthropic-compatible proxies do not implement GET /v1/models.  The model name has been accepted without verification.");
Val::from(shown_1) }])).await;
        }
        let match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, models.clone()])
                .with("case_insensitive", Val::Bool(true))
                .with("suggest_query", world.get(&req, "requested").await?)
                .with("suggest_cutoff", Val::Float(0.4)),
        )
        .await?;
        Ok({
            let first_3 = world
                .call(&match_, "verdict", Args::new([req.clone()]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                call(world, "hermes_cli.models_validate:_soft_accept", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("Note: `");
shown_2 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_2.push_str("` is not named in this endpoint's model listing (it may still serve it under an alias).");
shown_2 += &shown(world, &world.get(&match_, "suggestion_text").await?, ' ', "").await?;
shown_2.push_str("\n  The model name has been accepted without verification.");
Val::from(shown_2) }])).await?
            }
        })
    })
}

/// `hermes_cli.models_validate:_nous_portal_recommended_names`
fn nous_portal_recommended_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = world.look_up("hermes_cli.models").await?;
        let mut done_1 = block(async {
            let payload = world
                .call(
                    &m,
                    "fetch_nous_recommended_models",
                    Args::new([world
                        .call(&m, "_resolve_nous_portal_url", Args::default())
                        .await?]),
                )
                .await?;
            let mut name = Val::None;
            return Ok(Flow::Return(
                set(world, {
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &Val::tuple([text("freeRecommendedModels"), text("paidRecommendedModels")]),
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let tier = thing_4;
                        let mut each_5 = Each::of(world, &{
                            let first_7 = world
                                .call(&payload, "get", Args::new([tier.clone()]))
                                .await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                list(vec![])
                            }
                        })
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let entry = thing_6;
                            if !(world
                                .is_true(&{
                                    name = world
                                        .call(&m, "_extract_model_name", Args::new([entry.clone()]))
                                        .await?;
                                    name.clone()
                                })
                                .await?)
                            {
                                continue;
                            }
                            all_2.push(world.call(&name, "lower", Args::default()).await?);
                        }
                    }
                    all_2
                })
                .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
                    ));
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

/// `hermes_cli.models_validate:_validate_managed_local`
fn validate_managed_local(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let staged_model_ids = world
            .look_up("hermes_cli.local_runtime.bootstrap:staged_model_ids")
            .await?;
        let staged = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&staged_model_ids, "__call__", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sid = thing_3;
                all_1.push(world.call(&sid, "lower", Args::default()).await?);
            }
            all_1
        })
        .await?;
        if contains(
            world,
            &staged,
            &world
                .call(
                    &world
                        .call(&world.get(&req, "lookup").await?, "strip", Args::default())
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return call(world, "hermes_cli.models_validate:_accept_with_note", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("Note: `");
shown_4 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_4.push_str("` was not found in the live /v1/models listing but is downloaded in the managed local-models library — accepted.");
Val::from(shown_4) }])).await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.models_validate:_profile_catalog`
fn profile_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        let base_url = locals.take("base_url");
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        let providerprofile = world.look_up("providers.base:ProviderProfile").await?;
        let profile = world
            .call(
                &get_provider_profile,
                "__call__",
                Args::new([normalized.clone()]),
            )
            .await?;
        if profile.is_none() {
            return Ok(Val::tuple([list(vec![]), Val::Bool(false)]));
        }
        if world.is_true(&base_url).await?
            && (!equal(
                world,
                &world
                    .call(&base_url, "rstrip", Args::new([text("/")]))
                    .await?,
                &world
                    .call(
                        &{
                            let first_1 = world.get(&profile, "base_url").await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "rstrip",
                        Args::new([text("/")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([list(vec![]), Val::Bool(false)]));
        }
        let generic = op(
            world,
            Op::Add,
            &world
                .call(
                    &{
                        let first_2 = world.get(&profile, "base_url").await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    },
                    "rstrip",
                    Args::new([text("/")]),
                )
                .await?,
            &text("/models"),
        )
        .await?;
        let own_endpoint = {
            let first_3 = call(
                world,
                "builtins:bool",
                Args::new([world.get(&profile, "models_url").await?]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                Val::Bool(
                    !equal(
                        world,
                        &world
                            .call(
                                &world.get(&profile, "models_url").await?,
                                "rstrip",
                                Args::new([text("/")]),
                            )
                            .await?,
                        &generic,
                    )
                    .await?,
                )
            } else {
                first_3
            }
        };
        if !world.is_true(&own_endpoint).await?
            && (is_same(
                &world
                    .get(
                        &call(world, "builtins:type", Args::new([profile.clone()])).await?,
                        "fetch_models",
                    )
                    .await?,
                &world.get(&providerprofile, "fetch_models").await?,
            ))
        {
            return Ok(Val::tuple([list(vec![]), Val::Bool(false)]));
        }
        let catalog = call(
            world,
            "hermes_cli.models_validate:_static_catalog",
            Args::new([normalized.clone()]),
        )
        .await?;
        Ok(Val::tuple([catalog.clone(), {
            let first_4 = own_endpoint.clone();
            if world.is_true(&first_4).await? {
                call(world, "builtins:bool", Args::new([catalog.clone()])).await?
            } else {
                first_4
            }
        }]))
    })
}

/// `hermes_cli.models_validate:_validate_live_listing`
fn validate_live_listing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let m = world.look_up("hermes_cli.models").await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.models_validate:_profile_catalog",
                Args::new([
                    world.get(&req, "normalized").await?,
                    world.get(&req, "base_url").await?,
                ]),
            )
            .await?,
        )
        .await?;
        let catalog = part_1;
        let authoritative = part_2;
        let mut match_ = Val::None;
        if world.is_true(&catalog).await? {
            match_ = call(
                world,
                "hermes_cli.models_validate:_match_in_catalog",
                Args::new([world.get(&req, "lookup").await?, catalog.clone()])
                    .with("suggest_query", world.get(&req, "requested").await?),
            )
            .await?;
            if world.is_true(&world.get(&match_, "exact").await?).await? {
                return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
            }
            if world.is_true(&authoritative).await? {
                return call(
                    world,
                    "hermes_cli.models_validate:_reject",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("Model `");
                        shown_3 +=
                            &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                        shown_3.push_str("` was not found in this provider's catalog.");
                        shown_3 += &shown(
                            world,
                            &world.get(&match_, "suggestion_text").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    }]),
                )
                .await;
            }
        }
        let mut api_models = world
            .call(
                &m,
                "fetch_api_models",
                Args::new([
                    world.get(&req, "api_key").await?,
                    world.get(&req, "base_url").await?,
                ]),
            )
            .await?;
        if api_models.is_none() {
            return Ok(Val::None);
        }
        if equal(
            world,
            &world.get(&req, "normalized").await?,
            &text("gemini"),
        )
        .await?
        {
            api_models = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &api_models).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let m_2 = thing_6;
                    all_4.push(
                        if world
                            .is_instance(&m_2, &world.name("builtins:str")?)
                            .await?
                            && world
                                .is_true(
                                    &world
                                        .call(&m_2, "startswith", Args::new([text("models/")]))
                                        .await?,
                                )
                                .await?
                        {
                            item(
                                world,
                                &m_2,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([text("models/")]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?
                        } else {
                            m_2.clone()
                        },
                    );
                }
                all_4
            });
        }
        match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, api_models.clone()]),
        )
        .await?;
        if world.is_true(&world.get(&match_, "exact").await?).await? {
            return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
        }
        let variant_base = if equal(
            world,
            &world.get(&req, "normalized").await?,
            &text("openrouter"),
        )
        .await?
        {
            call(
                world,
                "hermes_cli.models_validate:openrouter_variant_base",
                Args::new([world.get(&req, "lookup").await?]),
            )
            .await?
        } else {
            Val::None
        };
        if !variant_base.is_none()
            && (contains(
                world,
                &call(world, "builtins:set", Args::new([api_models.clone()])).await?,
                &variant_base,
            )
            .await?)
        {
            return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
        }
        let mut listing_authoritative = Val::Bool(false);
        if contains(
            world,
            &Val::tuple([text("openai"), text("openai-api")]),
            &world.get(&req, "normalized").await?,
        )
        .await?
        {
            let is_official_openai_host = world
                .look_up("hermes_cli.providers:is_official_openai_host")
                .await?;
            listing_authoritative = world
                .call(
                    &is_official_openai_host,
                    "__call__",
                    Args::new([world.get(&req, "base_url").await?]),
                )
                .await?;
        }
        if !world.is_true(&listing_authoritative).await?
            && world
                .is_true(
                    &world
                        .call(
                            &m,
                            "_model_in_provider_catalog",
                            Args::new([
                                world
                                    .call(
                                        &{
                                            let first_8 = variant_base.clone();
                                            if world.is_true(&first_8).await? {
                                                first_8
                                            } else {
                                                world.get(&req, "lookup").await?
                                            }
                                        },
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                                world
                                    .call(
                                        &m,
                                        "_provider_keys",
                                        Args::new([world.get(&req, "normalized").await?]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?
        {
            return call(world, "hermes_cli.models_validate:_accept_with_note", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Note: `");
shown_7 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_7.push_str("` was not found in the live /v1/models listing but exists in the curated catalog — accepted.");
Val::from(shown_7) }])).await;
        }
        if (equal(world, &world.get(&req, "normalized").await?, &text("nous")).await?)
            && (contains(
                world,
                &call(
                    world,
                    "hermes_cli.models_validate:_nous_portal_recommended_names",
                    Args::default(),
                )
                .await?,
                &world
                    .call(&world.get(&req, "lookup").await?, "lower", Args::default())
                    .await?,
            )
            .await?)
        {
            return call(world, "hermes_cli.models_validate:_accept_with_note", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("Note: `");
shown_9 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_9.push_str("` was not found in the live /v1/models listing but is a current Nous Portal recommendation — accepted.");
Val::from(shown_9) }])).await;
        }
        call(
            world,
            "hermes_cli.models_validate:_reject",
            Args::new([{
                let mut shown_10 = String::new();
                shown_10.push_str("Model `");
                shown_10 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                shown_10.push_str("` was not found in this provider's model listing.");
                shown_10 += &shown(
                    world,
                    &world.get(&match_, "suggestion_text").await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_10)
            }]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_validate_bedrock`
fn validate_bedrock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let mut done_1 = block(async {
let discover_bedrock_models = world.look_up("agent.bedrock_adapter:discover_bedrock_models").await?;
let resolve_bedrock_runtime_region = world.look_up("agent.bedrock_adapter:resolve_bedrock_runtime_region").await?;
let region = world.call(&resolve_bedrock_runtime_region, "__call__", Args::default()).await?;
let discovered_ids = set(world, { let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.call(&discover_bedrock_models, "__call__", Args::new([region.clone()])).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let m = thing_4;
all_2.push(item(world, &m, &text("id")).await?);
}
all_2 }).await?;
let match_ = call(world, "hermes_cli.models_validate:_match_in_catalog", Args::new([world.get(&req, "requested").await?, call(world, "builtins:list", Args::new([discovered_ids.clone()])).await?]).with("suggest_cutoff", Val::Float(0.4))).await?;
if world.is_true(&world.get(&match_, "exact").await?).await? {
return Ok(Flow::Return(call(world, "hermes_cli.models_validate:_accept", Args::default()).await?));
}
return Ok(Flow::Return(call(world, "hermes_cli.models_validate:_soft_accept", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("Note: `");
shown_5 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
shown_5.push_str("` was not found in Bedrock model discovery for ");
shown_5 += &shown(world, &region, ' ', "").await?;
shown_5.push_str(". It may still work with custom inference profiles or cross-account access.");
shown_5 += &shown(world, &world.get(&match_, "suggestion_text").await?, ' ', "").await?;
Val::from(shown_5) }])).await?));
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.models_validate:_validate_external_process`
fn validate_external_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        let profile = world
            .call(
                &get_provider_profile,
                "__call__",
                Args::new([world.get(&req, "normalized").await?]),
            )
            .await?;
        if profile.is_none()
            || (!equal(
                world,
                &world.get(&profile, "auth_type").await?,
                &text("external_process"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if contains(
            world,
            &set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 =
                    Each::of(world, &world.get(&profile, "model_aliases").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let k = thing_3;
                    all_1.push(world.call(&k, "lower", Args::default()).await?);
                }
                all_1
            })
            .await?,
            &world
                .call(&world.get(&req, "lookup").await?, "lower", Args::default())
                .await?,
        )
        .await?
        {
            return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
        }
        let catalog = {
            let first_4 = call(
                world,
                "hermes_cli.models_validate:_static_catalog",
                Args::new([world.get(&req, "normalized").await?]),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&profile, "fallback_models").await?]),
                )
                .await?
            }
        };
        let match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, catalog.clone()])
                .with("case_insensitive", Val::Bool(true)),
        )
        .await?;
        if world.is_true(&world.get(&match_, "exact").await?).await? {
            return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
        }
        Ok({
            let first_7 = world
                .call(&match_, "verdict", Args::new([req.clone()]))
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                call(
                    world,
                    "hermes_cli.models_validate:_soft_accept",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Note: `");
                        shown_5 +=
                            &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                        shown_5.push_str("` is not declared by ");
                        shown_5 += &shown(
                            world,
                            &{
                                let first_6 = world.get(&profile, "display_name").await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    world.get(&profile, "name").await?
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str(".");
                        shown_5 += &shown(
                            world,
                            &world.get(&match_, "suggestion_text").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str(
                            "\n  The model may still work if the local client accepts it.",
                        );
                        Val::from(shown_5)
                    }]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.models_validate:_validate_catalog_fallback`
fn validate_catalog_fallback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let m = world.look_up("hermes_cli.models").await?;
        let label = world
            .call(
                &world.get(&m, "_PROVIDER_LABELS").await?,
                "get",
                Args::new([
                    world.get(&req, "normalized").await?,
                    world.get(&req, "normalized").await?,
                ]),
            )
            .await?;
        let catalog = call(
            world,
            "hermes_cli.models_validate:_static_catalog",
            Args::new([world.get(&req, "normalized").await?]),
        )
        .await?;
        if !world.is_true(&catalog).await? {
            return call(
                world,
                "hermes_cli.models_validate:_soft_accept",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Note: could not reach the ");
                    shown_1 += &shown(world, &label, ' ', "").await?;
                    shown_1.push_str(" API to validate `");
                    shown_1 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                    shown_1.push_str("`. If the service isn't down, this model may not be valid.");
                    Val::from(shown_1)
                }]),
            )
            .await;
        }
        let match_ = call(
            world,
            "hermes_cli.models_validate:_match_in_catalog",
            Args::new([world.get(&req, "lookup").await?, catalog.clone()])
                .with("case_insensitive", Val::Bool(true)),
        )
        .await?;
        if world.is_true(&world.get(&match_, "exact").await?).await? {
            return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
        }
        if equal(
            world,
            &world.get(&req, "normalized").await?,
            &text("openrouter"),
        )
        .await?
        {
            let variant_base = call(
                world,
                "hermes_cli.models_validate:openrouter_variant_base",
                Args::new([world.get(&req, "lookup").await?]),
            )
            .await?;
            if !variant_base.is_none()
                && (contains(
                    world,
                    &set(world, {
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &catalog).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let m_2 = thing_4;
                            all_2.push(world.call(&m_2, "lower", Args::default()).await?);
                        }
                        all_2
                    })
                    .await?,
                    &world.call(&variant_base, "lower", Args::default()).await?,
                )
                .await?)
            {
                return call(world, "hermes_cli.models_validate:_accept", Args::default()).await;
            }
        }
        call(
            world,
            "hermes_cli.models_validate:_soft_accept",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("Note: `");
                shown_5 += &shown(world, &world.get(&req, "requested").await?, ' ', "").await?;
                shown_5.push_str("` was not found in the ");
                shown_5 += &shown(world, &label, ' ', "").await?;
                shown_5.push_str(" curated catalog and the /models endpoint was unreachable.");
                shown_5 += &shown(
                    world,
                    &world.get(&match_, "suggestion_text").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str("\n  The model may still work if it exists on the provider.");
                Val::from(shown_5)
            }]),
        )
        .await
    })
}

/// `hermes_cli.models_validate:_is_custom`
fn is_custom(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &world.get(&req, "normalized").await?,
                    &text("custom"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.get(&req, "normalized").await?,
                        "startswith",
                        Args::new([text("custom:")]),
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.models_validate:_is_openrouter_host`
fn is_openrouter_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        Ok({
            let first_2 = Val::Bool(
                equal(
                    world,
                    &world.get(&req, "normalized").await?,
                    &text("openrouter"),
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_1 = world.get(&req, "base_url").await?;
                        if world.is_true(&first_1).await? {
                            call(
                                world,
                                "hermes_cli.models_validate:base_url_host_matches",
                                Args::new([
                                    world.get(&req, "base_url").await?,
                                    text("openrouter.ai"),
                                ]),
                            )
                            .await?
                        } else {
                            first_1
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.models_validate:_for`
fn for_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let providers = locals.shared("providers");
        Ok(world.closure(
            "hermes_cli.models_validate:_for.<locals>.<lambda>",
            &[],
            for_lambda,
            vec![Param {
                name: "req",
                kind: "",
                default: None,
            }],
            &[("providers", &providers)],
        ))
    })
}

/// `hermes_cli.models_validate:_for.<locals>.<lambda>`
fn for_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        let providers = locals.shared("providers");
        Ok(Val::Bool(
            contains(
                world,
                &providers.get(),
                &world.get(&req, "normalized").await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.models_validate:<lambda>:771`
fn lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.models_validate:<lambda>:774`
fn lambda_2(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.models_validate:<lambda>:780`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let req = locals.take("req");
        Ok(Val::Bool(
            equal(
                world,
                &world.get(&req, "api_mode").await?,
                &text("anthropic_messages"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.models_validate:<lambda>:781`
fn lambda_4(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.models_validate:<lambda>:782`
fn lambda_5(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.models_validate:<lambda>:785`
fn lambda_6(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.models_validate:_verdict", verdict),
    code!("hermes_cli.models_validate:_accept", accept),
    code!(
        "hermes_cli.models_validate:_accept_with_note",
        accept_with_note
    ),
    code!("hermes_cli.models_validate:_reject", reject),
    code!("hermes_cli.models_validate:_soft_accept", soft_accept),
    code!("hermes_cli.models_validate:_Match.verdict", match_verdict),
    code!(
        "hermes_cli.models_validate:_match_in_catalog",
        match_in_catalog
    ),
    code!(
        "hermes_cli.models_validate:_match_in_catalog.<locals>._show",
        match_in_catalog_show
    ),
    code!("hermes_cli.models_validate:_validate_moa", validate_moa),
    code!(
        "hermes_cli.models_validate:_reject_whitespace",
        reject_whitespace
    ),
    code!("hermes_cli.models_validate:_provider_token", provider_token),
    code!(
        "hermes_cli.models_validate:_is_self_hosted_provider",
        is_self_hosted_provider
    ),
    code!(
        "hermes_cli.models_validate:_non_public_host",
        non_public_host
    ),
    code!("hermes_cli.models_validate:_stock_host", stock_host),
    code!(
        "hermes_cli.models_validate:provider_allows_model_whitespace",
        provider_allows_model_whitespace
    ),
    code!(
        "hermes_cli.models_validate:_whitespace_allowed",
        whitespace_allowed
    ),
    code!(
        "hermes_cli.models_validate:offered_model_ids",
        offered_model_ids
    ),
    code!(
        "hermes_cli.models_validate:drop_unofferable_model_ids",
        drop_unofferable_model_ids
    ),
    code!(
        "hermes_cli.models_validate:_parse_openrouter_preset",
        parse_openrouter_preset
    ),
    code!(
        "hermes_cli.models_validate:_validate_lmstudio",
        validate_lmstudio
    ),
    code!(
        "hermes_cli.models_validate:_ollama_probe_headers",
        ollama_probe_headers
    ),
    code!(
        "hermes_cli.models_validate:_validate_ollama_native",
        validate_ollama_native
    ),
    code!(
        "hermes_cli.models_validate:_validate_custom",
        validate_custom
    ),
    code!("hermes_cli.models_validate:_static_catalog", static_catalog),
    code!(
        "hermes_cli.models_validate:_validate_static_catalog",
        validate_static_catalog
    ),
    code!(
        "hermes_cli.models_validate:_validate_minimax",
        validate_minimax
    ),
    code!(
        "hermes_cli.models_validate:_validate_anthropic",
        validate_anthropic
    ),
    code!(
        "hermes_cli.models_validate:_validate_anthropic_messages",
        validate_anthropic_messages
    ),
    code!(
        "hermes_cli.models_validate:_nous_portal_recommended_names",
        nous_portal_recommended_names
    ),
    code!(
        "hermes_cli.models_validate:_validate_managed_local",
        validate_managed_local
    ),
    code!(
        "hermes_cli.models_validate:_profile_catalog",
        profile_catalog
    ),
    code!(
        "hermes_cli.models_validate:_validate_live_listing",
        validate_live_listing
    ),
    code!(
        "hermes_cli.models_validate:_validate_bedrock",
        validate_bedrock
    ),
    code!(
        "hermes_cli.models_validate:_validate_external_process",
        validate_external_process
    ),
    code!(
        "hermes_cli.models_validate:_validate_catalog_fallback",
        validate_catalog_fallback
    ),
    code!("hermes_cli.models_validate:_is_custom", is_custom),
    code!(
        "hermes_cli.models_validate:_is_openrouter_host",
        is_openrouter_host
    ),
    code!("hermes_cli.models_validate:_for", for_),
    code!(
        "hermes_cli.models_validate:_for.<locals>.<lambda>",
        for_lambda
    ),
    code!("hermes_cli.models_validate:<lambda>:771", lambda),
    code!("hermes_cli.models_validate:<lambda>:774", lambda_2),
    code!("hermes_cli.models_validate:<lambda>:780", lambda_3),
    code!("hermes_cli.models_validate:<lambda>:781", lambda_4),
    code!("hermes_cli.models_validate:<lambda>:782", lambda_5),
    code!("hermes_cli.models_validate:<lambda>:785", lambda_6),
];
