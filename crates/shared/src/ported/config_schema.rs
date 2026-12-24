//! `hermes_cli.config_schema` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_schema:SchemaProblem.to_config_issue`
fn schema_problem_to_config_issue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "hermes_cli.config_schema:ConfigIssue",
            Args::new([
                world.get(&this, "severity").await?,
                world.get(&this, "message").await?,
                world.get(&this, "hint").await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.config_schema:_freeze`
fn freeze(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(
                &value,
                &world.look_up("hermes_cli.config_schema:Mapping").await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.config_schema:MappingProxyType",
                Args::new([{
                    let new_1 = NewDict::default();
                    let mut each_2 =
                        Each::of(world, &world.call(&value, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let k = part_4;
                        let v = part_5;
                        new_1.put(
                            k.clone(),
                            call(
                                world,
                                "hermes_cli.config_schema:_freeze",
                                Args::new([v.clone()]),
                            )
                            .await?,
                        );
                    }
                    new_1.done()
                }]),
            )
            .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?
        {
            return call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &value).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let v = thing_8;
                        all_6.push(
                            call(
                                world,
                                "hermes_cli.config_schema:_freeze",
                                Args::new([v.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_6
                })]),
            )
            .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:tuple")?)
            .await?
        {
            return call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &value).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let v = thing_11;
                        all_9.push(
                            call(
                                world,
                                "hermes_cli.config_schema:_freeze",
                                Args::new([v.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_9
                })]),
            )
            .await;
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.config_schema:_parse_int`
fn parse_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let strict_type = locals.take("strict_type");
        if world
            .is_instance(&raw, &world.name("builtins:bool")?)
            .await?
        {
            return world.look_up("hermes_cli.config_schema:_BAD").await;
        }
        if world
            .is_instance(&raw, &world.name("builtins:int")?)
            .await?
        {
            return Ok(raw.clone());
        }
        if world.is_true(&strict_type).await? {
            return world.look_up("hermes_cli.config_schema:_BAD").await;
        }
        if world
            .is_instance(&raw, &world.name("builtins:float")?)
            .await?
        {
            return Ok(
                if world
                    .is_true(&call(world, "math:isfinite", Args::new([raw.clone()])).await?)
                    .await?
                    && world
                        .is_true(&world.call(&raw, "is_integer", Args::default()).await?)
                        .await?
                {
                    call(world, "builtins:int", Args::new([raw.clone()])).await?
                } else {
                    world.look_up("hermes_cli.config_schema:_BAD").await?
                },
            );
        }
        if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_schema:_INT_RE").await?,
                            "fullmatch",
                            Args::new([raw.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:int",
                        Args::new([world.call(&raw, "strip", Args::default()).await?]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            world.look_up("hermes_cli.config_schema:_BAD").await?,
                        ));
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
        world.look_up("hermes_cli.config_schema:_BAD").await
    })
}

