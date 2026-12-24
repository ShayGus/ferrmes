//! `persistence.conversation.sessions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.conversation.sessions:is_automatic_end_reason`
fn is_automatic_end_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&reason, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &world
                            .look_up("persistence.conversation.sessions:AUTOMATIC_END_REASONS")
                            .await?,
                        &reason,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `persistence.conversation.sessions:is_explicit_close_reason`
fn is_explicit_close_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "persistence.conversation.sessions:is_automatic_end_reason",
                        Args::new([reason.clone()]),
                    )
                    .await?,
                )
                .await?)
                && (!equal(
                    world,
                    &reason,
                    &world
                        .look_up("persistence.conversation.sessions:END_REASON_COMPRESSION")
                        .await?,
                )
                .await?)
                && (!contains(
                    world,
                    &world
                        .look_up("persistence.conversation.sessions:BOUNDARY_END_REASONS")
                        .await?,
                    &reason,
                )
                .await?),
        ))
    })
}

/// `persistence.conversation.sessions:bound_activity_description`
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
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            &world
                .look_up("persistence.conversation.sessions:ACTIVITY_DESCRIPTION_MAX")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(text_.clone());
        }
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
                            .look_up("persistence.conversation.sessions:ACTIVITY_DESCRIPTION_MAX")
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
        .await
    })
}

/// `persistence.conversation.sessions:normalize_activity_provenance`
fn normalize_activity_provenance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provenance = locals.take("provenance");
        let value = world
            .call(
                &{
                    let first_1 = provenance.clone();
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
            if contains(
                world,
                &world
                    .look_up("persistence.conversation.sessions:ACTIVITY_PROVENANCES")
                    .await?,
                &value,
            )
            .await?
            {
                value.clone()
            } else {
                world
                    .look_up("persistence.conversation.sessions:ACTIVITY_PROVENANCE_UNKNOWN")
                    .await?
            },
        )
    })
}

