//! `session_rules.local_create` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.local_create:is_secret_env_name`
fn is_secret_env_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("session_rules.local_create:_SECRET_SUBSTRINGS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let s = thing_4;
                if (contains(
                    world,
                    &world.call(&name, "upper", Args::default()).await?,
                    &s,
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `session_rules.local_create:_travels`
fn travels(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let secret = locals.take("secret");
        let hidden = if secret.is_none() {
            call(
                world,
                "session_rules.local_create:is_secret_env_name",
                Args::new([name.clone()]),
            )
            .await?
        } else {
            Val::Bool({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &secret).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let s = thing_4;
                    if (contains(
                        world,
                        &world.call(&name, "upper", Args::default()).await?,
                        &s,
                    )
                    .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        };
        Ok(Val::Bool(
            !world.is_true(&hidden).await?
                && !(world
                    .is_true(
                        &world
                            .call(&name, "startswith", Args::new([text("HERMES_")]))
                            .await?,
                    )
                    .await?),
        ))
    })
}

/// `session_rules.local_create:_kept`
fn kept(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let rules = locals.take("rules");
        Ok({
            let first_3 = Val::Bool(
                contains(
                    world,
                    &item(world, &rules, &text("behaviour")).await?,
                    &name,
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = call(
                        world,
                        "session_rules.local_create:_travels",
                        Args::new([name.clone(), item(world, &rules, &text("secret")).await?]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                contains(world, &item(world, &rules, &text("names")).await?, &name)
                                    .await?,
                            );
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                world
                                    .call(
                                        &name,
                                        "startswith",
                                        Args::new([call(
                                            world,
                                            "builtins:tuple",
                                            Args::new([
                                                item(world, &rules, &text("prefixes")).await?
                                            ]),
                                        )
                                        .await?]),
                                    )
                                    .await?
                            }
                        }
                    } else {
                        first_2
                    }
                }
            }
        })
    })
}

/// `session_rules.local_create:normalise_client_env`
fn normalise_client_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let rules = locals.take("rules");
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &world
                    .look_up("session_rules.local_create:_MAX_NAMES")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || {
                let mut found_1 = false;
                let mut each_3 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let k = part_5;
                    let v = part_6;
                    if (!(world.is_instance(&k, &world.name("builtins:str")?).await?)
                        || !(world.is_instance(&v, &world.name("builtins:str")?).await?))
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 =
                            Each::of(world, &world.call(&value, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let [part_10, part_11] = unpack(world, &thing_9).await?;
                            let k = part_10;
                            let v = part_11;
                            all_7.push(
                                op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:len", Args::new([k.clone()])).await?,
                                    &call(world, "builtins:len", Args::new([v.clone()])).await?,
                                )
                                .await?,
                            );
                        }
                        all_7
                    })]),
                )
                .await?,
                &world
                    .look_up("session_rules.local_create:_MAX_BYTES")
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
                    Args::new([text(
                        "client_env must be a map of variable names to string values",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_12 = NewDict::default();
            let mut each_13 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([value.clone()])).await?,
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let name = thing_14;
                if !(rules.is_none()
                    || world
                        .is_true(
                            &call(
                                world,
                                "session_rules.local_create:_kept",
                                Args::new([name.clone(), rules.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                new_12.put(name.clone(), item(world, &value, &name).await?);
            }
            new_12.done()
        })
    })
}

/// `session_rules.local_create:retry_matches`
fn retry_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let committed = locals.take("committed");
        let request = locals.take("request");
        let stored = world
            .call(&committed, "get", Args::new([text("client_env_json")]))
            .await?;
        if stored.is_none() || (!contains(world, &request, &text("client_env")).await?) {
            return Ok(Val::Bool(
                stored.is_none() && (!contains(world, &request, &text("client_env")).await?),
            ));
        }
        let rules = world
            .call(
                &committed,
                "get",
                Args::new([text("client_env_rules_json")]),
            )
            .await?;
        let mut sent = Val::None;
        let mut done_1 = block(async {
            sent = call(
                world,
                "session_rules.local_create:normalise_client_env",
                Args::new([
                    item(world, &request, &text("client_env")).await?,
                    if rules.is_none() {
                        Val::None
                    } else {
                        call(world, "json:loads", Args::new([rules.clone()])).await?
                    },
                ]),
            )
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            equal(
                world,
                &sent,
                &call(world, "json:loads", Args::new([stored.clone()])).await?,
            )
            .await?,
        ))
    })
}

