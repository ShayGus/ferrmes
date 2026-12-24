//! `gateway.session_policy_credentials` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_policy_credentials:policy_identity`
fn policy_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let unhashed = locals.take("unhashed");
        let data = call(
            world,
            "gateway.session_policy_credentials:asdict",
            Args::new([policy.clone()]),
        )
        .await?;
        world
            .call(&data, "pop", Args::new([text("credential_ref")]))
            .await?;
        world
            .call(&data, "pop", Args::new([text("config_secret_ref")]))
            .await?;
        if world
            .call(&data, "get", Args::new([text("editor_mcp_json")]))
            .await?
            .is_none()
        {
            world
                .call(
                    &data,
                    "pop",
                    Args::new([text("editor_mcp_json"), Val::None]),
                )
                .await?;
        }
        if !(world
            .is_true(
                &world
                    .call(&data, "get", Args::new([text("coding_posture")]))
                    .await?,
            )
            .await?)
        {
            world
                .call(&data, "pop", Args::new([text("coding_posture"), Val::None]))
                .await?;
        }
        let mut name = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("client_env_json"), text("client_env_rules_json")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            name = thing_2;
            if world
                .call(&data, "get", Args::new([name.clone()]))
                .await?
                .is_none()
            {
                world
                    .call(&data, "pop", Args::new([name.clone(), Val::None]))
                    .await?;
            }
        }
        if !(world
            .is_true(
                &world
                    .call(&data, "get", Args::new([text("client_env_remote")]))
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &data,
                    "pop",
                    Args::new([text("client_env_remote"), Val::None]),
                )
                .await?;
        }
        if equal(
            world,
            &world
                .call(
                    &data,
                    "get",
                    Args::new([text("edit_approval_policy"), text("ask")]),
                )
                .await?,
            &text("ask"),
        )
        .await?
        {
            world
                .call(
                    &data,
                    "pop",
                    Args::new([text("edit_approval_policy"), Val::None]),
                )
                .await?;
        }
        let mut each_3 = Each::of(world, &unhashed).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            name = thing_4;
            world
                .call(&data, "pop", Args::new([name.clone(), Val::None]))
                .await?;
        }
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "json:dumps",
                                Args::new([data.clone()]).with("sort_keys", Val::Bool(true)),
                            )
                            .await?,
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `gateway.session_policy_credentials:_fingerprint`
fn fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "gateway.session_policy_credentials:fingerprint_secret_value",
            Args::new([
                if world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?
                {
                    value.clone()
                } else {
                    call(
                        world,
                        "json:dumps",
                        Args::new([value.clone()]).with("sort_keys", Val::Bool(true)),
                    )
                    .await?
                },
            ]),
        )
        .await
    })
}

/// `gateway.session_policy_credentials:_url`
fn url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let normalize_route_base_url = world
            .look_up("hermes_cli.route_identity:normalize_route_base_url")
            .await?;
        world
            .call(
                &normalize_route_base_url,
                "__call__",
                Args::new([world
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
                    .await?]),
            )
            .await
    })
}

