//! `hermes_cli.worktree_gc` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.worktree_gc:_tree_size_mb`
fn tree_size_mb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout = locals.take("timeout");
        let bounded_probe_run = world
            .look_up("hermes_cli._subprocess_compat:bounded_probe_run")
            .await?;
        let mut done_1 = block(async {
            let result = world
                .call(
                    &bounded_probe_run,
                    "__call__",
                    Args::new([list(vec![
                        text("du"),
                        text("-sm"),
                        call(world, "builtins:str", Args::new([path.clone()])).await?,
                    ])])
                    .with("timeout", timeout.clone()),
                )
                .await?;
            return Ok(Flow::Return(
                if world.is_true(&result).await?
                    && (equal(
                        world,
                        &world.get(&result, "returncode").await?,
                        &Val::Int(0),
                    )
                    .await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&result, "stdout").await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                {
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(
                            world,
                            &world
                                .call(
                                    &world.get(&result, "stdout").await?,
                                    "split",
                                    Args::default(),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?]),
                    )
                    .await?
                } else {
                    Val::None
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.worktree_gc:worktrees_summary`
fn worktrees_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let size_below_count = locals.take("size_below_count");
        let worktrees_dir = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.worktree_gc:Path",
                Args::new([repo_root.clone()]),
            )
            .await?,
            &text(".worktrees"),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&worktrees_dir, "exists", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::Int(0), Val::None]));
        }
        let mut count = Val::None;
        let mut done_1 = block(async {
            count = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .call(&worktrees_dir, "iterdir", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let e = thing_4;
                        if !(world
                            .is_true(&world.call(&e, "is_dir", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_2.push(Val::Int(1));
                    }
                    all_2
                })]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Int(0), Val::None])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !size_below_count.is_none()
            && (ordered(world, &count, &size_below_count, std::cmp::Ordering::is_ge).await?)
        {
            return Ok(Val::tuple([count.clone(), Val::None]));
        }
        Ok(Val::tuple([
            count.clone(),
            call(
                world,
                "hermes_cli.worktree_gc:_tree_size_mb",
                Args::new([worktrees_dir.clone()]).with("timeout", Val::Int(20)),
            )
            .await?,
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.worktree_gc:_tree_size_mb", tree_size_mb),
    code!(
        "hermes_cli.worktree_gc:worktrees_summary",
        worktrees_summary
    ),
];
