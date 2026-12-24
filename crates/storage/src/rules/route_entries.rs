//! `session_rules.route_entries` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.route_entries:_is_path_unsafe`
fn is_path_unsafe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let strict = locals.take("strict");
        if !world.is_true(&value).await? {
            return Ok(Val::Bool(false));
        }
        let s = call(world, "builtins:str", Args::new([value.clone()])).await?;
        if (contains(world, &s, &text("..")).await?)
            || (world.is_true(&strict).await?
                && ((contains(world, &s, &text("/")).await?)
                    || (contains(world, &s, &text("\\")).await?)))
        {
            return Ok(Val::Bool(true));
        }
        if !world.is_true(&strict).await?
            && world
                .is_true(
                    &world
                        .call(
                            &s,
                            "startswith",
                            Args::new([Val::tuple([text("/"), text("\\")])]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_2 = Val::Bool(
                ordered(
                    world,
                    &call(world, "builtins:len", Args::new([s.clone()])).await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world
                        .call(
                            &item(world, &s, &Val::Int(0)).await?,
                            "isalpha",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            equal(world, &item(world, &s, &Val::Int(1)).await?, &text(":")).await?,
                        )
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

/// `session_rules.route_entries:SessionSource.__post_init__`
fn session_source_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (world.get(&this, "scope_id").await?.is_none())
            && (!world.get(&this, "guild_id").await?.is_none())
        {
            world
                .set(&this, "scope_id", world.get(&this, "guild_id").await?)
                .await?;
        } else if !world.get(&this, "scope_id").await?.is_none() {
            world
                .set(&this, "guild_id", world.get(&this, "scope_id").await?)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.route_entries:SessionSource._describe`
fn session_source_describe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_type = locals.take("chat_type");
        let user_label = locals.take("user_label");
        let chat_label = locals.take("chat_label");
        if equal(world, &chat_type, &text("dm")).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("DM with ");
                shown_1 += &shown(world, &user_label, ' ', "").await?;
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &world
                    .call(
                        &world
                            .look_up("session_rules.route_entries:_CHAT_TYPE_PREFIX")
                            .await?,
                        "get",
                        Args::new([chat_type.clone(), text("")]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(world, &chat_label, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

/// `session_rules.route_entries:SessionSource.description`
fn session_source_description(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.get(&this, "platform").await?,
            &world
                .get(
                    &world
                        .look_up("session_rules.route_entries:Platform")
                        .await?,
                    "LOCAL",
                )
                .await?,
        )
        .await?
        {
            return Ok(text("CLI terminal"));
        }
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                {
                    let first_2 = world.get(&this, "user_name").await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = world.get(&this, "user_id").await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("user")
                            }
                        }
                    }
                },
                {
                    let first_3 = world.get(&this, "chat_name").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        world.get(&this, "chat_id").await?
                    }
                },
            ]),
        )
        .await?;
        let user = part_4;
        let chat = part_5;
        let desc = world
            .call(
                &this,
                "_describe",
                Args::new([
                    world.get(&this, "chat_type").await?,
                    user.clone(),
                    chat.clone(),
                ]),
            )
            .await?;
        Ok(
            if world.is_true(&world.get(&this, "thread_id").await?).await? {
                {
                    let mut shown_6 = String::new();
                    shown_6 += &shown(world, &desc, ' ', "").await?;
                    shown_6.push_str(", thread: ");
                    shown_6 +=
                        &shown(world, &world.get(&this, "thread_id").await?, ' ', "").await?;
                    Val::from(shown_6)
                }
            } else {
                desc.clone()
            },
        )
    })
}

/// `session_rules.route_entries:SessionSource.to_dict`
fn session_source_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let d = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(
                text("platform"),
                world.get(&this.get(), "platform.value").await?,
            );
            new_1.done()
        });
        world
            .call(
                &d.get(),
                "update",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 =
                        Each::of(world, &world.get(&this.get(), "_ALWAYS_FIELDS").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let name = thing_4;
                        all_2.push(Val::tuple([
                            name.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([this.get(), name.clone()]),
                            )
                            .await?,
                        ]));
                    }
                    all_2
                })]),
            )
            .await?;
        let optional = world.closure(
            "session_rules.route_entries:SessionSource.to_dict.<locals>._optional",
            &[],
            session_source_to_dict_optional,
            vec![Param {
                name: "names",
                kind: "",
                default: None,
            }],
            &[("d", &d), ("self", &this)],
        );
        world
            .call(
                &optional,
                "__call__",
                Args::new([world.get(&this.get(), "_OPTIONAL_PRE_SCOPE").await?]),
            )
            .await?;
        let scope = if !world.get(&this.get(), "scope_id").await?.is_none() {
            world.get(&this.get(), "scope_id").await?
        } else {
            world.get(&this.get(), "guild_id").await?
        };
        if world.is_true(&scope).await? {
            let value_5 = scope.clone();
            let new_6 = value_5.clone();
            put_item(world, &d.get(), &text("scope_id"), new_6).await?;
            let new_7 = value_5.clone();
            put_item(world, &d.get(), &text("guild_id"), new_7).await?;
        }
        world
            .call(
                &optional,
                "__call__",
                Args::new([world.get(&this.get(), "_OPTIONAL_POST_SCOPE").await?]),
            )
            .await?;
        if world
            .is_true(&world.get(&this.get(), "auto_thread_created").await?)
            .await?
        {
            let new_8 = Val::Bool(true);
            put_item(world, &d.get(), &text("auto_thread_created"), new_8).await?;
        }
        world
            .call(
                &optional,
                "__call__",
                Args::new([world.get(&this.get(), "_OPTIONAL_TAIL").await?]),
            )
            .await?;
        if world
            .is_true(&world.get(&this.get(), "shared_session").await?)
            .await?
        {
            let new_9 = Val::Bool(true);
            put_item(world, &d.get(), &text("shared_session"), new_9).await?;
        }
        Ok(d.get())
    })
}

/// `session_rules.route_entries:SessionSource.to_dict.<locals>._optional`
fn session_source_to_dict_optional(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        let d = locals.shared("d");
        let this = locals.shared("self");
        let mut v = Val::None;
        world
            .call(
                &d.get(),
                "update",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &names).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        if !(world
                            .is_true(&{
                                v = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([this.get(), name.clone()]),
                                )
                                .await?;
                                v.clone()
                            })
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(Val::tuple([name.clone(), v.clone()]));
                    }
                    all_1
                })]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `session_rules.route_entries:SessionSource.from_dict`
fn session_source_from_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        let plain = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &world.get(&cls, "_ALWAYS_FIELDS").await?,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?,
                            &world.get(&cls, "_OPTIONAL_PRE_SCOPE").await?,
                        )
                        .await?,
                        &world.get(&cls, "_OPTIONAL_POST_SCOPE").await?,
                    )
                    .await?,
                    &world.get(&cls, "_OPTIONAL_TAIL").await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                if !(!equal(world, &name, &text("chat_type")).await?) {
                    continue;
                }
                new_1.put(
                    name.clone(),
                    world.call(&data, "get", Args::new([name.clone()])).await?,
                );
            }
            new_1.done()
        };
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with(
                        "platform",
                        call(
                            world,
                            "session_rules.route_entries:Platform",
                            Args::new([item(world, &data, &text("platform")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "chat_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &data, &text("chat_id")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "chat_type",
                        world
                            .call(&data, "get", Args::new([text("chat_type"), text("dm")]))
                            .await?,
                    )
                    .with(
                        "scope_id",
                        world
                            .call(
                                &data,
                                "get",
                                Args::new([
                                    text("scope_id"),
                                    world
                                        .call(&data, "get", Args::new([text("guild_id")]))
                                        .await?,
                                ]),
                            )
                            .await?,
                    )
                    .with(
                        "auto_thread_created",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &data,
                                    "get",
                                    Args::new([text("auto_thread_created"), Val::Bool(false)]),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "shared_session",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &data,
                                    "get",
                                    Args::new([text("shared_session"), Val::Bool(false)]),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .all_named(&plain, world)
                    .await?,
            )
            .await
    })
}

/// `session_rules.route_entries:_now`
fn now(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("session_rules.route_entries:datetime")
                    .await?,
                "now",
                Args::default(),
            )
            .await
    })
}

/// `session_rules.route_entries:_iso`
fn iso(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dt = locals.take("dt");
        Ok(if world.is_true(&dt).await? {
            world.call(&dt, "isoformat", Args::default()).await?
        } else {
            Val::None
        })
    })
}

/// `session_rules.route_entries:_parse_iso`
fn parse_iso(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !world.is_true(&value).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("session_rules.route_entries:datetime")
                            .await?,
                        "fromisoformat",
                        Args::new([value.clone()]),
                    )
                    .await?,
            ));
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `session_rules.route_entries:sanitize_prompt_pin`
fn sanitize_prompt_pin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pin = locals.take("pin");
        if !(world
            .is_instance(&pin, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&pin, "get", Args::new([text("version")]))
                    .await?,
                &world
                    .look_up("session_rules.route_entries:PROMPT_PIN_VERSION")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let context_key = world
            .call(&pin, "get", Args::new([text("context_key")]))
            .await?;
        let context_prompt = world
            .call(&pin, "get", Args::new([text("context_prompt")]))
            .await?;
        let redact_pii = world
            .call(&pin, "get", Args::new([text("redact_pii")]))
            .await?;
        let channel_prompt = world
            .call(&pin, "get", Args::new([text("channel_prompt")]))
            .await?;
        let parent_chat_id = world
            .call(&pin, "get", Args::new([text("parent_chat_id")]))
            .await?;
        if !(world
            .is_instance(&context_key, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&context_key).await?
            || !(world
                .is_instance(&context_prompt, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        if !(world
            .is_instance(&redact_pii, &world.name("builtins:bool")?)
            .await?)
        {
            return Ok(Val::None);
        }
        if !channel_prompt.is_none()
            && !(world
                .is_instance(&channel_prompt, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        if !parent_chat_id.is_none()
            && !(world
                .is_instance(&parent_chat_id, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("version"),
                world
                    .look_up("session_rules.route_entries:PROMPT_PIN_VERSION")
                    .await?,
            );
            new_1.put(text("context_key"), context_key.clone());
            new_1.put(text("context_prompt"), context_prompt.clone());
            new_1.put(text("redact_pii"), redact_pii.clone());
            new_1.put(text("channel_prompt"), channel_prompt.clone());
            new_1.put(text("parent_chat_id"), parent_chat_id.clone());
            new_1.done()
        })
    })
}

/// `session_rules.route_entries:sanitize_model_override`
fn sanitize_model_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let override_ = locals.take("override");
        if !(world
            .is_instance(&override_, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let cleaned = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&override_, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !((contains(
                    world,
                    &world
                        .look_up("session_rules.route_entries:PERSISTABLE_MODEL_OVERRIDE_KEYS")
                        .await?,
                    &k,
                )
                .await?)
                    && (!contains(world, &Val::tuple([Val::None, text("")]), &v).await?))
                {
                    continue;
                }
                new_1.put(
                    k.clone(),
                    call(world, "builtins:str", Args::new([v.clone()])).await?,
                );
            }
            new_1.done()
        };
        Ok({
            let first_6 = cleaned.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                Val::None
            }
        })
    })
}

/// `session_rules.route_entries:SessionEntry.to_dict`
fn session_entry_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("session_key"), world.get(&this, "session_key").await?);
            new_1.put(text("session_id"), world.get(&this, "session_id").await?);
            new_1.put(
                text("created_at"),
                world
                    .call(
                        &world.get(&this, "created_at").await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.put(
                text("updated_at"),
                world
                    .call(
                        &world.get(&this, "updated_at").await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.put(
                text("display_name"),
                world.get(&this, "display_name").await?,
            );
            new_1.put(
                text("platform"),
                if world.is_true(&world.get(&this, "platform").await?).await? {
                    world.get(&this, "platform.value").await?
                } else {
                    Val::None
                },
            );
            new_1.put(text("chat_type"), world.get(&this, "chat_type").await?);
            new_1.put(text("metadata"), world.get(&this, "metadata").await?);
            new_1.done()
        };
        world
            .call(
                &result,
                "update",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 =
                        Each::of(world, &world.get(&this, "_PLAIN_FIELDS").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let name = thing_4;
                        all_2.push(Val::tuple([
                            name.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([this.clone(), name.clone()]),
                            )
                            .await?,
                        ]));
                    }
                    all_2
                })]),
            )
            .await?;
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                Val::Bool(matches!(world.get(&this, "yolo").await?, Val::Bool(true))),
                world.get(&this, "yolo").await?,
            ]),
        )
        .await?;
        put_item(world, &result, &text("yolo"), part_5).await?;
        put_item(world, &result, &text("yolo_toggle"), part_6).await?;
        put_item(
            world,
            &result,
            &text("last_resume_marked_at"),
            call(
                world,
                "session_rules.route_entries:_iso",
                Args::new([world.get(&this, "last_resume_marked_at").await?]),
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &result,
            &text("active_turn_token"),
            world.get(&this, "active_turn_token").await?,
        )
        .await?;
        put_item(
            world,
            &result,
            &text("active_turn_started_at"),
            call(
                world,
                "session_rules.route_entries:_iso",
                Args::new([world.get(&this, "active_turn_started_at").await?]),
            )
            .await?,
        )
        .await?;
        world
            .call(
                &result,
                "update",
                Args::new([list({
                    let mut all_7 = Vec::new();
                    let mut each_8 =
                        Each::of(world, &world.get(&this, "_RESET_FIELDS").await?).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let name = thing_9;
                        all_7.push(Val::tuple([
                            name.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([this.clone(), name.clone()]),
                            )
                            .await?,
                        ]));
                    }
                    all_7
                })]),
            )
            .await?;
        if world
            .is_true(&world.get(&this, "model_override").await?)
            .await?
        {
            put_item(
                world,
                &result,
                &text("model_override"),
                call(
                    world,
                    "session_rules.route_entries:sanitize_model_override",
                    Args::new([world.get(&this, "model_override").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&this, "prompt_pin").await?)
            .await?
        {
            let mut pin = Val::None;
            if world
                .is_true(&{
                    pin = call(
                        world,
                        "session_rules.route_entries:sanitize_prompt_pin",
                        Args::new([world.get(&this, "prompt_pin").await?]),
                    )
                    .await?;
                    pin.clone()
                })
                .await?
            {
                put_item(world, &result, &text("prompt_pin"), pin.clone()).await?;
            }
        }
        if world
            .is_true(&world.get(&this, "transport_profile").await?)
            .await?
        {
            put_item(
                world,
                &result,
                &text("transport_profile"),
                world.get(&this, "transport_profile").await?,
            )
            .await?;
        }
        if world.is_true(&world.get(&this, "origin").await?).await? {
            put_item(
                world,
                &result,
                &text("origin"),
                world
                    .call(
                        &world.get(&this, "origin").await?,
                        "to_dict",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `session_rules.route_entries:SessionEntry.from_dict`
fn session_entry_from_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        let mut origin = world
            .call(&data, "get", Args::new([text("origin")]))
            .await?;
        origin = if world
            .is_instance(&origin, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &world
                        .look_up("session_rules.route_entries:SessionSource")
                        .await?,
                    "from_dict",
                    Args::new([origin.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        let mut platform = Val::None;
        if world
            .is_true(
                &world
                    .call(&data, "get", Args::new([text("platform")]))
                    .await?,
            )
            .await?
        {
            let mut done_1 = block(async {
                platform = call(
                    world,
                    "session_rules.route_entries:Platform",
                    Args::new([item(world, &data, &text("platform")).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    let e = Val::from(error_2.clone());
                    done_1 = block(async {
                        world
                            .call(
                                &world.look_up("session_rules.route_entries:logger").await?,
                                "debug",
                                Args::new([
                                    text("Unknown platform value %r: %s"),
                                    item(world, &data, &text("platform")).await?,
                                    e.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        let mut token = world
            .call(&data, "get", Args::new([text("active_turn_token")]))
            .await?;
        let mut started_at = call(
            world,
            "session_rules.route_entries:_parse_iso",
            Args::new([world
                .call(&data, "get", Args::new([text("active_turn_started_at")]))
                .await?]),
        )
        .await?;
        if !(world
            .is_instance(&token, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&token).await?
        {
            let value_3 = Val::None;
            token = value_3.clone();
            started_at = value_3.clone();
        }
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                item(world, &data, &text("session_key")).await?,
                item(world, &data, &text("session_id")).await?,
            ]),
        )
        .await?;
        let session_key = part_4;
        let session_id = part_5;
        if world
            .is_true(
                &call(
                    world,
                    "session_rules.route_entries:_is_path_unsafe",
                    Args::new([session_id.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "Invalid session_id: potential directory traversal detected",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &call(
                    world,
                    "session_rules.route_entries:_is_path_unsafe",
                    Args::new([session_key.clone()]).with("strict", Val::Bool(false)),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "Invalid session_key: potential directory traversal detected",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let defaults = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "session_rules.route_entries:fields",
                    Args::new([cls.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let f = thing_8;
                new_6.put(
                    world.get(&f, "name").await?,
                    world.get(&f, "default").await?,
                );
            }
            new_6.done()
        };
        let plain = {
            let new_9 = NewDict::default();
            let mut each_10 = Each::of(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&cls, "_PLAIN_FIELDS").await?,
                    &world.get(&cls, "_RESET_FIELDS").await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let n = thing_11;
                new_9.put(
                    n.clone(),
                    world
                        .call(
                            &data,
                            "get",
                            Args::new([n.clone(), item(world, &defaults, &n).await?]),
                        )
                        .await?,
                );
            }
            new_9.done()
        };
        put_item(
            world,
            &plain,
            &text("expiry_finalized"),
            world
                .call(
                    &data,
                    "get",
                    Args::new([
                        text("expiry_finalized"),
                        world
                            .call(
                                &data,
                                "get",
                                Args::new([text("memory_flushed"), Val::Bool(false)]),
                            )
                            .await?,
                    ]),
                )
                .await?,
        )
        .await?;
        put_item(
            world,
            &plain,
            &text("yolo"),
            if contains(world, &data, &text("yolo_toggle")).await? {
                item(world, &data, &text("yolo_toggle")).await?
            } else {
                if matches!(
                    world.call(&data, "get", Args::new([text("yolo")])).await?,
                    Val::Bool(true)
                ) {
                    Val::Bool(true)
                } else {
                    Val::None
                }
            },
        )
        .await?;
        let transport_profile = world
            .call(&data, "get", Args::new([text("transport_profile")]))
            .await?;
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("session_key", session_key.clone())
                    .with("session_id", session_id.clone())
                    .with(
                        "created_at",
                        world
                            .call(
                                &world
                                    .look_up("session_rules.route_entries:datetime")
                                    .await?,
                                "fromisoformat",
                                Args::new([item(world, &data, &text("created_at")).await?]),
                            )
                            .await?,
                    )
                    .with(
                        "updated_at",
                        world
                            .call(
                                &world
                                    .look_up("session_rules.route_entries:datetime")
                                    .await?,
                                "fromisoformat",
                                Args::new([item(world, &data, &text("updated_at")).await?]),
                            )
                            .await?,
                    )
                    .with("origin", origin.clone())
                    .with(
                        "display_name",
                        world
                            .call(&data, "get", Args::new([text("display_name")]))
                            .await?,
                    )
                    .with("platform", platform.clone())
                    .with(
                        "chat_type",
                        world
                            .call(&data, "get", Args::new([text("chat_type"), text("dm")]))
                            .await?,
                    )
                    .with(
                        "metadata",
                        call(
                            world,
                            "builtins:dict",
                            Args::new([{
                                let first_12 = world
                                    .call(&data, "get", Args::new([text("metadata")]))
                                    .await?;
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    NewDict::default().done()
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "last_resume_marked_at",
                        call(
                            world,
                            "session_rules.route_entries:_parse_iso",
                            Args::new([world
                                .call(&data, "get", Args::new([text("last_resume_marked_at")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with("active_turn_token", token.clone())
                    .with("active_turn_started_at", started_at.clone())
                    .with(
                        "model_override",
                        call(
                            world,
                            "session_rules.route_entries:sanitize_model_override",
                            Args::new([world
                                .call(&data, "get", Args::new([text("model_override")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "prompt_pin",
                        call(
                            world,
                            "session_rules.route_entries:sanitize_prompt_pin",
                            Args::new([world
                                .call(&data, "get", Args::new([text("prompt_pin")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "transport_profile",
                        if world
                            .is_instance(&transport_profile, &world.name("builtins:str")?)
                            .await?
                            && world.is_true(&transport_profile).await?
                        {
                            transport_profile.clone()
                        } else {
                            Val::None
                        },
                    )
                    .all_named(&plain, world)
                    .await?,
            )
            .await
    })
}

/// `session_rules.route_entries:_session_key_namespace`
fn session_key_namespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        if !world.is_true(&profile).await? || (equal(world, &profile, &text("default")).await?) {
            return Ok(text("agent:main"));
        }
        Ok(if equal(world, &profile, &text("main")).await? {
            text("agent:main~")
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("agent:");
                shown_1 += &shown(world, &profile, ' ', "").await?;
                Val::from(shown_1)
            }
        })
    })
}

/// `session_rules.route_entries:detached_route_of`
fn detached_route_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let route = call(
            world,
            "builtins:getattr",
            Args::new([source.clone(), text("detached_route"), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&route, &world.name("builtins:str")?)
                .await?
            {
                route.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `session_rules.route_entries:_canonical_participant`
fn canonical_participant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let participant_id = {
            let first_1 = world.get(&source, "user_id_alt").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&source, "user_id").await?
            }
        };
        Ok(participant_id.clone())
    })
}

/// `session_rules.route_entries:build_session_key`
fn build_session_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let group_sessions_per_user = locals.take("group_sessions_per_user");
        let thread_sessions_per_user = locals.take("thread_sessions_per_user");
        let profile = locals.take("profile");
        let mut detached = Val::None;
        if world
            .is_true(&{
                detached = call(
                    world,
                    "session_rules.route_entries:detached_route_of",
                    Args::new([source.clone()]),
                )
                .await?;
                detached.clone()
            })
            .await?
        {
            return Ok(detached.clone());
        }
        let is_dm =
            Val::Bool(equal(world, &world.get(&source, "chat_type").await?, &text("dm")).await?);
        let chat_id = world.get(&source, "chat_id").await?;
        let thread_id = {
            let first_1 = world.get(&source, "thread_id").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                if world.is_true(&is_dm).await? {
                    Val::None
                } else {
                    world.get(&source, "prospective_thread_id").await?
                }
            }
        };
        let chat_type_slot = if world.is_true(&thread_id).await?
            && !(world
                .is_true(&world.get(&source, "thread_id").await?)
                .await?)
        {
            text("thread")
        } else {
            world.get(&source, "chat_type").await?
        };
        let mut isolate_user = Val::None;
        if world.is_true(&is_dm).await? {
            isolate_user = Val::Bool(!world.is_true(&chat_id).await?);
        } else {
            isolate_user = {
                let first_3 = group_sessions_per_user.clone();
                if world.is_true(&first_3).await? {
                    {
                        let first_2 = Val::Bool(
                            !(world.is_true(&thread_id).await?
                                && !world.is_true(&thread_sessions_per_user).await?),
                        );
                        if world.is_true(&first_2).await? {
                            Val::Bool(
                                !(world
                                    .is_true(
                                        &call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([
                                                source.clone(),
                                                text("shared_session"),
                                                Val::Bool(false),
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?),
                            )
                        } else {
                            first_2
                        }
                    }
                } else {
                    first_3
                }
            };
        }
        let participant_id =
            if world.is_true(&isolate_user).await? || !world.is_true(&is_dm).await? {
                call(
                    world,
                    "session_rules.route_entries:_canonical_participant",
                    Args::new([source.clone()]),
                )
                .await?
            } else {
                Val::None
            };
        let mut parts = list(vec![
            call(
                world,
                "session_rules.route_entries:_session_key_namespace",
                Args::new([profile.clone()]),
            )
            .await?,
            world.get(&source, "platform.value").await?,
            chat_type_slot.clone(),
        ]);
        if (equal(
            world,
            &world.get(&source, "platform").await?,
            &world
                .get(
                    &world
                        .look_up("session_rules.route_entries:Platform")
                        .await?,
                    "SLACK",
                )
                .await?,
        )
        .await?)
            && world
                .is_true(&world.get(&source, "scope_id").await?)
                .await?
        {
            world
                .call(
                    &parts,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&source, "scope_id").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        if world.is_true(&chat_id).await? {
            world
                .call(&parts, "append", Args::new([chat_id.clone()]))
                .await?;
        }
        let user_part =
            if world.is_true(&isolate_user).await? && world.is_true(&participant_id).await? {
                list(vec![
                    call(world, "builtins:str", Args::new([participant_id.clone()])).await?,
                ])
            } else {
                list(vec![])
            };
        let thread_part = if world.is_true(&thread_id).await? {
            list(vec![thread_id.clone()])
        } else {
            list(vec![])
        };
        parts = change(
            world,
            Op::Add,
            &parts,
            &if world.is_true(&is_dm).await? {
                op(world, Op::Add, &user_part, &thread_part).await?
            } else {
                op(world, Op::Add, &thread_part, &user_part).await?
            },
        )
        .await?;
        world
            .call(
                &text(":"),
                "join",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &parts).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let part = thing_6;
                        all_4.push(call(world, "builtins:str", Args::new([part.clone()])).await?);
                    }
                    all_4
                })]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.route_entries:_is_path_unsafe",
        is_path_unsafe
    ),
    code!(
        "session_rules.route_entries:SessionSource.__post_init__",
        session_source_post_init
    ),
    code!(
        "session_rules.route_entries:SessionSource._describe",
        session_source_describe
    ),
    code!(
        "session_rules.route_entries:SessionSource.description",
        session_source_description
    ),
    code!(
        "session_rules.route_entries:SessionSource.to_dict",
        session_source_to_dict
    ),
    code!(
        "session_rules.route_entries:SessionSource.to_dict.<locals>._optional",
        session_source_to_dict_optional
    ),
    code!(
        "session_rules.route_entries:SessionSource.from_dict",
        session_source_from_dict
    ),
    code!("session_rules.route_entries:_now", now),
    code!("session_rules.route_entries:_iso", iso),
    code!("session_rules.route_entries:_parse_iso", parse_iso),
    code!(
        "session_rules.route_entries:sanitize_prompt_pin",
        sanitize_prompt_pin
    ),
    code!(
        "session_rules.route_entries:sanitize_model_override",
        sanitize_model_override
    ),
    code!(
        "session_rules.route_entries:SessionEntry.to_dict",
        session_entry_to_dict
    ),
    code!(
        "session_rules.route_entries:SessionEntry.from_dict",
        session_entry_from_dict
    ),
    code!(
        "session_rules.route_entries:_session_key_namespace",
        session_key_namespace
    ),
    code!(
        "session_rules.route_entries:detached_route_of",
        detached_route_of
    ),
    code!(
        "session_rules.route_entries:_canonical_participant",
        canonical_participant
    ),
    code!(
        "session_rules.route_entries:build_session_key",
        build_session_key
    ),
];
