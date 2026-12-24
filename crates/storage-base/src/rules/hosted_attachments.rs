//! `session_rules.hosted_attachments` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.hosted_attachments:_attachment_id`
fn attachment_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || (world
                .call(
                    &world
                        .look_up("session_rules.hosted_attachments:_ATTACHMENT_ID_RE")
                        .await?,
                    "fullmatch",
                    Args::new([value.clone()]),
                )
                .await?
                .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("invalid attachment_id")]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `session_rules.hosted_attachments:_name`
fn name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachment name must be a string")]),
                )
                .await?,
            )
            .await);
        }
        let normalized = world.call(&value, "strip", Args::default()).await?;
        let mut done_1 = block(async {
            world
                .call(&normalized, "encode", Args::new([text("utf-8")]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeError")?).await? {
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "session_rules.hosted_attachments:AttachmentError",
                            Args::new([text("attachment name must contain valid Unicode")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        if !world.is_true(&normalized).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([normalized.clone()])).await?,
                &world
                    .look_up("session_rules.hosted_attachments:MAX_ATTACHMENT_NAME_CHARS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || (contains(
                world,
                &set(world, vec![text("."), text("..")]).await?,
                &normalized,
            )
            .await?)
            || {
                let mut found_3 = false;
                let mut each_5 = Each::of(
                    world,
                    &Val::tuple([text("/"), text("\\"), text("\u{0}"), text("\n"), text("\r")]),
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let token = thing_6;
                    if contains(world, &normalized, &token).await? {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachment name must be a bounded basename")]),
                )
                .await?,
            )
            .await);
        }
        Ok(normalized.clone())
    })
}

/// `session_rules.hosted_attachments:_mime`
fn mime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachment mime must be a string")]),
                )
                .await?,
            )
            .await);
        }
        let normalized = world
            .call(
                &world.call(&value, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&normalized).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([normalized.clone()])).await?,
                &world
                    .look_up("session_rules.hosted_attachments:MAX_ATTACHMENT_MIME_CHARS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || (world
                .call(
                    &world
                        .look_up("session_rules.hosted_attachments:_MIME_RE")
                        .await?,
                    "fullmatch",
                    Args::new([normalized.clone()]),
                )
                .await?
                .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachment mime is invalid")]),
                )
                .await?,
            )
            .await);
        }
        Ok(normalized.clone())
    })
}

/// `session_rules.hosted_attachments:_kind`
fn kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || (!contains(
                world,
                &world
                    .look_up("session_rules.hosted_attachments:_ATTACHMENT_KINDS")
                    .await?,
                &value,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachment kind must be image, pdf, or file")]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `session_rules.hosted_attachments:_safe_manifest_entry`
fn safe_manifest_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(
                &value,
                &world
                    .look_up("session_rules.hosted_attachments:Mapping")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("each attachment manifest entry must be an object")]),
                )
                .await?,
            )
            .await);
        }
        let fields = call(world, "builtins:frozenset", Args::new([value.clone()])).await?;
        if !equal(
            world,
            &fields,
            &world
                .look_up("session_rules.hosted_attachments:_ATTACHMENT_FIELDS")
                .await?,
        )
        .await?
        {
            let unknown_ = op(
                world,
                Op::Sub,
                &fields,
                &world
                    .look_up("session_rules.hosted_attachments:_ATTACHMENT_FIELDS")
                    .await?,
            )
            .await?;
            let missing = op(
                world,
                Op::Sub,
                &world
                    .look_up("session_rules.hosted_attachments:_ATTACHMENT_FIELDS")
                    .await?,
                &fields,
            )
            .await?;
            if world.is_true(&unknown_).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_attachments:AttachmentError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("attachment manifest has unknown fields: ");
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
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("attachment manifest is missing fields: ");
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
        let size = item(world, &value, &text("size")).await?;
        if world
            .is_instance(&size, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&size, &world.name("builtins:int")?)
                .await?)
            || !('compare: {
                let side_5 = Val::Int(0);
                let side_3 = size.clone();
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_4 = world
                    .look_up("session_rules.hosted_attachments:MAX_ATTACHMENT_BYTES")
                    .await?;
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachment size is outside the per-file limit")]),
                )
                .await?,
            )
            .await);
        }
        let kind = call(
            world,
            "session_rules.hosted_attachments:_kind",
            Args::new([item(world, &value, &text("kind")).await?]),
        )
        .await?;
        let mime = call(
            world,
            "session_rules.hosted_attachments:_mime",
            Args::new([item(world, &value, &text("mime")).await?]),
        )
        .await?;
        if (equal(world, &kind, &text("image")).await?)
            && !(world
                .is_true(
                    &world
                        .call(&mime, "startswith", Args::new([text("image/")]))
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("image attachments require an image MIME type")]),
                )
                .await?,
            )
            .await);
        }
        if (equal(world, &kind, &text("pdf")).await?)
            && (!equal(world, &mime, &text("application/pdf")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("PDF attachments require application/pdf")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_6 = NewDict::default();
            new_6.put(
                text("attachment_id"),
                call(
                    world,
                    "session_rules.hosted_attachments:_attachment_id",
                    Args::new([item(world, &value, &text("attachment_id")).await?]),
                )
                .await?,
            );
            new_6.put(text("kind"), kind.clone());
            new_6.put(
                text("name"),
                call(
                    world,
                    "session_rules.hosted_attachments:_name",
                    Args::new([item(world, &value, &text("name")).await?]),
                )
                .await?,
            );
            new_6.put(text("size"), size.clone());
            new_6.put(text("mime"), mime.clone());
            new_6.done()
        })
    })
}

