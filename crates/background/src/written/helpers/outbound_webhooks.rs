//! `agent.outbound_webhooks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.outbound_webhooks:WebhookTarget.label`
fn webhook_target_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = world.get(&this, "name").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&this, "url").await?
            }
        })
    })
}

/// `agent.outbound_webhooks:register_from_config`
fn register_from_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let safe_worker_enabled = world
            .look_up("agent.safe_worker_policy:safe_worker_enabled")
            .await?;
        if world
            .is_true(
                &world
                    .call(&safe_worker_enabled, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(list(vec![]));
        }
        if !(world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let env_var_enabled = world.look_up("utils:env_var_enabled").await?;
        if world
            .is_true(
                &world
                    .call(
                        &env_var_enabled,
                        "__call__",
                        Args::new([text("HERMES_SAFE_MODE")]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &world.look_up("agent.outbound_webhooks:logger").await?,
                    "info",
                    Args::new([text(
                        "HERMES_SAFE_MODE=1 — outbound webhook registration skipped",
                    )]),
                )
                .await?;
            return Ok(list(vec![]));
        }
        let targets = call(
            world,
            "agent.outbound_webhooks:iter_configured_targets",
            Args::new([cfg.clone()]),
        )
        .await?;
        if !world.is_true(&targets).await? {
            return Ok(list(vec![]));
        }
        let get_plugin_manager = world
            .look_up("hermes_cli.plugins:get_plugin_manager")
            .await?;
        let manager = world
            .call(&get_plugin_manager, "__call__", Args::default())
            .await?;
        let home_key = call(world, "agent.outbound_webhooks:_home_key", Args::default()).await?;
        let registered = list(vec![]);
        let scope_1 = world
            .look_up("agent.outbound_webhooks:_registered_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let mut event = Val::None;
let mut key = Val::None;
let mut each_3 = Each::of(world, &targets).await?;
while let Some(thing_4) = each_3.next(world).await? {
let target = thing_4;
let mut wired_any = Val::Bool(false);
let mut each_5 = Each::of(world, &world.get(&target, "events").await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
event = thing_6;
key = Val::tuple([home_key.clone(), event.clone(), world.get(&target, "url").await?]);
if contains(world, &world.look_up("agent.outbound_webhooks:_registered").await?, &key).await? {
continue;
}
world.call(&world.call(&world.get(&manager, "_hooks").await?, "setdefault", Args::new([event.clone(), list(vec![])])).await?, "append", Args::new([call(world, "agent.outbound_webhooks:_make_callback", Args::new([event.clone(), target.clone()])).await?])).await?;
world.call(&world.look_up("agent.outbound_webhooks:_registered").await?, "add", Args::new([key.clone()])).await?;
wired_any = Val::Bool(true);
world.call(&world.look_up("agent.outbound_webhooks:logger").await?, "info", Args::new([text("outbound webhook registered: %s -> %s (matcher=%s, timeout=%ds)"), event.clone(), world.get(&target, "label").await?, world.get(&target, "matcher").await?, world.get(&target, "timeout").await?])).await?;
}
if world.is_true(&wired_any).await? {
world.call(&registered, "append", Args::new([target.clone()])).await?;
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(registered.clone())
    })
}

/// `agent.outbound_webhooks:iter_configured_targets`
fn iter_configured_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        if !(world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let hooks_cfg = world.call(&cfg, "get", Args::new([text("hooks")])).await?;
        let raw = if world
            .is_instance(&hooks_cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&hooks_cfg, "get", Args::new([text("outbound")]))
                .await?
        } else {
            Val::None
        };
        if raw.is_none() {
            return Ok(list(vec![]));
        }
        if !(world
            .is_instance(&raw, &world.name("builtins:list")?)
            .await?)
        {
            world
                .call(
                    &world.look_up("agent.outbound_webhooks:logger").await?,
                    "warning",
                    Args::new([
                        text("hooks.outbound must be a list of webhook targets; got %s"),
                        world
                            .get(
                                &call(world, "builtins:type", Args::new([raw.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                    ]),
                )
                .await?;
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(
                            world,
                            &call(world, "builtins:enumerate", Args::new([raw.clone()])).await?,
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let [part_7, part_8] = unpack(world, &thing_6).await?;
                            let i = part_7;
                            let entry = part_8;
                            all_4.push(
                                call(
                                    world,
                                    "agent.outbound_webhooks:_parse_single_target",
                                    Args::new([i.clone(), entry.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_4
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let t = thing_3;
                if !!t.is_none() {
                    continue;
                }
                all_1.push(t.clone());
            }
            all_1
        }))
    })
}

/// `agent.outbound_webhooks:flush`
fn flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let drained = world.closure(
            "agent.outbound_webhooks:flush.<locals>._drained",
            &[],
            flush_drained,
            vec![],
            &[],
        );
        call(
            world,
            "agent.outbound_webhooks:poll_until",
            Args::new([drained.clone(), timeout.clone(), Val::Float(0.02)]),
        )
        .await
    })
}

/// `agent.outbound_webhooks:flush.<locals>._drained`
fn flush_drained(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .get(
                &world
                    .look_up("agent.outbound_webhooks:_delivery_queue")
                    .await?,
                "all_tasks_done",
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .get(
                            &world
                                .look_up("agent.outbound_webhooks:_delivery_queue")
                                .await?,
                            "unfinished_tasks",
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
            )));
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

/// `agent.outbound_webhooks:_parse_single_target`
fn parse_single_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let index = locals.shared("index");
        let raw = locals.take("raw");
        let valid_hooks = world.look_up("hermes_cli.plugins:VALID_HOOKS").await?;
        let warn = world.closure(
            "agent.outbound_webhooks:_parse_single_target.<locals>.warn",
            &[],
            parse_single_target_warn,
            vec![
                Param {
                    name: "msg",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "args",
                    kind: "*",
                    default: None,
                },
            ],
            &[("index", &index)],
        );
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
        {
            world
                .call(
                    &warn,
                    "__call__",
                    Args::new([
                        text(" must be a mapping with 'url' and 'events' keys; got %s"),
                        world
                            .get(
                                &call(world, "builtins:type", Args::new([raw.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut url = world.call(&raw, "get", Args::new([text("url")])).await?;
        if !(world
            .is_instance(&url, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&url, "strip", Args::default()).await?)
                .await?)
        {
            world
                .call(
                    &warn,
                    "__call__",
                    Args::new([text(" is missing a non-empty 'url'")]),
                )
                .await?;
            return Ok(Val::None);
        }
        url = world.call(&url, "strip", Args::default()).await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.call(&url, "lower", Args::default()).await?,
                        "startswith",
                        Args::new([Val::tuple([text("http://"), text("https://")])]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &warn,
                    "__call__",
                    Args::new([text(".url must be http(s); got %r — skipped"), url.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.call(&url, "lower", Args::default()).await?,
                        "startswith",
                        Args::new([text("http://")]),
                    )
                    .await?,
            )
            .await?
        {
            world.call(&warn, "__call__", Args::new([text(".url uses plain http:// — payloads (including tool inputs) travel unencrypted. Prefer https.")])).await?;
        }
        let events_raw = world.call(&raw, "get", Args::new([text("events")])).await?;
        let valid_list = world
            .call(
                &text(", "),
                "join",
                Args::new([
                    call(world, "builtins:sorted", Args::new([valid_hooks.clone()])).await?,
                ]),
            )
            .await?;
        if !(world
            .is_instance(&events_raw, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&events_raw).await?
        {
            world
                .call(
                    &warn,
                    "__call__",
                    Args::new([
                        text(" needs a non-empty 'events' list (valid: %s)"),
                        valid_list.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let events = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &events_raw).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let ev_2 = thing_3;
                if !(contains(world, &valid_hooks, &ev_2).await?) {
                    continue;
                }
                all_1.push(ev_2.clone());
            }
            all_1
        });
        let mut each_4 = Each::of(world, &events_raw).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let ev = thing_5;
            if !contains(world, &valid_hooks, &ev).await? {
                world
                    .call(
                        &warn,
                        "__call__",
                        Args::new([
                            text(": unknown event %r ignored (valid: %s)"),
                            ev.clone(),
                            valid_list.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&events).await? {
            world
                .call(
                    &warn,
                    "__call__",
                    Args::new([text(" has no valid events — skipped")]),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut matcher = world
            .call(&raw, "get", Args::new([text("matcher")]))
            .await?;
        if !matcher.is_none()
            && !(world
                .is_instance(&matcher, &world.name("builtins:str")?)
                .await?)
        {
            world
                .call(
                    &warn,
                    "__call__",
                    Args::new([text(".matcher must be a string regex; ignoring")]),
                )
                .await?;
            matcher = Val::None;
        }
        if !matcher.is_none()
            && !({
                let mut found_6 = false;
                let mut each_8 = Each::of(world, &events).await?;
                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                    let e = thing_9;
                    if contains(
                        world,
                        &world
                            .look_up("agent.outbound_webhooks:_TOOL_SCOPED_EVENTS")
                            .await?,
                        &e,
                    )
                    .await?
                    {
                        found_6 = true;
                        break 'search_7;
                    }
                }
                found_6
            })
        {
            world.call(&warn, "__call__", Args::new([text(".matcher=%r will be ignored — matcher is only honored for pre_tool_call / post_tool_call."), matcher.clone()])).await?;
            matcher = Val::None;
        }
        let timeout_raw = world
            .call(
                &raw,
                "get",
                Args::new([
                    text("timeout"),
                    world
                        .look_up("agent.outbound_webhooks:DEFAULT_TIMEOUT_SECONDS")
                        .await?,
                ]),
            )
            .await?;
        let mut timeout = Val::None;
        let mut done_10 = block(async {
            timeout = call(world, "builtins:int", Args::new([timeout_raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_10 = block(async {
                    world
                        .call(
                            &warn,
                            "__call__",
                            Args::new([
                                text(".timeout must be an int (got %r); using default %ds"),
                                timeout_raw.clone(),
                                world
                                    .look_up("agent.outbound_webhooks:DEFAULT_TIMEOUT_SECONDS")
                                    .await?,
                            ]),
                        )
                        .await?;
                    timeout = world
                        .look_up("agent.outbound_webhooks:DEFAULT_TIMEOUT_SECONDS")
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let name = world.call(&raw, "get", Args::new([text("name")])).await?;
        let secret_env = world
            .call(&raw, "get", Args::new([text("secret_env")]))
            .await?;
        let mut secret = Val::None;
        if world
            .is_instance(&secret_env, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&secret_env, "strip", Args::default()).await?)
                .await?
        {
            let get_secret = world.look_up("agent.secret_scope:get_secret").await?;
            secret = {
                let first_12 = world
                    .call(
                        &get_secret,
                        "__call__",
                        Args::new([
                            world.call(&secret_env, "strip", Args::default()).await?,
                            text(""),
                        ]),
                    )
                    .await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    Val::None
                }
            };
            if secret.is_none() {
                world.call(&warn, "__call__", Args::new([text(".secret_env=%r is not set in the environment — deliveries will be UNSIGNED"), world.call(&secret_env, "strip", Args::default()).await?])).await?;
            }
        } else {
            secret = world.call(&raw, "get", Args::new([text("secret")])).await?;
            secret = if world
                .is_instance(&secret, &world.name("builtins:str")?)
                .await?
                && world.is_true(&secret).await?
            {
                secret.clone()
            } else {
                Val::None
            };
        }
        call(
            world,
            "agent.outbound_webhooks:WebhookTarget",
            Args::default()
                .with("url", url.clone())
                .with("events", events.clone())
                .with(
                    "name",
                    if world
                        .is_instance(&name, &world.name("builtins:str")?)
                        .await?
                    {
                        world.call(&name, "strip", Args::default()).await?
                    } else {
                        text("")
                    },
                )
                .with("secret", secret.clone())
                .with("matcher", matcher.clone())
                .with(
                    "timeout",
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(1),
                            call(
                                world,
                                "builtins:min",
                                Args::new([
                                    timeout.clone(),
                                    world
                                        .look_up("agent.outbound_webhooks:MAX_TIMEOUT_SECONDS")
                                        .await?,
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.outbound_webhooks:_parse_single_target.<locals>.warn`
fn parse_single_target_warn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let index = locals.shared("index");
        world
            .call(
                &world.look_up("agent.outbound_webhooks:logger").await?,
                "warning",
                Args::new([
                    op(world, Op::Add, &text("hooks.outbound[%d]"), &msg).await?,
                    index.get(),
                ])
                .all(&args_, world)
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.outbound_webhooks:_make_callback`
fn make_callback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.shared("event");
        let target = locals.shared("target");
        let callback = world.closure(
            "agent.outbound_webhooks:_make_callback.<locals>._callback",
            &[],
            make_callback_callback,
            vec![Param {
                name: "kwargs",
                kind: "**",
                default: None,
            }],
            &[("event", &event), ("target", &target)],
        );
        world
            .set(&callback, "__name__", {
                let mut shown_1 = String::new();
                shown_1.push_str("outbound_webhook[");
                shown_1 += &shown(world, &event.get(), ' ', "").await?;
                shown_1.push_str(":");
                shown_1 +=
                    &shown(world, &world.get(&target.get(), "label").await?, ' ', "").await?;
                shown_1.push_str("]");
                Val::from(shown_1)
            })
            .await?;
        world
            .set(
                &callback,
                "__qualname__",
                world.get(&callback, "__name__").await?,
            )
            .await?;
        Ok(callback.clone())
    })
}

/// `agent.outbound_webhooks:_make_callback.<locals>._callback`
fn make_callback_callback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let event = locals.shared("event");
        let target = locals.shared("target");
        let safe_worker_enabled = world
            .look_up("agent.safe_worker_policy:safe_worker_enabled")
            .await?;
        if world
            .is_true(
                &world
                    .call(&safe_worker_enabled, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        if (contains(
            world,
            &world
                .look_up("agent.outbound_webhooks:_TOOL_SCOPED_EVENTS")
                .await?,
            &event.get(),
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &target.get(),
                            "matches_tool",
                            Args::new([world
                                .call(&kwargs, "get", Args::new([text("tool_name")]))
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let delivery_id = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let mut body = Val::None;
        let mut done_1 = block(async {
            body = call(
                world,
                "agent.outbound_webhooks:_serialize_payload",
                Args::new([event.get(), kwargs.clone(), delivery_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("agent.outbound_webhooks:logger").await?, "warning", Args::new([text("outbound webhook payload serialization failed (event=%s target=%s)"), event.get(), world.get(&target.get(), "label").await?]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(Val::None));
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
            "agent.outbound_webhooks:_enqueue",
            Args::new([call(
                world,
                "agent.outbound_webhooks:_build_delivery",
                Args::new([event.get(), target.get(), body.clone(), delivery_id.clone()]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `agent.outbound_webhooks:_serialize_payload`
fn serialize_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let kwargs = locals.take("kwargs");
        let delivery_id = locals.take("delivery_id");
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("hook_event_name"), event.clone());
            new_1.put(
                text("profile"),
                world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?,
            );
            new_1
                .all(
                    &call(
                        world,
                        "agent.outbound_webhooks:_payload_fields",
                        Args::new([kwargs.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_1.put(text("delivery_id"), delivery_id.clone());
            new_1.put(
                text("timestamp"),
                call(
                    world,
                    "agent.outbound_webhooks:_utc_now_iso",
                    Args::default(),
                )
                .await?,
            );
            new_1.done()
        };
        world
            .call(
                &call(
                    world,
                    "json:dumps",
                    Args::new([payload.clone()])
                        .with("ensure_ascii", Val::Bool(false))
                        .with("default", world.name("builtins:str")?),
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]),
            )
            .await
    })
}

/// `agent.outbound_webhooks:_build_delivery`
fn build_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let target = locals.take("target");
        let body = locals.take("body");
        let delivery_id = locals.take("delivery_id");
        let headers = {
            let new_1 = NewDict::default();
            new_1.put(text("Content-Type"), text("application/json"));
            new_1.put(text("User-Agent"), text("Hermes-Agent-Outbound-Webhook"));
            new_1.put(text("X-Hermes-Event"), event.clone());
            new_1.put(text("X-Hermes-Delivery"), delivery_id.clone());
            new_1.done()
        };
        if world.is_true(&world.get(&target, "secret").await?).await? {
            let digest = world
                .call(
                    &call(
                        world,
                        "hmac:new",
                        Args::new([
                            world
                                .call(
                                    &world.get(&target, "secret").await?,
                                    "encode",
                                    Args::new([text("utf-8")]),
                                )
                                .await?,
                            body.clone(),
                            world.look_up("hashlib:sha256").await?,
                        ]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?;
            put_item(world, &headers, &text("X-Hermes-Signature-256"), {
                let mut shown_2 = String::new();
                shown_2.push_str("sha256=");
                shown_2 += &shown(world, &digest, ' ', "").await?;
                Val::from(shown_2)
            })
            .await?;
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("url"), world.get(&target, "url").await?);
            new_3.put(text("label"), world.get(&target, "label").await?);
            new_3.put(text("event"), event.clone());
            new_3.put(text("body"), body.clone());
            new_3.put(text("headers"), headers.clone());
            new_3.put(text("timeout"), world.get(&target, "timeout").await?);
            new_3.done()
        })
    })
}

/// `agent.outbound_webhooks:_enqueue`
fn enqueue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delivery = locals.take("delivery");
        if (world
            .look_up("agent.outbound_webhooks:_worker")
            .await?
            .is_none())
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("agent.outbound_webhooks:_worker").await?,
                            "is_alive",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            let scope_1 = world
                .look_up("agent.outbound_webhooks:_worker_lock")
                .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                if (world
                    .look_up("agent.outbound_webhooks:_worker")
                    .await?
                    .is_none())
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("agent.outbound_webhooks:_worker").await?,
                                    "is_alive",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    put_global(
                        world,
                        "agent.outbound_webhooks",
                        "_worker",
                        call(
                            world,
                            "threading:Thread",
                            Args::default()
                                .with(
                                    "target",
                                    world
                                        .look_up("agent.outbound_webhooks:_worker_loop")
                                        .await?,
                                )
                                .with("name", text("outbound-webhooks"))
                                .with("daemon", Val::Bool(true)),
                        )
                        .await?,
                    )
                    .await?;
                    world
                        .call(
                            &world.look_up("agent.outbound_webhooks:_worker").await?,
                            "start",
                            Args::default(),
                        )
                        .await?;
                    call(
                        world,
                        "atexit:register",
                        Args::new([world.look_up("agent.outbound_webhooks:flush").await?])
                            .with("timeout", Val::Float(5.0)),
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
        }
        let mut done_3 = block(async {
            world
                .call(
                    &world
                        .look_up("agent.outbound_webhooks:_delivery_queue")
                        .await?,
                    "put_nowait",
                    Args::new([delivery.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.look_up("queue:Full").await?).await? {
                done_3 = block(async {
world.call(&world.look_up("agent.outbound_webhooks:logger").await?, "warning", Args::new([text("outbound webhook queue full (%d pending) — dropping %s event for %s"), world.look_up("agent.outbound_webhooks:QUEUE_MAX_SIZE").await?, item(world, &delivery, &text("event")).await?, item(world, &delivery, &text("label")).await?])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.outbound_webhooks:_worker_loop`
fn worker_loop(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut label = Val::None;
        loop {
            let delivery = world
                .call(
                    &world
                        .look_up("agent.outbound_webhooks:_delivery_queue")
                        .await?,
                    "get",
                    Args::default(),
                )
                .await?;
            let mut done_1 = block(async {
                if !delivery.is_none() {
                    call(
                        world,
                        "agent.outbound_webhooks:_deliver",
                        Args::new([delivery.clone()]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        label = if world
                            .is_instance(&delivery, &world.name("builtins:dict")?)
                            .await?
                        {
                            world
                                .call(&delivery, "get", Args::new([text("label")]))
                                .await?
                        } else {
                            text("?")
                        };
                        world
                            .call(
                                &world.look_up("agent.outbound_webhooks:logger").await?,
                                "warning",
                                Args::new([
                                    text("outbound webhook delivery crashed (target=%s)"),
                                    label.clone(),
                                ])
                                .with("exc_info", error_2.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            let end_3 = block(async {
                world
                    .call(
                        &world
                            .look_up("agent.outbound_webhooks:_delivery_queue")
                            .await?,
                        "task_done",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_3 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => {}
                Flow::Continue => continue,
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => {}
                Flow::Continue => continue,
            }
        }
    })
}

/// `agent.outbound_webhooks:_NoRedirectHandler.redirect_request`
fn no_redirect_handler_redirect_request(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `agent.outbound_webhooks:_deliver`
fn deliver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delivery = locals.take("delivery");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &delivery, &text("event")).await?,
                item(world, &delivery, &text("label")).await?,
            ]),
        )
        .await?;
        let event = part_1;
        let label = part_2;
        let mut last_error = text("");
        let mut resp = Val::None;
        let mut status = Val::None;
        let mut exc = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(1),
                    op(
                        world,
                        Op::Add,
                        &world
                            .look_up("agent.outbound_webhooks:MAX_DELIVERY_ATTEMPTS")
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let attempt = thing_4;
            let req = call(
                world,
                "urllib.request:Request",
                Args::new([item(world, &delivery, &text("url")).await?])
                    .with("data", item(world, &delivery, &text("body")).await?)
                    .with("headers", item(world, &delivery, &text("headers")).await?)
                    .with("method", text("POST")),
            )
            .await?;
            let mut done_5 = block(async {
                let scope_6 = world
                    .call(
                        &world.look_up("agent.outbound_webhooks:_opener").await?,
                        "open",
                        Args::new([req.clone()])
                            .with("timeout", item(world, &delivery, &text("timeout")).await?),
                    )
                    .await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    resp = entered_8;
                    status = call(
                        world,
                        "builtins:getattr",
                        Args::new([resp.clone(), text("status"), Val::Int(200)]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                if 'compare: {
                    let side_11 = Val::Int(200);
                    let side_9 = status.clone();
                    if !(ordered(world, &side_11, &side_9, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_10 = Val::Int(300);
                    if !(ordered(world, &side_9, &side_10, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                } {
                    world
                        .call(
                            &world.look_up("agent.outbound_webhooks:logger").await?,
                            "debug",
                            Args::new([
                                text("outbound webhook delivered: %s -> %s (HTTP %d)"),
                                event.clone(),
                                label.clone(),
                                status.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                }
                last_error = {
                    let mut shown_12 = String::new();
                    shown_12.push_str("HTTP ");
                    shown_12 += &shown(world, &status, ' ', "").await?;
                    Val::from(shown_12)
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_5 {
                let error_13 = error_13.clone();
                if takes(
                    world,
                    &error_13,
                    &world.look_up("urllib.error:HTTPError").await?,
                )
                .await?
                {
                    exc = Val::from(error_13.clone());
                    done_5 = block(async {
last_error = { let mut shown_14 = String::new();
shown_14.push_str("HTTP ");
shown_14 += &shown(world, &world.get(&exc, "code").await?, ' ', "").await?;
Val::from(shown_14) };
if 'compare: {
let side_17 = Val::Int(300);
let side_15 = world.get(&exc, "code").await?;
if !(ordered(world, &side_17, &side_15, std::cmp::Ordering::is_le).await?) { break 'compare false; }
let side_16 = Val::Int(400);
if !(ordered(world, &side_15, &side_16, std::cmp::Ordering::is_lt).await?) { break 'compare false; }
true
} {
world.call(&world.look_up("agent.outbound_webhooks:logger").await?, "warning", Args::new([text("outbound webhook target redirected (event=%s target=%s): %s -> %s — redirects are not followed; update the configured url"), event.clone(), label.clone(), last_error.clone(), world.call(&world.get(&exc, "headers").await?, "get", Args::new([text("Location"), text("?")])).await?])).await?;
return Ok(Flow::Return(Val::None));
}
if 'compare: {
let side_20 = Val::Int(400);
let side_18 = world.get(&exc, "code").await?;
if !(ordered(world, &side_20, &side_18, std::cmp::Ordering::is_le).await?) { break 'compare false; }
let side_19 = Val::Int(500);
if !(ordered(world, &side_18, &side_19, std::cmp::Ordering::is_lt).await?) { break 'compare false; }
true
} {
world.call(&world.look_up("agent.outbound_webhooks:logger").await?, "warning", Args::new([text("outbound webhook rejected (event=%s target=%s): %s — not retrying"), event.clone(), label.clone(), last_error.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
Ok(Flow::Next)
}).await;
                } else if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_13.clone());
                    done_5 = block(async {
                        last_error = {
                            let first_21 =
                                call(world, "builtins:str", Args::new([exc.clone()])).await?;
                            if world.is_true(&first_21).await? {
                                first_21
                            } else {
                                world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?
                            }
                        };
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
            if ordered(
                world,
                &attempt,
                &world
                    .look_up("agent.outbound_webhooks:MAX_DELIVERY_ATTEMPTS")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                call(
                    world,
                    "time:sleep",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &world
                            .look_up("agent.outbound_webhooks:RETRY_BACKOFF_SECONDS")
                            .await?,
                        &attempt,
                    )
                    .await?]),
                )
                .await?;
            }
        }
        world.call(&world.look_up("agent.outbound_webhooks:logger").await?, "warning", Args::new([text("outbound webhook delivery failed after %d attempt(s) (event=%s target=%s): %s"), world.look_up("agent.outbound_webhooks:MAX_DELIVERY_ATTEMPTS").await?, event.clone(), label.clone(), last_error.clone()])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.outbound_webhooks:WebhookTarget.label",
        webhook_target_label
    ),
    code!(
        "agent.outbound_webhooks:register_from_config",
        register_from_config
    ),
    code!(
        "agent.outbound_webhooks:iter_configured_targets",
        iter_configured_targets
    ),
    code!("agent.outbound_webhooks:flush", flush),
    code!(
        "agent.outbound_webhooks:_parse_single_target",
        parse_single_target
    ),
    code!("agent.outbound_webhooks:_make_callback", make_callback),
    code!(
        "agent.outbound_webhooks:_serialize_payload",
        serialize_payload
    ),
    code!("agent.outbound_webhooks:_build_delivery", build_delivery),
    code!("agent.outbound_webhooks:_enqueue", enqueue),
    code!("agent.outbound_webhooks:_worker_loop", worker_loop),
    code!(
        "agent.outbound_webhooks:_NoRedirectHandler.redirect_request",
        no_redirect_handler_redirect_request
    ),
    code!("agent.outbound_webhooks:_deliver", deliver),
];
