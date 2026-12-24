//! `hermes_cli.config_set_scalars` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_set_scalars:_coerce_int`
fn coerce_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:int", Args::new([value.clone()])).await?,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.config_set_scalars:_coerce_float`
fn coerce_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut f = Val::None;
        let mut done_1 = block(async {
            f = call(world, "builtins:float", Args::new([value.clone()])).await?;
            if (!equal(world, &f, &f).await?)
                || (contains(
                    world,
                    &Val::tuple([
                        call(world, "builtins:float", Args::new([text("inf")])).await?,
                        call(world, "builtins:float", Args::new([text("-inf")])).await?,
                    ]),
                    &f,
                )
                .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_set_scalars:Decimal",
                        Args::new([value.clone()]),
                    )
                    .await?,
                    &call(
                        world,
                        "hermes_cli.config_set_scalars:Decimal",
                        Args::new([call(world, "builtins:str", Args::new([f.clone()])).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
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
                    world
                        .look_up("hermes_cli.config_set_scalars:InvalidOperation")
                        .await?,
                ]),
            )
            .await?
            {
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
        Ok(f.clone())
    })
}

/// `hermes_cli.config_set_scalars:_legacy_boolean_word`
fn legacy_boolean_word(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let word = if contains(
            world,
            &world
                .look_up("hermes_cli.config_set_scalars:_LEGACY_BOOLEAN_CONFIG_KEYS")
                .await?,
            &key,
        )
        .await?
        {
            world
                .call(
                    &world.call(&value, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        };
        Ok(if world.is_true(&word).await? {
            world
                .call(
                    &{
                        let new_1 = NewDict::default();
                        new_1.put(text("true"), Val::Bool(true));
                        new_1.put(text("false"), Val::Bool(false));
                        new_1.done()
                    },
                    "get",
                    Args::new([word.clone()]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.config_set_scalars:_quoted_bool`
fn quoted_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stripped = locals.take("stripped");
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([stripped.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!equal(
                world,
                &item(world, &stripped, &Val::Int(0)).await?,
                &item(world, &stripped, &Val::Int(-1)).await?,
            )
            .await?)
            || (!contains(
                world,
                &Val::tuple([text("'"), text("\"")]),
                &item(world, &stripped, &Val::Int(0)).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let word = world
            .call(
                &world
                    .look_up("hermes_cli.config_set_scalars:_SCALAR_WORDS")
                    .await?,
                "get",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &item(
                                    world,
                                    &stripped,
                                    &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&word, &world.name("builtins:bool")?)
                .await?
            {
                word.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config_set_scalars:_coerce_int", coerce_int),
    code!("hermes_cli.config_set_scalars:_coerce_float", coerce_float),
    code!(
        "hermes_cli.config_set_scalars:_legacy_boolean_word",
        legacy_boolean_word
    ),
    code!("hermes_cli.config_set_scalars:_quoted_bool", quoted_bool),
];
