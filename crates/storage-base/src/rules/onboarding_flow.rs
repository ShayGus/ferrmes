//! `session_rules.onboarding_flow` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.onboarding_flow:Facts.stored`
fn facts_stored(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = call(
            world,
            "session_rules.onboarding_flow:asdict",
            Args::new([this.clone()]),
        )
        .await?;
        world
            .call(&data, "pop", Args::new([text("full_name")]))
            .await?;
        put_item(
            world,
            &data,
            &text("plugins"),
            call(
                world,
                "builtins:list",
                Args::new([world.get(&this, "plugins").await?]),
            )
            .await?,
        )
        .await?;
        Ok(data.clone())
    })
}

/// `session_rules.onboarding_flow:Facts.from_stored`
fn facts_from_stored(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        let known = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.get(&cls, "__dataclass_fields__").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !((contains(world, &data, &key).await?)
                    && (!equal(world, &key, &text("full_name")).await?))
                {
                    continue;
                }
                new_1.put(key.clone(), item(world, &data, &key).await?);
            }
            new_1.done()
        };
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .all_named(
                        &{
                            let new_4 = NewDict::default();
                            new_4.all(&known, world).await?;
                            new_4.put(
                                text("plugins"),
                                call(
                                    world,
                                    "builtins:tuple",
                                    Args::new([{
                                        let first_5 = world
                                            .call(&known, "get", Args::new([text("plugins")]))
                                            .await?;
                                        if world.is_true(&first_5).await? {
                                            first_5
                                        } else {
                                            Val::tuple([])
                                        }
                                    }]),
                                )
                                .await?,
                            );
                            new_4.done()
                        },
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `session_rules.onboarding_flow:build_values`
fn build_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let picks = locals.take("picks");
        Ok(Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "session_rules.onboarding_flow:_option_ids",
                            Args::new([{
                                let first_2 = world
                                    .call(&picks, "get", Args::new([text("build_options")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    Val::tuple([])
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.push(
                world
                    .look_up("session_rules.onboarding_flow:FIXED_ID")
                    .await?,
            );
            all_1.push(
                world
                    .look_up("session_rules.onboarding_flow:OWN_ID")
                    .await?,
            );
            all_1
        }))
    })
}

/// `session_rules.onboarding_flow:_option_ids`
fn option_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let options = locals.take("options");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &options).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let option = thing_3;
                    all_1.push(item(world, &option, &text("id")).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:Beat.<lambda>:168`
fn beat_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `session_rules.onboarding_flow:Beat.after`
fn beat_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let picks = locals.take("picks");
        if (contains(
            world,
            &Val::tuple([text("tour"), text("build")]),
            &world.get(&this, "id").await?,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(&picks, "get", Args::new([world.get(&this, "id").await?]))
                        .await?,
                )
                .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &world.get(&this, "id").await?, ' ', "").await?;
                shown_1.push_str("_");
                shown_1 += &shown(
                    world,
                    &item(world, &picks, &world.get(&this, "id").await?).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("after_");
            shown_2 += &shown(world, &world.get(&this, "id").await?, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

/// `session_rules.onboarding_flow:<lambda>:178`
fn lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(NewDict::default().done()) })
}

/// `session_rules.onboarding_flow:<lambda>:179`
fn lambda_2(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("picker"), text("accent"));
            new_1.done()
        })
    })
}

/// `session_rules.onboarding_flow:<lambda>:180`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("options"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .look_up("session_rules.onboarding_flow:LAYOUT_OPTIONS")
                        .await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `session_rules.onboarding_flow:<lambda>:181`
fn lambda_4(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "session_rules.onboarding_flow:_option_ids",
            Args::new([world
                .look_up("session_rules.onboarding_flow:LAYOUT_OPTIONS")
                .await?]),
        )
        .await?)
    })
}

/// `session_rules.onboarding_flow:<lambda>:182`
fn lambda_5(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(NewDict::default().done()) })
}

/// `session_rules.onboarding_flow:<lambda>:183`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let facts = locals.take("facts");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("plugins"),
                call(
                    world,
                    "builtins:list",
                    Args::new([item(
                        world,
                        &world.get(&facts, "plugins").await?,
                        &slice(
                            world,
                            Val::None,
                            world
                                .look_up("session_rules.onboarding_flow:MAX_PLUGINS")
                                .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `session_rules.onboarding_flow:<lambda>:184`
fn lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let facts = locals.take("facts");
        Ok(call(
            world,
            "builtins:bool",
            Args::new([world.get(&facts, "plugins").await?]),
        )
        .await?)
    })
}

/// `session_rules.onboarding_flow:<lambda>:185`
fn lambda_8(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("options"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .look_up("session_rules.onboarding_flow:TOUR_OPTIONS")
                        .await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `session_rules.onboarding_flow:<lambda>:186`
fn lambda_9(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "session_rules.onboarding_flow:_option_ids",
            Args::new([world
                .look_up("session_rules.onboarding_flow:TOUR_OPTIONS")
                .await?]),
        )
        .await?)
    })
}

/// `session_rules.onboarding_flow:<lambda>:186:2`
fn lambda_10(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let facts = locals.take("facts");
        Ok(world.get(&facts, "tours").await?)
    })
}

/// `session_rules.onboarding_flow:<lambda>:187`
fn lambda_11(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let picks = locals.take("picks");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("options"),
                call(
                    world,
                    "session_rules.onboarding_flow:card_options",
                    Args::new([world
                        .call(&picks, "get", Args::new([text("build_options")]))
                        .await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `session_rules.onboarding_flow:new_record`
fn new_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let facts = locals.take("facts");
        let now = locals.take("now");
        let run_id = locals.take("run_id");
        let record = {
            let new_1 = NewDict::default();
            new_1.put(text("run_id"), run_id.clone());
            new_1.put(
                text("phase"),
                world
                    .look_up("session_rules.onboarding_flow:ONBOARDING")
                    .await?,
            );
            new_1.put(text("beats"), {
                let new_2 = NewDict::default();
                let mut each_3 = Each::of(
                    world,
                    &world.look_up("session_rules.onboarding_flow:BEATS").await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let beat = thing_4;
                    new_2.put(
                        world.get(&beat, "id").await?,
                        world
                            .look_up("session_rules.onboarding_flow:PENDING")
                            .await?,
                    );
                }
                new_2.done()
            });
            new_1.put(text("waiting"), Val::None);
            new_1.put(text("picks"), {
                let new_5 = NewDict::default();
                new_5.put(text("name"), Val::None);
                new_5.put(text("accent"), Val::None);
                new_5.put(text("mode"), Val::None);
                new_5.put(text("layout"), Val::None);
                new_5.put(text("connected"), list(vec![]));
                new_5.put(text("newly_connected"), list(vec![]));
                new_5.put(text("installed"), list(vec![]));
                new_5.put(text("tour"), Val::None);
                new_5.put(text("build"), Val::None);
                new_5.put(text("build_options"), list(vec![]));
                new_5.done()
            });
            new_1.put(text("look_around"), text("not_offered"));
            new_1.put(
                text("facts"),
                world.call(&facts, "stored", Args::default()).await?,
            );
            new_1.put(text("ended_by"), Val::None);
            new_1.put(text("started_at"), now.clone());
            new_1.put(text("updated_at"), now.clone());
            new_1.done()
        };
        call(
            world,
            "session_rules.onboarding_flow:_settle_unfit",
            Args::new([record.clone(), facts.clone()]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_settle_unfit`
fn settle_unfit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let facts = locals.take("facts");
        let mut each_1 = Each::of(
            world,
            &world.look_up("session_rules.onboarding_flow:BEATS").await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let beat = thing_2;
            if (equal(
                world,
                &item(
                    world,
                    &item(world, &record, &text("beats")).await?,
                    &world.get(&beat, "id").await?,
                )
                .await?,
                &world
                    .look_up("session_rules.onboarding_flow:PENDING")
                    .await?,
            )
            .await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &beat,
                                "when",
                                Args::new([
                                    facts.clone(),
                                    item(world, &record, &text("picks")).await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?)
            {
                let new_3 = world
                    .look_up("session_rules.onboarding_flow:SKIPPED")
                    .await?;
                put_item(
                    world,
                    &item(world, &record, &text("beats")).await?,
                    &world.get(&beat, "id").await?,
                    new_3,
                )
                .await?;
            }
        }
        Ok(record.clone())
    })
}

/// `session_rules.onboarding_flow:next_beat`
fn next_beat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("session_rules.onboarding_flow:BEAT_IDS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let beat = thing_4;
                if !(contains(
                    world,
                    &Val::tuple([
                        world
                            .look_up("session_rules.onboarding_flow:PENDING")
                            .await?,
                        world.look_up("session_rules.onboarding_flow:SHOWN").await?,
                    ]),
                    &item(world, &item(world, &record, &text("beats")).await?, &beat).await?,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(beat.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `session_rules.onboarding_flow:is_active`
fn is_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([record.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&record, "get", Args::new([text("phase")]))
                            .await?,
                        &world
                            .look_up("session_rules.onboarding_flow:ONBOARDING")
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

/// `session_rules.onboarding_flow:_next_field`
fn next_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        Ok({
            let first_1 = call(
                world,
                "session_rules.onboarding_flow:next_beat",
                Args::new([record.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("done")
            }
        })
    })
}

/// `session_rules.onboarding_flow:_settle`
fn settle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let beat = locals.take("beat");
        let patch = locals.take("patch");
        let new_1 = world.look_up("session_rules.onboarding_flow:DONE").await?;
        put_item(
            world,
            &item(world, &record, &text("beats")).await?,
            &beat,
            new_1,
        )
        .await?;
        world
            .call(
                &item(world, &record, &text("picks")).await?,
                "update",
                Args::new([{
                    let new_2 = NewDict::default();
                    let mut each_3 =
                        Each::of(world, &world.call(&patch, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let key = part_5;
                        let value = part_6;
                        if !(contains(
                            world,
                            &world
                                .get(
                                    &item(
                                        world,
                                        &world
                                            .look_up("session_rules.onboarding_flow:BEAT_BY_ID")
                                            .await?,
                                        &beat,
                                    )
                                    .await?,
                                    "picks",
                                )
                                .await?,
                            &key,
                        )
                        .await?)
                        {
                            continue;
                        }
                        new_2.put(key.clone(), value.clone());
                    }
                    new_2.done()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `session_rules.onboarding_flow:_build_picks_error`
fn build_picks_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let facts = locals.take("facts");
        if !(world.is_true(&world.get(&event, "options").await?).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &item(world, &record, &text("picks")).await?,
                            "get",
                            Args::new([text("build_options")]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut error = Val::None;
        if world
            .is_true(&{
                error = call(
                    world,
                    "session_rules.onboarding_flow:pick_error",
                    Args::new([
                        world.get(&event, "options").await?,
                        facts.clone(),
                        item(world, &record, &text("picks")).await?,
                    ]),
                )
                .await?;
                error.clone()
            })
            .await?
        {
            return Ok(error.clone());
        }
        let new_5 = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&event, "options").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let o = thing_3;
                all_1.push({
                    let new_4 = NewDict::default();
                    new_4.put(text("id"), item(world, &o, &text("id")).await?);
                    new_4.put(
                        text("label"),
                        world
                            .call(
                                &item(world, &o, &text("label")).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                    new_4.done()
                });
            }
            all_1
        });
        put_item(
            world,
            &item(world, &record, &text("picks")).await?,
            &text("build_options"),
            new_5,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `session_rules.onboarding_flow:_has_suggestions`
fn has_suggestions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggest = locals.take("suggest");
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(
                        &suggest,
                        &op(
                            world,
                            Op::Or,
                            &world.name("builtins:list")?,
                            &world.name("builtins:tuple")?,
                        )
                        .await?,
                    )
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &suggest).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let slug = thing_4;
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &call(world, "builtins:str", Args::new([slug.clone()]))
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `session_rules.onboarding_flow:_shown`
fn shown_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let facts = locals.take("facts");
        let now = locals.take("now");
        if !(world
            .is_true(
                &world
                    .call(
                        &item(
                            world,
                            &world
                                .look_up("session_rules.onboarding_flow:BEAT_BY_ID")
                                .await?,
                            &world.get(&event, "beat").await?,
                        )
                        .await?,
                        "when",
                        Args::new([facts.clone(), item(world, &record, &text("picks")).await?]),
                    )
                    .await?,
            )
            .await?)
        {
            let new_1 = world
                .look_up("session_rules.onboarding_flow:SKIPPED")
                .await?;
            put_item(
                world,
                &item(world, &record, &text("beats")).await?,
                &world.get(&event, "beat").await?,
                new_1,
            )
            .await?;
            return call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([
                    record.clone(),
                    {
                        let new_2 = NewDict::default();
                        new_2.put(text("beat"), world.get(&event, "beat").await?);
                        new_2.put(text("skipped"), Val::Bool(true));
                        new_2.put(
                            text("next"),
                            call(
                                world,
                                "session_rules.onboarding_flow:_next_field",
                                Args::new([record.clone()]),
                            )
                            .await?,
                        );
                        new_2.done()
                    },
                    text("moved_on"),
                ]),
            )
            .await;
        }
        let mut error = Val::None;
        if (equal(world, &world.get(&event, "beat").await?, &text("build")).await?)
            && world
                .is_true(&{
                    error = call(
                        world,
                        "session_rules.onboarding_flow:_build_picks_error",
                        Args::new([record.clone(), event.clone(), facts.clone()]),
                    )
                    .await?;
                    error.clone()
                })
                .await?
        {
            return call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([record.clone(), {
                    let new_3 = NewDict::default();
                    new_3.put(text("error"), error.clone());
                    new_3.done()
                }]),
            )
            .await;
        }
        if (equal(
            world,
            &world.get(&event, "beat").await?,
            &text("connectors"),
        )
        .await?)
            && (equal(
                world,
                &item(world, &record, &text("look_around")).await?,
                &text("not_offered"),
            )
            .await?)
        {
            put_item(world, &record, &text("look_around"), text("offered")).await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "session_rules.onboarding_flow:_has_suggestions",
                        Args::new([world.get(&event, "suggest").await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return call(
                    world,
                    "session_rules.onboarding_flow:Step",
                    Args::new([
                        record.clone(),
                        {
                            let new_4 = NewDict::default();
                            new_4.put(text("error"), text("offer first"));
                            new_4.done()
                        },
                        text("offer_first"),
                    ]),
                )
                .await;
            }
        }
        let mut each_5 = Each::of(
            world,
            &item(
                world,
                &world
                    .look_up("session_rules.onboarding_flow:BEAT_IDS")
                    .await?,
                &slice(
                    world,
                    Val::None,
                    world
                        .call(
                            &world
                                .look_up("session_rules.onboarding_flow:BEAT_IDS")
                                .await?,
                            "index",
                            Args::new([world.get(&event, "beat").await?]),
                        )
                        .await?,
                    Val::None,
                )
                .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let earlier = thing_6;
            if equal(
                world,
                &item(
                    world,
                    &item(world, &record, &text("beats")).await?,
                    &earlier,
                )
                .await?,
                &world.look_up("session_rules.onboarding_flow:SHOWN").await?,
            )
            .await?
            {
                let new_7 = world.look_up("session_rules.onboarding_flow:DONE").await?;
                put_item(
                    world,
                    &item(world, &record, &text("beats")).await?,
                    &earlier,
                    new_7,
                )
                .await?;
            }
        }
        if !equal(
            world,
            &item(
                world,
                &item(world, &record, &text("beats")).await?,
                &world.get(&event, "beat").await?,
            )
            .await?,
            &world.look_up("session_rules.onboarding_flow:DONE").await?,
        )
        .await?
        {
            let new_8 = world.look_up("session_rules.onboarding_flow:SHOWN").await?;
            put_item(
                world,
                &item(world, &record, &text("beats")).await?,
                &world.get(&event, "beat").await?,
                new_8,
            )
            .await?;
        }
        put_item(world, &record, &text("waiting"), {
            let new_9 = NewDict::default();
            new_9.put(text("beat"), world.get(&event, "beat").await?);
            new_9.put(
                text("tool_call_id"),
                world.get(&event, "tool_call_id").await?,
            );
            new_9.put(text("since"), now.clone());
            new_9.done()
        })
        .await?;
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([record.clone(), NewDict::default().done()]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_is_names`
fn is_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = true;
                    let mut each_3 = Each::of(world, &value).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let item_ = thing_4;
                        if !(world
                            .is_instance(&item_, &world.name("builtins:str")?)
                            .await?)
                        {
                            found_1 = false;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `session_rules.onboarding_flow:valid_answer`
fn valid_answer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let beat = locals.take("beat");
        let mut answer = locals.take("answer");
        let facts = locals.take("facts");
        let picks = locals.take("picks");
        let spec = item(
            world,
            &world
                .look_up("session_rules.onboarding_flow:BEAT_BY_ID")
                .await?,
            &beat,
        )
        .await?;
        if !(world
            .is_instance(
                &world
                    .call(&answer, "get", Args::new([text("label"), text("")]))
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        answer = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&answer, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!equal(world, &key, &text("label")).await?) {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        if !world.is_true(&answer).await?
            || !(ordered(
                world,
                &call(world, "builtins:set", Args::new([answer.clone()])).await?,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.get(&spec, "picks").await?]),
                )
                .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !world.get(&spec, "values").await?.is_none() {
            return Ok(Val::Bool(
                contains(
                    world,
                    &world
                        .call(&spec, "values", Args::new([facts.clone(), picks.clone()]))
                        .await?,
                    &world
                        .call(
                            &answer,
                            "get",
                            Args::new([world.get(&spec, "value").await?]),
                        )
                        .await?,
                )
                .await?,
            ));
        }
        if equal(world, &beat, &text("name")).await? {
            return Ok({
                let first_6 = Val::Bool(
                    world
                        .is_instance(
                            &world
                                .call(&answer, "get", Args::new([text("name")]))
                                .await?,
                            &world.name("builtins:str")?,
                        )
                        .await?,
                );
                if world.is_true(&first_6).await? {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &item(world, &answer, &text("name")).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?
                } else {
                    first_6
                }
            });
        }
        if equal(world, &beat, &text("theme")).await? {
            return Ok(Val::Bool({
                let mut found_7 = true;
                let mut each_9 = Each::of(
                    world,
                    &world.call(&answer, "values", Args::default()).await?,
                )
                .await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let value = thing_10;
                    if !(value.is_none()
                        || world
                            .is_instance(&value, &world.name("builtins:str")?)
                            .await?)
                    {
                        found_7 = false;
                        break 'search_8;
                    }
                }
                found_7
            }));
        }
        if equal(world, &beat, &text("plugins")).await? {
            return Ok({
                let first_11 = call(
                    world,
                    "session_rules.onboarding_flow:_is_names",
                    Args::new([world
                        .call(&answer, "get", Args::new([text("installed")]))
                        .await?]),
                )
                .await?;
                if world.is_true(&first_11).await? {
                    Val::Bool(
                        ordered(
                            world,
                            &call(
                                world,
                                "builtins:set",
                                Args::new([item(world, &answer, &text("installed")).await?]),
                            )
                            .await?,
                            &call(
                                world,
                                "builtins:set",
                                Args::new([world.get(&facts, "plugins").await?]),
                            )
                            .await?,
                            std::cmp::Ordering::is_le,
                        )
                        .await?,
                    )
                } else {
                    first_11
                }
            });
        }
        Ok({
            let first_16 = Val::Bool(contains(world, &answer, &text("connected")).await?);
            if world.is_true(&first_16).await? {
                Val::Bool({
                    let mut found_12 = true;
                    let mut each_14 = Each::of(
                        world,
                        &world.call(&answer, "values", Args::default()).await?,
                    )
                    .await?;
                    'search_13: while let Some(thing_15) = each_14.next(world).await? {
                        let value = thing_15;
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "session_rules.onboarding_flow:_is_names",
                                    Args::new([value.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            found_12 = false;
                            break 'search_13;
                        }
                    }
                    found_12
                })
            } else {
                first_16
            }
        })
    })
}

/// `session_rules.onboarding_flow:_answered`
fn answered(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let facts = locals.take("facts");
        put_item(world, &record, &text("waiting"), Val::None).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "session_rules.onboarding_flow:valid_answer",
                    Args::new([
                        world.get(&event, "beat").await?,
                        world.get(&event, "answer").await?,
                        facts.clone(),
                        item(world, &record, &text("picks")).await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return call(world, "session_rules.onboarding_flow:Step", Args::new([record.clone(), { let new_1 = NewDict::default();
new_1.put(text("beat"), world.get(&event, "beat").await?);
new_1.put(text("error"), { let mut shown_2 = String::new();
shown_2.push_str("The card sent an answer this beat does not accept. Bring it back with setup_beat(beat=\"");
shown_2 += &shown(world, &world.get(&event, "beat").await?, ' ', "").await?;
shown_2.push_str("\").");
Val::from(shown_2) });
new_1.done() }])).await;
        }
        call(
            world,
            "session_rules.onboarding_flow:_settle",
            Args::new([
                record.clone(),
                world.get(&event, "beat").await?,
                world.get(&event, "answer").await?,
            ]),
        )
        .await?;
        let said = if world.is_true(&world.get(&event, "said").await?).await? {
            {
                let new_3 = NewDict::default();
                new_3.put(text("said"), world.get(&event, "said").await?);
                new_3.done()
            }
        } else {
            NewDict::default().done()
        };
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([
                record.clone(),
                {
                    let new_4 = NewDict::default();
                    new_4.put(text("beat"), world.get(&event, "beat").await?);
                    new_4.put(
                        text("answer"),
                        call(
                            world,
                            "builtins:dict",
                            Args::new([world.get(&event, "answer").await?]),
                        )
                        .await?,
                    );
                    new_4.all(&said, world).await?;
                    new_4.put(
                        text("next"),
                        call(
                            world,
                            "session_rules.onboarding_flow:_next_field",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    );
                    new_4.done()
                },
                world
                    .call(
                        &item(
                            world,
                            &world
                                .look_up("session_rules.onboarding_flow:BEAT_BY_ID")
                                .await?,
                            &world.get(&event, "beat").await?,
                        )
                        .await?,
                        "after",
                        Args::new([item(world, &record, &text("picks")).await?]),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_note_present`
fn note_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let present = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_4 = world.get(&event, "present").await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_3).await?;
                let key = part_5;
                let value = part_6;
                if !(contains(
                    world,
                    &world
                        .get(
                            &item(
                                world,
                                &world
                                    .look_up("session_rules.onboarding_flow:BEAT_BY_ID")
                                    .await?,
                                &world.get(&event, "beat").await?,
                            )
                            .await?,
                            "picks",
                        )
                        .await?,
                    &key,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        world
            .call(
                &item(world, &record, &text("picks")).await?,
                "update",
                Args::new([present.clone()]),
            )
            .await?;
        Ok(present.clone())
    })
}

/// `session_rules.onboarding_flow:_wrote`
fn wrote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        put_item(world, &record, &text("waiting"), Val::None).await?;
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([
                record.clone(),
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("beat"), world.get(&event, "beat").await?);
                    new_1.put(text("wrote_instead"), Val::Bool(true));
                    new_1
                        .all(
                            &call(
                                world,
                                "session_rules.onboarding_flow:_note_present",
                                Args::new([record.clone(), event.clone()]),
                            )
                            .await?,
                            world,
                        )
                        .await?;
                    new_1.done()
                },
                text("wrote"),
            ]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_timed_out`
fn timed_out(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        put_item(world, &record, &text("waiting"), Val::None).await?;
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([
                record.clone(),
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("beat"), world.get(&event, "beat").await?);
                    new_1.put(text("timed_out"), Val::Bool(true));
                    new_1
                        .all(
                            &call(
                                world,
                                "session_rules.onboarding_flow:_note_present",
                                Args::new([record.clone(), event.clone()]),
                            )
                            .await?,
                            world,
                        )
                        .await?;
                    new_1.done()
                },
                text("timed_out"),
            ]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_recorded`
fn recorded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let facts = locals.take("facts");
        let beat = item(
            world,
            &world
                .look_up("session_rules.onboarding_flow:BEAT_BY_ID")
                .await?,
            &world.get(&event, "beat").await?,
        )
        .await?;
        let mut tool = Val::None;
        if world
            .is_true(&{
                tool = world
                    .call(
                        &world
                            .look_up("session_rules.onboarding_flow:APPLIED_BY")
                            .await?,
                        "get",
                        Args::new([world.get(&event, "beat").await?]),
                    )
                    .await?;
                tool.clone()
            })
            .await?
        {
            return call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([record.clone(), {
                    let new_1 = NewDict::default();
                    new_1.put(text("error"), {
                        let mut shown_2 = String::new();
                        shown_2.push_str("Apply the ");
                        shown_2 +=
                            &shown(world, &world.get(&event, "beat").await?, ' ', "").await?;
                        shown_2.push_str(" with ");
                        shown_2 += &shown(world, &tool, ' ', "").await?;
                        shown_2.push_str("; its result settles this beat.");
                        Val::from(shown_2)
                    });
                    new_1.put(
                        text("next"),
                        call(
                            world,
                            "session_rules.onboarding_flow:_next_field",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    );
                    new_1.done()
                }]),
            )
            .await;
        }
        let accepted = if world.is_true(&world.get(&beat, "values").await?).await? {
            world
                .call(
                    &beat,
                    "values",
                    Args::new([facts.clone(), item(world, &record, &text("picks")).await?]),
                )
                .await?
        } else {
            Val::None
        };
        if !accepted.is_none()
            && (!contains(world, &accepted, &world.get(&event, "value").await?).await?)
        {
            return call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([record.clone(), {
                    let new_3 = NewDict::default();
                    new_3.put(text("error"), {
                        let mut shown_4 = String::new();
                        shown_4.push_str("value for ");
                        shown_4 +=
                            &shown(world, &world.get(&event, "beat").await?, ' ', "").await?;
                        shown_4.push_str(" must be one of: ");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([accepted.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(".");
                        Val::from(shown_4)
                    });
                    new_3.put(
                        text("next"),
                        call(
                            world,
                            "session_rules.onboarding_flow:_next_field",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    );
                    new_3.done()
                }]),
            )
            .await;
        }
        call(
            world,
            "session_rules.onboarding_flow:_settle",
            Args::new([
                record.clone(),
                world.get(&event, "beat").await?,
                if world.is_true(&world.get(&beat, "value").await?).await? {
                    {
                        let new_5 = NewDict::default();
                        new_5.put(
                            world.get(&beat, "value").await?,
                            world.get(&event, "value").await?,
                        );
                        new_5.done()
                    }
                } else {
                    NewDict::default().done()
                },
            ]),
        )
        .await?;
        let present = call(
            world,
            "session_rules.onboarding_flow:_note_present",
            Args::new([record.clone(), event.clone()]),
        )
        .await?;
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([
                record.clone(),
                {
                    let new_6 = NewDict::default();
                    new_6.put(text("recorded"), world.get(&event, "beat").await?);
                    new_6.all(&present, world).await?;
                    new_6.put(
                        text("next"),
                        call(
                            world,
                            "session_rules.onboarding_flow:_next_field",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    );
                    new_6.done()
                },
                world
                    .call(
                        &beat,
                        "after",
                        Args::new([item(world, &record, &text("picks")).await?]),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_skipped`
fn skipped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let new_1 = world
            .look_up("session_rules.onboarding_flow:SKIPPED")
            .await?;
        put_item(
            world,
            &item(world, &record, &text("beats")).await?,
            &world.get(&event, "beat").await?,
            new_1,
        )
        .await?;
        let present = call(
            world,
            "session_rules.onboarding_flow:_note_present",
            Args::new([record.clone(), event.clone()]),
        )
        .await?;
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([
                record.clone(),
                {
                    let new_2 = NewDict::default();
                    new_2.put(text("recorded"), world.get(&event, "beat").await?);
                    new_2.put(text("skipped"), Val::Bool(true));
                    new_2.all(&present, world).await?;
                    new_2.put(
                        text("next"),
                        call(
                            world,
                            "session_rules.onboarding_flow:_next_field",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    );
                    new_2.done()
                },
                text("moved_on"),
            ]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_end`
fn end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        world
            .call(
                &record,
                "update",
                Args::default()
                    .with(
                        "phase",
                        world
                            .look_up("session_rules.onboarding_flow:PHASE_SKIPPED")
                            .await?,
                    )
                    .with("ended_by", world.get(&event, "outcome").await?)
                    .with("waiting", Val::None),
            )
            .await?;
        if world
            .is_true(&world.get(&event, "sessionless").await?)
            .await?
        {
            put_item(world, &record, &text("sessionless"), Val::Bool(true)).await?;
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("session_rules.onboarding_flow:BEAT_IDS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let beat = thing_2;
            if !equal(
                world,
                &item(world, &item(world, &record, &text("beats")).await?, &beat).await?,
                &world.look_up("session_rules.onboarding_flow:DONE").await?,
            )
            .await?
            {
                let new_3 = world
                    .look_up("session_rules.onboarding_flow:SKIPPED")
                    .await?;
                put_item(
                    world,
                    &item(world, &record, &text("beats")).await?,
                    &beat,
                    new_3,
                )
                .await?;
            }
        }
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([
                record.clone(),
                {
                    let new_4 = NewDict::default();
                    new_4.put(text("skipped_all"), Val::Bool(true));
                    new_4.done()
                },
                text("skip_all"),
            ]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_done`
fn done(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        if equal(
            world,
            &item(
                world,
                &item(world, &record, &text("beats")).await?,
                &text("build"),
            )
            .await?,
            &world
                .look_up("session_rules.onboarding_flow:PENDING")
                .await?,
        )
        .await?
        {
            return call(world, "session_rules.onboarding_flow:Step", Args::new([record.clone(), { let new_1 = NewDict::default();
new_1.put(text("error"), text("Onboarding ends after the first build is shown and its close card is answered. If they want to stop, tell them about the Skip setup button."));
new_1.put(text("next"), call(world, "session_rules.onboarding_flow:_next_field", Args::new([record.clone()])).await?);
new_1.done() }])).await;
        }
        let new_2 = world.look_up("session_rules.onboarding_flow:DONE").await?;
        put_item(
            world,
            &item(world, &record, &text("beats")).await?,
            &text("build"),
            new_2,
        )
        .await?;
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([record.clone(), NewDict::default().done(), text("complete")]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_applied_beats`
fn applied_beats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&event, "result").await?,
                world.get(&event, "args").await?,
            ]),
        )
        .await?;
        let result = part_1;
        let args_ = part_2;
        if equal(world, &world.get(&event, "tool").await?, &text("set_theme")).await? {
            let values = {
                let first_4 = world
                    .call(&result, "get", Args::new([text("applied")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    {
                        let first_3 = world
                            .call(&result, "get", Args::new([text("picked")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            NewDict::default().done()
                        }
                    }
                }
            };
            let theme = {
                let new_5 = NewDict::default();
                let mut each_6 =
                    Each::of(world, &Val::tuple([text("accent"), text("mode")])).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let key = thing_7;
                    if !(contains(world, &values, &key).await?) {
                        continue;
                    }
                    new_5.put(key.clone(), item(world, &values, &key).await?);
                }
                new_5.done()
            };
            let settled = if world.is_true(&theme).await? {
                list(vec![Val::tuple([text("theme"), theme.clone()])])
            } else {
                list(vec![])
            };
            return Ok(
                if world
                    .is_true(
                        &world
                            .call(&values, "get", Args::new([text("layout")]))
                            .await?,
                    )
                    .await?
                {
                    list({
                        let mut all_8 = Vec::new();
                        all_8.extend(world.items(&settled).await?);
                        all_8.push(Val::tuple([text("layout"), {
                            let new_9 = NewDict::default();
                            new_9.put(text("layout"), item(world, &values, &text("layout")).await?);
                            new_9.done()
                        }]));
                        all_8
                    })
                } else {
                    settled.clone()
                },
            );
        }
        if (equal(
            world,
            &world.get(&event, "tool").await?,
            &text("manage_connections"),
        )
        .await?)
            && (equal(
                world,
                &world
                    .call(&args_, "get", Args::new([text("action")]))
                    .await?,
                &text("display"),
            )
            .await?)
            && (contains(world, &result, &text("connected")).await?)
        {
            return Ok(list(vec![Val::tuple([text("connectors"), {
                let new_10 = NewDict::default();
                new_10.put(
                    text("connected"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([{
                            let first_11 = world
                                .call(&result, "get", Args::new([text("connected")]))
                                .await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?,
                );
                new_10.put(
                    text("newly_connected"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([{
                            let first_12 = world
                                .call(&result, "get", Args::new([text("newly_connected")]))
                                .await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?,
                );
                new_10.done()
            }])]));
        }
        if (equal(world, &world.get(&event, "tool").await?, &text("gui_tour")).await?)
            && (equal(
                world,
                &world
                    .call(&args_, "get", Args::new([text("action")]))
                    .await?,
                &text("start"),
            )
            .await?)
            && !(world
                .is_true(
                    &world
                        .call(&result, "get", Args::new([text("error")]))
                        .await?,
                )
                .await?)
        {
            return Ok(list(vec![Val::tuple([text("tour"), {
                let new_13 = NewDict::default();
                new_13.put(text("tour"), {
                    let first_14 = world
                        .call(&args_, "get", Args::new([text("preset")]))
                        .await?;
                    if world.is_true(&first_14).await? {
                        first_14
                    } else {
                        text("full")
                    }
                });
                new_13.done()
            }])]));
        }
        Ok(list(vec![]))
    })
}

/// `session_rules.onboarding_flow:_applied`
fn applied(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let [part_1, part_2] = unpack(world, &Val::tuple([text(""), text("")])).await?;
        let mut settled = part_1;
        let mut repeated = part_2;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "session_rules.onboarding_flow:_applied_beats",
                Args::new([event.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let beat = part_5;
            let patch = part_6;
            if !equal(
                world,
                &item(world, &item(world, &record, &text("beats")).await?, &beat).await?,
                &world.look_up("session_rules.onboarding_flow:DONE").await?,
            )
            .await?
            {
                settled = beat.clone();
            } else if contains(
                world,
                &world
                    .look_up("session_rules.onboarding_flow:APPLIED_BY")
                    .await?,
                &beat,
            )
            .await?
            {
                repeated = beat.clone();
            }
            call(
                world,
                "session_rules.onboarding_flow:_settle",
                Args::new([record.clone(), beat.clone(), patch.clone()]),
            )
            .await?;
            if equal(
                world,
                &world
                    .call(
                        &{
                            let first_7 = item(world, &record, &text("waiting")).await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("beat")]),
                    )
                    .await?,
                &beat,
            )
            .await?
            {
                put_item(world, &record, &text("waiting"), Val::None).await?;
            }
        }
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([
                record.clone(),
                NewDict::default().done(),
                if world.is_true(&settled).await? {
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("after_");
                        shown_8 += &shown(world, &settled, ' ', "").await?;
                        Val::from(shown_8)
                    }
                } else {
                    if world.is_true(&repeated).await? {
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("already_");
                            shown_9 += &shown(world, &repeated, ' ', "").await?;
                            Val::from(shown_9)
                        }
                    } else {
                        text("")
                    }
                },
            ]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:_ended`
fn ended(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        if world
            .is_instance(
                &event,
                &world
                    .look_up("session_rules.onboarding_flow:Applied")
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([record.clone(), NewDict::default().done()]),
            )
            .await;
        }
        if world
            .is_instance(
                &event,
                &world.look_up("session_rules.onboarding_flow:Done").await?,
            )
            .await?
            && (equal(
                world,
                &world
                    .call(&record, "get", Args::new([text("phase")]))
                    .await?,
                &world
                    .look_up("session_rules.onboarding_flow:COMPLETE")
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([
                    record.clone(),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("completed"), Val::Bool(true));
                        new_1.done()
                    },
                    text("complete"),
                ]),
            )
            .await;
        }
        if world
            .is_instance(
                &event,
                &world.look_up("session_rules.onboarding_flow:End").await?,
            )
            .await?
        {
            if world
                .is_true(&world.get(&event, "sessionless").await?)
                .await?
            {
                put_item(world, &record, &text("sessionless"), Val::Bool(true)).await?;
            }
            return call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([record.clone(), {
                    let new_2 = NewDict::default();
                    new_2.put(text("skipped_all"), Val::Bool(true));
                    new_2.done()
                }]),
            )
            .await;
        }
        call(
            world,
            "session_rules.onboarding_flow:Step",
            Args::new([record.clone(), {
                let new_3 = NewDict::default();
                new_3.put(
                    text("error"),
                    world
                        .look_up("session_rules.onboarding_flow:_ENDED")
                        .await?,
                );
                new_3.done()
            }]),
        )
        .await
    })
}

/// `session_rules.onboarding_flow:apply`
fn apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let event = locals.take("event");
        let facts = locals.take("facts");
        let now = locals.take("now");
        let working = call(
            world,
            "copy:deepcopy",
            Args::new([call(world, "builtins:dict", Args::new([record.clone()])).await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "session_rules.onboarding_flow:is_active",
                    Args::new([working.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "session_rules.onboarding_flow:_ended",
                Args::new([working.clone(), event.clone()]),
            )
            .await;
        }
        let mut step = world
            .call(
                &item(
                    world,
                    &world
                        .look_up("session_rules.onboarding_flow:_HANDLERS")
                        .await?,
                    &call(world, "builtins:type", Args::new([event.clone()])).await?,
                )
                .await?,
                "__call__",
                Args::new([working.clone(), event.clone(), facts.clone(), now.clone()]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "session_rules.onboarding_flow:is_active",
                    Args::new([world.get(&step, "record").await?]),
                )
                .await?,
            )
            .await?
            && (equal(
                world,
                &item(
                    world,
                    &item(world, &world.get(&step, "record").await?, &text("beats")).await?,
                    &text("build"),
                )
                .await?,
                &world.look_up("session_rules.onboarding_flow:DONE").await?,
            )
            .await?)
        {
            world
                .call(
                    &world.get(&step, "record").await?,
                    "update",
                    Args::default()
                        .with(
                            "phase",
                            world
                                .look_up("session_rules.onboarding_flow:COMPLETE")
                                .await?,
                        )
                        .with("ended_by", text("done"))
                        .with("waiting", Val::None),
                )
                .await?;
            step = call(
                world,
                "session_rules.onboarding_flow:Step",
                Args::new([
                    world.get(&step, "record").await?,
                    {
                        let new_1 = NewDict::default();
                        new_1.all(&world.get(&step, "result").await?, world).await?;
                        new_1.put(text("completed"), Val::Bool(true));
                        new_1.done()
                    },
                    world.get(&step, "reminder").await?,
                ]),
            )
            .await?;
        }
        if !equal(world, &world.get(&step, "record").await?, &record).await? {
            let new_2 = now.clone();
            put_item(
                world,
                &world.get(&step, "record").await?,
                &text("updated_at"),
                new_2,
            )
            .await?;
        }
        Ok(step.clone())
    })
}

/// `session_rules.onboarding_flow:applies_to`
fn applies_to(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool = locals.take("tool");
        Ok(Val::Bool(
            contains(
                world,
                &Val::tuple([
                    text("set_theme"),
                    text("manage_connections"),
                    text("gui_tour"),
                ]),
                &tool,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.onboarding_flow:Facts.stored", facts_stored),
    code!(
        "session_rules.onboarding_flow:Facts.from_stored",
        facts_from_stored
    ),
    code!("session_rules.onboarding_flow:build_values", build_values),
    code!("session_rules.onboarding_flow:_option_ids", option_ids),
    code!(
        "session_rules.onboarding_flow:Beat.<lambda>:168",
        beat_lambda
    ),
    code!("session_rules.onboarding_flow:Beat.after", beat_after),
    code!("session_rules.onboarding_flow:<lambda>:178", lambda),
    code!("session_rules.onboarding_flow:<lambda>:179", lambda_2),
    code!("session_rules.onboarding_flow:<lambda>:180", lambda_3),
    code!("session_rules.onboarding_flow:<lambda>:181", lambda_4),
    code!("session_rules.onboarding_flow:<lambda>:182", lambda_5),
    code!("session_rules.onboarding_flow:<lambda>:183", lambda_6),
    code!("session_rules.onboarding_flow:<lambda>:184", lambda_7),
    code!("session_rules.onboarding_flow:<lambda>:185", lambda_8),
    code!("session_rules.onboarding_flow:<lambda>:186", lambda_9),
    code!("session_rules.onboarding_flow:<lambda>:186:2", lambda_10),
    code!("session_rules.onboarding_flow:<lambda>:187", lambda_11),
    code!("session_rules.onboarding_flow:new_record", new_record),
    code!("session_rules.onboarding_flow:_settle_unfit", settle_unfit),
    code!("session_rules.onboarding_flow:next_beat", next_beat),
    code!("session_rules.onboarding_flow:is_active", is_active),
    code!("session_rules.onboarding_flow:_next_field", next_field),
    code!("session_rules.onboarding_flow:_settle", settle),
    code!(
        "session_rules.onboarding_flow:_build_picks_error",
        build_picks_error
    ),
    code!(
        "session_rules.onboarding_flow:_has_suggestions",
        has_suggestions
    ),
    code!("session_rules.onboarding_flow:_shown", shown_),
    code!("session_rules.onboarding_flow:_is_names", is_names),
    code!("session_rules.onboarding_flow:valid_answer", valid_answer),
    code!("session_rules.onboarding_flow:_answered", answered),
    code!("session_rules.onboarding_flow:_note_present", note_present),
    code!("session_rules.onboarding_flow:_wrote", wrote),
    code!("session_rules.onboarding_flow:_timed_out", timed_out),
    code!("session_rules.onboarding_flow:_recorded", recorded),
    code!("session_rules.onboarding_flow:_skipped", skipped),
    code!("session_rules.onboarding_flow:_end", end),
    code!("session_rules.onboarding_flow:_done", done),
    code!(
        "session_rules.onboarding_flow:_applied_beats",
        applied_beats
    ),
    code!("session_rules.onboarding_flow:_applied", applied),
    code!("session_rules.onboarding_flow:_ended", ended),
    code!("session_rules.onboarding_flow:apply", apply),
    code!("session_rules.onboarding_flow:applies_to", applies_to),
];
