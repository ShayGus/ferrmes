//! `agent.onboarding_session` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.onboarding_session:builds_onboarding`
fn builds_onboarding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        Ok(Val::Bool(
            contains(
                world,
                &{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("valid_tool_names"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::tuple([])
                    }
                },
                &text("setup_beat"),
            )
            .await?,
        ))
    })
}

/// `agent.onboarding_session:keeps_toolsets`
fn keeps_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        Ok({
            let first_1 = Val::Bool(!enabled.is_none());
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !world.is_true(&enabled).await?
                        || (contains(world, &enabled, &text("onboarding")).await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `agent.onboarding_session:with_onboarding`
fn with_onboarding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut enabled = locals.take("enabled");
        if enabled.is_none() {
            let toolset_session_platforms = world
                .look_up("tools.toolsets:TOOLSET_SESSION_PLATFORMS")
                .await?;
            let get_all_toolsets = world.look_up("tools.toolsets:get_all_toolsets").await?;
            enabled = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&get_all_toolsets, "__call__", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let name = thing_3;
                    if !(!contains(world, &toolset_session_platforms, &name).await?) {
                        continue;
                    }
                    all_1.push(name.clone());
                }
                all_1
            });
        }
        Ok(list({
            let mut all_4 = Vec::new();
            all_4.extend(world.items(&enabled).await?);
            all_4.push(text("onboarding"));
            all_4
        }))
    })
}

/// `agent.onboarding_session:onboarding_toolsets`
fn onboarding_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let persistence = locals.take("persistence");
        let is_active = world
            .look_up("session_rules.onboarding_flow:is_active")
            .await?;
        let load = world.look_up("agent.onboarding_record:load").await?;
        if world
            .is_true(
                &call(
                    world,
                    "agent.onboarding_session:keeps_toolsets",
                    Args::new([enabled.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(enabled.clone());
        }
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &is_active,
                            "__call__",
                            Args::new([world
                                .call(
                                    &load,
                                    "__call__",
                                    Args::new([db.clone(), session_id.clone()])
                                        .with("persistence", persistence.clone()),
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "agent.onboarding_session:with_onboarding",
                    Args::new([enabled.clone()]),
                )
                .await?
            } else {
                enabled.clone()
            },
        )
    })
}

/// `agent.onboarding_session:onboarding_chat_toolsets`
fn onboarding_chat_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let persistence = locals.take("persistence");
        let writer_interface = world
            .look_up("agent.agent_init_session:writer_interface")
            .await?;
        let load = world.look_up("agent.onboarding_record:load").await?;
        if world
            .is_true(
                &call(
                    world,
                    "agent.onboarding_session:keeps_toolsets",
                    Args::new([enabled.clone()]),
                )
                .await?,
            )
            .await?
            || db.is_none()
        {
            return Ok(enabled.clone());
        }
        let store = world
            .call(
                &writer_interface,
                "__call__",
                Args::new([persistence.clone(), db.clone()]),
            )
            .await?;
        let tip = {
            let first_1 = if !store.is_none() {
                world
                    .call(
                        &world.get(&store, "lineage").await?,
                        "tip",
                        Args::new([session_id.clone()]),
                    )
                    .await?
            } else {
                world
                    .call(&db, "get_compression_tip", Args::new([session_id.clone()]))
                    .await?
            };
            if world.is_true(&first_1).await? {
                first_1
            } else {
                session_id.clone()
            }
        };
        Ok(
            if !world
                .call(
                    &load,
                    "__call__",
                    Args::new([db.clone(), tip.clone()]).with("persistence", persistence.clone()),
                )
                .await?
                .is_none()
            {
                call(
                    world,
                    "agent.onboarding_session:with_onboarding",
                    Args::new([enabled.clone()]),
                )
                .await?
            } else {
                enabled.clone()
            },
        )
    })
}

/// `agent.onboarding_session:carry_onboarding_toolset`
fn carry_onboarding_toolset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        let agent = locals.take("agent");
        if world
            .is_true(
                &call(
                    world,
                    "agent.onboarding_session:keeps_toolsets",
                    Args::new([enabled.clone()]),
                )
                .await?,
            )
            .await?
            || (!contains(
                world,
                &{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("enabled_toolsets"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::tuple([])
                    }
                },
                &text("onboarding"),
            )
            .await?)
        {
            return Ok(enabled.clone());
        }
        call(
            world,
            "agent.onboarding_session:with_onboarding",
            Args::new([enabled.clone()]),
        )
        .await
    })
}

