//! `agent.pet.manifest` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.pet.manifest:clear_cache`
fn clear_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        put_global(world, "agent.pet.manifest", "_cache", Val::None).await?;
        Ok(Val::None)
    })
}

/// `agent.pet.manifest:_cache_is_warm`
fn cache_is_warm(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            (!world.look_up("agent.pet.manifest:_cache").await?.is_none())
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "time:monotonic", Args::default()).await?,
                        &item(
                            world,
                            &world.look_up("agent.pet.manifest:_cache").await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?,
                    &world.look_up("agent.pet.manifest:_MANIFEST_TTL").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        ))
    })
}

/// `agent.pet.manifest:prefetch`
fn prefetch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.shared("timeout");
        if world
            .is_true(&call(world, "agent.pet.manifest:_cache_is_warm", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let scope_1 = world.look_up("agent.pet.manifest:_prefetch_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&world.look_up("agent.pet.manifest:_prefetching").await?)
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            put_global(world, "agent.pet.manifest", "_prefetching", Val::Bool(true)).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let run = world.closure(
            "agent.pet.manifest:prefetch.<locals>._run",
            &[],
            prefetch_run,
            vec![],
            &[("timeout", &timeout)],
        );
        world
            .call(
                &call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with("target", run.clone())
                        .with("name", text("petdex-prefetch"))
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
                "start",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.pet.manifest:prefetch.<locals>._run`
fn prefetch_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.shared("timeout");
        let mut done_1 = block(async {
            call(
                world,
                "agent.pet.manifest:fetch_manifest",
                Args::default().with("timeout", timeout.get()),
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
                    world
                        .call(
                            &world.look_up("agent.pet.manifest:logger").await?,
                            "debug",
                            Args::new([text("petdex manifest prefetch failed: %s"), exc.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_3 = block(async {
            put_global(
                world,
                "agent.pet.manifest",
                "_prefetching",
                Val::Bool(false),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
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

/// `agent.pet.manifest:ManifestEntry.from_dict`
fn manifest_entry_from_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with(
                        "slug",
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([world
                                        .call(&data, "get", Args::new([text("slug"), text("")]))
                                        .await?]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with(
                        "display_name",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&data, "get", Args::new([text("displayName"), text("")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    world
                                        .call(&data, "get", Args::new([text("slug"), text("")]))
                                        .await?
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "kind",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(&data, "get", Args::new([text("kind"), text("")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("pet")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "submitted_by",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = world
                                    .call(&data, "get", Args::new([text("submittedBy"), text("")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "spritesheet_url",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 = world
                                    .call(
                                        &data,
                                        "get",
                                        Args::new([text("spritesheetUrl"), text("")]),
                                    )
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "pet_json_url",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = world
                                    .call(&data, "get", Args::new([text("petJsonUrl"), text("")]))
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "zip_url",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_6 = world
                                    .call(&data, "get", Args::new([text("zipUrl"), text("")]))
                                    .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    ),
            )
            .await
    })
}

/// `agent.pet.manifest:fetch_manifest`
fn fetch_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let force = locals.take("force");
        if !world.is_true(&force).await?
            && world
                .is_true(&call(world, "agent.pet.manifest:_cache_is_warm", Args::default()).await?)
                .await?
            && (!world.look_up("agent.pet.manifest:_cache").await?.is_none())
        {
            return item(
                world,
                &world.look_up("agent.pet.manifest:_cache").await?,
                &Val::Int(1),
            )
            .await;
        }
        let mut exc = Val::None;
        let mut done_1 = block(async {
            let _httpx = world.look_up("httpx").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "agent.pet.manifest:ManifestError",
                            Args::new([text("httpx is required to fetch the petdex manifest")]),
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
        let mut payload = Val::None;
        let mut done_3 = block(async {
            let create_ssrf_safe_client = world
                .look_up("utils.url_safety:create_ssrf_safe_client")
                .await?;
            let is_safe_url = world.look_up("utils.url_safety:is_safe_url").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &is_safe_url,
                            "__call__",
                            Args::new([world.look_up("agent.pet.manifest:MANIFEST_URL").await?]),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "agent.pet.manifest:ManifestError",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("Pet manifest URL failed the SSRF safety check: ");
                            shown_4 += &shown(
                                world,
                                &world.look_up("agent.pet.manifest:MANIFEST_URL").await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let mut resp = Val::None;
            let scope_5 = world
                .call(
                    &create_ssrf_safe_client,
                    "__call__",
                    Args::default()
                        .with("timeout", timeout.clone())
                        .with("follow_redirects", Val::Bool(true)),
                )
                .await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                let client = entered_7;
                resp =
                    world
                        .call(
                            &client,
                            "get",
                            Args::new([world.look_up("agent.pet.manifest:MANIFEST_URL").await?])
                                .with("headers", {
                                    let new_8 = NewDict::default();
                                    new_8.put(text("User-Agent"), text("hermes-agent-petdex"));
                                    new_8.done()
                                }),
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
            world
                .call(&resp, "raise_for_status", Args::default())
                .await?;
            payload = world.call(&resp, "json", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_3 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_9.clone());
                done_3 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "agent.pet.manifest:ManifestError",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str("could not fetch petdex manifest: ");
                                shown_10 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_10)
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
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let pets = if world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&payload, "get", Args::new([text("pets")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&pets, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.pet.manifest:ManifestError",
                    Args::new([text("petdex manifest had no 'pets' array")]),
                )
                .await?,
            )
            .await);
        }
        let parsed = world
            .iterator(&list({
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(world, &pets).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let raw = thing_13;
                    if !(world
                        .is_instance(&raw, &world.name("builtins:dict")?)
                        .await?)
                    {
                        continue;
                    }
                    all_11.push(
                        world
                            .call(
                                &world.look_up("agent.pet.manifest:ManifestEntry").await?,
                                "from_dict",
                                Args::new([raw.clone()]),
                            )
                            .await?,
                    );
                }
                all_11
            }))
            .await?;
        let entries = list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(world, &parsed).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let entry = thing_16;
                if !(world.is_true(&world.get(&entry, "slug").await?).await?
                    && world
                        .is_true(&world.get(&entry, "spritesheet_url").await?)
                        .await?)
                {
                    continue;
                }
                all_14.push(entry.clone());
            }
            all_14
        });
        put_global(
            world,
            "agent.pet.manifest",
            "_cache",
            Val::tuple([
                call(world, "time:monotonic", Args::default()).await?,
                entries.clone(),
            ]),
        )
        .await?;
        Ok(entries.clone())
    })
}

/// `agent.pet.manifest:find_entry`
fn find_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut slug = locals.take("slug");
        let timeout = locals.take("timeout");
        slug = world
            .call(
                &world.call(&slug, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "agent.pet.manifest:fetch_manifest",
                    Args::default().with("timeout", timeout.clone()),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                if !(equal(
                    world,
                    &world
                        .call(&world.get(&entry, "slug").await?, "lower", Args::default())
                        .await?,
                    &slug,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(entry.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.pet.manifest:clear_cache", clear_cache),
    code!("agent.pet.manifest:_cache_is_warm", cache_is_warm),
    code!("agent.pet.manifest:prefetch", prefetch),
    code!(
        "agent.pet.manifest:ManifestEntry.from_dict",
        manifest_entry_from_dict
    ),
    code!("agent.pet.manifest:fetch_manifest", fetch_manifest),
    code!("agent.pet.manifest:find_entry", find_entry),
];
