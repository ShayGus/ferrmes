//! `cron.blueprint_catalog` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.blueprint_catalog:BlueprintSlot.__post_init__`
fn blueprint_slot_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !contains(
            world,
            &world.look_up("cron.blueprint_catalog:_SLOT_TYPES").await?,
            &world.get(&this, "type").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown slot type ");
                        shown_1 += &shown(world, &world.get(&this, "type").await?, 'r', "").await?;
                        shown_1.push_str(" (slot ");
                        shown_1 += &shown(world, &world.get(&this, "name").await?, ' ', "").await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `cron.blueprint_catalog:<lambda>:94`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = locals.take("default");
        Ok(call(
            world,
            "cron.blueprint_catalog:BlueprintSlot",
            Args::default()
                .with("name", text("time"))
                .with("type", text("time"))
                .with("label", text("What time?"))
                .with("default", default.clone())
                .with("help", text("24h local time, e.g. 08:00")),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.blueprint_catalog:BlueprintSlot.__post_init__",
        blueprint_slot_post_init
    ),
    code!("cron.blueprint_catalog:<lambda>:94", lambda),
];
