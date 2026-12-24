//! `utils.booleans` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.booleans:parse_bool_token`
fn parse_bool_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let token = world
            .call(
                &world.call(&value, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world.look_up("utils.booleans:TRUTHY_STRINGS").await?,
            &token,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if contains(
            world,
            &world.look_up("utils.booleans:FALSY_STRINGS").await?,
            &token,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::None)
    })
}

/// `utils.booleans:parse_bool`
fn parse_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(value.clone());
        }
        if world
            .is_instance(&value, &world.name("builtins:int")?)
            .await?
        {
            return Ok(Val::Bool(!equal(world, &value, &Val::Int(0)).await?));
        }
        if world
            .is_instance(&value, &world.name("builtins:float")?)
            .await?
        {
            return Ok(
                if world
                    .is_true(&call(world, "math:isnan", Args::new([value.clone()])).await?)
                    .await?
                {
                    default.clone()
                } else {
                    Val::Bool(!equal(world, &value, &Val::Int(0)).await?)
                },
            );
        }
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            let parsed = call(
                world,
                "utils.booleans:parse_bool_token",
                Args::new([value.clone()]),
            )
            .await?;
            return Ok(if parsed.is_none() {
                default.clone()
            } else {
                parsed.clone()
            });
        }
        Ok(default.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("utils.booleans:parse_bool_token", parse_bool_token),
    code!("utils.booleans:parse_bool", parse_bool),
];
