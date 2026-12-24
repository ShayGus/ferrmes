//! `session_rules.hosted_tasks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.hosted_tasks:validate_task_input`
fn validate_task_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:set", Args::new([value.clone()])).await?,
                &set(world, vec![text("watermark"), text("event_seqs")]).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid task input context")]),
                )
                .await?,
            )
            .await);
        }
        let watermark = item(world, &value, &text("watermark")).await?;
        let seqs = item(world, &value, &text("event_seqs")).await?;
        if (!is_same(
            &call(world, "builtins:type", Args::new([watermark.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(world, &watermark, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid task input watermark")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(&seqs, &world.name("builtins:list")?)
            .await?)
            || !('compare: {
                let side_3 = Val::Int(1);
                let side_1 = call(world, "builtins:len", Args::new([seqs.clone()])).await?;
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = world
                    .look_up("session_rules.hosted_tasks:MAX_TASK_INPUT_EVENTS")
                    .await?;
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("task input context exceeded its bound")]),
                )
                .await?,
            )
            .await);
        }
        let mut previous = watermark.clone();
        let mut each_4 = Each::of(world, &seqs).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let seq = thing_5;
            if (!is_same(
                &call(world, "builtins:type", Args::new([seq.clone()])).await?,
                &world.name("builtins:int")?,
            )) || !('compare: {
                let side_8 = previous.clone();
                let side_6 = seq.clone();
                if !(ordered(world, &side_8, &side_6, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_7 = op(
                    world,
                    Op::Sub,
                    &op(world, Op::Pow, &Val::Int(2), &Val::Int(63)).await?,
                    &Val::Int(1),
                )
                .await?;
                if !(ordered(world, &side_6, &side_7, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text(
                            "task input sequences must be increasing after the watermark",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            previous = seq.clone();
        }
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("watermark"), watermark.clone());
            new_9.put(
                text("event_seqs"),
                call(world, "builtins:list", Args::new([seqs.clone()])).await?,
            );
            new_9.done()
        })
    })
}

/// `session_rules.hosted_tasks:validate_bound_task_manifest`
fn validate_bound_task_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&value).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_tasks:DriverValidationError",
                    Args::new([text("attachments must be a non-empty list")]),
                )
                .await?,
            )
            .await);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &value).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let item_ = thing_4;
                if !(world
                    .is_instance(
                        &item_,
                        &world.look_up("session_rules.hosted_tasks:Mapping").await?,
                    )
                    .await?)
                    || (!contains(world, &item_, &text("event_id")).await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_tasks:DriverValidationError",
                    Args::new([text("task attachment requires event_id")]),
                )
                .await?,
            )
            .await);
        }
        let event_ids = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &value).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let item_ = thing_7;
                all_5.push(
                    call(
                        world,
                        "session_rules.hosted_tasks:_identifier",
                        Args::new([item(world, &item_, &text("event_id")).await?])
                            .with("label", text("attachment event_id")),
                    )
                    .await?,
                );
            }
            all_5
        });
        let mut manifest = Val::None;
        let mut done_8 = block(async {
            manifest = call(
                world,
                "session_rules.hosted_tasks:validate_task_manifest",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &value).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let item_ = thing_11;
                        all_9.push({
                            let new_12 = NewDict::default();
                            let mut each_13 = Each::of(
                                world,
                                &world.call(&item_, "items", Args::default()).await?,
                            )
                            .await?;
                            while let Some(thing_14) = each_13.next(world).await? {
                                let [part_15, part_16] = unpack(world, &thing_14).await?;
                                let key = part_15;
                                let val = part_16;
                                if !(!equal(world, &key, &text("event_id")).await?) {
                                    continue;
                                }
                                new_12.put(key.clone(), val.clone());
                            }
                            new_12.done()
                        });
                    }
                    all_9
                })]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_8 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_17.clone());
                done_8 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "session_rules.hosted_tasks:DriverValidationError",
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
        done_8?;
        Ok(list({
            let mut all_18 = Vec::new();
            let mut each_19 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([manifest.clone(), event_ids.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_20) = each_19.next(world).await? {
                let [part_21, part_22] = unpack(world, &thing_20).await?;
                let item_ = part_21;
                let event_id = part_22;
                all_18.push({
                    let new_23 = NewDict::default();
                    new_23.all(&item_, world).await?;
                    new_23.put(text("event_id"), event_id.clone());
                    new_23.done()
                });
            }
            all_18
        }))
    })
}