/// `session_rules.hosted_attachments:validate_manifest`
fn validate_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachments must be a list")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([value.clone()])).await?,
            &world
                .look_up("session_rules.hosted_attachments:MAX_ATTACHMENTS_PER_MESSAGE")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("attachments must contain at most ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up(
                                    "session_rules.hosted_attachments:MAX_ATTACHMENTS_PER_MESSAGE",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" entries");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let normalized = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &value).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                all_2.push(
                    call(
                        world,
                        "session_rules.hosted_attachments:_safe_manifest_entry",
                        Args::new([entry.clone()]),
                    )
                    .await?,
                );
            }
            all_2
        });
        if !equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([set(world, {
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &normalized).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let entry = thing_7;
                        all_5.push(item(world, &entry, &text("attachment_id")).await?);
                    }
                    all_5
                })
                .await?]),
            )
            .await?,
            &call(world, "builtins:len", Args::new([normalized.clone()])).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachment ids must be unique within one message")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &normalized).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let entry = thing_10;
                        all_8.push(item(world, &entry, &text("size")).await?);
                    }
                    all_8
                })]),
            )
            .await?,
            &world
                .look_up("session_rules.hosted_attachments:MAX_MESSAGE_ATTACHMENT_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("attachments exceed the per-message total size limit")]),
                )
                .await?,
            )
            .await);
        }
        Ok(normalized.clone())
    })
}

/// `session_rules.hosted_attachments:validate_task_manifest`
fn validate_task_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("task attachments must be a list")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([value.clone()])).await?,
            &world
                .look_up("session_rules.hosted_attachments:MAX_TASK_ATTACHMENTS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("task attachments must contain at most ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("session_rules.hosted_attachments:MAX_TASK_ATTACHMENTS")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" entries");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let normalized = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &value).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                all_2.push(
                    call(
                        world,
                        "session_rules.hosted_attachments:_safe_manifest_entry",
                        Args::new([entry.clone()]),
                    )
                    .await?,
                );
            }
            all_2
        });
        if !equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([set(world, {
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &normalized).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let entry = thing_7;
                        all_5.push(item(world, &entry, &text("attachment_id")).await?);
                    }
                    all_5
                })
                .await?]),
            )
            .await?,
            &call(world, "builtins:len", Args::new([normalized.clone()])).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("task attachment ids must be unique")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &normalized).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let entry = thing_10;
                        all_8.push(item(world, &entry, &text("size")).await?);
                    }
                    all_8
                })]),
            )
            .await?,
            &world
                .look_up("session_rules.hosted_attachments:MAX_TASK_ATTACHMENT_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_attachments:AttachmentError",
                    Args::new([text("task attachments exceed the aggregate byte limit")]),
                )
                .await?,
            )
            .await);
        }
        Ok(normalized.clone())
    })
}

/// `session_rules.hosted_attachments:fold_catalog_text`
fn fold_catalog_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_true(&world.call(&value, "isascii", Args::default()).await?)
            .await?
        {
            return world.call(&value, "lower", Args::default()).await;
        }
        world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "unicodedata:normalize",
                                    Args::new([text("NFKD"), value.clone()]),
                                )
                                .await?,
                                "casefold",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let char = thing_3;
                        if !(!(world
                            .is_true(
                                &call(world, "unicodedata:combining", Args::new([char.clone()]))
                                    .await?,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_1.push(char.clone());
                    }
                    all_1
                })]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.hosted_attachments:_attachment_id",
        attachment_id
    ),
    code!("session_rules.hosted_attachments:_name", name),
    code!("session_rules.hosted_attachments:_mime", mime),
    code!("session_rules.hosted_attachments:_kind", kind),
    code!(
        "session_rules.hosted_attachments:_safe_manifest_entry",
        safe_manifest_entry
    ),
    code!(
        "session_rules.hosted_attachments:validate_manifest",
        validate_manifest
    ),
    code!(
        "session_rules.hosted_attachments:validate_task_manifest",
        validate_task_manifest
    ),
    code!(
        "session_rules.hosted_attachments:fold_catalog_text",
        fold_catalog_text
    ),
];
