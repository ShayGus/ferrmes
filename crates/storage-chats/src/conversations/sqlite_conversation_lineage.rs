//! `persistence.sqlite.conversation.lineage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.__init__`
fn sqlite_lineage_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.publish_compression_child`
fn sqlite_lineage_repository_publish_compression_child(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let parent_session_id = locals.take("parent_session_id");
        let child = locals.take("child");
        let handoff = locals.take("handoff");
        let compression_lock_holder = locals.take("compression_lock_holder");
        let require_compression_lease = locals.take("require_compression_lease");
        let require_lease_refresh = locals.take("require_lease_refresh");
        let lease_ttl_seconds = locals.take("lease_ttl_seconds");
        let watermark = locals.take("watermark");
        let watermark_ceiling = locals.take("watermark_ceiling");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let messages = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &handoff).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let message = thing_3;
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.conversation.lineage:_message_dict",
                        Args::new([message.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let scope_4 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), parent_session_id.clone()]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            let mut done_6 = block(async {
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:publish_compression_child",
                    Args::new([holder.clone()])
                        .with("parent_session_id", parent_session_id.clone())
                        .with("child_session_id", world.get(&child, "session_id").await?)
                        .with("source", world.get(&child, "source").await?)
                        .with("messages", messages.clone())
                        .with("model", world.get(&child, "model").await?)
                        .with(
                            "model_config",
                            if !world.get(&child, "model_config").await?.is_none() {
                                call(
                                    world,
                                    "builtins:dict",
                                    Args::new([world.get(&child, "model_config").await?]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        )
                        .with("system_prompt", world.get(&child, "system_prompt").await?)
                        .with("cwd", world.get(&child, "cwd").await?)
                        .with("profile_name", world.get(&child, "profile_name").await?)
                        .with("compression_lock_holder", compression_lock_holder.clone())
                        .with(
                            "require_compression_lease",
                            require_compression_lease.clone(),
                        )
                        .with("require_lease_refresh", require_lease_refresh.clone())
                        .with("lease_ttl_seconds", lease_ttl_seconds.clone())
                        .with(
                            "watermark",
                            if !watermark.is_none() {
                                call(world, "builtins:int", Args::new([watermark.clone()])).await?
                            } else {
                                Val::None
                            },
                        )
                        .with(
                            "watermark_ceiling",
                            if !watermark_ceiling.is_none() {
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([watermark_ceiling.clone()]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        ),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &world.look_up("sqlite3:IntegrityError").await?,
                )
                .await?
                {
                    let exc = Val::from(error_7.clone());
                    done_6 = block(async {
                        if !contains(
                            world,
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            &text("sessions.id"),
                        )
                        .await?
                        {
                            return Err(error_7.clone());
                        }
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.lineage:Conflict",
                                Args::new([
                                    text("session"),
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([world.get(&child, "session_id").await?]),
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
                } else if takes(world, &error_7, &world.name("builtins:RuntimeError")?).await? {
                    let exc = Val::from(error_7.clone());
                    done_6 = block(async {
                        if !is_same(
                            &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                            &world.name("builtins:RuntimeError")?,
                        ) {
                            return Err(error_7.clone());
                        }
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.lineage:CompressionPublishRefused",
                                Args::new([
                                    parent_session_id.clone(),
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?,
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
            done_6?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &messages).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let message = thing_10;
                    all_8.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.lineage:_stamp",
                            Args::new([message.clone(), NewDict::default().done()]),
                        )
                        .await?,
                    );
                }
                all_8
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.reopen_orphaned_compression`
fn sqlite_lineage_repository_reopen_orphaned_compression(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:reopen_orphaned_compression_session",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.finalize_orphaned_compression_children`
fn sqlite_lineage_repository_finalize_orphaned_compression_children(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(call(world, "persistence.sqlite.conversation.lineage:finalize_orphaned_compression_sessions", Args::new([holder.clone()])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.stamp_legacy_compression_chains`
fn sqlite_lineage_repository_stamp_legacy_compression_chains(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:stamp_legacy_compression_chains",
                    Args::new([holder.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_fallback_streak`
fn sqlite_lineage_repository_set_compression_fallback_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let value = locals.take("value");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.lineage:set_compression_fallback_streak",
                Args::new([holder.clone(), session_id.clone(), value.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_ineffective_count`
fn sqlite_lineage_repository_set_compression_ineffective_count(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let value = locals.take("value");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.lineage:set_compression_ineffective_count",
                Args::new([holder.clone(), session_id.clone(), value.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_overload_streak`
fn sqlite_lineage_repository_set_compression_overload_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let value = locals.take("value");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.lineage:set_compression_overload_streak",
                Args::new([holder.clone(), session_id.clone(), value.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.increment_compression_overload_streak`
fn sqlite_lineage_repository_increment_compression_overload_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:increment_compression_overload_streak",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_recovery_deadline`
fn sqlite_lineage_repository_set_compression_recovery_deadline(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let deadline = locals.take("deadline");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.lineage:set_compression_recovery_deadline",
                Args::new([holder.clone(), session_id.clone(), deadline.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.tip`
fn sqlite_lineage_repository_tip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:SessionId",
                    Args::new([{
                        let first_3 = call(
                            world,
                            "persistence.sqlite.conversation.lineage:get_compression_tip",
                            Args::new([holder.clone(), session_id.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            session_id.clone()
                        }
                    }]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.lineage`
fn sqlite_lineage_repository_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.lineage:get_compression_lineage",
                                Args::new([holder.clone(), session_id.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.lineage:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.chain`
fn sqlite_lineage_repository_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.lineage:get_compression_chain",
                                Args::new([holder.clone(), session_id.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.lineage:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.conversation_root`
fn sqlite_lineage_repository_conversation_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:SessionId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.lineage:get_conversation_root",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.tool_rotation_root`
fn sqlite_lineage_repository_tool_rotation_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:SessionId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.lineage:get_tool_rotation_root",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.is_fork_child`
fn sqlite_lineage_repository_is_fork_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:is_explicit_fork_child",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.is_compression_child`
fn sqlite_lineage_repository_is_compression_child(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let child = locals.take("child");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let row = {
            let new_1 = NewDict::default();
            new_1.put(text("source"), world.get(&child, "source").await?);
            new_1.put(
                text("model_config"),
                world.get(&child, "model_config").await?,
            );
            new_1.put(
                text("parent_session_id"),
                world.get(&child, "parent_session_id").await?,
            );
            new_1.done()
        };
        let scope_2 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), world.get(&child, "session_id").await?]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:_is_compression_child_row",
                    Args::new([holder.clone(), row.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.resolve_resume_target`
fn sqlite_lineage_repository_resolve_resume_target(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:SessionId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.lineage:resolve_resume_session_id",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.resume_lineage_ids`
fn sqlite_lineage_repository_resume_lineage_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.lineage:_resume_lineage_ids",
                                Args::new([holder.clone(), session_id.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.lineage:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.delegated_child_lineage_ids`
fn sqlite_lineage_repository_delegated_child_lineage_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.lineage:transcript_lineage_ids",
                                Args::new([holder.clone(), session_id.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.lineage:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.delegate_descendant_ids`
fn sqlite_lineage_repository_delegate_descendant_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.lineage:delegate_descendant_ids",
                                Args::new([holder.clone(), session_id.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.lineage:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.current_segments`
fn sqlite_lineage_repository_current_segments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            found = call(
                world,
                "persistence.sqlite.conversation.lineage:session_current_segments",
                Args::new([
                    holder.clone(),
                    list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(world, &session_ids).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3
                                .push(call(world, "builtins:str", Args::new([sid.clone()])).await?);
                        }
                        all_3
                    }),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_6 = NewDict::default();
            let mut each_7 =
                Each::of(world, &world.call(&found, "items", Args::default()).await?).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let sid = part_9;
                let segment = part_10;
                new_6.put(
                    call(
                        world,
                        "persistence.sqlite.conversation.lineage:SessionId",
                        Args::new([sid.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "persistence.sqlite.conversation.lineage:SessionId",
                        Args::new([segment.clone()]),
                    )
                    .await?,
                );
            }
            new_6.done()
        })
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.ancestor_display_prefix`
fn sqlite_lineage_repository_ancestor_display_prefix(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut messages = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            messages = call(
                world,
                "persistence.sqlite.conversation.lineage:get_ancestor_display_prefix",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(world, "builtins:tuple", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &messages).await?;
while let Some(thing_5) = each_4.next(world).await? {
let message = thing_5;
all_3.push(world.call(&world.look_up("persistence.sqlite.conversation.lineage:ConversationMessage").await?, "from_openai_message", Args::new([message.clone()])).await?);
}
all_3 })])).await
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_fallback_streak`
fn sqlite_lineage_repository_compression_fallback_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:get_compression_fallback_streak",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_ineffective_count`
fn sqlite_lineage_repository_compression_ineffective_count(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:get_compression_ineffective_count",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_overload_streak`
fn sqlite_lineage_repository_compression_overload_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:get_compression_overload_streak",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_recovery_deadline`
fn sqlite_lineage_repository_compression_recovery_deadline(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.lineage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.lineage:get_compression_recovery_deadline",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.__init__",
        sqlite_lineage_repository_init
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.publish_compression_child",
        sqlite_lineage_repository_publish_compression_child
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.reopen_orphaned_compression",
        sqlite_lineage_repository_reopen_orphaned_compression
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.finalize_orphaned_compression_children",
        sqlite_lineage_repository_finalize_orphaned_compression_children
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.stamp_legacy_compression_chains",
        sqlite_lineage_repository_stamp_legacy_compression_chains
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_fallback_streak",
        sqlite_lineage_repository_set_compression_fallback_streak
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_ineffective_count",
        sqlite_lineage_repository_set_compression_ineffective_count
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_overload_streak",
        sqlite_lineage_repository_set_compression_overload_streak
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.increment_compression_overload_streak",
        sqlite_lineage_repository_increment_compression_overload_streak
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.set_compression_recovery_deadline",
        sqlite_lineage_repository_set_compression_recovery_deadline
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.tip",
        sqlite_lineage_repository_tip
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.lineage",
        sqlite_lineage_repository_lineage
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.chain",
        sqlite_lineage_repository_chain
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.conversation_root",
        sqlite_lineage_repository_conversation_root
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.tool_rotation_root",
        sqlite_lineage_repository_tool_rotation_root
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.is_fork_child",
        sqlite_lineage_repository_is_fork_child
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.is_compression_child",
        sqlite_lineage_repository_is_compression_child
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.resolve_resume_target",
        sqlite_lineage_repository_resolve_resume_target
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.resume_lineage_ids",
        sqlite_lineage_repository_resume_lineage_ids
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.delegated_child_lineage_ids",
        sqlite_lineage_repository_delegated_child_lineage_ids
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.delegate_descendant_ids",
        sqlite_lineage_repository_delegate_descendant_ids
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.current_segments",
        sqlite_lineage_repository_current_segments
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.ancestor_display_prefix",
        sqlite_lineage_repository_ancestor_display_prefix
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_fallback_streak",
        sqlite_lineage_repository_compression_fallback_streak
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_ineffective_count",
        sqlite_lineage_repository_compression_ineffective_count
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_overload_streak",
        sqlite_lineage_repository_compression_overload_streak
    ),
    code!(
        "persistence.sqlite.conversation.lineage:SQLiteLineageRepository.compression_recovery_deadline",
        sqlite_lineage_repository_compression_recovery_deadline
    ),
];
