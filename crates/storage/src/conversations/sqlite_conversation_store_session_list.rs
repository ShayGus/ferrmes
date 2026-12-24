//! `persistence.sqlite.conversation._store.session_list` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.session_list:project_compression_tips`
fn project_compression_tips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let sessions = locals.take("sessions");
        let compact_rows = locals.take("compact_rows");
        let include_preview = locals.take("include_preview");
        let chain_by_root = NewDict::default().done();
        let mut s = Val::None;
        let mut chain = Val::None;
        let mut each_1 = Each::of(world, &sessions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            s = thing_2;
            if equal(
                world,
                &world
                    .call(&s, "get", Args::new([text("end_reason")]))
                    .await?,
                &text("compression"),
            )
            .await?
            {
                chain = call(
                    world,
                    "persistence.sqlite.conversation._store.session_list:get_compression_chain",
                    Args::new([db.clone(), item(world, &s, &text("id")).await?]),
                )
                .await?;
                if world.is_true(&chain).await?
                    && (!equal(
                        world,
                        &item(world, &chain, &Val::Int(-1)).await?,
                        &item(world, &s, &text("id")).await?,
                    )
                    .await?)
                {
                    let new_3 = chain.clone();
                    put_item(
                        world,
                        &chain_by_root,
                        &item(world, &s, &text("id")).await?,
                        new_3,
                    )
                    .await?;
                }
            }
        }
        let tip_rows = if world.is_true(&chain_by_root).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.session_list:_get_session_rich_rows_batch",
                Args::new([
                    db.clone(),
                    set(world, {
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(
                            world,
                            &world
                                .call(&chain_by_root, "values", Args::default())
                                .await?,
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let chain_2 = thing_6;
                            all_4.push(item(world, &chain_2, &Val::Int(-1)).await?);
                        }
                        all_4
                    })
                    .await?,
                ])
                .with("compact_rows", compact_rows.clone())
                .with("include_preview", include_preview.clone()),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        let untitled = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(
                    world,
                    &world
                        .call(&chain_by_root, "values", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let c = thing_9;
                    if !(!(world
                        .is_true(
                            &world
                                .call(
                                    &{
                                        let first_10 = world
                                            .call(
                                                &tip_rows,
                                                "get",
                                                Args::new([item(world, &c, &Val::Int(-1)).await?]),
                                            )
                                            .await?;
                                        if world.is_true(&first_10).await? {
                                            first_10
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("title")]),
                                )
                                .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    let mut each_11 = Each::of(
                        world,
                        &item(
                            world,
                            &c,
                            &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let i = thing_12;
                        all_7.push(i.clone());
                    }
                }
                all_7
            })
            .await?]),
        )
        .await?;
        let titles = NewDict::default().done();
        let mut each_13 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.session_list:_id_chunks",
                Args::new([untitled.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let chunk = thing_14;
            world.call(&titles, "update", Args::new([world.call(&db, "_read_all", Args::new([{ let mut shown_15 = String::new();
shown_15.push_str("SELECT id, title FROM sessions WHERE title IS NOT NULL AND id IN (");
shown_15 += &shown(world, &call(world, "persistence.sqlite.conversation._store.session_list:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_15.push_str(")");
Val::from(shown_15) }, chunk.clone()])).await?])).await?;
        }
        let projected = list(vec![]);
        let mut key = Val::None;
        let mut each_16 = Each::of(world, &sessions).await?;
        while let Some(thing_17) = each_16.next(world).await? {
            s = thing_17;
            chain = world
                .call(
                    &chain_by_root,
                    "get",
                    Args::new([item(world, &s, &text("id")).await?]),
                )
                .await?;
            let tip_row = if world.is_true(&chain).await? {
                world
                    .call(
                        &tip_rows,
                        "get",
                        Args::new([item(world, &chain, &Val::Int(-1)).await?]),
                    )
                    .await?
            } else {
                Val::None
            };
            if !world.is_true(&chain).await? || !world.is_true(&tip_row).await? {
                world
                    .call(&projected, "append", Args::new([s.clone()]))
                    .await?;
                continue;
            }
            let merged = call(world, "builtins:dict", Args::new([s.clone()])).await?;
            let mut each_18 = Each::of(
                world,
                &Val::tuple([
                    text("id"),
                    text("ended_at"),
                    text("end_reason"),
                    text("message_count"),
                    text("tool_call_count"),
                    text("title"),
                    text("last_active"),
                    text("preview"),
                    text("model"),
                    text("system_prompt"),
                    text("cwd"),
                    text("git_branch"),
                    text("git_repo_root"),
                ]),
            )
            .await?;
            while let Some(thing_19) = each_18.next(world).await? {
                key = thing_19;
                if contains(world, &tip_row, &key).await? {
                    put_item(world, &merged, &key, item(world, &tip_row, &key).await?).await?;
                }
            }
            if world
                .call(&merged, "get", Args::new([text("title")]))
                .await?
                .is_none()
            {
                put_item(world, &merged, &text("title"), {
                    let mut found_20 = None;
                    let mut each_22 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:reversed",
                            Args::new([item(
                                world,
                                &chain,
                                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    'search_21: while let Some(thing_23) = each_22.next(world).await? {
                        let i = thing_23;
                        if !(world
                            .is_true(&world.call(&titles, "get", Args::new([i.clone()])).await?)
                            .await?)
                        {
                            continue;
                        }
                        found_20 = Some(item(world, &titles, &i).await?);
                        break 'search_21;
                    }
                    match found_20 {
                        Some(found_20) => found_20,
                        None => world.call(&s, "get", Args::new([text("title")])).await?,
                    }
                })
                .await?;
            }
            put_item(
                world,
                &merged,
                &text("_lineage_root_id"),
                item(world, &s, &text("id")).await?,
            )
            .await?;
            put_item(world, &merged, &text("_lineage_ids"), chain.clone()).await?;
            put_item(
                world,
                &merged,
                &text("continuation_kind"),
                text("compression"),
            )
            .await?;
            world
                .call(&projected, "append", Args::new([merged.clone()]))
                .await?;
        }
        Ok(projected.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.conversation._store.session_list:project_compression_tips",
    project_compression_tips
)];