/// `persistence.conversation.sessions:workspace_key`
fn workspace_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok({
            let first_3 = world
                .call(
                    &{
                        let first_4 = world
                            .call(&row, "get", Args::new([text("git_repo_root")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_1 = world
                        .call(
                            &{
                                let first_2 =
                                    world.call(&row, "get", Args::new([text("cwd")])).await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                }
            }
        })
    })
}

/// `persistence.conversation.sessions:parse_model_config`
fn parse_model_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = locals.take("raw");
        if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&raw, "strip", Args::default()).await?)
                .await?
        {
            let mut done_1 = block(async {
                raw = call(world, "json:loads", Args::new([raw.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.look_up("json:JSONDecodeError").await?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(NewDict::default().done()));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(
            if world
                .is_instance(
                    &raw,
                    &world
                        .look_up("persistence.conversation.sessions:Mapping")
                        .await?,
                )
                .await?
            {
                call(world, "builtins:dict", Args::new([raw.clone()])).await?
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `persistence.conversation.sessions:is_corrupt_model_config`
fn is_corrupt_model_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&raw, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            call(world, "json:loads", Args::new([raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.conversation.sessions:session_yolo_enabled`
fn session_yolo_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_config = locals.take("model_config");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &call(
                        world,
                        "persistence.conversation.sessions:parse_model_config",
                        Args::new([model_config.clone()]),
                    )
                    .await?,
                    "get",
                    Args::new([world
                        .look_up("persistence.conversation.sessions:YOLO_KEY")
                        .await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.conversation.sessions:sanitize_title`
fn sanitize_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        if !world.is_true(&title).await? {
            return Ok(Val::None);
        }
        let mut cleaned = world.call(&world.look_up("persistence.conversation.sessions:_TITLE_INVISIBLE_RE").await?, "sub", Args::new([text(""), world.call(&world.look_up("persistence.conversation.sessions:_TITLE_CONTROL_RE").await?, "sub", Args::new([text(""), world.call(&world.look_up("persistence.conversation.sessions:_TITLE_SURROGATE_RE").await?, "sub", Args::new([text("�"), title.clone()])).await?])).await?])).await?;
        cleaned = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([text("\\s+"), text(" "), cleaned.clone()]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&cleaned).await? {
            return Ok(Val::None);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
            &world
                .look_up("persistence.conversation.sessions:MAX_TITLE_LENGTH")
                .await?,
            std::cmp::Ordering::is_gt,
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
                        shown_1.push_str("Title too long (");
                        shown_1 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" chars, max ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("persistence.conversation.sessions:MAX_TITLE_LENGTH")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(cleaned.clone())
    })
}

/// `persistence.conversation.sessions:TitleConflict.__init__`
fn title_conflict_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let title = locals.take("title");
        let holder = locals.take("holder");
        world.set(&this, "title", title.clone()).await?;
        world.set(&this, "holder", holder.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.conversation.sessions:TitleConflict"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("session_title"), title.clone()]),
            )
            .await?;
        world
            .set(
                &this,
                "args",
                Val::tuple([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Title '");
                    shown_1 += &shown(world, &title, ' ', "").await?;
                    shown_1.push_str("' is already in use by session ");
                    shown_1 += &shown(world, &holder, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.conversation.sessions:CanonicalTitleLocked.__init__`
fn canonical_title_locked_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        world.set(&this, "session_id", session_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.conversation.sessions:CanonicalTitleLocked"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    text("session"),
                    call(world, "builtins:str", Args::new([session_id.clone()])).await?,
                ]),
            )
            .await?;
        world.set(&this, "args", Val::tuple([text("This is the bot's canonical Bot Chat — its name is its identity, and renaming it would orphan the conversation. To start fresh, create a new bot instead.")])).await?;
        Ok(Val::None)
    })
}

/// `persistence.conversation.sessions:SessionExists.__init__`
fn session_exists_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let existing = locals.take("existing");
        world.set(&this, "existing", existing.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.conversation.sessions:SessionExists"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    text("session"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&existing, "session_id").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        world
            .set(&this, "args", Val::tuple([text("Session already exists")]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.conversation.sessions:NewSession.__post_init__`
fn new_session_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "session_id").await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("NewSession.session_id must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if !(world.is_true(&world.get(&this, "source").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("NewSession.source must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if (!is_same(
            &world.get(&this, "lineage_kind").await?,
            &world
                .get(
                    &world
                        .look_up("persistence.conversation.sessions:SessionLineageKind")
                        .await?,
                    "NONE",
                )
                .await?,
        )) && !(world
            .is_true(&world.get(&this, "parent_session_id").await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("lineage_kind ");
                        shown_1 += &shown(
                            world,
                            &world.get(&this, "lineage_kind.value").await?,
                            'r',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" requires parent_session_id");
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

/// `persistence.conversation.sessions:SessionRecord.as_session_row`
fn session_record_as_session_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1
                .all(
                    &world.call(&this, "_row_cells", Args::default()).await?,
                    world,
                )
                .await?;
            new_1
                .all(
                    &world.call(&this, "_marker_cells", Args::default()).await?,
                    world,
                )
                .await?;
            new_1.done()
        })
    })
}

/// `persistence.conversation.sessions:SessionRecord._row_cells`
fn session_record_row_cells(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let compact = locals.take("compact");
        let cells = {
            let new_1 = NewDict::default();
            new_1.put(
                text("id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "session_id").await?]),
                )
                .await?,
            );
            new_1.put(text("origin_json"), world.get(&this, "origin_json").await?);
            new_1.put(
                text("expiry_finalized"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "expiry_finalized").await?]),
                )
                .await?,
            );
            new_1.put(
                text("model_config"),
                world.get(&this, "model_config_json").await?,
            );
            new_1.put(
                text("title_source"),
                if world.get(&this, "title_source").await?.is_none() {
                    Val::None
                } else {
                    world.get(&this, "title_source.value").await?
                },
            );
            new_1.put(
                text("archived"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "archived").await?]),
                )
                .await?,
            );
            new_1.put(
                text("auto_archived"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "auto_archived").await?]),
                )
                .await?,
            );
            new_1.put(
                text("pinned"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "pinned").await?]),
                )
                .await?,
            );
            new_1.put(
                text("hidden"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "hidden").await?]),
                )
                .await?,
            );
            new_1.put(text("tool_names"), world.get(&this, "tool_names").await?);
            new_1.done()
        };
        Ok({
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("persistence.conversation.sessions:SESSION_ROW_COLUMNS")
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let column = thing_4;
                if !(!(world.is_true(&compact).await?
                    && (contains(
                        world,
                        &world
                            .look_up("persistence.conversation.sessions:COMPACT_EXCLUDED_COLUMNS")
                            .await?,
                        &column,
                    )
                    .await?)))
                {
                    continue;
                }
                new_2.put(
                    column.clone(),
                    if contains(world, &cells, &column).await? {
                        item(world, &cells, &column).await?
                    } else {
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), column.clone()]),
                        )
                        .await?
                    },
                );
            }
            new_2.done()
        })
    })
}

