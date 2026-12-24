//! `gateway.session_ingress_media` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_ingress_media:drop_capture_lease`
fn drop_capture_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let scope = locals.take("scope");
        let held = if !scope.is_none() {
            scope.clone()
        } else {
            world
                .call(
                    &world
                        .look_up("gateway.session_ingress_media:_lease_scope")
                        .await?,
                    "get",
                    Args::default(),
                )
                .await?
        };
        if !world.is_true(&held).await? {
            return Ok(Val::None);
        }
        let scope_1 = world
            .look_up("gateway.session_ingress_media:_lease_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 = Each::of(
                world,
                &list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &held).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let path_2 = thing_7;
                        if !(paths.is_none() || (contains(world, &paths, &path_2).await?)) {
                            continue;
                        }
                        all_5.push(path_2.clone());
                    }
                    all_5
                }),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let path = thing_4;
                world
                    .call(&held, "remove", Args::new([path.clone()]))
                    .await?;
                call(
                    world,
                    "gateway.session_ingress_media:_touch",
                    Args::new([path.clone()]),
                )
                .await?;
                let own_8 = world
                    .look_up("gateway.session_ingress_media:_leases")
                    .await?;
                let index_9 = path.clone();
                let new = change(
                    world,
                    Op::Sub,
                    &item(world, &own_8, &index_9).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_8, &index_9, new).await?;
                if ordered(
                    world,
                    &item(
                        world,
                        &world
                            .look_up("gateway.session_ingress_media:_leases")
                            .await?,
                        &path,
                    )
                    .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    remove_item(
                        world,
                        &world
                            .look_up("gateway.session_ingress_media:_leases")
                            .await?,
                        &path,
                    )
                    .await?;
                }
            }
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