/// `hermes_cli.config_schema:_parse_float`
fn parse_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if world
            .is_instance(&raw, &world.name("builtins:bool")?)
            .await?
        {
            return world.look_up("hermes_cli.config_schema:_BAD").await;
        }
        let mut val = Val::None;
        if world
            .is_instance(&raw, &world.name("builtins:int")?)
            .await?
        {
            let mut done_1 = block(async {
                val = call(world, "builtins:float", Args::new([raw.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OverflowError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            world.look_up("hermes_cli.config_schema:_BAD").await?,
                        ));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(
                if world
                    .is_true(&call(world, "math:isfinite", Args::new([val.clone()])).await?)
                    .await?
                {
                    val.clone()
                } else {
                    world.look_up("hermes_cli.config_schema:_BAD").await?
                },
            );
        }
        if world
            .is_instance(&raw, &world.name("builtins:float")?)
            .await?
        {
            return Ok(
                if world
                    .is_true(&call(world, "math:isfinite", Args::new([raw.clone()])).await?)
                    .await?
                {
                    raw.clone()
                } else {
                    world.look_up("hermes_cli.config_schema:_BAD").await?
                },
            );
        }
        if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
        {
            let mut done_3 = block(async {
                val = call(
                    world,
                    "builtins:float",
                    Args::new([world.call(&raw, "strip", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(
                            world.look_up("hermes_cli.config_schema:_BAD").await?,
                        ));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(
                if world
                    .is_true(&call(world, "math:isfinite", Args::new([val.clone()])).await?)
                    .await?
                {
                    val.clone()
                } else {
                    world.look_up("hermes_cli.config_schema:_BAD").await?
                },
            );
        }
        world.look_up("hermes_cli.config_schema:_BAD").await
    })
}

/// `hermes_cli.config_schema:_parse_bool`
fn parse_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if world
            .is_instance(&raw, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(raw.clone());
        }
        if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
        {
            let word = world
                .call(
                    &world
                        .look_up("hermes_cli.config_schema:_BOOL_WORDS")
                        .await?,
                    "get",
                    Args::new([world
                        .call(
                            &world.call(&raw, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            return Ok(if word.is_none() {
                world.look_up("hermes_cli.config_schema:_BAD").await?
            } else {
                word.clone()
            });
        }
        if world
            .is_instance(&raw, &world.name("builtins:int")?)
            .await?
            && (contains(world, &Val::tuple([Val::Int(0), Val::Int(1)]), &raw).await?)
        {
            return call(world, "builtins:bool", Args::new([raw.clone()])).await;
        }
        world.look_up("hermes_cli.config_schema:_BAD").await
    })
}

/// `hermes_cli.config_schema:_parse_kind`
fn parse_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let raw = locals.take("raw");
        let strict_type = locals.take("strict_type");
        if is_same(
            &kind,
            &world
                .get(
                    &world.look_up("hermes_cli.config_schema:FieldKind").await?,
                    "STR",
                )
                .await?,
        ) {
            if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
            {
                return Ok(raw.clone());
            }
            if world.is_true(&strict_type).await? {
                return world.look_up("hermes_cli.config_schema:_BAD").await;
            }
            if world
                .is_instance(&raw, &world.name("builtins:bool")?)
                .await?
            {
                return Ok(if world.is_true(&raw).await? {
                    text("true")
                } else {
                    text("false")
                });
            }
            if world
                .is_instance(&raw, &world.name("builtins:int")?)
                .await?
            {
                return call(world, "builtins:str", Args::new([raw.clone()])).await;
            }
            if world
                .is_instance(&raw, &world.name("builtins:float")?)
                .await?
                && world
                    .is_true(&call(world, "math:isfinite", Args::new([raw.clone()])).await?)
                    .await?
            {
                return call(world, "builtins:str", Args::new([raw.clone()])).await;
            }
            return world.look_up("hermes_cli.config_schema:_BAD").await;
        }
        if is_same(
            &kind,
            &world
                .get(
                    &world.look_up("hermes_cli.config_schema:FieldKind").await?,
                    "INT",
                )
                .await?,
        ) {
            return call(
                world,
                "hermes_cli.config_schema:_parse_int",
                Args::new([raw.clone()]).with("strict_type", strict_type.clone()),
            )
            .await;
        }
        if is_same(
            &kind,
            &world
                .get(
                    &world.look_up("hermes_cli.config_schema:FieldKind").await?,
                    "FLOAT",
                )
                .await?,
        ) {
            return call(
                world,
                "hermes_cli.config_schema:_parse_float",
                Args::new([raw.clone()]),
            )
            .await;
        }
        if is_same(
            &kind,
            &world
                .get(
                    &world.look_up("hermes_cli.config_schema:FieldKind").await?,
                    "BOOL",
                )
                .await?,
        ) {
            return call(
                world,
                "hermes_cli.config_schema:_parse_bool",
                Args::new([raw.clone()]),
            )
            .await;
        }
        if is_same(
            &kind,
            &world
                .get(
                    &world.look_up("hermes_cli.config_schema:FieldKind").await?,
                    "LIST",
                )
                .await?,
        ) {
            return Ok(
                if world
                    .is_instance(
                        &raw,
                        &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                    )
                    .await?
                {
                    call(
                        world,
                        "hermes_cli.config_schema:_freeze",
                        Args::new([raw.clone()]),
                    )
                    .await?
                } else {
                    world.look_up("hermes_cli.config_schema:_BAD").await?
                },
            );
        }
        Ok(
            if world
                .is_instance(
                    &raw,
                    &world.look_up("hermes_cli.config_schema:Mapping").await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.config_schema:_freeze",
                    Args::new([raw.clone()]),
                )
                .await?
            } else {
                world.look_up("hermes_cli.config_schema:_BAD").await?
            },
        )
    })
}

/// `hermes_cli.config_schema:_fallback_for`
fn fallback_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spec = locals.take("spec");
        let mut val = Val::None;
        if is_same(
            &world.get(&spec, "invalid_value").await?,
            &world
                .look_up("hermes_cli.config_schema:_USE_DEFAULT")
                .await?,
        ) {
            val = call(
                world,
                "hermes_cli.config_schema:_freeze",
                Args::new([call(
                    world,
                    "copy:deepcopy",
                    Args::new([world.get(&spec, "default").await?]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::tuple([val.clone(), {
                let mut shown_1 = String::new();
                shown_1.push_str("using default ");
                shown_1 += &shown(world, &world.get(&spec, "default").await?, 'r', "").await?;
                Val::from(shown_1)
            }]));
        }
        val = call(
            world,
            "hermes_cli.config_schema:_freeze",
            Args::new([call(
                world,
                "copy:deepcopy",
                Args::new([world.get(&spec, "invalid_value").await?]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::tuple([
            val.clone(),
            if val.is_none() {
                text("disabling")
            } else {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("using ");
                    shown_2 += &shown(world, &val, 'r', "").await?;
                    Val::from(shown_2)
                }
            },
        ]))
    })
}

/// `hermes_cli.config_schema:_parse_field_value`
fn parse_field_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let section_path = locals.take("section_path");
        let spec = locals.take("spec");
        let raw = locals.take("raw");
        let problems = locals.take("problems");
        if is_same(
            &raw,
            &world.look_up("hermes_cli.config_schema:_MISSING").await?,
        ) {
            return call(
                world,
                "hermes_cli.config_schema:_freeze",
                Args::new([call(
                    world,
                    "copy:deepcopy",
                    Args::new([world.get(&spec, "default").await?]),
                )
                .await?]),
            )
            .await;
        }
        if raw.is_none() {
            if world.is_true(&world.get(&spec, "nullable").await?).await? {
                return Ok(Val::None);
            }
            return call(
                world,
                "hermes_cli.config_schema:_freeze",
                Args::new([call(
                    world,
                    "copy:deepcopy",
                    Args::new([world.get(&spec, "default").await?]),
                )
                .await?]),
            )
            .await;
        }
        if world
            .is_true(&world.get(&spec, "false_as_none").await?)
            .await?
            && matches!(raw.clone(), Val::Bool(false))
        {
            return Ok(Val::None);
        }
        let mut parsed = call(
            world,
            "hermes_cli.config_schema:_parse_kind",
            Args::new([world.get(&spec, "kind").await?, raw.clone()])
                .with("strict_type", world.get(&spec, "strict_type").await?),
        )
        .await?;
        let mut dotted = Val::None;
        let mut fallback = Val::None;
        let mut action = Val::None;
        if is_same(
            &parsed,
            &world.look_up("hermes_cli.config_schema:_BAD").await?,
        ) {
            dotted = world
                .call(
                    &text("."),
                    "join",
                    Args::new([Val::tuple({
                        let mut all_1 = Vec::new();
                        all_1.extend(world.items(&section_path).await?);
                        all_1.push(world.get(&spec, "name").await?);
                        all_1
                    })]),
                )
                .await?;
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.config_schema:_fallback_for",
                    Args::new([spec.clone()]),
                )
                .await?,
            )
            .await?;
            fallback = part_2;
            action = part_3;
            world
                .call(
                    &problems,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.config_schema:SchemaProblem",
                        Args::default()
                            .with("path", dotted.clone())
                            .with("expected", world.get(&spec, "kind.value").await?)
                            .with(
                                "found",
                                call(
                                    world,
                                    "hermes_cli.config_schema:_freeze",
                                    Args::new([raw.clone()]),
                                )
                                .await?,
                            )
                            .with("message", {
                                let mut shown_4 = String::new();
                                shown_4 += &shown(world, &dotted, ' ', "").await?;
                                shown_4.push_str(" should be ");
                                shown_4 +=
                                    &shown(world, &world.get(&spec, "kind.value").await?, ' ', "")
                                        .await?;
                                shown_4.push_str(", got ");
                                shown_4 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(world, "builtins:type", Args::new([raw.clone()]))
                                                .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4.push_str(" (");
                                shown_4 += &shown(world, &raw, 'r', "").await?;
                                shown_4.push_str("); ");
                                shown_4 += &shown(world, &action, ' ', "").await?;
                                Val::from(shown_4)
                            })
                            .with("hint", {
                                let first_6 = world.get(&spec, "hint").await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    {
                                        let mut shown_5 = String::new();
                                        shown_5.push_str("Set ");
                                        shown_5 += &shown(world, &dotted, ' ', "").await?;
                                        shown_5.push_str(" to a valid ");
                                        shown_5 += &shown(
                                            world,
                                            &world.get(&spec, "kind.value").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_5.push_str(" value in config.yaml");
                                        Val::from(shown_5)
                                    }
                                }
                            }),
                    )
                    .await?]),
                )
                .await?;
            return Ok(fallback.clone());
        }
        if !world.get(&spec, "choices").await?.is_none() {
            let normalized = if world
                .is_instance(&parsed, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world.call(&parsed, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                Val::None
            };
            if !contains(world, &world.get(&spec, "choices").await?, &normalized).await? {
                dotted = world
                    .call(
                        &text("."),
                        "join",
                        Args::new([Val::tuple({
                            let mut all_7 = Vec::new();
                            all_7.extend(world.items(&section_path).await?);
                            all_7.push(world.get(&spec, "name").await?);
                            all_7
                        })]),
                    )
                    .await?;
                let allowed = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([call(
                            world,
                            "builtins:sorted",
                            Args::new([world.get(&spec, "choices").await?]),
                        )
                        .await?]),
                    )
                    .await?;
                let [part_8, part_9] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_schema:_fallback_for",
                        Args::new([spec.clone()]),
                    )
                    .await?,
                )
                .await?;
                fallback = part_8;
                action = part_9;
                world
                    .call(
                        &problems,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.config_schema:SchemaProblem",
                            Args::default()
                                .with("path", dotted.clone())
                                .with("expected", {
                                    let mut shown_10 = String::new();
                                    shown_10.push_str("one of (");
                                    shown_10 += &shown(world, &allowed, ' ', "").await?;
                                    shown_10.push_str(")");
                                    Val::from(shown_10)
                                })
                                .with(
                                    "found",
                                    call(
                                        world,
                                        "hermes_cli.config_schema:_freeze",
                                        Args::new([raw.clone()]),
                                    )
                                    .await?,
                                )
                                .with("message", {
                                    let mut shown_11 = String::new();
                                    shown_11 += &shown(world, &dotted, ' ', "").await?;
                                    shown_11.push_str(" must be one of (");
                                    shown_11 += &shown(world, &allowed, ' ', "").await?;
                                    shown_11.push_str("), got ");
                                    shown_11 += &shown(world, &raw, 'r', "").await?;
                                    shown_11.push_str("; ");
                                    shown_11 += &shown(world, &action, ' ', "").await?;
                                    Val::from(shown_11)
                                })
                                .with("hint", {
                                    let first_13 = world.get(&spec, "hint").await?;
                                    if world.is_true(&first_13).await? {
                                        first_13
                                    } else {
                                        {
                                            let mut shown_12 = String::new();
                                            shown_12.push_str("Set ");
                                            shown_12 += &shown(world, &dotted, ' ', "").await?;
                                            shown_12.push_str(" to one of: ");
                                            shown_12 += &shown(world, &allowed, ' ', "").await?;
                                            Val::from(shown_12)
                                        }
                                    }
                                }),
                        )
                        .await?]),
                    )
                    .await?;
                return Ok(fallback.clone());
            }
            parsed = normalized.clone();
        }
        if world
            .is_instance(
                &parsed,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            )
            .await?
            && !(world
                .is_instance(&parsed, &world.name("builtins:bool")?)
                .await?)
        {
            if (!world.get(&spec, "min_value").await?.is_none())
                && (ordered(
                    world,
                    &parsed,
                    &world.get(&spec, "min_value").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                dotted = world
                    .call(
                        &text("."),
                        "join",
                        Args::new([Val::tuple({
                            let mut all_14 = Vec::new();
                            all_14.extend(world.items(&section_path).await?);
                            all_14.push(world.get(&spec, "name").await?);
                            all_14
                        })]),
                    )
                    .await?;
                let [part_15, part_16] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_schema:_fallback_for",
                        Args::new([spec.clone()]),
                    )
                    .await?,
                )
                .await?;
                fallback = part_15;
                action = part_16;
                world
                    .call(
                        &problems,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.config_schema:SchemaProblem",
                            Args::default()
                                .with("path", dotted.clone())
                                .with("expected", {
                                    let mut shown_17 = String::new();
                                    shown_17.push_str(">= ");
                                    shown_17 += &shown(
                                        world,
                                        &world.get(&spec, "min_value").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_17)
                                })
                                .with(
                                    "found",
                                    call(
                                        world,
                                        "hermes_cli.config_schema:_freeze",
                                        Args::new([raw.clone()]),
                                    )
                                    .await?,
                                )
                                .with("message", {
                                    let mut shown_18 = String::new();
                                    shown_18 += &shown(world, &dotted, ' ', "").await?;
                                    shown_18.push_str(" must be >= ");
                                    shown_18 += &shown(
                                        world,
                                        &world.get(&spec, "min_value").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_18.push_str(", got ");
                                    shown_18 += &shown(world, &raw, 'r', "").await?;
                                    shown_18.push_str("; ");
                                    shown_18 += &shown(world, &action, ' ', "").await?;
                                    Val::from(shown_18)
                                })
                                .with("hint", {
                                    let first_20 = world.get(&spec, "hint").await?;
                                    if world.is_true(&first_20).await? {
                                        first_20
                                    } else {
                                        {
                                            let mut shown_19 = String::new();
                                            shown_19.push_str("Set ");
                                            shown_19 += &shown(world, &dotted, ' ', "").await?;
                                            shown_19.push_str(" to a number >= ");
                                            shown_19 += &shown(
                                                world,
                                                &world.get(&spec, "min_value").await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            Val::from(shown_19)
                                        }
                                    }
                                }),
                        )
                        .await?]),
                    )
                    .await?;
                return Ok(fallback.clone());
            }
            if (!world.get(&spec, "max_value").await?.is_none())
                && (ordered(
                    world,
                    &parsed,
                    &world.get(&spec, "max_value").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                dotted = world
                    .call(
                        &text("."),
                        "join",
                        Args::new([Val::tuple({
                            let mut all_21 = Vec::new();
                            all_21.extend(world.items(&section_path).await?);
                            all_21.push(world.get(&spec, "name").await?);
                            all_21
                        })]),
                    )
                    .await?;
                let [part_22, part_23] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_schema:_fallback_for",
                        Args::new([spec.clone()]),
                    )
                    .await?,
                )
                .await?;
                fallback = part_22;
                action = part_23;
                world
                    .call(
                        &problems,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.config_schema:SchemaProblem",
                            Args::default()
                                .with("path", dotted.clone())
                                .with("expected", {
                                    let mut shown_24 = String::new();
                                    shown_24.push_str("<= ");
                                    shown_24 += &shown(
                                        world,
                                        &world.get(&spec, "max_value").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_24)
                                })
                                .with(
                                    "found",
                                    call(
                                        world,
                                        "hermes_cli.config_schema:_freeze",
                                        Args::new([raw.clone()]),
                                    )
                                    .await?,
                                )
                                .with("message", {
                                    let mut shown_25 = String::new();
                                    shown_25 += &shown(world, &dotted, ' ', "").await?;
                                    shown_25.push_str(" must be <= ");
                                    shown_25 += &shown(
                                        world,
                                        &world.get(&spec, "max_value").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_25.push_str(", got ");
                                    shown_25 += &shown(world, &raw, 'r', "").await?;
                                    shown_25.push_str("; ");
                                    shown_25 += &shown(world, &action, ' ', "").await?;
                                    Val::from(shown_25)
                                })
                                .with("hint", {
                                    let first_27 = world.get(&spec, "hint").await?;
                                    if world.is_true(&first_27).await? {
                                        first_27
                                    } else {
                                        {
                                            let mut shown_26 = String::new();
                                            shown_26.push_str("Set ");
                                            shown_26 += &shown(world, &dotted, ' ', "").await?;
                                            shown_26.push_str(" to a number <= ");
                                            shown_26 += &shown(
                                                world,
                                                &world.get(&spec, "max_value").await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            Val::from(shown_26)
                                        }
                                    }
                                }),
                        )
                        .await?]),
                    )
                    .await?;
                return Ok(fallback.clone());
            }
        }
        Ok(parsed.clone())
    })
}

