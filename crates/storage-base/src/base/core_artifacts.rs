//! `persistence.core.artifacts` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.core.artifacts:_is_dump_of`
fn is_dump_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let ids = locals.take("ids");
        if !(world
            .is_true(
                &world
                    .call(
                        &name,
                        "startswith",
                        Args::new([world
                            .look_up("persistence.core.artifacts:_DUMP_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &name,
                            "endswith",
                            Args::new([world
                                .look_up("persistence.core.artifacts:_DUMP_SUFFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let body = item(
            world,
            &name,
            &slice(
                world,
                call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("persistence.core.artifacts:_DUMP_PREFIX")
                        .await?]),
                )
                .await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        let tail_room = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([body.clone()])).await?,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .look_up("persistence.core.artifacts:_DUMP_SUFFIX")
                    .await?]),
            )
            .await?,
        )
        .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([body.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let ch = part_6;
                if (equal(world, &ch, &text("_")).await?)
                    && (ordered(world, &i, &tail_room, std::cmp::Ordering::is_lt).await?)
                    && (contains(
                        world,
                        &ids,
                        &item(
                            world,
                            &body,
                            &slice(world, Val::None, i.clone(), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `persistence.core.artifacts:SessionArtifacts._fixed_paths`
fn session_artifacts_fixed_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sid = locals.take("sid");
        op(
            world,
            Op::Add,
            &list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("persistence.core.artifacts:TRANSCRIPT_SUFFIXES")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let suffix = thing_3;
                    all_1.push(
                        op(
                            world,
                            Op::Div,
                            &world.get(&this, "transcript_dir").await?,
                            &{
                                let mut shown_4 = String::new();
                                shown_4 += &shown(world, &sid, ' ', "").await?;
                                shown_4 += &shown(world, &suffix, ' ', "").await?;
                                Val::from(shown_4)
                            },
                        )
                        .await?,
                    );
                }
                all_1
            }),
            &list(vec![
                op(
                    world,
                    Op::Div,
                    &world.get(&this, "transcript_dir").await?,
                    &{
                        let mut shown_5 = String::new();
                        shown_5.push_str("session_");
                        shown_5 += &shown(world, &sid, ' ', "").await?;
                        shown_5.push_str(".json");
                        Val::from(shown_5)
                    },
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.core.artifacts:SessionArtifacts._request_dumps`
fn session_artifacts_request_dumps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ids = locals.take("ids");
        let mut names = Val::None;
        let mut done_1 = block(async {
            names = call(
                world,
                "os:listdir",
                Args::new([world.get(&this, "transcript_dir").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &names).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let name = thing_5;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.core.artifacts:_is_dump_of",
                                Args::new([name.clone(), ids.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_3.push(
                        op(
                            world,
                            Op::Div,
                            &world.get(&this, "transcript_dir").await?,
                            &name,
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.core.artifacts:SessionArtifacts.paths_for`
fn session_artifacts_paths_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let sid = call(world, "builtins:str", Args::new([session_id.clone()])).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([op(
                world,
                Op::Add,
                &world
                    .call(&this, "_fixed_paths", Args::new([sid.clone()]))
                    .await?,
                &world
                    .call(
                        &this,
                        "_request_dumps",
                        Args::new([call(
                            world,
                            "builtins:frozenset",
                            Args::new([Val::tuple([sid.clone()])]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.core.artifacts:SessionArtifacts.remove_for`
fn session_artifacts_remove_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let ids = call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &session_ids).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let sid = thing_3;
                    all_1.push(call(world, "builtins:str", Args::new([sid.clone()])).await?);
                }
                all_1
            })]),
        )
        .await?;
        if !world.is_true(&ids).await? {
            return Ok(Val::None);
        }
        let mut each_4 = Each::of(
            world,
            &op(
                world,
                Op::Add,
                &list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &call(world, "builtins:sorted", Args::new([ids.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let sid = thing_8;
                        let mut each_9 = Each::of(
                            world,
                            &world
                                .call(&this, "_fixed_paths", Args::new([sid.clone()]))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let p = thing_10;
                            all_6.push(p.clone());
                        }
                    }
                    all_6
                }),
                &world
                    .call(&this, "_request_dumps", Args::new([ids.clone()]))
                    .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let path = thing_5;
            let mut done_11 = block(async {
                world
                    .call(
                        &path,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
                    done_11 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_11?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.core.artifacts:_is_dump_of", is_dump_of),
    code!(
        "persistence.core.artifacts:SessionArtifacts._fixed_paths",
        session_artifacts_fixed_paths
    ),
    code!(
        "persistence.core.artifacts:SessionArtifacts._request_dumps",
        session_artifacts_request_dumps
    ),
    code!(
        "persistence.core.artifacts:SessionArtifacts.paths_for",
        session_artifacts_paths_for
    ),
    code!(
        "persistence.core.artifacts:SessionArtifacts.remove_for",
        session_artifacts_remove_for
    ),
];
