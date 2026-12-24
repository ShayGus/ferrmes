//! `utils.url_safety` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.url_safety:_proxy_is_configured`
fn proxy_is_configured(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world.look_up("utils.url_safety:_PROXY_ENV_VARS").await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let v = thing_4;
                if world
                    .is_true(&call(world, "os:environ.get", Args::new([v.clone()])).await?)
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `utils.url_safety:_global_allow_private_urls`
fn global_allow_private_urls(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !call(
            world,
            "utils.url_safety:get_hermes_home_override",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return call(
                world,
                "utils.url_safety:_resolve_allow_private_urls",
                Args::default(),
            )
            .await;
        }
        if !(world
            .is_true(
                &world
                    .look_up("utils.url_safety:_allow_private_resolved")
                    .await?,
            )
            .await?)
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    Val::Bool(true),
                    call(
                        world,
                        "utils.url_safety:_resolve_allow_private_urls",
                        Args::default(),
                    )
                    .await?,
                ]),
            )
            .await?;
            put_global(world, "utils.url_safety", "_allow_private_resolved", part_1).await?;
            put_global(world, "utils.url_safety", "_cached_allow_private", part_2).await?;
        }
        world
            .look_up("utils.url_safety:_cached_allow_private")
            .await
    })
}

/// `utils.url_safety:_resolve_allow_private_urls`
fn resolve_allow_private_urls(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pinned = call(
            world,
            "utils.url_safety:_managed_allow_private_urls",
            Args::default(),
        )
        .await?;
        if !pinned.is_none() {
            return Ok(pinned.clone());
        }
        let env_val = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "os:getenv",
                            Args::new([text("HERMES_ALLOW_PRIVATE_URLS"), text("")]),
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
        if contains(
            world,
            &set(world, vec![text("true"), text("1"), text("yes")]).await?,
            &env_val,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if contains(
            world,
            &set(world, vec![text("false"), text("0"), text("no")]).await?,
            &env_val,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let read_raw_config = world.look_up("hermes_cli.config:read_raw_config").await?;
            let cfg = world
                .call(&read_raw_config, "__call__", Args::default())
                .await?;
            let mut each_2 =
                Each::of(world, &Val::tuple([text("security"), text("browser")])).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let section = thing_3;
                let block_ = world
                    .call(
                        &cfg,
                        "get",
                        Args::new([section.clone(), NewDict::default().done()]),
                    )
                    .await?;
                if world
                    .is_instance(&block_, &world.name("builtins:dict")?)
                    .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "utils.url_safety:is_truthy_value",
                                Args::new([world
                                    .call(&block_, "get", Args::new([text("allow_private_urls")]))
                                    .await?])
                                .with("default", Val::Bool(false)),
                            )
                            .await?,
                        )
                        .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `utils.url_safety:_managed_allow_private_urls`
fn managed_allow_private_urls(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut apply_managed_overlay = Val::None;
        let mut done_1 = block(async {
            apply_managed_overlay = world
                .look_up("hermes_cli.managed_scope:apply_managed_overlay")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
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
        let managed = world
            .call(
                &apply_managed_overlay,
                "__call__",
                Args::new([NewDict::default().done()]),
            )
            .await?;
        let mut each_3 = Each::of(world, &Val::tuple([text("security"), text("browser")])).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let section = thing_4;
            let block_ = world
                .call(&managed, "get", Args::new([section.clone()]))
                .await?;
            let value = if world
                .is_instance(&block_, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&block_, "get", Args::new([text("allow_private_urls")]))
                    .await?
            } else {
                Val::None
            };
            if !value.is_none() {
                return call(
                    world,
                    "utils.url_safety:is_truthy_value",
                    Args::new([value.clone()]).with("default", Val::Bool(false)),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `utils.url_safety:_policy_config`
fn policy_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read_raw_config = world.look_up("hermes_cli.config:read_raw_config").await?;
        let apply_managed_overlay = world
            .look_up("hermes_cli.managed_scope:apply_managed_overlay")
            .await?;
        world
            .call(
                &apply_managed_overlay,
                "__call__",
                Args::new([world
                    .call(&read_raw_config, "__call__", Args::default())
                    .await?]),
            )
            .await
    })
}

/// `utils.url_safety:_resolve_fake_ip_ranges`
fn resolve_fake_ip_ranges(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = Val::None;
        let mut done_1 = block(async {
            let block_ = world
                .call(
                    &call(world, "utils.url_safety:_policy_config", Args::default()).await?,
                    "get",
                    Args::new([text("security"), NewDict::default().done()]),
                )
                .await?;
            raw = if world
                .is_instance(&block_, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&block_, "get", Args::new([text("fake_ip_ranges")]))
                    .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let entries = if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
        {
            list(vec![raw.clone()])
        } else {
            if world
                .is_instance(
                    &raw,
                    &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                )
                .await?
            {
                raw.clone()
            } else {
                Val::tuple([])
            }
        };
        let networks = list(vec![]);
        let mut net = Val::None;
        let mut each_3 = Each::of(world, &entries).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let entry = thing_4;
            let mut done_5 = block(async {
                net = call(
                    world,
                    "ipaddress:ip_network",
                    Args::new([world
                        .call(
                            &call(world, "builtins:str", Args::new([entry.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?])
                    .with("strict", Val::Bool(false)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("utils.url_safety:logger").await?,
                                "warning",
                                Args::new([
                                    text("Ignoring unparseable security.fake_ip_ranges entry: %r"),
                                    entry.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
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
            let clash = {
                let mut found_7 = None;
                let mut each_9 = Each::of(
                    world,
                    &world
                        .look_up("utils.url_safety:_FAKE_IP_UNDECLARABLE_NETWORKS")
                        .await?,
                )
                .await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let r = thing_10;
                    if !((equal(
                        world,
                        &world.get(&r, "version").await?,
                        &world.get(&net, "version").await?,
                    )
                    .await?)
                        && world
                            .is_true(&world.call(&net, "overlaps", Args::new([r.clone()])).await?)
                            .await?)
                    {
                        continue;
                    }
                    found_7 = Some(r.clone());
                    break 'search_8;
                }
                match found_7 {
                    Some(found_7) => found_7,
                    None => Val::None,
                }
            };
            if !clash.is_none() {
                world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Ignoring security.fake_ip_ranges entry %r: it overlaps %s, which stays blocked"), entry.clone(), clash.clone()])).await?;
                continue;
            }
            world
                .call(&networks, "append", Args::new([net.clone()]))
                .await?;
        }
        call(world, "builtins:tuple", Args::new([networks.clone()])).await
    })
}

/// `utils.url_safety:_global_fake_ip_ranges`
fn global_fake_ip_ranges(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !call(
            world,
            "utils.url_safety:get_hermes_home_override",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return call(
                world,
                "utils.url_safety:_resolve_fake_ip_ranges",
                Args::default(),
            )
            .await;
        }
        if !(world
            .is_true(&world.look_up("utils.url_safety:_fake_ip_resolved").await?)
            .await?)
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    Val::Bool(true),
                    call(
                        world,
                        "utils.url_safety:_resolve_fake_ip_ranges",
                        Args::default(),
                    )
                    .await?,
                ]),
            )
            .await?;
            put_global(world, "utils.url_safety", "_fake_ip_resolved", part_1).await?;
            put_global(world, "utils.url_safety", "_cached_fake_ip_ranges", part_2).await?;
        }
        world
            .look_up("utils.url_safety:_cached_fake_ip_ranges")
            .await
    })
}

/// `utils.url_safety:_normalize_hostname`
fn normalize_hostname(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.take("host");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_1 = host.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "rstrip",
                Args::new([text(".")]),
            )
            .await
    })
}

/// `utils.url_safety:_url_hostname`
fn url_hostname(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let percent_decode = locals.take("percent_decode");
        let mut host = {
            let first_1 = world
                .get(
                    &call(
                        world,
                        "utils.url_safety:urlsplit",
                        Args::new([world
                            .call(
                                &url,
                                "strip",
                                Args::new([world
                                    .look_up("utils.url_safety:_URL_EDGE_WHITESPACE")
                                    .await?]),
                            )
                            .await?]),
                    )
                    .await?,
                    "hostname",
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        if world.is_true(&percent_decode).await? {
            host = call(world, "utils.url_safety:unquote", Args::new([host.clone()])).await?;
        }
        let mut done_2 = block(async {
            host = world
                .call(
                    &world
                        .call(&host, "encode", Args::new([text("idna")]))
                        .await?,
                    "decode",
                    Args::new([text("ascii")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:UnicodeError")?).await? {
                done_2 = block(async {
                    host = world
                        .call(
                            &host,
                            "translate",
                            Args::new([world.look_up("utils.url_safety:_IDNA_DOTS").await?]),
                        )
                        .await?;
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
        call(
            world,
            "utils.url_safety:_normalize_hostname",
            Args::new([host.clone()]),
        )
        .await
    })
}

/// `utils.url_safety:_authority_ambiguity`
fn authority_ambiguity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut url = locals.take("url");
        let floor = locals.take("floor");
        url = world
            .call(
                &url,
                "strip",
                Args::new([world
                    .look_up("utils.url_safety:_URL_EDGE_WHITESPACE")
                    .await?]),
            )
            .await?;
        let parts = call(world, "utils.url_safety:urlsplit", Args::new([url.clone()])).await?;
        if !contains(
            world,
            &world.look_up("utils.url_safety:_HTTP_SCHEMES").await?,
            &world
                .call(
                    &world.get(&parts, "scheme").await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &url).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let c = thing_4;
                if (ordered(
                    world,
                    &call(world, "builtins:ord", Args::new([c.clone()])).await?,
                    &Val::Int(32),
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    || (equal(
                        world,
                        &call(world, "builtins:ord", Args::new([c.clone()])).await?,
                        &Val::Int(127),
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(text("control character in URL"));
        }
        if !(world.is_true(&world.get(&parts, "netloc").await?).await?) {
            return Ok(text("authority not introduced by //"));
        }
        if contains(world, &world.get(&parts, "netloc").await?, &text("\\")).await? {
            return Ok(text("backslash in authority"));
        }
        if world.is_true(&floor).await? {
            return Ok(Val::None);
        }
        let [part_5, part_6, part_7] = unpack(
            world,
            &world
                .call(
                    &world.get(&parts, "netloc").await?,
                    "rpartition",
                    Args::new([text("@")]),
                )
                .await?,
        )
        .await?;
        let mut _unused = part_5;
        let at = part_6;
        let host = part_7;
        if world.is_true(&at).await? {
            return Ok(text("userinfo in authority"));
        }
        if contains(world, &host, &text("%")).await? {
            return Ok(text("percent-encoding in host"));
        }
        if {
            let mut found_8 = false;
            let mut each_10 = Each::of(world, &host).await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let c = thing_11;
                if world
                    .is_true(&world.call(&c, "isspace", Args::default()).await?)
                    .await?
                {
                    found_8 = true;
                    break 'search_9;
                }
            }
            found_8
        } {
            return Ok(text("whitespace in host"));
        }
        let mut done_12 = block(async {
            _unused = world.get(&parts, "port").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_12 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:ValueError")?).await? {
                done_12 = block(async {
                    return Ok(Flow::Return(text("invalid port")));
                })
                .await;
            }
        }
        match done_12? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `utils.url_safety:_parse_ip`
fn parse_ip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hostname = locals.take("hostname");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "ipaddress:ip_address", Args::new([hostname.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok(Val::None)
    })
}

/// `utils.url_safety:_iter_resolved_ips`
fn iter_resolved_ips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let addr_info = locals.take("addr_info");
        let mut each_1 = Each::of(world, &addr_info).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6, part_7] = unpack(world, &thing_2).await?;
            let _family = part_3;
            let mut _unused = part_4;
            _unused = part_5;
            _unused = part_6;
            let sockaddr = part_7;
            let raw = item(world, &sockaddr, &Val::Int(0)).await?;
            let ip_str = item(
                world,
                &world.call(&raw, "split", Args::new([text("%")])).await?,
                &Val::Int(0),
            )
            .await?;
            locals
                .give(Val::tuple([
                    raw.clone(),
                    ip_str.clone(),
                    call(
                        world,
                        "utils.url_safety:_parse_ip",
                        Args::new([ip_str.clone()]),
                    )
                    .await?,
                ]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `utils.url_safety:_getaddrinfo`
fn getaddrinfo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hostname = locals.take("hostname");
        let port = locals.take("port");
        call(
            world,
            "socket:getaddrinfo",
            Args::new([
                hostname.clone(),
                port.clone(),
                world.look_up("socket:AF_UNSPEC").await?,
                world.look_up("socket:SOCK_STREAM").await?,
            ]),
        )
        .await
    })
}

/// `utils.url_safety:_embedded_ipv4`
fn embedded_ipv4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ip = locals.take("ip");
        if world
            .is_instance(&ip, &world.look_up("ipaddress:IPv6Address").await?)
            .await?
        {
            if !world.get(&ip, "ipv4_mapped").await?.is_none() {
                return world.get(&ip, "ipv4_mapped").await;
            }
            if (contains(
                world,
                &world
                    .look_up("utils.url_safety:_IPV4_TRANSLATED_NETWORK")
                    .await?,
                &ip,
            )
            .await?)
                || (contains(
                    world,
                    &world
                        .look_up("utils.url_safety:_NAT64_WELL_KNOWN_NETWORK")
                        .await?,
                    &ip,
                )
                .await?)
            {
                return call(
                    world,
                    "ipaddress:IPv4Address",
                    Args::new([op(
                        world,
                        Op::And,
                        &call(world, "builtins:int", Args::new([ip.clone()])).await?,
                        &Val::Int(4_294_967_295),
                    )
                    .await?]),
                )
                .await;
            }
        }
        Ok(ip.clone())
    })
}

/// `utils.url_safety:_rfc6052_ipv4`
fn rfc6052_ipv4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ip = locals.take("ip");
        let prefix_len = locals.take("prefix_len");
        let value = call(world, "builtins:int", Args::new([ip.clone()])).await?;
        if equal(world, &prefix_len, &Val::Int(96)).await? {
            return call(
                world,
                "ipaddress:IPv4Address",
                Args::new([op(world, Op::And, &value, &Val::Int(4_294_967_295)).await?]),
            )
            .await;
        }
        let without_u_octet = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Left,
                &op(world, Op::Right, &value, &Val::Int(64)).await?,
                &Val::Int(56),
            )
            .await?,
            &op(
                world,
                Op::And,
                &value,
                &op(
                    world,
                    Op::Sub,
                    &op(world, Op::Left, &Val::Int(1), &Val::Int(56)).await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?,
        )
        .await?;
        call(
            world,
            "ipaddress:IPv4Address",
            Args::new([op(
                world,
                Op::And,
                &op(
                    world,
                    Op::Right,
                    &without_u_octet,
                    &op(world, Op::Sub, &Val::Int(88), &prefix_len).await?,
                )
                .await?,
                &Val::Int(4_294_967_295),
            )
            .await?]),
        )
        .await
    })
}

/// `utils.url_safety:_floor_ipv4_readings`
fn floor_ipv4_readings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ip = locals.take("ip");
        ip = call(
            world,
            "utils.url_safety:_embedded_ipv4",
            Args::new([ip.clone()]),
        )
        .await?;
        let readings = list(vec![ip.clone()]);
        if world
            .is_instance(&ip, &world.look_up("ipaddress:IPv6Address").await?)
            .await?
        {
            if !world.get(&ip, "sixtofour").await?.is_none() {
                world
                    .call(
                        &readings,
                        "append",
                        Args::new([world.get(&ip, "sixtofour").await?]),
                    )
                    .await?;
            }
            if !world.get(&ip, "teredo").await?.is_none() {
                world
                    .call(
                        &readings,
                        "extend",
                        Args::new([world.get(&ip, "teredo").await?]),
                    )
                    .await?;
            }
            if contains(
                world,
                &world
                    .look_up("utils.url_safety:_IPV4_COMPATIBLE_NETWORK")
                    .await?,
                &ip,
            )
            .await?
            {
                world
                    .call(
                        &readings,
                        "append",
                        Args::new([call(
                            world,
                            "utils.url_safety:_rfc6052_ipv4",
                            Args::new([ip.clone(), Val::Int(96)]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            if contains(
                world,
                &world
                    .look_up("utils.url_safety:_NAT64_LOCAL_USE_NETWORK")
                    .await?,
                &ip,
            )
            .await?
            {
                world
                    .call(
                        &readings,
                        "extend",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(
                                world,
                                &world
                                    .look_up("utils.url_safety:_NAT64_LOCAL_USE_PREFIX_LENGTHS")
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let n = thing_3;
                                all_1.push(
                                    call(
                                        world,
                                        "utils.url_safety:_rfc6052_ipv4",
                                        Args::new([ip.clone(), n.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_1
                        })]),
                    )
                    .await?;
            }
        }
        Ok(readings.clone())
    })
}

/// `utils.url_safety:_is_always_blocked_ip`
fn is_always_blocked_ip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ip = locals.take("ip");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "utils.url_safety:_floor_ipv4_readings",
                    Args::new([ip.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let addr = thing_4;
                if (contains(
                    world,
                    &world
                        .look_up("utils.url_safety:_ALWAYS_BLOCKED_IPS")
                        .await?,
                    &addr,
                )
                .await?)
                    || {
                        let mut found_5 = false;
                        let mut each_7 = Each::of(
                            world,
                            &world
                                .look_up("utils.url_safety:_ALWAYS_BLOCKED_NETWORKS")
                                .await?,
                        )
                        .await?;
                        'search_6: while let Some(thing_8) = each_7.next(world).await? {
                            let net = thing_8;
                            if contains(world, &net, &addr).await? {
                                found_5 = true;
                                break 'search_6;
                            }
                        }
                        found_5
                    }
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `utils.url_safety:_is_declared_fake_ip`
fn is_declared_fake_ip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ip = locals.take("ip");
        let embedded = call(
            world,
            "utils.url_safety:_embedded_ipv4",
            Args::new([ip.clone()]),
        )
        .await?;
        let readings = list(vec![embedded.clone()]);
        if (contains(
            world,
            &world
                .look_up("utils.url_safety:_NAT64_WELL_KNOWN_NETWORK")
                .await?,
            &ip,
        )
        .await?)
            && !({
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world
                        .look_up("utils.url_safety:_FAKE_IP_UNDECLARABLE_NETWORKS")
                        .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let net = thing_4;
                    if contains(world, &net, &embedded).await? {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            world
                .call(&readings, "append", Args::new([ip.clone()]))
                .await?;
        }
        Ok(Val::Bool({
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &readings).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let addr = thing_8;
                let mut each_9 = Each::of(
                    world,
                    &call(
                        world,
                        "utils.url_safety:_global_fake_ip_ranges",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let net = thing_10;
                    if contains(world, &net, &addr).await? {
                        found_5 = true;
                        break 'search_6;
                    }
                }
            }
            found_5
        }))
    })
}

/// `utils.url_safety:_is_blocked_ip`
fn is_blocked_ip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ip = locals.take("ip");
        ip = call(
            world,
            "utils.url_safety:_embedded_ipv4",
            Args::new([ip.clone()]),
        )
        .await?;
        Ok({
            let first_11 = world.get(&ip, "is_private").await?;
            if world.is_true(&first_11).await? {
                first_11
            } else {
                {
                    let first_10 = world.get(&ip, "is_loopback").await?;
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        {
                            let first_9 = world.get(&ip, "is_link_local").await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                {
                                    let first_8 = world.get(&ip, "is_reserved").await?;
                                    if world.is_true(&first_8).await? {
                                        first_8
                                    } else {
                                        {
                                            let first_7 = world.get(&ip, "is_multicast").await?;
                                            if world.is_true(&first_7).await? {
                                                first_7
                                            } else {
                                                {
                                                    let first_6 =
                                                        world.get(&ip, "is_unspecified").await?;
                                                    if world.is_true(&first_6).await? {
                                                        first_6
                                                    } else {
                                                        {
                                                            let first_5 = Val::Bool(contains(world, &world.look_up("utils.url_safety:_CGNAT_NETWORK").await?, &ip).await?);
                                                            if world.is_true(&first_5).await? {
                                                                first_5
                                                            } else {
                                                                Val::Bool({
                                                                    let mut found_1 = false;
                                                                    let mut each_3 = Each::of(world, &world.look_up("utils.url_safety:_BLOCKED_IPV6_SPECIAL_USE_NETWORKS").await?).await?;
                                                                    'search_2: while let Some(
                                                                        thing_4,
                                                                    ) =
                                                                        each_3.next(world).await?
                                                                    {
                                                                        let net = thing_4;
                                                                        if contains(
                                                                            world, &net, &ip,
                                                                        )
                                                                        .await?
                                                                        {
                                                                            found_1 = true;
                                                                            break 'search_2;
                                                                        }
                                                                    }
                                                                    found_1
                                                                })
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `utils.url_safety:is_always_blocked_url`
fn is_always_blocked_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let mut done_1 = block(async {
let reason = call(world, "utils.url_safety:_authority_ambiguity", Args::new([url.clone()]).with("floor", Val::Bool(true))).await?;
if !reason.is_none() {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request — ambiguous URL authority (always-blocked floor): %s"), reason.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let hostname = call(world, "utils.url_safety:_url_hostname", Args::new([url.clone()]).with("percent_decode", Val::Bool(true))).await?;
if !world.is_true(&hostname).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if contains(world, &world.look_up("utils.url_safety:_BLOCKED_HOSTNAMES").await?, &hostname).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request to internal hostname (always-blocked floor): %s"), hostname.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let ip = call(world, "utils.url_safety:_parse_ip", Args::new([hostname.clone()])).await?;
if !ip.is_none() {
if world.is_true(&call(world, "utils.url_safety:_is_always_blocked_ip", Args::new([ip.clone()])).await?).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request to cloud metadata address (always-blocked floor): %s"), hostname.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
return Ok(Flow::Return(Val::Bool(false)));
}
let mut addr_info = Val::None;
let mut done_2 = block(async {
addr_info = call(world, "utils.url_safety:_getaddrinfo", Args::new([hostname.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_3) = &done_2 {
let error_3 = error_3.clone();
if takes(world, &error_3, &world.look_up("socket:gaierror").await?).await? {
done_2 = block(async {
return Ok(Flow::Return(Val::Bool(false)));
}).await;
}
}
match done_2? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut each_4 = Each::of(world, &call(world, "utils.url_safety:_iter_resolved_ips", Args::new([addr_info.clone()])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
let raw = part_6;
let ip_str = part_7;
let resolved = part_8;
if resolved.is_none() {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Unparseable IP address %r for hostname %s — skipping address"), raw.clone(), hostname.clone()])).await?;
continue;
}
if world.is_true(&call(world, "utils.url_safety:_is_always_blocked_ip", Args::new([resolved.clone()])).await?).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request to cloud metadata address (always-blocked floor): %s -> %s"), hostname.clone(), ip_str.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
}
return Ok(Flow::Return(Val::Bool(false)));
}).await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_9.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("utils.url_safety:logger").await?,
                            "debug",
                            Args::new([
                                text("is_always_blocked_url error for %s: %s"),
                                url.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `utils.url_safety:_allows_private_ip_resolution`
fn allows_private_ip_resolution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hostname = locals.take("hostname");
        let scheme = locals.take("scheme");
        Ok(Val::Bool(
            (equal(world, &scheme, &text("https")).await?)
                && (contains(
                    world,
                    &world
                        .look_up("utils.url_safety:_TRUSTED_PRIVATE_IP_HOSTS")
                        .await?,
                    &hostname,
                )
                .await?),
        ))
    })
}

/// `utils.url_safety:_resolved_ip_block_reason`
fn resolved_ip_block_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ip = locals.take("ip");
        let allow_private = locals.take("allow_private");
        if world
            .is_true(
                &call(
                    world,
                    "utils.url_safety:_is_always_blocked_ip",
                    Args::new([ip.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("cloud metadata address"));
        }
        if !world.is_true(&allow_private).await?
            && world
                .is_true(
                    &call(
                        world,
                        "utils.url_safety:_is_blocked_ip",
                        Args::new([ip.clone()]),
                    )
                    .await?,
                )
                .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "utils.url_safety:_is_declared_fake_ip",
                        Args::new([ip.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(text("private/internal address"));
        }
        Ok(Val::None)
    })
}

/// `utils.url_safety:is_safe_url`
fn is_safe_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let mut done_1 = block(async {
let scheme = world.call(&world.call(&{ let first_2 = world.get(&call(world, "utils.url_safety:urlparse", Args::new([url.clone()])).await?, "scheme").await?;
if world.is_true(&first_2).await? { first_2 } else { text("") } }, "strip", Args::default()).await?, "lower", Args::default()).await?;
if !contains(world, &world.look_up("utils.url_safety:_HTTP_SCHEMES").await?, &scheme).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request — unsupported URL scheme: %s"), { let first_3 = scheme.clone();
if world.is_true(&first_3).await? { first_3 } else { text("<empty>") } }])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let mut reason = call(world, "utils.url_safety:_authority_ambiguity", Args::new([url.clone()])).await?;
if !reason.is_none() {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request — ambiguous URL authority: %s"), reason.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let hostname = call(world, "utils.url_safety:_url_hostname", Args::new([url.clone()])).await?;
if !world.is_true(&hostname).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if contains(world, &world.look_up("utils.url_safety:_BLOCKED_HOSTNAMES").await?, &hostname).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request to internal hostname: %s"), hostname.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let allow_all_private = call(world, "utils.url_safety:_global_allow_private_urls", Args::default()).await?;
let allow_private_ip = call(world, "utils.url_safety:_allows_private_ip_resolution", Args::new([hostname.clone(), scheme.clone()])).await?;
let allow_private = { let first_4 = allow_all_private.clone();
if world.is_true(&first_4).await? { first_4 } else { allow_private_ip.clone() } };
let mut addr_info = Val::None;
let mut done_5 = block(async {
addr_info = call(world, "utils.url_safety:_getaddrinfo", Args::new([hostname.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_6) = &done_5 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.look_up("socket:gaierror").await?).await? {
done_5 = block(async {
if (call(world, "utils.url_safety:_parse_ip", Args::new([hostname.clone()])).await?.is_none()) && world.is_true(&call(world, "utils.url_safety:_proxy_is_configured", Args::default()).await?).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "debug", Args::new([text("DNS resolution failed for %s — proxy configured, allowing through for proxy-side resolution"), hostname.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request — DNS resolution failed for: %s"), hostname.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
}
}
match done_5? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut each_7 = Each::of(world, &call(world, "utils.url_safety:_iter_resolved_ips", Args::new([addr_info.clone()])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let [part_9, part_10, part_11] = unpack(world, &thing_8).await?;
let raw = part_9;
let ip_str = part_10;
let ip = part_11;
if ip.is_none() {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request — unparseable IP address %r for hostname %s"), raw.clone(), hostname.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
reason = call(world, "utils.url_safety:_resolved_ip_block_reason", Args::new([ip.clone(), allow_private.clone()])).await?;
if !reason.is_none() {
world.call(&world.look_up("utils.url_safety:logger").await?, "warning", Args::new([text("Blocked request to %s: %s -> %s"), reason.clone(), hostname.clone(), ip_str.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
}
if world.is_true(&allow_all_private).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "debug", Args::new([text("Allowing private/internal resolution (security.allow_private_urls=true): %s"), hostname.clone()])).await?;
} else if world.is_true(&allow_private_ip).await? {
world.call(&world.look_up("utils.url_safety:logger").await?, "debug", Args::new([text("Allowing trusted hostname despite private/internal resolution: %s"), hostname.clone()])).await?;
}
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        if let Err(error_12) = &done_1 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_12.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("utils.url_safety:logger").await?,
                            "warning",
                            Args::new([
                                text("Blocked request — URL safety check error for %s: %s"),
                                url.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `utils.url_safety:async_is_safe_url`
fn async_is_safe_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world.look_up("utils.url_safety:is_safe_url").await?,
                        url.clone(),
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `utils.url_safety:_resolved_http_connect_ips`
fn resolved_http_connect_ips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.take("host");
        let port = locals.take("port");
        let scheme = locals.take("scheme");
        let public_only = locals.take("public_only");
        let hostname = call(
            world,
            "utils.url_safety:_normalize_hostname",
            Args::new([host.clone()]),
        )
        .await?;
        if !world.is_true(&hostname).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "utils.url_safety:SSRFConnectionBlocked",
                    Args::new([text("Blocked request with empty hostname")]),
                )
                .await?,
            )
            .await);
        }
        if contains(
            world,
            &world.look_up("utils.url_safety:_BLOCKED_HOSTNAMES").await?,
            &hostname,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "utils.url_safety:SSRFConnectionBlocked",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Blocked request to internal hostname: ");
                        shown_1 += &shown(world, &hostname, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let allow_private = {
            let first_3 = Val::Bool(!world.is_true(&public_only).await?);
            if world.is_true(&first_3).await? {
                {
                    let first_2 = call(
                        world,
                        "utils.url_safety:_global_allow_private_urls",
                        Args::default(),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        call(
                            world,
                            "utils.url_safety:_allows_private_ip_resolution",
                            Args::new([hostname.clone(), scheme.clone()]),
                        )
                        .await?
                    }
                }
            } else {
                first_3
            }
        };
        let mut addr_info = Val::None;
        let mut done_4 = block(async {
            addr_info = call(
                world,
                "utils.url_safety:_getaddrinfo",
                Args::new([hostname.clone(), port.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.look_up("socket:gaierror").await?).await? {
                let exc = Val::from(error_5.clone());
                done_4 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "utils.url_safety:SSRFConnectionBlocked",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("Blocked request - DNS resolution failed for: ");
                                shown_6 += &shown(world, &hostname, ' ', "").await?;
                                Val::from(shown_6)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let safe_ips = list(vec![]);
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "utils.url_safety:_iter_resolved_ips",
                Args::new([addr_info.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10, part_11] = unpack(world, &thing_8).await?;
            let raw = part_9;
            let ip_str = part_10;
            let ip = part_11;
            if ip.is_none() {
                return Err(raised_from(
                    world,
                    &call(
                        world,
                        "utils.url_safety:SSRFConnectionBlocked",
                        Args::new([{
                            let mut shown_12 = String::new();
                            shown_12.push_str("Blocked request - unparseable IP address ");
                            shown_12 += &shown(world, &raw, 'r', "").await?;
                            shown_12.push_str(" for hostname ");
                            shown_12 += &shown(world, &hostname, ' ', "").await?;
                            Val::from(shown_12)
                        }]),
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_13 = String::new();
                            shown_13 += &shown(world, &ip_str, 'r', "").await?;
                            shown_13.push_str(" does not appear to be an IPv4 or IPv6 address");
                            Val::from(shown_13)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&public_only).await? && {
                let mut found_14 = false;
                let mut each_16 = Each::of(
                    world,
                    &call(
                        world,
                        "utils.url_safety:_floor_ipv4_readings",
                        Args::new([ip.clone()]),
                    )
                    .await?,
                )
                .await?;
                'search_15: while let Some(thing_17) = each_16.next(world).await? {
                    let addr = thing_17;
                    if world
                        .is_true(
                            &call(
                                world,
                                "utils.url_safety:_is_blocked_ip",
                                Args::new([addr.clone()]),
                            )
                            .await?,
                        )
                        .await?
                        || !(world.is_true(&world.get(&addr, "is_global").await?).await?)
                    {
                        found_14 = true;
                        break 'search_15;
                    }
                }
                found_14
            } {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "utils.url_safety:SSRFConnectionBlocked",
                        Args::new([text("File transfers require public addresses")]),
                    )
                    .await?,
                )
                .await);
            }
            let reason = call(
                world,
                "utils.url_safety:_resolved_ip_block_reason",
                Args::new([ip.clone(), allow_private.clone()]),
            )
            .await?;
            if !reason.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "utils.url_safety:SSRFConnectionBlocked",
                        Args::new([{
                            let mut shown_18 = String::new();
                            shown_18.push_str("Blocked request to ");
                            shown_18 += &shown(world, &reason, ' ', "").await?;
                            shown_18.push_str(" during connect: ");
                            shown_18 += &shown(world, &hostname, ' ', "").await?;
                            shown_18.push_str(" -> ");
                            shown_18 += &shown(world, &ip_str, ' ', "").await?;
                            Val::from(shown_18)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if (!contains(world, &safe_ips, &ip_str).await?)
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([safe_ips.clone()])).await?,
                    &world
                        .look_up("utils.url_safety:_MAX_SSRF_CONNECT_IPS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                world
                    .call(&safe_ips, "append", Args::new([ip_str.clone()]))
                    .await?;
            }
        }
        if !world.is_true(&safe_ips).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "utils.url_safety:SSRFConnectionBlocked",
                    Args::new([{
                        let mut shown_19 = String::new();
                        shown_19.push_str("Blocked request - DNS returned no results for: ");
                        shown_19 += &shown(world, &hostname, ' ', "").await?;
                        Val::from(shown_19)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(safe_ips.clone())
    })
}

/// `utils.url_safety:_SSRFGuardedBackendBase.__init__`
fn ssrfguarded_backend_base_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let backend = locals.take("backend");
        let schemes_by_origin_var = locals.take("schemes_by_origin_var");
        let public_only = locals.take("public_only");
        world
            .set(&this, "_public_only", public_only.clone())
            .await?;
        world.set(&this, "_backend", backend.clone()).await?;
        world
            .set(
                &this,
                "_schemes_by_origin_var",
                schemes_by_origin_var.clone(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `utils.url_safety:_SSRFGuardedBackendBase._connect_ips`
fn ssrfguarded_backend_base_connect_ips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let port = locals.take("port");
        let scheme = {
            let first_1 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_schemes_by_origin_var").await?,
                            "get",
                            Args::new([NewDict::default().done()]),
                        )
                        .await?,
                    "get",
                    Args::new([Val::tuple([host.clone(), port.clone()])]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                if equal(world, &port, &Val::Int(443)).await? {
                    text("https")
                } else {
                    text("http")
                }
            }
        };
        call(
            world,
            "utils.url_safety:_resolved_http_connect_ips",
            Args::new([host.clone(), port.clone(), scheme.clone()])
                .with("public_only", world.get(&this, "_public_only").await?),
        )
        .await
    })
}

/// `utils.url_safety:_SSRFGuardedBackendBase._connect_errors`
fn ssrfguarded_backend_base_connect_errors(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let httpcore = world.look_up("httpcore").await?;
        Ok(Val::tuple([
            world.get(&httpcore, "ConnectError").await?,
            world.get(&httpcore, "ConnectTimeout").await?,
        ]))
    })
}

/// `utils.url_safety:_SSRFGuardedBackendBase._no_usable_ips`
fn ssrfguarded_backend_base_no_usable_ips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.take("host");
        let last_exc = locals.take("last_exc");
        if !last_exc.is_none() {
            return Ok(last_exc.clone());
        }
        call(
            world,
            "utils.url_safety:SSRFConnectionBlocked",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Blocked request - DNS returned no usable IPs for: ");
                shown_1 += &shown(world, &host, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `utils.url_safety:_SSRFGuardedBackendBase.connect_unix_socket`
fn ssrfguarded_backend_base_connect_unix_socket(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "utils.url_safety:SSRFConnectionBlocked",
                Args::new([text(
                    "Blocked Unix socket connection in SSRF-safe transport",
                )]),
            )
            .await?,
        )
        .await);
    })
}

/// `utils.url_safety:_SSRFGuardedAsyncNetworkBackend.__init__`
fn ssrfguarded_async_network_backend_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let schemes_by_origin_var = locals.take("schemes_by_origin_var");
        let public_only = locals.take("public_only");
        let autobackend = world.look_up("httpcore._backends.auto:AutoBackend").await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("utils.url_safety:_SSRFGuardedAsyncNetworkBackend"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    world
                        .call(&autobackend, "__call__", Args::default())
                        .await?,
                    schemes_by_origin_var.clone(),
                ])
                .with("public_only", public_only.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `utils.url_safety:_SSRFGuardedAsyncNetworkBackend.connect_tcp`
fn ssrfguarded_async_network_backend_connect_tcp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let port = locals.take("port");
        let timeout = locals.take("timeout");
        let local_address = locals.take("local_address");
        let socket_options = locals.take("socket_options");
        let mut last_exc = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            world.get(&this, "_connect_ips").await?,
                            host.clone(),
                            port.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ip = thing_2;
            let mut done_3 = block(async {
                return Ok(Flow::Return(
                    world
                        .wait(
                            world
                                .call(
                                    &world.get(&this, "_backend").await?,
                                    "connect_tcp",
                                    Args::new([ip.clone(), port.clone()])
                                        .with("timeout", timeout.clone())
                                        .with("local_address", local_address.clone())
                                        .with("socket_options", socket_options.clone()),
                                )
                                .await?,
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &world
                        .call(&this, "_connect_errors", Args::default())
                        .await?,
                )
                .await?
                {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        last_exc = exc.clone();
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
        return Err(raised(
            world,
            &world
                .call(
                    &this,
                    "_no_usable_ips",
                    Args::new([host.clone(), last_exc.clone()]),
                )
                .await?,
        )
        .await);
    })
}

/// `utils.url_safety:_SSRFGuardedAsyncNetworkBackend.connect_unix_socket`
fn ssrfguarded_async_network_backend_connect_unix_socket(
    locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "utils.url_safety:SSRFConnectionBlocked",
                Args::new([text(
                    "Blocked Unix socket connection in SSRF-safe transport",
                )]),
            )
            .await?,
        )
        .await);
    })
}

/// `utils.url_safety:_SSRFGuardedAsyncNetworkBackend.sleep`
fn ssrfguarded_async_network_backend_sleep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let seconds = locals.take("seconds");
        world
            .wait(
                world
                    .call(
                        &world.get(&this, "_backend").await?,
                        "sleep",
                        Args::new([seconds.clone()]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `utils.url_safety:_SSRFGuardedNetworkBackend.__init__`
fn ssrfguarded_network_backend_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let schemes_by_origin_var = locals.take("schemes_by_origin_var");
        let public_only = locals.take("public_only");
        let syncbackend = world.look_up("httpcore._backends.sync:SyncBackend").await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("utils.url_safety:_SSRFGuardedNetworkBackend"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    world
                        .call(&syncbackend, "__call__", Args::default())
                        .await?,
                    schemes_by_origin_var.clone(),
                ])
                .with("public_only", public_only.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `utils.url_safety:_SSRFGuardedNetworkBackend.connect_tcp`
fn ssrfguarded_network_backend_connect_tcp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let port = locals.take("port");
        let timeout = locals.take("timeout");
        let local_address = locals.take("local_address");
        let socket_options = locals.take("socket_options");
        let mut last_exc = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &this,
                    "_connect_ips",
                    Args::new([host.clone(), port.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ip = thing_2;
            let mut done_3 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &world.get(&this, "_backend").await?,
                            "connect_tcp",
                            Args::new([ip.clone(), port.clone()])
                                .with("timeout", timeout.clone())
                                .with("local_address", local_address.clone())
                                .with("socket_options", socket_options.clone()),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &world
                        .call(&this, "_connect_errors", Args::default())
                        .await?,
                )
                .await?
                {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        last_exc = exc.clone();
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
        return Err(raised(
            world,
            &world
                .call(
                    &this,
                    "_no_usable_ips",
                    Args::new([host.clone(), last_exc.clone()]),
                )
                .await?,
        )
        .await);
    })
}

/// `utils.url_safety:_SSRFGuardedNetworkBackend.sleep`
fn ssrfguarded_network_backend_sleep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let seconds = locals.take("seconds");
        world
            .call(
                &world.get(&this, "_backend").await?,
                "sleep",
                Args::new([seconds.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `utils.url_safety:_origin_scheme_context`
fn origin_scheme_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request = locals.take("request");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world.get(&request, "url.host").await?,
                world.get(&request, "url.port").await?,
                world.get(&request, "url.scheme").await?,
            ]),
        )
        .await?;
        let host = part_1;
        let port = part_2;
        let scheme = part_3;
        Ok(
            if world.is_true(&host).await?
                && !port.is_none()
                && (contains(
                    world,
                    &world.look_up("utils.url_safety:_HTTP_SCHEMES").await?,
                    &scheme,
                )
                .await?)
            {
                {
                    let new_4 = NewDict::default();
                    new_4.put(Val::tuple([host.clone(), port.clone()]), scheme.clone());
                    new_4.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `utils.url_safety:_origin_scope`
fn origin_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schemes_by_origin_var = locals.take("schemes_by_origin_var");
        let request = locals.take("request");
        let token = world
            .call(
                &schemes_by_origin_var,
                "set",
                Args::new([call(
                    world,
                    "utils.url_safety:_origin_scheme_context",
                    Args::new([request.clone()]),
                )
                .await?]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(&schemes_by_origin_var, "reset", Args::new([token.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `utils.url_safety:_install_ssrf_guard_on_transport`
fn install_ssrf_guard_on_transport(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transport = locals.take("transport");
        let schemes_by_origin_var = locals.shared("schemes_by_origin_var");
        let is_async = locals.take("is_async");
        let public_only = locals.take("public_only");
        let state = if !transport.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([
                    transport.clone(),
                    text("__dict__"),
                    NewDict::default().done(),
                ]),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        if transport.is_none()
            || world
                .is_true(
                    &world
                        .call(
                            &state,
                            "get",
                            Args::new([text("_hermes_ssrf_guarded"), Val::Bool(false)]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let label = if world.is_true(&is_async).await? {
            text("async httpx transport")
        } else {
            text("httpx transport")
        };
        let pool = world
            .call(&state, "get", Args::new([text("_pool")]))
            .await?;
        if pool.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([pool.clone(), text("_network_backend")]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "utils.url_safety:SSRFConnectionBlocked",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Unsupported ");
                        shown_1 += &shown(world, &label, ' ', "").await?;
                        shown_1.push_str(" cannot be made SSRF-safe");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let backend_cls = if world.is_true(&is_async).await? {
            world
                .look_up("utils.url_safety:_SSRFGuardedAsyncNetworkBackend")
                .await?
        } else {
            world
                .look_up("utils.url_safety:_SSRFGuardedNetworkBackend")
                .await?
        };
        world
            .set(
                &pool,
                "_network_backend",
                world
                    .call(
                        &backend_cls,
                        "__call__",
                        Args::new([schemes_by_origin_var.get()])
                            .with("public_only", public_only.clone()),
                    )
                    .await?,
            )
            .await?;
        let method_name = if world.is_true(&is_async).await? {
            text("handle_async_request")
        } else {
            text("handle_request")
        };
        let handle = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([transport.clone(), method_name.clone(), Val::None]),
            )
            .await?,
        );
        if handle.get().is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "utils.url_safety:SSRFConnectionBlocked",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Unsupported ");
                        shown_2 += &shown(world, &label, ' ', "").await?;
                        shown_2.push_str(" cannot be made SSRF-safe");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let guarded_async = world.closure(
            "utils.url_safety:_install_ssrf_guard_on_transport.<locals>.guarded_async",
            &["async"],
            install_ssrf_guard_on_transport_guarded_async,
            vec![Param {
                name: "request",
                kind: "",
                default: None,
            }],
            &[
                ("handle", &handle),
                ("schemes_by_origin_var", &schemes_by_origin_var),
            ],
        );
        let guarded_sync = world.closure(
            "utils.url_safety:_install_ssrf_guard_on_transport.<locals>.guarded_sync",
            &[],
            install_ssrf_guard_on_transport_guarded_sync,
            vec![Param {
                name: "request",
                kind: "",
                default: None,
            }],
            &[
                ("handle", &handle),
                ("schemes_by_origin_var", &schemes_by_origin_var),
            ],
        );
        call(
            world,
            "builtins:setattr",
            Args::new([
                transport.clone(),
                method_name.clone(),
                if world.is_true(&is_async).await? {
                    guarded_async.clone()
                } else {
                    guarded_sync.clone()
                },
            ]),
        )
        .await?;
        world
            .set(&transport, "_hermes_ssrf_guarded", Val::Bool(true))
            .await?;
        Ok(Val::None)
    })
}

/// `utils.url_safety:_install_ssrf_guard_on_transport.<locals>.guarded_async`
fn install_ssrf_guard_on_transport_guarded_async(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request = locals.take("request");
        let handle = locals.shared("handle");
        let schemes_by_origin_var = locals.shared("schemes_by_origin_var");
        let scope_1 = call(
            world,
            "utils.url_safety:_origin_scope",
            Args::new([schemes_by_origin_var.get(), request.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .wait(
                        world
                            .call(&handle.get(), "__call__", Args::new([request.clone()]))
                            .await?,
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

/// `utils.url_safety:_install_ssrf_guard_on_transport.<locals>.guarded_sync`
fn install_ssrf_guard_on_transport_guarded_sync(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request = locals.take("request");
        let handle = locals.shared("handle");
        let schemes_by_origin_var = locals.shared("schemes_by_origin_var");
        let scope_1 = call(
            world,
            "utils.url_safety:_origin_scope",
            Args::new([schemes_by_origin_var.get(), request.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&handle.get(), "__call__", Args::new([request.clone()]))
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

/// `utils.url_safety:_install_ssrf_guard_on_client`
fn install_ssrf_guard_on_client(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client = locals.take("client");
        let is_async = locals.take("is_async");
        let public_only = locals.take("public_only");
        let contextvars = world.look_up("contextvars").await?;
        let var_name = if world.is_true(&is_async).await? {
            text("hermes_ssrf_async_origin_schemes")
        } else {
            text("hermes_ssrf_origin_schemes")
        };
        call(
            world,
            "utils.url_safety:_install_ssrf_guard_on_transport",
            Args::new([
                world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                client.clone(),
                                text("__dict__"),
                                NewDict::default().done(),
                            ]),
                        )
                        .await?,
                        "get",
                        Args::new([text("_transport")]),
                    )
                    .await?,
                world
                    .call(&contextvars, "ContextVar", Args::new([var_name.clone()]))
                    .await?,
            ])
            .with("is_async", is_async.clone())
            .with("public_only", public_only.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `utils.url_safety:_with_default_user_agent`
fn with_default_user_agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let httpx = world.look_up("httpx").await?;
        let headers = world
            .call(
                &httpx,
                "Headers",
                Args::new([world
                    .call(&kwargs, "get", Args::new([text("headers")]))
                    .await?]),
            )
            .await?;
        world
            .call(
                &headers,
                "setdefault",
                Args::new([
                    text("User-Agent"),
                    world.look_up("utils.url_safety:DEFAULT_USER_AGENT").await?,
                ]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.all(&kwargs, world).await?;
            new_1.put(text("headers"), headers.clone());
            new_1.done()
        })
    })
}

/// `utils.url_safety:create_ssrf_safe_async_client`
fn create_ssrf_safe_async_client(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let httpx = world.look_up("httpx").await?;
        let client = world
            .call(
                &httpx,
                "AsyncClient",
                Args::default()
                    .all_named(
                        &call(
                            world,
                            "utils.url_safety:_with_default_user_agent",
                            Args::new([kwargs.clone()]),
                        )
                        .await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        call(
            world,
            "utils.url_safety:_install_ssrf_guard_on_client",
            Args::new([client.clone()]).with("is_async", Val::Bool(true)),
        )
        .await?;
        Ok(client.clone())
    })
}

/// `utils.url_safety:create_ssrf_safe_client`
fn create_ssrf_safe_client(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let public_only = locals.take("public_only");
        let kwargs = locals.take("kwargs");
        let httpx = world.look_up("httpx").await?;
        let client = world
            .call(
                &httpx,
                "Client",
                Args::default()
                    .all_named(
                        &call(
                            world,
                            "utils.url_safety:_with_default_user_agent",
                            Args::new([kwargs.clone()]),
                        )
                        .await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        call(
            world,
            "utils.url_safety:_install_ssrf_guard_on_client",
            Args::new([client.clone()]).with("public_only", public_only.clone()),
        )
        .await?;
        Ok(client.clone())
    })
}

/// `utils.url_safety:redirect_target_from_response`
fn redirect_target_from_response(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let response = locals.take("response");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([response.clone(), text("is_redirect"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let location = world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([response.clone(), text("headers"), NewDict::default().done()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("location")]),
            )
            .await?;
        if world.is_true(&location).await? {
            return call(
                world,
                "utils.url_safety:urljoin",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([response.clone(), text("url"), text("")]),
                        )
                        .await?]),
                    )
                    .await?,
                    call(world, "builtins:str", Args::new([location.clone()])).await?,
                ]),
            )
            .await;
        }
        let next_request = call(
            world,
            "builtins:getattr",
            Args::new([response.clone(), text("next_request"), Val::None]),
        )
        .await?;
        Ok(if world.is_true(&next_request).await? {
            call(
                world,
                "builtins:str",
                Args::new([world.get(&next_request, "url").await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("utils.url_safety:_proxy_is_configured", proxy_is_configured),
    code!(
        "utils.url_safety:_global_allow_private_urls",
        global_allow_private_urls
    ),
    code!(
        "utils.url_safety:_resolve_allow_private_urls",
        resolve_allow_private_urls
    ),
    code!(
        "utils.url_safety:_managed_allow_private_urls",
        managed_allow_private_urls
    ),
    code!("utils.url_safety:_policy_config", policy_config),
    code!(
        "utils.url_safety:_resolve_fake_ip_ranges",
        resolve_fake_ip_ranges
    ),
    code!(
        "utils.url_safety:_global_fake_ip_ranges",
        global_fake_ip_ranges
    ),
    code!("utils.url_safety:_normalize_hostname", normalize_hostname),
    code!("utils.url_safety:_url_hostname", url_hostname),
    code!("utils.url_safety:_authority_ambiguity", authority_ambiguity),
    code!("utils.url_safety:_parse_ip", parse_ip),
    code!("utils.url_safety:_iter_resolved_ips", iter_resolved_ips),
    code!("utils.url_safety:_getaddrinfo", getaddrinfo),
    code!("utils.url_safety:_embedded_ipv4", embedded_ipv4),
    code!("utils.url_safety:_rfc6052_ipv4", rfc6052_ipv4),
    code!("utils.url_safety:_floor_ipv4_readings", floor_ipv4_readings),
    code!(
        "utils.url_safety:_is_always_blocked_ip",
        is_always_blocked_ip
    ),
    code!("utils.url_safety:_is_declared_fake_ip", is_declared_fake_ip),
    code!("utils.url_safety:_is_blocked_ip", is_blocked_ip),
    code!(
        "utils.url_safety:is_always_blocked_url",
        is_always_blocked_url
    ),
    code!(
        "utils.url_safety:_allows_private_ip_resolution",
        allows_private_ip_resolution
    ),
    code!(
        "utils.url_safety:_resolved_ip_block_reason",
        resolved_ip_block_reason
    ),
    code!("utils.url_safety:is_safe_url", is_safe_url),
    code!("utils.url_safety:async_is_safe_url", async_is_safe_url),
    code!(
        "utils.url_safety:_resolved_http_connect_ips",
        resolved_http_connect_ips
    ),
    code!(
        "utils.url_safety:_SSRFGuardedBackendBase.__init__",
        ssrfguarded_backend_base_init
    ),
    code!(
        "utils.url_safety:_SSRFGuardedBackendBase._connect_ips",
        ssrfguarded_backend_base_connect_ips
    ),
    code!(
        "utils.url_safety:_SSRFGuardedBackendBase._connect_errors",
        ssrfguarded_backend_base_connect_errors
    ),
    code!(
        "utils.url_safety:_SSRFGuardedBackendBase._no_usable_ips",
        ssrfguarded_backend_base_no_usable_ips
    ),
    code!(
        "utils.url_safety:_SSRFGuardedBackendBase.connect_unix_socket",
        ssrfguarded_backend_base_connect_unix_socket
    ),
    code!(
        "utils.url_safety:_SSRFGuardedAsyncNetworkBackend.__init__",
        ssrfguarded_async_network_backend_init
    ),
    code!(
        "utils.url_safety:_SSRFGuardedAsyncNetworkBackend.connect_tcp",
        ssrfguarded_async_network_backend_connect_tcp
    ),
    code!(
        "utils.url_safety:_SSRFGuardedAsyncNetworkBackend.connect_unix_socket",
        ssrfguarded_async_network_backend_connect_unix_socket
    ),
    code!(
        "utils.url_safety:_SSRFGuardedAsyncNetworkBackend.sleep",
        ssrfguarded_async_network_backend_sleep
    ),
    code!(
        "utils.url_safety:_SSRFGuardedNetworkBackend.__init__",
        ssrfguarded_network_backend_init
    ),
    code!(
        "utils.url_safety:_SSRFGuardedNetworkBackend.connect_tcp",
        ssrfguarded_network_backend_connect_tcp
    ),
    code!(
        "utils.url_safety:_SSRFGuardedNetworkBackend.sleep",
        ssrfguarded_network_backend_sleep
    ),
    code!(
        "utils.url_safety:_origin_scheme_context",
        origin_scheme_context
    ),
    code!("utils.url_safety:_origin_scope", origin_scope),
    code!(
        "utils.url_safety:_install_ssrf_guard_on_transport",
        install_ssrf_guard_on_transport
    ),
    code!(
        "utils.url_safety:_install_ssrf_guard_on_client",
        install_ssrf_guard_on_client
    ),
    code!(
        "utils.url_safety:_with_default_user_agent",
        with_default_user_agent
    ),
    code!(
        "utils.url_safety:create_ssrf_safe_async_client",
        create_ssrf_safe_async_client
    ),
    code!(
        "utils.url_safety:create_ssrf_safe_client",
        create_ssrf_safe_client
    ),
    code!(
        "utils.url_safety:redirect_target_from_response",
        redirect_target_from_response
    ),
];
