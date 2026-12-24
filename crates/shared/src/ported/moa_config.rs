//! `hermes_cli.moa_config` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.moa_config:_coerce_bool`
fn coerce_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        if !value.is_none()
            && !(world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?)
        {
            return call(world, "builtins:bool", Args::new([value.clone()])).await;
        }
        call(
            world,
            "hermes_cli.moa_config:parse_bool",
            Args::new([value.clone(), default.clone()]),
        )
        .await
    })
}

/// `hermes_cli.moa_config:_default_reference_models`
fn default_reference_models(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.moa_config:deepcopy",
                    Args::new([world
                        .look_up("hermes_cli.moa_config:DEFAULT_MOA_REFERENCE_MODELS")
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let slot = thing_3;
                all_1.push({
                    let new_4 = NewDict::default();
                    new_4.all(&slot, world).await?;
                    new_4.put(text("enabled"), Val::Bool(true));
                    new_4.done()
                });
            }
            all_1
        }))
    })
}

/// `hermes_cli.moa_config:_coerce_number`
fn coerce_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let cast = locals.take("cast");
        let default = locals.take("default");
        let positive = locals.take("positive");
        if value.is_none() || (equal(world, &value, &text("")).await?) {
            return Ok(default.clone());
        }
        let mut number = Val::None;
        let mut done_1 = block(async {
            number = world
                .call(&cast, "__call__", Args::new([value.clone()]))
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OverflowError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    if !is_same(&cast, &world.name("builtins:int")?) {
                        return Ok(Flow::Return(default.clone()));
                    }
                    let mut done_3 = block(async {
                        number = call(
                            world,
                            "builtins:int",
                            Args::new([
                                call(world, "builtins:float", Args::new([value.clone()])).await?
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_4) = &done_3 {
                        let error_4 = error_4.clone();
                        if takes(
                            world,
                            &error_4,
                            &Val::tuple([
                                world.name("builtins:TypeError")?,
                                world.name("builtins:ValueError")?,
                                world.name("builtins:OverflowError")?,
                            ]),
                        )
                        .await?
                        {
                            done_3 = block(async {
                                return Ok(Flow::Return(default.clone()));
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
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ((is_same(&cast, &world.name("builtins:float")?))
            && !(world
                .is_true(&call(world, "math:isfinite", Args::new([number.clone()])).await?)
                .await?))
            || (world.is_true(&positive).await?
                && (ordered(world, &number, &Val::Int(0), std::cmp::Ordering::is_le).await?))
        {
            return Ok(default.clone());
        }
        Ok(number.clone())
    })
}

/// `hermes_cli.moa_config:_coerce_reference_timeout`
fn coerce_reference_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return world
                .look_up("hermes_cli.moa_config:DEFAULT_MOA_REFERENCE_TIMEOUT")
                .await;
        }
        call(
            world,
            "hermes_cli.moa_config:_coerce_number",
            Args::new([
                value.clone(),
                world.name("builtins:float")?,
                world
                    .look_up("hermes_cli.moa_config:DEFAULT_MOA_REFERENCE_TIMEOUT")
                    .await?,
            ])
            .with("positive", Val::Bool(true)),
        )
        .await
    })
}

/// `hermes_cli.moa_config:_coerce_fanout`
fn coerce_fanout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        let every_n = world.closure(
            "hermes_cli.moa_config:_coerce_fanout.<locals>._every_n",
            &[],
            coerce_fanout_every_n,
            vec![Param {
                name: "n",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut mode = Val::None;
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            mode = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = world
                                        .call(&value, "get", Args::new([text("mode")]))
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
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if equal(world, &mode, &text("every_n")).await? {
                return world
                    .call(
                        &every_n,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.moa_config:_coerce_number",
                            Args::new([
                                world.call(&value, "get", Args::new([text("n")])).await?,
                                world.name("builtins:int")?,
                                Val::Int(0),
                            ]),
                        )
                        .await?]),
                    )
                    .await;
            }
            value = mode.clone();
        }
        mode = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = value.clone();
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
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &set(world, vec![text("per_iteration"), text("user_turn")]).await?,
            &mode,
        )
        .await?
        {
            return Ok(mode.clone());
        }
        if world
            .is_true(
                &world
                    .call(&mode, "startswith", Args::new([text("every_n")]))
                    .await?,
            )
            .await?
        {
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(&mode, "partition", Args::new([text(":")]))
                    .await?,
            )
            .await?;
            let _unused = part_3;
            let sep = part_4;
            let rest = part_5;
            return world
                .call(
                    &every_n,
                    "__call__",
                    Args::new([if world.is_true(&sep).await? {
                        call(
                            world,
                            "hermes_cli.moa_config:_coerce_number",
                            Args::new([
                                world.call(&rest, "strip", Args::default()).await?,
                                world.name("builtins:int")?,
                                Val::Int(0),
                            ]),
                        )
                        .await?
                    } else {
                        Val::Int(0)
                    }]),
                )
                .await;
        }
        Ok(text("user_turn"))
    })
}

