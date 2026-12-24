//! `session_retention` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_retention:remove_session_files`
fn remove_session_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions_dir = locals.take("sessions_dir");
        let session_ids = locals.take("session_ids");
        if !sessions_dir.is_none() {
            world
                .call(
                    &call(
                        world,
                        "session_retention:SessionArtifacts",
                        Args::new([call(
                            world,
                            "session_retention:Path",
                            Args::new([sessions_dir.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    "remove_for",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &session_ids).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let sid = thing_3;
                            all_1.push(
                                call(
                                    world,
                                    "session_retention:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_1
                    })]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `session_retention:_finish_prune`
fn finish_prune(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let store_home = locals.take("store_home");
        let sessions_dir = locals.take("sessions_dir");
        let ids = locals.take("ids");
        let mut done_1 = block(async {
            call(
                world,
                "session_retention:after_sessions_removed",
                Args::new([store.clone(), store_home.clone(), ids.clone()])
                    .with("reason", text("prune"))
                    .with("sessions_dir", sessions_dir.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let new_3 = ids.clone();
                    put_item(
                        world,
                        &world.get(&exc, "__dict__").await?,
                        &text("committed_ids"),
                        new_3,
                    )
                    .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `session_retention:prune_with_cleanup`
fn prune_with_cleanup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let store_home = locals.take("store_home");
        let sessions_dir = locals.take("sessions_dir");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut outcome = Val::None;
        let mut done_1 = block(async {
            outcome = world
                .call(
                    &world.get(&store, "maintenance").await?,
                    "prune_sessions",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
let mut committed = Val::None;
if world.is_true(&{ committed = call(world, "builtins:getattr", Args::new([exc.clone(), text("committed_ids"), Val::tuple([])])).await?; committed.clone() }).await? {
let mut done_3 = block(async {
call(world, "session_retention:_finish_prune", Args::new([store.clone(), store_home.clone(), sessions_dir.clone(), committed.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_4) = &done_3 {
let error_4 = error_4.clone();
if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
let cleanup_error = Val::from(error_4.clone());
done_3 = block(async {
world.call(&world.look_up("session_retention:logger").await?, "warning", Args::new([text("Cleanup after partial session prune failed: %s"), cleanup_error.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
return Err(error_2.clone());
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "session_retention:_finish_prune",
            Args::new([
                store.clone(),
                store_home.clone(),
                sessions_dir.clone(),
                world.get(&outcome, "deleted_ids").await?,
            ]),
        )
        .await?;
        Ok(outcome.clone())
    })
}

/// `session_retention:archive_sessions`
fn archive_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let store_home = locals.take("store_home");
        let older_than_days = locals.take("older_than_days");
        let source = locals.take("source");
        let mut criteria = locals.take("criteria");
        criteria = call(
            world,
            "session_retention:replace",
            Args::new([criteria.clone()])
                .with(
                    "archived",
                    if world.get(&criteria, "archived").await?.is_none() {
                        Val::Bool(false)
                    } else {
                        world.get(&criteria, "archived").await?
                    },
                )
                .with("lineage_tips_only", Val::Bool(true)),
        )
        .await?;
        let rows = world
            .call(
                &world.get(&store, "maintenance").await?,
                "list_prune_candidates",
                Args::new([older_than_days.clone(), source.clone()])
                    .with("criteria", criteria.clone()),
            )
            .await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let change_ = world
                .call(
                    &world.get(&store, "sessions").await?,
                    "set_archived",
                    Args::new([world.get(&row, "session_id").await?, Val::Bool(true)]),
                )
                .await?;
            call(
                world,
                "session_retention:emit_session_deleted",
                Args::new([
                    store_home.clone(),
                    world.get(&change_, "archived_ids").await?,
                ])
                .with("reason", text("archive"))
                .with("primary", world.get(&row, "session_id").await?),
            )
            .await?;
        }
        call(world, "builtins:len", Args::new([rows.clone()])).await
    })
}

/// `session_retention:_seconds_since`
fn seconds_since(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        let raw = locals.take("raw");
        let mut done_1 = block(async {
            return Ok(Flow::Return(if world.is_true(&raw).await? {
                op(
                    world,
                    Op::Sub,
                    &now,
                    &call(world, "builtins:float", Args::new([raw.clone()])).await?,
                )
                .await?
            } else {
                Val::None
            }));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_retention:remove_session_files",
        remove_session_files
    ),
    code!("session_retention:_finish_prune", finish_prune),
    code!("session_retention:prune_with_cleanup", prune_with_cleanup),
    code!("session_retention:archive_sessions", archive_sessions),
    code!("session_retention:_seconds_since", seconds_since),
];
