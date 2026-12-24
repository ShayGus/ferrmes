//! `hermes_cli.colors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.colors:should_use_color`
fn should_use_color(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if (!call(world, "os:environ.get", Args::new([text("NO_COLOR")]))
            .await?
            .is_none())
            || (equal(
                world,
                &call(world, "os:environ.get", Args::new([text("TERM")])).await?,
                &text("dumb"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([call(world, "sys:stdout.isatty", Args::default()).await?]),
        )
        .await
    })
}

/// `hermes_cli.colors:color`
fn color(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let codes = locals.take("codes");
        if !(world
            .is_true(&call(world, "hermes_cli.colors:should_use_color", Args::default()).await?)
            .await?)
        {
            return Ok(text_.clone());
        }
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world
                    .call(&text(""), "join", Args::new([codes.clone()]))
                    .await?,
                &text_,
            )
            .await?,
            &world
                .get(&world.look_up("hermes_cli.colors:Colors").await?, "RESET")
                .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.colors:should_use_color", should_use_color),
    code!("hermes_cli.colors:color", color),
];
