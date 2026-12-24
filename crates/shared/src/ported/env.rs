//! `utils.env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.env:_env_number`
fn env_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let default = locals.take("default");
        let cast = locals.take("cast");
        let raw = world
            .call(
                &call(world, "os:getenv", Args::new([key.clone(), text("")])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(if world.is_true(&raw).await? {
                world
                    .call(&cast, "__call__", Args::new([raw.clone()]))
                    .await?
            } else {
                default.clone()
            }));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `utils.env:env_float`
fn env_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let default = locals.take("default");
        call(
            world,
            "utils.env:_env_number",
            Args::new([key.clone(), default.clone(), world.name("builtins:float")?]),
        )
        .await
    })
}

/// `utils.env:normalize_proxy_url`
fn normalize_proxy_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proxy_url = locals.take("proxy_url");
        let candidate = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = proxy_url.clone();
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
        if world
            .is_true(
                &world
                    .call(
                        &world.call(&candidate, "lower", Args::default()).await?,
                        "startswith",
                        Args::new([text("socks://")]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("socks5://");
                shown_2 += &shown(
                    world,
                    &item(
                        world,
                        &candidate,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([text("socks://")])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
        }
        if world.is_true(&candidate).await? && (!contains(world, &candidate, &text("://")).await?) {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("http://");
                shown_3 += &shown(world, &candidate, ' ', "").await?;
                Val::from(shown_3)
            });
        }
        Ok({
            let first_4 = candidate.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                Val::None
            }
        })
    })
}

/// `utils.env:_bare_ipv6_literal`
fn bare_ipv6_literal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let ipaddress = world.look_up("ipaddress").await?;
        let candidate = world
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
            .await?;
        let m = {
            let first_2 = call(
                world,
                "re:fullmatch",
                Args::new([text("\\[([0-9A-Fa-f:.]+)\\](?:[/:].*)?"), candidate.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "re:fullmatch",
                    Args::new([text("([0-9A-Fa-f:.]+)/\\d+"), candidate.clone()]),
                )
                .await?
            }
        };
        if !world.is_true(&m).await? {
            return Ok(Val::None);
        }
        let mut ip = Val::None;
        let mut done_3 = block(async {
            ip = world
                .call(
                    &ipaddress,
                    "ip_address",
                    Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if equal(world, &world.get(&ip, "version").await?, &Val::Int(6)).await? {
                world.call(&m, "group", Args::new([Val::Int(1)])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `utils.env:sanitize_no_proxy_entries`
fn sanitize_no_proxy_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let no_proxy_value = locals.take("no_proxy_value");
        let raw = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = no_proxy_value.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let entries = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "re:split",
                    Args::new([
                        text("[\\s,]+"),
                        world.call(&raw, "strip", Args::default()).await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let part = thing_4;
                if !world.is_true(&part).await? {
                    continue;
                }
                all_2.push(part.clone());
            }
            all_2
        });
        if !world.is_true(&entries).await? || (contains(world, &entries, &text("*")).await?) {
            return Ok(raw.clone());
        }
        let rewritten = list(vec![]);
        let mut each_5 = Each::of(world, &entries).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let entry = thing_6;
            let bare = call(
                world,
                "utils.env:_bare_ipv6_literal",
                Args::new([entry.clone()]),
            )
            .await?;
            if bare.is_none() {
                world
                    .call(&rewritten, "append", Args::new([entry.clone()]))
                    .await?;
            } else if !contains(world, &rewritten, &bare).await? {
                world
                    .call(&rewritten, "append", Args::new([bare.clone()]))
                    .await?;
            }
        }
        if equal(world, &rewritten, &entries).await? {
            return Ok(raw.clone());
        }
        world
            .call(&text(","), "join", Args::new([rewritten.clone()]))
            .await
    })
}

/// `utils.env:normalize_proxy_env_vars`
fn normalize_proxy_env_vars(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut key = Val::None;
        let mut value = Val::None;
        let mut each_1 =
            Each::of(world, &world.look_up("utils.env:_PROXY_ENV_KEYS").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            key = thing_2;
            value = call(world, "os:getenv", Args::new([key.clone(), text("")])).await?;
            let normalized = call(
                world,
                "utils.env:normalize_proxy_url",
                Args::new([value.clone()]),
            )
            .await?;
            if world.is_true(&normalized).await? && (!equal(world, &normalized, &value).await?) {
                let new_3 = normalized.clone();
                put_item(world, &world.look_up("os:environ").await?, &key, new_3).await?;
            }
        }
        let mut sanitized = Val::None;
        let mut each_4 =
            Each::of(world, &world.look_up("utils.env:_NO_PROXY_ENV_KEYS").await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            key = thing_5;
            value = call(world, "os:getenv", Args::new([key.clone()])).await?;
            if world.is_true(&value).await? {
                sanitized = call(
                    world,
                    "utils.env:sanitize_no_proxy_entries",
                    Args::new([value.clone()]),
                )
                .await?;
                if !equal(world, &sanitized, &value).await? {
                    let new_6 = sanitized.clone();
                    put_item(world, &world.look_up("os:environ").await?, &key, new_6).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("utils.env:_env_number", env_number),
    code!("utils.env:env_float", env_float),
    code!("utils.env:normalize_proxy_url", normalize_proxy_url),
    code!("utils.env:_bare_ipv6_literal", bare_ipv6_literal),
    code!(
        "utils.env:sanitize_no_proxy_entries",
        sanitize_no_proxy_entries
    ),
    code!(
        "utils.env:normalize_proxy_env_vars",
        normalize_proxy_env_vars
    ),
];