/// `hermes_cli.config_schema:SectionSchema.__init_subclass__`
fn section_schema_init_subclass(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.config_schema:SectionSchema"),
                        cls.clone(),
                    ]),
                )
                .await?,
                "__init_subclass__",
                Args::default().all_named(&kwargs, world).await?,
            )
            .await?;
        if world
            .is_true(&world.get(&cls, "SECTION_PATH").await?)
            .await?
        {
            if (contains(
                world,
                &world
                    .look_up("hermes_cli.config_schema:_REGISTERED_SECTIONS")
                    .await?,
                &world.get(&cls, "SECTION_PATH").await?,
            )
            .await?)
                && (!is_same(
                    &item(
                        world,
                        &world
                            .look_up("hermes_cli.config_schema:_REGISTERED_SECTIONS")
                            .await?,
                        &world.get(&cls, "SECTION_PATH").await?,
                    )
                    .await?,
                    &cls,
                ))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("Duplicate SectionSchema registration for ");
                            shown_1 +=
                                &shown(world, &world.get(&cls, "SECTION_PATH").await?, 'r', "")
                                    .await?;
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let new_2 = cls.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.config_schema:_REGISTERED_SECTIONS")
                    .await?,
                &world.get(&cls, "SECTION_PATH").await?,
                new_2,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_schema:SectionSchema.__setattr__`
fn section_schema_setattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        return Err(raised(
            world,
            &call(
                world,
                "builtins:AttributeError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" is an immutable config section view");
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.config_schema:SectionSchema.__delattr__`
fn section_schema_delattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        return Err(raised(
            world,
            &call(
                world,
                "builtins:AttributeError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" is an immutable config section view");
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.config_schema:SectionSchema.defaults`
fn section_schema_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &world.get(&cls, "FIELDS").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let spec = thing_3;
                new_1.put(
                    world.get(&spec, "name").await?,
                    call(
                        world,
                        "copy:deepcopy",
                        Args::new([world.get(&spec, "default").await?]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.config_schema:SectionSchema.parse`
fn section_schema_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let mapping = locals.take("mapping");
        let view = call(world, "builtins:object.__new__", Args::new([cls.clone()])).await?;
        let problems = list(vec![]);
        let mut source = Val::None;
        if mapping.is_none() {
            source = NewDict::default().done();
        } else if world
            .is_instance(
                &mapping,
                &world.look_up("hermes_cli.config_schema:Mapping").await?,
            )
            .await?
        {
            source = mapping.clone();
        } else {
            let dotted = world
                .call(
                    &text("."),
                    "join",
                    Args::new([world.get(&cls, "SECTION_PATH").await?]),
                )
                .await?;
            world
                .call(
                    &problems,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.config_schema:SchemaProblem",
                        Args::default()
                            .with("path", dotted.clone())
                            .with("expected", text("mapping"))
                            .with(
                                "found",
                                call(
                                    world,
                                    "hermes_cli.config_schema:_freeze",
                                    Args::new([mapping.clone()]),
                                )
                                .await?,
                            )
                            .with("message", {
                                let mut shown_1 = String::new();
                                shown_1 += &shown(world, &dotted, ' ', "").await?;
                                shown_1.push_str(" should be a YAML mapping, got ");
                                shown_1 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "builtins:type",
                                                Args::new([mapping.clone()]),
                                            )
                                            .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_1.push_str("; using defaults");
                                Val::from(shown_1)
                            })
                            .with("hint", {
                                let mut shown_2 = String::new();
                                shown_2.push_str("Replace ");
                                shown_2 += &shown(world, &dotted, ' ', "").await?;
                                shown_2.push_str(" in config.yaml with a YAML mapping");
                                Val::from(shown_2)
                            }),
                    )
                    .await?]),
                )
                .await?;
            source = NewDict::default().done();
        }
        let known_names = call(world, "builtins:set", Args::default()).await?;
        let mut each_3 = Each::of(world, &world.get(&cls, "FIELDS").await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let spec = thing_4;
            world
                .call(
                    &known_names,
                    "add",
                    Args::new([world.get(&spec, "name").await?]),
                )
                .await?;
            let raw = world
                .call(
                    &source,
                    "get",
                    Args::new([
                        world.get(&spec, "name").await?,
                        world.look_up("hermes_cli.config_schema:_MISSING").await?,
                    ]),
                )
                .await?;
            let parsed = call(
                world,
                "hermes_cli.config_schema:_parse_field_value",
                Args::new([
                    world.get(&cls, "SECTION_PATH").await?,
                    spec.clone(),
                    raw.clone(),
                    problems.clone(),
                ]),
            )
            .await?;
            call(
                world,
                "builtins:object.__setattr__",
                Args::new([
                    view.clone(),
                    world.get(&spec, "name").await?,
                    parsed.clone(),
                ]),
            )
            .await?;
        }
        let unknown = {
            let new_5 = NewDict::default();
            let mut each_6 =
                Each::of(world, &world.call(&source, "items", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let k = part_8;
                let v = part_9;
                if !(!contains(world, &known_names, &k).await?) {
                    continue;
                }
                new_5.put(
                    k.clone(),
                    call(
                        world,
                        "hermes_cli.config_schema:_freeze",
                        Args::new([v.clone()]),
                    )
                    .await?,
                );
            }
            new_5.done()
        };
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([
                view.clone(),
                text("unknown"),
                call(
                    world,
                    "hermes_cli.config_schema:MappingProxyType",
                    Args::new([unknown.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([
                view.clone(),
                text("problems"),
                call(world, "builtins:tuple", Args::new([problems.clone()])).await?,
            ]),
        )
        .await?;
        Ok(view.clone())
    })
}

/// `hermes_cli.config_schema:SectionSchema.from_config`
fn section_schema_from_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let config = locals.take("config");
        if config.is_none()
            || !(world
                .is_instance(
                    &config,
                    &world.look_up("hermes_cli.config_schema:Mapping").await?,
                )
                .await?)
        {
            return world.call(&cls, "parse", Args::new([Val::None])).await;
        }
        let mut node = config.clone();
        let mut each_1 = Each::of(world, &world.get(&cls, "SECTION_PATH").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let segment = thing_2;
            if !(world
                .is_instance(
                    &node,
                    &world.look_up("hermes_cli.config_schema:Mapping").await?,
                )
                .await?)
            {
                return world.call(&cls, "parse", Args::new([Val::None])).await;
            }
            node = world
                .call(&node, "get", Args::new([segment.clone()]))
                .await?;
        }
        world.call(&cls, "parse", Args::new([node.clone()])).await
    })
}

