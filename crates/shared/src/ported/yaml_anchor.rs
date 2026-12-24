//! `ruamel.yaml.anchor` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.anchor:Anchor.__init__`
fn anchor_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "value", Val::None).await?;
        world.set(&this, "always_dump", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.anchor:Anchor.__repr__`
fn anchor_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ad = if world
            .is_true(&world.get(&this, "always_dump").await?)
            .await?
        {
            text(", (always dump)")
        } else {
            text("")
        };
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Anchor(");
            shown_1 += &shown(world, &world.get(&this, "value").await?, 'r', "").await?;
            shown_1 += &shown(world, &ad, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.anchor:Anchor.__init__", anchor_init),
    code!("ruamel.yaml.anchor:Anchor.__repr__", anchor_repr),
];
