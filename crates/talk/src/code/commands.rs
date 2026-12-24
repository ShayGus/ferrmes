//! `hermes_cli.commands` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.commands:__getattr__`
fn getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let localized = world
            .call(
                &world
                    .look_up("hermes_cli.commands:_LAZY_LOCALIZED_TABLES")
                    .await?,
                "get",
                Args::new([name.clone()]),
            )
            .await?;
        if localized.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AttributeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("module ");
                        shown_1 += &shown(world, &text("hermes_cli.commands"), 'r', "").await?;
                        shown_1.push_str(" has no attribute ");
                        shown_1 += &shown(world, &name, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.call(&localized, "__call__", Args::default()).await
    })
}

pub(super) static NAMES: Names = &[code!("hermes_cli.commands:__getattr__", getattr)];
