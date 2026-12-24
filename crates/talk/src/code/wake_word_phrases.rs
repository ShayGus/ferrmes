//! `speech.wake_word.phrases` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `speech.wake_word.phrases:wake_phrase_key`
fn wake_phrase_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let phrase = locals.take("phrase");
        let mut text_ = world
            .call(
                &call(
                    world,
                    "unicodedata:normalize",
                    Args::new([
                        text("NFKC"),
                        call(world, "builtins:str", Args::new([phrase.clone()])).await?,
                    ]),
                )
                .await?,
                "casefold",
                Args::default(),
            )
            .await?;
        text_ = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "unicodedata:normalize",
                            Args::new([text("NFKC"), text_.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let ch = thing_3;
                        all_1.push(
                            if equal(
                                world,
                                &call(world, "unicodedata:category", Args::new([ch.clone()]))
                                    .await?,
                                &text("Cf"),
                            )
                            .await?
                            {
                                text(" ")
                            } else {
                                ch.clone()
                            },
                        );
                    }
                    all_1
                })]),
            )
            .await?;
        world
            .call(
                &text(" "),
                "join",
                Args::new([world.call(&text_, "split", Args::default()).await?]),
            )
            .await
    })
}

/// `speech.wake_word.phrases:wake_display_key`
fn wake_display_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let phrase = locals.take("phrase");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "speech.wake_word.phrases:wake_phrase_key",
                            Args::new([phrase.clone()]),
                        )
                        .await?,
                        "upper",
                        Args::default(),
                    )
                    .await?,
                "replace",
                Args::new([text(" "), text("_")]),
            )
            .await
    })
}

/// `speech.wake_word.phrases:wake_on`
fn wake_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(value.clone());
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            )
            .await?
        {
            return Ok(Val::Bool(!equal(world, &value, &Val::Int(0)).await?));
        }
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &world.look_up("speech.wake_word.phrases:_ON_WORDS").await?,
                        &world
                            .call(
                                &world.call(&value, "strip", Args::default()).await?,
                                "casefold",
                                Args::default(),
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

/// `speech.wake_word.phrases:_default_phrase`
fn default_phrase(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok(if equal(world, &name, &text("default")).await? {
            text("hey hermes")
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("hey ");
                shown_1 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_1)
            }
        })
    })
}

/// `speech.wake_word.phrases:UnheardPhrase.wire`
fn unheard_phrase_wire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let out = {
            let new_1 = NewDict::default();
            new_1.put(text("phrase"), world.get(&this, "phrase").await?);
            new_1.put(text("profile"), world.get(&this, "profile").await?);
            new_1.put(text("reason"), world.get(&this, "reason").await?);
            new_1.done()
        };
        Ok(
            if world.is_true(&world.get(&this, "taken_by").await?).await? {
                {
                    let new_2 = NewDict::default();
                    new_2.all(&out, world).await?;
                    new_2.put(text("taken_by"), world.get(&this, "taken_by").await?);
                    new_2.done()
                }
            } else {
                out.clone()
            },
        )
    })
}

/// `speech.wake_word.phrases:NoHearablePhrase.__init__`
fn no_hearable_phrase_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let unheard = locals.take("unheard");
        world
            .set(
                &this,
                "unheard",
                call(world, "builtins:tuple", Args::new([unheard.clone()])).await?,
            )
            .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("speech.wake_word.phrases:NoHearablePhrase"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("no wake phrase the keyword model can spell")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `speech.wake_word.phrases:active_profile_name`
fn active_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "speech.wake_word.phrases:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let get_active_profile_name = world
                .look_up("hermes_cli.profiles:get_active_profile_name")
                .await?;
            return Ok(Flow::Return({
                let first_3 = world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("default")
                }
            }));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(text("default"))
    })
}

