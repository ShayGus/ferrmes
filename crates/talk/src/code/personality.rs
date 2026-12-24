//! `hermes_cli.personality` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.personality:_get`
fn get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let keys = locals.take("keys");
        let default = locals.take("default");
        let mut node = cfg.clone();
        let mut each_1 = Each::of(world, &keys).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if !(world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &node, &key).await?)
            {
                return Ok(default.clone());
            }
            node = item(world, &node, &key).await?;
        }
        Ok(node.clone())
    })
}

pub(super) static NAMES: Names = &[code!("hermes_cli.personality:_get", get)];
