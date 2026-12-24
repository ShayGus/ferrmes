//! `cron.blueprint_plugins` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.blueprint_plugins:_text`
fn text_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&value, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str(" must be a non-empty string");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.call(&value, "strip", Args::default()).await
    })
}

pub(super) static NAMES: Names = &[code!("cron.blueprint_plugins:_text", text_)];
