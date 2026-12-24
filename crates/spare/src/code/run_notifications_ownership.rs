//! `gateway.run_notifications_ownership` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._lookup_completion_owner`
fn gateway_notification_ownership_mixin_lookup_completion_owner(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut session_id = locals.take("session_id");
        let mut current_session_id = locals.take("current_session_id");
        let session_key = locals.take("session_key");
        let user_boundary_end_reasons = world
            .look_up("gateway.run:_USER_BOUNDARY_END_REASONS")
            .await?;
        let saved_route = Shared::of(Val::None);
        let mut proof_route = text("");
        let deliver = world.closure("gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._lookup_completion_owner.<locals>.deliver", &[], gateway_notification_ownership_mixin_lookup_completion_owner_deliver, vec![Param { name: "owner_id", kind: "", default: None }, Param { name: "owner_row", kind: "", default: None }], &[("saved_route", &saved_route)]);
        let store = world
            .get(
                &call(
                    world,
                    "gateway.run_notifications_ownership:cast",
                    Args::new([
                        world
                            .look_up("gateway.run_notifications_ownership:Any")
                            .await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "persistence",
            )
            .await?;
        if store.is_none() {
            return Ok(Val::tuple([text("retry"), session_id.clone(), Val::None]));
        }
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut row = Val::None;
        let mut verdict = Val::None;
        let mut parent = Val::None;
        let mut tip = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .look_up(
                            "gateway.run_notifications_ownership:_MAX_DELEGATE_PROVENANCE_HOPS",
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let hops = thing_2;
            if contains(world, &seen, &session_id).await? {
                return Ok(Val::tuple([
                    text("terminal"),
                    session_id.clone(),
                    Val::None,
                ]));
            }
            world
                .call(&seen, "add", Args::new([session_id.clone()]))
                .await?;
            let mut done_3 = block(async {
                row = world
                    .wait(
                        world
                            .call(
                                &world.get(&store, "aio.sessions").await?,
                                "get",
                                Args::new([session_id.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("gateway.run_notifications_ownership:logger")
                                    .await?,
                                "debug",
                                Args::new([
                                    text("Completion ownership lookup failed for %s"),
                                    session_id.clone(),
                                ])
                                .with("exc_info", error_4.clone()),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::tuple([
                            text("retry"),
                            session_id.clone(),
                            Val::None,
                        ])));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if row.is_none() {
                return Ok(Val::tuple([
                    text("terminal"),
                    session_id.clone(),
                    Val::None,
                ]));
            }
            if world.is_true(&world.get(&row, "ended_at").await?).await?
                && (contains(
                    world,
                    &user_boundary_end_reasons,
                    &world.get(&row, "end_reason").await?,
                )
                .await?)
            {
                verdict = world
                    .wait(
                        world
                            .call(
                                &this,
                                "_taken_over_chat_verdict",
                                Args::new([
                                    session_key.clone(),
                                    proof_route.clone(),
                                    session_id.clone(),
                                    row.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                return Ok(
                    if equal(
                        world,
                        &item(world, &verdict, &Val::Int(0)).await?,
                        &text("deliver"),
                    )
                    .await?
                    {
                        world
                            .call(
                                &deliver,
                                "__call__",
                                Args::new([session_id.clone(), row.clone()]),
                            )
                            .await?
                    } else {
                        verdict.clone()
                    },
                );
            }
            let config = world.get(&row, "model_config").await?;
            if equal(world, &session_id, &current_session_id).await? {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "gateway.run_notifications_ownership:is_delegate_child_row",
                            Args::new([{
                                let new_5 = NewDict::default();
                                new_5.put(text("model_config"), config.clone());
                                new_5.put(
                                    text("created_source"),
                                    world.get(&row, "created_source").await?,
                                );
                                new_5.done()
                            }]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    return world
                        .call(
                            &deliver,
                            "__call__",
                            Args::new([session_id.clone(), row.clone()]),
                        )
                        .await;
                }
                parent = call(
                    world,
                    "gateway.run_notifications_ownership:_delegate_parent",
                    Args::new([config.clone()]),
                )
                .await?;
                if !world.is_true(&parent).await?
                    || (equal(
                        world,
                        &hops,
                        &world
                            .look_up(
                                "gateway.run_notifications_ownership:_MAX_DELEGATE_PROVENANCE_HOPS",
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Val::tuple([
                        text("terminal"),
                        session_id.clone(),
                        row.clone(),
                    ]));
                }
                let [part_6, part_7] = unpack(
                    world,
                    &Val::tuple([
                        Val::tuple([session_id.clone(), row.clone()]),
                        session_id.clone(),
                    ]),
                )
                .await?;
                saved_route.set(part_6);
                proof_route = part_7;
                let [part_8, part_9] =
                    unpack(world, &Val::tuple([text(""), parent.clone()])).await?;
                current_session_id = part_8;
                session_id = part_9;
                continue;
            }
            if world.is_true(&current_session_id).await?
                && (equal(
                    world,
                    &world.get(&row, "end_reason").await?,
                    &text("compression"),
                )
                .await?)
            {
                let mut done_10 = block(async {
if equal(world, &world.wait(world.call(&world.get(&store, "aio.lineage").await?, "tip", Args::new([session_id.clone()])).await?).await?, &current_session_id).await? {
tip = world.wait(world.call(&world.get(&store, "aio.sessions").await?, "get", Args::new([current_session_id.clone()])).await?).await?;
if tip.is_none() || !(world.is_true(&call(world, "gateway.run_notifications_ownership:is_delegate_child_row", Args::new([{ let new_11 = NewDict::default();
new_11.put(text("model_config"), world.get(&tip, "model_config").await?);
new_11.put(text("created_source"), world.get(&tip, "created_source").await?);
new_11.done() }])).await?).await?) {
return Ok(Flow::Return(world.call(&deliver, "__call__", Args::new([session_id.clone(), row.clone()])).await?));
}
parent = call(world, "gateway.run_notifications_ownership:_delegate_parent", Args::new([config.clone()])).await?;
if world.is_true(&call(world, "gateway.run_notifications_ownership:_delegate_parent", Args::new([world.get(&tip, "model_config").await?])).await?).await? || !world.is_true(&parent).await? || (equal(world, &hops, &world.look_up("gateway.run_notifications_ownership:_MAX_DELEGATE_PROVENANCE_HOPS").await?).await?) {
session_id = current_session_id.clone();
return Ok(Flow::Continue);
}
let [part_12, part_13, part_14] = unpack(world, &Val::tuple([Val::tuple([session_id.clone(), row.clone()]), text(""), parent.clone()])).await?;
saved_route.set(part_12);
current_session_id = part_13;
session_id = part_14;
return Ok(Flow::Continue);
}
Ok(Flow::Next)
}).await;
                if let Err(error_15) = &done_10 {
                    let error_15 = error_15.clone();
                    if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                        done_10 = block(async {
                            world
                                .call(
                                    &world
                                        .look_up("gateway.run_notifications_ownership:logger")
                                        .await?,
                                    "debug",
                                    Args::new([
                                        text("Completion compression lookup failed for %s"),
                                        session_id.clone(),
                                    ])
                                    .with("exc_info", error_15.clone()),
                                )
                                .await?;
                            return Ok(Flow::Return(Val::tuple([
                                text("retry"),
                                session_id.clone(),
                                Val::None,
                            ])));
                        })
                        .await;
                    }
                }
                match done_10? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            if world.is_true(&proof_route).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "gateway.run_notifications_ownership:chat_owned",
                            Args::new([config.clone()]),
                        )
                        .await?,
                    )
                    .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "gateway.run_notifications_ownership:_delegate_parent",
                            Args::new([config.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                verdict = world
                    .wait(
                        world
                            .call(
                                &this,
                                "_healed_owner_verdict",
                                Args::new([
                                    session_key.clone(),
                                    proof_route.clone(),
                                    session_id.clone(),
                                    row.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                return Ok(
                    if equal(
                        world,
                        &item(world, &verdict, &Val::Int(0)).await?,
                        &text("deliver"),
                    )
                    .await?
                    {
                        world
                            .call(
                                &deliver,
                                "__call__",
                                Args::new([session_id.clone(), row.clone()]),
                            )
                            .await?
                    } else {
                        verdict.clone()
                    },
                );
            }
            if !contains(world, &config, &text("_delegate_from")).await? {
                if world
                    .is_true(
                        &call(
                            world,
                            "gateway.run_notifications_ownership:_is_execution_transcript",
                            Args::new([
                                world.get(&row, "source").await?,
                                world.get(&row, "created_source").await?,
                                config.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Val::tuple([
                        text("terminal"),
                        session_id.clone(),
                        row.clone(),
                    ]));
                }
                return world
                    .call(
                        &deliver,
                        "__call__",
                        Args::new([session_id.clone(), row.clone()]),
                    )
                    .await;
            }
            parent = call(
                world,
                "gateway.run_notifications_ownership:_delegate_parent",
                Args::new([config.clone()]),
            )
            .await?;
            if !world.is_true(&parent).await?
                || (equal(
                    world,
                    &hops,
                    &world
                        .look_up(
                            "gateway.run_notifications_ownership:_MAX_DELEGATE_PROVENANCE_HOPS",
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::tuple([
                    text("terminal"),
                    session_id.clone(),
                    Val::None,
                ]));
            }
            session_id = parent.clone();
        }
        Ok(Val::tuple([
            text("terminal"),
            session_id.clone(),
            Val::None,
        ]))
    })
}

/// `gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._lookup_completion_owner.<locals>.deliver`
fn gateway_notification_ownership_mixin_lookup_completion_owner_deliver(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner_id = locals.take("owner_id");
        let owner_row = locals.take("owner_row");
        let saved_route = locals.shared("saved_route");
        Ok(if world.is_true(&saved_route.get()).await? {
            Val::tuple({
                let mut all_1 = Vec::new();
                all_1.push(text("deliver"));
                all_1.extend(world.items(&saved_route.get()).await?);
                all_1
            })
        } else {
            Val::tuple([text("deliver"), owner_id.clone(), owner_row.clone()])
        })
    })
}

/// `gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._taken_over_chat_verdict`
fn gateway_notification_ownership_mixin_taken_over_chat_verdict(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let proof_route = locals.take("proof_route");
        let session_id = locals.take("session_id");
        let row = locals.take("row");
        if !(world.is_true(&proof_route).await?
            && (equal(
                world,
                &world.get(&row, "end_reason").await?,
                &text("session_switch"),
            )
            .await?))
        {
            return Ok(Val::tuple([
                text("terminal"),
                session_id.clone(),
                row.clone(),
            ]));
        }
        world
            .wait(
                world
                    .call(
                        &this,
                        "_healed_owner_verdict",
                        Args::new([
                            session_key.clone(),
                            proof_route.clone(),
                            session_id.clone(),
                            row.clone(),
                        ]),
                    )
                    .await?,
            )
            .await
    })
}

/// `gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._healed_owner_verdict`
fn gateway_notification_ownership_mixin_healed_owner_verdict(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let proof_route = locals.take("proof_route");
        let session_id = locals.take("session_id");
        let row = locals.take("row");
        let session_store = world
            .get(
                &call(
                    world,
                    "gateway.run_notifications_ownership:cast",
                    Args::new([
                        world
                            .look_up("gateway.run_notifications_ownership:Any")
                            .await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "session_store",
            )
            .await?;
        let route = if world.is_true(&session_key).await? {
            world
                .call(
                    &world.get(&session_store, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if !route.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &session_store,
                            "_route_reset_reason",
                            Args::new([route.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::tuple([
                text("terminal"),
                session_id.clone(),
                row.clone(),
            ]));
        }
        let mut restored = Val::None;
        let mut done_1 = block(async {
            restored = world
                .wait(
                    world
                        .call(
                            &world
                                .get(
                                    &call(
                                        world,
                                        "gateway.run_notifications_ownership:cast",
                                        Args::new([
                                            world
                                                .look_up("gateway.run_notifications_ownership:Any")
                                                .await?,
                                            this.clone(),
                                        ]),
                                    )
                                    .await?,
                                    "async_session_store",
                                )
                                .await?,
                            "_poisoned_route_owner",
                            Args::new([session_key.clone(), proof_route.clone()]),
                        )
                        .await?,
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
                            &world
                                .look_up("gateway.run_notifications_ownership:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("Completion takeover proof failed for %s"),
                                proof_route.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        text("retry"),
                        session_id.clone(),
                        Val::None,
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            if equal(world, &restored, &session_id).await? {
                text("deliver")
            } else {
                text("terminal")
            },
            session_id.clone(),
            row.clone(),
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._lookup_completion_owner",
        gateway_notification_ownership_mixin_lookup_completion_owner
    ),
    code!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._taken_over_chat_verdict",
        gateway_notification_ownership_mixin_taken_over_chat_verdict
    ),
    code!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._healed_owner_verdict",
        gateway_notification_ownership_mixin_healed_owner_verdict
    ),
];