/// `persistence.conversation.sessions:SessionRecord._marker_cells`
fn session_record_marker_cells(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let markers = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("_reset_from"), world.get(&this, "reset_from").await?]),
                    Val::tuple([
                        text("_branched_from"),
                        world.get(&this, "branched_from").await?,
                    ]),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !world.is_true(&value).await? {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        if !world.get(&this, "fork_after_row_id").await?.is_none() {
            put_item(
                world,
                &markers,
                &text("fork_after_row_id"),
                world.get(&this, "fork_after_row_id").await?,
            )
            .await?;
        }
        if world
            .is_instance(
                &world.get(&this, "model_config").await?,
                &world
                    .look_up("persistence.conversation.sessions:Mapping")
                    .await?,
            )
            .await?
            && matches!(
                world
                    .call(
                        &world.get(&this, "model_config").await?,
                        "get",
                        Args::new([text("_voice_chat")])
                    )
                    .await?,
                Val::Bool(true)
            )
        {
            put_item(world, &markers, &text("_voice_chat"), Val::Bool(true)).await?;
        }
        Ok(markers.clone())
    })
}

/// `persistence.conversation.sessions:SessionWindow.__post_init__`
fn session_window_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ((!world.get(&this, "limit").await?.is_none())
            && (ordered(
                world,
                &world.get(&this, "limit").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_lt,
            )
            .await?))
            || (ordered(
                world,
                &world.get(&this, "offset").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("SessionWindow needs limit >= 0 and offset >= 0, got ");
                        shown_1 +=
                            &shown(world, &world.get(&this, "limit").await?, ' ', "").await?;
                        shown_1.push_str(", ");
                        shown_1 +=
                            &shown(world, &world.get(&this, "offset").await?, ' ', "").await?;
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

/// `persistence.conversation.sessions:SessionListEntry.as_list_row`
fn session_list_entry_as_list_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let row = world.call(&this, "_head_cells", Args::default()).await?;
        if !world.get(&this, "lineage_root_id").await?.is_none() {
            put_item(
                world,
                &row,
                &text("_lineage_root_id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "lineage_root_id").await?]),
                )
                .await?,
            )
            .await?;
            put_item(
                world,
                &row,
                &text("_lineage_ids"),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 =
                        Each::of(world, &world.get(&this, "lineage_ids").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let sid = thing_3;
                        all_1.push(call(world, "builtins:str", Args::new([sid.clone()])).await?);
                    }
                    all_1
                }),
            )
            .await?;
            put_item(
                world,
                &row,
                &text("continuation_kind"),
                world.get(&this, "continuation_kind").await?,
            )
            .await?;
        } else if world
            .is_true(&world.get(&this, "lineage_ids").await?)
            .await?
        {
            put_item(
                world,
                &row,
                &text("_lineage_ids"),
                list({
                    let mut all_4 = Vec::new();
                    let mut each_5 =
                        Each::of(world, &world.get(&this, "lineage_ids").await?).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let sid = thing_6;
                        all_4.push(call(world, "builtins:str", Args::new([sid.clone()])).await?);
                    }
                    all_4
                }),
            )
            .await?;
        }
        put_item(
            world,
            &row,
            &text("unread"),
            world.get(&this, "unread").await?,
        )
        .await?;
        Ok(row.clone())
    })
}

