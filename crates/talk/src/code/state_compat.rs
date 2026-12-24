//! `session_rules.state_compat` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.state_compat:StateRelease.to_record`
fn state_release_to_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("version"), world.get(&this, "version").await?);
            new_1.put(
                text("schema_version"),
                world.get(&this, "schema_version").await?,
            );
            new_1.put(
                text("features"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([world.get(&this, "features").await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `session_rules.state_compat:IncompatibleSavedState.__init__`
fn incompatible_saved_state_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let verdict = locals.take("verdict");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("session_rules.state_compat:IncompatibleSavedState"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([world
                    .look_up("session_rules.state_compat:REFUSAL_REASON")
                    .await?])
                .with("field", text("saved_state"))
                .with("detail", {
                    let mut shown_1 = String::new();
                    shown_1 +=
                        &shown(world, &world.get(&verdict, "status.value").await?, ' ', "").await?;
                    shown_1.push_str(": ");
                    shown_1 +=
                        &shown(world, &world.get(&verdict, "reason").await?, ' ', "").await?;
                    Val::from(shown_1)
                }),
            )
            .await?;
        world.set(&this, "verdict", verdict.clone()).await?;
        Ok(Val::None)
    })
}

/// `session_rules.state_compat:IncompatibleSavedState.__str__`
fn incompatible_saved_state_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "reason").await?, ' ', "").await?;
            shown_1.push_str(" (");
            shown_1 += &shown(world, &world.get(&this, "field").await?, ' ', "").await?;
            shown_1.push_str("): ");
            shown_1 += &shown(world, &world.get(&this, "detail").await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `session_rules.state_compat:declared_features`
fn declared_features(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = locals.take("keys");
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &keys).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let key = thing_3;
                    if !(world
                        .is_instance(&key, &world.name("builtins:str")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &key,
                                        "startswith",
                                        Args::new([world
                                            .look_up(
                                                "session_rules.state_compat:FEATURE_MARKER_PREFIX",
                                            )
                                            .await?]),
                                    )
                                    .await?,
                            )
                            .await?
                        && (ordered(
                            world,
                            &call(world, "builtins:len", Args::new([key.clone()])).await?,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .look_up("session_rules.state_compat:FEATURE_MARKER_PREFIX")
                                    .await?]),
                            )
                            .await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(
                        item(
                            world,
                            &key,
                            &slice(
                                world,
                                call(
                                    world,
                                    "builtins:len",
                                    Args::new([world
                                        .look_up("session_rules.state_compat:FEATURE_MARKER_PREFIX")
                                        .await?]),
                                )
                                .await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `session_rules.state_compat:parse_writer_record`
fn parse_writer_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let schema_version = locals.take("schema_version");
        if raw.is_none() {
            return call(
                world,
                "session_rules.state_compat:StateRelease",
                Args::new([
                    text("unrecorded"),
                    {
                        let first_1 = schema_version.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    },
                    call(world, "builtins:frozenset", Args::default()).await?,
                ]),
            )
            .await;
        }
        let mut version = Val::None;
        let mut schema = Val::None;
        let mut features = Val::None;
        let mut done_2 = block(async {
            let record = call(world, "json:loads", Args::new([raw.clone()])).await?;
            let [part_3, part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    item(world, &record, &text("version")).await?,
                    item(world, &record, &text("schema_version")).await?,
                    item(world, &record, &text("features")).await?,
                ]),
            )
            .await?;
            version = part_3;
            schema = part_4;
            features = part_5;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&version, &world.name("builtins:str")?)
            .await?
            && (is_same(
                &call(world, "builtins:type", Args::new([schema.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            && world
                .is_instance(&features, &world.name("builtins:list")?)
                .await?
            && {
                let mut found_7 = true;
                let mut each_9 = Each::of(world, &features).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let name = thing_10;
                    if !(world
                        .is_instance(&name, &world.name("builtins:str")?)
                        .await?)
                    {
                        found_7 = false;
                        break 'search_8;
                    }
                }
                found_7
            })
        {
            return Ok(Val::None);
        }
        call(
            world,
            "session_rules.state_compat:StateRelease",
            Args::new([
                version.clone(),
                schema.clone(),
                call(world, "builtins:frozenset", Args::new([features.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `session_rules.state_compat:_direction`
fn direction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let target = locals.take("target");
        if ordered(
            world,
            &world.get(&target, "schema_version").await?,
            &world.get(&source, "schema_version").await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return world
                .get(
                    &world
                        .look_up("session_rules.state_compat:CompatStatus")
                        .await?,
                    "INCOMPATIBLE_DOWNGRADE",
                )
                .await;
        }
        if ordered(
            world,
            &world.get(&target, "schema_version").await?,
            &world.get(&source, "schema_version").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return world
                .get(
                    &world
                        .look_up("session_rules.state_compat:CompatStatus")
                        .await?,
                    "INCOMPATIBLE_UPGRADE",
                )
                .await;
        }
        world
            .get(
                &world
                    .look_up("session_rules.state_compat:CompatStatus")
                    .await?,
                "UNVERIFIED",
            )
            .await
    })
}

/// `session_rules.state_compat:assess_state_compatibility`
fn assess_state_compatibility(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let declared = locals.take("declared");
        let source = locals.take("source");
        let target = locals.take("target");
        if source.is_none() {
            return call(
                world,
                "session_rules.state_compat:CompatVerdict",
                Args::new([
                    text("unreadable"),
                    world.get(&target, "version").await?,
                    world
                        .get(
                            &world
                                .look_up("session_rules.state_compat:CompatStatus")
                                .await?,
                            "UNVERIFIED",
                        )
                        .await?,
                    Val::tuple([]),
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("saved state could not be read: ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("session_rules.state_compat:WRITER_KEY")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    },
                ]),
            )
            .await;
        }
        let blocking = call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([op(
                    world,
                    Op::Sub,
                    &declared,
                    &world.get(&target, "features").await?,
                )
                .await?]),
            )
            .await?]),
        )
        .await?;
        if !world.is_true(&blocking).await? {
            return call(
                world,
                "session_rules.state_compat:CompatVerdict",
                Args::new([
                    world.get(&source, "version").await?,
                    world.get(&target, "version").await?,
                    world
                        .get(
                            &world
                                .look_up("session_rules.state_compat:CompatStatus")
                                .await?,
                            "COMPATIBLE",
                        )
                        .await?,
                    Val::tuple([]),
                    {
                        let mut shown_2 = String::new();
                        shown_2 +=
                            &shown(world, &world.get(&target, "version").await?, ' ', "").await?;
                        shown_2.push_str(" reads every saved-state feature in use");
                        Val::from(shown_2)
                    },
                ]),
            )
            .await;
        }
        call(
            world,
            "session_rules.state_compat:CompatVerdict",
            Args::new([
                world.get(&source, "version").await?,
                world.get(&target, "version").await?,
                call(
                    world,
                    "session_rules.state_compat:_direction",
                    Args::new([source.clone(), target.clone()]),
                )
                .await?,
                blocking.clone(),
                {
                    let mut shown_3 = String::new();
                    shown_3 +=
                        &shown(world, &world.get(&target, "version").await?, ' ', "").await?;
                    shown_3.push_str(" cannot read saved state in use: ");
                    shown_3 += &shown(
                        world,
                        &world
                            .call(&text(", "), "join", Args::new([blocking.clone()]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                },
            ]),
        )
        .await
    })
}

/// `session_rules.state_compat:require_compatible`
fn require_compatible(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verdict = locals.take("verdict");
        if !is_same(
            &world.get(&verdict, "status").await?,
            &world
                .get(
                    &world
                        .look_up("session_rules.state_compat:CompatStatus")
                        .await?,
                    "COMPATIBLE",
                )
                .await?,
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.state_compat:IncompatibleSavedState",
                    Args::new([verdict.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(verdict.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.state_compat:StateRelease.to_record",
        state_release_to_record
    ),
    code!(
        "session_rules.state_compat:IncompatibleSavedState.__init__",
        incompatible_saved_state_init
    ),
    code!(
        "session_rules.state_compat:IncompatibleSavedState.__str__",
        incompatible_saved_state_str
    ),
    code!(
        "session_rules.state_compat:declared_features",
        declared_features
    ),
    code!(
        "session_rules.state_compat:parse_writer_record",
        parse_writer_record
    ),
    code!("session_rules.state_compat:_direction", direction),
    code!(
        "session_rules.state_compat:assess_state_compatibility",
        assess_state_compatibility
    ),
    code!(
        "session_rules.state_compat:require_compatible",
        require_compatible
    ),
];
