//! `utils.urls` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.urls:_parse_base_url`
fn parse_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let raw = world
            .call(
                &{
                    let first_1 = base_url.clone();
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
        Ok(if world.is_true(&raw).await? {
            call(
                world,
                "utils.urls:urlparse",
                Args::new([if contains(world, &raw, &text("://")).await? {
                    raw.clone()
                } else {
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("//");
                        shown_2 += &shown(world, &raw, ' ', "").await?;
                        Val::from(shown_2)
                    }
                }]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `utils.urls:_hostname_of`
fn hostname_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parsed = locals.take("parsed");
        Ok(if world.is_true(&parsed).await? {
            world
                .call(
                    &world
                        .call(
                            &{
                                let first_1 = world.get(&parsed, "hostname").await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "rstrip",
                    Args::new([text(".")]),
                )
                .await?
        } else {
            text("")
        })
    })
}

/// `utils.urls:base_url_hostname`
fn base_url_hostname(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        call(
            world,
            "utils.urls:_hostname_of",
            Args::new([call(
                world,
                "utils.urls:_parse_base_url",
                Args::new([base_url.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `utils.urls:base_url_path`
fn base_url_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let parsed = call(
            world,
            "utils.urls:_parse_base_url",
            Args::new([base_url.clone()]),
        )
        .await?;
        world
            .call(
                &world
                    .call(
                        &if world.is_true(&parsed).await? {
                            world.get(&parsed, "path").await?
                        } else {
                            text("")
                        },
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "rstrip",
                Args::new([text("/")]),
            )
            .await
    })
}

/// `utils.urls:base_url_origin`
fn base_url_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let parsed = call(
            world,
            "utils.urls:_parse_base_url",
            Args::new([base_url.clone()]),
        )
        .await?;
        let hostname = call(
            world,
            "utils.urls:_hostname_of",
            Args::new([parsed.clone()]),
        )
        .await?;
        if !world.is_true(&hostname).await? {
            return Ok(Val::tuple([text(""), text(""), Val::Int(0)]));
        }
        let scheme = world
            .call(
                &{
                    let first_1 = world.get(&parsed, "scheme").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "lower",
                Args::default(),
            )
            .await?;
        let mut port = Val::None;
        let mut done_2 = block(async {
            port = world.get(&parsed, "port").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::tuple([text(""), text(""), Val::Int(0)])));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            scheme.clone(),
            hostname.clone(),
            if port.is_none() {
                world
                    .call(
                        &{
                            let new_4 = NewDict::default();
                            new_4.put(text("https"), Val::Int(443));
                            new_4.put(text("http"), Val::Int(80));
                            new_4.done()
                        },
                        "get",
                        Args::new([scheme.clone(), Val::Int(0)]),
                    )
                    .await?
            } else {
                port.clone()
            },
        ]))
    })
}

/// `utils.urls:same_base_url_origin`
fn same_base_url_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        let origin = call(world, "utils.urls:base_url_origin", Args::new([a.clone()])).await?;
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([item(world, &origin, &Val::Int(1)).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &origin,
                        &call(world, "utils.urls:base_url_origin", Args::new([b.clone()])).await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `utils.urls:base_url_host_matches`
fn base_url_host_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let mut domain = locals.take("domain");
        let hostname = call(
            world,
            "utils.urls:base_url_hostname",
            Args::new([base_url.clone()]),
        )
        .await?;
        domain = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_1 = domain.clone();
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
            .await?;
        Ok({
            let first_3 = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_4 = hostname.clone();
                    if world.is_true(&first_4).await? {
                        domain.clone()
                    } else {
                        first_4
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(equal(world, &hostname, &domain).await?);
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        world
                            .call(
                                &hostname,
                                "endswith",
                                Args::new([op(world, Op::Add, &text("."), &domain).await?]),
                            )
                            .await?
                    }
                }
            } else {
                first_3
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("utils.urls:_parse_base_url", parse_base_url),
    code!("utils.urls:_hostname_of", hostname_of),
    code!("utils.urls:base_url_hostname", base_url_hostname),
    code!("utils.urls:base_url_path", base_url_path),
    code!("utils.urls:base_url_origin", base_url_origin),
    code!("utils.urls:same_base_url_origin", same_base_url_origin),
    code!("utils.urls:base_url_host_matches", base_url_host_matches),
];
