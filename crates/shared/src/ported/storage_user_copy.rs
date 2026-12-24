//! `storage_user_copy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `storage_user_copy:error_type_name`
fn error_type_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let authorityrefusal = world
            .look_up("persistence.core.errors:AuthorityRefusal")
            .await?;
        let persistenceerror = world
            .look_up("persistence.core.errors:PersistenceError")
            .await?;
        if world.is_instance(&exc, &authorityrefusal).await? {
            return Ok(
                if equal(
                    world,
                    &world
                        .get(
                            &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                            "__module__",
                        )
                        .await?,
                    &world.get(&authorityrefusal, "__module__").await?,
                )
                .await?
                {
                    world
                        .look_up("storage_user_copy:_STORE_REFUSAL_NAME")
                        .await?
                } else {
                    world
                        .get(
                            &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                            "__name__",
                        )
                        .await?
                },
            );
        }
        if world.is_instance(&exc, &persistenceerror).await?
            && (!world.get(&exc, "__cause__").await?.is_none())
        {
            return world
                .get(
                    &call(
                        world,
                        "builtins:type",
                        Args::new([world.get(&exc, "__cause__").await?]),
                    )
                    .await?,
                    "__name__",
                )
                .await;
        }
        world
            .get(
                &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                "__name__",
            )
            .await
    })
}

