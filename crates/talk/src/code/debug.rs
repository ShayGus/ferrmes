//! `hermes_cli.debug` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.debug:_pending_file`
fn pending_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(world, "hermes_cli.debug:get_hermes_home", Args::default()).await?,
                &text("pastes"),
            )
            .await?,
            &text("pending.json"),
        )
        .await
    })
}

/// `hermes_cli.debug:_load_pending`
fn load_pending(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut data = Val::None;
        let mut done_1 = block(async {
            data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &call(world, "hermes_cli.debug:_pending_file", Args::default()).await?,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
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
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&data, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &data).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let e = thing_5;
                if !(world.is_instance(&e, &world.name("builtins:dict")?).await?
                    && (ordered(
                        world,
                        &set(world, vec![text("url"), text("expire_at")]).await?,
                        &world.call(&e, "keys", Args::default()).await?,
                        std::cmp::Ordering::is_le,
                    )
                    .await?))
                {
                    continue;
                }
                all_3.push(e.clone());
            }
            all_3
        }))
    })
}

/// `hermes_cli.debug:_save_pending`
fn save_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.debug:atomic_json_write",
                Args::new([
                    call(world, "hermes_cli.debug:_pending_file", Args::default()).await?,
                    entries.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.debug:_pending_lock`
fn pending_lock(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let file_lock = world.look_up("hermes_cli.auth:_file_lock").await?;
        let path = call(world, "hermes_cli.debug:_pending_file", Args::default()).await?;
        let scope_1 = world
            .call(
                &file_lock,
                "__call__",
                Args::new([
                    world
                        .call(
                            &path,
                            "with_name",
                            Args::new([op(
                                world,
                                Op::Add,
                                &world.get(&path, "name").await?,
                                &text(".lock"),
                            )
                            .await?]),
                        )
                        .await?,
                    world
                        .look_up("hermes_cli.debug:_PENDING_LOCK_HOLDER")
                        .await?,
                    Val::Float(10.0),
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("Timed out waiting for the pending paste list lock (");
                        shown_3 += &shown(world, &path, ' ', "").await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    },
                ]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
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

/// `hermes_cli.debug:_sweep_expired_pastes`
fn sweep_expired_pastes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        let entries = call(world, "hermes_cli.debug:_load_pending", Args::default()).await?;
        if !world.is_true(&entries).await? {
            return Ok(Val::tuple([Val::Int(0), Val::Int(0)]));
        }
        let current = if now.is_none() {
            call(world, "time:time", Args::default()).await?
        } else {
            now.clone()
        };
        let reaped = call(world, "builtins:set", Args::default()).await?;
        let mut expire_at = Val::None;
        let mut gone = Val::None;
        let mut each_1 = Each::of(world, &entries).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let mut done_3 = block(async {
                expire_at = call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(&entry, "get", Args::new([text("expire_at"), Val::Int(0)]))
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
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
            if ordered(world, &expire_at, &current, std::cmp::Ordering::is_gt).await? {
                continue;
            }
            let mut done_5 = block(async {
                gone = call(
                    world,
                    "hermes_cli.debug:delete_paste",
                    Args::new([world
                        .call(&entry, "get", Args::new([text("url"), text("")]))
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        gone = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world.is_true(&gone).await?
                || (ordered(
                    world,
                    &op(world, Op::Add, &expire_at, &Val::Int(86_400)).await?,
                    &current,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                world
                    .call(
                        &reaped,
                        "add",
                        Args::new([world
                            .call(&entry, "get", Args::new([text("url"), text("")]))
                            .await?]),
                    )
                    .await?;
            }
        }
        let mut remaining = Val::None;
        let scope_7 = call(world, "hermes_cli.debug:_pending_lock", Args::default()).await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            let latest = call(world, "hermes_cli.debug:_load_pending", Args::default()).await?;
            remaining = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &latest).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let e = thing_11;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.debug:_keep_after_sweep",
                                Args::new([e.clone(), reaped.clone(), current.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_9.push(e.clone());
                }
                all_9
            });
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([remaining.clone()])).await?,
                &call(world, "builtins:len", Args::new([latest.clone()])).await?,
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.debug:_save_pending",
                    Args::new([remaining.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            call(world, "builtins:len", Args::new([reaped.clone()])).await?,
            call(world, "builtins:len", Args::new([remaining.clone()])).await?,
        ]))
    })
}

/// `hermes_cli.debug:_keep_after_sweep`
fn keep_after_sweep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let reaped = locals.take("reaped");
        let current = locals.take("current");
        let mut expire_at = Val::None;
        let mut done_1 = block(async {
            expire_at = call(
                world,
                "builtins:float",
                Args::new([world
                    .call(&entry, "get", Args::new([text("expire_at"), Val::Int(0)]))
                    .await?]),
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            !((contains(
                world,
                &reaped,
                &world
                    .call(&entry, "get", Args::new([text("url"), text("")]))
                    .await?,
            )
            .await?)
                && (ordered(world, &expire_at, &current, std::cmp::Ordering::is_le).await?)),
        ))
    })
}

/// `hermes_cli.debug:_best_effort_sweep_expired_pastes`
fn best_effort_sweep_expired_pastes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.debug:_sweep_expired_pastes",
                Args::default(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_extract_paste_id`
fn extract_paste_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut url = locals.take("url");
        url = world
            .call(
                &world.call(&url, "strip", Args::default()).await?,
                "rstrip",
                Args::new([text("/")]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("https://paste.rs/"), text("http://paste.rs/")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prefix = thing_2;
            if world
                .is_true(
                    &world
                        .call(&url, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                return item(
                    world,
                    &url,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_is_dpaste_url`
fn is_dpaste_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        world
            .call(
                &world.call(&url, "strip", Args::default()).await?,
                "startswith",
                Args::new([Val::tuple([
                    text("https://dpaste.com/"),
                    text("http://dpaste.com/"),
                ])]),
            )
            .await
    })
}

/// `hermes_cli.debug:delete_paste`
fn delete_paste(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let paste_id = call(
            world,
            "hermes_cli.debug:_extract_paste_id",
            Args::new([url.clone()]),
        )
        .await?;
        if !world.is_true(&paste_id).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.debug:_is_dpaste_url",
                        Args::new([url.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([op(world, Op::Add, &text("Cannot delete: dpaste.com pastes cannot be deleted (anonymous uploads have no owner token); they expire on their own.  Got: "), &url).await?])).await?).await);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Cannot delete: only paste.rs URLs are supported.  Got: ");
                        shown_1 += &shown(world, &url, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let req = call(
            world,
            "urllib.request:Request",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2 += &shown(
                    world,
                    &world.look_up("hermes_cli.debug:_PASTE_RS_URL").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(world, &paste_id, ' ', "").await?;
                Val::from(shown_2)
            }])
            .with("method", text("DELETE"))
            .with("headers", {
                let new_3 = NewDict::default();
                new_3.put(
                    text("User-Agent"),
                    world.look_up("hermes_cli.debug:_USER_AGENT").await?,
                );
                new_3.done()
            }),
        )
        .await?;
        let scope_4 = call(
            world,
            "urllib.request:urlopen",
            Args::new([req.clone()]).with("timeout", Val::Int(30)),
        )
        .await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
            let resp = entered_6;
            return Ok(Flow::Return(Val::Bool('compare: {
                let side_9 = Val::Int(200);
                let side_7 = world.get(&resp, "status").await?;
                if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_8 = Val::Int(300);
                if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            })));
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_schedule_auto_delete`
fn schedule_auto_delete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let urls = locals.take("urls");
        let delay_seconds = locals.take("delay_seconds");
        let paste_rs_urls = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &urls).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let u_2 = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.debug:_extract_paste_id",
                            Args::new([u_2.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(u_2.clone());
            }
            all_1
        });
        if !world.is_true(&paste_rs_urls).await? {
            return Ok(Val::None);
        }
        let mut done_4 = block(async {
            let scope_5 = call(world, "hermes_cli.debug:_pending_lock", Args::default()).await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                let by_url = {
                    let new_7 = NewDict::default();
                    let mut each_8 = Each::of(
                        world,
                        &call(world, "hermes_cli.debug:_load_pending", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let e = thing_9;
                        new_7.put(
                            item(world, &e, &text("url")).await?,
                            call(
                                world,
                                "builtins:float",
                                Args::new([item(world, &e, &text("expire_at")).await?]),
                            )
                            .await?,
                        );
                    }
                    new_7.done()
                };
                let expire_at = op(
                    world,
                    Op::Add,
                    &call(world, "time:time", Args::default()).await?,
                    &delay_seconds,
                )
                .await?;
                let mut each_10 = Each::of(world, &paste_rs_urls).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let u = thing_11;
                    put_item(
                        world,
                        &by_url,
                        &u,
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                expire_at.clone(),
                                world
                                    .call(&by_url, "get", Args::new([u.clone(), Val::Float(0.0)]))
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                }
                call(
                    world,
                    "hermes_cli.debug:_save_pending",
                    Args::new([list({
                        let mut all_12 = Vec::new();
                        let mut each_13 =
                            Each::of(world, &world.call(&by_url, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let [part_15, part_16] = unpack(world, &thing_14).await?;
                            let u_2 = part_15;
                            let ts = part_16;
                            all_12.push({
                                let new_17 = NewDict::default();
                                new_17.put(text("url"), u_2.clone());
                                new_17.put(text("expire_at"), ts.clone());
                                new_17.done()
                            });
                        }
                        all_12
                    })]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_18) = &done_4 {
            let error_18 = error_18.clone();
            if takes(
                world,
                &error_18,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:TimeoutError")?,
                ]),
            )
            .await?
            {
                done_4 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.debug:logger").await?,
                            "debug",
                            Args::new([
                                text("could not schedule auto-delete for %s"),
                                paste_rs_urls.clone(),
                            ])
                            .with("exc_info", error_18.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_post_paste`
fn post_paste(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        let endpoint = locals.take("endpoint");
        let body = locals.take("body");
        let content_type = locals.take("content_type");
        let req = call(
            world,
            "urllib.request:Request",
            Args::new([endpoint.clone()])
                .with("data", body.clone())
                .with("method", text("POST"))
                .with("headers", {
                    let new_1 = NewDict::default();
                    new_1.put(text("Content-Type"), content_type.clone());
                    new_1.put(
                        text("User-Agent"),
                        world.look_up("hermes_cli.debug:_USER_AGENT").await?,
                    );
                    new_1.done()
                }),
        )
        .await?;
        let mut url = Val::None;
        let scope_2 = call(
            world,
            "urllib.request:urlopen",
            Args::new([req.clone()]).with("timeout", Val::Int(30)),
        )
        .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let resp = entered_4;
            url = world
                .call(
                    &world
                        .call(
                            &world.call(&resp, "read", Args::default()).await?,
                            "decode",
                            Args::new([text("utf-8")]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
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
        if !(world
            .is_true(
                &world
                    .call(&url, "startswith", Args::new([text("http")]))
                    .await?,
            )
            .await?)
        {
            let safe_response = call(
                world,
                "hermes_cli.debug:redact_debug_support_text",
                Args::new([url.clone()]).with("max_chars", Val::Int(200)),
            )
            .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Unexpected response from ");
                        shown_5 += &shown(world, &service, ' ', "").await?;
                        shown_5.push_str(": ");
                        shown_5 += &shown(world, &safe_response, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(url.clone())
    })
}

/// `hermes_cli.debug:_upload_paste_rs`
fn upload_paste_rs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        call(
            world,
            "hermes_cli.debug:_post_paste",
            Args::new([
                text("paste.rs"),
                world.look_up("hermes_cli.debug:_PASTE_RS_URL").await?,
                world
                    .call(&content, "encode", Args::new([text("utf-8")]))
                    .await?,
                text("text/plain; charset=utf-8"),
            ]),
        )
        .await
    })
}

/// `hermes_cli.debug:_upload_dpaste_com`
fn upload_dpaste_com(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let expiry_days = locals.take("expiry_days");
        let boundary = text("----HermesDebugBoundary9f3c");
        let fields = Val::tuple([
            Val::tuple([text("content"), content.clone()]),
            Val::tuple([text("syntax"), text("text")]),
            Val::tuple([
                text("expiry_days"),
                call(world, "builtins:str", Args::new([expiry_days.clone()])).await?,
            ]),
        ]);
        let body = world
            .call(
                &op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &text(""),
                            "join",
                            Args::new([list({
                                let mut all_1 = Vec::new();
                                let mut each_2 = Each::of(world, &fields).await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                                    let n = part_4;
                                    let v = part_5;
                                    all_1.push({
                                        let mut shown_6 = String::new();
                                        shown_6.push_str("--");
                                        shown_6 += &shown(world, &boundary, ' ', "").await?;
                                        shown_6.push_str(
                                            "\r\nContent-Disposition: form-data; name=\"",
                                        );
                                        shown_6 += &shown(world, &n, ' ', "").await?;
                                        shown_6.push_str("\"\r\n\r\n");
                                        shown_6 += &shown(world, &v, ' ', "").await?;
                                        shown_6.push_str("\r\n");
                                        Val::from(shown_6)
                                    });
                                }
                                all_1
                            })]),
                        )
                        .await?,
                    &{
                        let mut shown_7 = String::new();
                        shown_7.push_str("--");
                        shown_7 += &shown(world, &boundary, ' ', "").await?;
                        shown_7.push_str("--\r\n");
                        Val::from(shown_7)
                    },
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]),
            )
            .await?;
        call(
            world,
            "hermes_cli.debug:_post_paste",
            Args::new([
                text("dpaste.com"),
                world.look_up("hermes_cli.debug:_DPASTE_COM_URL").await?,
                body.clone(),
                {
                    let mut shown_8 = String::new();
                    shown_8.push_str("multipart/form-data; boundary=");
                    shown_8 += &shown(world, &boundary, ' ', "").await?;
                    Val::from(shown_8)
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.debug:upload_to_pastebin`
fn upload_to_pastebin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.shared("content");
        let expiry_days = locals.shared("expiry_days");
        let errors = list(vec![]);
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("paste.rs"),
                    world.closure(
                        "hermes_cli.debug:upload_to_pastebin.<locals>.<lambda>",
                        &[],
                        upload_to_pastebin_lambda,
                        vec![],
                        &[("content", &content)],
                    ),
                ]),
                Val::tuple([
                    text("dpaste.com"),
                    world.closure(
                        "hermes_cli.debug:upload_to_pastebin.<locals>.<lambda>",
                        &[],
                        upload_to_pastebin_lambda_2,
                        vec![],
                        &[("content", &content), ("expiry_days", &expiry_days)],
                    ),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let service = part_3;
            let upload = part_4;
            let mut done_5 = block(async {
                return Ok(Flow::Return(
                    world.call(&upload, "__call__", Args::default()).await?,
                ));
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &errors,
                                "append",
                                Args::new([{
                                    let mut shown_7 = String::new();
                                    shown_7 += &shown(world, &service, ' ', "").await?;
                                    shown_7.push_str(": ");
                                    shown_7 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_7)
                                }]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:RuntimeError",
                Args::new([op(
                    world,
                    Op::Add,
                    &text("Failed to upload to any paste service:\n  "),
                    &world
                        .call(&text("\n  "), "join", Args::new([errors.clone()]))
                        .await?,
                )
                .await?]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.debug:upload_to_pastebin.<locals>.<lambda>`
fn upload_to_pastebin_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.shared("content");
        Ok(call(
            world,
            "hermes_cli.debug:_upload_paste_rs",
            Args::new([content.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.debug:upload_to_pastebin.<locals>.<lambda>`
fn upload_to_pastebin_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.shared("content");
        let expiry_days = locals.shared("expiry_days");
        Ok(call(
            world,
            "hermes_cli.debug:_upload_dpaste_com",
            Args::new([content.get()]).with("expiry_days", expiry_days.get()),
        )
        .await?)
    })
}

/// `hermes_cli.debug:_primary_log_path`
fn primary_log_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_name = locals.take("log_name");
        let log_file_path = world.look_up("hermes_cli.logs:log_file_path").await?;
        world
            .call(&log_file_path, "__call__", Args::new([log_name.clone()]))
            .await
    })
}

/// `hermes_cli.debug:_missing_log_note`
fn missing_log_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_name = locals.take("log_name");
        let reason = world
            .call(
                &world.look_up("hermes_cli.debug:_CLIENT_SIDE_LOGS").await?,
                "get",
                Args::new([log_name.clone()]),
            )
            .await?;
        if reason.is_none() {
            return Ok(text("(file not found)"));
        }
        let primary = call(
            world,
            "hermes_cli.debug:_primary_log_path",
            Args::new([log_name.clone()]),
        )
        .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("(not on this host: ");
            shown_1 += &shown(world, &reason, ' ', "").await?;
            shown_1 += &shown(
                world,
                &if world.is_true(&primary).await? {
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str(" — expected at ");
                        shown_2 += &shown(world, &primary, ' ', "").await?;
                        Val::from(shown_2)
                    }
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug:_resolve_log_path`
fn resolve_log_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_name = locals.take("log_name");
        let primary = call(
            world,
            "hermes_cli.debug:_primary_log_path",
            Args::new([log_name.clone()]),
        )
        .await?;
        if primary.is_none() {
            return Ok(Val::None);
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                primary.clone(),
                op(world, Op::Div, &world.get(&primary, "parent").await?, &{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &world.get(&primary, "name").await?, ' ', "").await?;
                    shown_3.push_str(".1");
                    Val::from(shown_3)
                })
                .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let candidate = thing_2;
            if world
                .is_true(&world.call(&candidate, "exists", Args::default()).await?)
                .await?
                && (ordered(
                    world,
                    &world
                        .get(
                            &world.call(&candidate, "stat", Args::default()).await?,
                            "st_size",
                        )
                        .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Ok(candidate.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_read_tail_bytes`
fn read_tail_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_path = locals.take("log_path");
        let size = locals.take("size");
        let max_bytes = locals.take("max_bytes");
        let tail_lines = locals.take("tail_lines");
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([log_path.clone(), text("rb")]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let f = entered_3;
            if ordered(world, &size, &max_bytes, std::cmp::Ordering::is_le).await? {
                return Ok(Flow::Return(Val::tuple([
                    world.call(&f, "read", Args::default()).await?,
                    Val::Int(0),
                    Val::Bool(true),
                ])));
            }
            let mut chunk_size = Val::Int(8192);
            let mut pos = size.clone();
            let chunks = list(vec![]);
            let mut total = Val::Int(0);
            let mut newline_count = Val::Int(0);
            while (ordered(world, &pos, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (ordered(
                    world,
                    &total,
                    &op(world, Op::Mul, &max_bytes, &Val::Int(2)).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                && ((ordered(world, &total, &max_bytes, std::cmp::Ordering::is_lt).await?)
                    || (ordered(
                        world,
                        &newline_count,
                        &op(world, Op::Add, &tail_lines, &Val::Int(1)).await?,
                        std::cmp::Ordering::is_le,
                    )
                    .await?))
            {
                let read_size = call(
                    world,
                    "builtins:min",
                    Args::new([chunk_size.clone(), pos.clone()]),
                )
                .await?;
                pos = change(world, Op::Sub, &pos, &read_size).await?;
                world.call(&f, "seek", Args::new([pos.clone()])).await?;
                let chunk = world
                    .call(&f, "read", Args::new([read_size.clone()]))
                    .await?;
                world
                    .call(&chunks, "insert", Args::new([Val::Int(0), chunk.clone()]))
                    .await?;
                total = change(
                    world,
                    Op::Add,
                    &total,
                    &call(world, "builtins:len", Args::new([chunk.clone()])).await?,
                )
                .await?;
                newline_count = change(
                    world,
                    Op::Add,
                    &newline_count,
                    &world
                        .call(&chunk, "count", Args::new([Val::from(vec![10])]))
                        .await?,
                )
                .await?;
                chunk_size = call(
                    world,
                    "builtins:min",
                    Args::new([
                        op(world, Op::Mul, &chunk_size, &Val::Int(2)).await?,
                        Val::Int(65_536),
                    ]),
                )
                .await?;
            }
            let mut starts_on_boundary = Val::Bool(true);
            if ordered(world, &pos, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                world
                    .call(
                        &f,
                        "seek",
                        Args::new([op(world, Op::Sub, &pos, &Val::Int(1)).await?]),
                    )
                    .await?;
                starts_on_boundary = Val::Bool(
                    equal(
                        world,
                        &world.call(&f, "read", Args::new([Val::Int(1)])).await?,
                        &Val::from(vec![10]),
                    )
                    .await?,
                );
            }
            return Ok(Flow::Return(Val::tuple([
                world
                    .call(&Val::from(Vec::new()), "join", Args::new([chunks.clone()]))
                    .await?,
                pos.clone(),
                starts_on_boundary.clone(),
            ])));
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

/// `hermes_cli.debug:_truncate_complete_lines`
fn truncate_complete_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let max_bytes = locals.take("max_bytes");
        let raw = world
            .call(&text_, "encode", Args::new([text("utf-8")]))
            .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([raw.clone()])).await?,
            &max_bytes,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::tuple([text_.clone(), Val::Bool(false)]));
        }
        let cut = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([raw.clone()])).await?,
            &max_bytes,
        )
        .await?;
        let on_boundary = Val::Bool(
            equal(
                world,
                &item(
                    world,
                    &raw,
                    &slice(
                        world,
                        op(world, Op::Sub, &cut, &Val::Int(1)).await?,
                        cut.clone(),
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                &Val::from(vec![10]),
            )
            .await?,
        );
        let mut kept = item(
            world,
            &raw,
            &slice(world, cut.clone(), Val::None, Val::None).await?,
        )
        .await?;
        if !world.is_true(&on_boundary).await? {
            kept = if contains(world, &kept, &Val::from(vec![10])).await? {
                item(
                    world,
                    &world
                        .call(
                            &kept,
                            "split",
                            Args::new([Val::from(vec![10]), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?
            } else {
                Val::from(Vec::new())
            };
        }
        Ok(Val::tuple([
            world
                .call(
                    &kept,
                    "decode",
                    Args::new([text("utf-8")]).with("errors", text("replace")),
                )
                .await?,
            Val::Bool(true),
        ]))
    })
}

/// `hermes_cli.debug:_capture_log_snapshot`
fn capture_log_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_name = locals.take("log_name");
        let tail_lines = locals.take("tail_lines");
        let max_bytes = locals.take("max_bytes");
        let redact = locals.take("redact");
        let log_path = call(
            world,
            "hermes_cli.debug:_resolve_log_path",
            Args::new([log_name.clone()]),
        )
        .await?;
        if log_path.is_none() {
            let primary = call(
                world,
                "hermes_cli.debug:_primary_log_path",
                Args::new([log_name.clone()]),
            )
            .await?;
            let tail = if world.is_true(&primary).await?
                && world
                    .is_true(&world.call(&primary, "exists", Args::default()).await?)
                    .await?
            {
                text("(file empty)")
            } else {
                call(
                    world,
                    "hermes_cli.debug:_missing_log_note",
                    Args::new([log_name.clone()]),
                )
                .await?
            };
            return call(
                world,
                "hermes_cli.debug:LogSnapshot",
                Args::default()
                    .with("path", Val::None)
                    .with("tail_text", tail.clone())
                    .with("full_text", Val::None),
            )
            .await;
        }
        let mut done_1 = block(async {
            let size = world
                .get(
                    &world.call(&log_path, "stat", Args::default()).await?,
                    "st_size",
                )
                .await?;
            if equal(world, &size, &Val::Int(0)).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.debug:LogSnapshot",
                        Args::default()
                            .with("path", log_path.clone())
                            .with("tail_text", text("(file empty)"))
                            .with("full_text", Val::None),
                    )
                    .await?,
                ));
            }
            let [part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.debug:_read_tail_bytes",
                    Args::new([
                        log_path.clone(),
                        size.clone(),
                        max_bytes.clone(),
                        tail_lines.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            let raw = part_2;
            let start_offset = part_3;
            let starts_on_boundary = part_4;
            let mut all_text = world
                .call(
                    &raw,
                    "decode",
                    Args::new([text("utf-8")]).with("errors", text("replace")),
                )
                .await?;
            if world.is_true(&redact).await? {
                all_text = call(
                    world,
                    "hermes_cli.debug:redact_debug_support_text",
                    Args::new([all_text.clone()]),
                )
                .await?;
            }
            if world.is_true(&start_offset).await? && !world.is_true(&starts_on_boundary).await? {
                all_text = if contains(world, &all_text, &text("\n")).await? {
                    item(
                        world,
                        &world
                            .call(&all_text, "split", Args::new([text("\n"), Val::Int(1)]))
                            .await?,
                        &Val::Int(1),
                    )
                    .await?
                } else {
                    text("")
                };
            }
            let tail_text = world
                .call(
                    &world
                        .call(
                            &text(""),
                            "join",
                            Args::new([item(
                                world,
                                &world
                                    .call(
                                        &all_text,
                                        "splitlines",
                                        Args::default().with("keepends", Val::Bool(true)),
                                    )
                                    .await?,
                                &slice(
                                    world,
                                    negative(world, &tail_lines).await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?]),
                        )
                        .await?,
                    "rstrip",
                    Args::new([text("\n")]),
                )
                .await?;
            let [part_5, part_6] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.debug:_truncate_complete_lines",
                    Args::new([all_text.clone(), max_bytes.clone()]),
                )
                .await?,
            )
            .await?;
            let mut full_text = part_5;
            let capped = part_6;
            let truncated = {
                let first_7 = capped.clone();
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::Bool(ordered(world, &size, &max_bytes, std::cmp::Ordering::is_gt).await?)
                }
            };
            if world.is_true(&truncated).await? {
                full_text = {
                    let mut shown_8 = String::new();
                    shown_8.push_str("[... truncated — showing last ~");
                    shown_8 += &shown(
                        world,
                        &op(world, Op::Floor, &max_bytes, &Val::Int(1024)).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_8.push_str("KB ...]\n");
                    shown_8 += &shown(world, &full_text, ' ', "").await?;
                    Val::from(shown_8)
                };
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.debug:LogSnapshot",
                    Args::default()
                        .with("path", log_path.clone())
                        .with("tail_text", tail_text.clone())
                        .with("full_text", full_text.clone()),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_9.clone());
                done_1 = block(async {
                    let error = call(
                        world,
                        "hermes_cli.debug:redact_debug_support_text",
                        Args::new([exc.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.debug:LogSnapshot",
                            Args::default()
                                .with("path", log_path.clone())
                                .with("tail_text", {
                                    let mut shown_10 = String::new();
                                    shown_10.push_str("(error reading: ");
                                    shown_10 += &shown(world, &error, ' ', "").await?;
                                    shown_10.push_str(")");
                                    Val::from(shown_10)
                                })
                                .with("full_text", Val::None),
                        )
                        .await?,
                    ));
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

/// `hermes_cli.debug:_tail_budget`
fn tail_budget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let log_lines = locals.take("log_lines");
        Ok(if equal(world, &name, &text("agent")).await? {
            log_lines.clone()
        } else {
            call(
                world,
                "builtins:min",
                Args::new([log_lines.clone(), Val::Int(100)]),
            )
            .await?
        })
    })
}

/// `hermes_cli.debug:_capture_default_log_snapshots`
fn capture_default_log_snapshots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_lines = locals.take("log_lines");
        let redact = locals.take("redact");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.look_up("hermes_cli.debug:_REPORT_LOGS").await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                new_1.put(
                    name.clone(),
                    call(
                        world,
                        "hermes_cli.debug:_capture_log_snapshot",
                        Args::new([name.clone()])
                            .with(
                                "tail_lines",
                                call(
                                    world,
                                    "hermes_cli.debug:_tail_budget",
                                    Args::new([name.clone(), log_lines.clone()]),
                                )
                                .await?,
                            )
                            .with("redact", redact.clone()),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.debug:_ThreadStdoutCapture.__init__`
fn thread_stdout_capture_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let passthrough = locals.take("passthrough");
        world
            .set(
                &this,
                "_owner",
                call(world, "threading:get_ident", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_buffer",
                call(world, "io:StringIO", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_passthrough", passthrough.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_ThreadStdoutCapture.writable`
fn thread_stdout_capture_writable(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.debug:_ThreadStdoutCapture.write`
fn thread_stdout_capture_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        if equal(
            world,
            &call(world, "threading:get_ident", Args::default()).await?,
            &world.get(&this, "_owner").await?,
        )
        .await?
        {
            return world
                .call(
                    &world.get(&this, "_buffer").await?,
                    "write",
                    Args::new([text_.clone()]),
                )
                .await;
        }
        world
            .call(
                &world.get(&this, "_passthrough").await?,
                "write",
                Args::new([text_.clone()]),
            )
            .await
    })
}

/// `hermes_cli.debug:_ThreadStdoutCapture.flush`
fn thread_stdout_capture_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !equal(
            world,
            &call(world, "threading:get_ident", Args::default()).await?,
            &world.get(&this, "_owner").await?,
        )
        .await?
        {
            world
                .call(
                    &world.get(&this, "_passthrough").await?,
                    "flush",
                    Args::default(),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_ThreadStdoutCapture.getvalue`
fn thread_stdout_capture_getvalue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_buffer").await?,
                "getvalue",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.debug:_capture_dump`
fn capture_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let redact = locals.take("redact");
        let run_dump = world.look_up("hermes_cli.dump:run_dump").await?;
        let mut capture = Val::None;
        let scope_1 = world.look_up("hermes_cli.debug:_DUMP_CAPTURE_LOCK").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            capture = call(
                world,
                "hermes_cli.debug:_ThreadStdoutCapture",
                Args::new([world.look_up("sys:stdout").await?]),
            )
            .await?;
            let scope_3 = call(
                world,
                "contextlib:redirect_stdout",
                Args::new([capture.clone()]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let scope_5 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:SystemExit")?]),
                )
                .await?;
                enter(world, &scope_5).await?;
                let done_6 = block(async {
                    world
                        .call(
                            &run_dump,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.debug:SimpleNamespace",
                                Args::default().with("show_keys", Val::Bool(false)),
                            )
                            .await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let text_ = world.call(&capture, "getvalue", Args::default()).await?;
        Ok(if world.is_true(&redact).await? {
            call(
                world,
                "hermes_cli.debug:redact_debug_support_text",
                Args::new([text_.clone()]),
            )
            .await?
        } else {
            text_.clone()
        })
    })
}

/// `hermes_cli.debug:collect_debug_report`
fn collect_debug_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_lines = locals.take("log_lines");
        let dump_text = locals.take("dump_text");
        let mut log_snapshots = locals.take("log_snapshots");
        let buf = call(world, "io:StringIO", Args::default()).await?;
        world
            .call(
                &buf,
                "write",
                Args::new([{
                    let first_1 = dump_text.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(world, "hermes_cli.debug:_capture_dump", Args::default()).await?
                    }
                }]),
            )
            .await?;
        if log_snapshots.is_none() {
            log_snapshots = call(
                world,
                "hermes_cli.debug:_capture_default_log_snapshots",
                Args::new([log_lines.clone()]),
            )
            .await?;
        }
        let scope_2 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let get_sanitizer_heal_stats = world
                .look_up("agent.agent_runtime_helpers:get_sanitizer_heal_stats")
                .await?;
            let heal_stats = world
                .call(&get_sanitizer_heal_stats, "__call__", Args::default())
                .await?;
            if world.is_true(&heal_stats).await? {
                world
                    .call(
                        &buf,
                        "write",
                        Args::new([text("\n\n--- transcript sanitiser heal counters ---\n")]),
                    )
                    .await?;
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([world.call(&heal_stats, "items", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let sess = part_6;
                    let st = part_7;
                    world
                        .call(
                            &buf,
                            "write",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("session ");
                                shown_8 += &shown(world, &sess, ' ', "").await?;
                                shown_8.push_str(": ");
                                shown_8 += &shown(
                                    world,
                                    &item(world, &st, &text("heal_events")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str(" heal events, ");
                                shown_8 += &shown(
                                    world,
                                    &item(world, &st, &text("messages_healed")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str(" messages healed, escalated=");
                                shown_8 += &shown(
                                    world,
                                    &item(world, &st, &text("escalated")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str("\n");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.call(&buf, "write", Args::new([text("\n")])).await?;
        let log_files = world.look_up("hermes_cli.logs:LOG_FILES").await?;
        let mut each_9 = Each::of(
            world,
            &world.look_up("hermes_cli.debug:_REPORT_LOGS").await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let name = thing_10;
            let snap = world
                .call(&log_snapshots, "get", Args::new([name.clone()]))
                .await?;
            if snap.is_none() {
                continue;
            }
            let filename = world
                .call(
                    &log_files,
                    "get",
                    Args::new([name.clone(), {
                        let mut shown_11 = String::new();
                        shown_11 += &shown(world, &name, ' ', "").await?;
                        shown_11.push_str(".log");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
            world
                .call(
                    &buf,
                    "write",
                    Args::new([{
                        let mut shown_12 = String::new();
                        shown_12.push_str("\n--- ");
                        shown_12 += &shown(world, &filename, ' ', "").await?;
                        shown_12.push_str(" (last ");
                        shown_12 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.debug:_tail_budget",
                                Args::new([name.clone(), log_lines.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(" lines) ---\n");
                        shown_12 +=
                            &shown(world, &world.get(&snap, "tail_text").await?, ' ', "").await?;
                        shown_12.push_str("\n");
                        Val::from(shown_12)
                    }]),
                )
                .await?;
        }
        world.call(&buf, "getvalue", Args::default()).await
    })
}

/// `hermes_cli.debug:collect_share_bundle`
fn collect_share_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_lines = locals.take("log_lines");
        let redact = locals.take("redact");
        let dump_text = call(
            world,
            "hermes_cli.debug:_capture_dump",
            Args::default().with("redact", redact.clone()),
        )
        .await?;
        let log_snapshots = call(
            world,
            "hermes_cli.debug:_capture_default_log_snapshots",
            Args::new([log_lines.clone()]).with("redact", redact.clone()),
        )
        .await?;
        let report = call(
            world,
            "hermes_cli.debug:collect_debug_report",
            Args::default()
                .with("log_lines", log_lines.clone())
                .with("dump_text", dump_text.clone())
                .with("log_snapshots", log_snapshots.clone()),
        )
        .await?;
        let banner = if world.is_true(&redact).await? {
            world.look_up("hermes_cli.debug:_REDACTION_BANNER").await?
        } else {
            text("")
        };
        let bundle = {
            let new_1 = NewDict::default();
            new_1.put(text("report"), op(world, Op::Add, &banner, &report).await?);
            new_1.done()
        };
        let log_files = world.look_up("hermes_cli.logs:LOG_FILES").await?;
        let mut full = Val::None;
        let mut filename = Val::None;
        let mut each_2 =
            Each::of(world, &world.look_up("hermes_cli.debug:_FULL_LOGS").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let name = thing_3;
            if world
                .is_true(&{
                    full = world
                        .get(&item(world, &log_snapshots, &name).await?, "full_text")
                        .await?;
                    full.clone()
                })
                .await?
            {
                filename = world
                    .call(
                        &log_files,
                        "get",
                        Args::new([name.clone(), {
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &name, ' ', "").await?;
                            shown_4.push_str(".log");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                put_item(
                    world,
                    &bundle,
                    &filename,
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &op(world, Op::Add, &banner, &dump_text).await?,
                            &{
                                let mut shown_5 = String::new();
                                shown_5.push_str("\n\n--- full ");
                                shown_5 += &shown(world, &filename, ' ', "").await?;
                                shown_5.push_str(" ---\n");
                                Val::from(shown_5)
                            },
                        )
                        .await?,
                        &full,
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(bundle.clone())
    })
}

/// `hermes_cli.debug:build_nous_bundle`
fn build_nous_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bundle = locals.take("bundle");
        let redact = locals.take("redact");
        let envelope = {
            let new_1 = NewDict::default();
            new_1.put(
                text("format"),
                world
                    .look_up("hermes_cli.debug:_NOUS_BUNDLE_FORMAT")
                    .await?,
            );
            new_1.put(
                text("redacted"),
                call(world, "builtins:bool", Args::new([redact.clone()])).await?,
            );
            new_1.put(
                text("created"),
                world
                    .call(
                        &call(
                            world,
                            "datetime:datetime.now",
                            Args::new([world.look_up("datetime:UTC").await?]),
                        )
                        .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.put(text("files"), bundle.clone());
            new_1.done()
        };
        call(
            world,
            "gzip:compress",
            Args::new([world
                .call(
                    &call(world, "json:dumps", Args::new([envelope.clone()])).await?,
                    "encode",
                    Args::new([text("utf-8")]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.debug:build_debug_share`
fn build_debug_share(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_lines = locals.take("log_lines");
        let expiry = locals.take("expiry");
        let mut _redact = locals.take("redact");
        let collect_public_summary = world
            .look_up("hermes_cli.debug_summary:collect_public_summary")
            .await?;
        _redact = Val::None;
        call(
            world,
            "hermes_cli.debug:_best_effort_sweep_expired_pastes",
            Args::default(),
        )
        .await?;
        let report = world
            .call(
                &collect_public_summary,
                "__call__",
                Args::default().with("log_lines", log_lines.clone()),
            )
            .await?;
        let urls = {
            let new_1 = NewDict::default();
            new_1.put(
                text("Report"),
                call(
                    world,
                    "hermes_cli.debug:upload_to_pastebin",
                    Args::new([report.clone()]).with("expiry_days", expiry.clone()),
                )
                .await?,
            );
            new_1.done()
        };
        call(
            world,
            "hermes_cli.debug:_schedule_auto_delete",
            Args::new([call(
                world,
                "builtins:list",
                Args::new([world.call(&urls, "values", Args::default()).await?]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.debug:DebugShareResult",
            Args::default()
                .with("urls", urls.clone())
                .with("failures", list(vec![]))
                .with("redacted", Val::Bool(true))
                .with(
                    "auto_delete_seconds",
                    world
                        .look_up("hermes_cli.debug:_AUTO_DELETE_SECONDS")
                        .await?,
                )
                .with("report", report.clone()),
        )
        .await
    })
}

/// `hermes_cli.debug:share_debug_bundle_to_nous`
fn share_debug_bundle_to_nous(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_lines = locals.take("log_lines");
        let redact = locals.take("redact");
        let share_to_nous = world
            .look_up("hermes_cli.diagnostics_upload:share_to_nous")
            .await?;
        call(
            world,
            "hermes_cli.debug:_best_effort_sweep_expired_pastes",
            Args::default(),
        )
        .await?;
        let bundle = call(
            world,
            "hermes_cli.debug:collect_share_bundle",
            Args::default()
                .with("log_lines", log_lines.clone())
                .with("redact", redact.clone()),
        )
        .await?;
        if world.is_true(&redact).await? {
            world
                .call(
                    &world.look_up("hermes_cli.debug:logger").await?,
                    "info",
                    Args::new([text(
                        "hermes debug share --nous: applied force-mode redaction before upload",
                    )]),
                )
                .await?;
        }
        let res = world
            .call(
                &share_to_nous,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.debug:build_nous_bundle",
                    Args::new([bundle.clone()]).with("redact", redact.clone()),
                )
                .await?]),
            )
            .await?;
        let result = call(
            world,
            "hermes_cli.debug:NousShareResult",
            Args::default()
                .with("view_url", {
                    let first_1 = world
                        .call(&res, "get", Args::new([text("viewUrl")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(&res, "get", Args::new([text("view_url")]))
                            .await?
                    }
                })
                .with(
                    "upload_id",
                    world.call(&res, "get", Args::new([text("id")])).await?,
                )
                .with("expires_at", {
                    let first_2 = world
                        .call(&res, "get", Args::new([text("expiresAt")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        world
                            .call(&res, "get", Args::new([text("expires_at")]))
                            .await?
                    }
                }),
        )
        .await?;
        if !(world
            .is_true(&world.get(&result, "view_url").await?)
            .await?)
            && !(world
                .is_true(&world.get(&result, "upload_id").await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("upload succeeded but returned no view URL or id")]),
                )
                .await?,
            )
            .await);
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.debug:_confirm_upload`
fn confirm_upload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("yes"), Val::Bool(false)]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
            .await?)
        {
            call(world, "builtins:print", Args::new([text("ERROR: Non-interactive mode requires --yes to confirm upload.\n       This prevents accidental exposure of personal data.\n       Use --local to view the report without uploading.")]).with("file", world.look_up("sys:stderr").await?)).await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        let mut answer = Val::None;
        let mut done_1 = block(async {
            answer = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:input",
                                Args::new([text("Upload debug report? [y/N] ")]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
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
                    world.name("builtins:EOFError")?,
                    world.name("builtins:KeyboardInterrupt")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    answer = text("");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if contains(world, &Val::tuple([text("y"), text("yes")]), &answer).await? {
            return Ok(Val::Bool(true));
        }
        call(world, "builtins:print", Args::new([text("Aborted.")])).await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.debug:run_debug_share`
fn run_debug_share(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let log_lines = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("lines"), Val::Int(200)]),
        )
        .await?;
        let expiry = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("expire"), Val::Int(1)]),
        )
        .await?;
        let redact = Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("no_redact"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?),
        );
        let mut label = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("local"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.debug:_best_effort_sweep_expired_pastes",
                Args::default(),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text("Collecting debug report...")]),
            )
            .await?;
            let bundle = call(
                world,
                "hermes_cli.debug:collect_share_bundle",
                Args::default()
                    .with("log_lines", log_lines.clone())
                    .with("redact", redact.clone()),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([item(world, &bundle, &text("report")).await?]),
            )
            .await?;
            let mut each_1 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("FULL agent.log"), text("agent.log")]),
                    Val::tuple([text("FULL gateway.log"), text("gateway.log")]),
                    Val::tuple([text("FULL gui.log"), text("gui.log")]),
                    Val::tuple([text("FULL desktop.log"), text("desktop.log")]),
                    Val::tuple([text("FULL update.log"), text("update.log")]),
                    Val::tuple([
                        text("FULL desktop-update-handoff.log"),
                        text("desktop-update-handoff.log"),
                    ]),
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let title = part_3;
                label = part_4;
                let body = world
                    .call(&bundle, "get", Args::new([label.clone()]))
                    .await?;
                if world.is_true(&body).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("\n\n");
                            shown_5 += &shown(
                                world,
                                &op(world, Op::Mul, &text("="), &Val::Int(60)).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                    call(world, "builtins:print", Args::new([title.clone()])).await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6 += &shown(
                                world,
                                &op(world, Op::Mul, &text("="), &Val::Int(60)).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6.push_str("\n");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
                    call(world, "builtins:print", Args::new([body.clone()])).await?;
                }
            }
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("nous"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.debug:_run_debug_share_nous",
                Args::new([args_.clone()])
                    .with("log_lines", log_lines.clone())
                    .with("redact", redact.clone()),
            )
            .await;
        }
        call(
            world,
            "builtins:print",
            Args::new([world.look_up("hermes_cli.debug:_PRIVACY_NOTICE").await?]),
        )
        .await?;
        if !world.is_true(&redact).await? {
            call(world, "builtins:print", Args::new([text("Note: --no-redact only affects --nous; the public summary never carries log text.\n")])).await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.debug:_confirm_upload",
                    Args::new([args_.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([text("Collecting debug summary...\nUploading...")]),
        )
        .await?;
        let mut result = Val::None;
        let mut done_7 = block(async {
            result = call(
                world,
                "hermes_cli.debug:build_debug_share",
                Args::default()
                    .with("log_lines", log_lines.clone())
                    .with("expiry", expiry.clone())
                    .with("redact", redact.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:RuntimeError")?).await? {
                let exc = Val::from(error_8.clone());
                done_7 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("\nUpload failed: ");
                            shown_9 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.debug:redact_debug_support_text",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_9)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([text(
                            "\nRun `hermes debug share --local` to print the report instead.\n",
                        )]),
                    )
                    .await?;
                    call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let label_width = call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(world, &world.get(&result, "urls").await?).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let k = thing_12;
                    all_10.push(call(world, "builtins:len", Args::new([k.clone()])).await?);
                }
                all_10
            })]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text("\nDebug summary uploaded:")]),
        )
        .await?;
        let mut each_13 = Each::of(
            world,
            &world
                .call(&world.get(&result, "urls").await?, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16] = unpack(world, &thing_14).await?;
            label = part_15;
            let url = part_16;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_17 = String::new();
                    shown_17.push_str("  ");
                    shown_17 += &shown(
                        world,
                        &label,
                        ' ',
                        &{
                            let mut shown_18 = String::new();
                            shown_18.push_str("<");
                            shown_18 += &shown(world, &label_width, ' ', "").await?;
                            Val::from(shown_18)
                        }
                        .to_text(),
                    )
                    .await?;
                    shown_17.push_str("  ");
                    shown_17 += &shown(world, &url, ' ', "").await?;
                    Val::from(shown_17)
                }]),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&result, "failures").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_19 = String::new();
                    shown_19.push_str("\n  (failed to upload: ");
                    shown_19 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&result, "failures").await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_19.push_str(")");
                    Val::from(shown_19)
                }]),
            )
            .await?;
        }
        let dpaste_urls = list({
            let mut all_20 = Vec::new();
            let mut each_21 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&result, "urls").await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_22) = each_21.next(world).await? {
                let u = thing_22;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.debug:_is_dpaste_url",
                            Args::new([u.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_20.push(u.clone());
            }
            all_20
        });
        if world.is_true(&dpaste_urls).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_23 = String::new();
                    shown_23.push_str("\n⏱  paste.rs pastes will auto-delete in ");
                    shown_23 += &shown(
                        world,
                        &op(
                            world,
                            Op::Floor,
                            &world.get(&result, "auto_delete_seconds").await?,
                            &Val::Int(3600),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_23.push_str(" hours.");
                    Val::from(shown_23)
                }]),
            )
            .await?;
            call(world, "builtins:print", Args::new([{ let mut shown_24 = String::new();
shown_24.push_str("⚠️  ");
shown_24 += &shown(world, &call(world, "builtins:len", Args::new([dpaste_urls.clone()])).await?, ' ', "").await?;
shown_24.push_str(" of ");
shown_24 += &shown(world, &call(world, "builtins:len", Args::new([world.get(&result, "urls").await?])).await?, ' ', "").await?;
shown_24.push_str(" upload(s) fell back to dpaste.com: those pastes stay public for ");
shown_24 += &shown(world, &expiry, ' ', "").await?;
shown_24.push_str(" day(s) and CANNOT be deleted with `hermes debug delete`.\n\nShare these links with the Hermes team for support.");
Val::from(shown_24) }])).await?;
            call(
                world,
                "builtins:print",
                Args::new([world.look_up("hermes_cli.debug:_FULL_LOGS_HINT").await?]),
            )
            .await?;
        } else {
            call(world, "builtins:print", Args::new([{ let mut shown_25 = String::new();
shown_25.push_str("\n⏱  Pastes will auto-delete in ");
shown_25 += &shown(world, &op(world, Op::Floor, &world.get(&result, "auto_delete_seconds").await?, &Val::Int(3600)).await?, ' ', "").await?;
shown_25.push_str(" hours.\nTo delete now:  hermes debug delete <url>\n\nShare these links with the Hermes team for support.");
Val::from(shown_25) }])).await?;
            call(
                world,
                "builtins:print",
                Args::new([world.look_up("hermes_cli.debug:_FULL_LOGS_HINT").await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:run_debug_slash`
fn run_debug_slash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_original = locals.take("cmd_original");
        let words = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &item(
                    world,
                    &world.call(&cmd_original, "split", Args::default()).await?,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let w = thing_3;
                all_1.push(world.call(&w, "lower", Args::default()).await?);
            }
            all_1
        })
        .await?;
        let local = Val::Bool(contains(world, &words, &text("local")).await?);
        let nous = Val::Bool(
            (contains(world, &words, &text("nous")).await?) && !world.is_true(&local).await?,
        );
        if !world.is_true(&local).await?
            && ((!contains(world, &words, &text("upload")).await?)
                || world
                    .is_true(
                        &op(
                            world,
                            Op::Sub,
                            &words,
                            &set(world, vec![text("upload"), text("nous")]).await?,
                        )
                        .await?,
                    )
                    .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([if world.is_true(&nous).await? {
                    world
                        .look_up("hermes_cli.debug:_NOUS_PRIVACY_NOTICE")
                        .await?
                } else {
                    world.look_up("hermes_cli.debug:_PRIVACY_NOTICE").await?
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Nothing was uploaded. Run `/debug ");
                    shown_4 += &shown(
                        world,
                        &if world.is_true(&nous).await? {
                            text("nous upload")
                        } else {
                            text("upload")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(
                        "` to upload, or `/debug local` to view the report without uploading.",
                    );
                    Val::from(shown_4)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.debug:run_debug_share",
            Args::new([call(
                world,
                "hermes_cli.debug:SimpleNamespace",
                Args::default()
                    .with("lines", Val::Int(200))
                    .with("expire", Val::Int(1))
                    .with("local", local.clone())
                    .with("nous", nous.clone())
                    .with("yes", Val::Bool(true)),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:_run_debug_share_nous`
fn run_debug_share_nous(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let log_lines = locals.take("log_lines");
        let redact = locals.take("redact");
        call(
            world,
            "builtins:print",
            Args::new([world
                .look_up("hermes_cli.debug:_NOUS_PRIVACY_NOTICE")
                .await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.debug:_confirm_upload",
                    Args::new([args_.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !world.is_true(&redact).await? {
            call(world, "builtins:print", Args::new([text("⚠️  --no-redact is set: secrets in your logs will NOT be redacted before upload.\n")])).await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([text(
                "Collecting debug report...\nUploading to Nous diagnostics storage...",
            )]),
        )
        .await?;
        let mut res = Val::None;
        let mut done_1 = block(async {
            res = call(
                world,
                "hermes_cli.debug:share_debug_bundle_to_nous",
                Args::default()
                    .with("log_lines", log_lines.clone())
                    .with("redact", redact.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
let edge_block = world.look_up("pm.network:edge_block").await?;
let error = call(world, "hermes_cli.debug:redact_debug_support_text", Args::new([exc.clone()])).await?;
let cause = { let first_3 = world.call(&edge_block, "__call__", Args::new([exc.clone()])).await?;
if world.is_true(&first_3).await? { first_3 } else { text("The Nous diagnostics service may be unavailable or not yet provisioned") } };
call(world, "builtins:print", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("\nNous upload failed: ");
shown_4 += &shown(world, &error, ' ', "").await?;
shown_4.push_str("\n\n");
shown_4 += &shown(world, &cause, ' ', "").await?;
shown_4.push_str(".\nRun `hermes debug share --local` to print the report instead, or `hermes debug share` to upload to a public paste service.\n");
Val::from(shown_4) }]).with("file", world.look_up("sys:stderr").await?)).await?;
call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([text("\nDebug bundle uploaded to Nous (private):")]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([
                if world.is_true(&world.get(&res, "view_url").await?).await? {
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str("  View URL  ");
                        shown_5 +=
                            &shown(world, &world.get(&res, "view_url").await?, ' ', "").await?;
                        Val::from(shown_5)
                    }
                } else {
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("  (no view URL returned; upload id: ");
                        shown_6 +=
                            &shown(world, &world.get(&res, "upload_id").await?, ' ', "").await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    }
                },
            ]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([
                if world.is_true(&world.get(&res, "expires_at").await?).await? {
                    {
                        let mut shown_7 = String::new();
                        shown_7.push_str("\n⏱  Auto-deletes at ");
                        shown_7 +=
                            &shown(world, &world.get(&res, "expires_at").await?, ' ', "").await?;
                        shown_7.push_str(" (14-day retention).");
                        Val::from(shown_7)
                    }
                } else {
                    text("\n⏱  Auto-deletes after 14 days.")
                },
            ]),
        )
        .await?;
        call(world, "builtins:print", Args::new([text("\nShare this private link with the Nous team — only Nous staff (via Google login) can open it.\n\nPick up the discussion in:\n  GitHub Issues        https://github.com/NousResearch/hermes-agent/issues\n  Nous Portal Support  https://portal.nousresearch.com/help\n  Discord              https://discord.gg/NousResearch")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:run_debug_delete`
fn run_debug_delete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let urls = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("urls"), list(vec![])]),
        )
        .await?;
        if !world.is_true(&urls).await? {
            call(world, "builtins:print", Args::new([text("Usage: hermes debug delete <url> [<url> ...]\n  Deletes paste.rs pastes uploaded by 'hermes debug share'.")])).await?;
            return Ok(Val::None);
        }
        let mut exc = Val::None;
        let mut safe_url = Val::None;
        let mut each_1 = Each::of(world, &urls).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let url = thing_2;
            let mut done_3 = block(async {
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.debug:delete_paste",
                            Args::new([url.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("  ✓ Deleted: ");
                            shown_4 += &shown(world, &url, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("  ✗ Failed to delete: ");
                            shown_5 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.debug:redact_debug_support_text",
                                    Args::new([url.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str(" (unexpected response)");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_6.clone());
                    done_3 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("  ✗ ");
                                shown_7 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.debug:redact_debug_support_text",
                                        Args::new([exc.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_7)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_6.clone());
                    done_3 = block(async {
                        safe_url = call(
                            world,
                            "hermes_cli.debug:redact_debug_support_text",
                            Args::new([url.clone()]),
                        )
                        .await?;
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("  ✗ Could not delete ");
                                shown_8 += &shown(world, &safe_url, ' ', "").await?;
                                shown_8.push_str(": ");
                                shown_8 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.debug:redact_debug_support_text",
                                        Args::new([exc.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_8)
                            }]),
                        )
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
        Ok(Val::None)
    })
}

/// `hermes_cli.debug:run_debug`
fn run_debug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        call(
            world,
            "hermes_cli.debug:_best_effort_sweep_expired_pastes",
            Args::default(),
        )
        .await?;
        let handler = world
            .call(
                &{
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("share"),
                        world.look_up("hermes_cli.debug:run_debug_share").await?,
                    );
                    new_1.put(
                        text("delete"),
                        world.look_up("hermes_cli.debug:run_debug_delete").await?,
                    );
                    new_1.done()
                },
                "get",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("debug_command"), Val::None]),
                )
                .await?]),
            )
            .await?;
        if handler.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([world.look_up("hermes_cli.debug:_DEBUG_USAGE").await?]),
            )
            .await?;
        } else {
            world
                .call(&handler, "__call__", Args::new([args_.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.debug:_pending_file", pending_file),
    code!("hermes_cli.debug:_load_pending", load_pending),
    code!("hermes_cli.debug:_save_pending", save_pending),
    code!("hermes_cli.debug:_pending_lock", pending_lock),
    code!(
        "hermes_cli.debug:_sweep_expired_pastes",
        sweep_expired_pastes
    ),
    code!("hermes_cli.debug:_keep_after_sweep", keep_after_sweep),
    code!(
        "hermes_cli.debug:_best_effort_sweep_expired_pastes",
        best_effort_sweep_expired_pastes
    ),
    code!("hermes_cli.debug:_extract_paste_id", extract_paste_id),
    code!("hermes_cli.debug:_is_dpaste_url", is_dpaste_url),
    code!("hermes_cli.debug:delete_paste", delete_paste),
    code!(
        "hermes_cli.debug:_schedule_auto_delete",
        schedule_auto_delete
    ),
    code!("hermes_cli.debug:_post_paste", post_paste),
    code!("hermes_cli.debug:_upload_paste_rs", upload_paste_rs),
    code!("hermes_cli.debug:_upload_dpaste_com", upload_dpaste_com),
    code!("hermes_cli.debug:upload_to_pastebin", upload_to_pastebin),
    code!("hermes_cli.debug:_primary_log_path", primary_log_path),
    code!("hermes_cli.debug:_missing_log_note", missing_log_note),
    code!("hermes_cli.debug:_resolve_log_path", resolve_log_path),
    code!("hermes_cli.debug:_read_tail_bytes", read_tail_bytes),
    code!(
        "hermes_cli.debug:_truncate_complete_lines",
        truncate_complete_lines
    ),
    code!(
        "hermes_cli.debug:_capture_log_snapshot",
        capture_log_snapshot
    ),
    code!("hermes_cli.debug:_tail_budget", tail_budget),
    code!(
        "hermes_cli.debug:_capture_default_log_snapshots",
        capture_default_log_snapshots
    ),
    code!(
        "hermes_cli.debug:_ThreadStdoutCapture.__init__",
        thread_stdout_capture_init
    ),
    code!(
        "hermes_cli.debug:_ThreadStdoutCapture.writable",
        thread_stdout_capture_writable
    ),
    code!(
        "hermes_cli.debug:_ThreadStdoutCapture.write",
        thread_stdout_capture_write
    ),
    code!(
        "hermes_cli.debug:_ThreadStdoutCapture.flush",
        thread_stdout_capture_flush
    ),
    code!(
        "hermes_cli.debug:_ThreadStdoutCapture.getvalue",
        thread_stdout_capture_getvalue
    ),
    code!("hermes_cli.debug:_capture_dump", capture_dump),
    code!(
        "hermes_cli.debug:collect_debug_report",
        collect_debug_report
    ),
    code!(
        "hermes_cli.debug:collect_share_bundle",
        collect_share_bundle
    ),
    code!("hermes_cli.debug:build_nous_bundle", build_nous_bundle),
    code!("hermes_cli.debug:build_debug_share", build_debug_share),
    code!(
        "hermes_cli.debug:share_debug_bundle_to_nous",
        share_debug_bundle_to_nous
    ),
    code!("hermes_cli.debug:_confirm_upload", confirm_upload),
    code!("hermes_cli.debug:run_debug_share", run_debug_share),
    code!("hermes_cli.debug:run_debug_slash", run_debug_slash),
    code!(
        "hermes_cli.debug:_run_debug_share_nous",
        run_debug_share_nous
    ),
    code!("hermes_cli.debug:run_debug_delete", run_debug_delete),
    code!("hermes_cli.debug:run_debug", run_debug),
];
