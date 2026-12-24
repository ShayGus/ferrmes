//! `ruamel.yaml.docinfo` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.docinfo:Version.__init__`
fn version_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let major = locals.take("major");
        let minor = locals.take("minor");
        world.set(&this, "_major", major.clone()).await?;
        world.set(&this, "_minor", minor.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.docinfo:Version.major`
fn version_major(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_major").await
    })
}

/// `ruamel.yaml.docinfo:Version.minor`
fn version_minor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_minor").await
    })
}

/// `ruamel.yaml.docinfo:Version.__eq__`
fn version_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let v = locals.take("v");
        if !(world
            .is_instance(&v, &world.look_up("ruamel.yaml.docinfo:Version").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            (equal(
                world,
                &world.get(&this, "_major").await?,
                &world.get(&v, "_major").await?,
            )
            .await?)
                && (equal(
                    world,
                    &world.get(&this, "_minor").await?,
                    &world.get(&v, "_minor").await?,
                )
                .await?),
        ))
    })
}

/// `ruamel.yaml.docinfo:Version.__lt__`
fn version_lt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let v = locals.take("v");
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&this, "_minor").await?,
                &world.get(&v, "_minor").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.docinfo:Version.__le__`
fn version_le(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let v = locals.take("v");
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&this, "_minor").await?,
                &world.get(&v, "_minor").await?,
                std::cmp::Ordering::is_le,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.docinfo:Version.__gt__`
fn version_gt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let v = locals.take("v");
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&this, "_minor").await?,
                &world.get(&v, "_minor").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.docinfo:Version.__ge__`
fn version_ge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let v = locals.take("v");
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if ordered(
            world,
            &world.get(&this, "_major").await?,
            &world.get(&v, "_major").await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&this, "_minor").await?,
                &world.get(&v, "_minor").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.docinfo:version`
fn version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut major = locals.take("major");
        let mut minor = locals.take("minor");
        if major.is_none() {
            if !minor.is_none() {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        if world
            .is_instance(&major, &world.name("builtins:str")?)
            .await?
        {
            if !minor.is_none() {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            let parts = world.call(&major, "split", Args::new([text(".")])).await?;
            if !(equal(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(2),
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            return call(
                world,
                "ruamel.yaml.docinfo:Version",
                Args::new([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &parts, &Val::Int(0)).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &parts, &Val::Int(1)).await?]),
                    )
                    .await?,
                ]),
            )
            .await;
        } else if world
            .is_instance(&major, &world.name("builtins:tuple")?)
            .await?
        {
            if !minor.is_none() {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            if !(equal(
                world,
                &call(world, "builtins:len", Args::new([major.clone()])).await?,
                &Val::Int(2),
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            let [part_1, part_2] = unpack(world, &major).await?;
            major = part_1;
            minor = part_2;
        }
        if !!minor.is_none() {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        call(
            world,
            "ruamel.yaml.docinfo:Version",
            Args::new([major.clone(), minor.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.docinfo:Tag.__init__`
fn tag_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handle = locals.take("handle");
        let prefix = locals.take("prefix");
        world.set(&this, "_handle", handle.clone()).await?;
        world.set(&this, "_prefix", prefix.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.docinfo:Tag.handle`
fn tag_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_handle").await
    })
}

/// `ruamel.yaml.docinfo:Tag.prefix`
fn tag_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_prefix").await
    })
}

/// `ruamel.yaml.docinfo:DocInfo.__init__`
fn doc_info_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let requested_version = locals.take("requested_version");
        let doc_version = locals.take("doc_version");
        let tags = locals.take("tags");
        world
            .set(&this, "requested_version", requested_version.clone())
            .await?;
        world.set(&this, "doc_version", doc_version.clone()).await?;
        world
            .set(
                &this,
                "tags",
                if tags.is_none() {
                    list(vec![])
                } else {
                    tags.clone()
                },
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.docinfo:Version.__init__", version_init),
    code!("ruamel.yaml.docinfo:Version.major", version_major),
    code!("ruamel.yaml.docinfo:Version.minor", version_minor),
    code!("ruamel.yaml.docinfo:Version.__eq__", version_eq),
    code!("ruamel.yaml.docinfo:Version.__lt__", version_lt),
    code!("ruamel.yaml.docinfo:Version.__le__", version_le),
    code!("ruamel.yaml.docinfo:Version.__gt__", version_gt),
    code!("ruamel.yaml.docinfo:Version.__ge__", version_ge),
    code!("ruamel.yaml.docinfo:version", version),
    code!("ruamel.yaml.docinfo:Tag.__init__", tag_init),
    code!("ruamel.yaml.docinfo:Tag.handle", tag_handle),
    code!("ruamel.yaml.docinfo:Tag.prefix", tag_prefix),
    code!("ruamel.yaml.docinfo:DocInfo.__init__", doc_info_init),
];
