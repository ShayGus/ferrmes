//! `hermes_cli.worktree_archive` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.worktree_archive:_env`
fn env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let index = locals.take("index");
        let workspace_git = world
            .look_up("hermes_cli._subprocess_compat:workspace_git")
            .await?;
        let guarded = world
            .call(&workspace_git, "__call__", Args::new([cwd.clone()]))
            .await?;
        if guarded.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.worktree_archive:ArchiveError",
                    Args::new([text("git filter discovery failed")]),
                )
                .await?,
            )
            .await);
        }
        let env = call(
            world,
            "builtins:dict",
            Args::new([world.get(&guarded, "env").await?]),
        )
        .await?;
        world
            .call(
                &env,
                "update",
                Args::new([world
                    .look_up("hermes_cli.worktree_archive:_IDENTITY")
                    .await?]),
            )
            .await?;
        let start = call(
            world,
            "builtins:int",
            Args::new([item(world, &env, &text("GIT_CONFIG_COUNT")).await?]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([world
                    .look_up("hermes_cli.worktree_archive:_RAW_CONFIG")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let offset = part_3;
            let [part_5, part_6] = unpack(world, &part_4).await?;
            let key = part_5;
            let value = part_6;
            let new_7 = key.clone();
            put_item(
                world,
                &env,
                &{
                    let mut shown_8 = String::new();
                    shown_8.push_str("GIT_CONFIG_KEY_");
                    shown_8 +=
                        &shown(world, &op(world, Op::Add, &start, &offset).await?, ' ', "").await?;
                    Val::from(shown_8)
                },
                new_7,
            )
            .await?;
            let new_9 = value.clone();
            put_item(
                world,
                &env,
                &{
                    let mut shown_10 = String::new();
                    shown_10.push_str("GIT_CONFIG_VALUE_");
                    shown_10 +=
                        &shown(world, &op(world, Op::Add, &start, &offset).await?, ' ', "").await?;
                    Val::from(shown_10)
                },
                new_9,
            )
            .await?;
        }
        put_item(
            world,
            &env,
            &text("GIT_CONFIG_COUNT"),
            call(
                world,
                "builtins:str",
                Args::new([op(
                    world,
                    Op::Add,
                    &start,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("hermes_cli.worktree_archive:_RAW_CONFIG")
                            .await?]),
                    )
                    .await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        if world.is_true(&index).await? {
            put_item(world, &env, &text("GIT_INDEX_FILE"), index.clone()).await?;
        }
        call(
            world,
            "hermes_cli.worktree_archive:WorkspaceGit",
            Args::new([world.get(&guarded, "git").await?, env.clone()]),
        )
        .await
    })
}

/// `hermes_cli.worktree_archive:with_env`
fn with_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let guarded = locals.take("guarded");
        let values = locals.take("values");
        world
            .call(
                &guarded,
                "_replace",
                Args::default().with("env", {
                    let new_1 = NewDict::default();
                    new_1.all(&world.get(&guarded, "env").await?, world).await?;
                    new_1.all(&values, world).await?;
                    new_1.done()
                }),
            )
            .await
    })
}

/// `hermes_cli.worktree_archive:_run`
fn run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let env = locals.take("env");
        let timeout = locals.take("timeout");
        let stdin_text = locals.take("stdin_text");
        call(
            world,
            "subprocess:run",
            Args::new([list({
                let mut all_1 = Vec::new();
                all_1.push(world.get(&env, "git").await?);
                all_1.extend(world.items(&args_).await?);
                all_1
            })])
            .with(
                "cwd",
                call(world, "builtins:str", Args::new([cwd.clone()])).await?,
            )
            .with("env", world.get(&env, "env").await?)
            .with("capture_output", Val::Bool(true))
            .with("text", Val::Bool(true))
            .with("encoding", text("utf-8"))
            .with("errors", text("surrogateescape"))
            .with("timeout", timeout.clone())
            .with("input", stdin_text.clone())
            .with(
                "stdin",
                if !stdin_text.is_none() {
                    Val::None
                } else {
                    world.look_up("subprocess:DEVNULL").await?
                },
            )
            .with("check", Val::Bool(false)),
        )
        .await
    })
}

