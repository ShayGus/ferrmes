//! `persistence.core.context` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.core.context:_still_canonical`
fn still_canonical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spelled = locals.take("spelled");
        let identity = locals.take("identity");
        let mut st = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([Val::tuple({
                    let mut all_5 = Vec::new();
                    all_5.push(spelled.clone());
                    all_5.extend(world.items(&world.get(&spelled, "parents").await?).await?);
                    all_5
                })]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let depth = part_3;
            let part = part_4;
            let mut done_6 = block(async {
                st = call(world, "os:lstat", Args::new([part.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_6 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISLNK",
                        Args::new([world.get(&st, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?
                || world
                    .is_true(
                        &op(
                            world,
                            Op::And,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([st.clone(), text("st_file_attributes"), Val::Int(0)]),
                            )
                            .await?,
                            &world
                                .look_up("persistence.core.context:_REPARSE_POINT")
                                .await?,
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(false));
            }
            if (equal(world, &depth, &Val::Int(0)).await?)
                && (!equal(
                    world,
                    &Val::tuple([
                        world.get(&st, "st_dev").await?,
                        world.get(&st, "st_ino").await?,
                    ]),
                    &identity,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.core.context:_resolve`
fn resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expanded = locals.take("expanded");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &expanded,
                        "resolve",
                        Args::default().with("strict", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &expanded,
                                "resolve",
                                Args::default().with("strict", Val::Bool(false)),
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

/// `persistence.core.context:_canonical_dir`
fn canonical_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let expanded = world
            .call(
                &call(
                    world,
                    "persistence.core.context:Path",
                    Args::new([path.clone()]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        let key = call(
            world,
            "posixpath:normcase",
            Args::new([call(world, "posixpath:abspath", Args::new([expanded.clone()])).await?]),
        )
        .await?;
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:stat", Args::new([expanded.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.core.context:_resolve",
                            Args::new([expanded.clone()]),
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
        if !(world.is_true(&world.get(&st, "st_ino").await?).await?) {
            return call(
                world,
                "persistence.core.context:_resolve",
                Args::new([expanded.clone()]),
            )
            .await;
        }
        let identity = Val::tuple([
            world.get(&st, "st_dev").await?,
            world.get(&st, "st_ino").await?,
        ]);
        let hit = world
            .call(
                &world
                    .look_up("persistence.core.context:_resolve_cache")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if !hit.is_none()
            && (equal(world, &item(world, &hit, &Val::Int(0)).await?, &identity).await?)
        {
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.core.context:_still_canonical",
                        Args::new([item(world, &hit, &Val::Int(1)).await?, identity.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return item(world, &hit, &Val::Int(1)).await;
            }
        }
        let resolved = call(
            world,
            "persistence.core.context:_resolve",
            Args::new([expanded.clone()]),
        )
        .await?;
        let mut done_3 = block(async {
            if !(world
                .is_true(
                    &call(
                        world,
                        "posixpath:samestat",
                        Args::new([
                            call(world, "os:stat", Args::new([resolved.clone()])).await?,
                            st.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(resolved.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(resolved.clone()));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .look_up("persistence.core.context:_resolve_cache")
                    .await?]),
            )
            .await?,
            &Val::Int(1024),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("persistence.core.context:_resolve_cache")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
        }
        let new_5 = Val::tuple([identity.clone(), resolved.clone()]);
        put_item(
            world,
            &world
                .look_up("persistence.core.context:_resolve_cache")
                .await?,
            &key,
            new_5,
        )
        .await?;
        Ok(resolved.clone())
    })
}

/// `persistence.core.context:canonical_home_key`
fn canonical_home_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "persistence.core.context:_canonical_dir",
                    Args::new([path.clone()]),
                )
                .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.core.context:ProfileScope.__post_init__`
fn profile_scope_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "profile_dir").await?]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("ProfileScope.profile_dir must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if !(world.is_true(&world.get(&this, "name").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("ProfileScope.name must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &world.name("builtins:object")?,
                "__setattr__",
                Args::new([
                    this.clone(),
                    text("profile_dir"),
                    call(
                        world,
                        "persistence.core.context:_canonical_dir",
                        Args::new([world.get(&this, "profile_dir").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        world
            .call(
                &world.name("builtins:object")?,
                "__setattr__",
                Args::new([
                    this.clone(),
                    text("hermes_home_key"),
                    call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&this, "profile_dir").await?]),
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.context:ProfileScope.__eq__`
fn profile_scope_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        if !(world
            .is_instance(
                &other,
                &world
                    .look_up("persistence.core.context:ProfileScope")
                    .await?,
            )
            .await?)
        {
            return Ok(world.name("builtins:NotImplemented")?);
        }
        Ok(Val::Bool(
            equal(
                world,
                &world.get(&this, "hermes_home_key").await?,
                &world.get(&other, "hermes_home_key").await?,
            )
            .await?,
        ))
    })
}

/// `persistence.core.context:ProfileScope.__hash__`
fn profile_scope_hash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:hash",
            Args::new([world.get(&this, "hermes_home_key").await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.core.context:_still_canonical", still_canonical),
    code!("persistence.core.context:_resolve", resolve),
    code!("persistence.core.context:_canonical_dir", canonical_dir),
    code!(
        "persistence.core.context:canonical_home_key",
        canonical_home_key
    ),
    code!(
        "persistence.core.context:ProfileScope.__post_init__",
        profile_scope_post_init
    ),
    code!(
        "persistence.core.context:ProfileScope.__eq__",
        profile_scope_eq
    ),
    code!(
        "persistence.core.context:ProfileScope.__hash__",
        profile_scope_hash
    ),
];
