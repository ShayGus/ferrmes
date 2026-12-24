//! `hermes_cli.observability.shared_metrics_contract` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_contract:_bundled_memory_providers`
fn bundled_memory_providers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_bundled_plugins_dir = world
            .look_up("hermes_cli.plugins:get_bundled_plugins_dir")
            .await?;
        let root = op(
            world,
            Op::Div,
            &world
                .call(&get_bundled_plugins_dir, "__call__", Args::default())
                .await?,
            &text("memory"),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 =
                            Each::of(world, &world.call(&root, "iterdir", Args::default()).await?)
                                .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            if !(world
                                .is_true(
                                    &world
                                        .call(
                                            &op(world, Op::Div, &p, &text("__init__.py")).await?,
                                            "is_file",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_2.push(world.get(&p, "name").await?);
                        }
                        all_2
                    })]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_CatalogValues.__init__`
fn catalog_values_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let loaders = locals.take("loaders");
        let extra = locals.take("extra");
        let [part_1, part_2] = unpack(world, &Val::tuple([loaders.clone(), extra.clone()])).await?;
        world.set(&this, "loaders", part_1).await?;
        world.set(&this, "extra", part_2).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_CatalogValues.values`
fn catalog_values_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let catalog = world
            .look_up("hermes_cli.observability.shared_metrics_catalog")
            .await?;
        world
            .call(
                &world.get(&this, "extra").await?,
                "union",
                Args::default()
                    .all(
                        &world
                            .iterator(&list({
                                let mut all_1 = Vec::new();
                                let mut each_2 =
                                    Each::of(world, &world.get(&this, "loaders").await?).await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let name = thing_3;
                                    all_1.push(
                                        world
                                            .call(
                                                &catalog,
                                                "_safe",
                                                Args::new([call(
                                                    world,
                                                    "builtins:getattr",
                                                    Args::new([catalog.clone(), name.clone()]),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                    );
                                }
                                all_1
                            }))
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_CatalogValues.__contains__`
fn catalog_values_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        Ok(Val::Bool(
            (contains(world, &world.get(&this, "extra").await?, &value).await?)
                || (contains(
                    world,
                    &world.call(&this, "values", Args::default()).await?,
                    &value,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_gateway_adapter_platforms`
fn gateway_adapter_platforms(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = world.look_up("gateway.config:Platform").await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &platform).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let member = thing_3;
                    all_1.push(world.get(&member, "value").await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_AdapterPlatforms.values`
fn adapter_platforms_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(world, Op::Or, &world.call(&call(world, "builtins:super", Args::new([world.class_value("hermes_cli.observability.shared_metrics_contract:_AdapterPlatforms"), this.clone()])).await?, "values", Args::default()).await?, &call(world, "hermes_cli.observability.shared_metrics_contract:_gateway_adapter_platforms", Args::default()).await?).await
    })
}

/// `hermes_cli.observability.shared_metrics_contract:update_duration_bucket`
fn update_duration_bucket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let duration_ms = locals.take("duration_ms");
        let value = {
            let first_1 = call(
                world,
                "hermes_cli.observability.shared_metrics_contract:_non_negative_number",
                Args::new([duration_ms.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        };
        call(world, "hermes_cli.observability.shared_metrics_contract:_bucket", Args::new([value.clone(), world.look_up("hermes_cli.observability.shared_metrics_contract:_UPDATE_DURATION_THRESHOLDS").await?, text("gte_15m")])).await
    })
}

/// `hermes_cli.observability.shared_metrics_contract:version_age_bucket`
fn version_age_bucket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let age_ms = locals.take("age_ms");
        let value = call(
            world,
            "hermes_cli.observability.shared_metrics_contract:_non_negative_number",
            Args::new([age_ms.clone()]),
        )
        .await?;
        Ok(if value.is_none() {
            text("unknown")
        } else {
            call(world, "hermes_cli.observability.shared_metrics_contract:_bucket", Args::new([value.clone(), world.look_up("hermes_cli.observability.shared_metrics_contract:_VERSION_AGE_THRESHOLDS").await?, text("gte_90d")])).await?
        })
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_fuzzy_match_strategies`
fn fuzzy_match_strategies(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let strategies = world
            .look_up("tools.builtin.files.fuzzy:STRATEGIES")
            .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &strategies).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let name = part_4;
                    let _fn_ = part_5;
                    all_1.push(name.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_contract:client_resource_is_valid`
fn client_resource_is_valid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resource = locals.take("resource");
        if !(world
            .is_instance(&resource, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:set", Args::new([resource.clone()])).await?,
                &world
                    .look_up(
                        "hermes_cli.observability.shared_metrics_contract:CLIENT_RESOURCE_KEYS",
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let version = world
            .call(&resource, "get", Args::new([text("hermes_version")]))
            .await?;
        Ok({
            let first_7 = Val::Bool(
                world
                    .is_instance(&version, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_7).await? {
                {
                    let first_3 = Val::Bool('compare: {
                        let side_6 = Val::Int(0);
                        let side_4 =
                            call(world, "builtins:len", Args::new([version.clone()])).await?;
                        if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_lt).await?) {
                            break 'compare false;
                        }
                        let side_5 = Val::Int(64);
                        if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    });
                    if world.is_true(&first_3).await? {
                        {
                            let first_2 = Val::Bool(contains(world, &world.look_up("hermes_cli.observability.shared_metrics_contract:CLIENT_OS_FAMILIES").await?, &world.call(&resource, "get", Args::new([text("os_family")])).await?).await?);
                            if world.is_true(&first_2).await? {
                                {
                                    let first_1 = Val::Bool(contains(world, &world.look_up("hermes_cli.observability.shared_metrics_contract:CLIENT_ARCHITECTURES").await?, &world.call(&resource, "get", Args::new([text("architecture")])).await?).await?);
                                    if world.is_true(&first_1).await? {
                                        Val::Bool(contains(world, &world.look_up("hermes_cli.observability.shared_metrics_contract:CLIENT_INSTALL_METHODS").await?, &world.call(&resource, "get", Args::new([text("install_method")])).await?).await?)
                                    } else {
                                        first_1
                                    }
                                }
                            } else {
                                first_2
                            }
                        }
                    } else {
                        first_3
                    }
                }
            } else {
                first_7
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_contract:counter_dimensions_are_valid`
fn counter_dimensions_are_valid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let fields = call(world, "builtins:frozenset", Args::new([dimensions.clone()])).await?;
        if (!equal(world, &fields, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_contract:_METRIC_FIELDS").await?, "get", Args::new([metric_name.clone()])).await?).await?) && (!contains(world, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_contract:_LEGACY_METRIC_FIELDS").await?, "get", Args::new([metric_name.clone(), Val::tuple([])])).await?, &fields).await?) {
return Ok(Val::Bool(false));
}
        let identifiers = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_contract:_IDENTIFIER_FIELDS")
                    .await?,
                "get",
                Args::new([metric_name.clone(), NewDict::default().done()]),
            )
            .await?;
        let contract = item(
            world,
            &world
                .look_up(
                    "hermes_cli.observability.shared_metrics_contract:_COUNTER_DIMENSION_VALUES",
                )
                .await?,
            &metric_name,
        )
        .await?;
        let mut value = Val::None;
        Ok({
            let first_1 = Val::Bool({
                let mut found_2 = true;
                let mut each_4 = Each::of(world, &fields).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let field = thing_5;
                    if !(world.is_instance(&{ value = item(world, &dimensions, &field).await?; value.clone() }, &world.name("builtins:str")?).await? && world.is_true(&if contains(world, &identifiers, &field).await? { Val::Bool(equal(world, &value, &call(world, "hermes_cli.observability.shared_metrics_contract:_metric_identifier", Args::new([value.clone()]).with("max_length", item(world, &identifiers, &field).await?)).await?).await?) } else { Val::Bool(contains(world, &item(world, &contract, &field).await?, &value).await?) }).await?) {
found_2 = false;
break 'search_3;
}
                }
                found_2
            });
            if world.is_true(&first_1).await? {
                call(world, "hermes_cli.observability.shared_metrics_contract:_extension_install_fields_agree", Args::new([metric_name.clone(), dimensions.clone()])).await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_extension_install_fields_agree`
fn extension_install_fields_agree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        if (!equal(
            world,
            &metric_name,
            &world
                .look_up(
                    "hermes_cli.observability.shared_metrics_contract:EXTENSION_INSTALL_METRIC",
                )
                .await?,
        )
        .await?)
            || (!contains(world, &dimensions, &text("failure_class")).await?)
        {
            return Ok(Val::Bool(true));
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &dimensions, &text("kind")).await?,
                item(world, &dimensions, &text("failure_class")).await?,
            ]),
        )
        .await?;
        let kind = part_1;
        let failure_class = part_2;
        Ok({
            let first_4 = Val::Bool(contains(world, &item(world, &world.look_up("hermes_cli.observability.shared_metrics_contract:EXTENSION_KIND_FAILURE_CLASSES").await?, &kind).await?, &failure_class).await?);
            if world.is_true(&first_4).await? {
                {
                    let first_3 = Val::Bool(
                        equal(
                            world,
                            &Val::Bool(equal(world, &failure_class, &text("none")).await?),
                            &Val::Bool(
                                equal(
                                    world,
                                    &item(world, &dimensions, &text("outcome")).await?,
                                    &text("success"),
                                )
                                .await?,
                            ),
                        )
                        .await?,
                    );
                    if world.is_true(&first_3).await? {
                        Val::Bool(
                            (equal(world, &kind, &text("skill")).await?)
                                || (equal(
                                    world,
                                    &item(world, &dimensions, &text("registry")).await?,
                                    &text("none"),
                                )
                                .await?),
                        )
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

/// `hermes_cli.observability.shared_metrics_contract:adapter_platform`
fn adapter_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let platform_metric_name = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:platform_metric_name")
            .await?;
        world.call(&platform_metric_name, "__call__", Args::new([value.clone(), op(world, Op::Or, &world.look_up("hermes_cli.observability.shared_metrics_contract:_CORE_GATEWAY_PLATFORMS").await?, &call(world, "hermes_cli.observability.shared_metrics_contract:_gateway_adapter_platforms", Args::default()).await?).await?])).await
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_bucket`
fn bucket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let thresholds = locals.take("thresholds");
        let last = locals.take("last");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &thresholds).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let upper = part_5;
                let label = part_6;
                if !(ordered(world, &value, &upper, std::cmp::Ordering::is_lt).await?) {
                    continue;
                }
                found_1 = Some(label.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => last.clone(),
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_non_negative_number`
fn non_negative_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(
                    &value,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut number = Val::None;
        let mut done_1 = block(async {
            number = call(world, "builtins:float", Args::new([value.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OverflowError")?,
                    world.name("builtins:TypeError")?,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics_contract:isfinite",
                        Args::new([number.clone()]),
                    )
                    .await?,
                )
                .await?
                && (ordered(world, &number, &Val::Int(0), std::cmp::Ordering::is_ge).await?)
            {
                number.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_contract:_metric_identifier`
fn metric_identifier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let max_length = locals.take("max_length");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(text("unknown"));
        }
        let identifier = world
            .call(
                &world.call(&value, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&identifier).await? || (ordered(world, &call(world, "builtins:len", Args::new([identifier.clone()])).await?, &max_length, std::cmp::Ordering::is_gt).await?) || (!contains(world, &world.look_up("hermes_cli.observability.shared_metrics_contract:_METRIC_IDENTIFIER_START_CHARACTERS").await?, &item(world, &identifier, &Val::Int(0)).await?).await?) || !(world.is_true(&world.call(&world.look_up("hermes_cli.observability.shared_metrics_contract:_METRIC_IDENTIFIER_CHARACTERS").await?, "issuperset", Args::new([identifier.clone()])).await?).await?) {
return Ok(text("unknown"));
}
        Ok(identifier.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_contract:_bundled_memory_providers",
        bundled_memory_providers
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_CatalogValues.__init__",
        catalog_values_init
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_CatalogValues.values",
        catalog_values_values
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_CatalogValues.__contains__",
        catalog_values_contains
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_gateway_adapter_platforms",
        gateway_adapter_platforms
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_AdapterPlatforms.values",
        adapter_platforms_values
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:update_duration_bucket",
        update_duration_bucket
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:version_age_bucket",
        version_age_bucket
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_fuzzy_match_strategies",
        fuzzy_match_strategies
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:client_resource_is_valid",
        client_resource_is_valid
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:counter_dimensions_are_valid",
        counter_dimensions_are_valid
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_extension_install_fields_agree",
        extension_install_fields_agree
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:adapter_platform",
        adapter_platform
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_bucket",
        bucket
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_non_negative_number",
        non_negative_number
    ),
    code!(
        "hermes_cli.observability.shared_metrics_contract:_metric_identifier",
        metric_identifier
    ),
];
