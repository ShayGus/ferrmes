//! `gateway.session_ingress` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_ingress:admit_message`
fn admit_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let event = locals.take("event");
        let messaging_admission = world
            .look_up("gateway.session_authority:messaging_admission")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &world
                            .look_up("gateway.session_ingress:busy_acceptance")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
                world
                    .call(
                        &world.look_up("gateway.session_ingress:busy_commit").await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        let accepted = part_1;
        let committed = part_2;
        world
            .call(
                &world
                    .look_up("gateway.session_ingress:busy_acceptance")
                    .await?,
                "set",
                Args::new([Val::None]),
            )
            .await?;
        world
            .call(
                &world.look_up("gateway.session_ingress:busy_commit").await?,
                "set",
                Args::new([Val::None]),
            )
            .await?;
        let ingress = world
            .call(
                &messaging_admission,
                "set",
                Args::new([if accepted.is_none() {
                    Val::Bool(true)
                } else {
                    accepted.clone()
                }]),
            )
            .await?;
        let mut receipt = Val::None;
        let mut exc = Val::None;
        let mut done_3 = block(async {
            receipt = world
                .wait(
                    world
                        .call(&authority, "admit_native", Args::new([event.clone()]))
                        .await?,
                )
                .await?;
            if !committed.is_none()
                && !(world
                    .is_true(&world.call(&committed, "done", Args::default()).await?)
                    .await?)
            {
                world
                    .call(&committed, "set_result", Args::new([Val::None]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world
                    .look_up("gateway.session_ingress:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                exc = Val::from(error_4.clone());
                done_3 = block(async {
if (equal(world, &world.get(&exc, "reason").await?, &text("stale_generation")).await?) && (equal(world, &world.get(&exc, "field").await?, &text("route")).await?) {
return Ok(Flow::Return(Val::None));
}
if (equal(world, &world.get(&exc, "reason").await?, &text("invalid_params")).await?) && world.is_true(&world.get(&exc, "field").await?).await? {
let named = if contains(world, &world.look_up("gateway.session_ingress:_CONTENT_CLAUSES").await?, &world.get(&exc, "field").await?).await? { { let mut shown_5 = String::new();
shown_5 += &shown(world, &world.get(&exc, "reason").await?, ' ', "").await?;
shown_5.push_str(": ");
shown_5 += &shown(world, &world.get(&exc, "field").await?, ' ', "").await?;
Val::from(shown_5) } } else { world.get(&exc, "reason").await? };
return Ok(Flow::Return({ let mut shown_6 = String::new();
shown_6.push_str("⚠️ Hermes refused this message (");
shown_6 += &shown(world, &named, ' ', "").await?;
shown_6.push_str("), so it was not saved or answered. Ask the operator to check gateway.log.");
Val::from(shown_6) }));
}
let runner = world.get(&authority, "runner").await?;
if (equal(world, &world.get(&exc, "reason").await?, &text("runtime_draining")).await?) && world.is_true(&world.get(&runner, "_draining").await?).await? {
let t = world.look_up("agent.i18n:t").await?;
return Ok(Flow::Return(world.call(&t, "__call__", Args::new([text("gateway.busy.drain_rejected_new_work")]).with("action", world.call(&runner, "_status_action_gerund", Args::default()).await?)).await?));
}
if (equal(world, &world.get(&exc, "reason").await?, &text("admission_conflict")).await?) && (equal(world, &world.get(&exc, "field").await?, &item(world, &world.look_up("gateway.session_ingress:ADMITTED_REQUEST_CONFLICT").await?, &text("field")).await?).await?) {
world.call(&world.look_up("gateway.session_ingress:logger").await?, "warning", Args::new([text("Native message %s refused: its id is already admitted with other content"), call(world, "builtins:getattr", Args::new([event.clone(), text("message_id"), Val::None])).await?])).await?;
return Ok(Flow::Return(world.look_up("gateway.session_ingress:ALREADY_ADMITTED_REPLY").await?));
}
if !equal(world, &world.get(&exc, "reason").await?, &text("queue_full")).await? {
return Err(error_4.clone());
}
return Ok(Flow::Return(world.look_up("gateway.session_ingress:QUEUE_FULL_REPLY").await?));
}).await;
            }
        }
        let end_7 = block(async {
            world
                .call(&messaging_admission, "reset", Args::new([ingress.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if equal(
            world,
            &world.get(&receipt, "status").await?,
            &text("terminal"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&authority, "native_waiters").await?,
                "add",
                Args::new([world.get(&receipt, "admission_id").await?]),
            )
            .await?;
        let waiter = world
            .call(
                &world.get(&authority, "waiters").await?,
                "setdefault",
                Args::new([
                    world.get(&receipt, "admission_id").await?,
                    world
                        .call(
                            &call(world, "asyncio:get_running_loop", Args::default()).await?,
                            "create_future",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await?;
        let adopters = call(
            world,
            "gateway.session_ingress:_marker_adopters",
            Args::new([authority.clone()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        event.clone(),
                        text("_turn_marker_handoff"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            let new_8 = event.clone();
            put_item(
                world,
                &adopters,
                &world.get(&receipt, "admission_id").await?,
                new_8,
            )
            .await?;
        }
        let admissions = world
            .get(
                &call(
                    world,
                    "gateway.session_ingress:authority_persistence",
                    Args::new([authority.clone()]),
                )
                .await?,
                "admissions",
            )
            .await?;
        let mut row = world
            .call(
                &admissions,
                "get",
                Args::default().with("admission_id", world.get(&receipt, "admission_id").await?),
            )
            .await?;
        let status = if row.is_none() {
            text("terminal")
        } else {
            world.get(&row, "status").await?
        };
        call(
            world,
            "gateway.session_ingress:note_busy_admitted",
            Args::new([
                event.clone(),
                world.get(&receipt, "admission_id").await?,
                status.clone(),
                if row.is_none() {
                    Val::None
                } else {
                    world.get(&row, "outcome").await?
                },
            ]),
        )
        .await?;
        if contains(
            world,
            &Val::tuple([text("terminal"), text("unknown")]),
            &status,
        )
        .await?
        {
            world
                .call(
                    &world.get(&authority, "native_waiters").await?,
                    "discard",
                    Args::new([world.get(&receipt, "admission_id").await?]),
                )
                .await?;
            if is_same(
                &world
                    .call(
                        &world.get(&authority, "waiters").await?,
                        "get",
                        Args::new([world.get(&receipt, "admission_id").await?]),
                    )
                    .await?,
                &waiter,
            ) {
                remove_item(
                    world,
                    &world.get(&authority, "waiters").await?,
                    &world.get(&receipt, "admission_id").await?,
                )
                .await?;
            }
            if is_same(
                &world
                    .call(
                        &adopters,
                        "get",
                        Args::new([world.get(&receipt, "admission_id").await?]),
                    )
                    .await?,
                &event,
            ) {
                remove_item(
                    world,
                    &adopters,
                    &world.get(&receipt, "admission_id").await?,
                )
                .await?;
            }
            return Ok(if equal(world, &status, &text("terminal")).await? {
                Val::None
            } else {
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_ingress:_redelivered_unknown",
                            Args::new([
                                authority.clone(),
                                admissions.clone(),
                                receipt.clone(),
                                row.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
            });
        }
        if !accepted.is_none()
            && !(world
                .is_true(&world.call(&accepted, "done", Args::default()).await?)
                .await?)
        {
            world
                .call(&accepted, "set_result", Args::new([Val::None]))
                .await?;
        }
        let mut done_9 = block(async {
            return Ok(Flow::Return(
                world
                    .wait(call(world, "asyncio:shield", Args::new([waiter.clone()])).await?)
                    .await?,
            ));
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &world
                    .look_up("gateway.session_ingress:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                exc = Val::from(error_10.clone());
                done_9 = block(async {
row = world.call(&admissions, "get", Args::default().with("admission_id", world.get(&receipt, "admission_id").await?)).await?;
if !row.is_none() && (equal(world, &world.get(&row, "status").await?, &text("terminal")).await?) {
return Ok(Flow::Return({ let mut shown_11 = String::new();
shown_11.push_str("⚠️ Hermes did not answer this message (");
shown_11 += &shown(world, &world.get(&exc, "reason").await?, ' ', "").await?;
shown_11.push_str("): the conversation it was queued for moved, so it was dropped. Send it again to continue.");
Val::from(shown_11) }));
}
if !row.is_none() {
call(world, "gateway.session_ingress:note_busy_parked", Args::new([event.clone()])).await?;
}
return Ok(Flow::Return(call(world, "gateway.session_ingress:pause_notice", Args::new([authority.clone(), world.get(&receipt, "ref").await?, world.get(&exc, "reason").await?])).await?));
}).await;
            }
        }
        let end_12 = block(async {
            if is_same(
                &world
                    .call(
                        &adopters,
                        "get",
                        Args::new([world.get(&receipt, "admission_id").await?]),
                    )
                    .await?,
                &event,
            ) {
                remove_item(
                    world,
                    &adopters,
                    &world.get(&receipt, "admission_id").await?,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_12 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:_marker_adopters`
fn marker_adopters(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let mut adopters = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("marker_adopters"), Val::None]),
        )
        .await?;
        if adopters.is_none() {
            let value_1 = NewDict::default().done();
            adopters = value_1.clone();
            world
                .set(&authority, "marker_adopters", value_1.clone())
                .await?;
        }
        Ok(adopters.clone())
    })
}

/// `gateway.session_ingress:_hand_over_turn_marker`
fn hand_over_turn_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let event = locals.take("event");
        let adopter = world
            .call(
                &call(
                    world,
                    "gateway.session_ingress:_marker_adopters",
                    Args::new([authority.clone()]),
                )
                .await?,
                "get",
                Args::new([admission_id.clone()]),
            )
            .await?;
        if !adopter.is_none() {
            call(
                world,
                "gateway.session_ingress:_move_marker",
                Args::new([event.clone(), adopter.clone()]),
            )
            .await?;
            world
                .set(
                    &adopter,
                    "_hermes_run_generation",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([event.clone(), text("_hermes_run_generation"), Val::None]),
                    )
                    .await?,
                )
                .await?;
            call(
                world,
                "gateway.session_ingress:_hand_back_delivery_choice",
                Args::new([event.clone(), adopter.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        if contains(
            world,
            &world.get(&authority, "pending_deliveries").await?,
            &admission_id,
        )
        .await?
        {
            let new_1 = event.clone();
            put_item(
                world,
                &call(
                    world,
                    "gateway.session_ingress:_held_markers",
                    Args::new([authority.clone()]),
                )
                .await?,
                &admission_id,
                new_1,
            )
            .await?;
            return Ok(Val::None);
        }
        world
            .wait(
                call(
                    world,
                    "gateway.session_ingress:_release_turn_marker",
                    Args::new([authority.clone(), event.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:_hand_back_delivery_choice`
fn hand_back_delivery_choice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let adopter = locals.take("adopter");
        if world
            .is_true(&world.get(&event, "voice_reply_consumed").await?)
            .await?
        {
            world
                .set(&adopter, "voice_reply_consumed", Val::Bool(true))
                .await?;
            world
                .set(
                    &adopter,
                    "voice_text_mirror",
                    world.get(&event, "voice_text_mirror").await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:_move_marker`
fn move_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let target = locals.take("target");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("gateway.session_ingress:_MARKER_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([source.clone(), name.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        target.clone(),
                        name.clone(),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([source.clone(), name.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                call(
                    world,
                    "builtins:delattr",
                    Args::new([source.clone(), name.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:_held_markers`
fn held_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let mut held = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("held_turn_markers"), Val::None]),
        )
        .await?;
        if held.is_none() {
            let value_1 = NewDict::default().done();
            held = value_1.clone();
            world
                .set(&authority, "held_turn_markers", value_1.clone())
                .await?;
        }
        Ok(held.clone())
    })
}

/// `gateway.session_ingress:_registry`
fn registry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let name = locals.take("name");
        let mut found = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), name.clone(), Val::None]),
        )
        .await?;
        if found.is_none() {
            found = NewDict::default().done();
            call(
                world,
                "builtins:setattr",
                Args::new([authority.clone(), name.clone(), found.clone()]),
            )
            .await?;
        }
        Ok(found.clone())
    })
}

/// `gateway.session_ingress:waiter_replies`
fn waiter_replies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        call(
            world,
            "gateway.session_ingress:_registry",
            Args::new([authority.clone(), text("waiter_replies")]),
        )
        .await
    })
}

/// `gateway.session_ingress:retain_unsettled_delivery`
fn retain_unsettled_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let mut delivery = world
            .call(
                &call(
                    world,
                    "gateway.session_ingress:waiter_replies",
                    Args::new([authority.clone()]),
                )
                .await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if !delivery.is_none() {
            let adopter = world
                .call(
                    &call(
                        world,
                        "gateway.session_ingress:_marker_adopters",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                    "get",
                    Args::new([admission_id.clone()]),
                )
                .await?;
            if !adopter.is_none() {
                call(
                    world,
                    "gateway.session_ingress:_move_marker",
                    Args::new([adopter.clone(), item(world, &delivery, &Val::Int(1)).await?]),
                )
                .await?;
                let new_1 = item(world, &delivery, &Val::Int(1)).await?;
                put_item(
                    world,
                    &call(
                        world,
                        "gateway.session_ingress:_held_markers",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                    &admission_id,
                    new_1,
                )
                .await?;
            }
        } else {
            delivery = world
                .call(
                    &world.get(&authority, "pending_deliveries").await?,
                    "pop",
                    Args::new([admission_id.clone(), Val::None]),
                )
                .await?;
        }
        if !delivery.is_none() {
            let new_2 = delivery.clone();
            put_item(
                world,
                &call(
                    world,
                    "gateway.session_ingress:_registry",
                    Args::new([authority.clone(), text("unsettled_deliveries")]),
                )
                .await?,
                &admission_id,
                new_2,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:deliver_resolved`
fn deliver_resolved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let owed = locals.take("owed");
        let delivery = world
            .call(
                &call(
                    world,
                    "gateway.session_ingress:_registry",
                    Args::new([authority.clone(), text("unsettled_deliveries")]),
                )
                .await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if delivery.is_none() {
            return Ok(Val::None);
        }
        if world.is_true(&owed).await? {
            let new_1 = delivery.clone();
            put_item(
                world,
                &world.get(&authority, "pending_deliveries").await?,
                &admission_id,
                new_1,
            )
            .await?;
        }
        world
            .wait(
                call(
                    world,
                    "gateway.session_ingress:deliver_settled",
                    Args::new([authority.clone(), admission_id.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:_take_post_delivery`
fn take_post_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let event = locals.take("event");
        let route = locals.take("route");
        let resolve = call(
            world,
            "builtins:getattr",
            Args::new([
                world.get(&authority, "runner").await?,
                text("_adapter_for_source"),
                Val::None,
            ]),
        )
        .await?;
        let native = Val::Bool(
            contains(
                world,
                &world.get(&authority, "native_waiters").await?,
                &admission_id,
            )
            .await?,
        );
        let adapter = if world.is_true(&resolve).await?
            && world.is_true(&world.get(&event, "source").await?).await?
            && !world.is_true(&native).await?
        {
            world
                .call(
                    &resolve,
                    "__call__",
                    Args::new([world.get(&event, "source").await?]),
                )
                .await?
        } else {
            Val::None
        };
        let slots = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("_post_delivery_callbacks"), Val::None]),
        )
        .await?;
        let entry = if !slots.is_none() {
            world
                .call(&slots, "pop", Args::new([route.clone(), Val::None]))
                .await?
        } else {
            Val::None
        };
        if !entry.is_none() {
            let new_1 = Val::tuple([
                slots.clone(),
                route.clone(),
                entry.clone(),
                adapter.clone(),
                event.clone(),
            ]);
            put_item(
                world,
                &call(
                    world,
                    "gateway.session_ingress:_registry",
                    Args::new([authority.clone(), text("post_delivery")]),
                )
                .await?,
                &admission_id,
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:_hand_back_post_delivery`
fn hand_back_post_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let taken = world
            .call(
                &call(
                    world,
                    "gateway.session_ingress:_registry",
                    Args::new([authority.clone(), text("post_delivery")]),
                )
                .await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if !taken.is_none() {
            let [part_1, part_2, part_3] = unpack(
                world,
                &item(
                    world,
                    &taken,
                    &slice(world, Val::None, Val::Int(3), Val::None).await?,
                )
                .await?,
            )
            .await?;
            let slots = part_1;
            let route = part_2;
            let entry = part_3;
            world
                .call(
                    &slots,
                    "setdefault",
                    Args::new([route.clone(), entry.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:fire_post_delivery`
fn fire_post_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        if contains(
            world,
            &world.get(&authority, "native_waiters").await?,
            &admission_id,
        )
        .await?
        {
            call(
                world,
                "gateway.session_ingress:_hand_back_post_delivery",
                Args::new([authority.clone(), admission_id.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let taken = world
            .call(
                &call(
                    world,
                    "gateway.session_ingress:_registry",
                    Args::new([authority.clone(), text("post_delivery")]),
                )
                .await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if taken.is_none() {
            return Ok(Val::None);
        }
        let post_delivery_callback_timeout_seconds = world
            .look_up("gateway.platforms.base:_POST_DELIVERY_CALLBACK_TIMEOUT_SECONDS")
            .await?;
        let split_post_delivery_entry = world
            .look_up("gateway.platforms.base:_split_post_delivery_entry")
            .await?;
        let run_post_delivery_callback = world
            .look_up("gateway.platforms.base_post_delivery:run_post_delivery_callback")
            .await?;
        let [part_1, part_2, part_3, part_4, part_5] = unpack(world, &taken).await?;
        let _slots = part_1;
        let _route = part_2;
        let entry = part_3;
        let adapter = part_4;
        let event = part_5;
        let callback = item(
            world,
            &world
                .call(
                    &split_post_delivery_entry,
                    "__call__",
                    Args::new([entry.clone()]),
                )
                .await?,
            &Val::Int(1),
        )
        .await?;
        let scope_6 = world
            .wait(
                call(
                    world,
                    "gateway.session_ingress:_execution_scope",
                    Args::new([authority.clone(), Val::None]),
                )
                .await?,
            )
            .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            let scope_8 = call(
                world,
                "gateway.session_ingress:_adapter_turn",
                Args::new([adapter.clone(), event.clone()]),
            )
            .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                world
                    .wait(
                        world
                            .call(
                                &run_post_delivery_callback,
                                "__call__",
                                Args::new([
                                    callback.clone(),
                                    post_delivery_callback_timeout_seconds.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:pause_notice`
fn pause_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let reason = locals.take("reason");
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        let now = call(world, "time:monotonic", Args::default()).await?;
        if world
            .is_true(&world.get(&live, "pause_notified").await?)
            .await?
            && ((contains(
                world,
                &world
                    .look_up("gateway.session_ingress:_TRANSIENT_PAUSE_REASONS")
                    .await?,
                &reason,
            )
            .await?)
                || (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &now,
                        &world.get(&live, "pause_notified_at").await?,
                    )
                    .await?,
                    &world
                        .look_up("gateway.session_ingress:_PAUSE_RENOTIFY_INTERVAL_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?))
        {
            return Ok(Val::None);
        }
        world.set(&live, "pause_notified_at", now.clone()).await?;
        if equal(world, &reason, &text("runtime_draining")).await? {
            return Ok(text(
                "⏳ Hermes is restarting — your message is saved and will be answered when it is back.",
            ));
        }
        if equal(world, &reason, &text("session_busy")).await? {
            return Ok(text(
                "⏳ Your message is saved and will be answered when the work running in this conversation finishes.",
            ));
        }
        if equal(world, &reason, &text("unknown_execution")).await? {
            let slack = Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    world.get(&live, "source").await?,
                                    text("platform"),
                                    Val::None,
                                ]),
                            )
                            .await?,
                            text("value"),
                            Val::None,
                        ]),
                    )
                    .await?,
                    &text("slack"),
                )
                .await?,
            );
            let discard = if world.is_true(&slack).await? {
                text("/hermes discard")
            } else {
                text("/discard")
            };
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("⏸️ This conversation is paused: a previous turn did not finish when Hermes restarted, and only you know whether to send it again. Your message is saved. Send ");
                shown_1 += &shown(world, &discard, ' ', "").await?;
                shown_1.push_str(" to drop the lost turn and continue (it is not re-run), or /reset to start a fresh conversation.");
                Val::from(shown_1)
            });
        }
        let cause = {
            let mut shown_2 = String::new();
            shown_2.push_str("a queued message could not be re-authorized (");
            shown_2 += &shown(world, &reason, ' ', "").await?;
            shown_2.push_str(")");
            Val::from(shown_2)
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("⏸️ This conversation is paused: ");
            shown_3 += &shown(world, &cause, ' ', "").await?;
            shown_3.push_str(". Your message is saved but will not be answered here. Send /reset to start a fresh conversation, or ask the operator to resume this one.");
            Val::from(shown_3)
        })
    })
}

/// `gateway.session_ingress:execute_admission`
fn execute_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let row = locals.take("row");
        call(
            world,
            "gateway.session_ingress:busy_turn_started",
            Args::new([item(world, &row, &text("admission_id")).await?]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&row, "get", Args::new([text("batch_ids"), Val::tuple([])]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sibling = thing_2;
            call(
                world,
                "gateway.session_ingress:busy_turn_started",
                Args::new([sibling.clone()]),
            )
            .await?;
        }
        let scope_3 = call(
            world,
            "gateway.session_ingress:claimed_turn_trace",
            Args::new([
                item(world, &row, &text("admission_id")).await?,
                world.get(&ref_, "session_id").await?,
            ]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_ingress:_execute_claimed",
                            Args::new([authority.clone(), ref_.clone(), row.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:_execute_claimed`
fn execute_claimed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let row = locals.take("row");
        let raw = world
            .call(
                &authority,
                "take_admission_raw",
                Args::new([item(world, &row, &text("admission_id")).await?]),
            )
            .await?;
        let note_if_unviewed = world
            .look_up("gateway.session_completion_notes:note_if_unviewed")
            .await?;
        let noted = world
            .wait(
                world
                    .call(
                        &note_if_unviewed,
                        "__call__",
                        Args::new([authority.clone(), ref_.clone(), row.clone()]),
                    )
                    .await?,
            )
            .await?;
        if !noted.is_none() {
            return Ok(noted.clone());
        }
        let policy_for_source = world
            .look_up("gateway.session_policy:policy_for_source")
            .await?;
        let mut policy = world
            .call(
                &policy_for_source,
                "__call__",
                Args::new([
                    world.get(&authority, "runner").await?,
                    world
                        .get(
                            &item(
                                world,
                                &world.get(&authority, "sessions").await?,
                                &world.get(&ref_, "session_id").await?,
                            )
                            .await?,
                            "source",
                        )
                        .await?,
                ]),
            )
            .await?;
        if !policy.is_none()
            && (equal(world, &world.get(&policy, "source").await?, &text("cron")).await?)
        {
            let execute = world.look_up("gateway.session_cron:execute").await?;
            return world
                .wait(
                    world
                        .call(
                            &execute,
                            "__call__",
                            Args::new([
                                authority.clone(),
                                ref_.clone(),
                                row.clone(),
                                policy.clone(),
                            ]),
                        )
                        .await?,
                )
                .await;
        }
        let local_policy = policy.clone();
        let managed_policy = world
            .look_up("gateway.session_managed_worker:managed_policy")
            .await?;
        let admit_managed = world
            .look_up("gateway.session_managed_worker:admit_managed")
            .await?;
        policy = world
            .call(
                &managed_policy,
                "__call__",
                Args::new([authority.clone(), ref_.clone()]),
            )
            .await?;
        if !policy.is_none() {
            return world
                .wait(
                    world
                        .call(
                            &admit_managed,
                            "__call__",
                            Args::new([
                                authority.clone(),
                                ref_.clone(),
                                row.clone(),
                                policy.clone(),
                            ]),
                        )
                        .await?,
                )
                .await;
        }
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        let route = world.get(&live, "route").await?;
        let native = Val::Bool(
            contains(
                world,
                &world.get(&authority, "native_waiters").await?,
                &item(world, &row, &text("admission_id")).await?,
            )
            .await?,
        );
        world
            .call(
                &world.get(&authority, "native_waiters").await?,
                "discard",
                Args::new([item(world, &row, &text("admission_id")).await?]),
            )
            .await?;
        let mut event = Val::None;
        if contains(
            world,
            &item(world, &row, &text("payload")).await?,
            &text("native_text_v1"),
        )
        .await?
        {
            event = call(
                world,
                "gateway.session_ingress:restore_native",
                Args::new([
                    item(world, &row, &text("payload")).await?,
                    world.get(&authority, "runner").await?,
                ]),
            )
            .await?;
        } else {
            let restore_attachments = world
                .look_up("gateway.session_ingress_media:restore_attachments")
                .await?;
            event = call(
                world,
                "gateway.session_ingress:MessageEvent",
                Args::default()
                    .with(
                        "text",
                        item(
                            world,
                            &item(world, &row, &text("payload")).await?,
                            &text("text"),
                        )
                        .await?,
                    )
                    .with("source", world.get(&live, "source").await?)
                    .with(
                        "message_id",
                        item(world, &row, &text("admission_id")).await?,
                    )
                    .all_named(
                        &world
                            .call(
                                &restore_attachments,
                                "__call__",
                                Args::new([item(world, &row, &text("payload")).await?]),
                            )
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await?;
            if contains(
                world,
                &item(world, &row, &text("payload")).await?,
                &text("local_automation_v1"),
            )
            .await?
            {
                let restore_local_automation = world
                    .look_up("gateway.session_automation:restore_local_automation")
                    .await?;
                event = world
                    .call(
                        &restore_local_automation,
                        "__call__",
                        Args::new([authority.clone(), ref_.clone(), row.clone()]),
                    )
                    .await?;
            }
        }
        world
            .set(
                &event,
                "_admitted_before_drain",
                Val::Bool(matches!(
                    world.get(&event, "internal").await?,
                    Val::Bool(true)
                )),
            )
            .await?;
        world
            .set(&event, "_adapter_drains_after", native.clone())
            .await?;
        world.set(&event, "_admission_raw", raw.clone()).await?;
        if world.is_true(&world.get(&event, "internal").await?).await?
            && (contains(
                world,
                &world.get(&event, "metadata").await?,
                &text("gateway_session_id"),
            )
            .await?)
        {
            let new_1 = if contains(
                world,
                &item(world, &row, &text("payload")).await?,
                &text("native_text_v1"),
            )
            .await?
            {
                world
                    .call(&authority, "physical_target", Args::new([ref_.clone()]))
                    .await?
            } else {
                item(
                    world,
                    &world.get(&event, "metadata").await?,
                    &text("gateway_session_id"),
                )
                .await?
            };
            put_item(
                world,
                &world.get(&event, "metadata").await?,
                &text("gateway_proven_session_id"),
                new_1,
            )
            .await?;
        }
        let provenance = world
            .call(
                &world
                    .call(
                        &item(world, &row, &text("payload")).await?,
                        "get",
                        Args::new([text("native_text_v1"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("provenance")]),
            )
            .await?;
        let mut home = Val::None;
        if !provenance.is_none() {
            let restore_provenance = world
                .look_up("gateway.session_ingress_context:restore_provenance")
                .await?;
            home = world
                .call(
                    &restore_provenance,
                    "__call__",
                    Args::new([
                        world.get(&authority, "runner").await?,
                        world.get(&event, "source").await?,
                        provenance.clone(),
                    ]),
                )
                .await?;
        }
        let platform = world.look_up("gateway.config:Platform").await?;
        let api_execution = world
            .look_up("gateway.session_api_turn:api_execution")
            .await?;
        let prepare_api_execution = world
            .look_up("gateway.session_api_turn:prepare_api_execution")
            .await?;
        let execution_result = world
            .look_up("gateway.session_results:execution_result")
            .await?;
        let is_api = Val::Bool(
            equal(
                world,
                &world.get(&live, "source.platform").await?,
                &world.get(&platform, "API_SERVER").await?,
            )
            .await?,
        );
        if !(world.is_true(&world.get(&event, "internal").await?).await?
            || world.is_true(&is_api).await?
            || (equal(
                world,
                &world.get(&live, "source.platform").await?,
                &world.get(&platform, "LOCAL").await?,
            )
            .await?))
        {
            world
                .set(
                    &event,
                    "_claimed_owner",
                    Val::tuple([
                        world.get(&ref_, "session_id").await?,
                        item(world, &row, &text("generation")).await?,
                    ]),
                )
                .await?;
        }
        let author = world
            .call(
                &world.get(&event, "metadata").await?,
                "get",
                Args::new([text("turn_author")]),
            )
            .await?;
        let author_token = world
            .call(
                &world
                    .look_up("gateway.session_ingress:admission_author")
                    .await?,
                "set",
                Args::new([if !author.is_none() {
                    author.clone()
                } else {
                    call(
                        world,
                        "gateway.session_ingress:row_turn_author",
                        Args::new([local_policy.clone(), row.clone()]),
                    )
                    .await?
                }]),
            )
            .await?;
        let is_viewer_input = world
            .look_up("gateway.session_operator:is_viewer_input")
            .await?;
        let viewer_token = world
            .call(
                &world.look_up("gateway.session_ingress:viewer_turn").await?,
                "set",
                Args::new([
                    if world
                        .is_true(
                            &world
                                .call(&is_viewer_input, "__call__", Args::new([row.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        live.clone()
                    } else {
                        Val::None
                    },
                ]),
            )
            .await?;
        let payload = item(world, &row, &text("payload")).await?;
        if (world
            .call(
                &world
                    .look_up("gateway.session_ingress:admission_author")
                    .await?,
                "get",
                Args::default(),
            )
            .await?
            .is_none())
            && !(world
                .is_true(
                    &world
                        .call(&payload, "get", Args::new([text("unattended")]))
                        .await?,
                )
                .await?)
            && (!contains(world, &payload, &text("kanban_card_v1")).await?)
            && (world
                .is_true(
                    &world
                        .call(&is_viewer_input, "__call__", Args::new([row.clone()]))
                        .await?,
                )
                .await?
                || (contains(world, &payload, &text("native_text_v1")).await?))
        {
            let claimed_goal_reply = world
                .look_up("gateway.session_queue_batch:claimed_goal_reply")
                .await?;
            world
                .set(
                    &event,
                    "_goal_reply",
                    world
                        .call(&claimed_goal_reply, "__call__", Args::new([row.clone()]))
                        .await?,
                )
                .await?;
        } else {
            world.set(&event, "_goal_reply", Val::tuple([])).await?;
        }
        let api_token = world
            .call(&api_execution, "set", Args::new([Val::None]))
            .await?;
        let captured = NewDict::default().done();
        let result_token = world
            .call(&execution_result, "set", Args::new([captured.clone()]))
            .await?;
        let token = world
            .call(
                &world
                    .look_up("gateway.session_ingress:executing_admission")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        world
            .set(&event, "_turn_marker_handoff", Val::Bool(true))
            .await?;
        let mut handed = Val::Bool(false);
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "gateway.session_ingress:_admission_scope",
                Args::new([
                    authority.clone(),
                    ref_.clone(),
                    home.clone(),
                    row.clone(),
                    event.clone(),
                    captured.clone(),
                ]),
            )
            .await?;
            enter_async(world, &scope_3).await?;
            let done_4 = block(async {
                if world.is_true(&is_api).await? {
                    let prepared = world
                        .call(
                            &prepare_api_execution,
                            "__call__",
                            Args::new([
                                authority.clone(),
                                ref_.clone(),
                                item(world, &row, &text("payload")).await?,
                            ]),
                        )
                        .await?;
                    world
                        .call(&api_execution, "set", Args::new([prepared.clone()]))
                        .await?;
                    if world
                        .is_instance(
                            &world.get(&event, "text").await?,
                            &world.name("builtins:list")?,
                        )
                        .await?
                    {
                        world
                            .set(
                                &event,
                                "text",
                                world
                                    .call(
                                        &text("\n"),
                                        "join",
                                        Args::new([list({
                                            let mut all_5 = Vec::new();
                                            let mut each_6 = Each::of(
                                                world,
                                                &item(world, &prepared, &text("content")).await?,
                                            )
                                            .await?;
                                            while let Some(thing_7) = each_6.next(world).await? {
                                                let part = thing_7;
                                                if !(equal(
                                                    world,
                                                    &world
                                                        .call(
                                                            &part,
                                                            "get",
                                                            Args::new([text("type")]),
                                                        )
                                                        .await?,
                                                    &text("text"),
                                                )
                                                .await?)
                                                {
                                                    continue;
                                                }
                                                all_5
                                                    .push(item(world, &part, &text("text")).await?);
                                            }
                                            all_5
                                        })]),
                                    )
                                    .await?,
                            )
                            .await?;
                    }
                    world
                        .set(&event, "allow_gateway_control", Val::Bool(false))
                        .await?;
                    world.set(&event, "internal", Val::Bool(true)).await?;
                }
                let mut response = Val::None;
                let scope_8 = call(
                    world,
                    "gateway.session_ingress:_adapter_turn",
                    Args::new([
                        world
                            .call(
                                &world.get(&authority, "runner").await?,
                                "_adapter_for_source",
                                Args::new([world.get(&event, "source").await?]),
                            )
                            .await?,
                        event.clone(),
                    ]),
                )
                .await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    let scope_10 = call(
                        world,
                        "gateway.session_ingress:_wait_evidence",
                        Args::new([
                            authority.clone(),
                            ref_.clone(),
                            row.clone(),
                            world.get(&live, "source").await?,
                            event.clone(),
                        ]),
                    )
                    .await?;
                    enter(world, &scope_10).await?;
                    let done_11 = block(async {
                        response = world
                            .wait(
                                world
                                    .call(
                                        &world.get(&authority, "runner").await?,
                                        "_handle_message",
                                        Args::new([event.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_10, done_11).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_8, done_9).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                let mut result = world
                    .call(
                        &captured,
                        "get",
                        Args::new([
                            text("terminal_result"),
                            world
                                .call(&captured, "get", Args::new([text("result")]))
                                .await?,
                        ]),
                    )
                    .await?;
                if result.is_none() {
                    result = {
                        let new_12 = NewDict::default();
                        new_12.put(text("final_response"), {
                            let first_13 = response.clone();
                            if world.is_true(&first_13).await? {
                                first_13
                            } else {
                                text("")
                            }
                        });
                        new_12.put(text("messages"), list(vec![]));
                        new_12.done()
                    };
                    if world.is_true(&is_api).await?
                        || matches!(
                            world
                                .call(
                                    &item(world, &row, &text("payload")).await?,
                                    "get",
                                    Args::new([text("finite")])
                                )
                                .await?,
                            Val::Bool(true)
                        ) && !(world
                            .is_true(&world.call(&event, "get_command", Args::default()).await?)
                            .await?)
                    {
                        result = {
                            let new_14 = NewDict::default();
                            new_14.put(text("final_response"), text(""));
                            new_14.put(text("messages"), list(vec![]));
                            new_14.put(text("failed"), Val::Bool(true));
                            new_14.put(text("completed"), Val::Bool(false));
                            new_14.put(text("error"), {
                                let first_15 = response.clone();
                                if world.is_true(&first_15).await? {
                                    first_15
                                } else {
                                    text("The admitted turn failed.")
                                }
                            });
                            new_14.done()
                        };
                    }
                }
                let new_18 = {
                    let new_16 = NewDict::default();
                    new_16.put(text("result"), result.clone());
                    new_16.put(
                        text("usage"),
                        world
                            .call(
                                &captured,
                                "get",
                                Args::new([text("usage"), NewDict::default().done()]),
                            )
                            .await?,
                    );
                    new_16
                        .all(
                            &if contains(world, &captured, &text("session_usage")).await? {
                                {
                                    let new_17 = NewDict::default();
                                    new_17.put(
                                        text("session_usage"),
                                        item(world, &captured, &text("session_usage")).await?,
                                    );
                                    new_17.done()
                                }
                            } else {
                                NewDict::default().done()
                            },
                            world,
                        )
                        .await?;
                    new_16.done()
                };
                put_item(
                    world,
                    &world.get(&authority, "pending_results").await?,
                    &item(world, &row, &text("admission_id")).await?,
                    new_18,
                )
                .await?;
                if !world.is_true(&is_api).await? && world.is_true(&response).await? {
                    let adapter = world
                        .call(
                            &world.get(&authority, "runner").await?,
                            "_adapter_for_source",
                            Args::new([world.get(&event, "source").await?]),
                        )
                        .await?;
                    if !adapter.is_none() {
                        let delivery = Val::tuple([
                            adapter.clone(),
                            event.clone(),
                            world.get(&live, "route").await?,
                            response.clone(),
                            home.clone(),
                        ]);
                        if world.is_true(&native).await? {
                            let new_19 = delivery.clone();
                            put_item(
                                world,
                                &call(
                                    world,
                                    "gateway.session_ingress:waiter_replies",
                                    Args::new([authority.clone()]),
                                )
                                .await?,
                                &item(world, &row, &text("admission_id")).await?,
                                new_19,
                            )
                            .await?;
                        } else {
                            let new_20 = delivery.clone();
                            put_item(
                                world,
                                &world.get(&authority, "pending_deliveries").await?,
                                &item(world, &row, &text("admission_id")).await?,
                                new_20,
                            )
                            .await?;
                        }
                    }
                }
                handed = Val::Bool(true);
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_ingress:_hand_over_turn_marker",
                            Args::new([
                                authority.clone(),
                                item(world, &row, &text("admission_id")).await?,
                                event.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                return Ok(Flow::Return(response.clone()));
            })
            .await;
            match leave_async(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_21 = block(async {
            if !world.is_true(&native).await? {
                call(
                    world,
                    "gateway.session_ingress:_take_post_delivery",
                    Args::new([
                        authority.clone(),
                        item(world, &row, &text("admission_id")).await?,
                        event.clone(),
                        route.clone(),
                    ]),
                )
                .await?;
            }
            if !world.is_true(&handed).await? {
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_ingress:_release_turn_marker",
                            Args::new([authority.clone(), event.clone()]),
                        )
                        .await?,
                    )
                    .await?;
            }
            world
                .call(
                    &world
                        .look_up("gateway.session_ingress:executing_admission")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            world
                .call(
                    &execution_result,
                    "reset",
                    Args::new([result_token.clone()]),
                )
                .await?;
            world
                .call(&api_execution, "reset", Args::new([api_token.clone()]))
                .await?;
            world
                .call(
                    &world
                        .look_up("gateway.session_ingress:admission_author")
                        .await?,
                    "reset",
                    Args::new([author_token.clone()]),
                )
                .await?;
            world
                .call(
                    &world.look_up("gateway.session_ingress:viewer_turn").await?,
                    "reset",
                    Args::new([viewer_token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_21 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:deliver_settled`
fn deliver_settled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let mut held = world
            .call(
                &call(
                    world,
                    "gateway.session_ingress:_held_markers",
                    Args::new([authority.clone()]),
                )
                .await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        let mut delivery = world
            .call(
                &world.get(&authority, "pending_deliveries").await?,
                "get",
                Args::new([admission_id.clone()]),
            )
            .await?;
        if !delivery.is_none()
            && (contains(
                world,
                &world.get(&authority, "native_waiters").await?,
                &admission_id,
            )
            .await?)
        {
            world
                .call(
                    &world.get(&authority, "native_waiters").await?,
                    "discard",
                    Args::new([admission_id.clone()]),
                )
                .await?;
            call(
                world,
                "gateway.session_ingress:_hand_back_post_delivery",
                Args::new([authority.clone(), admission_id.clone()]),
            )
            .await?;
            world
                .call(
                    &world.get(&authority, "pending_deliveries").await?,
                    "pop",
                    Args::new([admission_id.clone()]),
                )
                .await?;
            let adopter = world
                .call(
                    &call(
                        world,
                        "gateway.session_ingress:_marker_adopters",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                    "get",
                    Args::new([admission_id.clone()]),
                )
                .await?;
            if !adopter.is_none() {
                call(
                    world,
                    "gateway.session_ingress:_hand_back_delivery_choice",
                    Args::new([item(world, &delivery, &Val::Int(1)).await?, adopter.clone()]),
                )
                .await?;
            }
            if !held.is_none() && !adopter.is_none() {
                call(
                    world,
                    "gateway.session_ingress:_move_marker",
                    Args::new([held.clone(), adopter.clone()]),
                )
                .await?;
                world
                    .set(
                        &adopter,
                        "_hermes_run_generation",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([held.clone(), text("_hermes_run_generation"), Val::None]),
                        )
                        .await?,
                    )
                    .await?;
                held = Val::None;
            }
            delivery = Val::None;
        }
        if delivery.is_none() {
            if !held.is_none() {
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_ingress:_release_turn_marker",
                            Args::new([authority.clone(), held.clone()]),
                        )
                        .await?,
                    )
                    .await?;
            }
            world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress:close_settled_turn",
                        Args::new([authority.clone(), admission_id.clone()]),
                    )
                    .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3, part_4, part_5] = unpack(world, &delivery).await?;
        let adapter = part_1;
        let event = part_2;
        let session_key = part_3;
        let response = part_4;
        let home = part_5;
        let mut delivered = Val::Bool(false);
        let mut done_6 = block(async {
            let scope_7 = world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress:_execution_scope",
                        Args::new([authority.clone(), home.clone()]),
                    )
                    .await?,
                )
                .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                let scope_9 = call(
                    world,
                    "gateway.session_ingress:_adapter_turn",
                    Args::new([adapter.clone(), event.clone()]),
                )
                .await?;
                enter(world, &scope_9).await?;
                let done_10 = block(async {
                    delivered = world
                        .wait(
                            call(
                                world,
                                "gateway.session_ingress:deliver_response",
                                Args::new([
                                    adapter.clone(),
                                    event.clone(),
                                    session_key.clone(),
                                    response.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_9, done_10).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_6 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_ingress:logger").await?,
                            "exception",
                            Args::new([
                                text("Delivery of settled admission %s failed"),
                                admission_id.clone(),
                            ])
                            .with("exc_info", error_11.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_12 = block(async {
            world
                .call(
                    &world.get(&authority, "pending_deliveries").await?,
                    "pop",
                    Args::new([admission_id.clone(), Val::None]),
                )
                .await?;
            world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress:_release_turn_marker",
                        Args::new([authority.clone(), event.clone()]),
                    )
                    .await?,
                )
                .await?;
            world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress:close_producer_turn",
                        Args::new([
                            authority.clone(),
                            admission_id.clone(),
                            if world.is_true(&delivered).await? {
                                world
                                    .get(
                                        &world
                                            .look_up("gateway.session_ingress:ProcessingOutcome")
                                            .await?,
                                        "SUCCESS",
                                    )
                                    .await?
                            } else {
                                world
                                    .get(
                                        &world
                                            .look_up("gateway.session_ingress:ProcessingOutcome")
                                            .await?,
                                        "FAILURE",
                                    )
                                    .await?
                            },
                        ]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_12 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:dispatch_shared_busy`
fn dispatch_shared_busy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let event = locals.shared("event");
        let session_key = locals.shared("session_key");
        let durable = locals.take("durable");
        let value_1 = Val::Bool(true);
        let new_2 = value_1.clone();
        world.set(&event.get(), "_producer_delivery", new_2).await?;
        let new_3 = value_1.clone();
        world.set(&event.get(), "_busy_observed", new_3).await?;
        let delivery_event = Shared::of(
            call(
                world,
                "gateway.session_ingress:replace",
                Args::new([event.get()]).with(
                    "source",
                    call(
                        world,
                        "gateway.session_ingress:replace_source",
                        Args::new([world.get(&event.get(), "source").await?]),
                    )
                    .await?,
                ),
            )
            .await?,
        );
        let accepted = Shared::of(
            world
                .call(
                    &call(world, "asyncio:get_running_loop", Args::default()).await?,
                    "create_future",
                    Args::default(),
                )
                .await?,
        );
        let committed = world
            .call(
                &call(world, "asyncio:get_running_loop", Args::default()).await?,
                "create_future",
                Args::default(),
            )
            .await?;
        let observe = world.closure(
            "gateway.session_ingress:dispatch_shared_busy.<locals>.observe",
            &["async"],
            dispatch_shared_busy_observe,
            vec![],
            &[
                ("accepted", &accepted),
                ("adapter", &adapter),
                ("delivery_event", &delivery_event),
                ("event", &event),
                ("session_key", &session_key),
            ],
        );
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &world
                            .look_up("gateway.session_ingress:busy_acceptance")
                            .await?,
                        "set",
                        Args::new([accepted.get()]),
                    )
                    .await?,
                world
                    .call(
                        &world.look_up("gateway.session_ingress:busy_commit").await?,
                        "set",
                        Args::new([committed.clone()]),
                    )
                    .await?,
            ]),
        )
        .await?;
        let token = part_4;
        let commit_token = part_5;
        let mut task = Val::None;
        let done_6 = block(async {
            let new_7 = world.get(&event.get(), "raw_message").await?;
            world
                .set(&delivery_event.get(), "_admission_raw", new_7)
                .await?;
            let scope_8 = call(
                world,
                "gateway.session_ingress:_adapter_turn",
                Args::new([adapter.get(), delivery_event.get()]),
            )
            .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                task = call(
                    world,
                    "asyncio:create_task",
                    Args::new([world.call(&observe, "__call__", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_10 = block(async {
            world
                .call(
                    &world
                        .look_up("gateway.session_ingress:busy_acceptance")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            world
                .call(
                    &world.look_up("gateway.session_ingress:busy_commit").await?,
                    "reset",
                    Args::new([commit_token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_10 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.get(&adapter.get(), "_background_tasks").await?,
                "add",
                Args::new([task.clone()]),
            )
            .await?;
        world
            .call(
                &task,
                "add_done_callback",
                Args::new([world
                    .get(&adapter.get(), "_background_tasks.discard")
                    .await?]),
            )
            .await?;
        let mut done_11 = block(async {
            world
                .wait(
                    call(
                        world,
                        "asyncio:wait",
                        Args::new([set(world, vec![accepted.get(), task.clone()]).await?]).with(
                            "return_when",
                            world.look_up("asyncio:FIRST_COMPLETED").await?,
                        ),
                    )
                    .await?,
                )
                .await?;
            if world.is_true(&durable).await?
                && !(world
                    .is_true(&world.call(&task, "done", Args::default()).await?)
                    .await?)
            {
                world
                    .wait(
                        call(
                            world,
                            "asyncio:wait",
                            Args::new([set(world, vec![committed.clone(), task.clone()]).await?])
                                .with(
                                    "return_when",
                                    world.look_up("asyncio:FIRST_COMPLETED").await?,
                                ),
                        )
                        .await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_11 {
            let error_12 = error_12.clone();
            if takes(
                world,
                &error_12,
                &world.look_up("asyncio:CancelledError").await?,
            )
            .await?
            {
                done_11 = block(async {
                    if !(world
                        .is_true(&world.call(&accepted.get(), "done", Args::default()).await?)
                        .await?)
                    {
                        world.call(&task, "cancel", Args::default()).await?;
                    }
                    return Err(error_12.clone());
                })
                .await;
            }
        }
        match done_11? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(&world.call(&task, "done", Args::default()).await?)
            .await?
        {
            world.call(&task, "result", Args::default()).await?;
        } else if !(world
            .is_true(&world.call(&committed, "done", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "gateway.session_ingress:_hold_until_committed",
                Args::new([adapter.get(), committed.clone(), task.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress:dispatch_shared_busy.<locals>.observe`
fn dispatch_shared_busy_observe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let accepted = locals.shared("accepted");
        let adapter = locals.shared("adapter");
        let delivery_event = locals.shared("delivery_event");
        let event = locals.shared("event");
        let session_key = locals.shared("session_key");
        let new_1 = Val::Bool(
            !call(
                world,
                "builtins:getattr",
                Args::new([adapter.get(), text("gateway_runner"), Val::None]),
            )
            .await?
            .is_none(),
        );
        world
            .set(&event.get(), "_turn_marker_handoff", new_1)
            .await?;
        let mut delivered = Val::Bool(false);
        let mut done_2 = block(async {
            let response = world
                .wait(
                    world
                        .call(&adapter.get(), "_message_handler", Args::new([event.get()]))
                        .await?,
                )
                .await?;
            call(
                world,
                "gateway.session_ingress:_move_marker",
                Args::new([event.get(), delivery_event.get()]),
            )
            .await?;
            let new_3 = world.get(&event.get(), "_turn_marker_handoff").await?;
            world
                .set(&delivery_event.get(), "_turn_marker_handoff", new_3)
                .await?;
            call(
                world,
                "gateway.session_ingress:_hand_back_delivery_choice",
                Args::new([event.get(), delivery_event.get()]),
            )
            .await?;
            delivered = world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress:deliver_response",
                        Args::new([
                            adapter.get(),
                            delivery_event.get(),
                            session_key.get(),
                            response.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_2 = block(async {
                    if !(world
                        .is_true(&world.call(&accepted.get(), "done", Args::default()).await?)
                        .await?)
                    {
                        return Err(error_4.clone());
                    }
                    world
                        .call(
                            &world.look_up("gateway.session_ingress:logger").await?,
                            "error",
                            Args::new([
                                text("[%s] Queued busy follow-up failed: %s"),
                                world.get(&adapter.get(), "name").await?,
                                exc.clone(),
                            ])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    world
                        .wait(
                            world
                                .call(
                                    &adapter.get(),
                                    "_notify_turn_error",
                                    Args::new([delivery_event.get(), exc.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_5 = block(async {
            call(
                world,
                "gateway.session_ingress:settle_busy_arrival",
                Args::new([event.get()]),
            )
            .await?;
            world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress:close_observed_turn",
                        Args::new([event.get(), delivered.clone()]),
                    )
                    .await?,
                )
                .await?;
            world
                .wait(
                    world
                        .call(
                            &adapter.get(),
                            "_release_turn_marker",
                            Args::new([delivery_event.get()]),
                        )
                        .await?,
                )
                .await?;
            world
                .wait(
                    world
                        .call(
                            &adapter.get(),
                            "_release_turn_marker",
                            Args::new([event.get()]),
                        )
                        .await?,
                )
                .await?;
            world
                .wait(
                    call(
                        world,
                        "gateway.session_ingress:_run_own_post_delivery",
                        Args::new([adapter.get(), session_key.get(), event.get()]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_ingress:admit_message", admit_message),
    code!("gateway.session_ingress:_marker_adopters", marker_adopters),
    code!(
        "gateway.session_ingress:_hand_over_turn_marker",
        hand_over_turn_marker
    ),
    code!(
        "gateway.session_ingress:_hand_back_delivery_choice",
        hand_back_delivery_choice
    ),
    code!("gateway.session_ingress:_move_marker", move_marker),
    code!("gateway.session_ingress:_held_markers", held_markers),
    code!("gateway.session_ingress:_registry", registry),
    code!("gateway.session_ingress:waiter_replies", waiter_replies),
    code!(
        "gateway.session_ingress:retain_unsettled_delivery",
        retain_unsettled_delivery
    ),
    code!("gateway.session_ingress:deliver_resolved", deliver_resolved),
    code!(
        "gateway.session_ingress:_take_post_delivery",
        take_post_delivery
    ),
    code!(
        "gateway.session_ingress:_hand_back_post_delivery",
        hand_back_post_delivery
    ),
    code!(
        "gateway.session_ingress:fire_post_delivery",
        fire_post_delivery
    ),
    code!("gateway.session_ingress:pause_notice", pause_notice),
    code!(
        "gateway.session_ingress:execute_admission",
        execute_admission
    ),
    code!("gateway.session_ingress:_execute_claimed", execute_claimed),
    code!("gateway.session_ingress:deliver_settled", deliver_settled),
    code!(
        "gateway.session_ingress:dispatch_shared_busy",
        dispatch_shared_busy
    ),
];