/// `session_rules.local_create:client_request`
fn client_request(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request_json = locals.take("request_json");
        let derived = locals.take("derived");
        let request = call(world, "json:loads", Args::new([request_json.clone()])).await?;
        world
            .call(
                &request,
                "pop",
                Args::new([text("desktop_local"), Val::None]),
            )
            .await?;
        if derived.is_none() {
            world
                .call(
                    &request,
                    "pop",
                    Args::new([text("route_derived"), Val::None]),
                )
                .await?;
        }
        if contains(world, &request, &text("model_requested")).await? {
            world
                .call(&request, "pop", Args::new([text("model"), Val::None]))
                .await?;
            let mut each_1 = Each::of(
                world,
                &if derived.is_none() {
                    Val::tuple([text("base_url")])
                } else {
                    derived.clone()
                },
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                world
                    .call(&request, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
        }
        Ok(request.clone())
    })
}

/// `session_rules.local_create:_changed_request_fields`
fn changed_request_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let saved_json = locals.take("saved_json");
        let retry_json = locals.take("retry_json");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "json:loads", Args::new([saved_json.clone()])).await?,
                call(world, "json:loads", Args::new([retry_json.clone()])).await?,
            ]),
        )
        .await?;
        let saved_raw = part_1;
        let retry_raw = part_2;
        let derived = world
            .call(&saved_raw, "get", Args::new([text("route_derived")]))
            .await?;
        let saved = call(
            world,
            "session_rules.local_create:client_request",
            Args::new([saved_json.clone(), derived.clone()]),
        )
        .await?;
        let retry = call(
            world,
            "session_rules.local_create:client_request",
            Args::new([retry_json.clone(), derived.clone()]),
        )
        .await?;
        if equal(world, &saved, &retry).await? {
            return Ok(list(vec![]));
        }
        let fallback = call(world, "builtins:dict", Args::new([retry_raw.clone()])).await?;
        if equal(
            world,
            &world
                .call(&fallback, "get", Args::new([text("model_requested")]))
                .await?,
            &world
                .call(&fallback, "get", Args::new([text("model")]))
                .await?,
        )
        .await?
        {
            world
                .call(
                    &fallback,
                    "pop",
                    Args::new([text("model_requested"), Val::None]),
                )
                .await?;
            world
                .call(
                    &fallback,
                    "pop",
                    Args::new([text("route_derived"), Val::None]),
                )
                .await?;
        }
        if equal(world, &saved_raw, &fallback).await? {
            return Ok(list(vec![]));
        }
        let missing = call(world, "builtins:object", Args::default()).await?;
        let keys = set(world, {
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &op(
                    world,
                    Op::Or,
                    &call(world, "builtins:set", Args::new([saved.clone()])).await?,
                    &call(world, "builtins:set", Args::new([retry.clone()])).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let key = thing_5;
                if !((!equal(world, &key, &text("route_derived")).await?)
                    && (!equal(
                        world,
                        &world
                            .call(&saved, "get", Args::new([key.clone(), missing.clone()]))
                            .await?,
                        &world
                            .call(&retry, "get", Args::new([key.clone(), missing.clone()]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_3.push(key.clone());
            }
            all_3
        })
        .await?;
        let sent_derived = op(
            world,
            Op::Or,
            &call(
                world,
                "session_rules.local_create:_sent_vs_derived",
                Args::new([saved_json.clone(), retry_json.clone()]),
            )
            .await?,
            &call(
                world,
                "session_rules.local_create:_sent_vs_derived",
                Args::new([retry_json.clone(), saved_json.clone()]),
            )
            .await?,
        )
        .await?;
        if (contains(world, &sent_derived, &text("base_url")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "session_rules.local_create:_same_typed_model",
                        Args::new([saved_raw.clone(), retry_raw.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &keys,
                    "difference_update",
                    Args::new([Val::tuple([text("model"), text("model_requested")])]),
                )
                .await?;
        }
        world
            .call(
                &keys,
                "difference_update",
                Args::new([op(
                    world,
                    Op::Or,
                    &call(
                        world,
                        "session_rules.local_create:_derived_names",
                        Args::new([saved_raw.clone()]),
                    )
                    .await?,
                    &call(
                        world,
                        "session_rules.local_create:_derived_names",
                        Args::new([retry_raw.clone()]),
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
        Ok({
            let first_6 = call(
                world,
                "builtins:sorted",
                Args::new([op(world, Op::Or, &keys, &sent_derived).await?]),
            )
            .await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                list(vec![text("request")])
            }
        })
    })
}

/// `session_rules.local_create:_same_typed_model`
fn same_typed_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([a.clone(), b.clone()]),
                    Val::tuple([b.clone(), a.clone()]),
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let x = part_5;
                let y = part_6;
                if ((!world
                    .call(&x, "get", Args::new([text("model_requested")]))
                    .await?
                    .is_none())
                    && (equal(
                        world,
                        &item(world, &x, &text("model_requested")).await?,
                        &world.call(&y, "get", Args::new([text("model")])).await?,
                    )
                    .await?))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `session_rules.local_create:_derived_names`
fn derived_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request = locals.take("request");
        let derived = world
            .call(&request, "get", Args::new([text("route_derived")]))
            .await?;
        Ok(
            if world
                .is_instance(&derived, &world.name("builtins:list")?)
                .await?
            {
                set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &derived).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        if !(contains(
                            world,
                            &Val::tuple([text("provider"), text("base_url")]),
                            &name,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_1.push(name.clone());
                    }
                    all_1
                })
                .await?
            } else {
                call(world, "builtins:set", Args::default()).await?
            },
        )
    })
}

/// `session_rules.local_create:_sent_vs_derived`
fn sent_vs_derived(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let derived_json = locals.take("derived_json");
        let sent_json = locals.take("sent_json");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "json:loads", Args::new([derived_json.clone()])).await?,
                call(world, "json:loads", Args::new([sent_json.clone()])).await?,
            ]),
        )
        .await?;
        let derived = part_1;
        let sent = part_2;
        set(world, {
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "session_rules.local_create:_derived_names",
                        Args::new([derived.clone()]),
                    )
                    .await?,
                    &call(
                        world,
                        "session_rules.local_create:_derived_names",
                        Args::new([sent.clone()]),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let name = thing_5;
                if !(contains(world, &sent, &name).await?) {
                    continue;
                }
                all_3.push(name.clone());
            }
            all_3
        })
        .await
    })
}