/// `session_rules.hosted_tasks:normalize_task_payload`
fn normalize_task_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_tasks:DriverValidationError",
                    Args::new([text("payload must be an object")]),
                )
                .await?,
            )
            .await);
        }
        let unknown_ = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([value.clone()])).await?,
                &world
                    .look_up("session_rules.hosted_tasks:_TASK_PAYLOAD_REQUIRED_FIELDS")
                    .await?,
            )
            .await?,
            &world
                .look_up("session_rules.hosted_tasks:_TASK_PAYLOAD_OPTIONAL_FIELDS")
                .await?,
        )
        .await?;
        let missing = op(
            world,
            Op::Sub,
            &world
                .look_up("session_rules.hosted_tasks:_TASK_PAYLOAD_REQUIRED_FIELDS")
                .await?,
            &call(world, "builtins:set", Args::new([value.clone()])).await?,
        )
        .await?;
        if world.is_true(&unknown_).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_tasks:DriverValidationError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown payload fields: ");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([unknown_.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&missing).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_tasks:DriverValidationError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("missing payload fields: ");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([missing.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let target_profile = call(
            world,
            "session_rules.hosted_tasks:_identifier",
            Args::new([item(world, &value, &text("target_profile")).await?])
                .with("label", text("target_profile")),
        )
        .await?;
        let prompt = call(
            world,
            "session_rules.hosted_tasks:text",
            Args::new([item(world, &value, &text("prompt")).await?])
                .with(
                    "error",
                    world
                        .look_up("session_rules.hosted_tasks:DriverValidationError")
                        .await?,
                )
                .with("label", text("prompt"))
                .with(
                    "max_bytes",
                    world
                        .look_up("session_rules.hosted_tasks:MAX_PROMPT_BYTES")
                        .await?,
                )
                .with("strip", Val::Bool(false)),
        )
        .await?;
        let source_event_seq = call(
            world,
            "session_rules.hosted_tasks:_bounded_int",
            Args::new([item(world, &value, &text("source_event_seq")).await?])
                .with(
                    "message",
                    text("source_event_seq must be a positive integer"),
                )
                .with("low", Val::Int(1)),
        )
        .await?;
        let normalized = {
            let new_3 = NewDict::default();
            new_3.put(text("target_profile"), target_profile.clone());
            new_3.put(text("prompt"), prompt.clone());
            new_3.put(text("source_event_seq"), source_event_seq.clone());
            new_3.done()
        };
        if contains(world, &value, &text("input_context")).await? {
            let mut done_4 = block(async {
                put_item(
                    world,
                    &normalized,
                    &text("input_context"),
                    call(
                        world,
                        "session_rules.hosted_tasks:validate_task_input",
                        Args::new([item(world, &value, &text("input_context")).await?]),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                    let exc = Val::from(error_5.clone());
                    done_4 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "session_rules.hosted_tasks:DriverValidationError",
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
            done_4?;
        }
        if contains(world, &value, &text("target_member_id")).await? {
            put_item(
                world,
                &normalized,
                &text("target_member_id"),
                call(
                    world,
                    "session_rules.hosted_tasks:_identifier",
                    Args::new([item(world, &value, &text("target_member_id")).await?])
                        .with("label", text("target_member_id")),
                )
                .await?,
            )
            .await?;
        }
        if contains(world, &value, &text("attachments")).await? {
            put_item(
                world,
                &normalized,
                &text("attachments"),
                call(
                    world,
                    "session_rules.hosted_tasks:validate_bound_task_manifest",
                    Args::new([item(world, &value, &text("attachments")).await?]),
                )
                .await?,
            )
            .await?;
        }
        if contains(world, &value, &text("lead_routing")).await? {
            if !matches!(
                item(world, &value, &text("lead_routing")).await?,
                Val::Bool(true)
            ) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_tasks:DriverValidationError",
                        Args::new([text("lead_routing must be true when present")]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(world, &normalized, &text("lead_routing"), Val::Bool(true)).await?;
        }
        let encoded = call(
            world,
            "session_rules.hosted_tasks:compact_json",
            Args::new([normalized.clone()]),
        )
        .await?;
        Ok(Val::tuple([
            normalized.clone(),
            encoded.clone(),
            world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(&encoded, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.hosted_tasks:validate_task_input",
        validate_task_input
    ),
    code!(
        "session_rules.hosted_tasks:validate_bound_task_manifest",
        validate_bound_task_manifest
    ),
    code!(
        "session_rules.hosted_tasks:normalize_task_payload",
        normalize_task_payload
    ),
];
