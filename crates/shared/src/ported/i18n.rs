//! `agent.i18n` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.i18n:_flatten_into`
fn flatten_into(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let prefix = locals.take("prefix");
        let out = locals.take("out");
        world
            .call(
                &world.look_up("agent.i18n:i18n_layers").await?,
                "flatten",
                Args::new([node.clone(), prefix.clone(), out.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!("agent.i18n:_flatten_into", flatten_into)];
