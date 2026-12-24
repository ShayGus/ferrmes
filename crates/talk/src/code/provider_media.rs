//! `agent.provider_media` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.provider_media:cache_dir`
fn cache_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let path = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                &text("cache"),
            )
            .await?,
            &kind,
        )
        .await?;
        world
            .call(
                &path,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        Ok(path.clone())
    })
}

/// `agent.provider_media:cache_path`
fn cache_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let prefix = locals.take("prefix");
        let extension = locals.take("extension");
        let ts = world
            .call(
                &call(world, "datetime:datetime.now", Args::default()).await?,
                "strftime",
                Args::new([text("%Y%m%d_%H%M%S")]),
            )
            .await?;
        let short = item(
            world,
            &world
                .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                .await?,
            &slice(world, Val::None, Val::Int(8), Val::None).await?,
        )
        .await?;
        op(
            world,
            Op::Div,
            &call(
                world,
                "agent.provider_media:cache_dir",
                Args::new([kind.clone()]),
            )
            .await?,
            &{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &prefix, ' ', "").await?;
                shown_1.push_str("_");
                shown_1 += &shown(world, &ts, ' ', "").await?;
                shown_1.push_str("_");
                shown_1 += &shown(world, &short, ' ', "").await?;
                shown_1.push_str(".");
                shown_1 += &shown(world, &extension, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `agent.provider_media:save_bytes`
fn save_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let raw = locals.take("raw");
        let prefix = locals.take("prefix");
        let extension = locals.take("extension");
        let path = call(
            world,
            "agent.provider_media:cache_path",
            Args::new([kind.clone(), prefix.clone(), extension.clone()]),
        )
        .await?;
        world
            .call(&path, "write_bytes", Args::new([raw.clone()]))
            .await?;
        Ok(path.clone())
    })
}

/// `agent.provider_media:save_b64`
fn save_b64(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let b64_data = locals.take("b64_data");
        let prefix = locals.take("prefix");
        let extension = locals.take("extension");
        call(
            world,
            "agent.provider_media:save_bytes",
            Args::new([
                kind.clone(),
                call(world, "base64:b64decode", Args::new([b64_data.clone()])).await?,
            ])
            .with("prefix", prefix.clone())
            .with("extension", extension.clone()),
        )
        .await
    })
}