/// `storage_user_copy:reserve_release_notice`
fn reserve_release_notice(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "storage_user_copy:disk_full_notice",
            Args::new([
                if world
                    .is_true(
                        &call(
                            world,
                            "storage_user_copy:no_space_at",
                            Args::new([call(
                                world,
                                "storage_user_copy:get_default_hermes_root",
                                Args::default(),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world
                        .look_up("storage_user_copy:_RESERVE_FREED_NOTHING")
                        .await?
                } else {
                    world.look_up("storage_user_copy:_RESERVE_RELEASED").await?
                },
            ]),
        )
        .await
    })
}

/// `storage_user_copy:says_disk_full`
fn says_disk_full(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let mut data = call(
            world,
            "builtins:getattr",
            Args::new([error.clone(), text("data"), Val::None]),
        )
        .await?;
        data = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            data.clone()
        } else {
            NewDict::default().done()
        };
        Ok({
            let first_3 = Val::Bool(
                equal(
                    world,
                    &world.call(&data, "get", Args::new([text("cause")])).await?,
                    &text("disk_full"),
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = call(
                        world,
                        "storage_user_copy:is_disk_full_error",
                        Args::new([error.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = Val::Bool(
                                equal(
                                    world,
                                    &world
                                        .call(&data, "get", Args::new([text("reason")]))
                                        .await?,
                                    &text("storage_unavailable"),
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                call(
                                    world,
                                    "storage_user_copy:no_space_at",
                                    Args::new([call(
                                        world,
                                        "storage_user_copy:get_hermes_home",
                                        Args::default(),
                                    )
                                    .await?]),
                                )
                                .await?
                            } else {
                                first_1
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `storage_user_copy:out_of_space`
fn out_of_space(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        Ok({
            let first_1 = call(
                world,
                "storage_user_copy:says_disk_full",
                Args::new([error.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "storage_user_copy:no_space_at",
                    Args::new([
                        call(world, "storage_user_copy:get_hermes_home", Args::default()).await?,
                    ]),
                )
                .await?
            }
        })
    })
}

/// `storage_user_copy:disk_full_notice`
fn disk_full_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let consequence = locals.take("consequence");
        let path = locals.take("path");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("The disk holding ");
            shown_1 += &shown(
                world,
                &{
                    let first_2 = path.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        call(
                            world,
                            "storage_user_copy:display_hermes_home",
                            Args::default(),
                        )
                        .await?
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" is full. ");
            shown_1 += &shown(world, &consequence, ' ', "").await?;
            shown_1.push_str(" Free some disk space: `hermes ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "storage_user_copy:profile_cli_selector",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1
                .push_str("worktree prune --emergency` reclaims what old Hermes worktrees hold.");
            Val::from(shown_1)
        })
    })
}

/// `storage_user_copy:unsaved_reply_notice`
fn unsaved_reply_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cause = locals.take("cause");
        let lost = text(
            "This reply was not saved, so resuming this session later would not bring it back.",
        );
        if equal(world, &cause, &text("disk")).await? {
            let home = call(
                world,
                "storage_user_copy:display_hermes_home",
                Args::default(),
            )
            .await?;
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &lost, ' ', "").await?;
                shown_1.push_str(" The disk holding ");
                shown_1 += &shown(world, &home, ' ', "").await?;
                shown_1.push_str(" is probably full: free some space (`hermes ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "storage_user_copy:profile_cli_selector",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("worktree prune --emergency` reclaims what old Hermes worktrees hold) or fix the permissions on ");
                shown_1 += &shown(world, &home, ' ', "").await?;
                shown_1.push_str("/state.db.");
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &lost, ' ', "").await?;
            shown_2.push_str(" Hermes could not write to the session history (");
            shown_2 += &shown(world, &cause, ' ', "").await?;
            shown_2.push_str("). Run `hermes ");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "storage_user_copy:profile_cli_selector",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("doctor`.");
            Val::from(shown_2)
        })
    })
}

/// `storage_user_copy:unsaved_exit_notice`
fn unsaved_exit_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cause = locals.take("cause");
        let [part_2, part_3] = unpack(
            world,
            &if equal(world, &cause, &text("disk")).await? {
                Val::tuple([text("the disk was full"), text("")])
            } else {
                Val::tuple([cause.clone(), {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" Run `hermes ");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "storage_user_copy:profile_cli_selector",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("doctor`.");
                    Val::from(shown_1)
                }])
            },
        )
        .await?;
        let why = part_2;
        let fix = part_3;
        Ok({
            let mut shown_4 = String::new();
            shown_4
                .push_str("No resume command this time: a reply in this session was not saved (");
            shown_4 += &shown(world, &why, ' ', "").await?;
            shown_4.push_str("), so resuming would come back without it.");
            shown_4 += &shown(world, &fix, ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `storage_user_copy:describe_storage_failure`
fn describe_storage_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        let value_1 = call(
            world,
            "storage_user_copy:classify_persistence_error",
            Args::new([exc_or_str.clone()]),
        )
        .await?;
        let mut key = value_1.clone();
        let mut cause = value_1.clone();
        if (contains(world, &Val::tuple([text("disk"), text("unknown")]), &cause).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "storage_user_copy:out_of_space",
                        Args::new([exc_or_str.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            let [part_2, part_3] =
                unpack(world, &Val::tuple([text("disk"), text("disk_full")])).await?;
            cause = part_2;
            key = part_3;
        }
        let [part_4, part_5, part_6] = unpack(
            world,
            &world
                .call(
                    &world.look_up("storage_user_copy:_STORAGE_FAILURES").await?,
                    "get",
                    Args::new([
                        key.clone(),
                        item(
                            world,
                            &world.look_up("storage_user_copy:_STORAGE_FAILURES").await?,
                            &text("unknown"),
                        )
                        .await?,
                    ]),
                )
                .await?,
        )
        .await?;
        let code_ = part_4;
        let gloss = part_5;
        let action = part_6;
        call(
            world,
            "storage_user_copy:StorageFailure",
            Args::default()
                .with("cause", cause.clone())
                .with("code", code_.clone())
                .with("gloss", gloss.clone())
                .with(
                    "action",
                    world
                        .call(
                            &action,
                            "replace",
                            Args::new([
                                text("{profile_arg}"),
                                call(
                                    world,
                                    "storage_user_copy:profile_cli_selector",
                                    Args::default(),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                ),
        )
        .await
    })
}

/// `storage_user_copy:storage_failure_details`
fn storage_failure_details(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        let limit = locals.take("limit");
        let text_ = world
            .call(
                &text(" "),
                "join",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = exc_or_str.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "split",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                text_.clone()
            } else {
                op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &item(
                                world,
                                &text_,
                                &slice(
                                    world,
                                    Val::None,
                                    op(world, Op::Sub, &limit, &Val::Int(3)).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "rstrip",
                            Args::default(),
                        )
                        .await?,
                    &text("..."),
                )
                .await?
            },
        )
    })
}

/// `storage_user_copy:set_last_init_error`
fn set_last_init_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let scope_1 = world
            .look_up("storage_user_copy:_last_init_error_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            put_global(world, "storage_user_copy", "_last_init_error", msg.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `storage_user_copy:get_last_init_error`
fn get_last_init_error(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world.look_up("storage_user_copy:_last_init_error").await
    })
}

/// `storage_user_copy:format_session_db_unavailable`
fn format_session_db_unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        let details = locals.take("details");
        let profile_arg = call(
            world,
            "storage_user_copy:profile_cli_selector",
            Args::default(),
        )
        .await?;
        let cause = call(
            world,
            "storage_user_copy:get_last_init_error",
            Args::default(),
        )
        .await?;
        if !world.is_true(&cause).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &prefix, ' ', "").await?;
                shown_1.push_str(". ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("storage_user_copy:_SESSION_DB_CONSEQUENCE")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" Run `hermes ");
                shown_1 += &shown(world, &profile_arg, ' ', "").await?;
                shown_1.push_str("doctor` to check the storage location.");
                Val::from(shown_1)
            });
        }
        let failure = call(
            world,
            "storage_user_copy:describe_storage_failure",
            Args::new([cause.clone()]),
        )
        .await?;
        let [part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world.get(&failure, "gloss").await?,
                world.get(&failure, "action").await?,
                text(""),
            ]),
        )
        .await?;
        let mut gloss = part_2;
        let mut action = part_3;
        let mut hint = part_4;
        if (!equal(
            world,
            &world.get(&failure, "code").await?,
            &text("disk_full"),
        )
        .await?)
            && {
                let mut found_7 = false;
                let mut each_9 = Each::of(
                    world,
                    &world
                        .look_up("storage_user_copy:_WAL_INCOMPAT_MARKERS")
                        .await?,
                )
                .await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let m = thing_10;
                    if (contains(
                        world,
                        &world.call(&cause, "lower", Args::default()).await?,
                        &m,
                    )
                    .await?)
                    {
                        found_7 = true;
                        break 'search_8;
                    }
                }
                found_7
            }
        {
            if equal(
                world,
                &world.get(&failure, "cause").await?,
                &text("unknown"),
            )
            .await?
            {
                let [part_5, part_6] = unpack(
                    world,
                    &Val::tuple([
                        world
                            .look_up("storage_user_copy:_NETWORK_DRIVE_GLOSS")
                            .await?,
                        world
                            .call(
                                &world
                                    .look_up("storage_user_copy:_NETWORK_DRIVE_ACTION")
                                    .await?,
                                "replace",
                                Args::new([text("{profile_arg}"), profile_arg.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                gloss = part_5;
                action = part_6;
            } else {
                hint = world
                    .look_up("storage_user_copy:_NETWORK_DRIVE_HINT")
                    .await?;
            }
        }
        let mut text_ = {
            let mut shown_11 = String::new();
            shown_11 += &shown(world, &prefix, ' ', "").await?;
            shown_11.push_str(": ");
            shown_11 += &shown(world, &gloss, ' ', "").await?;
            shown_11.push_str(". ");
            shown_11 += &shown(
                world,
                &world
                    .look_up("storage_user_copy:_SESSION_DB_CONSEQUENCE")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_11.push_str(" ");
            shown_11 += &shown(world, &action, ' ', "").await?;
            shown_11 += &shown(world, &hint, ' ', "").await?;
            Val::from(shown_11)
        };
        if world.is_true(&details).await? {
            text_ = change(world, Op::Add, &text_, &{
                let mut shown_12 = String::new();
                shown_12.push_str("\nDetails: ");
                shown_12 += &shown(
                    world,
                    &call(
                        world,
                        "storage_user_copy:storage_failure_details",
                        Args::new([cause.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_12)
            })
            .await?;
        }
        Ok(text_.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("storage_user_copy:error_type_name", error_type_name),
    code!(
        "storage_user_copy:reserve_release_notice",
        reserve_release_notice
    ),
    code!("storage_user_copy:says_disk_full", says_disk_full),
    code!("storage_user_copy:out_of_space", out_of_space),
    code!("storage_user_copy:disk_full_notice", disk_full_notice),
    code!(
        "storage_user_copy:unsaved_reply_notice",
        unsaved_reply_notice
    ),
    code!("storage_user_copy:unsaved_exit_notice", unsaved_exit_notice),
    code!(
        "storage_user_copy:describe_storage_failure",
        describe_storage_failure
    ),
    code!(
        "storage_user_copy:storage_failure_details",
        storage_failure_details
    ),
    code!("storage_user_copy:set_last_init_error", set_last_init_error),
    code!("storage_user_copy:get_last_init_error", get_last_init_error),
    code!(
        "storage_user_copy:format_session_db_unavailable",
        format_session_db_unavailable
    ),
];
