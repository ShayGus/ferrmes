//! `agent.proxy_bypass` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.proxy_bypass:first_proxy_env_value`
fn first_proxy_env_value(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut v = Val::None;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world.look_up("agent.proxy_bypass:PROXY_ENV_KEYS").await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                if !(world
                    .is_true(&{
                        v = world
                            .call(
                                &{
                                    let first_5 =
                                        call(world, "os:environ.get", Args::new([k.clone()]))
                                            .await?;
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?;
                        v.clone()
                    })
                    .await?)
                {
                    continue;
                }
                found_1 = Some(v.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text(""),
            }
        })
    })
}

/// `agent.proxy_bypass:split_host_port`
fn split_host_port(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let raw = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = value.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return Ok(Val::tuple([text(""), Val::None]));
        }
        let mut host = Val::None;
        let mut port = Val::None;
        if (contains(world, &raw, &text("://")).await?)
            || world
                .is_true(
                    &world
                        .call(&raw, "startswith", Args::new([text("//")]))
                        .await?,
                )
                .await?
        {
            let parsed = call(
                world,
                "agent.proxy_bypass:urlsplit",
                Args::new([raw.clone()]),
            )
            .await?;
            host = {
                let first_2 = world.get(&parsed, "hostname").await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            };
            let mut done_3 = block(async {
                port = world.get(&parsed, "port").await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        port = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else if world
            .is_true(
                &world
                    .call(&raw, "startswith", Args::new([text("[")]))
                    .await?,
            )
            .await?
            && (contains(world, &raw, &text("]")).await?)
        {
            let [part_5, part_6, part_7] = unpack(
                world,
                &world
                    .call(
                        &item(
                            world,
                            &raw,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?,
                        "partition",
                        Args::new([text("]")]),
                    )
                    .await?,
            )
            .await?;
            host = part_5;
            let _unused = part_6;
            let rest = part_7;
            port = if world
                .is_true(
                    &world
                        .call(&rest, "startswith", Args::new([text(":")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &item(
                                    world,
                                    &rest,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?,
                                "isdigit",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &rest,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?
            } else {
                Val::None
            };
        } else if (equal(
            world,
            &world.call(&raw, "count", Args::new([text(":")])).await?,
            &Val::Int(1),
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(&raw, "rpartition", Args::new([text(":")]))
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?,
                            "isdigit",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            let [part_8, part_9, part_10] = unpack(
                world,
                &world
                    .call(&raw, "rpartition", Args::new([text(":")]))
                    .await?,
            )
            .await?;
            host = part_8;
            let _unused = part_9;
            let port_s = part_10;
            port = call(world, "builtins:int", Args::new([port_s.clone()])).await?;
        } else {
            let [part_11, part_12] = unpack(
                world,
                &Val::tuple([
                    world.call(&raw, "strip", Args::new([text("[]")])).await?,
                    Val::None,
                ]),
            )
            .await?;
            host = part_11;
            port = part_12;
        }
        Ok(Val::tuple([
            world
                .call(
                    &world.call(&host, "lower", Args::default()).await?,
                    "rstrip",
                    Args::new([text(".")]),
                )
                .await?,
            port.clone(),
        ]))
    })
}

/// `agent.proxy_bypass:no_proxy_entries`
fn no_proxy_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut no_proxy_value = locals.take("no_proxy_value");
        if no_proxy_value.is_none() {
            no_proxy_value = world
                .call(
                    &text(","),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 =
                            Each::of(world, &Val::tuple([text("NO_PROXY"), text("no_proxy")]))
                                .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let key = thing_3;
                            all_1.push(
                                call(world, "os:environ.get", Args::new([key.clone(), text("")]))
                                    .await?,
                            );
                        }
                        all_1
                    })]),
                )
                .await?;
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "re:split",
                    Args::new([
                        text("[\\s,]+"),
                        world
                            .call(&no_proxy_value, "strip", Args::default())
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let part = thing_6;
                if !world.is_true(&part).await? {
                    continue;
                }
                all_4.push(part.clone());
            }
            all_4
        }))
    })
}

