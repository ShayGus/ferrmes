//! `plugins.platforms.telegram.telegram_network` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_network:_describe_transport_error`
fn describe_transport_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let mut done_1 = block(async {
            let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &redact_sensitive_text,
                        "__call__",
                        Args::new(
                            [call(world, "builtins:repr", Args::new([error.clone()])).await?],
                        )
                        .with("force", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .get(
                                &call(world, "builtins:type", Args::new([error.clone()])).await?,
                                "__name__",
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

/// `plugins.platforms.telegram.telegram_network:build_ptb_requests`
fn build_ptb_requests(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request_cls = locals.shared("request_cls");
        let fallback_ips = locals.take("fallback_ips");
        let proxy_url = locals.take("proxy_url");
        let verify = locals.shared("verify");
        let platform_httpx_limits = world
            .look_up("gateway.platforms._http_client_limits:platform_httpx_limits")
            .await?;
        verify.set(if verify.get().is_none() {
            call(
                world,
                "plugins.platforms.telegram.telegram_network:platform_ssl_context",
                Args::default(),
            )
            .await?
        } else {
            verify.get()
        });
        let kwargs = Shared::of(
            call(
                world,
                "plugins.platforms.telegram.telegram_network:ptb_request_kwargs",
                Args::default(),
            )
            .await?,
        );
        let ips = Shared::of(if !world.is_true(&proxy_url).await? {
            call(
                world,
                "plugins.platforms.telegram.telegram_network:_cap_fallback_ips",
                Args::new([fallback_ips.clone()]),
            )
            .await?
        } else {
            list(vec![])
        });
        let base = world
            .call(&platform_httpx_limits, "__call__", Args::default())
            .await?;
        let value_1 = Val::None;
        let mut pool = value_1.clone();
        let mut updates = value_1.clone();
        if !base.is_none() {
            pool = call(
                world,
                "plugins.platforms.telegram.telegram_network:fd_bounded_limits",
                Args::new([world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.telegram_network:httpx")
                            .await?,
                        "Limits",
                        Args::default()
                            .with(
                                "max_connections",
                                item(world, &kwargs.get(), &text("connection_pool_size")).await?,
                            )
                            .with(
                                "max_keepalive_connections",
                                world.get(&base, "max_keepalive_connections").await?,
                            )
                            .with(
                                "keepalive_expiry",
                                world.get(&base, "keepalive_expiry").await?,
                            ),
                    )
                    .await?])
                .with(
                    "paths",
                    op(
                        world,
                        Op::Add,
                        &call(world, "builtins:len", Args::new([ips.get()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                ),
            )
            .await?;
            updates = world.call(&world.look_up("plugins.platforms.telegram.telegram_network:httpx").await?, "Limits", Args::default().with("max_connections", world.get(&pool, "max_connections").await?).with("max_keepalive_connections", call(world, "plugins.platforms.telegram.telegram_network:getupdates_keepalive_connections", Args::default()).await?).with("keepalive_expiry", world.get(&base, "keepalive_expiry").await?)).await?;
        }
        let transport_kwargs = Shared::of({
            let new_2 = NewDict::default();
            new_2.put(
                text("socket_options"),
                call(
                    world,
                    "plugins.platforms.telegram.telegram_network:tcp_keepalive_socket_options",
                    Args::default(),
                )
                .await?,
            );
            new_2.put(text("verify"), verify.get());
            new_2.put(
                text("connect_budget"),
                world
                    .look_up("plugins.platforms.telegram.telegram_network:_WALK_CONNECT_BUDGET_S")
                    .await?,
            );
            new_2.put(
                text("proxy"),
                call(
                    world,
                    "plugins.platforms.telegram.telegram_network:classic_proxy",
                    Args::new([proxy_url.clone(), verify.get()]),
                )
                .await?,
            );
            new_2.done()
        });
        let extra = Shared::of(if world.is_true(&proxy_url).await? {
            {
                let new_3 = NewDict::default();
                new_3.put(text("proxy"), proxy_url.clone());
                new_3.done()
            }
        } else {
            NewDict::default().done()
        });
        let request = world.closure(
            "plugins.platforms.telegram.telegram_network:build_ptb_requests.<locals>.request",
            &[],
            build_ptb_requests_request,
            vec![Param {
                name: "limits",
                kind: "",
                default: None,
            }],
            &[
                ("extra", &extra),
                ("ips", &ips),
                ("kwargs", &kwargs),
                ("request_cls", &request_cls),
                ("transport_kwargs", &transport_kwargs),
                ("verify", &verify),
            ],
        );
        Ok(Val::tuple([
            world
                .call(&request, "__call__", Args::new([pool.clone()]))
                .await?,
            world
                .call(&request, "__call__", Args::new([updates.clone()]))
                .await?,
        ]))
    })
}

/// `plugins.platforms.telegram.telegram_network:build_ptb_requests.<locals>.request`
fn build_ptb_requests_request(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let limits = locals.take("limits");
        let extra = locals.shared("extra");
        let ips = locals.shared("ips");
        let kwargs = locals.shared("kwargs");
        let request_cls = locals.shared("request_cls");
        let transport_kwargs = locals.shared("transport_kwargs");
        let verify = locals.shared("verify");
        let limited = if !limits.is_none() {
            {
                let new_1 = NewDict::default();
                new_1.put(text("limits"), limits.clone());
                new_1.done()
            }
        } else {
            NewDict::default().done()
        };
        let transport = call(
            world,
            "plugins.platforms.telegram.telegram_network:TelegramFallbackTransport",
            Args::new([ips.get()])
                .all_named(&transport_kwargs.get(), world)
                .await?
                .all_named(&limited, world)
                .await?,
        )
        .await?;
        let route = if world.is_true(&ips.get()).await? {
            {
                let new_2 = NewDict::default();
                new_2.put(text("transport"), transport.clone());
                new_2.done()
            }
        } else {
            {
                let new_3 = NewDict::default();
                new_3.put(text("mounts"), {
                    let new_4 = NewDict::default();
                    new_4.put(text("all://"), transport.clone());
                    new_4.done()
                });
                new_3.put(text("trust_env"), Val::Bool(false));
                new_3.done()
            }
        };
        world
            .call(
                &request_cls.get(),
                "__call__",
                Args::default()
                    .all_named(&kwargs.get(), world)
                    .await?
                    .all_named(&extra.get(), world)
                    .await?
                    .with("httpx_kwargs", {
                        let new_5 = NewDict::default();
                        new_5.put(text("verify"), verify.get());
                        new_5.all(&route, world).await?;
                        new_5.all(&limited, world).await?;
                        new_5.done()
                    }),
            )
            .await
    })
}

/// `plugins.platforms.telegram.telegram_network:proxy_target_hosts`
fn proxy_target_hosts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let fallback_ips = locals.take("fallback_ips");
        if world.is_true(&base_url).await? {
            let urlsplit = world.look_up("urllib.parse:urlsplit").await?;
            let parts = world
                .call(
                    &urlsplit,
                    "__call__",
                    Args::new([if contains(world, &base_url, &text("//")).await? {
                        base_url.clone()
                    } else {
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("//");
                            shown_1 += &shown(world, &base_url, ' ', "").await?;
                            Val::from(shown_1)
                        }
                    }]),
                )
                .await?;
            let mut port = Val::None;
            let mut done_2 = block(async {
                port = {
                    let first_3 = world.get(&parts, "port").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        if equal(world, &world.get(&parts, "scheme").await?, &text("http")).await? {
                            Val::Int(80)
                        } else {
                            Val::Int(443)
                        }
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_2 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_2 = block(async {
                        port = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let mut host = {
                let first_5 = world.get(&parts, "hostname").await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("")
                }
            };
            if world.is_true(&host).await? {
                host = if contains(world, &host, &text(":")).await? {
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("[");
                        shown_6 += &shown(world, &host, ' ', "").await?;
                        shown_6.push_str("]");
                        Val::from(shown_6)
                    }
                } else {
                    host.clone()
                };
                return Ok(list(vec![if world.is_true(&port).await? {
                    {
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &host, ' ', "").await?;
                        shown_7.push_str(":");
                        shown_7 += &shown(world, &port, ' ', "").await?;
                        Val::from(shown_7)
                    }
                } else {
                    host.clone()
                }]));
            }
        }
        Ok(list({
            let mut all_8 = Vec::new();
            all_8.push(
                world
                    .look_up("plugins.platforms.telegram.telegram_network:_TELEGRAM_API_HOST")
                    .await?,
            );
            all_8.extend(world.items(&fallback_ips).await?);
            all_8
        }))
    })
}

/// `plugins.platforms.telegram.telegram_network:_cap_fallback_ips`
fn cap_fallback_ips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        let ips = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.telegram_network:_normalize_fallback_ips",
                        Args::new([values.clone()]),
                    )
                    .await?]),
                )
                .await?]),
        )
        .await?;
        let dropped = item(
            world,
            &list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &ips).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let ip = thing_3;
                    if !(!contains(
                        world,
                        &world
                            .look_up(
                                "plugins.platforms.telegram.telegram_network:SEED_FALLBACK_IPS",
                            )
                            .await?,
                        &ip,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(ip.clone());
                }
                all_1
            }),
            &slice(
                world,
                world
                    .look_up("plugins.platforms.telegram.telegram_network:MAX_FALLBACK_IPS")
                    .await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        if world.is_true(&dropped).await? {
            world.call(&world.look_up("plugins.platforms.telegram.telegram_network:logger").await?, "info", Args::new([text("[Telegram] Using the first %d fallback IPs plus the seed IPs; ignoring %s"), world.look_up("plugins.platforms.telegram.telegram_network:MAX_FALLBACK_IPS").await?, world.call(&text(", "), "join", Args::new([dropped.clone()])).await?])).await?;
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &ips).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let ip = thing_6;
                if !(!contains(world, &dropped, &ip).await?) {
                    continue;
                }
                all_4.push(ip.clone());
            }
            all_4
        }))
    })
}