/// `hermes_cli.config_schema:SectionSchema.__eq__`
fn section_schema_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        if !is_same(
            &call(world, "builtins:type", Args::new([other.clone()])).await?,
            &call(world, "builtins:type", Args::new([this.clone()])).await?,
        ) {
            return Ok(world.name("builtins:NotImplemented")?);
        }
        Ok({
            let first_1 = Val::Bool({
                let mut found_2 = true;
                let mut each_4 = Each::of(world, &world.get(&this, "FIELDS").await?).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let spec = thing_5;
                    if !(equal(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), world.get(&spec, "name").await?]),
                        )
                        .await?,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([other.clone(), world.get(&spec, "name").await?]),
                        )
                        .await?,
                    )
                    .await?)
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
                            "builtins:dict",
                            Args::new([world.get(&this, "unknown").await?]),
                        )
                        .await?,
                        &call(
                            world,
                            "builtins:dict",
                            Args::new([world.get(&other, "unknown").await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.config_schema:SectionSchema.__repr__`
fn section_schema_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let parts = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &world.get(&this, "FIELDS").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let spec = thing_3;
                        all_1.push({
                            let mut shown_4 = String::new();
                            shown_4 +=
                                &shown(world, &world.get(&spec, "name").await?, ' ', "").await?;
                            shown_4.push_str("=");
                            shown_4 += &shown(
                                world,
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([this.clone(), world.get(&spec, "name").await?]),
                                )
                                .await?,
                                'r',
                                "",
                            )
                            .await?;
                            Val::from(shown_4)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
        Ok({
            let mut shown_5 = String::new();
            shown_5 += &shown(
                world,
                &world
                    .get(
                        &call(world, "builtins:type", Args::new([this.clone()])).await?,
                        "__name__",
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("(");
            shown_5 += &shown(world, &parts, ' ', "").await?;
            shown_5.push_str(")");
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.config_schema:validate_registered_sections`
fn validate_registered_sections(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let issues = list(vec![]);
        let mut problem = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.config_schema:_REGISTERED_SECTIONS")
                        .await?,
                    "values",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let schema_cls = thing_2;
            let view = world
                .call(&schema_cls, "from_config", Args::new([config.clone()]))
                .await?;
            let mut each_3 = Each::of(world, &world.get(&view, "problems").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                problem = thing_4;
                world
                    .call(
                        &issues,
                        "append",
                        Args::new([world
                            .call(&problem, "to_config_issue", Args::default())
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(issues.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_schema:SchemaProblem.to_config_issue",
        schema_problem_to_config_issue
    ),
    code!("hermes_cli.config_schema:_freeze", freeze),
    code!("hermes_cli.config_schema:_parse_int", parse_int),
    code!("hermes_cli.config_schema:_parse_float", parse_float),
    code!("hermes_cli.config_schema:_parse_bool", parse_bool),
    code!("hermes_cli.config_schema:_parse_kind", parse_kind),
    code!("hermes_cli.config_schema:_fallback_for", fallback_for),
    code!(
        "hermes_cli.config_schema:_parse_field_value",
        parse_field_value
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.__init_subclass__",
        section_schema_init_subclass
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.__setattr__",
        section_schema_setattr
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.__delattr__",
        section_schema_delattr
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.defaults",
        section_schema_defaults
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.parse",
        section_schema_parse
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.from_config",
        section_schema_from_config
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.__eq__",
        section_schema_eq
    ),
    code!(
        "hermes_cli.config_schema:SectionSchema.__repr__",
        section_schema_repr
    ),
    code!(
        "hermes_cli.config_schema:validate_registered_sections",
        validate_registered_sections
    ),
];
