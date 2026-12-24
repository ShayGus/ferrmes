//! `approval.slash_confirm` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `approval.slash_confirm:_is_stale`
fn is_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let timeout = locals.take("timeout");
        Ok(Val::Bool(
            ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([{
                            let first_1 = world
                                .call(&entry, "get", Args::new([text("created_at"), Val::Int(0)]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                )
                .await?,
                &timeout,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `approval.slash_confirm:_answer`
fn answer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world.call(&raw, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("approval.slash_confirm:_is_stale", is_stale),
    code!("approval.slash_confirm:_answer", answer),
];
