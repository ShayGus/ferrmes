//! `hermes_cli.tips` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.tips:_catalog_keys`
fn catalog_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        let width = locals.take("width");
        let mut cached = Val::None;
        let scope_1 = world.look_up("hermes_cli.tips:_keys_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            cached = world
                .call(
                    &world.look_up("hermes_cli.tips:_keys_cache").await?,
                    "get",
                    Args::new([prefix.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !cached.is_none() {
            return Ok(cached.clone());
        }
        let keys = list(vec![]);
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(1),
                    world.look_up("hermes_cli.tips:_MAX_KEYS").await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let index = thing_4;
            let key = {
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &prefix, ' ', "").await?;
                shown_5 += &shown(
                    world,
                    &index,
                    ' ',
                    &{
                        let mut shown_6 = String::new();
                        shown_6.push_str("0");
                        shown_6 += &shown(world, &width, ' ', "").await?;
                        shown_6.push_str("d");
                        Val::from(shown_6)
                    }
                    .to_text(),
                )
                .await?;
                Val::from(shown_5)
            };
            if equal(
                world,
                &call(
                    world,
                    "hermes_cli.tips:t",
                    Args::new([key.clone()]).with(
                        "lang",
                        world.look_up("hermes_cli.tips:DEFAULT_LANGUAGE").await?,
                    ),
                )
                .await?,
                &key,
            )
            .await?
            {
                break;
            }
            world
                .call(&keys, "append", Args::new([key.clone()]))
                .await?;
        }
        let found = call(world, "builtins:tuple", Args::new([keys.clone()])).await?;
        let scope_7 = world.look_up("hermes_cli.tips:_keys_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            let new_9 = found.clone();
            put_item(
                world,
                &world.look_up("hermes_cli.tips:_keys_cache").await?,
                &prefix,
                new_9,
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
        Ok(found.clone())
    })
}

/// `hermes_cli.tips:reset_tips_cache`
fn reset_tips_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("hermes_cli.tips:_keys_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("hermes_cli.tips:_keys_cache").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.tips:tip_keys`
fn tip_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.tips:_catalog_keys",
            Args::new([
                world.look_up("hermes_cli.tips:TIP_KEY_PREFIX").await?,
                world.look_up("hermes_cli.tips:_TIP_KEY_WIDTH").await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.tips:composer_placeholder_keys`
fn composer_placeholder_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.tips:_catalog_keys",
            Args::new([
                world
                    .look_up("hermes_cli.tips:PLACEHOLDER_KEY_PREFIX")
                    .await?,
                world
                    .look_up("hermes_cli.tips:_PLACEHOLDER_KEY_WIDTH")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.tips:get_random_tip`
fn get_random_tip(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = call(world, "hermes_cli.tips:tip_keys", Args::default()).await?;
        Ok(if world.is_true(&keys).await? {
            call(
                world,
                "hermes_cli.tips:t",
                Args::new([call(world, "random:choice", Args::new([keys.clone()])).await?]),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.tips:get_random_composer_placeholder`
fn get_random_composer_placeholder(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = call(
            world,
            "hermes_cli.tips:composer_placeholder_keys",
            Args::default(),
        )
        .await?;
        Ok(if world.is_true(&keys).await? {
            call(
                world,
                "hermes_cli.tips:t",
                Args::new([call(world, "random:choice", Args::new([keys.clone()])).await?]),
            )
            .await?
        } else {
            text("")
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.tips:_catalog_keys", catalog_keys),
    code!("hermes_cli.tips:reset_tips_cache", reset_tips_cache),
    code!("hermes_cli.tips:tip_keys", tip_keys),
    code!(
        "hermes_cli.tips:composer_placeholder_keys",
        composer_placeholder_keys
    ),
    code!("hermes_cli.tips:get_random_tip", get_random_tip),
    code!(
        "hermes_cli.tips:get_random_composer_placeholder",
        get_random_composer_placeholder
    ),
];