/// `agent.proxy_bypass:is_loopback_host`
fn is_loopback_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut host = locals.take("host");
        host = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = host.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "strip",
                Args::new([text("[]")]),
            )
            .await?;
        let ip = call(
            world,
            "agent.proxy_bypass:_ip_or_none",
            Args::new([host.clone()]),
        )
        .await?;
        Ok({
            let first_3 = Val::Bool(equal(world, &host, &text("localhost")).await?);
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = Val::Bool(!ip.is_none());
                    if world.is_true(&first_2).await? {
                        world.get(&ip, "is_loopback").await?
                    } else {
                        first_2
                    }
                }
            }
        })
    })
}

/// `agent.proxy_bypass:loopback_connect_kwargs`
fn loopback_connect_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "agent.proxy_bypass:is_loopback_host",
                        Args::new([item(
                            world,
                            &call(
                                world,
                                "agent.proxy_bypass:split_host_port",
                                Args::new([url.clone()]),
                            )
                            .await?,
                            &Val::Int(0),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?
            {
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("proxy"), Val::None);
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `agent.proxy_bypass:loopback_request_kwargs`
fn loopback_request_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "agent.proxy_bypass:is_loopback_host",
                        Args::new([item(
                            world,
                            &call(
                                world,
                                "agent.proxy_bypass:split_host_port",
                                Args::new([url.clone()]),
                            )
                            .await?,
                            &Val::Int(0),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?
            {
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("proxies"), {
                        let new_2 = NewDict::default();
                        new_2.put(text("http"), Val::None);
                        new_2.put(text("https"), Val::None);
                        new_2.done()
                    });
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `agent.proxy_bypass:add_loopback_no_proxy`
fn add_loopback_no_proxy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        if {
            let mut found_1 = false;
            let mut each_3 =
                Each::of(world, &Val::tuple([text("NO_PROXY"), text("no_proxy")])).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let key_2 = thing_4;
                if (contains(
                    world,
                    &call(
                        world,
                        "agent.proxy_bypass:no_proxy_entries",
                        Args::new([{
                            let first_5 =
                                world.call(&env, "get", Args::new([key_2.clone()])).await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    &text("*"),
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(env.clone());
        }
        let mut each_6 = Each::of(world, &Val::tuple([text("NO_PROXY"), text("no_proxy")])).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let key = thing_7;
            let entries = call(
                world,
                "agent.proxy_bypass:no_proxy_entries",
                Args::new([{
                    let first_8 = world.call(&env, "get", Args::new([key.clone()])).await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            let missing = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(
                    world,
                    &world.look_up("agent.proxy_bypass:LOOPBACK_HOSTS").await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let host = thing_11;
                    if !(!contains(world, &entries, &host).await?) {
                        continue;
                    }
                    all_9.push(host.clone());
                }
                all_9
            });
            if world.is_true(&missing).await? {
                put_item(
                    world,
                    &env,
                    &key,
                    world
                        .call(
                            &text(","),
                            "join",
                            Args::new([op(world, Op::Add, &entries, &missing).await?]),
                        )
                        .await?,
                )
                .await?;
            }
        }
        Ok(env.clone())
    })
}

/// `agent.proxy_bypass:_ip_or_none`
fn ip_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let parse = locals.take("parse");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&parse, "__call__", Args::new([value.clone()]))
                    .await?,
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

/// `agent.proxy_bypass:no_proxy_entry_matches`
fn no_proxy_entry_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let host = locals.take("host");
        let port = locals.take("port");
        let token = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = entry.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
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
        if !world.is_true(&token).await? {
            return Ok(Val::Bool(false));
        }
        if equal(world, &token, &text("*")).await? {
            return Ok(Val::Bool(true));
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "agent.proxy_bypass:split_host_port",
                Args::new([token.clone()]),
            )
            .await?,
        )
        .await?;
        let token_host = part_2;
        let token_port = part_3;
        if !world.is_true(&token_host).await?
            || (!token_port.is_none()
                && (port.is_none() || (!equal(world, &token_port, &port).await?)))
        {
            return Ok(Val::Bool(false));
        }
        let host_ip = call(
            world,
            "agent.proxy_bypass:_ip_or_none",
            Args::new([host.clone()]),
        )
        .await?;
        let network = call(
            world,
            "agent.proxy_bypass:_ip_or_none",
            Args::new([
                token_host.clone(),
                world.closure(
                    "agent.proxy_bypass:no_proxy_entry_matches.<locals>.<lambda>",
                    &[],
                    no_proxy_entry_matches_lambda,
                    vec![Param {
                        name: "v",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ]),
        )
        .await?;
        if !network.is_none() {
            return Ok(Val::Bool(
                !host_ip.is_none() && (contains(world, &network, &host_ip).await?),
            ));
        }
        let suffix = world
            .call(
                &world
                    .call(&token_host, "removeprefix", Args::new([text("*")]))
                    .await?,
                "removeprefix",
                Args::new([text(".")]),
            )
            .await?;
        Ok({
            let first_5 = Val::Bool(equal(world, &host, &suffix).await?);
            if world.is_true(&first_5).await? {
                first_5
            } else {
                world
                    .call(
                        &host,
                        "endswith",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str(".");
                            shown_4 += &shown(world, &suffix, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?
            }
        })
    })
}

/// `agent.proxy_bypass:no_proxy_entry_matches.<locals>.<lambda>`
fn no_proxy_entry_matches_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(call(
            world,
            "ipaddress:ip_network",
            Args::new([v.clone()]).with("strict", Val::Bool(false)),
        )
        .await?)
    })
}

/// `agent.proxy_bypass:should_bypass_proxy`
fn should_bypass_proxy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_hosts = locals.take("target_hosts");
        let no_proxy_value = locals.take("no_proxy_value");
        let entries = call(
            world,
            "agent.proxy_bypass:no_proxy_entries",
            Args::new([no_proxy_value.clone()]),
        )
        .await?;
        if !world.is_true(&entries).await? || !world.is_true(&target_hosts).await? {
            return Ok(Val::Bool(false));
        }
        let candidates = if world
            .is_instance(&target_hosts, &world.name("builtins:str")?)
            .await?
        {
            list(vec![target_hosts.clone()])
        } else {
            call(world, "builtins:list", Args::new([target_hosts.clone()])).await?
        };
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:map",
                    Args::new([
                        world.look_up("agent.proxy_bypass:split_host_port").await?,
                        call(
                            world,
                            "builtins:map",
                            Args::new([world.name("builtins:str")?, candidates.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let host = part_5;
                let port = part_6;
                if (world.is_true(&host).await? && {
                    let mut found_7 = false;
                    let mut each_9 = Each::of(world, &entries).await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let entry = thing_10;
                        if (world
                            .is_true(
                                &call(
                                    world,
                                    "agent.proxy_bypass:no_proxy_entry_matches",
                                    Args::new([entry.clone(), host.clone(), port.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            found_7 = true;
                            break 'search_8;
                        }
                    }
                    found_7
                }) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.proxy_bypass:first_proxy_env_value",
        first_proxy_env_value
    ),
    code!("agent.proxy_bypass:split_host_port", split_host_port),
    code!("agent.proxy_bypass:no_proxy_entries", no_proxy_entries),
    code!("agent.proxy_bypass:is_loopback_host", is_loopback_host),
    code!(
        "agent.proxy_bypass:loopback_connect_kwargs",
        loopback_connect_kwargs
    ),
    code!(
        "agent.proxy_bypass:loopback_request_kwargs",
        loopback_request_kwargs
    ),
    code!(
        "agent.proxy_bypass:add_loopback_no_proxy",
        add_loopback_no_proxy
    ),
    code!("agent.proxy_bypass:_ip_or_none", ip_or_none),
    code!(
        "agent.proxy_bypass:no_proxy_entry_matches",
        no_proxy_entry_matches
    ),
    code!(
        "agent.proxy_bypass:should_bypass_proxy",
        should_bypass_proxy
    ),
];
