//! `session_rules.media` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.media:hosted_document_references`
fn hosted_document_references(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request_id = locals.take("request_id");
        let payload = locals.take("payload");
        let media_root = locals.take("media_root");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([request_id.clone()])).await?,
                        "startswith",
                        Args::new([text("hosted:")]),
                    )
                    .await?,
            )
            .await?)
            || !(world
                .is_instance(
                    &world
                        .call(&payload, "get", Args::new([text("text")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        let root = call(
            world,
            "session_rules.media:Path",
            Args::new([media_root.clone()]),
        )
        .await?;
        let references = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("session_rules.media:_HOSTED_DOCUMENT_RE")
                        .await?,
                    "findall",
                    Args::new([item(world, &payload, &text("text")).await?]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            let path = call(
                world,
                "session_rules.media:Path",
                Args::new([value.clone()]),
            )
            .await?;
            if world
                .is_true(&world.call(&path, "is_absolute", Args::default()).await?)
                .await?
                && (equal(world, &world.get(&path, "parent.parent").await?, &root).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("session_rules.media:_SHA256_NAME").await?,
                                "fullmatch",
                                Args::new([world.get(&path, "parent.name").await?]),
                            )
                            .await?,
                    )
                    .await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("session_rules.media:_API_IMAGE_NAME").await?,
                                "fullmatch",
                                Args::new([world.get(&path, "name").await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &references,
                        "append",
                        Args::new([{
                            let new_3 = NewDict::default();
                            new_3.put(text("path"), value.clone());
                            new_3.put(text("sha256"), world.get(&path, "parent.name").await?);
                            new_3.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(references.clone())
    })
}

/// `session_rules.media:admission_media_references`
fn admission_media_references(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &payload,
                                "get",
                                Args::new([text("attachments_v1"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("media"), Val::tuple([])]),
                    )
                    .await?]),
            )
            .await?,
            &call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &payload,
                                "get",
                                Args::new([text("native_text_v1"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("media"), Val::tuple([])]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await
    })
}

/// `session_rules.media:archive_refs_in_text`
fn archive_refs_in_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let texts = locals.take("texts");
        let refs = call(world, "builtins:set", Args::default()).await?;
        let mut subdir = Val::None;
        let mut pattern = Val::None;
        let mut each_1 = Each::of(world, &texts).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let text_ = thing_2;
            if !(world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?)
            {
                continue;
            }
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("session_rules.media:_ARCHIVE_NAME_RES")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                subdir = part_5;
                pattern = part_6;
                world
                    .call(
                        &refs,
                        "update",
                        Args::new([list({
                            let mut all_7 = Vec::new();
                            let mut each_8 = Each::of(
                                world,
                                &world
                                    .call(&pattern, "findall", Args::new([text_.clone()]))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let name = thing_9;
                                all_7.push({
                                    let mut shown_10 = String::new();
                                    shown_10 += &shown(world, &subdir, ' ', "").await?;
                                    shown_10.push_str("/");
                                    shown_10 += &shown(world, &name, ' ', "").await?;
                                    Val::from(shown_10)
                                });
                            }
                            all_7
                        })]),
                    )
                    .await?;
            }
        }
        Ok(refs.clone())
    })
}

/// `session_rules.media:retirement_candidates_in_text`
fn retirement_candidates_in_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let texts = locals.take("texts");
        let spill = op(
            world,
            Op::Add,
            &world
                .look_up("session_rules.media:SPILLOVER_SUBDIR")
                .await?,
            &text("/"),
        )
        .await?;
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "session_rules.media:archive_refs_in_text",
                    Args::default().all(&texts, world).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let ref_ = thing_3;
                all_1.push(
                    world
                        .call(&ref_, "removeprefix", Args::new([spill.clone()]))
                        .await?,
                );
            }
            all_1
        })
        .await
    })
}

/// `session_rules.media:spillover_names_in_text`
fn spillover_names_in_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let texts = locals.take("texts");
        let prefix = op(
            world,
            Op::Add,
            &world
                .look_up("session_rules.media:SPILLOVER_SUBDIR")
                .await?,
            &text("/"),
        )
        .await?;
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "session_rules.media:archive_refs_in_text",
                    Args::default().all(&texts, world).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let ref_ = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(&ref_, "startswith", Args::new([prefix.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(
                    item(
                        world,
                        &ref_,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                );
            }
            all_1
        })
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.media:hosted_document_references",
        hosted_document_references
    ),
    code!(
        "session_rules.media:admission_media_references",
        admission_media_references
    ),
    code!(
        "session_rules.media:archive_refs_in_text",
        archive_refs_in_text
    ),
    code!(
        "session_rules.media:retirement_candidates_in_text",
        retirement_candidates_in_text
    ),
    code!(
        "session_rules.media:spillover_names_in_text",
        spillover_names_in_text
    ),
];