/// `hermes_cli.moa_config:_coerce_fanout.<locals>._every_n`
fn coerce_fanout_every_n(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        Ok(
            if ordered(world, &n, &Val::Int(2), std::cmp::Ordering::is_ge).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("every_n:");
                    shown_1 += &shown(world, &n, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                if equal(world, &n, &Val::Int(1)).await? {
                    text("per_iteration")
                } else {
                    text("user_turn")
                }
            },
        )
    })
}

/// `hermes_cli.moa_config:coerce_privacy_filter`
fn coerce_privacy_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if matches!(value.clone(), Val::Bool(true)) {
            return Ok(text("full"));
        }
        if value.is_none() || matches!(value.clone(), Val::Bool(false)) {
            return Ok(text(""));
        }
        let mode = world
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
            .await?;
        Ok(
            if contains(
                world,
                &set(world, vec![text("display"), text("full")]).await?,
                &mode,
            )
            .await?
            {
                mode.clone()
            } else {
                if contains(
                    world,
                    &set(
                        world,
                        vec![text("true"), text("on"), text("yes"), text("1")],
                    )
                    .await?,
                    &mode,
                )
                .await?
                {
                    text("full")
                } else {
                    text("")
                }
            },
        )
    })
}

/// `hermes_cli.moa_config:_clean_reasoning_effort`
fn clean_reasoning_effort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let parse_reasoning_effort = world
            .look_up("hermes_constants:parse_reasoning_effort")
            .await?;
        let parsed = if value.is_none() || matches!(value.clone(), Val::Bool(true)) {
            Val::None
        } else {
            world
                .call(
                    &parse_reasoning_effort,
                    "__call__",
                    Args::new([value.clone()]),
                )
                .await?
        };
        if parsed.is_none() {
            return Ok(Val::None);
        }
        Ok(
            if matches!(
                world
                    .call(&parsed, "get", Args::new([text("enabled")]))
                    .await?,
                Val::Bool(false)
            ) {
                text("none")
            } else {
                world
                    .call(&parsed, "get", Args::new([text("effort")]))
                    .await?
            },
        )
    })
}

