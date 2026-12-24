//! `gateway.session_execution` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_execution:GatewaySessionAgentMixin._cached_sid_is_dead`
fn gateway_session_agent_mixin_cached_sid_is_dead(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cache_lock = locals.take("cache_lock");
        let cache = locals.take("cache");
        let ctx = world.get(&this, "_ctx").await?;
        let mut peek_sid = Val::None;
        if world.is_true(&cache_lock).await? && !cache.is_none() {
            let mut entry = Val::None;
            let scope_1 = cache_lock.clone();
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                entry = world
                    .call(
                        &cache,
                        "get",
                        Args::new([world.get(&ctx, "session_key").await?]),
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
            if world.is_true(&entry).await?
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([entry.clone()])).await?,
                    &Val::Int(3),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                peek_sid = item(world, &entry, &Val::Int(3)).await?;
            }
        }
        let mut dead = Val::Bool(false);
        if !peek_sid.is_none()
            && (!world.get(&ctx, "session_id").await?.is_none())
            && (!equal(world, &peek_sid, &world.get(&ctx, "session_id").await?).await?)
        {
            let scope_3 = call(
                world,
                "gateway.session_execution:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                dead = world
                    .call(
                        &world.get(&this, "_runner.session_store").await?,
                        "_is_session_ended_in_db",
                        Args::new([peek_sid.clone()])
                            .with("session_key", world.get(&ctx, "session_key").await?),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::tuple([peek_sid.clone(), dead.clone()]))
    })
}

