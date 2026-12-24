//! `hermes_cli.profiles_cache` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.profiles_cache:_profile_file_signature`
fn profile_file_signature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut stat = Val::None;
        let mut done_1 = block(async {
            stat = world.call(&path, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        Ok(Val::tuple([
            world.get(&stat, "st_mtime_ns").await?,
            world.get(&stat, "st_size").await?,
            world.get(&stat, "st_ino").await?,
        ]))
    })
}

/// `hermes_cli.profiles_cache:_cached_profile_read`
fn cached_profile_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let kind = locals.take("kind");
        let compute = locals.take("compute");
        let signature_of = locals.take("signature_of");
        let signature = world
            .call(&signature_of, "__call__", Args::new([path.clone()]))
            .await?;
        if signature.is_none() {
            return world.call(&compute, "__call__", Args::default()).await;
        }
        let key = Val::tuple([
            call(world, "builtins:str", Args::new([path.clone()])).await?,
            kind.clone(),
        ]);
        let cached = world
            .call(
                &world
                    .look_up("hermes_cli.profiles_cache:_PROFILE_FILE_CACHE")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if !cached.is_none()
            && (equal(
                world,
                &item(world, &cached, &Val::Int(0)).await?,
                &signature,
            )
            .await?)
        {
            return item(world, &cached, &Val::Int(1)).await;
        }
        let value = world.call(&compute, "__call__", Args::default()).await?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .look_up("hermes_cli.profiles_cache:_PROFILE_FILE_CACHE")
                    .await?]),
            )
            .await?,
            &world
                .look_up("hermes_cli.profiles_cache:_PROFILE_FILE_CACHE_MAX")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.profiles_cache:_PROFILE_FILE_CACHE")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
        }
        let new_1 = Val::tuple([signature.clone(), value.clone()]);
        put_item(
            world,
            &world
                .look_up("hermes_cli.profiles_cache:_PROFILE_FILE_CACHE")
                .await?,
            &key,
            new_1,
        )
        .await?;
        Ok(value.clone())
    })
}

/// `hermes_cli.profiles_cache:yaml_scalar_to_json`
fn yaml_scalar_to_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let isoformat = call(
            world,
            "builtins:getattr",
            Args::new([value.clone(), text("isoformat"), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_true(&call(world, "builtins:callable", Args::new([isoformat.clone()])).await?)
                .await?
            {
                world.call(&isoformat, "__call__", Args::default()).await?
            } else {
                call(world, "builtins:str", Args::new([value.clone()])).await?
            },
        )
    })
}

/// `hermes_cli.profiles_cache:json_safe_dumps`
fn json_safe_dumps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "json:dumps",
                    Args::new([value.clone()])
                        .with(
                            "default",
                            world
                                .look_up("hermes_cli.profiles_cache:yaml_scalar_to_json")
                                .await?,
                        )
                        .with("allow_nan", Val::Bool(false)),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("{}")));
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

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.profiles_cache:_profile_file_signature",
        profile_file_signature
    ),
    code!(
        "hermes_cli.profiles_cache:_cached_profile_read",
        cached_profile_read
    ),
    code!(
        "hermes_cli.profiles_cache:yaml_scalar_to_json",
        yaml_scalar_to_json
    ),
    code!("hermes_cli.profiles_cache:json_safe_dumps", json_safe_dumps),
];
