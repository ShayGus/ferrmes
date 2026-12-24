//! `hermes_cli.managed_scope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.managed_scope:default_managed_dir`
fn default_managed_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        Ok(if equal(world, &platform, &text("win32")).await? {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.managed_scope:Path",
                Args::new([text("/etc/hermes")]),
            )
            .await?
        })
    })
}

/// `hermes_cli.managed_scope:_cached_read`
fn cached_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let cache = locals.take("cache");
        let parse = locals.take("parse");
        let strict = locals.take("strict");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = world.call(&path, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    if world.is_true(&strict).await? {
                        return Err(error_2.clone());
                    }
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
        let key = call(
            world,
            "hermes_cli.managed_scope:file_cache_version",
            Args::new([path.clone(), st.clone()]),
        )
        .await?;
        let path_key = call(world, "builtins:str", Args::new([path.clone()])).await?;
        let versioned_cache_value = world
            .look_up("hermes_cli.config_backend:versioned_cache_value")
            .await?;
        let scope_3 = world
            .look_up("hermes_cli.managed_scope:_CACHE_LOCK")
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let cached = world
                .call(
                    &versioned_cache_value,
                    "__call__",
                    Args::new([cache.clone(), path_key.clone(), key.clone()]),
                )
                .await?;
            if !cached.is_none() {
                return Ok(Flow::Return(
                    call(world, "copy:deepcopy", Args::new([cached.clone()])).await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut parsed = Val::None;
        let mut done_5 = block(async {
            parsed = world
                .call(&parse, "__call__", Args::new([path.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
if world.is_true(&strict).await? {
return Err(error_6.clone());
}
world.call(&world.look_up("hermes_cli.managed_scope:logger").await?, "warning", Args::new([text("managed scope: failed to parse %s: %s — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart."), path.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_7 = world
            .look_up("hermes_cli.managed_scope:_CACHE_LOCK")
            .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            put_item(
                world,
                &cache,
                &path_key,
                Val::tuple({
                    let mut all_9 = Vec::new();
                    all_9.extend(world.items(&key).await?);
                    all_9.push(call(world, "copy:deepcopy", Args::new([parsed.clone()])).await?);
                    all_9
                }),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(parsed.clone())
    })
}

/// `hermes_cli.managed_scope:_load_managed_file`
fn load_managed_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let cache = locals.take("cache");
        let parse = locals.take("parse");
        let strict = locals.take("strict");
        let managed_dir = call(
            world,
            "hermes_cli.managed_scope:get_managed_dir",
            Args::default(),
        )
        .await?;
        if managed_dir.is_none() {
            if world.is_true(&strict).await? {
                call(
                    world,
                    "hermes_cli.managed_scope:_raise_if_managed_dir_unreadable",
                    Args::default(),
                )
                .await?;
            }
            return Ok(NewDict::default().done());
        }
        let parsed = call(
            world,
            "hermes_cli.managed_scope:_cached_read",
            Args::new([
                op(world, Op::Div, &managed_dir, &name).await?,
                cache.clone(),
                parse.clone(),
            ])
            .with("strict", strict.clone()),
        )
        .await?;
        if world
            .is_instance(&parsed, &world.name("builtins:dict")?)
            .await?
        {
            return Ok(parsed.clone());
        }
        if world.is_true(&strict).await? && !parsed.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("managed ");
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str(": the top level must be a mapping");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(NewDict::default().done())
    })
}

/// `hermes_cli.managed_scope:_parse_managed_env`
fn parse_managed_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &path,
                "read_text",
                Args::default().with("encoding", text("utf-8-sig")),
            )
            .await?;
        call(
            world,
            "hermes_cli.managed_scope:load_env_file",
            Args::new([path.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.managed_scope:default_managed_dir",
        default_managed_dir
    ),
    code!("hermes_cli.managed_scope:_cached_read", cached_read),
    code!(
        "hermes_cli.managed_scope:_load_managed_file",
        load_managed_file
    ),
    code!(
        "hermes_cli.managed_scope:_parse_managed_env",
        parse_managed_env
    ),
];
