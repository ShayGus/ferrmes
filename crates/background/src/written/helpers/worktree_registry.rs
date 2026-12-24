//! `hermes_cli.worktree_registry` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.worktree_registry:registry_path`
fn registry_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        op(
            world,
            Op::Div,
            &world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?,
            &world
                .look_up("hermes_cli.worktree_registry:_REGISTRY_NAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.worktree_registry:_repo_exists`
fn repo_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo = locals.take("repo");
        world
            .call(
                &op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.worktree_registry:Path",
                        Args::new([repo.clone()]),
                    )
                    .await?,
                    &text(".git"),
                )
                .await?,
                "exists",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.worktree_registry:_read`
fn read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let read_json_or_empty = world.look_up("utils:read_json_or_empty").await?;
        let repos = world
            .call(
                &world
                    .call(&read_json_or_empty, "__call__", Args::new([path.clone()]))
                    .await?,
                "get",
                Args::new([text("repos")]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&repos, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &repos).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let r = thing_3;
                        if !(world.is_instance(&r, &world.name("builtins:str")?).await?
                            && world.is_true(&r).await?)
                        {
                            continue;
                        }
                        all_1.push(r.clone());
                    }
                    all_1
                })
            } else {
                list(vec![])
            },
        )
    })
}

/// `hermes_cli.worktree_registry:registered_repos`
fn registered_repos(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return(list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.worktree_registry:_read",
                        Args::new([call(
                            world,
                            "hermes_cli.worktree_registry:registry_path",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let r = thing_4;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.worktree_registry:_repo_exists",
                                Args::new([r.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_2.push(r.clone());
                }
                all_2
            })));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_registry:logger").await?,
                            "debug",
                            Args::new([text("worktree registry read failed")])
                                .with("exc_info", error_5.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(list(vec![])));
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
    code!("hermes_cli.worktree_registry:registry_path", registry_path),
    code!("hermes_cli.worktree_registry:_repo_exists", repo_exists),
    code!("hermes_cli.worktree_registry:_read", read),
    code!(
        "hermes_cli.worktree_registry:registered_repos",
        registered_repos
    ),
];
