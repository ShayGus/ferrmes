//! `plugins.platforms.a2a.protocol` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.a2a.protocol:max_pingpong_turns`
fn max_pingpong_turns(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = call(
            world,
            "plugins.platforms.a2a.protocol:_env_int",
            Args::new([
                text("A2A_MAX_PINGPONG_TURNS"),
                world
                    .look_up("plugins.platforms.a2a.protocol:_DEFAULT_MAX_PINGPONG")
                    .await?,
            ]),
        )
        .await?;
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        v.clone(),
                        world
                            .look_up("plugins.platforms.a2a.protocol:_HARD_MAX_PINGPONG")
                            .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `plugins.platforms.a2a.protocol:build_agent_card`
fn build_agent_card(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let url = locals.take("url");
        let description = locals.take("description");
        let skills = locals.take("skills");
        let streaming = locals.take("streaming");
        let push_notifications = locals.take("push_notifications");
        let auth_required = locals.take("auth_required");
        let tenant = locals.take("tenant");
        let iface = {
            let new_1 = NewDict::default();
            new_1.put(text("url"), url.clone());
            new_1.put(text("protocolBinding"), text("JSONRPC"));
            new_1.put(
                text("protocolVersion"),
                world
                    .look_up("plugins.platforms.a2a.protocol:PROTOCOL_VERSION")
                    .await?,
            );
            new_1
                .all(
                    &if world.is_true(&tenant).await? {
                        {
                            let new_2 = NewDict::default();
                            new_2.put(text("tenant"), tenant.clone());
                            new_2.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1.done()
        };
        let card = {
            let new_3 = NewDict::default();
            new_3.put(text("name"), name.clone());
            new_3.put(text("description"), description.clone());
            new_3.put(text("url"), url.clone());
            new_3.put(text("version"), text("1.0.0"));
            new_3.put(text("provider"), {
                let new_4 = NewDict::default();
                new_4.put(
                    text("organization"),
                    call(
                        world,
                        "os:getenv",
                        Args::new([text("A2A_PROVIDER_ORG"), text("Hermes Agent")]),
                    )
                    .await?,
                );
                new_4.put(text("url"), {
                    let first_5 = call(
                        world,
                        "os:getenv",
                        Args::new([text("A2A_PROVIDER_URL"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        url.clone()
                    }
                });
                new_4.done()
            });
            new_3.put(text("supportedInterfaces"), list(vec![iface.clone()]));
            new_3.put(text("capabilities"), {
                let new_6 = NewDict::default();
                new_6.put(text("streaming"), streaming.clone());
                new_6.put(text("pushNotifications"), push_notifications.clone());
                new_6.put(text("stateTransitionHistory"), Val::Bool(false));
                new_6.put(text("extendedAgentCard"), Val::Bool(false));
                new_6.done()
            });
            new_3.put(text("defaultInputModes"), list(vec![text("text/plain")]));
            new_3.put(text("defaultOutputModes"), list(vec![text("text/plain")]));
            new_3.put(text("skills"), {
                let first_7 = skills.clone();
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    list(vec![])
                }
            });
            new_3.done()
        };
        if world.is_true(&auth_required).await? {
            put_item(world, &card, &text("securitySchemes"), {
                let new_8 = NewDict::default();
                new_8.put(text("bearer"), {
                    let new_9 = NewDict::default();
                    new_9.put(text("type"), text("http"));
                    new_9.put(text("scheme"), text("bearer"));
                    new_9.done()
                });
                new_8.done()
            })
            .await?;
            put_item(
                world,
                &card,
                &text("security"),
                list(vec![{
                    let new_10 = NewDict::default();
                    new_10.put(text("bearer"), list(vec![]));
                    new_10.done()
                }]),
            )
            .await?;
        }
        Ok(card.clone())
    })
}

/// `plugins.platforms.a2a.protocol:TaskStore._push_config_view`
fn task_store_push_config_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rec = locals.take("rec");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("configId"), {
                let first_2 = world
                    .call(&rec, "get", Args::new([text("push_config_id")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            });
            new_1.put(text("taskId"), item(world, &rec, &text("task_id")).await?);
            new_1.put(
                text("createdAt"),
                world
                    .call(&rec, "get", Args::new([text("created_iso"), text("")]))
                    .await?,
            );
            new_1.put(text("pushNotificationConfig"), {
                let new_3 = NewDict::default();
                new_3.put(text("url"), {
                    let first_4 = world
                        .call(&rec, "get", Args::new([text("push_url")]))
                        .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("")
                    }
                });
                new_3.done()
            });
            new_1.done()
        })
    })
}

/// `plugins.platforms.a2a.protocol:is_file_safe_context_id`
fn is_file_safe_context_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let context_id = locals.take("context_id");
        Ok({
            let first_1 = world.call(&context_id, "isascii", Args::default()).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &call(
                            world,
                            "plugins.platforms.a2a.protocol:_file_stem",
                            Args::new([context_id.clone()]),
                        )
                        .await?,
                        &context_id,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.a2a.protocol:max_pingpong_turns",
        max_pingpong_turns
    ),
    code!(
        "plugins.platforms.a2a.protocol:build_agent_card",
        build_agent_card
    ),
    code!(
        "plugins.platforms.a2a.protocol:TaskStore._push_config_view",
        task_store_push_config_view
    ),
    code!(
        "plugins.platforms.a2a.protocol:is_file_safe_context_id",
        is_file_safe_context_id
    ),
];