/// `persistence.conversation.sessions:SessionListEntry._head_cells`
fn session_list_entry_head_cells(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let extra = locals.take("extra");
        let row = {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &world
                        .call(
                            &world.get(&this, "session").await?,
                            "_row_cells",
                            Args::default().with("compact", world.get(&this, "compact").await?),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_1
                .all(
                    &call(world, "builtins:dict", Args::new([extra.clone()])).await?,
                    world,
                )
                .await?;
            new_1.put(text("last_active"), world.get(&this, "last_active").await?);
            new_1
                .all(
                    &world
                        .call(
                            &world.get(&this, "session").await?,
                            "_marker_cells",
                            Args::default(),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_1.put(text("preview"), world.get(&this, "preview").await?);
            new_1.done()
        };
        if world
            .is_true(&world.get(&this, "first_branch_message").await?)
            .await?
        {
            put_item(
                world,
                &row,
                &text("first_branch_message"),
                world.get(&this, "first_branch_message").await?,
            )
            .await?;
        }
        Ok(row.clone())
    })
}

/// `persistence.conversation.sessions:CronRunEntry.as_cron_row`
fn cron_run_entry_as_cron_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1
                .all(
                    &world
                        .call(
                            &world.get(&this, "entry").await?,
                            "_head_cells",
                            Args::new([Val::tuple([
                                text("cron_execution_id"),
                                world.get(&this, "cron_execution_id").await?,
                            ])]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_1.put(text("cron_job_id"), world.get(&this, "cron_job_id").await?);
            new_1.done()
        })
    })
}

/// `persistence.conversation.sessions:BotChatHead.resolve`
fn bot_chat_head_resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let session_id = locals.take("session_id");
        let lineage_owner = locals.take("lineage_owner");
        let current_segments = locals.take("current_segments");
        let owner = world
            .call(&lineage_owner, "__call__", Args::new([session_id.clone()]))
            .await?;
        world
            .call(
                &cls,
                "__call__",
                Args::new([
                    owner.clone(),
                    world
                        .call(
                            &world
                                .call(
                                    &current_segments,
                                    "__call__",
                                    Args::new([list(vec![owner.clone()])]),
                                )
                                .await?,
                            "get",
                            Args::new([owner.clone(), session_id.clone()]),
                        )
                        .await?,
                ]),
            )
            .await
    })
}

/// `persistence.conversation.sessions:BotChatHead.matches`
fn bot_chat_head_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        Ok(Val::Bool(
            (equal(
                world,
                &world.get(&this, "owner").await?,
                &world.get(&other, "owner").await?,
            )
            .await?)
                || (equal(
                    world,
                    &world.get(&this, "tip").await?,
                    &world.get(&other, "tip").await?,
                )
                .await?),
        ))
    })
}

/// `persistence.conversation.sessions:BotChatHead.display_title`
fn bot_chat_head_display_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root_title = locals.take("root_title");
        let end_reason = locals.take("end_reason");
        let tip_title = locals.take("tip_title");
        Ok({
            let first_1 = if equal(
                world,
                &end_reason,
                &world
                    .look_up("persistence.conversation.sessions:END_REASON_COMPRESSION")
                    .await?,
            )
            .await?
            {
                tip_title.clone()
            } else {
                root_title.clone()
            };
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        })
    })
}