/// `gateway.session_policy_credentials:_digest_binding`
fn digest_binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "json:dumps",
                                Args::new([payload.clone()]).with("sort_keys", Val::Bool(true)),
                            )
                            .await?,
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `gateway.session_policy_credentials:_binding`
fn binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let path = locals.take("path");
        call(
            world,
            "gateway.session_policy_credentials:_digest_binding",
            Args::new([call(
                world,
                "gateway.session_policy_credentials:_endpoint_snapshot",
                Args::new([config.clone(), path.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `gateway.session_policy_credentials:config_reference`
fn config_reference(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let policy = locals.take("policy");
        let secrets = locals.take("secrets");
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        let home = world
            .get(
                &world
                    .call(
                        &authority_persistence,
                        "__call__",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                "scope.profile_dir",
            )
            .await?;
        let config = call(
            world,
            "json:loads",
            Args::new([world.get(&policy, "config_json").await?]),
        )
        .await?;
        op(
            world,
            Op::Add,
            &world
                .look_up("gateway.session_policy_credentials:PREFIX")
                .await?,
            &call(
                world,
                "json:dumps",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("home"),
                        call(world, "builtins:str", Args::new([home.clone()])).await?,
                    );
                    new_1.put(text("profile"), world.get(&authority, "profile_id").await?);
                    new_1.put(text("session"), session_id.clone());
                    new_1.put(
                        text("policy"),
                        call(
                            world,
                            "gateway.session_policy_credentials:policy_identity",
                            Args::new([policy.clone()]),
                        )
                        .await?,
                    );
                    new_1.put(
                        text("bound"),
                        list({
                            let mut all_2 = Vec::new();
                            let mut each_3 = Each::of(world, &secrets).await?;
                            while let Some(thing_4) = each_3.next(world).await? {
                                let path = thing_4;
                                all_2.push(list(vec![
                                    call(world, "builtins:list", Args::new([path.clone()])).await?,
                                    call(
                                        world,
                                        "gateway.session_policy_credentials:_binding",
                                        Args::new([config.clone(), path.clone()]),
                                    )
                                    .await?,
                                ]));
                            }
                            all_2
                        }),
                    );
                    new_1.put(
                        text("entries"),
                        list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(
                                world,
                                &world.call(&secrets, "items", Args::default()).await?,
                            )
                            .await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let [part_8, part_9] = unpack(world, &thing_7).await?;
                                let path = part_8;
                                let value = part_9;
                                all_5.push(list(vec![
                                    call(world, "builtins:list", Args::new([path.clone()])).await?,
                                    call(
                                        world,
                                        "gateway.session_policy_credentials:_fingerprint",
                                        Args::new([value.clone()]),
                                    )
                                    .await?,
                                ]));
                            }
                            all_5
                        }),
                    );
                    new_1.done()
                }])
                .with("sort_keys", Val::Bool(true)),
            )
            .await?,
        )
        .await
    })
}

/// `gateway.session_policy_credentials:secrets_moved`
fn secrets_moved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ref_ = locals.take("ref");
        let secrets = locals.take("secrets");
        let sections = locals.take("sections");
        if !ref_.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &ref_,
                            "startswith",
                            Args::new([world
                                .look_up("gateway.session_policy_credentials:PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let entries = if world.is_true(&ref_).await? {
            item(
                world,
                &call(
                    world,
                    "json:loads",
                    Args::new([item(
                        world,
                        &ref_,
                        &slice(
                            world,
                            call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .look_up("gateway.session_policy_credentials:PREFIX")
                                    .await?]),
                            )
                            .await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?,
                &text("entries"),
            )
            .await?
        } else {
            list(vec![])
        };
        let frozen = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let path = part_4;
                let fingerprint = part_5;
                if !(contains(world, &sections, &item(world, &path, &Val::Int(0)).await?).await?) {
                    continue;
                }
                new_1.put(
                    call(world, "builtins:tuple", Args::new([path.clone()])).await?,
                    fingerprint.clone(),
                );
            }
            new_1.done()
        };
        Ok(Val::Bool(
            !equal(world, &frozen, &{
                let new_6 = NewDict::default();
                let mut each_7 = Each::of(
                    world,
                    &world.call(&secrets, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let path = part_9;
                    let value = part_10;
                    new_6.put(
                        path.clone(),
                        call(
                            world,
                            "gateway.session_policy_credentials:_fingerprint",
                            Args::new([value.clone()]),
                        )
                        .await?,
                    );
                }
                new_6.done()
            })
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_policy_credentials:policy_identity",
        policy_identity
    ),
    code!(
        "gateway.session_policy_credentials:_fingerprint",
        fingerprint
    ),
    code!("gateway.session_policy_credentials:_url", url),
    code!(
        "gateway.session_policy_credentials:_digest_binding",
        digest_binding
    ),
    code!("gateway.session_policy_credentials:_binding", binding),
    code!(
        "gateway.session_policy_credentials:config_reference",
        config_reference
    ),
    code!(
        "gateway.session_policy_credentials:secrets_moved",
        secrets_moved
    ),
];
