//! `session_rules.activity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.activity:bound_activity_description`
fn bound_activity_description(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let description = locals.take("description");
        let text_ = world
            .call(
                &{
                    let first_1 = description.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                &world
                    .look_up("session_rules.activity:ACTIVITY_DESCRIPTION_MAX")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                text_.clone()
            } else {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &text_,
                        &slice(
                            world,
                            Val::None,
                            op(
                                world,
                                Op::Sub,
                                &world
                                    .look_up("session_rules.activity:ACTIVITY_DESCRIPTION_MAX")
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("…"),
                )
                .await?
            },
        )
    })
}

/// `session_rules.activity:normalize_activity_provenance`
fn normalize_activity_provenance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provenance = locals.take("provenance");
        if world
            .is_instance(
                &provenance,
                &world
                    .look_up("session_rules.activity:ActivityProvenance")
                    .await?,
            )
            .await?
        {
            return Ok(provenance.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "session_rules.activity:ActivityProvenance",
                    Args::new([world
                        .call(
                            &{
                                let first_2 = provenance.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .get(
                                &world
                                    .look_up("session_rules.activity:ActivityProvenance")
                                    .await?,
                                "UNKNOWN",
                            )
                            .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.activity:bound_activity_description",
        bound_activity_description
    ),
    code!(
        "session_rules.activity:normalize_activity_provenance",
        normalize_activity_provenance
    ),
];