/// `persistence.conversation.sessions:RecentBrowseQuery.__post_init__`
fn recent_browse_query_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let limit = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "limit").await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut candidate = if !world.get(&this, "candidate_limit").await?.is_none() {
            world.get(&this, "candidate_limit").await?
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(128),
                    op(world, Op::Mul, &limit, &Val::Int(8)).await?,
                ]),
            )
            .await?
        };
        candidate = call(
            world,
            "builtins:max",
            Args::new([
                limit.clone(),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        call(world, "builtins:int", Args::new([candidate.clone()])).await?,
                        world
                            .look_up(
                                "persistence.conversation.sessions:RECENT_BROWSE_CANDIDATE_CAP",
                            )
                            .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut lineage = if !world.get(&this, "lineage_limit").await?.is_none() {
            world.get(&this, "lineage_limit").await?
        } else {
            call(
                world,
                "builtins:min",
                Args::new([
                    world
                        .look_up("persistence.conversation.sessions:RECENT_BROWSE_LINEAGE_CAP")
                        .await?,
                    op(world, Op::Mul, &candidate, &Val::Int(8)).await?,
                ]),
            )
            .await?
        };
        lineage = call(
            world,
            "builtins:max",
            Args::new([
                candidate.clone(),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        call(world, "builtins:int", Args::new([lineage.clone()])).await?,
                        world
                            .look_up("persistence.conversation.sessions:RECENT_BROWSE_LINEAGE_CAP")
                            .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("limit"), limit.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([
                this.clone(),
                text("timeout_seconds"),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.0),
                        call(
                            world,
                            "builtins:float",
                            Args::new([world.get(&this, "timeout_seconds").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("candidate_limit"), candidate.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("lineage_limit"), lineage.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.conversation.sessions:RuntimeLock.as_mapping`
fn runtime_lock_as_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("provider"), {
                let first_2 = world.get(&this, "provider").await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            });
            new_1.put(text("model"), {
                let first_3 = world.get(&this, "model").await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            });
            new_1.put(
                text("model_options"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([{
                        let first_4 = world.get(&this, "model_options").await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            NewDict::default().done()
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(text("route_source"), {
                let first_5 = world.get(&this, "route_source").await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("")
                }
            });
            new_1.put(
                text("confirmed"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "confirmed").await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.conversation.sessions:ReplaceSessionConfig.__post_init__`
fn replace_session_config_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (!world.get(&this, "model").await?.is_none())
            && !(world.is_true(&world.get(&this, "model").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("ReplaceSessionConfig.model must be None or non-empty")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.sessions:SessionRepository.create`
fn session_repository_create(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.create_exclusive`
fn session_repository_create_exclusive(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.end`
fn session_repository_end(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.reopen`
fn session_repository_reopen(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.retire_undrained_queue_rows`
fn session_repository_retire_undrained_queue_rows(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.promote_to_reset`
fn session_repository_promote_to_reset(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.reopen_if_explicitly_closed`
fn session_repository_reopen_if_explicitly_closed(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.discard_unadmitted`
fn session_repository_discard_unadmitted(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_title`
fn session_repository_set_title(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_auto_title`
fn session_repository_set_auto_title(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_title_source`
fn session_repository_set_title_source(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.retitle_canonical_bot_chat`
fn session_repository_retitle_canonical_bot_chat(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.replace_session_config`
fn session_repository_replace_session_config(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.patch_model_config`
fn session_repository_patch_model_config(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.patch_model_config_at_tip`
fn session_repository_patch_model_config_at_tip(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.advance_onboarding_run`
fn session_repository_advance_onboarding_run(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.update_model`
fn session_repository_update_model(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_runtime_lock`
fn session_repository_set_runtime_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_yolo`
fn session_repository_set_yolo(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.update_system_prompt`
fn session_repository_update_system_prompt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.request_prompt_refresh`
fn session_repository_request_prompt_refresh(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.update_tool_pin`
fn session_repository_update_tool_pin(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.update_cwd`
fn session_repository_update_cwd(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.publish_git_metadata`
fn session_repository_publish_git_metadata(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_archived`
fn session_repository_set_archived(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_pinned`
fn session_repository_set_pinned(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_hidden`
fn session_repository_set_hidden(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.set_read`
fn session_repository_set_read(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.unarchive_recoverable`
fn session_repository_unarchive_recoverable(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.delete`
fn session_repository_delete(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.delete_many`
fn session_repository_delete_many(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.delete_if_empty`
fn session_repository_delete_if_empty(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.delete_empty`
fn session_repository_delete_empty(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.backfill_repo_roots`
fn session_repository_backfill_repo_roots(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.backfill_session_owners`
fn session_repository_backfill_session_owners(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.backfill_acp_session_cwds`
fn session_repository_backfill_acp_session_cwds(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.retag_worker_sessions`
fn session_repository_retag_worker_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.touch_activity`
fn session_repository_touch_activity(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.clear_activity_labels`
fn session_repository_clear_activity_labels(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.get`
fn session_repository_get(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.owns_session`
fn session_repository_owns_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.store_owner`
fn session_repository_store_owner(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.resolve_id`
fn session_repository_resolve_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.is_kanban_owned`
fn session_repository_is_kanban_owned(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.declared_scope_identity`
fn session_repository_declared_scope_identity(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.get_title`
fn session_repository_get_title(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.get_title_source`
fn session_repository_get_title_source(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.get_by_title`
fn session_repository_get_by_title(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.resolve_by_title`
fn session_repository_resolve_by_title(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.next_title_in_lineage`
fn session_repository_next_title_in_lineage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.title_holder`
fn session_repository_title_holder(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.title_by_id_or_key`
fn session_repository_title_by_id_or_key(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.get_model_config_value`
fn session_repository_get_model_config_value(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.session_ids_with_model_config_key`
fn session_repository_session_ids_with_model_config_key(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.recent_model_config_key_ids`
fn session_repository_recent_model_config_key_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.prompt_refresh_epoch`
fn session_repository_prompt_refresh_epoch(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.count_with_stored_prompt`
fn session_repository_count_with_stored_prompt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.delete_targets`
fn session_repository_delete_targets(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.is_empty_candidate`
fn session_repository_is_empty_candidate(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.count_empty`
fn session_repository_count_empty(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.list_sessions`
fn session_repository_list_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.previews_for`
fn session_repository_previews_for(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.search_sessions`
fn session_repository_search_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.list_row`
fn session_repository_list_row(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.summary`
fn session_repository_summary(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.records_created_surface`
fn session_repository_records_created_surface(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.last_active`
fn session_repository_last_active(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.search_by_id`
fn session_repository_search_by_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.count_sessions`
fn session_repository_count_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.count_at_least`
fn session_repository_count_at_least(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.count_by_source`
fn session_repository_count_by_source(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.lifecycle_statuses`
fn session_repository_lifecycle_statuses(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.descendants`
fn session_repository_descendants(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.roster_sessions`
fn session_repository_roster_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.list_gateway_sessions`
fn session_repository_list_gateway_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.list_recent_sessions`
fn session_repository_list_recent_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.list_cron_job_runs`
fn session_repository_list_cron_job_runs(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.cron_run_identity`
fn session_repository_cron_run_identity(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.list_skill_scaffolded_sessions`
fn session_repository_list_skill_scaffolded_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.list_unlinked_telegram_sessions`
fn session_repository_list_unlinked_telegram_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.distinct_session_cwds`
fn session_repository_distinct_session_cwds(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.live_listing_facts`
fn session_repository_live_listing_facts(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.first_session_started_at`
fn session_repository_first_session_started_at(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.longest_session_id`
fn session_repository_longest_session_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.sessions_in_workspace`
fn session_repository_sessions_in_workspace(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.picker_session_facts`
fn session_repository_picker_session_facts(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.sessions:SessionRepository.subagent_session_ids`
fn session_repository_subagent_session_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.conversation.sessions:is_automatic_end_reason",
        is_automatic_end_reason
    ),
    code!(
        "persistence.conversation.sessions:is_explicit_close_reason",
        is_explicit_close_reason
    ),
    code!(
        "persistence.conversation.sessions:bound_activity_description",
        bound_activity_description
    ),
    code!(
        "persistence.conversation.sessions:normalize_activity_provenance",
        normalize_activity_provenance
    ),
    code!(
        "persistence.conversation.sessions:workspace_key",
        workspace_key
    ),
    code!(
        "persistence.conversation.sessions:parse_model_config",
        parse_model_config
    ),
    code!(
        "persistence.conversation.sessions:is_corrupt_model_config",
        is_corrupt_model_config
    ),
    code!(
        "persistence.conversation.sessions:session_yolo_enabled",
        session_yolo_enabled
    ),
    code!(
        "persistence.conversation.sessions:sanitize_title",
        sanitize_title
    ),
    code!(
        "persistence.conversation.sessions:TitleConflict.__init__",
        title_conflict_init
    ),
    code!(
        "persistence.conversation.sessions:CanonicalTitleLocked.__init__",
        canonical_title_locked_init
    ),
    code!(
        "persistence.conversation.sessions:SessionExists.__init__",
        session_exists_init
    ),
    code!(
        "persistence.conversation.sessions:NewSession.__post_init__",
        new_session_post_init
    ),
    code!(
        "persistence.conversation.sessions:SessionRecord.as_session_row",
        session_record_as_session_row
    ),
    code!(
        "persistence.conversation.sessions:SessionRecord._row_cells",
        session_record_row_cells
    ),
    code!(
        "persistence.conversation.sessions:SessionRecord._marker_cells",
        session_record_marker_cells
    ),
    code!(
        "persistence.conversation.sessions:SessionWindow.__post_init__",
        session_window_post_init
    ),
    code!(
        "persistence.conversation.sessions:SessionListEntry.as_list_row",
        session_list_entry_as_list_row
    ),
    code!(
        "persistence.conversation.sessions:SessionListEntry._head_cells",
        session_list_entry_head_cells
    ),
    code!(
        "persistence.conversation.sessions:CronRunEntry.as_cron_row",
        cron_run_entry_as_cron_row
    ),
    code!(
        "persistence.conversation.sessions:BotChatHead.resolve",
        bot_chat_head_resolve
    ),
    code!(
        "persistence.conversation.sessions:BotChatHead.matches",
        bot_chat_head_matches
    ),
    code!(
        "persistence.conversation.sessions:BotChatHead.display_title",
        bot_chat_head_display_title
    ),
    code!(
        "persistence.conversation.sessions:RecentBrowseQuery.__post_init__",
        recent_browse_query_post_init
    ),
    code!(
        "persistence.conversation.sessions:RuntimeLock.as_mapping",
        runtime_lock_as_mapping
    ),
    code!(
        "persistence.conversation.sessions:ReplaceSessionConfig.__post_init__",
        replace_session_config_post_init
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.create",
        session_repository_create
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.create_exclusive",
        session_repository_create_exclusive
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.end",
        session_repository_end
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.reopen",
        session_repository_reopen
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.retire_undrained_queue_rows",
        session_repository_retire_undrained_queue_rows
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.promote_to_reset",
        session_repository_promote_to_reset
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.reopen_if_explicitly_closed",
        session_repository_reopen_if_explicitly_closed
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.discard_unadmitted",
        session_repository_discard_unadmitted
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_title",
        session_repository_set_title
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_auto_title",
        session_repository_set_auto_title
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_title_source",
        session_repository_set_title_source
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.retitle_canonical_bot_chat",
        session_repository_retitle_canonical_bot_chat
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.replace_session_config",
        session_repository_replace_session_config
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.patch_model_config",
        session_repository_patch_model_config
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.patch_model_config_at_tip",
        session_repository_patch_model_config_at_tip
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.advance_onboarding_run",
        session_repository_advance_onboarding_run
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.update_model",
        session_repository_update_model
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_runtime_lock",
        session_repository_set_runtime_lock
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_yolo",
        session_repository_set_yolo
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.update_system_prompt",
        session_repository_update_system_prompt
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.request_prompt_refresh",
        session_repository_request_prompt_refresh
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.update_tool_pin",
        session_repository_update_tool_pin
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.update_cwd",
        session_repository_update_cwd
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.publish_git_metadata",
        session_repository_publish_git_metadata
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_archived",
        session_repository_set_archived
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_pinned",
        session_repository_set_pinned
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_hidden",
        session_repository_set_hidden
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.set_read",
        session_repository_set_read
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.unarchive_recoverable",
        session_repository_unarchive_recoverable
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.delete",
        session_repository_delete
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.delete_many",
        session_repository_delete_many
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.delete_if_empty",
        session_repository_delete_if_empty
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.delete_empty",
        session_repository_delete_empty
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.backfill_repo_roots",
        session_repository_backfill_repo_roots
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.backfill_session_owners",
        session_repository_backfill_session_owners
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.backfill_acp_session_cwds",
        session_repository_backfill_acp_session_cwds
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.retag_worker_sessions",
        session_repository_retag_worker_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.touch_activity",
        session_repository_touch_activity
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.clear_activity_labels",
        session_repository_clear_activity_labels
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.get",
        session_repository_get
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.owns_session",
        session_repository_owns_session
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.store_owner",
        session_repository_store_owner
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.resolve_id",
        session_repository_resolve_id
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.is_kanban_owned",
        session_repository_is_kanban_owned
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.declared_scope_identity",
        session_repository_declared_scope_identity
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.get_title",
        session_repository_get_title
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.get_title_source",
        session_repository_get_title_source
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.get_by_title",
        session_repository_get_by_title
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.resolve_by_title",
        session_repository_resolve_by_title
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.next_title_in_lineage",
        session_repository_next_title_in_lineage
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.title_holder",
        session_repository_title_holder
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.title_by_id_or_key",
        session_repository_title_by_id_or_key
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.get_model_config_value",
        session_repository_get_model_config_value
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.session_ids_with_model_config_key",
        session_repository_session_ids_with_model_config_key
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.recent_model_config_key_ids",
        session_repository_recent_model_config_key_ids
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.prompt_refresh_epoch",
        session_repository_prompt_refresh_epoch
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.count_with_stored_prompt",
        session_repository_count_with_stored_prompt
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.delete_targets",
        session_repository_delete_targets
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.is_empty_candidate",
        session_repository_is_empty_candidate
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.count_empty",
        session_repository_count_empty
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.list_sessions",
        session_repository_list_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.previews_for",
        session_repository_previews_for
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.search_sessions",
        session_repository_search_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.list_row",
        session_repository_list_row
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.summary",
        session_repository_summary
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.records_created_surface",
        session_repository_records_created_surface
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.last_active",
        session_repository_last_active
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.search_by_id",
        session_repository_search_by_id
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.count_sessions",
        session_repository_count_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.count_at_least",
        session_repository_count_at_least
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.count_by_source",
        session_repository_count_by_source
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.lifecycle_statuses",
        session_repository_lifecycle_statuses
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.descendants",
        session_repository_descendants
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.roster_sessions",
        session_repository_roster_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.list_gateway_sessions",
        session_repository_list_gateway_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.list_recent_sessions",
        session_repository_list_recent_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.list_cron_job_runs",
        session_repository_list_cron_job_runs
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.cron_run_identity",
        session_repository_cron_run_identity
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.list_skill_scaffolded_sessions",
        session_repository_list_skill_scaffolded_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.list_unlinked_telegram_sessions",
        session_repository_list_unlinked_telegram_sessions
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.distinct_session_cwds",
        session_repository_distinct_session_cwds
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.live_listing_facts",
        session_repository_live_listing_facts
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.first_session_started_at",
        session_repository_first_session_started_at
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.longest_session_id",
        session_repository_longest_session_id
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.sessions_in_workspace",
        session_repository_sessions_in_workspace
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.picker_session_facts",
        session_repository_picker_session_facts
    ),
    code!(
        "persistence.conversation.sessions:SessionRepository.subagent_session_ids",
        session_repository_subagent_session_ids
    ),
];