/// `session_rules.local_create:same_create_request`
fn same_create_request(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let saved_json = locals.take("saved_json");
        let retry_json = locals.take("retry_json");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "session_rules.local_create:_changed_request_fields",
                        Args::new([saved_json.clone(), retry_json.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `session_rules.local_create:refused_retry_detail`
fn refused_retry_detail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let saved_policy = locals.take("saved_policy");
        let retry_json = locals.take("retry_json");
        let retry_params = locals.take("retry_params");
        let fields = call(
            world,
            "session_rules.local_create:_changed_request_fields",
            Args::new([
                item(world, &saved_policy, &text("request_json")).await?,
                retry_json.clone(),
            ]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "session_rules.local_create:retry_matches",
                    Args::new([saved_policy.clone(), retry_params.clone()]),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(&fields, "append", Args::new([text("client_env")]))
                .await?;
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("a resumed request_id must carry the same frozen request; changed: ");
            shown_1 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([fields.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `session_rules.local_create:same_create_retry`
fn same_create_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let saved_policy = locals.take("saved_policy");
        let retry_json = locals.take("retry_json");
        let client_request = locals.take("client_request");
        Ok({
            let first_1 = call(
                world,
                "session_rules.local_create:same_create_request",
                Args::new([
                    item(world, &saved_policy, &text("request_json")).await?,
                    retry_json.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "session_rules.local_create:retry_matches",
                    Args::new([saved_policy.clone(), client_request.clone()]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.local_create:is_secret_env_name",
        is_secret_env_name
    ),
    code!("session_rules.local_create:_travels", travels),
    code!("session_rules.local_create:_kept", kept),
    code!(
        "session_rules.local_create:normalise_client_env",
        normalise_client_env
    ),
    code!("session_rules.local_create:retry_matches", retry_matches),
    code!("session_rules.local_create:client_request", client_request),
    code!(
        "session_rules.local_create:_changed_request_fields",
        changed_request_fields
    ),
    code!(
        "session_rules.local_create:_same_typed_model",
        same_typed_model
    ),
    code!("session_rules.local_create:_derived_names", derived_names),
    code!(
        "session_rules.local_create:_sent_vs_derived",
        sent_vs_derived
    ),
    code!(
        "session_rules.local_create:same_create_request",
        same_create_request
    ),
    code!(
        "session_rules.local_create:refused_retry_detail",
        refused_retry_detail
    ),
    code!(
        "session_rules.local_create:same_create_retry",
        same_create_retry
    ),
];