/// `speech.wake_word.phrases:_own_wake_layer`
fn own_wake_layer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let path = op(world, Op::Div, &home, &text("config.yaml")).await?;
        let mut section = Val::None;
        if equal(
            world,
            &world.call(&home, "resolve", Args::default()).await?,
            &world
                .call(
                    &world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            section = world
                .call(
                    &world
                        .call(
                            &load_user_config_effective,
                            "__call__",
                            Args::new([path.clone()]).with("backup", Val::Bool(false)),
                        )
                        .await?,
                    "get",
                    Args::new([text("wake_word")]),
                )
                .await?;
        } else {
            let bind_profile_scope = world
                .look_up("agent.runtime_scope:bind_profile_scope")
                .await?;
            let scope_1 = world
                .call(
                    &bind_profile_scope,
                    "__call__",
                    Args::new([home.clone()]).with("hydrate_secrets", Val::Bool(false)),
                )
                .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                section = world
                    .call(
                        &world
                            .call(
                                &load_user_config_effective,
                                "__call__",
                                Args::new([path.clone()]).with("backup", Val::Bool(false)),
                            )
                            .await?,
                        "get",
                        Args::new([text("wake_word")]),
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
        }
        Ok(
            if world
                .is_instance(&section, &world.name("builtins:dict")?)
                .await?
            {
                call(world, "builtins:dict", Args::new([section.clone()])).await?
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `speech.wake_word.phrases:read_wake_agent`
fn read_wake_agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let home = locals.take("home");
        let mut own = Val::None;
        let mut done_1 = block(async {
            own = call(
                world,
                "speech.wake_word.phrases:_own_wake_layer",
                Args::new([home.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("speech.wake_word.phrases:logger").await?,
                            "debug",
                            Args::new([
                                text("wake word: profile %s at %s not readable"),
                                name.clone(),
                                home.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        let phrase = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = world.call(&own, "get", Args::new([text("phrase")])).await?;
                        if world.is_true(&first_3).await? {
                            first_3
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
        let enabled = call(
            world,
            "speech.wake_word.phrases:wake_on",
            Args::new([world
                .call(&own, "get", Args::new([text("enabled")]))
                .await?]),
        )
        .await?;
        call(
            world,
            "speech.wake_word.phrases:WakeAgent",
            Args::default()
                .with("name", name.clone())
                .with("phrase", {
                    let first_4 = phrase.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        call(
                            world,
                            "speech.wake_word.phrases:_default_phrase",
                            Args::new([name.clone()]),
                        )
                        .await?
                    }
                })
                .with("enabled", enabled.clone())
                .with(
                    "opted_out",
                    Val::Bool(
                        (contains(world, &own, &text("enabled")).await?)
                            && !world.is_true(&enabled).await?,
                    ),
                )
                .with(
                    "phrase_set",
                    call(world, "builtins:bool", Args::new([phrase.clone()])).await?,
                ),
        )
        .await
    })
}

/// `speech.wake_word.phrases:_profile_homes`
fn profile_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let homes = list(vec![]);
        let scope_1 = call(
            world,
            "speech.wake_word.phrases:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
            let list_profiles = world.look_up("hermes_cli.profiles:list_profiles").await?;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(&list_profiles, "__call__", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let info = thing_4;
                let name = {
                    let first_5 = call(
                        world,
                        "builtins:getattr",
                        Args::new([info.clone(), text("name"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        call(world, "builtins:str", Args::new([info.clone()])).await?
                    }
                };
                world
                    .call(
                        &homes,
                        "append",
                        Args::new([Val::tuple([
                            name.clone(),
                            call(
                                world,
                                "speech.wake_word.phrases:Path",
                                Args::new([world
                                    .call(&get_profile_dir, "__call__", Args::new([name.clone()]))
                                    .await?]),
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(homes.clone())
    })
}

/// `speech.wake_word.phrases:enrolled_profile_phrases`
fn enrolled_profile_phrases(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agents = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "speech.wake_word.phrases:_profile_homes",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let name = part_4;
                    let home = part_5;
                    all_1.push(
                        call(
                            world,
                            "speech.wake_word.phrases:read_wake_agent",
                            Args::new([name.clone(), home.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            }))
            .await?;
        Ok({
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(world, &agents).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let agent = thing_8;
                if !(world.is_true(&agent).await?
                    && world.is_true(&world.get(&agent, "enabled").await?).await?)
                {
                    continue;
                }
                new_6.put(
                    world.get(&agent, "name").await?,
                    world.get(&agent, "phrase").await?,
                );
            }
            new_6.done()
        })
    })
}

/// `speech.wake_word.phrases:_unique_routes`
fn unique_routes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claims = locals.take("claims");
        let profile_order = locals.shared("profile_order");
        let rank = world.closure(
            "speech.wake_word.phrases:_unique_routes.<locals>.rank",
            &[],
            unique_routes_rank,
            vec![Param {
                name: "agent",
                kind: "",
                default: None,
            }],
            &[("profile_order", &profile_order)],
        );
        let routes = NewDict::default().done();
        let winners = NewDict::default().done();
        let taken = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([claims.clone()]).with("key", rank.clone()),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let agent = thing_2;
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "speech.wake_word.phrases:wake_phrase_key",
                        Args::new([world.get(&agent, "phrase").await?]),
                    )
                    .await?,
                    call(
                        world,
                        "speech.wake_word.phrases:wake_display_key",
                        Args::new([world.get(&agent, "phrase").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let key = part_3;
            let display = part_4;
            if !world.is_true(&key).await? {
                continue;
            }
            if contains(world, &winners, &display).await? {
                world.call(&world.look_up("speech.wake_word.phrases:logger").await?, "warning", Args::new([text("wake word: phrase %r for agent %r is also set for %r, which keeps it"), world.get(&agent, "phrase").await?, world.get(&agent, "name").await?, item(world, &winners, &display).await?])).await?;
                world
                    .call(
                        &taken,
                        "append",
                        Args::new([call(
                            world,
                            "speech.wake_word.phrases:UnheardPhrase",
                            Args::new([
                                key.clone(),
                                world.get(&agent, "name").await?,
                                text("taken_by"),
                                item(world, &winners, &display).await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                continue;
            }
            put_item(world, &winners, &display, world.get(&agent, "name").await?).await?;
            put_item(world, &routes, &key, world.get(&agent, "name").await?).await?;
        }
        call(
            world,
            "speech.wake_word.phrases:WakeRoutes",
            Args::new([
                routes.clone(),
                call(world, "builtins:tuple", Args::new([taken.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `speech.wake_word.phrases:_unique_routes.<locals>.rank`
fn unique_routes_rank(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let profile_order = locals.shared("profile_order");
        let place = if equal(world, &world.get(&agent, "name").await?, &text("default")).await? {
            Val::Int(0)
        } else {
            op(
                world,
                Op::Add,
                &Val::Int(1),
                &if contains(
                    world,
                    &profile_order.get(),
                    &world.get(&agent, "name").await?,
                )
                .await?
                {
                    world
                        .call(
                            &profile_order.get(),
                            "index",
                            Args::new([world.get(&agent, "name").await?]),
                        )
                        .await?
                } else {
                    call(world, "builtins:len", Args::new([profile_order.get()])).await?
                },
            )
            .await?
        };
        Ok(Val::tuple([
            if world
                .is_true(&world.get(&agent, "phrase_set").await?)
                .await?
            {
                Val::Int(0)
            } else {
                Val::Int(1)
            },
            place.clone(),
        ]))
    })
}

/// `speech.wake_word.phrases:_own_agent`
fn own_agent(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let name = call(
            world,
            "speech.wake_word.phrases:active_profile_name",
            Args::default(),
        )
        .await?;
        Ok({
            let first_1 = call(
                world,
                "speech.wake_word.phrases:read_wake_agent",
                Args::new([
                    name.clone(),
                    world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "speech.wake_word.phrases:WakeAgent",
                    Args::new([
                        name.clone(),
                        call(
                            world,
                            "speech.wake_word.phrases:_default_phrase",
                            Args::new([name.clone()]),
                        )
                        .await?,
                        Val::Bool(false),
                        Val::Bool(false),
                    ]),
                )
                .await?
            }
        })
    })
}

/// `speech.wake_word.phrases:own_wake_phrase`
fn own_wake_phrase(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .get(
                &call(
                    world,
                    "speech.wake_word.phrases:_own_agent",
                    Args::default(),
                )
                .await?,
                "phrase",
            )
            .await
    })
}

/// `speech.wake_word.phrases:wake_phrase_routes`
fn wake_phrase_routes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
        let own_home = world
            .call(&get_hermes_home, "__call__", Args::default())
            .await?;
        let own = call(
            world,
            "speech.wake_word.phrases:_own_agent",
            Args::default(),
        )
        .await?;
        let homes = call(
            world,
            "speech.wake_word.phrases:_profile_homes",
            Args::default(),
        )
        .await?;
        let order = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &homes).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name_2 = part_4;
                let _unused = part_5;
                all_1.push(name_2.clone());
            }
            all_1
        });
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &cfg,
                            "get",
                            Args::new([text("profile_routing"), Val::Bool(true)]),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "speech.wake_word.phrases:_unique_routes",
                Args::new([list(vec![own.clone()]), order.clone()]),
            )
            .await;
        }
        let claims = {
            let new_6 = NewDict::default();
            new_6.put(world.get(&own, "name").await?, own.clone());
            new_6.done()
        };
        let mut each_7 = Each::of(world, &homes).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let name = part_9;
            let home = part_10;
            if equal(
                world,
                &world.call(&home, "resolve", Args::default()).await?,
                &world.call(&own_home, "resolve", Args::default()).await?,
            )
            .await?
            {
                continue;
            }
            let agent = call(
                world,
                "speech.wake_word.phrases:read_wake_agent",
                Args::new([name.clone(), home.clone()]),
            )
            .await?;
            if world.is_true(&agent).await?
                && world.is_true(&world.get(&agent, "enabled").await?).await?
            {
                world
                    .call(
                        &claims,
                        "setdefault",
                        Args::new([world.get(&agent, "name").await?, agent.clone()]),
                    )
                    .await?;
            }
        }
        let hermes_home = call(
            world,
            "speech.wake_word.phrases:Path",
            Args::new([world
                .call(&get_profile_dir, "__call__", Args::new([text("default")]))
                .await?]),
        )
        .await?;
        let hermes = if equal(
            world,
            &world.call(&hermes_home, "resolve", Args::default()).await?,
            &world.call(&own_home, "resolve", Args::default()).await?,
        )
        .await?
        {
            own.clone()
        } else {
            call(
                world,
                "speech.wake_word.phrases:read_wake_agent",
                Args::new([text("default"), hermes_home.clone()]),
            )
            .await?
        };
        if world.is_true(&hermes).await?
            && !(world
                .is_true(&world.get(&hermes, "opted_out").await?)
                .await?)
        {
            world
                .call(
                    &claims,
                    "setdefault",
                    Args::new([text("default"), hermes.clone()]),
                )
                .await?;
        }
        call(
            world,
            "speech.wake_word.phrases:_unique_routes",
            Args::new([
                world.call(&claims, "values", Args::default()).await?,
                order.clone(),
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("speech.wake_word.phrases:wake_phrase_key", wake_phrase_key),
    code!(
        "speech.wake_word.phrases:wake_display_key",
        wake_display_key
    ),
    code!("speech.wake_word.phrases:wake_on", wake_on),
    code!("speech.wake_word.phrases:_default_phrase", default_phrase),
    code!(
        "speech.wake_word.phrases:UnheardPhrase.wire",
        unheard_phrase_wire
    ),
    code!(
        "speech.wake_word.phrases:NoHearablePhrase.__init__",
        no_hearable_phrase_init
    ),
    code!(
        "speech.wake_word.phrases:active_profile_name",
        active_profile_name
    ),
    code!("speech.wake_word.phrases:_own_wake_layer", own_wake_layer),
    code!("speech.wake_word.phrases:read_wake_agent", read_wake_agent),
    code!("speech.wake_word.phrases:_profile_homes", profile_homes),
    code!(
        "speech.wake_word.phrases:enrolled_profile_phrases",
        enrolled_profile_phrases
    ),
    code!("speech.wake_word.phrases:_unique_routes", unique_routes),
    code!("speech.wake_word.phrases:_own_agent", own_agent),
    code!("speech.wake_word.phrases:own_wake_phrase", own_wake_phrase),
    code!(
        "speech.wake_word.phrases:wake_phrase_routes",
        wake_phrase_routes
    ),
];