/// `agent.onboarding_session:onboarding_prelude`
fn onboarding_prelude(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let history = locals.take("history");
        let agent_interface = world
            .look_up("agent.agent_init_session:agent_interface")
            .await?;
        let pending = world
            .look_up("session_rules.onboarding_flow:PENDING")
            .await?;
        let is_active = world
            .look_up("session_rules.onboarding_flow:is_active")
            .await?;
        let load = world.look_up("agent.onboarding_record:load").await?;
        let greeting = world.look_up("agent.onboarding_text:greeting").await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.onboarding_session:builds_onboarding",
                    Args::new([agent.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let record = world
            .call(
                &load,
                "__call__",
                Args::new([
                    world.get(&agent, "_session_db").await?,
                    world.get(&agent, "session_id").await?,
                ])
                .with(
                    "persistence",
                    world
                        .call(&agent_interface, "__call__", Args::new([agent.clone()]))
                        .await?,
                ),
            )
            .await?;
        if record.is_none()
            || !(world
                .is_true(
                    &world
                        .call(&is_active, "__call__", Args::new([record.clone()]))
                        .await?,
                )
                .await?)
            || (!equal(
                world,
                &item(
                    world,
                    &item(world, &record, &text("beats")).await?,
                    &text("name"),
                )
                .await?,
                &pending,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let hello = Shared::of(
            world
                .call(
                    &greeting,
                    "__call__",
                    Args::new([world
                        .call(
                            &{
                                let first_1 = world
                                    .call(&record, "get", Args::new([text("facts")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("locale")]),
                        )
                        .await?]),
                )
                .await?,
        );
        let said = Shared::of(Val::Bool({
            let mut found_2 = false;
            let mut each_4 = Each::of(world, &history).await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let m = thing_5;
                if (equal(
                    world,
                    &world.call(&m, "get", Args::new([text("role")])).await?,
                    &text("assistant"),
                )
                .await?)
                    && (equal(
                        world,
                        &world.call(&m, "get", Args::new([text("content")])).await?,
                        &hello.get(),
                    )
                    .await?)
                {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        }));
        let opening = world.closure(
            "agent.onboarding_session:onboarding_prelude.<locals>.opening",
            &["steps"],
            onboarding_prelude_opening,
            vec![],
            &[("hello", &hello), ("said", &said)],
        );
        world.call(&opening, "__call__", Args::default()).await
    })
}

/// `agent.onboarding_session:onboarding_prelude.<locals>.opening`
fn onboarding_prelude_opening(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hello = locals.shared("hello");
        let said = locals.shared("said");
        locals
            .give(Val::tuple([
                if world.is_true(&said.get()).await? {
                    text("")
                } else {
                    hello.get()
                },
                text("setup_beat"),
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("beat"), text("name"));
                    new_1.done()
                },
            ]))
            .await?;
        Ok(Val::None)
    })
}

/// `agent.onboarding_session:onboarding_turn_note`
fn onboarding_turn_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let history_empty = locals.take("history_empty");
        let card_waiting = locals.take("card_waiting");
        let agent_interface = world
            .look_up("agent.agent_init_session:agent_interface")
            .await?;
        let is_active = world
            .look_up("session_rules.onboarding_flow:is_active")
            .await?;
        let load = world.look_up("agent.onboarding_record:load").await?;
        let turn_note = world.look_up("agent.onboarding_text:turn_note").await?;
        if world.is_true(&history_empty).await?
            || world.is_true(&card_waiting).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "agent.onboarding_session:builds_onboarding",
                        Args::new([agent.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(text(""));
        }
        let record = world
            .call(
                &load,
                "__call__",
                Args::new([
                    world.get(&agent, "_session_db").await?,
                    world.get(&agent, "session_id").await?,
                ])
                .with(
                    "persistence",
                    world
                        .call(&agent_interface, "__call__", Args::new([agent.clone()]))
                        .await?,
                ),
            )
            .await?;
        Ok(
            if !record.is_none()
                && world
                    .is_true(
                        &world
                            .call(&is_active, "__call__", Args::new([record.clone()]))
                            .await?,
                    )
                    .await?
            {
                {
                    let first_1 = world
                        .call(&turn_note, "__call__", Args::new([record.clone()]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }
            } else {
                text("")
            },
        )
    })
}

/// `agent.onboarding_session:append_turn_note`
fn append_turn_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let note = locals.take("note");
        if world.is_true(&note).await? {
            let prior = {
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("_gateway_turn_context_notes"), text("")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            };
            world
                .set(
                    &agent,
                    "_gateway_turn_context_notes",
                    if world.is_true(&prior).await? {
                        {
                            let mut shown_2 = String::new();
                            shown_2 += &shown(world, &prior, ' ', "").await?;
                            shown_2.push_str("\n\n");
                            shown_2 += &shown(world, &note, ' ', "").await?;
                            Val::from(shown_2)
                        }
                    } else {
                        note.clone()
                    },
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.onboarding_session:builds_onboarding",
        builds_onboarding
    ),
    code!("agent.onboarding_session:keeps_toolsets", keeps_toolsets),
    code!("agent.onboarding_session:with_onboarding", with_onboarding),
    code!(
        "agent.onboarding_session:onboarding_toolsets",
        onboarding_toolsets
    ),
    code!(
        "agent.onboarding_session:onboarding_chat_toolsets",
        onboarding_chat_toolsets
    ),
    code!(
        "agent.onboarding_session:carry_onboarding_toolset",
        carry_onboarding_toolset
    ),
    code!(
        "agent.onboarding_session:onboarding_prelude",
        onboarding_prelude
    ),
    code!(
        "agent.onboarding_session:onboarding_prelude.<locals>.opening",
        onboarding_prelude_opening
    ),
    code!(
        "agent.onboarding_session:onboarding_turn_note",
        onboarding_turn_note
    ),
    code!(
        "agent.onboarding_session:append_turn_note",
        append_turn_note
    ),
];