/// `agent.provider_media:save_url`
fn save_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let url = locals.take("url");
        let prefix = locals.take("prefix");
        let timeout = locals.take("timeout");
        let max_bytes = locals.take("max_bytes");
        let chunk_size = locals.take("chunk_size");
        let content_types = locals.take("content_types");
        let url_extensions = locals.take("url_extensions");
        let default_extension = locals.take("default_extension");
        let label = locals.take("label");
        let empty_error = locals.take("empty_error");
        let headers = locals.take("headers");
        let require_known_content_type = locals.take("require_known_content_type");
        let trusted_origin = locals.take("trusted_origin");
        let httpx = world.look_up("httpx").await?;
        let create_ssrf_safe_client = world
            .look_up("utils.url_safety:create_ssrf_safe_client")
            .await?;
        let is_always_blocked_url = world
            .look_up("utils.url_safety:is_always_blocked_url")
            .await?;
        let is_safe_url = world.look_up("utils.url_safety:is_safe_url").await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([url.clone(), headers.clone(), trusted_origin.clone()]),
        )
        .await?;
        let mut current_url = part_1;
        let mut hop_headers = part_2;
        let mut trusted_hop = part_3;
        let mut client = Val::None;
        let mut response = Val::None;
        let mut location = Val::None;
        let mut content_type = Val::None;
        let mut extension = Val::None;
        let mut url_path = Val::None;
        let mut path = Val::None;
        let mut bytes_written = Val::None;
        let mut fh = Val::None;
        let mut chunk = Val::None;
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .look_up("agent.provider_media:_MAX_SAVE_URL_REDIRECTS")
                        .await?,
                    &Val::Int(1),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let _unused = thing_5;
            if world.is_true(&trusted_hop).await? {
                if world
                    .is_true(
                        &world
                            .call(
                                &is_always_blocked_url,
                                "__call__",
                                Args::new([current_url.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6 += &shown(world, &label, ' ', "").await?;
                                shown_6.push_str(" URL targets an always-blocked address: ");
                                shown_6 += &shown(world, &current_url, ' ', "").await?;
                                Val::from(shown_6)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                client = world
                    .call(
                        &httpx,
                        "Client",
                        Args::default()
                            .with("timeout", timeout.clone())
                            .with("follow_redirects", Val::Bool(false)),
                    )
                    .await?;
            } else {
                if !(world
                    .is_true(
                        &world
                            .call(&is_safe_url, "__call__", Args::new([current_url.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7 += &shown(world, &label, ' ', "").await?;
                                shown_7.push_str(" URL failed the SSRF safety check: ");
                                shown_7 += &shown(world, &current_url, ' ', "").await?;
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                client = world
                    .call(
                        &create_ssrf_safe_client,
                        "__call__",
                        Args::default()
                            .with("timeout", timeout.clone())
                            .with("follow_redirects", Val::Bool(false)),
                    )
                    .await?;
            }
            let scope_8 = client.clone();
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                let scope_10 = world
                    .call(
                        &client,
                        "stream",
                        Args::new([text("GET"), current_url.clone()])
                            .with("headers", hop_headers.clone()),
                    )
                    .await?;
                let entered_12 = enter(world, &scope_10).await?;
                let done_11 = block(async {
                    response = entered_12;
                    if contains(
                        world,
                        &world
                            .look_up("agent.provider_media:_REDIRECT_STATUS_CODES")
                            .await?,
                        &world.get(&response, "status_code").await?,
                    )
                    .await?
                    {
                        location = world
                            .call(
                                &world.get(&response, "headers").await?,
                                "get",
                                Args::new([text("location")]),
                            )
                            .await?;
                        if !world.is_true(&location).await? {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "builtins:ValueError",
                                    Args::new([{
                                        let mut shown_13 = String::new();
                                        shown_13 += &shown(world, &label, ' ', "").await?;
                                        shown_13
                                            .push_str(" download redirected without a Location: ");
                                        shown_13 += &shown(world, &current_url, ' ', "").await?;
                                        Val::from(shown_13)
                                    }]),
                                )
                                .await?,
                            )
                            .await);
                        }
                        let [part_14, part_15, part_16] = unpack(
                            world,
                            &Val::tuple([
                                call(
                                    world,
                                    "agent.provider_media:urljoin",
                                    Args::new([current_url.clone(), location.clone()]),
                                )
                                .await?,
                                Val::None,
                                Val::Bool(false),
                            ]),
                        )
                        .await?;
                        current_url = part_14;
                        hop_headers = part_15;
                        trusted_hop = part_16;
                        return Ok(Flow::Continue);
                    }
                    if !(world
                        .is_true(&world.get(&response, "is_success").await?)
                        .await?)
                    {
                        world.call(&response, "read", Args::default()).await?;
                        world
                            .call(&response, "raise_for_status", Args::default())
                            .await?;
                    }
                    content_type = world
                        .call(
                            &world
                                .call(
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &{
                                                    let first_17 = world
                                                        .call(
                                                            &world
                                                                .get(&response, "headers")
                                                                .await?,
                                                            "get",
                                                            Args::new([text("Content-Type")]),
                                                        )
                                                        .await?;
                                                    if world.is_true(&first_17).await? {
                                                        first_17
                                                    } else {
                                                        text("")
                                                    }
                                                },
                                                "split",
                                                Args::new([text(";"), Val::Int(1)]),
                                            )
                                            .await?,
                                        &Val::Int(0),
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
                    extension = world
                        .call(&content_types, "get", Args::new([content_type.clone()]))
                        .await?;
                    if world.is_true(&require_known_content_type).await? && extension.is_none() {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([{
                                    let mut shown_18 = String::new();
                                    shown_18 += &shown(world, &label, ' ', "").await?;
                                    shown_18
                                        .push_str(" download returned unexpected Content-Type ");
                                    shown_18 += &shown(
                                        world,
                                        &{
                                            let first_19 = content_type.clone();
                                            if world.is_true(&first_19).await? {
                                                first_19
                                            } else {
                                                text("(missing)")
                                            }
                                        },
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_18)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    if extension.is_none() {
                        url_path = world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &current_url,
                                            "split",
                                            Args::new([text("?"), Val::Int(1)]),
                                        )
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?;
                        extension = {
                            let mut found_20 = None;
                            let mut each_22 = Each::of(world, &url_extensions).await?;
                            'search_21: while let Some(thing_23) = each_22.next(world).await? {
                                let ext = thing_23;
                                if !(world
                                    .is_true(
                                        &world
                                            .call(
                                                &url_path,
                                                "endswith",
                                                Args::new([{
                                                    let mut shown_24 = String::new();
                                                    shown_24.push_str(".");
                                                    shown_24 +=
                                                        &shown(world, &ext, ' ', "").await?;
                                                    Val::from(shown_24)
                                                }]),
                                            )
                                            .await?,
                                    )
                                    .await?)
                                {
                                    continue;
                                }
                                found_20 = Some(if equal(world, &ext, &text("jpeg")).await? {
                                    text("jpg")
                                } else {
                                    ext.clone()
                                });
                                break 'search_21;
                            }
                            match found_20 {
                                Some(found_20) => found_20,
                                None => default_extension.clone(),
                            }
                        };
                    }
                    path = call(
                        world,
                        "agent.provider_media:cache_path",
                        Args::new([kind.clone(), prefix.clone(), extension.clone()]),
                    )
                    .await?;
                    bytes_written = Val::Int(0);
                    let scope_25 = world.call(&path, "open", Args::new([text("wb")])).await?;
                    let entered_27 = enter(world, &scope_25).await?;
                    let done_26 = block(async {
                        fh = entered_27;
                        let mut each_28 = Each::of(
                            world,
                            &world
                                .call(
                                    &response,
                                    "iter_bytes",
                                    Args::default().with("chunk_size", chunk_size.clone()),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_29) = each_28.next(world).await? {
                            chunk = thing_29;
                            if !world.is_true(&chunk).await? {
                                continue;
                            }
                            bytes_written = change(
                                world,
                                Op::Add,
                                &bytes_written,
                                &call(world, "builtins:len", Args::new([chunk.clone()])).await?,
                            )
                            .await?;
                            if ordered(world, &bytes_written, &max_bytes, std::cmp::Ordering::is_gt)
                                .await?
                            {
                                world.call(&fh, "close", Args::default()).await?;
                                call(
                                    world,
                                    "agent.provider_media:_unlink_quiet",
                                    Args::new([path.clone()]),
                                )
                                .await?;
                                return Err(raised(
                                    world,
                                    &call(
                                        world,
                                        "builtins:ValueError",
                                        Args::new([{
                                            let mut shown_30 = String::new();
                                            shown_30 += &shown(world, &label, ' ', "").await?;
                                            shown_30.push_str(" at ");
                                            shown_30 += &shown(world, &url, ' ', "").await?;
                                            shown_30.push_str(" exceeds ");
                                            shown_30 += &shown(
                                                world,
                                                &op(
                                                    world,
                                                    Op::Floor,
                                                    &max_bytes,
                                                    &op(
                                                        world,
                                                        Op::Mul,
                                                        &Val::Int(1024),
                                                        &Val::Int(1024),
                                                    )
                                                    .await?,
                                                )
                                                .await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            shown_30.push_str("MB cap; refusing to cache.");
                                            Val::from(shown_30)
                                        }]),
                                    )
                                    .await?,
                                )
                                .await);
                            }
                            world.call(&fh, "write", Args::new([chunk.clone()])).await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_25, done_26).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    if equal(world, &bytes_written, &Val::Int(0)).await? {
                        call(
                            world,
                            "agent.provider_media:_unlink_quiet",
                            Args::new([path.clone()]),
                        )
                        .await?;
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([world
                                    .call(
                                        &empty_error,
                                        "format",
                                        Args::default().with("url", url.clone()),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    return Ok(Flow::Return(path.clone()));
                })
                .await;
                match leave(world, &scope_10, done_11).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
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
                "builtins:ValueError",
                Args::new([{
                    let mut shown_31 = String::new();
                    shown_31 += &shown(world, &label, ' ', "").await?;
                    shown_31.push_str(" download exceeded ");
                    shown_31 += &shown(
                        world,
                        &world
                            .look_up("agent.provider_media:_MAX_SAVE_URL_REDIRECTS")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_31.push_str(" redirects: ");
                    shown_31 += &shown(world, &url, ' ', "").await?;
                    Val::from(shown_31)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `agent.provider_media:_unlink_quiet`
fn unlink_quiet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            world.call(&path, "unlink", Args::default()).await?;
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

pub(super) static NAMES: Names = &[
    code!("agent.provider_media:cache_dir", cache_dir),
    code!("agent.provider_media:cache_path", cache_path),
    code!("agent.provider_media:save_bytes", save_bytes),
    code!("agent.provider_media:save_b64", save_b64),
    code!("agent.provider_media:save_url", save_url),
    code!("agent.provider_media:_unlink_quiet", unlink_quiet),
];
