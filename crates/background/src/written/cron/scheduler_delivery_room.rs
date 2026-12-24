//! `cron.scheduler_delivery_room` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_delivery_room:parse_room_deliver_token`
fn parse_room_deliver_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let raw = world
            .call(
                &{
                    let first_1 = part.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.call(&raw, "lower", Args::default()).await?,
                        "startswith",
                        Args::new([world
                            .look_up("cron.scheduler_delivery_room:_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let rest = world
            .call(
                &item(
                    world,
                    &raw,
                    &slice(
                        world,
                        call(
                            world,
                            "builtins:len",
                            Args::new([world
                                .look_up("cron.scheduler_delivery_room:_PREFIX")
                                .await?]),
                        )
                        .await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("cron.scheduler_delivery_room:_ROOM_TOKEN_RE")
                                .await?,
                            "fullmatch",
                            Args::new([rest.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                rest.clone()
            } else {
                text("")
            },
        )
    })
}

/// `cron.scheduler_delivery_room:resolve_room_target`
fn resolve_room_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let address = locals.take("address");
        if !world.is_true(&address).await? {
            world.call(&world.look_up("cron.scheduler_delivery_room:logger").await?, "warning", Args::new([text("Job '%s': malformed room delivery target (expected room:<room_id>[@<profile>])"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?;
            return Ok(Val::None);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("platform"),
                world
                    .look_up("cron.scheduler_delivery_room:ROOM_PLATFORM")
                    .await?,
            );
            new_1.put(text("chat_id"), address.clone());
            new_1.put(text("thread_id"), Val::None);
            new_1.done()
        })
    })
}

/// `cron.scheduler_delivery_room:_room_stores`
fn room_stores(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let mut home = Val::None;
        if world.is_true(&profile).await? {
            let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
            home = world
                .call(&get_profile_dir, "__call__", Args::new([profile.clone()]))
                .await?;
        } else {
            home = world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?;
        }
        Ok(Val::tuple([
            Val::tuple([home.clone(), text("profile")]),
            Val::tuple([
                world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                text("shared"),
            ]),
        ]))
    })
}

/// `cron.scheduler_delivery_room:_handle`
fn handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let open_persistence = world
            .look_up("persistence_assembly:open_persistence")
            .await?;
        let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
        let scope_1 = world
            .call(
                &open_persistence,
                "__call__",
                Args::new([world
                    .call(
                        &profile_scope,
                        "__call__",
                        Args::default().with("home", item(world, &store, &Val::Int(0)).await?),
                    )
                    .await?]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let handle = entered_3;
            locals.give(handle.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery_room:_find_room_store`
fn find_room_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let room_id = locals.take("room_id");
        let profile = locals.take("profile");
        let default_db_path = world
            .look_up("gateway.hosted_rooms:default_db_path")
            .await?;
        let probe_hosted_room = world
            .look_up("gateway.hosted_rooms:probe_hosted_room")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "cron.scheduler_delivery_room:_room_stores",
                Args::new([profile.clone()]),
            )
            .await?,
        )
        .await?;
        let session_store = part_1;
        let shared_store = part_2;
        if world
            .is_true(
                &call(
                    world,
                    "cron.scheduler_delivery_room:_serves",
                    Args::new([session_store.clone(), room_id.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(session_store.clone());
        }
        let scope_3 = call(
            world,
            "cron.scheduler_delivery_room:_handle",
            Args::new([shared_store.clone()]),
        )
        .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let handle = entered_5;
            if !(world
                .is_true(
                    &world
                        .call(
                            &probe_hosted_room,
                            "__call__",
                            Args::new([handle.clone()])
                                .with("placement", item(world, &shared_store, &Val::Int(1)).await?)
                                .with("room_id", room_id.clone()),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let handed_room_ids = world
            .look_up("gateway.hosted_rooms_gateway_import:handed_room_ids")
            .await?;
        let shared_file = world
            .call(&default_db_path, "__call__", Args::default())
            .await?;
        let root_store = Val::tuple([world.get(&shared_file, "parent").await?, text("profile")]);
        if (contains(
            world,
            &world
                .call(
                    &handed_room_ids,
                    "__call__",
                    Args::new([shared_file.clone()]),
                )
                .await?,
            &room_id,
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler_delivery_room:_serves",
                        Args::new([root_store.clone(), room_id.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(root_store.clone());
        }
        Ok(shared_store.clone())
    })
}

/// `cron.scheduler_delivery_room:_serves`
fn serves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let room_id = locals.take("room_id");
        let probe_hosted_room = world
            .look_up("gateway.hosted_rooms:probe_hosted_room")
            .await?;
        let probe_native_room_owner = world
            .look_up("gateway.session_hosted_service:probe_native_room_owner")
            .await?;
        let scope_1 = call(
            world,
            "cron.scheduler_delivery_room:_handle",
            Args::new([store.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let handle = entered_3;
            return Ok(Flow::Return({
                let first_4 = world
                    .call(
                        &probe_hosted_room,
                        "__call__",
                        Args::new([handle.clone()])
                            .with("placement", item(world, &store, &Val::Int(1)).await?)
                            .with("room_id", room_id.clone()),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    world
                        .call(
                            &probe_native_room_owner,
                            "__call__",
                            Args::new([handle.clone()]).with("room_id", room_id.clone()),
                        )
                        .await?
                } else {
                    first_4
                }
            }));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery_room:deliver_to_room`
fn deliver_to_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let content = locals.take("content");
        let address = locals.take("address");
        let for_failure = locals.take("for_failure");
        let redact_cron_payload = world
            .look_up("cron.scheduler_delivery:_redact_cron_payload")
            .await?;
        let post_scheduled_message = world
            .look_up("gateway.hosted_room_context:post_scheduled_message")
            .await?;
        let authorityconflicterror = world
            .look_up("gateway.hosted_rooms:AuthorityConflictError")
            .await?;
        let persistenceerror = world.look_up("persistence:PersistenceError").await?;
        let target = {
            let mut shown_1 = String::new();
            shown_1.push_str("room:");
            shown_1 += &shown(world, &address, ' ', "").await?;
            Val::from(shown_1)
        };
        let match_ = world
            .call(
                &world
                    .look_up("cron.scheduler_delivery_room:_ROOM_TOKEN_RE")
                    .await?,
                "fullmatch",
                Args::new([address.clone()]),
            )
            .await?;
        if match_.is_none() {
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &target, ' ', "").await?;
                shown_2.push_str(": malformed room delivery target");
                Val::from(shown_2)
            });
        }
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&match_, "group", Args::new([text("room")]))
                    .await?,
                world
                    .call(&match_, "group", Args::new([text("profile")]))
                    .await?,
            ]),
        )
        .await?;
        let room_id = part_3;
        let profile = part_4;
        let profile_exists = world.look_up("hermes_cli.profiles:profile_exists").await?;
        if world.is_true(&profile).await?
            && !(world
                .is_true(
                    &world
                        .call(&profile_exists, "__call__", Args::new([profile.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok({
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &target, ' ', "").await?;
                shown_5.push_str(": no profile named ");
                shown_5 += &shown(world, &profile, 'r', "").await?;
                shown_5.push_str(" on this machine (Room settings shows the exact target)");
                Val::from(shown_5)
            });
        }
        let mut done_6 = block(async {
            let store = call(
                world,
                "cron.scheduler_delivery_room:_find_room_store",
                Args::new([room_id.clone(), profile.clone()]),
            )
            .await?;
            if store.is_none() {
                return Ok(Flow::Return({
                    let mut shown_7 = String::new();
                    shown_7 += &shown(world, &target, ' ', "").await?;
                    shown_7.push_str(": no live Group Chat with that id on this machine");
                    Val::from(shown_7)
                }));
            }
            let job_id = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_8 = world.call(&job, "get", Args::new([text("id")])).await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        text("job")
                    }
                }]),
            )
            .await?;
            let run_key = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_9 = world
                        .call(&job, "get", Args::new([text("execution_id")]))
                        .await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        world
                            .call(
                                &job,
                                "setdefault",
                                Args::new([
                                    text("_room_run_key"),
                                    world
                                        .get(
                                            &call(world, "uuid:uuid4", Args::default()).await?,
                                            "hex",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?
                    }
                }]),
            )
            .await?;
            let mut event = Val::None;
            let scope_10 = call(
                world,
                "cron.scheduler_delivery_room:_handle",
                Args::new([store.clone()]),
            )
            .await?;
            let entered_12 = enter(world, &scope_10).await?;
            let done_11 = block(async {
                let handle = entered_12;
                event = world
                    .call(
                        &post_scheduled_message,
                        "__call__",
                        Args::new([handle.clone()])
                            .with("placement", item(world, &store, &Val::Int(1)).await?)
                            .with("room_id", room_id.clone())
                            .with("job_id", job_id.clone())
                            .with(
                                "job_name",
                                world
                                    .call(
                                        &redact_cron_payload,
                                        "__call__",
                                        Args::new([
                                            call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_13 = world
                                                        .call(
                                                            &job,
                                                            "get",
                                                            Args::new([text("name")]),
                                                        )
                                                        .await?;
                                                    if world.is_true(&first_13).await? {
                                                        first_13
                                                    } else {
                                                        job_id.clone()
                                                    }
                                                }]),
                                            )
                                            .await?,
                                            text("job name"),
                                        ]),
                                    )
                                    .await?,
                            )
                            .with("run_key", run_key.clone())
                            .with(
                                "text",
                                world
                                    .call(
                                        &redact_cron_payload,
                                        "__call__",
                                        Args::new([content.clone(), text("room payload")]),
                                    )
                                    .await?,
                            )
                            .with("notice", for_failure.clone()),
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
            world
                .call(
                    &world.look_up("cron.scheduler_delivery_room:logger").await?,
                    "info",
                    Args::new([
                        text("Job '%s': %s Group Chat %s (seq %s)"),
                        job_id.clone(),
                        if world
                            .is_true(
                                &world
                                    .call(&event, "get", Args::new([text("idempotent")]))
                                    .await?,
                            )
                            .await?
                        {
                            text("already posted this run to")
                        } else {
                            text("posted to")
                        },
                        room_id.clone(),
                        world.call(&event, "get", Args::new([text("seq")])).await?,
                    ]),
                )
                .await?;
            return Ok(Flow::Return(Val::None));
        })
        .await;
        if let Err(error_14) = &done_6 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &authorityconflicterror).await? {
                let exc = Val::from(error_14.clone());
                done_6 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_15 = String::new();
                        shown_15 += &shown(world, &target, ' ', "").await?;
                        shown_15.push_str(" delivery failed: ");
                        shown_15 += &shown(world, &exc, ' ', "").await?;
                        shown_15.push_str(" ");
                        shown_15 += &shown(
                            world,
                            &call(
                                world,
                                "cron.scheduler_delivery_room:_profile_hint",
                                Args::new([room_id.clone(), profile.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_15)
                    }));
                })
                .await;
            } else if takes(
                world,
                &error_14,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                    persistenceerror.clone(),
                ]),
            )
            .await?
            {
                let exc = Val::from(error_14.clone());
                done_6 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_16 = String::new();
                        shown_16 += &shown(world, &target, ' ', "").await?;
                        shown_16.push_str(" delivery failed: ");
                        shown_16 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_16)
                    }));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery_room:_profile_hint`
fn profile_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let room_id = locals.take("room_id");
        let profile = locals.take("profile");
        let lead = if world.is_true(&profile).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("@");
                shown_1 += &shown(world, &profile, ' ', "").await?;
                shown_1.push_str(" does not host it. ");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &lead, ' ', "").await?;
            shown_2.push_str("If a profile's gateway hosts this room, deliver to room:");
            shown_2 += &shown(world, &room_id, ' ', "").await?;
            shown_2.push_str("@<that profile> (Room settings shows the exact target).");
            Val::from(shown_2)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_delivery_room:parse_room_deliver_token",
        parse_room_deliver_token
    ),
    code!(
        "cron.scheduler_delivery_room:resolve_room_target",
        resolve_room_target
    ),
    code!("cron.scheduler_delivery_room:_room_stores", room_stores),
    code!("cron.scheduler_delivery_room:_handle", handle),
    code!(
        "cron.scheduler_delivery_room:_find_room_store",
        find_room_store
    ),
    code!("cron.scheduler_delivery_room:_serves", serves),
    code!(
        "cron.scheduler_delivery_room:deliver_to_room",
        deliver_to_room
    ),
    code!("cron.scheduler_delivery_room:_profile_hint", profile_hint),
];