/// `plugins.platforms.telegram.telegram_network:_resolve_system_dns`
fn resolve_system_dns(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let results = call(
                world,
                "socket:getaddrinfo",
                Args::new([
                    world
                        .look_up("plugins.platforms.telegram.telegram_network:_TELEGRAM_API_HOST")
                        .await?,
                    Val::Int(443),
                    world.look_up("socket:AF_INET").await?,
                ]),
            )
            .await?;
            return Ok(Flow::Return(
                set(world, {
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &results).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let addr = thing_4;
                        all_2.push(
                            call(
                                world,
                                "builtins:str",
                                Args::new([item(
                                    world,
                                    &item(world, &addr, &Val::Int(4)).await?,
                                    &Val::Int(0),
                                )
                                .await?]),
                            )
                            .await?,
                        );
                    }
                    all_2
                })
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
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

/// `plugins.platforms.telegram.telegram_network:_query_doh_provider`
fn query_doh_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client = locals.take("client");
        let provider = locals.take("provider");
        let mut done_1 = block(async {
let headers = { let new_2 = NewDict::default();
new_2.all(&item(world, &provider, &text("headers")).await?, world).await?;
new_2.put(text("Accept-Encoding"), text("identity"));
new_2.done() };
let mut body = Val::None;
let scope_3 = world.call(&client, "stream", Args::new([text("GET"), item(world, &provider, &text("url")).await?]).with("params", item(world, &provider, &text("params")).await?).with("headers", headers.clone())).await?;
let entered_5 = enter_async(world, &scope_3).await?;
let done_4 = block(async {
let resp = entered_5;
world.call(&resp, "raise_for_status", Args::default()).await?;
body = call(world, "builtins:bytearray", Args::default()).await?;
let mut each_6 = Each::of_async(world, &world.call(&resp, "aiter_raw", Args::default()).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let chunk = thing_7;
world.call(&body, "extend", Args::new([chunk.clone()])).await?;
if ordered(world, &call(world, "builtins:len", Args::new([body.clone()])).await?, &world.look_up("plugins.platforms.telegram.telegram_network:_DOH_MAX_BODY_BYTES").await?, std::cmp::Ordering::is_gt).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("DoH response exceeds ");
shown_8 += &shown(world, &world.look_up("plugins.platforms.telegram.telegram_network:_DOH_MAX_BODY_BYTES").await?, ' ', "").await?;
shown_8.push_str(" bytes");
Val::from(shown_8) }])).await?).await);
}
}
Ok(Flow::Next)
}).await;
match leave_async(world, &scope_3, done_4).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let data = call(world, "json:loads", Args::new([body.clone()])).await?;
let ips = list(vec![]);
let mut each_9 = Each::of(world, &world.call(&data, "get", Args::new([text("Answer"), list(vec![])])).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let answer = thing_10;
if !equal(world, &world.call(&answer, "get", Args::new([text("type")])).await?, &Val::Int(1)).await? {
continue;
}
let raw = world.call(&world.call(&answer, "get", Args::new([text("data"), text("")])).await?, "strip", Args::default()).await?;
let mut done_11 = block(async {
call(world, "ipaddress:ip_address", Args::new([raw.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_12) = &done_11 {
let error_12 = error_12.clone();
if takes(world, &error_12, &world.name("builtins:ValueError")?).await? {
done_11 = block(async {
return Ok(Flow::Continue);
}).await;
}
}
match done_11? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
world.call(&ips, "append", Args::new([raw.clone()])).await?;
}
return Ok(Flow::Return(ips.clone()));
}).await;
        if let Err(error_13) = &done_1 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_13.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.telegram_network:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("DoH query to %s failed: %s"),
                                item(world, &provider, &text("url")).await?,
                                exc.clone(),
                            ]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_network:_request_with_connect_budget`
fn request_with_connect_budget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request = locals.take("request");
        let connect_budget = locals.take("connect_budget");
        let timeout = world
            .call(
                &world.get(&request, "extensions").await?,
                "get",
                Args::new([text("timeout")]),
            )
            .await?;
        if !(world
            .is_instance(&timeout, &world.name("builtins:dict")?)
            .await?)
            || ((!world
                .call(&timeout, "get", Args::new([text("connect")]))
                .await?
                .is_none())
                && (ordered(
                    world,
                    &item(world, &timeout, &text("connect")).await?,
                    &connect_budget,
                    std::cmp::Ordering::is_le,
                )
                .await?))
        {
            return Ok(request.clone());
        }
        let extensions = {
            let new_1 = NewDict::default();
            new_1
                .all(&world.get(&request, "extensions").await?, world)
                .await?;
            new_1.put(text("timeout"), {
                let new_2 = NewDict::default();
                new_2.all(&timeout, world).await?;
                new_2.put(
                    text("connect"),
                    call(
                        world,
                        "builtins:max",
                        Args::new([connect_budget.clone(), Val::Float(0.0)]),
                    )
                    .await?,
                );
                new_2.done()
            });
            new_1.done()
        };
        world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.telegram_network:httpx")
                    .await?,
                "Request",
                Args::default()
                    .with("method", world.get(&request, "method").await?)
                    .with("url", world.get(&request, "url").await?)
                    .with("headers", world.get(&request, "headers").await?)
                    .with("stream", world.get(&request, "stream").await?)
                    .with("extensions", extensions.clone()),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_network:_describe_transport_error",
        describe_transport_error
    ),
    code!(
        "plugins.platforms.telegram.telegram_network:build_ptb_requests",
        build_ptb_requests
    ),
    code!(
        "plugins.platforms.telegram.telegram_network:proxy_target_hosts",
        proxy_target_hosts
    ),
    code!(
        "plugins.platforms.telegram.telegram_network:_cap_fallback_ips",
        cap_fallback_ips
    ),
    code!(
        "plugins.platforms.telegram.telegram_network:_resolve_system_dns",
        resolve_system_dns
    ),
    code!(
        "plugins.platforms.telegram.telegram_network:_query_doh_provider",
        query_doh_provider
    ),
    code!(
        "plugins.platforms.telegram.telegram_network:_request_with_connect_budget",
        request_with_connect_budget
    ),
];