/// `gateway.session_ingress_media:hold_unadmitted_media`
fn hold_unadmitted_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let mut now = locals.take("now");
        let time = world.look_up("time").await?;
        let media_cache_max_age_hours = world
            .look_up("agent.provider_media:MEDIA_CACHE_MAX_AGE_HOURS")
            .await?;
        now = if now.is_none() {
            world.call(&time, "time", Args::default()).await?
        } else {
            now.clone()
        };
        let expiry = op(
            world,
            Op::Add,
            &now,
            &op(world, Op::Mul, &media_cache_max_age_hours, &Val::Int(3600)).await?,
        )
        .await?;
        let scope_1 = world
            .look_up("gateway.session_ingress_media:_lease_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut path = Val::None;
            let mut each_3 = Each::of(
                world,
                &list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .look_up("gateway.session_ingress_media:_holds")
                                    .await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let [part_8, part_9] = unpack(world, &thing_7).await?;
                        let path_2 = part_8;
                        let until = part_9;
                        if !(ordered(world, &until, &now, std::cmp::Ordering::is_le).await?) {
                            continue;
                        }
                        all_5.push(path_2.clone());
                    }
                    all_5
                }),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                path = thing_4;
                remove_item(
                    world,
                    &world
                        .look_up("gateway.session_ingress_media:_holds")
                        .await?,
                    &path,
                )
                .await?;
            }
            let mut each_10 = Each::of(world, &paths).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                path = thing_11;
                let new_12 = call(
                    world,
                    "builtins:max",
                    Args::new([
                        world
                            .call(
                                &world
                                    .look_up("gateway.session_ingress_media:_holds")
                                    .await?,
                                "get",
                                Args::new([
                                    call(world, "builtins:str", Args::new([path.clone()])).await?,
                                    Val::Int(0),
                                ]),
                            )
                            .await?,
                        expiry.clone(),
                    ]),
                )
                .await?;
                put_item(
                    world,
                    &world
                        .look_up("gateway.session_ingress_media:_holds")
                        .await?,
                    &call(world, "builtins:str", Args::new([path.clone()])).await?,
                    new_12,
                )
                .await?;
                call(
                    world,
                    "gateway.session_ingress_media:_touch",
                    Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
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
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_media:abandon_capture`
fn abandon_capture(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        if scope.is_none()
            || (world.get(&scope, "authority").await?.is_none())
            || world
                .is_true(&world.get(&scope, "abandoned").await?)
                .await?
        {
            return Ok(Val::None);
        }
        world.set(&scope, "abandoned", Val::Bool(true)).await?;
        world
            .wait(
                call(
                    world,
                    "gateway.session_ingress_media:release_abandoned_capture",
                    Args::new([scope.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_media:release_abandoned_capture`
fn release_abandoned_capture(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        if world.get(&scope, "authority").await?.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "gateway.session_ingress_media:drop_capture_lease",
            Args::default().with("scope", scope.clone()),
        )
        .await?;
        let references = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.get(&scope, "all_paths").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                all_1.push({
                    let new_4 = NewDict::default();
                    new_4.put(text("path"), path.clone());
                    new_4.put(
                        text("sha256"),
                        world
                            .get(
                                &call(
                                    world,
                                    "gateway.session_ingress_media:Path",
                                    Args::new([path.clone()]),
                                )
                                .await?,
                                "parent.name",
                            )
                            .await?,
                    );
                    new_4.done()
                });
            }
            all_1
        });
        if world.is_true(&references).await? {
            let asyncio = world.look_up("asyncio").await?;
            let authority_persistence = world
                .look_up("gateway.session_persistence:authority_persistence")
                .await?;
            world
                .wait(
                    world
                        .call(
                            &asyncio,
                            "to_thread",
                            Args::new([
                                world
                                    .look_up("gateway.session_ingress_media:release_unheld_media")
                                    .await?,
                                world
                                    .call(
                                        &authority_persistence,
                                        "__call__",
                                        Args::new([world.get(&scope, "authority").await?]),
                                    )
                                    .await?,
                                references.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_media:native_inputs_root`
fn native_inputs_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &call(
                    world,
                    "gateway.session_ingress_media:native_inputs_store",
                    Args::default(),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await
    })
}

/// `gateway.session_ingress_media:admit_attachments`
fn admit_attachments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attachments = locals.take("attachments");
        let admitted = locals.take("admitted");
        if attachments.is_none() {
            return Ok(NewDict::default().done());
        }
        if !(world
            .is_instance(&attachments, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&attachments).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([attachments.clone()])).await?,
                &world
                    .look_up("gateway.session_ingress_media:_ATTACHMENT_LIMIT")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &attachments).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let item_ = thing_4;
                    if (!(world
                        .is_instance(&item_, &world.name("builtins:dict")?)
                        .await?)
                        || (!equal(
                            world,
                            &call(world, "builtins:set", Args::new([item_.clone()])).await?,
                            &set(world, vec![text("path"), text("mime")]).await?,
                        )
                        .await?)
                        || !(world
                            .is_instance(
                                &item(world, &item_, &text("path")).await?,
                                &world.name("builtins:str")?,
                            )
                            .await?)
                        || !(world
                            .is_true(
                                &call(
                                    world,
                                    "gateway.session_ingress_media:_admissible_mime",
                                    Args::new([item(world, &item_, &text("mime")).await?]),
                                )
                                .await?,
                            )
                            .await?))
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_media:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let get_image_cache_dir = world
            .look_up("gateway.platforms.base:get_image_cache_dir")
            .await?;
        let staging = world
            .call(
                &world
                    .call(&get_image_cache_dir, "__call__", Args::default())
                    .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let paths = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &attachments).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let item_ = thing_7;
                all_5.push(
                    call(
                        world,
                        "gateway.session_ingress_media:Path",
                        Args::new([item(world, &item_, &text("path")).await?]),
                    )
                    .await?,
                );
            }
            all_5
        });
        if {
            let mut found_8 = false;
            let mut each_10 = Each::of(world, &paths).await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let path = thing_11;
                if (!(world
                    .is_true(&world.call(&path, "is_absolute", Args::default()).await?)
                    .await?)
                    || (!equal(
                        world,
                        &world
                            .get(
                                &world.call(&path, "resolve", Args::default()).await?,
                                "parent",
                            )
                            .await?,
                        &staging,
                    )
                    .await?))
                {
                    found_8 = true;
                    break 'search_9;
                }
            }
            found_8
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ingress_media:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mimes = list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &attachments).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let item_ = thing_14;
                all_12.push(item(world, &item_, &text("mime")).await?);
            }
            all_12
        });
        let row = if !admitted.is_none() {
            world.call(&admitted, "__call__", Args::default()).await?
        } else {
            Val::None
        };
        let committed = if !row.is_none() {
            world
                .call(
                    &item(world, &row, &text("payload")).await?,
                    "get",
                    Args::new([text("attachments_v1")]),
                )
                .await?
        } else {
            Val::None
        };
        let mut hashes = Val::None;
        let mut done_15 = block(async {
            hashes = call(
                world,
                "gateway.session_ingress_media:_attachment_hashes",
                Args::new([paths.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_16) = &done_15 {
            let error_16 = error_16.clone();
            if takes(
                world,
                &error_16,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_16.clone());
                done_15 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ingress_media:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_15? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut retry = Val::None;
        if contains(world, &hashes, &Val::None).await? {
            if committed.is_none()
                || (!equal(
                    world,
                    &list({
                        let mut all_17 = Vec::new();
                        let mut each_18 =
                            Each::of(world, &item(world, &committed, &text("media")).await?)
                                .await?;
                        while let Some(thing_19) = each_18.next(world).await? {
                            let r = thing_19;
                            all_17.push(
                                world
                                    .get(
                                        &call(
                                            world,
                                            "gateway.session_ingress_media:Path",
                                            Args::new([item(world, &r, &text("path")).await?]),
                                        )
                                        .await?,
                                        "name",
                                    )
                                    .await?,
                            );
                        }
                        all_17
                    }),
                    &list({
                        let mut all_20 = Vec::new();
                        let mut each_21 = Each::of(world, &paths).await?;
                        while let Some(thing_22) = each_21.next(world).await? {
                            let p = thing_22;
                            all_20.push(world.get(&p, "name").await?);
                        }
                        all_20
                    }),
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &committed, &text("media_types")).await?,
                    &mimes,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ingress_media:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            if {
                let mut found_23 = false;
                let mut each_25 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:zip",
                        Args::new([
                            hashes.clone(),
                            item(world, &committed, &text("media")).await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                'search_24: while let Some(thing_26) = each_25.next(world).await? {
                    let [part_27, part_28] = unpack(world, &thing_26).await?;
                    let digest = part_27;
                    let reference = part_28;
                    if (!digest.is_none()
                        && (!equal(
                            world,
                            &digest,
                            &item(world, &reference, &text("sha256")).await?,
                        )
                        .await?))
                    {
                        found_23 = true;
                        break 'search_24;
                    }
                }
                found_23
            } {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ingress_media:AuthorityRefusal",
                        Args::new([text("admission_conflict")])
                            .all_named(
                                &world
                                    .look_up(
                                        "gateway.session_ingress_media:ADMITTED_REQUEST_CONFLICT",
                                    )
                                    .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?,
                )
                .await);
            }
            retry = Val::Bool(true);
        } else {
            retry = Val::Bool(
                !committed.is_none()
                    && (equal(
                        world,
                        &item(world, &committed, &text("media_types")).await?,
                        &mimes,
                    )
                    .await?)
                    && (equal(
                        world,
                        &list({
                            let mut all_29 = Vec::new();
                            let mut each_30 =
                                Each::of(world, &item(world, &committed, &text("media")).await?)
                                    .await?;
                            while let Some(thing_31) = each_30.next(world).await? {
                                let r = thing_31;
                                all_29.push(item(world, &r, &text("sha256")).await?);
                            }
                            all_29
                        }),
                        &hashes,
                    )
                    .await?),
            );
        }
        if world.is_true(&retry).await? && !row.is_none() && !committed.is_none() {
            if !equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("terminal"),
            )
            .await?
            {
                call(
                    world,
                    "gateway.session_ingress_media:restore_native_media",
                    Args::new([item(world, &committed, &text("media")).await?]),
                )
                .await?;
            }
            return Ok({
                let new_32 = NewDict::default();
                new_32.put(text("attachments_v1"), committed.clone());
                new_32.done()
            });
        }
        Ok({
            let new_33 = NewDict::default();
            new_33.put(text("attachments_v1"), {
                let new_34 = NewDict::default();
                new_34.put(
                    text("media"),
                    call(
                        world,
                        "gateway.session_ingress_media:capture_native_media",
                        Args::new([paths.clone()]),
                    )
                    .await?,
                );
                new_34.put(text("media_types"), mimes.clone());
                new_34.done()
            });
            new_33.done()
        })
    })
}

/// `gateway.session_ingress_media:ingress_fingerprint`
fn ingress_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let raw = locals.take("raw");
        let envelope = {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &item(world, &payload, &text("native_text_v1")).await?,
                    world,
                )
                .await?;
            new_1.done()
        };
        world
            .call(
                &envelope,
                "pop",
                Args::new([text("ingress_sha256"), Val::None]),
            )
            .await?;
        if contains(world, &envelope, &text("media")).await? {
            put_item(
                world,
                &envelope,
                &text("media"),
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 =
                        Each::of(world, &item(world, &envelope, &text("media")).await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let media = thing_4;
                        all_2.push(list(vec![
                            item(world, &media, &text("sha256")).await?,
                            item(world, &media, &text("size")).await?,
                        ]));
                    }
                    all_2
                }),
            )
            .await?;
        }
        let mut received = {
            let new_5 = NewDict::default();
            new_5.all(&payload, world).await?;
            new_5.put(text("native_text_v1"), envelope.clone());
            new_5.done()
        };
        if !raw.is_none() {
            received = {
                let new_6 = NewDict::default();
                new_6.put(text("payload"), received.clone());
                new_6.put(text("raw_message"), raw.clone());
                new_6.done()
            };
        }
        let canonical = call(
            world,
            "json:dumps",
            Args::new([received.clone()])
                .with("sort_keys", Val::Bool(true))
                .with("separators", Val::tuple([text(","), text(":")]))
                .with("default", world.name("builtins:repr")?),
        )
        .await?;
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world.call(&canonical, "encode", Args::default()).await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `gateway.session_ingress_media:_committed_arrival_context`
fn committed_arrival_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let retained = locals.take("retained");
        let mut envelope = item(world, &payload, &text("native_text_v1")).await?;
        let event = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &envelope,
                                "get",
                                Args::new([text("event"), NewDict::default().done()]),
                            )
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!contains(
                    world,
                    &world
                        .look_up("gateway.session_ingress_media:_ARRIVAL_EVENT_FIELDS")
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
        let committed = world
            .call(
                &item(world, &retained, &text("native_text_v1")).await?,
                "get",
                Args::new([text("event"), NewDict::default().done()]),
            )
            .await?;
        world
            .call(
                &event,
                "update",
                Args::new([{
                    let new_6 = NewDict::default();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .look_up("gateway.session_ingress_media:_ARRIVAL_EVENT_FIELDS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let key = thing_8;
                        if !(contains(world, &committed, &key).await?) {
                            continue;
                        }
                        new_6.put(key.clone(), item(world, &committed, &key).await?);
                    }
                    new_6.done()
                }]),
            )
            .await?;
        envelope = {
            let new_9 = NewDict::default();
            new_9.all(&envelope, world).await?;
            new_9.put(text("event"), event.clone());
            new_9.done()
        };
        let mut source = world
            .call(
                &envelope,
                "get",
                Args::new([text("source"), NewDict::default().done()]),
            )
            .await?;
        let prior = world
            .call(
                &item(world, &retained, &text("native_text_v1")).await?,
                "get",
                Args::new([text("source"), NewDict::default().done()]),
            )
            .await?;
        if ('compare: {
            let side_17 = world
                .call(&source, "get", Args::new([text("platform")]))
                .await?;
            let side_15 = world
                .call(&prior, "get", Args::new([text("platform")]))
                .await?;
            if !(equal(world, &side_17, &side_15).await?) {
                break 'compare false;
            }
            let side_16 = text("slack");
            if !(equal(world, &side_15, &side_16).await?) {
                break 'compare false;
            }
            true
        }) && world
            .is_true(
                &world
                    .call(&source, "get", Args::new([text("user_id")]))
                    .await?,
            )
            .await?
            && (equal(
                world,
                &item(world, &source, &text("user_id")).await?,
                &world
                    .call(&prior, "get", Args::new([text("user_id")]))
                    .await?,
            )
            .await?)
            && (!contains(
                world,
                &world
                    .call(
                        &envelope,
                        "get",
                        Args::new([text("provenance"), NewDict::default().done()]),
                    )
                    .await?,
                &text("relay"),
            )
            .await?)
        {
            source = {
                let new_10 = NewDict::default();
                let mut each_11 =
                    Each::of(world, &world.call(&source, "items", Args::default()).await?).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let [part_13, part_14] = unpack(world, &thing_12).await?;
                    let key = part_13;
                    let value = part_14;
                    if !(!equal(world, &key, &text("user_name")).await?) {
                        continue;
                    }
                    new_10.put(key.clone(), value.clone());
                }
                new_10.done()
            };
            if contains(world, &prior, &text("user_name")).await? {
                put_item(
                    world,
                    &source,
                    &text("user_name"),
                    item(world, &prior, &text("user_name")).await?,
                )
                .await?;
            }
            put_item(world, &envelope, &text("source"), source.clone()).await?;
        }
        Ok({
            let new_18 = NewDict::default();
            new_18.all(&payload, world).await?;
            new_18.put(text("native_text_v1"), envelope.clone());
            new_18.done()
        })
    })
}

/// `gateway.session_ingress_media:reconcile_native_retry`
fn reconcile_native_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let mut payload = locals.take("payload");
        let raw = locals.take("raw");
        let fresh = {
            let first_1 = world
                .call(
                    &world
                        .call(
                            &payload,
                            "get",
                            Args::new([text("native_text_v1"), NewDict::default().done()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("media")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        let row = world
            .call(
                &world.get(&store, "admissions").await?,
                "find",
                Args::default()
                    .with("principal_id", principal_id.clone())
                    .with("session_id", session_id.clone())
                    .with("request_id", request_id.clone()),
            )
            .await?;
        let retained = if !row.is_none() {
            world.get(&row, "payload").await?
        } else {
            NewDict::default().done()
        };
        if (contains(
            world,
            &world
                .call(
                    &retained,
                    "get",
                    Args::new([text("native_text_v1"), NewDict::default().done()]),
                )
                .await?,
            &text("timestamp"),
        )
        .await?)
            && (contains(world, &payload, &text("native_text_v1")).await?)
        {
            payload = {
                let new_2 = NewDict::default();
                new_2.all(&payload, world).await?;
                new_2.put(text("native_text_v1"), {
                    let new_3 = NewDict::default();
                    new_3
                        .all(
                            &item(world, &payload, &text("native_text_v1")).await?,
                            world,
                        )
                        .await?;
                    new_3.put(
                        text("timestamp"),
                        item(
                            world,
                            &item(world, &retained, &text("native_text_v1")).await?,
                            &text("timestamp"),
                        )
                        .await?,
                    );
                    new_3.done()
                });
                new_2.done()
            };
        }
        if !row.is_none()
            && (contains(world, &retained, &text("native_text_v1")).await?)
            && (contains(world, &payload, &text("native_text_v1")).await?)
        {
            payload = call(
                world,
                "gateway.session_ingress_media:_committed_arrival_context",
                Args::new([payload.clone(), retained.clone()]),
            )
            .await?;
        }
        let recorded = world
            .call(
                &world
                    .call(
                        &retained,
                        "get",
                        Args::new([text("native_text_v1"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("ingress_sha256")]),
            )
            .await?;
        let mut resolved = Val::None;
        let mut committed = Val::None;
        if !recorded.is_none()
            && (equal(
                world,
                &recorded,
                &call(
                    world,
                    "gateway.session_ingress_media:ingress_fingerprint",
                    Args::new([payload.clone(), raw.clone()]),
                )
                .await?,
            )
            .await?)
        {
            resolved = retained.clone();
        } else {
            committed = world
                .call(
                    &world
                        .call(
                            &retained,
                            "get",
                            Args::new([text("native_text_v1"), NewDict::default().done()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("media")]),
                )
                .await?;
            if !world.is_true(&fresh).await?
                || !world.is_true(&committed).await?
                || (!equal(
                    world,
                    &list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &committed).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let r = thing_6;
                            all_4.push(Val::tuple([
                                item(world, &r, &text("sha256")).await?,
                                item(world, &r, &text("size")).await?,
                            ]));
                        }
                        all_4
                    }),
                    &list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &fresh).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let r = thing_9;
                            all_7.push(Val::tuple([
                                item(world, &r, &text("sha256")).await?,
                                item(world, &r, &text("size")).await?,
                            ]));
                        }
                        all_7
                    }),
                )
                .await?)
            {
                return Ok(payload.clone());
            }
            resolved = {
                let new_10 = NewDict::default();
                new_10.all(&payload, world).await?;
                new_10.put(text("native_text_v1"), {
                    let new_11 = NewDict::default();
                    new_11
                        .all(
                            &item(world, &payload, &text("native_text_v1")).await?,
                            world,
                        )
                        .await?;
                    new_11.put(text("media"), committed.clone());
                    new_11.done()
                });
                new_10.done()
            };
        }
        committed = world
            .call(
                &item(world, &resolved, &text("native_text_v1")).await?,
                "get",
                Args::new([text("media"), list(vec![])]),
            )
            .await?;
        if world.is_true(&committed).await?
            && (!equal(world, &world.get(&row, "status").await?, &text("terminal")).await?)
        {
            call(
                world,
                "gateway.session_ingress_media:restore_native_media",
                Args::new([committed.clone()]),
            )
            .await?;
        }
        let kept = set(world, {
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &committed).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let reference = thing_14;
                all_12.push(item(world, &reference, &text("path")).await?);
            }
            all_12
        })
        .await?;
        let unowned = list({
            let mut all_15 = Vec::new();
            let mut each_16 = Each::of(world, &fresh).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let reference = thing_17;
                if !(!contains(world, &kept, &item(world, &reference, &text("path")).await?)
                    .await?)
                {
                    continue;
                }
                all_15.push(reference.clone());
            }
            all_15
        });
        if world.is_true(&unowned).await? {
            call(
                world,
                "gateway.session_ingress_media:drop_capture_lease",
                Args::new([set(world, {
                    let mut all_18 = Vec::new();
                    let mut each_19 = Each::of(world, &unowned).await?;
                    while let Some(thing_20) = each_19.next(world).await? {
                        let reference = thing_20;
                        all_18.push(item(world, &reference, &text("path")).await?);
                    }
                    all_18
                })
                .await?]),
            )
            .await?;
            call(
                world,
                "gateway.session_ingress_media:release_unheld_media",
                Args::new([store.clone(), unowned.clone()])
                    .with("retain_history", Val::Bool(false)),
            )
            .await?;
        }
        Ok(resolved.clone())
    })
}

/// `gateway.session_ingress_media:_attachment_hashes`
fn attachment_hashes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let hashes = list(vec![]);
        let mut each_1 = Each::of(world, &paths).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let mut done_3 = block(async {
                if !equal(
                    world,
                    &world
                        .get(
                            &world.call(&path, "lstat", Args::default()).await?,
                            "st_nlink",
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_ingress_media:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &hashes,
                        "append",
                        Args::new([call(
                            world,
                            "gateway.session_ingress_media:_sha256",
                            Args::new([path.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async {
                        world
                            .call(&hashes, "append", Args::new([Val::None]))
                            .await?;
                        Ok(Flow::Next)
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
        }
        Ok(hashes.clone())
    })
}

/// `gateway.session_ingress_media:_sha256`
fn sha256(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = call(
            world,
            "gateway.session_ingress_media:_open_regular",
            Args::new([path.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let source = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "hashlib:file_digest",
                            Args::new([source.clone(), text("sha256")]),
                        )
                        .await?,
                        "hexdigest",
                        Args::default(),
                    )
                    .await?,
            ));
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

/// `gateway.session_ingress_media:capture_native_media`
fn capture_native_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let get_inbound_media_max_bytes = world
            .look_up("gateway.platforms.base:get_inbound_media_max_bytes")
            .await?;
        let _validate_inbound_media_size = world
            .look_up("gateway.platforms.base:validate_inbound_media_size")
            .await?;
        let references = list(vec![]);
        let limit = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                world
                    .call(&get_inbound_media_max_bytes, "__call__", Args::default())
                    .await?,
            ]),
        )
        .await?;
        let mut total = Val::Int(0);
        let staged = list(vec![]);
        let mut temporary = Val::None;
        let done_1 = block(async {
            let mut each_2 = Each::of(world, &paths).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let value = thing_3;
                call(
                    world,
                    "gateway.session_ingress_media:_capture_file",
                    Args::new([
                        call(
                            world,
                            "gateway.session_ingress_media:Path",
                            Args::new([value.clone()]),
                        )
                        .await?,
                        limit.clone(),
                        total.clone(),
                        references.clone(),
                        staged.clone(),
                    ]),
                )
                .await?;
                total = call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &references).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let reference_2 = thing_6;
                            all_4.push(item(world, &reference_2, &text("size")).await?);
                        }
                        all_4
                    })]),
                )
                .await?;
            }
            let mut scope = Val::None;
            let mut directory = Val::None;
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([staged.clone(), references.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                temporary = part_9;
                let reference = part_10;
                let target = call(
                    world,
                    "gateway.session_ingress_media:Path",
                    Args::new([item(world, &reference, &text("path")).await?]),
                )
                .await?;
                let root = world.get(&target, "parent.parent").await?;
                if !equal(
                    world,
                    &world
                        .call(
                            &world.get(&target, "parent").await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    &world.get(&target, "parent").await?,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_ingress_media:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                    )
                    .await);
                }
                call(
                    world,
                    "gateway.session_ingress_media:make_user_dir",
                    Args::new([op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "gateway.session_ingress_media:native_inputs_store",
                            Args::default(),
                        )
                        .await?,
                        &world.get(&target, "parent.name").await?,
                    )
                    .await?])
                    .with("mode", Val::Int(448))
                    .with("exist_ok", Val::Bool(true)),
                )
                .await?;
                let scope_11 = world
                    .look_up("gateway.session_ingress_media:_lease_lock")
                    .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    scope = world
                        .call(
                            &world
                                .look_up("gateway.session_ingress_media:_lease_scope")
                                .await?,
                            "get",
                            Args::default(),
                        )
                        .await?;
                    if !scope.is_none() {
                        world
                            .call(
                                &scope,
                                "append",
                                Args::new([call(
                                    world,
                                    "builtins:str",
                                    Args::new([target.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                        let own_13 = world
                            .look_up("gateway.session_ingress_media:_leases")
                            .await?;
                        let index_14 =
                            call(world, "builtins:str", Args::new([target.clone()])).await?;
                        let new = change(
                            world,
                            Op::Add,
                            &item(world, &own_13, &index_14).await?,
                            &Val::Int(1),
                        )
                        .await?;
                        put_item(world, &own_13, &index_14, new).await?;
                    }
                    call(
                        world,
                        "gateway.session_ingress_media:_touch",
                        Args::new(
                            [call(world, "builtins:str", Args::new([target.clone()])).await?],
                        ),
                    )
                    .await?;
                    if world
                        .is_true(&world.call(&target, "exists", Args::default()).await?)
                        .await?
                        || world
                            .is_true(&world.call(&target, "is_symlink", Args::default()).await?)
                            .await?
                    {
                        call(
                            world,
                            "gateway.session_ingress_media:restore_native_media",
                            Args::new([list(vec![reference.clone()])]),
                        )
                        .await?;
                        call(world, "os:utime", Args::new([target.clone()])).await?;
                    } else {
                        call(
                            world,
                            "os:replace",
                            Args::new([temporary.clone(), target.clone()]),
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                let mut each_15 = Each::of(
                    world,
                    &Val::tuple([
                        world.get(&target, "parent").await?,
                        root.clone(),
                        world.get(&root, "parent").await?,
                        world.get(&root, "parent.parent").await?,
                        world.get(&root, "parent.parent.parent").await?,
                    ]),
                )
                .await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    directory = thing_16;
                    call(
                        world,
                        "gateway.session_ingress_media:fsync_directory",
                        Args::new([directory.clone()]),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        let end_17 = block(async {
            let mut each_18 = Each::of(world, &staged).await?;
            while let Some(thing_19) = each_18.next(world).await? {
                temporary = thing_19;
                world
                    .call(
                        &temporary,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_17 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(references.clone())
    })
}

/// `gateway.session_ingress_media:_capture_file`
fn capture_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let limit = locals.take("limit");
        let total = locals.take("total");
        let references = locals.take("references");
        let staged = locals.take("staged");
        let validate_inbound_media_size = world
            .look_up("gateway.platforms.base:validate_inbound_media_size")
            .await?;
        let mut source = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            source = call(
                world,
                "gateway.session_ingress_media:_open_regular",
                Args::new([path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ingress_media:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_3 = source.clone();
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let root = call(
                world,
                "gateway.session_ingress_media:_media_root",
                Args::default(),
            )
            .await?;
            if !equal(
                world,
                &world.call(&root, "resolve", Args::default()).await?,
                &root,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ingress_media:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            call(
                world,
                "gateway.session_ingress_media:make_user_dir",
                Args::new([call(
                    world,
                    "gateway.session_ingress_media:native_inputs_store",
                    Args::default(),
                )
                .await?])
                .with("mode", Val::Int(448))
                .with("parents", Val::Bool(true))
                .with("exist_ok", Val::Bool(true)),
            )
            .await?;
            let [part_5, part_6] = unpack(
                world,
                &call(
                    world,
                    "tempfile:mkstemp",
                    Args::default()
                        .with("prefix", text(".capture-"))
                        .with("dir", root.clone()),
                )
                .await?,
            )
            .await?;
            let fd = part_5;
            let name = part_6;
            let temporary = call(
                world,
                "gateway.session_ingress_media:Path",
                Args::new([name.clone()]),
            )
            .await?;
            world
                .call(&staged, "append", Args::new([temporary.clone()]))
                .await?;
            let mut digest = Val::None;
            let mut size = Val::None;
            let scope_7 = call(world, "os:fdopen", Args::new([fd.clone(), text("wb")])).await?;
            let entered_9 = enter(world, &scope_7).await?;
            let done_8 = block(async {
                let output = entered_9;
                let [part_10, part_11] = unpack(
                    world,
                    &Val::tuple([
                        call(world, "hashlib:sha256", Args::default()).await?,
                        Val::Int(0),
                    ]),
                )
                .await?;
                digest = part_10;
                size = part_11;
                let mut chunk = Val::None;
                while world
                    .is_true(&{
                        chunk = world
                            .call(
                                &source,
                                "read",
                                Args::new([
                                    op(world, Op::Mul, &Val::Int(1024), &Val::Int(1024)).await?
                                ]),
                            )
                            .await?;
                        chunk.clone()
                    })
                    .await?
                {
                    size = change(
                        world,
                        Op::Add,
                        &size,
                        &call(world, "builtins:len", Args::new([chunk.clone()])).await?,
                    )
                    .await?;
                    let mut done_12 = block(async {
                        world
                            .call(
                                &validate_inbound_media_size,
                                "__call__",
                                Args::new([op(world, Op::Add, &total, &size).await?])
                                    .with("max_bytes", limit.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_13) = &done_12 {
                        let error_13 = error_13.clone();
                        if takes(world, &error_13, &world.name("builtins:ValueError")?).await? {
                            exc = Val::from(error_13.clone());
                            done_12 = block(async {
                                return Err(raised_from(
                                    world,
                                    &call(
                                        world,
                                        "gateway.session_ingress_media:AuthorityRefusal",
                                        Args::new([text("invalid_params")]),
                                    )
                                    .await?,
                                    &exc,
                                )
                                .await);
                            })
                            .await;
                        }
                    }
                    match done_12? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    world
                        .call(&digest, "update", Args::new([chunk.clone()]))
                        .await?;
                    world
                        .call(&output, "write", Args::new([chunk.clone()]))
                        .await?;
                }
                world.call(&output, "flush", Args::default()).await?;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&output, "fileno", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let target = op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &root,
                    &world.call(&digest, "hexdigest", Args::default()).await?,
                )
                .await?,
                &world.get(&path, "name").await?,
            )
            .await?;
            if !equal(
                world,
                &world
                    .call(
                        &world.get(&target, "parent").await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &world.get(&target, "parent").await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ingress_media:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            let reference = {
                let new_14 = NewDict::default();
                new_14.put(
                    text("path"),
                    call(world, "builtins:str", Args::new([target.clone()])).await?,
                );
                new_14.put(
                    text("sha256"),
                    world.call(&digest, "hexdigest", Args::default()).await?,
                );
                new_14.put(text("size"), size.clone());
                new_14.done()
            };
            if world
                .is_true(&world.call(&target, "exists", Args::default()).await?)
                .await?
                || world
                    .is_true(&world.call(&target, "is_symlink", Args::default()).await?)
                    .await?
            {
                call(
                    world,
                    "gateway.session_ingress_media:restore_native_media",
                    Args::new([list(vec![reference.clone()])]),
                )
                .await?;
            }
            world
                .call(&references, "append", Args::new([reference.clone()]))
                .await?;
            Ok(Flow::Next)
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

/// `gateway.session_ingress_media:validate_media_batch_size`
fn validate_media_batch_size(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sizes = locals.take("sizes");
        let get_inbound_media_max_bytes = world
            .look_up("gateway.platforms.base:get_inbound_media_max_bytes")
            .await?;
        let validate_inbound_media_size = world
            .look_up("gateway.platforms.base:validate_inbound_media_size")
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &validate_inbound_media_size,
                    "__call__",
                    Args::new([call(world, "builtins:sum", Args::new([sizes.clone()])).await?])
                        .with(
                            "max_bytes",
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Int(0),
                                    world
                                        .call(
                                            &get_inbound_media_max_bytes,
                                            "__call__",
                                            Args::default(),
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ingress_media:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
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

/// `gateway.session_ingress_media:hosted_document_references`
fn hosted_document_references(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request_id = locals.take("request_id");
        let payload = locals.take("payload");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([request_id.clone()])).await?,
                        "startswith",
                        Args::new([text("hosted:")]),
                    )
                    .await?,
            )
            .await?)
            || !(world
                .is_instance(
                    &world
                        .call(&payload, "get", Args::new([text("text")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        let root = call(
            world,
            "gateway.session_ingress_media:_media_root",
            Args::default(),
        )
        .await?;
        let references = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("gateway.session_ingress_media:_HOSTED_DOCUMENT_RE")
                        .await?,
                    "findall",
                    Args::new([item(world, &payload, &text("text")).await?]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            let path = call(
                world,
                "gateway.session_ingress_media:Path",
                Args::new([value.clone()]),
            )
            .await?;
            if world
                .is_true(&world.call(&path, "is_absolute", Args::default()).await?)
                .await?
                && (equal(world, &world.get(&path, "parent.parent").await?, &root).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("gateway.session_ingress_media:_SHA256_NAME")
                                    .await?,
                                "fullmatch",
                                Args::new([world.get(&path, "parent.name").await?]),
                            )
                            .await?,
                    )
                    .await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("gateway.session_ingress_media:_API_IMAGE_NAME")
                                    .await?,
                                "fullmatch",
                                Args::new([world.get(&path, "name").await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &references,
                        "append",
                        Args::new([{
                            let new_3 = NewDict::default();
                            new_3.put(text("path"), value.clone());
                            new_3.put(text("sha256"), world.get(&path, "parent.name").await?);
                            new_3.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(references.clone())
    })
}

/// `gateway.session_ingress_media:_file_identity`
fn file_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let saved = world
            .call(
                &path,
                "stat",
                Args::default().with("follow_symlinks", Val::Bool(false)),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "stat:S_ISREG",
                    Args::new([world.get(&saved, "st_mode").await?]),
                )
                .await?,
            )
            .await?)
            || !(world.is_true(&world.get(&saved, "st_ino").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("uncertain native file identity")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            world.get(&saved, "st_dev").await?,
            world.get(&saved, "st_ino").await?,
        ]))
    })
}

/// `gateway.session_ingress_media:_held_file_identities`
fn held_file_identities(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let root = locals.take("root");
        let identities = call(world, "builtins:set", Args::default()).await?;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(world, &paths).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let value = thing_3;
                let path = call(
                    world,
                    "gateway.session_ingress_media:Path",
                    Args::new([value.clone()]),
                )
                .await?;
                if (!equal(world, &world.get(&path, "parent.parent").await?, &root).await?)
                    || (!equal(
                        world,
                        &world
                            .call(
                                &world.get(&path, "parent").await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &world.get(&path, "parent").await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                world
                    .call(
                        &identities,
                        "add",
                        Args::new([call(
                            world,
                            "gateway.session_ingress_media:_file_identity",
                            Args::new([path.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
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
        Ok(identities.clone())
    })
}

/// `gateway.session_ingress_media:release_admission_media`
fn release_admission_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let admission_id = locals.take("admission_id");
        let row = world
            .call(
                &world.get(&store, "admissions").await?,
                "get",
                Args::default().with("admission_id", admission_id.clone()),
            )
            .await?;
        if row.is_none()
            || (!equal(world, &world.get(&row, "status").await?, &text("terminal")).await?)
        {
            return Ok(Val::Int(0));
        }
        let api_turn = world
            .call(
                &world.get(&row, "payload").await?,
                "get",
                Args::new([text("api_turn_v1"), NewDict::default().done()]),
            )
            .await?;
        if world.is_true(&api_turn).await?
            && (world
                .is_true(
                    &world
                        .call(&api_turn, "get", Args::new([text("media")]))
                        .await?,
                )
                .await?
                || world
                    .is_instance(
                        &world
                            .call(&api_turn, "get", Args::new([text("history")]))
                            .await?,
                        &world.name("builtins:list")?,
                    )
                    .await?
                || world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_ingress_media:carries_audio",
                            Args::new([world.get(&row, "payload").await?]),
                        )
                        .await?,
                    )
                    .await?)
        {
            let compact_settled_api_payloads = world
                .look_up("gateway.session_api_media:compact_settled_api_payloads")
                .await?;
            world
                .call(
                    &compact_settled_api_payloads,
                    "__call__",
                    Args::new([store.clone(), admission_id.clone()]),
                )
                .await?;
        }
        let mut released = call(
            world,
            "gateway.session_ingress_media:release_unheld_media",
            Args::new([
                store.clone(),
                call(
                    world,
                    "gateway.session_ingress_media:admission_media_references",
                    Args::new([world.get(&row, "payload").await?]),
                )
                .await?,
            ]),
        )
        .await?;
        released = change(
            world,
            Op::Add,
            &released,
            &call(
                world,
                "gateway.session_ingress_media:release_unheld_media",
                Args::new([
                    store.clone(),
                    call(
                        world,
                        "gateway.session_ingress_media:hosted_document_references",
                        Args::new([
                            world.get(&row, "request_id").await?,
                            world.get(&row, "payload").await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        op(
            world,
            Op::Add,
            &released,
            &call(
                world,
                "gateway.session_ingress_media:sweep_settled_media",
                Args::new([store.clone()]),
            )
            .await?,
        )
        .await
    })
}

/// `gateway.session_ingress_media:sweep_settled_media`
fn sweep_settled_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let mut now = locals.take("now");
        let time = world.look_up("time").await?;
        let media_cache_max_age_hours = world
            .look_up("agent.provider_media:MEDIA_CACHE_MAX_AGE_HOURS")
            .await?;
        now = if now.is_none() {
            world.call(&time, "time", Args::default()).await?
        } else {
            now.clone()
        };
        let key = world.get(&store, "scope.hermes_home_key").await?;
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &now,
                &world
                    .call(
                        &world
                            .look_up("gateway.session_ingress_media:_last_sweep")
                            .await?,
                        "get",
                        Args::new([key.clone(), Val::Int(0)]),
                    )
                    .await?,
            )
            .await?,
            &world
                .look_up("gateway.session_ingress_media:_SWEEP_INTERVAL_S")
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Int(0));
        }
        let new_1 = now.clone();
        put_item(
            world,
            &world
                .look_up("gateway.session_ingress_media:_last_sweep")
                .await?,
            &key,
            new_1,
        )
        .await?;
        let cutoff = op(
            world,
            Op::Sub,
            &now,
            &op(world, Op::Mul, &media_cache_max_age_hours, &Val::Int(3600)).await?,
        )
        .await?;
        let stale = NewDict::default().done();
        let mut reference = Val::None;
        let mut each_2 = Each::of(
            world,
            &world
                .call(
                    &world.get(&store, "admissions").await?,
                    "settled_media",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let media = thing_3;
            let mut each_4 = Each::of(world, &media).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                reference = thing_5;
                let mut done_6 = block(async {
                    if ordered(
                        world,
                        &world
                            .get(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "gateway.session_ingress_media:Path",
                                            Args::new([
                                                item(world, &reference, &text("path")).await?
                                            ]),
                                        )
                                        .await?,
                                        "stat",
                                        Args::default().with("follow_symlinks", Val::Bool(false)),
                                    )
                                    .await?,
                                "st_mtime",
                            )
                            .await?,
                        &cutoff,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        let new_7 = reference.clone();
                        put_item(
                            world,
                            &stale,
                            &item(world, &reference, &text("path")).await?,
                            new_7,
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_6 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                        done_6 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_6? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        let released = if world.is_true(&stale).await? {
            call(
                world,
                "gateway.session_ingress_media:release_unheld_media",
                Args::new([
                    store.clone(),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.call(&stale, "values", Args::default()).await?]),
                    )
                    .await?,
                ])
                .with("retain_history", Val::Bool(false)),
            )
            .await?
        } else {
            Val::Int(0)
        };
        op(
            world,
            Op::Add,
            &released,
            &call(
                world,
                "gateway.session_ingress_media:_sweep_unadmitted_media",
                Args::new([store.clone(), cutoff.clone()]).with("settled", stale.clone()),
            )
            .await?,
        )
        .await
    })
}

/// `gateway.session_ingress_media:_sweep_unadmitted_media`
fn sweep_unadmitted_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let cutoff = locals.take("cutoff");
        let settled = locals.take("settled");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        if !equal(
            world,
            &world.get(&store, "scope.profile_dir").await?,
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
            return Ok(Val::Int(0));
        }
        let root = call(
            world,
            "gateway.session_ingress_media:native_inputs_store",
            Args::default(),
        )
        .await?;
        let orphans = list(vec![]);
        let mut done_1 = block(async {
            if !equal(
                world,
                &world.call(&root, "resolve", Args::default()).await?,
                &root,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Int(0)));
            }
            let mut each_2 = Each::of(
                world,
                &if world
                    .is_true(&world.call(&root, "is_dir", Args::default()).await?)
                    .await?
                {
                    world.call(&root, "glob", Args::new([text("*/*")])).await?
                } else {
                    Val::tuple([])
                },
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                if (contains(
                    world,
                    &settled,
                    &call(world, "builtins:str", Args::new([path.clone()])).await?,
                )
                .await?)
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("gateway.session_ingress_media:_SHA256_NAME")
                                        .await?,
                                    "fullmatch",
                                    Args::new([world.get(&path, "parent.name").await?]),
                                )
                                .await?,
                        )
                        .await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("gateway.session_ingress_media:_API_IMAGE_NAME")
                                        .await?,
                                    "fullmatch",
                                    Args::new([world.get(&path, "name").await?]),
                                )
                                .await?,
                        )
                        .await?
                {
                    continue;
                }
                let mut done_4 = block(async {
                    if ordered(
                        world,
                        &world
                            .get(
                                &world
                                    .call(
                                        &path,
                                        "stat",
                                        Args::default().with("follow_symlinks", Val::Bool(false)),
                                    )
                                    .await?,
                                "st_mtime",
                            )
                            .await?,
                        &cutoff,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        world
                            .call(
                                &orphans,
                                "append",
                                Args::new([{
                                    let new_5 = NewDict::default();
                                    new_5.put(
                                        text("path"),
                                        call(world, "builtins:str", Args::new([path.clone()]))
                                            .await?,
                                    );
                                    new_5.put(
                                        text("sha256"),
                                        world.get(&path, "parent.name").await?,
                                    );
                                    new_5.done()
                                }]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_4 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                        done_4 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(if world.is_true(&orphans).await? {
            call(
                world,
                "gateway.session_ingress_media:release_unheld_media",
                Args::new([store.clone(), orphans.clone()]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `gateway.session_ingress_media:collect_unheld_api_images`
fn collect_unheld_api_images(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let store_failures = world
            .look_up("persistence.core.errors:STORE_FAILURES")
            .await?;
        let store_location = world.look_up("persistence_assembly:store_location").await?;
        if !equal(
            world,
            &world.get(&store, "scope.profile_dir").await?,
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
            world.call(&world.look_up("gateway.session_ingress_media:logger").await?, "warning", Args::new([text("Skipped retained API image collection: %s is not the active profile store"), world.call(&store_location, "__call__", Args::new([world.get(&store, "scope").await?])).await?])).await?;
            return Ok(Val::Int(0));
        }
        let root = call(
            world,
            "gateway.session_ingress_media:_media_root",
            Args::default(),
        )
        .await?;
        let mut done_1 = block(async {
return Ok(Flow::Return(call(world, "gateway.session_ingress_media:release_unheld_media", Args::new([store.clone(), list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &if world.is_true(&world.call(&root, "is_dir", Args::default()).await?).await? { world.call(&root, "glob", Args::new([text("*/api_*")])).await? } else { Val::tuple([]) }).await?;
while let Some(thing_4) = each_3.next(world).await? {
let path = thing_4;
if !(world.is_true(&world.call(&world.look_up("gateway.session_ingress_media:_API_IMAGE_NAME").await?, "fullmatch", Args::new([world.get(&path, "name").await?])).await?).await? && (equal(world, &item(world, &world.get(&path, "name").await?, &slice(world, Val::Int(4), Val::Int(36), Val::None).await?).await?, &item(world, &world.get(&path, "parent.name").await?, &slice(world, Val::None, Val::Int(32), Val::None).await?).await?).await?)) { continue; }
all_2.push({ let new_5 = NewDict::default();
new_5.put(text("path"), call(world, "builtins:str", Args::new([path.clone()])).await?);
new_5.put(text("sha256"), world.get(&path, "parent.name").await?);
new_5.done() });
}
all_2 })])).await?));
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple({
                    let mut all_7 = Vec::new();
                    all_7.push(world.look_up("sqlite3:DatabaseError").await?);
                    all_7.extend(world.items(&store_failures).await?);
                    all_7
                }),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("gateway.session_ingress_media:logger")
                                .await?,
                            "exception",
                            Args::new([text(
                                "API image collection failed; files stay for the next sweep",
                            )])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Int(0)));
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

/// `gateway.session_ingress_media:_collectable`
fn collectable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let references = locals.take("references");
        let root = locals.take("root");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &references).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let reference = thing_3;
                if !((equal(
                    world,
                    &world
                        .get(
                            &call(
                                world,
                                "gateway.session_ingress_media:Path",
                                Args::new([item(world, &reference, &text("path")).await?]),
                            )
                            .await?,
                            "parent.parent",
                        )
                        .await?,
                    &root,
                )
                .await?)
                    && (equal(
                        world,
                        &world
                            .get(
                                &call(
                                    world,
                                    "gateway.session_ingress_media:Path",
                                    Args::new([item(world, &reference, &text("path")).await?]),
                                )
                                .await?,
                                "parent.name",
                            )
                            .await?,
                        &item(world, &reference, &text("sha256")).await?,
                    )
                    .await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "gateway.session_ingress_media:Path",
                                        Args::new([item(world, &reference, &text("path")).await?]),
                                    )
                                    .await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(reference.clone());
            }
            all_1
        }))
    })
}

/// `gateway.session_ingress_media:_unlink_unheld`
fn unlink_unheld(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let references = locals.take("references");
        let held = locals.take("held");
        let identities = locals.take("identities");
        let touched = locals.take("touched");
        let mut released = Val::Int(0);
        let mut each_1 = Each::of(world, &references).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let reference = thing_2;
            let path = call(
                world,
                "gateway.session_ingress_media:Path",
                Args::new([item(world, &reference, &text("path")).await?]),
            )
            .await?;
            if contains(world, &held, &item(world, &reference, &text("path")).await?).await? {
                continue;
            }
            let mut done_3 = block(async {
                let scope_4 = world
                    .look_up("gateway.session_ingress_media:_lease_lock")
                    .await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    if (contains(
                        world,
                        &world
                            .look_up("gateway.session_ingress_media:_leases")
                            .await?,
                        &item(world, &reference, &text("path")).await?,
                    )
                    .await?)
                        || (contains(
                            world,
                            &touched,
                            &item(world, &reference, &text("path")).await?,
                        )
                        .await?)
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "gateway.session_ingress_media:_held_unadmitted",
                                    Args::new([item(world, &reference, &text("path")).await?]),
                                )
                                .await?,
                            )
                            .await?
                        || (!equal(
                            world,
                            &world
                                .call(
                                    &world.get(&path, "parent").await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?,
                            &world.get(&path, "parent").await?,
                        )
                        .await?)
                        || (contains(
                            world,
                            &identities,
                            &call(
                                world,
                                "gateway.session_ingress_media:_file_identity",
                                Args::new([path.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        return Ok(Flow::Continue);
                    }
                    world.call(&path, "unlink", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                released = change(world, Op::Add, &released, &Val::Int(1)).await?;
                world
                    .call(&world.get(&path, "parent").await?, "rmdir", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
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
        }
        Ok(released.clone())
    })
}

/// `gateway.session_ingress_media:release_unheld_media`
fn release_unheld_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let mut references = locals.take("references");
        let retain_history = locals.take("retain_history");
        let root = call(
            world,
            "gateway.session_ingress_media:_media_root",
            Args::default(),
        )
        .await?;
        references = call(
            world,
            "gateway.session_ingress_media:_collectable",
            Args::new([
                {
                    let first_1 = references.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::tuple([])
                    }
                },
                root.clone(),
            ]),
        )
        .await?;
        if !world.is_true(&references).await? {
            return Ok(Val::Int(0));
        }
        let touched = call(world, "builtins:set", Args::default()).await?;
        let scope_2 = world
            .look_up("gateway.session_ingress_media:_lease_lock")
            .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let new_4 = touched.clone();
            put_item(
                world,
                &world
                    .look_up("gateway.session_ingress_media:_releases")
                    .await?,
                &call(world, "builtins:id", Args::new([touched.clone()])).await?,
                new_4,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let done_5 = block(async {
            let mut last_id = Val::Int(0);
            if world.is_true(&retain_history).await? {
                let [part_6, part_7] = unpack(
                    world,
                    &world
                        .call(
                            &world.get(&store, "admissions").await?,
                            "history_mentions",
                            Args::new([references.clone()]),
                        )
                        .await?,
                )
                .await?;
                last_id = part_6;
                let seen = part_7;
                references = list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &references).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let reference = thing_10;
                        if !(!contains(
                            world,
                            &seen,
                            &item(world, &reference, &text("path")).await?,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_8.push(reference.clone());
                    }
                    all_8
                });
                if !world.is_true(&references).await? {
                    return Ok(Flow::Return(Val::Int(0)));
                }
            }
            let found = world
                .call(
                    &world.get(&store, "admissions").await?,
                    "unheld_media",
                    Args::new([references.clone()])
                        .with("after_id", last_id.clone())
                        .with("retain_history", retain_history.clone())
                        .with(
                            "media_root",
                            call(world, "builtins:str", Args::new([root.clone()])).await?,
                        ),
                )
                .await?;
            let identities = call(
                world,
                "gateway.session_ingress_media:_held_file_identities",
                Args::new([world.get(&found, "held").await?, root.clone()]),
            )
            .await?;
            return Ok(Flow::Return(if identities.is_none() {
                Val::Int(0)
            } else {
                call(
                    world,
                    "gateway.session_ingress_media:_unlink_unheld",
                    Args::new([
                        world.get(&found, "candidates").await?,
                        world.get(&found, "held").await?,
                        identities.clone(),
                        touched.clone(),
                    ]),
                )
                .await?
            }));
        })
        .await;
        let end_11 = block(async {
            let scope_12 = world
                .look_up("gateway.session_ingress_media:_lease_lock")
                .await?;
            enter(world, &scope_12).await?;
            let done_13 = block(async {
                remove_item(
                    world,
                    &world
                        .look_up("gateway.session_ingress_media:_releases")
                        .await?,
                    &call(world, "builtins:id", Args::new([touched.clone()])).await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_12, done_13).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_11 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_media:restore_native_media`
fn restore_native_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let references = locals.take("references");
        if !world.is_true(&references).await? {
            return Ok(list(vec![]));
        }
        let root = call(
            world,
            "gateway.session_ingress_media:_media_root",
            Args::default(),
        )
        .await?;
        let paths = list(vec![]);
        let mut done_1 = block(async {
            let mut source = Val::None;
            let mut each_2 = Each::of(world, &references).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let reference = thing_3;
                if !equal(
                    world,
                    &call(world, "builtins:set", Args::new([reference.clone()])).await?,
                    &set(world, vec![text("path"), text("sha256"), text("size")]).await?,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("invalid media reference")]),
                        )
                        .await?,
                    )
                    .await);
                }
                let path = call(
                    world,
                    "gateway.session_ingress_media:Path",
                    Args::new([item(world, &reference, &text("path")).await?]),
                )
                .await?;
                if (!equal(world, &world.get(&path, "parent.parent").await?, &root).await?)
                    || (!equal(
                        world,
                        &world.call(&path, "resolve", Args::default()).await?,
                        &path,
                    )
                    .await?)
                    || (!equal(
                        world,
                        &world.get(&path, "parent.name").await?,
                        &item(world, &reference, &text("sha256")).await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("foreign media reference")]),
                        )
                        .await?,
                    )
                    .await);
                }
                let scope_4 = call(
                    world,
                    "gateway.session_ingress_media:_open_regular",
                    Args::new([path.clone()]),
                )
                .await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    source = entered_6;
                    if !equal(
                        world,
                        &world
                            .get(
                                &call(
                                    world,
                                    "os:fstat",
                                    Args::new([world
                                        .call(&source, "fileno", Args::default())
                                        .await?]),
                                )
                                .await?,
                                "st_size",
                            )
                            .await?,
                        &item(world, &reference, &text("size")).await?,
                    )
                    .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([text("changed media size")]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    if !equal(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "hashlib:file_digest",
                                    Args::new([source.clone(), text("sha256")]),
                                )
                                .await?,
                                "hexdigest",
                                Args::default(),
                            )
                            .await?,
                        &item(world, &reference, &text("sha256")).await?,
                    )
                    .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([text("changed media bytes")]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                world
                    .call(
                        &paths,
                        "append",
                        Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:KeyError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_7.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ingress_media:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(paths.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_ingress_media:drop_capture_lease",
        drop_capture_lease
    ),
    code!(
        "gateway.session_ingress_media:hold_unadmitted_media",
        hold_unadmitted_media
    ),
    code!(
        "gateway.session_ingress_media:abandon_capture",
        abandon_capture
    ),
    code!(
        "gateway.session_ingress_media:release_abandoned_capture",
        release_abandoned_capture
    ),
    code!(
        "gateway.session_ingress_media:native_inputs_root",
        native_inputs_root
    ),
    code!(
        "gateway.session_ingress_media:admit_attachments",
        admit_attachments
    ),
    code!(
        "gateway.session_ingress_media:ingress_fingerprint",
        ingress_fingerprint
    ),
    code!(
        "gateway.session_ingress_media:_committed_arrival_context",
        committed_arrival_context
    ),
    code!(
        "gateway.session_ingress_media:reconcile_native_retry",
        reconcile_native_retry
    ),
    code!(
        "gateway.session_ingress_media:_attachment_hashes",
        attachment_hashes
    ),
    code!("gateway.session_ingress_media:_sha256", sha256),
    code!(
        "gateway.session_ingress_media:capture_native_media",
        capture_native_media
    ),
    code!("gateway.session_ingress_media:_capture_file", capture_file),
    code!(
        "gateway.session_ingress_media:validate_media_batch_size",
        validate_media_batch_size
    ),
    code!(
        "gateway.session_ingress_media:hosted_document_references",
        hosted_document_references
    ),
    code!(
        "gateway.session_ingress_media:_file_identity",
        file_identity
    ),
    code!(
        "gateway.session_ingress_media:_held_file_identities",
        held_file_identities
    ),
    code!(
        "gateway.session_ingress_media:release_admission_media",
        release_admission_media
    ),
    code!(
        "gateway.session_ingress_media:sweep_settled_media",
        sweep_settled_media
    ),
    code!(
        "gateway.session_ingress_media:_sweep_unadmitted_media",
        sweep_unadmitted_media
    ),
    code!(
        "gateway.session_ingress_media:collect_unheld_api_images",
        collect_unheld_api_images
    ),
    code!("gateway.session_ingress_media:_collectable", collectable),
    code!(
        "gateway.session_ingress_media:_unlink_unheld",
        unlink_unheld
    ),
    code!(
        "gateway.session_ingress_media:release_unheld_media",
        release_unheld_media
    ),
    code!(
        "gateway.session_ingress_media:restore_native_media",
        restore_native_media
    ),
];