/// `gateway.session_execution:GatewaySessionAgentMixin._lookup_cached_agent`
fn gateway_session_agent_mixin_lookup_cached_agent(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sig = locals.take("sig");
        let cache_lock = locals.take("cache_lock");
        let cache = locals.take("cache");
        let max_iterations = locals.take("max_iterations");
        let peek_sid = locals.take("peek_sid");
        let dead = locals.take("dead");
        let msg_count = locals.take("msg_count");
        let ctx = world.get(&this, "_ctx").await?;
        let out = world
            .call(&this, "_CachedAgentLookup", Args::default())
            .await?;
        if !(world.is_true(&cache_lock).await? && !cache.is_none()) {
            return Ok(out.clone());
        }
        let scope_1 = cache_lock.clone();
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let cached = world.call(&cache, "get", Args::new([world.get(&ctx, "session_key").await?])).await?;
if !world.is_true(&cached).await? {
return Ok(Flow::Return(out.clone()));
}
if !equal(world, &item(world, &cached, &Val::Int(1)).await?, &sig).await? {
world.set(&out, "evicted", world.call(&this, "_pop_cached_agent_for_eviction", Args::default()).await?).await?;
return Ok(Flow::Return(out.clone()));
}
let cached_mc = if ordered(world, &call(world, "builtins:len", Args::new([cached.clone()])).await?, &Val::Int(2), std::cmp::Ordering::is_gt).await? { item(world, &cached, &Val::Int(2)).await? } else { Val::None };
let cached_sid = if ordered(world, &call(world, "builtins:len", Args::new([cached.clone()])).await?, &Val::Int(3), std::cmp::Ordering::is_gt).await? { item(world, &cached, &Val::Int(3)).await? } else { Val::None };
let sid_mismatch = Val::Bool(!cached_sid.is_none() && (!world.get(&ctx, "session_id").await?.is_none()) && (!equal(world, &cached_sid, &world.get(&ctx, "session_id").await?).await?));
if world.is_true(&sid_mismatch).await? && world.is_true(&dead).await? && (equal(world, &cached_sid, &peek_sid).await?) {
world.call(&world.look_up("gateway.session_execution:logger").await?, "info", Args::new([text("Agent cache invalidated for session %s: cached agent's session_id %s is ended in state.db (stale self-heal artifact, #54878 x #54947) — discarding instead of reusing across the routing recovery"), world.get(&ctx, "session_key").await?, cached_sid.clone()])).await?;
} else if !world.is_true(&sid_mismatch).await? && !cached_mc.is_none() && !msg_count.is_none() && (!equal(world, &msg_count, &cached_mc).await?) {
world.call(&world.look_up("gateway.session_execution:logger").await?, "info", Args::new([text("Agent cache invalidated for session %s: message_count changed (%s -> %s), possible cross-process write"), world.get(&ctx, "session_key").await?, cached_mc.clone(), msg_count.clone()])).await?;
}
else {
world.set(&out, "agent", item(world, &cached, &Val::Int(0)).await?).await?;
if world.is_true(&call(world, "builtins:hasattr", Args::new([cache.clone(), text("move_to_end")])).await?).await? {
let scope_3 = call(world, "gateway.session_execution:suppress", Args::new([world.name("builtins:KeyError")?])).await?;
enter(world, &scope_3).await?;
let done_4 = block(async {
world.call(&cache, "move_to_end", Args::new([world.get(&ctx, "session_key").await?])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
world.call(&world.get(&this, "_runner").await?, "_init_cached_agent_for_turn", Args::new([world.get(&out, "agent").await?, world.get(&ctx, "_interrupt_depth").await?])).await?;
let new_5 = max_iterations.clone();
world.set(&world.get(&out, "agent").await?, "max_iterations", new_5).await?;
world.call(&world.look_up("gateway.session_execution:logger").await?, "debug", Args::new([text("Reusing cached agent for session %s"), world.get(&ctx, "session_key").await?])).await?;
world.set(&out, "reused", Val::Bool(true)).await?;
return Ok(Flow::Return(out.clone()));
}
world.set(&out, "evicted", world.call(&this, "_pop_cached_agent_for_eviction", Args::default()).await?).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(out.clone())
    })
}

/// `gateway.session_execution:GatewaySessionAgentMixin._build_fresh_agent`
fn gateway_session_agent_mixin_build_fresh_agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let turn_route = locals.take("turn_route");
        let platform_key = locals.take("platform_key");
        let combined_ephemeral = locals.take("combined_ephemeral");
        let max_iterations = locals.take("max_iterations");
        let reasoning_config = locals.take("reasoning_config");
        let pr = locals.take("pr");
        let skip_context_files = locals.take("skip_context_files");
        let checkpoint_agent_kwargs = world
            .look_up("gateway.run:_checkpoint_agent_kwargs")
            .await?;
        let ctx = world.get(&this, "_ctx").await?;
        let runner = world.get(&this, "_runner").await?;
        let src = world.get(&ctx, "source").await?;
        let active_authority = world
            .look_up("gateway.session_authorities:active_authority")
            .await?;
        let policy_for_source = world
            .look_up("gateway.session_policy:policy_for_source")
            .await?;
        let session_prefill = world
            .look_up("gateway.session_worker_construct:session_prefill")
            .await?;
        let policy = world
            .call(
                &policy_for_source,
                "__call__",
                Args::new([runner.clone(), src.clone()]),
            )
            .await?;
        let agent = world
            .call(
                &ctx,
                "AIAgent",
                Args::default()
                    .with("model", item(world, &turn_route, &text("model")).await?)
                    .all_named(&item(world, &turn_route, &text("runtime")).await?, world)
                    .await?
                    .all_named(
                        &world
                            .call(
                                &checkpoint_agent_kwargs,
                                "__call__",
                                Args::new([world.get(&ctx, "user_config").await?]),
                            )
                            .await?,
                        world,
                    )
                    .await?
                    .with("max_iterations", max_iterations.clone())
                    .with(
                        "quiet_mode",
                        Val::Bool(
                            !(world
                                .is_true(
                                    &call(
                                        world,
                                        "builtins:bool",
                                        Args::new([{
                                            let first_1 = policy.clone();
                                            if world.is_true(&first_1).await? {
                                                world.get(&policy, "verbose").await?
                                            } else {
                                                first_1
                                            }
                                        }]),
                                    )
                                    .await?,
                                )
                                .await?),
                        ),
                    )
                    .with("verbose_logging", Val::Bool(false))
                    .with(
                        "enabled_toolsets",
                        world.get(&ctx, "enabled_toolsets").await?,
                    )
                    .with(
                        "disabled_toolsets",
                        world.get(&ctx, "disabled_toolsets").await?,
                    )
                    .with("ephemeral_system_prompt", {
                        let first_2 = combined_ephemeral.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::None
                        }
                    })
                    .with("prefill_messages", {
                        let first_3 = if world.is_true(&policy).await? {
                            world
                                .call(
                                    &session_prefill,
                                    "__call__",
                                    Args::new([
                                        world
                                            .call(
                                                &active_authority,
                                                "__call__",
                                                Args::new([runner.clone()]),
                                            )
                                            .await?,
                                        policy.clone(),
                                        world.get(&src, "chat_id").await?,
                                    ]),
                                )
                                .await?
                        } else {
                            world.get(&runner, "_prefill_messages").await?
                        };
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::None
                        }
                    })
                    .with("reasoning_config", reasoning_config.clone())
                    .with(
                        "service_tier",
                        world
                            .call(&turn_route, "get", Args::new([text("service_tier")]))
                            .await?,
                    )
                    .with(
                        "request_overrides",
                        world
                            .call(&turn_route, "get", Args::new([text("request_overrides")]))
                            .await?,
                    )
                    .with(
                        "providers_allowed",
                        world.call(&pr, "get", Args::new([text("only")])).await?,
                    )
                    .with(
                        "providers_ignored",
                        world.call(&pr, "get", Args::new([text("ignore")])).await?,
                    )
                    .with(
                        "providers_order",
                        world.call(&pr, "get", Args::new([text("order")])).await?,
                    )
                    .with(
                        "provider_sort",
                        world.call(&pr, "get", Args::new([text("sort")])).await?,
                    )
                    .with(
                        "provider_require_parameters",
                        world
                            .call(
                                &pr,
                                "get",
                                Args::new([text("require_parameters"), Val::Bool(false)]),
                            )
                            .await?,
                    )
                    .with(
                        "provider_data_collection",
                        world
                            .call(&pr, "get", Args::new([text("data_collection")]))
                            .await?,
                    )
                    .with("session_id", world.get(&ctx, "session_id").await?)
                    .with("platform", platform_key.clone())
                    .with("user_id", world.get(&src, "user_id").await?)
                    .with("user_id_alt", world.get(&src, "user_id_alt").await?)
                    .with("user_name", world.get(&src, "user_name").await?)
                    .with("chat_id", world.get(&src, "chat_id").await?)
                    .with("chat_name", world.get(&src, "chat_name").await?)
                    .with("chat_type", world.get(&src, "chat_type").await?)
                    .with("thread_id", world.get(&src, "thread_id").await?)
                    .with("gateway_session_key", world.get(&ctx, "session_key").await?)
                    .with(
                        "persistence",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([runner.clone(), text("persistence"), Val::None]),
                        )
                        .await?,
                    )
                    .with(
                        "fallback_model",
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "gateway.session_execution:api_runtime_locked",
                                    Args::default(),
                                )
                                .await?,
                            )
                            .await?
                        {
                            Val::None
                        } else {
                            world
                                .call(
                                    &world.get(&this, "_runner").await?,
                                    "_refresh_fallback_model",
                                    Args::default(),
                                )
                                .await?
                        },
                    )
                    .with("skip_context_files", skip_context_files.clone())
                    .with(
                        "load_soul_identity",
                        Val::Bool(
                            !(world
                                .is_true(
                                    &call(
                                        world,
                                        "builtins:bool",
                                        Args::new([{
                                            let first_4 = policy.clone();
                                            if world.is_true(&first_4).await? {
                                                world.get(&policy, "ignore_rules").await?
                                            } else {
                                                first_4
                                            }
                                        }]),
                                    )
                                    .await?,
                                )
                                .await?),
                        ),
                    )
                    .with(
                        "skip_memory",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([{
                                let first_5 = policy.clone();
                                if world.is_true(&first_5).await? {
                                    world.get(&policy, "ignore_rules").await?
                                } else {
                                    first_5
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "pass_session_id",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([{
                                let first_6 = policy.clone();
                                if world.is_true(&first_6).await? {
                                    world.get(&policy, "pass_session_id").await?
                                } else {
                                    first_6
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "run_budget_seconds",
                        if world.is_true(&policy).await? {
                            world.get(&policy, "run_budget_seconds").await?
                        } else {
                            Val::None
                        },
                    ),
            )
            .await?;
        if !policy.is_none() && (!world.get(&policy, "credential_ref").await?.is_none()) {
            let launch_key = world.look_up("gateway.session_policy:launch_key").await?;
            let authorityrefusal = world
                .look_up("persistence.core.errors:AuthorityRefusal")
                .await?;
            let scope_7 = call(
                world,
                "gateway.session_execution:suppress",
                Args::new([authorityrefusal.clone()]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                world
                    .set(
                        &agent,
                        "_launch_api_key",
                        world
                            .call(
                                &launch_key,
                                "__call__",
                                Args::new([
                                    world
                                        .call(
                                            &active_authority,
                                            "__call__",
                                            Args::new([runner.clone()]),
                                        )
                                        .await?,
                                    policy.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(agent.clone())
    })
}

/// `gateway.session_execution:GatewaySessionAgentMixin._resolve_turn_agent`
fn gateway_session_agent_mixin_resolve_turn_agent(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let turn_route = locals.take("turn_route");
        let platform_key = locals.take("platform_key");
        let combined_ephemeral = locals.take("combined_ephemeral");
        let max_iterations = locals.take("max_iterations");
        let reasoning_config = locals.take("reasoning_config");
        let pr = locals.take("pr");
        let ctx = world.get(&this, "_ctx").await?;
        let runner = world.get(&this, "_runner").await?;
        let skip_context_files = world
            .call(
                &this,
                "_skip_context_files",
                Args::new([platform_key.clone()]),
            )
            .await?;
        let device = call(
            world,
            "gateway.session_execution:turn_device",
            Args::new([this.clone()]),
        )
        .await?;
        let mut cache_keys = world
            .call(
                &runner,
                "_extract_cache_busting_config",
                Args::new([world.get(&ctx, "user_config").await?]),
            )
            .await?;
        if world.is_true(&device).await? {
            cache_keys = {
                let new_1 = NewDict::default();
                new_1.all(&cache_keys, world).await?;
                new_1.put(
                    text("user_device.fingerprint"),
                    call(
                        world,
                        "gateway.session_execution:device_fingerprint",
                        Args::new([device.clone()]),
                    )
                    .await?,
                );
                new_1.done()
            };
        }
        let sig = world
            .call(
                &runner,
                "_agent_config_signature",
                Args::new([
                    item(world, &turn_route, &text("model")).await?,
                    item(world, &turn_route, &text("runtime")).await?,
                    world.get(&ctx, "enabled_toolsets").await?,
                    combined_ephemeral.clone(),
                ])
                .with("cache_keys", cache_keys.clone())
                .with(
                    "user_id",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([world.get(&ctx, "source").await?, text("user_id"), Val::None]),
                    )
                    .await?,
                )
                .with(
                    "user_id_alt",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.get(&ctx, "source").await?,
                            text("user_id_alt"),
                            Val::None,
                        ]),
                    )
                    .await?,
                )
                .with("skip_context_files", skip_context_files.clone()),
            )
            .await?;
        let cache_lock = call(
            world,
            "builtins:getattr",
            Args::new([runner.clone(), text("_agent_cache_lock"), Val::None]),
        )
        .await?;
        let cache = call(
            world,
            "builtins:getattr",
            Args::new([runner.clone(), text("_agent_cache"), Val::None]),
        )
        .await?;
        let [part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_cached_sid_is_dead",
                    Args::new([cache_lock.clone(), cache.clone()]),
                )
                .await?,
        )
        .await?;
        let peek_sid = part_2;
        let dead = part_3;
        let msg_count = world
            .call(&this, "_current_message_count", Args::default())
            .await?;
        let found = world
            .call(
                &this,
                "_lookup_cached_agent",
                Args::new([
                    sig.clone(),
                    cache_lock.clone(),
                    cache.clone(),
                    max_iterations.clone(),
                    peek_sid.clone(),
                    dead.clone(),
                    msg_count.clone(),
                ]),
            )
            .await?;
        let mut agent = world.get(&found, "agent").await?;
        let locked = Val::Bool(
            !call(
                world,
                "gateway.session_execution:api_runtime_locked",
                Args::default(),
            )
            .await?
            .is_none(),
        );
        if world.is_true(&world.get(&found, "reused").await?).await?
            && !agent.is_none()
            && world.is_true(&locked).await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("_fallback_activated"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
        {
            let [part_4, part_5, part_6] = unpack(
                world,
                &Val::tuple([agent.clone(), Val::Bool(false), Val::None]),
            )
            .await?;
            world.set(&found, "evicted", part_4).await?;
            world.set(&found, "reused", part_5).await?;
            agent = part_6;
            let scope_7 = cache_lock.clone();
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                world
                    .call(
                        &cache,
                        "pop",
                        Args::new([world.get(&ctx, "session_key").await?, Val::None]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world.is_true(&world.get(&found, "reused").await?).await? && !agent.is_none() {
            world
                .call(
                    &world.get(&this, "_runner").await?,
                    "_apply_fallback_chain_to_agent",
                    Args::new([
                        agent.clone(),
                        if world.is_true(&locked).await? {
                            Val::None
                        } else {
                            world
                                .call(&runner, "_refresh_fallback_model", Args::default())
                                .await?
                        },
                    ]),
                )
                .await?;
            call(
                world,
                "gateway.session_execution:_refresh_local_compaction",
                Args::new([agent.clone()]),
            )
            .await?;
        }
        world
            .set(
                &this,
                "_displaced_agent",
                world.get(&found, "evicted").await?,
            )
            .await?;
        if !world.get(&found, "evicted").await?.is_none() {
            world
                .call(
                    &this,
                    "_release_evicted_agent",
                    Args::new([world.get(&found, "evicted").await?]),
                )
                .await?;
        }
        if agent.is_none() {
            let gateway_delegation_inline = world
                .look_up("agent.subagents.config:gateway_delegation_inline")
                .await?;
            let gateway_delegation_inline_scope = world
                .look_up("agent.subagents.config:gateway_delegation_inline_scope")
                .await?;
            let inline = world
                .call(
                    &gateway_delegation_inline,
                    "__call__",
                    Args::new([world.get(&ctx, "user_config").await?, platform_key.clone()]).with(
                        "interim_enabled",
                        world
                            .get(&ctx, "interim_assistant_messages_enabled")
                            .await?,
                    ),
                )
                .await?;
            let scope_9 = world
                .call(
                    &gateway_delegation_inline_scope,
                    "__call__",
                    Args::new([inline.clone()]),
                )
                .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                let scope_11 = call(
                    world,
                    "gateway.session_execution:user_device_build_scope",
                    Args::new([device.clone()]),
                )
                .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    agent = world
                        .call(
                            &this,
                            "_build_fresh_agent",
                            Args::new([
                                turn_route.clone(),
                                platform_key.clone(),
                                combined_ephemeral.clone(),
                                max_iterations.clone(),
                                reasoning_config.clone(),
                                pr.clone(),
                                skip_context_files.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world.is_true(&cache_lock).await? && !cache.is_none() {
                let scope_13 = cache_lock.clone();
                enter(world, &scope_13).await?;
                let done_14 = block(async {
                    let new_15 = Val::tuple([
                        agent.clone(),
                        sig.clone(),
                        msg_count.clone(),
                        world.get(&ctx, "session_id").await?,
                    ]);
                    put_item(
                        world,
                        &cache,
                        &world.get(&ctx, "session_key").await?,
                        new_15,
                    )
                    .await?;
                    world
                        .call(&runner, "_enforce_agent_cache_cap", Args::default())
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_13, done_14).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
            world
                .call(
                    &world.look_up("gateway.session_execution:logger").await?,
                    "debug",
                    Args::new([
                        text("Created new agent for session %s (sig=%s)"),
                        world.get(&ctx, "session_key").await?,
                        sig.clone(),
                    ]),
                )
                .await?;
        }
        world
            .set(
                &agent,
                "compression_idle_compact_after_seconds",
                world
                    .call(
                        &runner,
                        "_idle_compact_after_for_source",
                        Args::new([
                            world.get(&ctx, "source").await?,
                            world.get(&ctx, "user_config").await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::tuple([
            agent.clone(),
            world.get(&found, "reused").await?,
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_execution:GatewaySessionAgentMixin._cached_sid_is_dead",
        gateway_session_agent_mixin_cached_sid_is_dead
    ),
    code!(
        "gateway.session_execution:GatewaySessionAgentMixin._lookup_cached_agent",
        gateway_session_agent_mixin_lookup_cached_agent
    ),
    code!(
        "gateway.session_execution:GatewaySessionAgentMixin._build_fresh_agent",
        gateway_session_agent_mixin_build_fresh_agent
    ),
    code!(
        "gateway.session_execution:GatewaySessionAgentMixin._resolve_turn_agent",
        gateway_session_agent_mixin_resolve_turn_agent
    ),
];