/// `hermes_cli.moa_config:_slot_problem`
fn slot_problem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slot = locals.take("slot");
        if !(world
            .is_instance(&slot, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(text("must be an object with 'provider' and 'model'"));
        }
        let provider = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&slot, "get", Args::new([text("provider")]))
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
        let model = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world.call(&slot, "get", Args::new([text("model")])).await?;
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
            .await?;
        if !world.is_true(&provider).await? && !world.is_true(&model).await? {
            return Ok(text("provider and model are required"));
        }
        if !world.is_true(&provider).await? {
            return Ok(text("provider is required"));
        }
        if !world.is_true(&model).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("model is required (provider '");
                shown_3 += &shown(world, &provider, ' ', "").await?;
                shown_3.push_str("' has no model selected)");
                Val::from(shown_3)
            });
        }
        if equal(
            world,
            &world.call(&provider, "lower", Args::default()).await?,
            &text("moa"),
        )
        .await?
        {
            return Ok(text(
                "the Mixture of Agents provider cannot be used inside a preset (recursive MoA)",
            ));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.moa_config:_clean_slot`
fn clean_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slot = locals.take("slot");
        let include_enabled = locals.take("include_enabled");
        if !call(
            world,
            "hermes_cli.moa_config:_slot_problem",
            Args::new([slot.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::None);
        }
        let clean = {
            let new_1 = NewDict::default();
            new_1.put(
                text("provider"),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &slot, &text("provider")).await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.put(
                text("model"),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &slot, &text("model")).await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.done()
        };
        let effort = call(
            world,
            "hermes_cli.moa_config:_clean_reasoning_effort",
            Args::new([world
                .call(&slot, "get", Args::new([text("reasoning_effort")]))
                .await?]),
        )
        .await?;
        if world.is_true(&effort).await? {
            put_item(world, &clean, &text("reasoning_effort"), effort.clone()).await?;
        }
        if world.is_true(&include_enabled).await? {
            put_item(
                world,
                &clean,
                &text("enabled"),
                call(
                    world,
                    "hermes_cli.moa_config:_coerce_bool",
                    Args::new([
                        world
                            .call(&slot, "get", Args::new([text("enabled")]))
                            .await?,
                        Val::Bool(true),
                    ]),
                )
                .await?,
            )
            .await?;
        }
        Ok(clean.clone())
    })
}

/// `hermes_cli.moa_config:_reference_slots`
fn reference_slots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw_refs = locals.take("raw_refs");
        if world
            .is_instance(&raw_refs, &world.name("builtins:str")?)
            .await?
        {
            let mut done_1 = block(async {
                raw_refs = call(world, "json:loads", Args::new([raw_refs.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.look_up("json:JSONDecodeError").await?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        raw_refs = list(vec![]);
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
        }
        if !(world
            .is_instance(&raw_refs, &world.name("builtins:list")?)
            .await?)
        {
            raw_refs = if world
                .is_instance(&raw_refs, &world.name("builtins:dict")?)
                .await?
            {
                list(vec![raw_refs.clone()])
            } else {
                list(vec![])
            };
        }
        Ok(raw_refs.clone())
    })
}

/// `hermes_cli.moa_config:validate_moa_payload`
fn validate_moa_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![text("MoA config must be an object")]));
        }
        let presets_raw = world
            .call(&raw, "get", Args::new([text("presets")]))
            .await?;
        let presets = if world
            .is_instance(&presets_raw, &world.name("builtins:dict")?)
            .await?
            && world.is_true(&presets_raw).await?
        {
            presets_raw.clone()
        } else {
            {
                let new_1 = NewDict::default();
                new_1.put(
                    world
                        .look_up("hermes_cli.moa_config:DEFAULT_MOA_PRESET_NAME")
                        .await?,
                    raw.clone(),
                );
                new_1.done()
            }
        };
        let problems = list(vec![]);
        let mut each_2 = Each::of(
            world,
            &world.call(&presets, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let name = part_4;
            let preset = part_5;
            let label = {
                let first_6 = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_7 = name.clone();
                                if world.is_true(&first_7).await? {
                                    first_7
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
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("(unnamed)")
                }
            };
            if !(world
                .is_instance(&preset, &world.name("builtins:dict")?)
                .await?)
            {
                world
                    .call(
                        &problems,
                        "append",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("preset '");
                            shown_8 += &shown(world, &label, ' ', "").await?;
                            shown_8.push_str("': must be an object");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
                continue;
            }
            let mut refs = world
                .call(&preset, "get", Args::new([text("reference_models")]))
                .await?;
            if !(world
                .is_instance(&refs, &world.name("builtins:list")?)
                .await?)
            {
                refs = if world
                    .is_instance(&refs, &world.name("builtins:dict")?)
                    .await?
                {
                    list(vec![refs.clone()])
                } else {
                    list(vec![])
                };
            }
            let issues = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([refs.clone()])).await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let index = part_12;
                    let slot = part_13;
                    all_9.push(Val::tuple([
                        index.clone(),
                        call(
                            world,
                            "hermes_cli.moa_config:_slot_problem",
                            Args::new([slot.clone()]),
                        )
                        .await?,
                    ]));
                }
                all_9
            });
            world
                .call(
                    &problems,
                    "extend",
                    Args::new([list({
                        let mut all_14 = Vec::new();
                        let mut each_15 = Each::of(world, &issues).await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let [part_17, part_18] = unpack(world, &thing_16).await?;
                            let index = part_17;
                            let issue = part_18;
                            if !world.is_true(&issue).await? {
                                continue;
                            }
                            all_14.push({
                                let mut shown_19 = String::new();
                                shown_19.push_str("preset '");
                                shown_19 += &shown(world, &label, ' ', "").await?;
                                shown_19.push_str("' reference ");
                                shown_19 += &shown(
                                    world,
                                    &op(world, Op::Add, &index, &Val::Int(1)).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_19.push_str(": ");
                                shown_19 += &shown(world, &issue, ' ', "").await?;
                                Val::from(shown_19)
                            });
                        }
                        all_14
                    })]),
                )
                .await?;
            if {
                let mut found_21 = true;
                let mut each_23 = Each::of(world, &issues).await?;
                'search_22: while let Some(thing_24) = each_23.next(world).await? {
                    let [part_25, part_26] = unpack(world, &thing_24).await?;
                    let _unused = part_25;
                    let issue = part_26;
                    if !world.is_true(&issue).await? {
                        found_21 = false;
                        break 'search_22;
                    }
                }
                found_21
            } {
                world
                    .call(
                        &problems,
                        "append",
                        Args::new([{
                            let mut shown_20 = String::new();
                            shown_20.push_str("preset '");
                            shown_20 += &shown(world, &label, ' ', "").await?;
                            shown_20.push_str("': needs at least one complete reference model");
                            Val::from(shown_20)
                        }]),
                    )
                    .await?;
            }
            let agg_issue = call(
                world,
                "hermes_cli.moa_config:_slot_problem",
                Args::new([world
                    .call(&preset, "get", Args::new([text("aggregator")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&agg_issue).await? {
                world
                    .call(
                        &problems,
                        "append",
                        Args::new([{
                            let mut shown_27 = String::new();
                            shown_27.push_str("preset '");
                            shown_27 += &shown(world, &label, ' ', "").await?;
                            shown_27.push_str("' aggregator: ");
                            shown_27 += &shown(world, &agg_issue, ' ', "").await?;
                            Val::from(shown_27)
                        }]),
                    )
                    .await?;
            }
        }
        Ok(problems.clone())
    })
}

/// `hermes_cli.moa_config:_normalize_preset`
fn normalize_preset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
        {
            raw = NewDict::default().done();
        }
        let cleaned = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.moa_config:_reference_slots",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("reference_models")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let item_ = thing_3;
                    all_1.push(
                        call(
                            world,
                            "hermes_cli.moa_config:_clean_slot",
                            Args::new([item_.clone()]).with("include_enabled", Val::Bool(true)),
                        )
                        .await?,
                    );
                }
                all_1
            }))
            .await?;
        let refs = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &cleaned).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let item_ = thing_6;
                if !!item_.is_none() {
                    continue;
                }
                all_4.push(item_.clone());
            }
            all_4
        });
        let policy = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_7 = world
                                    .call(
                                        &raw,
                                        "get",
                                        Args::new([text("degraded_reference_policy")]),
                                    )
                                    .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("loud")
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
        Ok({
            let new_8 = NewDict::default();
            new_8.put(
                text("enabled"),
                call(
                    world,
                    "hermes_cli.moa_config:_coerce_bool",
                    Args::new([
                        world
                            .call(&raw, "get", Args::new([text("enabled")]))
                            .await?,
                        Val::Bool(true),
                    ]),
                )
                .await?,
            );
            new_8.put(text("reference_models"), {
                let first_9 = refs.clone();
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    call(
                        world,
                        "hermes_cli.moa_config:_default_reference_models",
                        Args::default(),
                    )
                    .await?
                }
            });
            new_8.put(text("aggregator"), {
                let first_10 = call(
                    world,
                    "hermes_cli.moa_config:_clean_slot",
                    Args::new([world
                        .call(&raw, "get", Args::new([text("aggregator")]))
                        .await?]),
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    call(
                        world,
                        "hermes_cli.moa_config:deepcopy",
                        Args::new([world
                            .look_up("hermes_cli.moa_config:DEFAULT_MOA_AGGREGATOR")
                            .await?]),
                    )
                    .await?
                }
            });
            new_8.put(
                text("reference_temperature"),
                call(
                    world,
                    "hermes_cli.moa_config:_coerce_number",
                    Args::new([
                        world
                            .call(&raw, "get", Args::new([text("reference_temperature")]))
                            .await?,
                        world.name("builtins:float")?,
                    ]),
                )
                .await?,
            );
            new_8.put(
                text("aggregator_temperature"),
                call(
                    world,
                    "hermes_cli.moa_config:_coerce_number",
                    Args::new([
                        world
                            .call(&raw, "get", Args::new([text("aggregator_temperature")]))
                            .await?,
                        world.name("builtins:float")?,
                    ]),
                )
                .await?,
            );
            new_8.put(
                text("reference_timeout"),
                call(
                    world,
                    "hermes_cli.moa_config:_coerce_reference_timeout",
                    Args::new([world
                        .call(&raw, "get", Args::new([text("reference_timeout")]))
                        .await?]),
                )
                .await?,
            );
            new_8.put(
                text("degraded_reference_policy"),
                if contains(
                    world,
                    &set(world, vec![text("loud"), text("silent")]).await?,
                    &policy,
                )
                .await?
                {
                    policy.clone()
                } else {
                    text("loud")
                },
            );
            new_8.put(
                text("fanout"),
                call(
                    world,
                    "hermes_cli.moa_config:_coerce_fanout",
                    Args::new([world.call(&raw, "get", Args::new([text("fanout")])).await?]),
                )
                .await?,
            );
            new_8.done()
        })
    })
}

/// `hermes_cli.moa_config:is_preset_field_path`
fn is_preset_field_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        if (!contains(
            world,
            &Val::tuple([Val::Int(4), Val::Int(5)]),
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
        )
        .await?)
            || (!equal(
                world,
                &item(
                    world,
                    &parts,
                    &slice(world, Val::None, Val::Int(2), Val::None).await?,
                )
                .await?,
                &list(vec![text("moa"), text("presets")]),
            )
            .await?)
            || (!contains(
                world,
                &world
                    .look_up("hermes_cli.moa_config:_FLAT_PRESET_KEYS")
                    .await?,
                &item(world, &parts, &Val::Int(3)).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(&item(world, &parts, &Val::Int(2)).await?)
            .await?)
            || (!equal(
                world,
                &item(world, &parts, &Val::Int(2)).await?,
                &world
                    .call(
                        &item(world, &parts, &Val::Int(2)).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    &Val::Int(4),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (equal(
                        world,
                        &item(world, &parts, &Val::Int(3)).await?,
                        &text("aggregator"),
                    )
                    .await?)
                        && (contains(
                            world,
                            &world
                                .look_up("hermes_cli.moa_config:_AGGREGATOR_SLOT_FIELDS")
                                .await?,
                            &item(world, &parts, &Val::Int(4)).await?,
                        )
                        .await?),
                )
            }
        })
    })
}

/// `hermes_cli.moa_config:normalize_moa_config`
fn normalize_moa_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
        {
            raw = NewDict::default().done();
        }
        let presets_raw = world
            .call(&raw, "get", Args::new([text("presets")]))
            .await?;
        let presets = NewDict::default().done();
        if world
            .is_instance(&presets_raw, &world.name("builtins:dict")?)
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &world.call(&presets_raw, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let name = part_3;
                let preset = part_4;
                let clean_name = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = name.clone();
                                if world.is_true(&first_5).await? {
                                    first_5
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
                if world.is_true(&clean_name).await? {
                    put_item(
                        world,
                        &presets,
                        &clean_name,
                        call(
                            world,
                            "hermes_cli.moa_config:_normalize_preset",
                            Args::new([preset.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
        }
        if !world.is_true(&presets).await? {
            let new_6 = call(
                world,
                "hermes_cli.moa_config:_normalize_preset",
                Args::new([raw.clone()]),
            )
            .await?;
            put_item(
                world,
                &presets,
                &world
                    .look_up("hermes_cli.moa_config:DEFAULT_MOA_PRESET_NAME")
                    .await?,
                new_6,
            )
            .await?;
        }
        let mut default_name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_7 = world
                            .call(&raw, "get", Args::new([text("default_preset")]))
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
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
        if !world.is_true(&default_name).await?
            || (!contains(world, &presets, &default_name).await?)
        {
            default_name = call(
                world,
                "builtins:next",
                Args::new([call(world, "builtins:iter", Args::new([presets.clone()])).await?]),
            )
            .await?;
        }
        let mut active_name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_8 = world
                            .call(&raw, "get", Args::new([text("active_preset")]))
                            .await?;
                        if world.is_true(&first_8).await? {
                            first_8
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
        if !contains(world, &presets, &active_name).await? {
            active_name = text("");
        }
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("default_preset"), default_name.clone());
            new_9.put(text("active_preset"), active_name.clone());
            new_9.put(text("presets"), presets.clone());
            new_9
                .all(
                    &{
                        let new_10 = NewDict::default();
                        let mut each_11 = Each::of(
                            world,
                            &world
                                .look_up("hermes_cli.moa_config:_FLAT_PRESET_KEYS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            let key = thing_12;
                            new_10.put(
                                key.clone(),
                                call(
                                    world,
                                    "hermes_cli.moa_config:deepcopy",
                                    Args::new([item(
                                        world,
                                        &item(world, &presets, &default_name).await?,
                                        &key,
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        new_10.done()
                    },
                    world,
                )
                .await?;
            new_9.put(
                text("privacy_filter"),
                call(
                    world,
                    "hermes_cli.moa_config:coerce_privacy_filter",
                    Args::new([world
                        .call(&raw, "get", Args::new([text("privacy_filter")]))
                        .await?]),
                )
                .await?,
            );
            new_9.done()
        })
    })
}

/// `hermes_cli.moa_config:resolve_moa_preset`
fn resolve_moa_preset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let name = locals.take("name");
        let cfg = call(
            world,
            "hermes_cli.moa_config:normalize_moa_config",
            Args::new([config.clone()]),
        )
        .await?;
        let preset_name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = name.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            {
                                let first_1 = world
                                    .call(&cfg, "get", Args::new([text("default_preset")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    world
                                        .look_up("hermes_cli.moa_config:DEFAULT_MOA_PRESET_NAME")
                                        .await?
                                }
                            }
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let preset = world
            .call(
                &item(world, &cfg, &text("presets")).await?,
                "get",
                Args::new([preset_name.clone()]),
            )
            .await?;
        if preset.is_none() {
            let moapresetnotfounderror =
                world.look_up("agent.errors:MoAPresetNotFoundError").await?;
            let available = {
                let first_3 = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([item(world, &cfg, &text("presets")).await?]),
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("(none)")
                }
            };
            return Err(raised(
                world,
                &world
                    .call(
                        &moapresetnotfounderror,
                        "__call__",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("MoA preset '");
                            shown_4 += &shown(world, &preset_name, ' ', "").await?;
                            shown_4.push_str("' was not found. Available presets: ");
                            shown_4 += &shown(world, &available, ' ', "").await?;
                            shown_4.push_str(". Run `hermes moa list`.");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_cli.moa_config:deepcopy",
            Args::new([preset.clone()]),
        )
        .await
    })
}

/// `hermes_cli.moa_config:skip_deep_merge`
fn skip_deep_merge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        let key = locals.take("key");
        Ok(Val::Bool(
            (equal(world, &prefix, &text("moa")).await?)
                && (equal(world, &key, &text("presets")).await?),
        ))
    })
}

/// `hermes_cli.moa_config:exact_moa_preset_name`
fn exact_moa_preset_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let text_ = locals.take("text");
        let wanted = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = text_.clone();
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
        if !world.is_true(&wanted).await? {
            return Ok(Val::None);
        }
        let preset = world
            .call(
                &item(
                    world,
                    &call(
                        world,
                        "hermes_cli.moa_config:normalize_moa_config",
                        Args::new([config.clone()]),
                    )
                    .await?,
                    &text("presets"),
                )
                .await?,
                "get",
                Args::new([wanted.clone()]),
            )
            .await?;
        Ok(
            if preset.is_none()
                || !(world
                    .is_true(
                        &world
                            .call(
                                &preset,
                                "get",
                                Args::new([text("enabled"), Val::Bool(true)]),
                            )
                            .await?,
                    )
                    .await?)
            {
                Val::None
            } else {
                wanted.clone()
            },
        )
    })
}

/// `hermes_cli.moa_config:moa_usage`
fn moa_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        Ok(text(
            "Usage: /moa <prompt>  (runs one prompt through the default MoA preset, then restores your model; pick a preset from the model picker to switch for the session)",
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.moa_config:_coerce_bool", coerce_bool),
    code!(
        "hermes_cli.moa_config:_default_reference_models",
        default_reference_models
    ),
    code!("hermes_cli.moa_config:_coerce_number", coerce_number),
    code!(
        "hermes_cli.moa_config:_coerce_reference_timeout",
        coerce_reference_timeout
    ),
    code!("hermes_cli.moa_config:_coerce_fanout", coerce_fanout),
    code!(
        "hermes_cli.moa_config:coerce_privacy_filter",
        coerce_privacy_filter
    ),
    code!(
        "hermes_cli.moa_config:_clean_reasoning_effort",
        clean_reasoning_effort
    ),
    code!("hermes_cli.moa_config:_slot_problem", slot_problem),
    code!("hermes_cli.moa_config:_clean_slot", clean_slot),
    code!("hermes_cli.moa_config:_reference_slots", reference_slots),
    code!(
        "hermes_cli.moa_config:validate_moa_payload",
        validate_moa_payload
    ),
    code!("hermes_cli.moa_config:_normalize_preset", normalize_preset),
    code!(
        "hermes_cli.moa_config:is_preset_field_path",
        is_preset_field_path
    ),
    code!(
        "hermes_cli.moa_config:normalize_moa_config",
        normalize_moa_config
    ),
    code!(
        "hermes_cli.moa_config:resolve_moa_preset",
        resolve_moa_preset
    ),
    code!("hermes_cli.moa_config:skip_deep_merge", skip_deep_merge),
    code!(
        "hermes_cli.moa_config:exact_moa_preset_name",
        exact_moa_preset_name
    ),
    code!("hermes_cli.moa_config:moa_usage", moa_usage),
];