/// `hermes_cli.worktree_archive:_ok`
fn ok_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let env = locals.take("env");
        let kw = locals.take("kw");
        let result = call(
            world,
            "hermes_cli.worktree_archive:_run",
            Args::new([args_.clone(), cwd.clone(), env.clone()])
                .all_named(&kw, world)
                .await?,
        )
        .await?;
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.worktree_archive:ArchiveError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("git ");
                        shown_1 +=
                            &shown(world, &item(world, &args_, &Val::Int(0)).await?, ' ', "")
                                .await?;
                        shown_1.push_str(" failed: ");
                        shown_1 += &shown(
                            world,
                            &item(
                                world,
                                &world
                                    .call(
                                        &world.get(&result, "stderr").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                &slice(world, Val::Int(-300), Val::None, Val::None).await?,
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
        world.get(&result, "stdout").await
    })
}

/// `hermes_cli.worktree_archive:submodule_work`
fn submodule_work(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt_path = locals.take("wt_path");
        let gitlinks = locals.take("gitlinks");
        let wt = call(
            world,
            "hermes_cli.worktree_archive:Path",
            Args::new([wt_path.clone()]),
        )
        .await?;
        let env = call(
            world,
            "hermes_cli.worktree_archive:with_env",
            Args::new([call(
                world,
                "hermes_cli.worktree_archive:_env",
                Args::new([wt.clone()]),
            )
            .await?])
            .with("GIT_OPTIONAL_LOCKS", text("0")),
        )
        .await?;
        let modules = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.worktree_archive:Path",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "hermes_cli.worktree_archive:_ok",
                            Args::new([
                                list(vec![text("rev-parse"), text("--absolute-git-dir")]),
                                wt.clone(),
                                env.clone(),
                            ]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?,
            &text("modules"),
        )
        .await?;
        if world
            .is_true(&world.call(&modules, "is_dir", Args::default()).await?)
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:any",
                        Args::new([world.call(&modules, "iterdir", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.worktree_archive:SUBMODULE_REASON")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("repository in ");
                shown_1 += &shown(world, &modules, ' ', "").await?;
                shown_1.push_str(" would be deleted with the tree");
                Val::from(shown_1)
            });
        }
        let staged = call(
            world,
            "hermes_cli.worktree_archive:_ok",
            Args::new([
                list(vec![text("ls-files"), text("--stage"), text("-z")]),
                wt.clone(),
                env.clone(),
            ]),
        )
        .await?;
        let links = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &world
                    .call(&staged, "split", Args::new([text("\u{0}")]))
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let e = thing_4;
                if !(world
                    .is_true(
                        &world
                            .call(&e, "startswith", Args::new([text("160000 ")]))
                            .await?,
                    )
                    .await?
                    && (contains(world, &e, &text("\t")).await?))
                {
                    continue;
                }
                all_2.push(
                    item(
                        world,
                        &world
                            .call(&e, "split", Args::new([text("\t"), Val::Int(1)]))
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                );
            }
            all_2
        });
        let kept = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &links).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let p = thing_7;
                if !(world.is_true(&gitlinks).await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &op(
                                        world,
                                        Op::Div,
                                        &op(world, Op::Div, &wt, &p).await?,
                                        &text(".git"),
                                    )
                                    .await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_5.push(p.clone());
            }
            all_5
        });
        Ok(if world.is_true(&kept).await? {
            {
                let mut shown_8 = String::new();
                shown_8 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.worktree_archive:SUBMODULE_REASON")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_8 += &shown(world, &item(world, &kept, &Val::Int(0)).await?, ' ', "").await?;
                shown_8.push_str(" cannot be archived (gitlink only)");
                Val::from(shown_8)
            }
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.worktree_archive:_env", env),
    code!("hermes_cli.worktree_archive:with_env", with_env),
    code!("hermes_cli.worktree_archive:_run", run),
    code!("hermes_cli.worktree_archive:_ok", ok_),
    code!("hermes_cli.worktree_archive:submodule_work", submodule_work),
];
