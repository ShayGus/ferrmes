//! `plugins.platforms.whatsapp_cloud.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.whatsapp_cloud.adapter:<lambda>:120`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world
            .call(
                &{
                    let first_1 = world.call(&m, "get", Args::new([text("text")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("body")]),
            )
            .await?)
    })
}

/// `plugins.platforms.whatsapp_cloud.adapter:<lambda>:121`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world
            .call(
                &{
                    let first_1 = world.call(&m, "get", Args::new([text("button")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("text")]),
            )
            .await?)
    })
}

/// `plugins.platforms.whatsapp_cloud.adapter:<lambda>:122`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world
            .call(
                &call(
                    world,
                    "plugins.platforms.whatsapp_cloud.adapter:_interactive_inner",
                    Args::new([m.clone()]),
                )
                .await?,
                "get",
                Args::new([text("title")]),
            )
            .await?)
    })
}

/// `plugins.platforms.whatsapp_cloud.adapter:<lambda>:123`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let k = locals.take("k");
        Ok(world
            .call(
                &{
                    let first_1 = world.call(&m, "get", Args::new([k.clone()])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("caption")]),
            )
            .await?)
    })
}

/// `plugins.platforms.whatsapp_cloud.adapter:_interactive_setup`
fn interactive_setup(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run_whatsapp_cloud_setup = world
            .look_up("plugins.platforms.whatsapp_cloud.setup_wizard:run_whatsapp_cloud_setup")
            .await?;
        world
            .call(&run_whatsapp_cloud_setup, "__call__", Args::default())
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.whatsapp_cloud.adapter:<lambda>:120",
        lambda
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.adapter:<lambda>:121",
        lambda_2
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.adapter:<lambda>:122",
        lambda_3
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.adapter:<lambda>:123",
        lambda_4
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.adapter:_interactive_setup",
        interactive_setup
    ),
];
