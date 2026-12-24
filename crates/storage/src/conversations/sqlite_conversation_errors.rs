//! `persistence.sqlite.conversation._errors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._errors:refusals`
fn refusals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let sid = call(
            world,
            "persistence.sqlite.conversation._errors:SessionId",
            Args::new([{
                let first_1 = session_id.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "persistence.sqlite.conversation._errors:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                locals.give(Val::None).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_2 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    if (is_same(
                        &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                        &world
                            .look_up("persistence.sqlite.conversation._errors:AuthorityRefusal")
                            .await?,
                    )) && (equal(
                        world,
                        &world.get(&exc, "reason").await?,
                        &text("unknown_execution"),
                    )
                    .await?)
                    {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation._errors:UnknownExecution",
                                Args::new([text("session"), sid.clone()]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    }
                    return Err(error_5.clone());
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._errors:SessionCompressionInProgressError",
                    )
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:CompressionInProgress",
                            Args::new([
                                sid.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:CompressionSessionBusyError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:CompressionBusy",
                            Args::new([
                                sid.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._errors:CompressionSessionClosedError",
                    )
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    let tip = {
                        let first_6 = if !holder.is_none() {
                            call(
                                world,
                                "persistence.sqlite.conversation._errors:get_compression_tip",
                                Args::new([holder.clone(), world.get(&exc, "session_id").await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        };
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            world.get(&exc, "session_id").await?
                        }
                    };
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:CompressionClosed",
                            Args::new([
                                call(
                                    world,
                                    "persistence.sqlite.conversation._errors:SessionId",
                                    Args::new([world.get(&exc, "session_id").await?]),
                                )
                                .await?,
                                call(
                                    world,
                                    "persistence.sqlite.conversation._errors:SessionId",
                                    Args::new([tip.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:SessionTurnLeaseLostError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:TurnLeaseLost",
                            Args::new([
                                sid.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:SessionActiveWriteGuardError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:SessionWriteGuarded",
                            Args::new([
                                sid.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:HeldRowRewrittenError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:HeldRowRewritten",
                            Args::new([
                                sid.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:PruneRowStaleError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:PruneRowStale",
                            Args::new([
                                sid.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:PruneRowUnresolvedError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:PruneRowUnresolved",
                            Args::new([
                                sid.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:SessionResumeTooLargeError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:ResumeTooLarge",
                            Args::new([
                                world.get(&exc, "message_count").await?,
                                world.get(&exc, "limit").await?,
                                world.get(&exc, "scope").await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:SessionExportTooLargeError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:ExportTooLarge",
                            Args::new([
                                call(
                                    world,
                                    "persistence.sqlite.conversation._errors:SessionId",
                                    Args::new([world.get(&exc, "session_id").await?]),
                                )
                                .await?,
                                world.get(&exc, "message_count").await?,
                                world.get(&exc, "limit").await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &world
                    .look_up("persistence.sqlite.conversation._errors:RewindTargetUnavailableError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._errors:RewindTargetUnavailable",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_2?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.conversation._errors:refusals",
    refusals
)];
