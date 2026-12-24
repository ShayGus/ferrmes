//! `hermes_cli.goals.manager` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.goals.manager:_freeze_entries`
fn freeze_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let path = locals.take("path");
        let adding = locals.take("adding");
        let [part_1, part_2] =
            unpack(world, &Val::tuple([list(vec![root.clone()]), Val::Int(0)])).await?;
        let stack = part_1;
        let mut count = part_2;
        let mut it = Val::None;
        let mut entries = Val::None;
        let mut entry = Val::None;
        let mut rel = Val::None;
        while world.is_true(&stack).await? {
            let current = world.call(&stack, "pop", Args::default()).await?;
            let scope_3 = call(world, "os:scandir", Args::new([current.clone()])).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                it = entered_5;
                entries = call(
                    world,
                    "builtins:sorted",
                    Args::new([it.clone()]).with(
                        "key",
                        world.closure(
                            "hermes_cli.goals.manager:_freeze_entries.<locals>.<lambda>",
                            &[],
                            freeze_entries_lambda,
                            vec![Param {
                                name: "e",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let mut each_6 = Each::of(world, &entries).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                entry = thing_7;
                rel = world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.goals.manager:Path",
                                    Args::new([world.get(&entry, "path").await?]),
                                )
                                .await?,
                                "relative_to",
                                Args::new([root.clone()]),
                            )
                            .await?,
                        "as_posix",
                        Args::default(),
                    )
                    .await?;
                count = change(world, Op::Add, &count, &Val::Int(1)).await?;
                if ordered(
                    world,
                    &count,
                    &world
                        .look_up("hermes_cli.goals.manager:_FREEZE_MAX_FILES")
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
                                let mut shown_8 = String::new();
                                shown_8 += &shown(world, &path, ' ', "").await?;
                                shown_8.push_str(" holds more than ");
                                shown_8 += &shown(
                                    world,
                                    &world
                                        .look_up("hermes_cli.goals.manager:_FREEZE_MAX_FILES")
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str(" entries; freeze a narrower path");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                if world.is_true(&adding).await?
                    && (equal(world, &world.get(&entry, "name").await?, &text(".git")).await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9 += &shown(world, &path, ' ', "").await?;
                                shown_9.push_str(" contains a repository (");
                                shown_9 += &shown(world, &rel, ' ', "").await?;
                                shown_9.push_str("); freeze the test files, not the repo");
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                if world
                    .is_true(&world.call(&entry, "is_symlink", Args::default()).await?)
                    .await?
                {
                    if world.is_true(&adding).await? {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([{
                                    let mut shown_10 = String::new();
                                    shown_10 += &shown(world, &path, ' ', "").await?;
                                    shown_10.push_str(" contains a symlink (");
                                    shown_10 += &shown(world, &rel, ' ', "").await?;
                                    shown_10.push_str("); freeze the path it points to instead");
                                    Val::from(shown_10)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    locals
                        .give(Val::tuple([
                            text("link"),
                            rel.clone(),
                            call(
                                world,
                                "os:readlink",
                                Args::new([world.get(&entry, "path").await?]),
                            )
                            .await?,
                        ]))
                        .await?;
                } else if world
                    .is_true(
                        &world
                            .call(
                                &entry,
                                "is_dir",
                                Args::default().with("follow_symlinks", Val::Bool(false)),
                            )
                            .await?,
                    )
                    .await?
                {
                    if !contains(
                        world,
                        &world
                            .look_up("hermes_cli.goals.manager:_FREEZE_SKIP_DIRS")
                            .await?,
                        &world.get(&entry, "name").await?,
                    )
                    .await?
                    {
                        locals
                            .give(Val::tuple([text("dir"), rel.clone(), text("")]))
                            .await?;
                        world
                            .call(
                                &stack,
                                "append",
                                Args::new([call(
                                    world,
                                    "hermes_cli.goals.manager:Path",
                                    Args::new([world.get(&entry, "path").await?]),
                                )
                                .await?]),
                            )
                            .await?;
                    }
                } else if world
                    .is_true(
                        &world
                            .call(
                                &entry,
                                "is_file",
                                Args::default().with("follow_symlinks", Val::Bool(false)),
                            )
                            .await?,
                    )
                    .await?
                {
                    locals
                        .give(Val::tuple([
                            text("file"),
                            rel.clone(),
                            call(
                                world,
                                "hermes_cli.goals.manager:_file_sha256",
                                Args::new([call(
                                    world,
                                    "hermes_cli.goals.manager:Path",
                                    Args::new([world.get(&entry, "path").await?]),
                                )
                                .await?]),
                            )
                            .await?,
                        ]))
                        .await?;
                } else {
                    locals
                        .give(Val::tuple([text("special"), rel.clone(), text("")]))
                        .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.goals.manager:_freeze_entries.<locals>.<lambda>`
fn freeze_entries_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        Ok(world.get(&e, "name").await?)
    })
}

/// `hermes_cli.goals.manager:GoalManager._park`
fn goal_manager_park(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let barrier = locals.take("barrier");
        let state = world
            .call(&this, "_require_active", Args::default())
            .await?;
        world.call(&state, "clear_wait", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &world.call(&barrier, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            call(
                world,
                "builtins:setattr",
                Args::new([state.clone(), k.clone(), v.clone()]),
            )
            .await?;
        }
        world
            .set(&state, "waiting_reason", {
                let first_5 = world
                    .call(
                        &{
                            let first_6 = reason.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::None
                }
            })
            .await?;
        world
            .set(
                &state,
                "waiting_since",
                call(world, "time:time", Args::default()).await?,
            )
            .await?;
        world.call(&this, "_save", Args::default()).await
    })
}

/// `hermes_cli.goals.manager:GoalManager._apply_blocker_verdict`
fn goal_manager_apply_blocker_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state = locals.take("state");
        let blocker = locals.take("blocker");
        let verdict = locals.take("verdict");
        let reason = locals.take("reason");
        let verify = locals.take("verify");
        let count_miss = locals.take("count_miss");
        world.set(&state, "last_reason", reason.clone()).await?;
        if world.is_true(&verify).await? {
            world
                .set(&state, "blocker_verify_pending", Val::Bool(false))
                .await?;
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    op(
                        world,
                        Op::Add,
                        &world.get(&state, "turns_used").await?,
                        &Val::Int(1),
                    )
                    .await?,
                    call(world, "time:time", Args::default()).await?,
                ]),
            )
            .await?;
            world.set(&state, "turns_used", part_1).await?;
            world.set(&state, "last_turn_at", part_2).await?;
        }
        if equal(world, &verdict, &text("done")).await? {
            world
                .call(
                    &this,
                    "resume",
                    Args::default().with("reset_budget", Val::Bool(false)),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "superseded").await?)
                .await?
            {
                return call(
                    world,
                    "hermes_cli.goals.manager:_decision",
                    Args::new([
                        Val::None,
                        Val::Bool(false),
                        Val::None,
                        text("superseded"),
                        text("the goal changed while its blocker was checked"),
                        text(""),
                    ]),
                )
                .await;
            }
            if ordered(
                world,
                &world.get(&state, "turns_used").await?,
                &world.get(&state, "max_turns").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return world
                    .call(
                        &this,
                        "_budget_pause",
                        Args::new([
                            state.clone(),
                            text("cleared"),
                            reason.clone(),
                            text(" (blocker cleared)"),
                        ]),
                    )
                    .await;
            }
            let mut live = Val::None;
            if world
                .is_true(&{
                    live = call(
                        world,
                        "hermes_cli.goals.manager:count_active_delegations",
                        Args::new([world.get(&this, "session_id").await?]),
                    )
                    .await?;
                    live.clone()
                })
                .await?
            {
                return world
                    .call(&this, "_subagents_decision", Args::new([live.clone()]))
                    .await;
            }
            return call(
                world,
                "hermes_cli.goals.manager:_decision",
                Args::new([
                    text("active"),
                    Val::Bool(true),
                    world
                        .call(&this, "next_continuation_prompt", Args::default())
                        .await?,
                    text("cleared"),
                    reason.clone(),
                    text("▶ Blocker cleared, resuming the goal."),
                ]),
            )
            .await;
        }
        if world.is_true(&verify).await? || world.is_true(&count_miss).await? {
            return world
                .call(
                    &this,
                    "_blocker_miss",
                    Args::new([state.clone(), blocker.clone(), reason.clone()]),
                )
                .await;
        }
        world.call(&this, "_save", Args::default()).await?;
        call(
            world,
            "hermes_cli.goals.manager:_decision",
            Args::new([
                text("paused"),
                Val::Bool(false),
                Val::None,
                text("needs_user"),
                reason.clone(),
                text(""),
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.goals.manager:_freeze_entries", freeze_entries),
    code!(
        "hermes_cli.goals.manager:GoalManager._park",
        goal_manager_park
    ),
    code!(
        "hermes_cli.goals.manager:GoalManager._apply_blocker_verdict",
        goal_manager_apply_blocker_verdict
    ),
];
